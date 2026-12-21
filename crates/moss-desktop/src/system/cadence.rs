//! The process-global Live/Background cadence signal: a
//! `tokio::sync::watch::Sender<Cadence>` that every
//! cadence-aware loop reads — the sweep (`moss_build::ops::watch::sweep`), the
//! moss-build's watcher reconcile timer and derived-work gate (seal, GC,
//! search), and the rebuild worker's admission
//! (`build_shell::watch::admission::attempt_admitted_rebuild`). Each holds a
//! `tokio::sync::watch::Receiver<moss_build::ops::watch::cadence::Cadence>`
//! cloned from this state, or a constant-`Live` receiver on a headless path
//! that has no visibility signal at all.
//!
//! ## Who counts as looking
//!
//! The cadence is `Live` while anyone can see the site: the main window is
//! visible (the webview's `visibilitychange`, through [`set_watch_cadence`])
//! OR a browser is watching the preview: it holds the event stream open, or
//! loaded a page within the last [`VIEWER_LINGER`] (an "Open in browser" tab,
//! or the one a coding agent's user watches). That second input is the
//! preview server's `viewer_activity()` signal, which works in shipped builds:
//! a page navigation counts, not only `/__moss/events`. Nobody looking
//! means `Background`, and while `Background` derived work waits with eventual
//! consistency: rebuilds do not run at all (the worker parks them at
//! admission), the sweep slows to 30s and only records what changed, and the
//! flip to `Live` runs exactly one rebuild of everything parked
//! (`worker::poke_all`). User actions never wait: every reader of a sealed
//! generation (publish, save/restore/list versions) builds a parked request
//! itself in `deploy::wait_for_rebuild_quiet`, and the open path's first
//! build, folder switch and quit never go through the worker.
//!
//! [`spawn_viewer_watch`] follows that signal with no periodic poll: it wakes
//! when the server reports activity, plus once at the last page load's
//! [`VIEWER_LINGER`] mark to flip back. A browser attaching to a hidden app
//! flips it to `Live` on its first request.
//!
//! `Cadence` itself is plain data owned by moss-build
//! (`moss_build::ops::watch::cadence`) — this module is the desktop-only
//! writer side: managed Tauri state plus the IPC-facing wire enum, since
//! IPC translation is a host concern moss-build deliberately does not
//! carry.

use moss_build::ops::watch::cadence::Cadence;
use tauri::Manager;

/// `MOSS_WATCH_CADENCE=live` holds the cadence at Live whatever the window's
/// visibility. The rebuild bench runs its window hidden, and at Background
/// cadence each edit and its restore coalesce into no build at all.
const PIN_LIVE_ENV: &str = "MOSS_WATCH_CADENCE";

/// Never honoured by a shipped build: release profile under the shipped
/// bundle identifier. Local release launchers bake their own identifier
/// (`scripts/moss-claude.sh`), so they still can.
fn pin_live_honoured(env_value: Option<&str>, identifier: &str, debug_build: bool) -> bool {
    env_value == Some("live") && (debug_build || identifier != crate::infra::app_config::SHIPPED_IDENTIFIER)
}

/// How long a page load keeps a browser counted as watching when it holds no
/// event stream open — a plain preview page opens none.
pub const VIEWER_LINGER: std::time::Duration = std::time::Duration::from_secs(60);

/// The two inputs to "is anyone looking", and when the cadence they decide
/// last changed — read by [`CadenceState::update`] to report how long the
/// previous state lasted, for the transition log line.
struct Inputs {
    window_visible: bool,
    browser_watching: bool,
    since: std::time::Instant,
}

pub struct CadenceState {
    sender: tokio::sync::watch::Sender<Cadence>,
    inputs: std::sync::Mutex<Inputs>,
    /// Set by [`PIN_LIVE_ENV`]: the cadence never leaves Live.
    pinned_live: bool,
}

/// A cadence change worth announcing: the new value, how long the previous
/// one lasted, and the inputs that decided it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    pub to: Cadence,
    pub previous_lasted: std::time::Duration,
    pub window_visible: bool,
    pub browser_watching: bool,
}

impl CadenceState {
    pub fn new() -> Self {
        let (sender, _) = tokio::sync::watch::channel(Cadence::Live);
        let inputs = Inputs { window_visible: true, browser_watching: false, since: std::time::Instant::now() };
        Self { sender, inputs: std::sync::Mutex::new(inputs), pinned_live: false }
    }

    /// The app's state: [`new`](Self::new), pinned at Live when
    /// [`PIN_LIVE_ENV`] asks for it and the build may honour it.
    pub fn from_env(identifier: &str) -> Self {
        let requested = std::env::var(PIN_LIVE_ENV).ok();
        let pinned_live = pin_live_honoured(requested.as_deref(), identifier, cfg!(debug_assertions));
        if pinned_live {
            // rebuild-bench.mjs reads this line to report the cadence it ran at.
            log::info!(target: "moss::system::cadence", "Cadence pinned to Live by {PIN_LIVE_ENV}=live");
        } else if let Some(v) = requested {
            log::warn!(target: "moss::system::cadence", "{PIN_LIVE_ENV}={v} ignored (only `live` is accepted, and never in a shipped build)");
        }
        Self { pinned_live, ..Self::new() }
    }

    /// A fresh receiver, cloned from the current sender — the GUI watch
    /// session's and the sweep's own `CadenceTicker` are built from one of
    /// these.
    pub fn receiver(&self) -> tokio::sync::watch::Receiver<Cadence> {
        self.sender.subscribe()
    }

    /// Snapshot of the current cadence — what the resource heartbeat reads
    /// once per 300s tick, and what a fresh `CadenceTicker` reads at
    /// construction.
    pub fn current(&self) -> Cadence {
        *self.sender.borrow()
    }

    /// Record the main window's visibility. `None` unless the cadence changed
    /// — a duplicate `visibilitychange` fire (WebKit sends these on some
    /// occlusion transitions), or a hide while a browser still watches.
    pub fn set_window_visible(&self, visible: bool) -> Option<Transition> {
        self.update(|i| i.window_visible = visible)
    }

    /// Record how many browsers hold the preview's event stream open.
    pub fn set_browser_watching(&self, watching: bool) -> Option<Transition> {
        self.update(|i| i.browser_watching = watching)
    }

    fn update(&self, change: impl FnOnce(&mut Inputs)) -> Option<Transition> {
        let mut inputs = self.inputs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        change(&mut inputs);
        let looking = self.pinned_live || inputs.window_visible || inputs.browser_watching;
        let next = if looking { Cadence::Live } else { Cadence::Background };
        if *self.sender.borrow() == next {
            return None;
        }
        let previous_lasted = inputs.since.elapsed();
        inputs.since = std::time::Instant::now();
        // Unlike `send`, `send_replace` updates the value even with zero
        // live receivers — no channel to keep alive for `current()` to see
        // an early update.
        self.sender.send_replace(next);
        Some(Transition {
            to: next,
            previous_lasted,
            window_visible: inputs.window_visible,
            browser_watching: inputs.browser_watching,
        })
    }
}

impl Default for CadenceState {
    fn default() -> Self {
        Self::new()
    }
}

/// Log a transition and, on a flip to Live, wake every folder's rebuild
/// worker: the worker parks every request at admission while `Background`
/// (`build_shell::watch::attempt_admitted_rebuild`), and this one
/// `poke_all` is what runs the single catch-up rebuild of what it parked —
/// the same function the publish thaw uses.
fn announce(transition: Option<Transition>) {
    let Some(t) = transition else { return };
    log::info!(
        target: "moss::system::cadence",
        "Cadence → {:?} (previous state lasted {:.1}s; window {}, browser {})",
        t.to,
        t.previous_lasted.as_secs_f64(),
        if t.window_visible { "visible" } else { "hidden" },
        if t.browser_watching { "watching" } else { "idle" }
    );
    if t.to == Cadence::Live {
        moss_build::ops::watch::worker::poke_all();
    }
}

/// The wire shape `set_watch_cadence` accepts — `Cadence` itself carries no
/// `serde`/`specta` derive (it is moss-build's, and knows no IPC), so this is
/// the one desktop-side translation point. It reports the window's
/// visibility, which is one of the two inputs, not the cadence itself.
#[derive(serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CadenceWire {
    Live,
    Background,
}

/// Called by the main webview's `visibilitychange` listener
/// (`apps/desktop/app/cadence-listener.ts`). No debounce: visibility changes are
/// user-paced, and a debounce would just be a second place to get the "how
/// long did the previous state last" math wrong.
#[tauri::command]
#[specta::specta]
pub fn set_watch_cadence(state: tauri::State<'_, CadenceState>, cadence: CadenceWire) {
    window_visibility_changed(&state, matches!(cadence, CadenceWire::Live));
}

/// The command's body, callable without a Tauri `State`.
pub(crate) fn window_visibility_changed(state: &CadenceState, visible: bool) {
    announce(state.set_window_visible(visible));
}

/// Follow the preview server's viewer activity for the life of the app.
/// Called once from the app's `.setup(...)` closure, beside the resource
/// heartbeat. A browser that went away keeps its stream counted until the
/// stream fails a write (about 15s, the carrier's keep-alive), so the flip
/// back to `Background` after a tab closes lags by that much.
pub fn spawn_viewer_watch(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Some(state) = app.try_state::<CadenceState>() {
            follow_viewers(&state).await;
        }
    });
}

/// Subscribe to `viewer_activity()` and follow it. The subscription installs
/// the server's signal; requests before it are not reported.
pub(crate) async fn follow_viewers(state: &CadenceState) {
    follow_activity(state, moss_build::ops::serve::events::viewer_activity()).await;
}

/// The browser is watching while it holds a stream open or loaded a page
/// within [`VIEWER_LINGER`]. Wakes on each report, and once at the linger
/// mark of the last one to re-judge — never on a timer otherwise.
async fn follow_activity(
    state: &CadenceState,
    mut activity: tokio::sync::watch::Receiver<moss_build::ops::serve::events::ViewerActivity>,
) {
    loop {
        let seen = *activity.borrow_and_update();
        // Tokio's clock, not `Instant::elapsed`, so a paused test clock drives it.
        let linger_until =
            seen.last_activity.map(|t| tokio::time::Instant::from_std(t) + VIEWER_LINGER);
        let lingering = linger_until.is_some_and(|until| tokio::time::Instant::now() < until);
        announce(state.set_browser_watching(seen.streams > 0 || lingering));
        let wake = linger_until.filter(|_| lingering);
        tokio::select! {
            changed = activity.changed() => {
                if changed.is_err() {
                    return; // the server's signal is a process global; never dropped
                }
            }
            _ = async {
                match wake {
                    Some(until) => tokio::time::sleep_until(until).await,
                    None => std::future::pending().await,
                }
            } => {}
        }
    }
}

/// The receiver a cadence-aware loop should race against: the real,
/// live-updating one when `app` manages a [`CadenceState`], else a
/// constant-`Live` receiver. Shared by the GUI watch session
/// (`build_shell::watch::start_file_watching`) and the sweep
/// (`build_shell::watch::start_sweep`) so headless call sites (`app: None`)
/// and a managed-state miss both degrade to the same never-throttle
/// fallback, in one place rather than two hand-rolled copies.
pub fn receiver_for(app: Option<&tauri::AppHandle>) -> tokio::sync::watch::Receiver<Cadence> {
    app.and_then(|a| a.try_state::<CadenceState>())
        .map(|s| s.receiver())
        .unwrap_or_else(|| {
            let (_tx, rx) = tokio::sync::watch::channel(Cadence::Live);
            rx
        })
}

#[cfg(test)]
#[path = "cadence_tests.rs"]
mod tests;
