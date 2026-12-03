//! The guard's threshold-screen surface: emit the question onto the typed
//! event bus when a preview webview is alive to render it, await the answer,
//! and map the wire decision back through the decision table's policy.
//!
//! When no preview webview exists (an open over a document window), the guard
//! keeps its `tauri-plugin-dialog` fallback: a question a webview cannot show
//! still has to be asked. A webview that exists but never acks the prompt (a
//! JS error before the transport subscribed) gets the same fallback after a
//! bounded wait, through which the question is asked again for a listener
//! that mounts late: an open with nothing on screen shows its window first and
//! asks while that window is still loading. The mapping functions here are
//! pure so the policy re-checks are testable without a window.

use super::wire;
use crate::events::{emit_moss_event_to, MossEvent};
use moss_build::nested_roots::NestedRootsReport;
use std::time::Duration;
use tauri::Manager;

/// The threshold screen renders in the `preview` webview — index.html, which
/// owns `#moss-preview-overlay` and runs the transport — so BOTH the
/// liveness check and the event target key on this one label. (Targeted
/// emits elsewhere in the app use the same label; `onMossEvent`'s listeners
/// are target-Any, so a window-label emit would *happen* to arrive too —
/// don't "fix" this to `"main"`, the webview is the surface.)
use crate::system::window_controller::{bring_to_front, PREVIEW_LABEL};

/// How often the awaiting guard re-checks that the surface is still alive.
const ALIVE_POLL: Duration = Duration::from_millis(500);

/// How long the guard asks the transport before falling back to the dialog
/// chain, and how often. A fresh window is asked while it is still loading.
const ACK_DEADLINE: Duration = Duration::from_secs(10);
const ACK_POLL: Duration = Duration::from_millis(100);

/// How long a window may take to come up before it counts as not shown.
const SURFACE_DEADLINE: Duration = Duration::from_secs(2);

/// One guard pass's view of the threshold screen. The pass mints its own
/// generation `token` — every event it emits and the one decision it accepts
/// quote it, so overlapping passes can neither answer nor tear down each
/// other. `engaged` remembers whether anything was emitted, so `finish` can
/// tell the frontend the pass is over.
pub(crate) struct ThresholdScreen<'a> {
    app: &'a tauri::AppHandle,
    token: u32,
    engaged: bool,
}

impl<'a> ThresholdScreen<'a> {
    pub(crate) fn new(app: &'a tauri::AppHandle) -> Self {
        ThresholdScreen { app, token: wire::mint_token(), engaged: false }
    }

    /// The pass's generation token — what its prompt rides out with.
    pub(crate) fn token(&self) -> u32 {
        self.token
    }

    /// The screen can only render where the app shell runs: the `preview`
    /// webview. Absent over a document window.
    fn available(&self) -> bool {
        self.app.get_webview(PREVIEW_LABEL).is_some()
    }

    /// Bring the window the question is drawn in up from wherever it is: a page
    /// in a hidden or minimized window acks a question nobody sees. `false` is
    /// the dialog's case.
    async fn surfaced(&self) -> bool {
        bring_to_front(self.app);
        let Some(window) = self.app.get_window("main") else { return false };
        let on_screen =
            || window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
        // A window coming back from the Dock is minimized until it has landed.
        let started = std::time::Instant::now();
        while !on_screen() && started.elapsed() < SURFACE_DEADLINE {
            tokio::time::sleep(ACK_POLL).await;
        }
        on_screen()
    }

    /// Sent once, before the walk starts.
    pub(crate) fn checking(&mut self) {
        if !self.available() {
            return;
        }
        self.engaged = true;
        emit_moss_event_to(self.app, PREVIEW_LABEL, MossEvent::ThresholdChecking { token: self.token });
    }

    /// Put the question on the wire and await the one decision. `None` means
    /// no surface rendered it — nothing exists or can be shown, or the prompt was never
    /// acked within the deadline — and the caller falls back to the dialog
    /// chain. A window that closes mid-question resolves to `Cancel`.
    pub(crate) async fn prompt(&mut self, prompt: wire::ThresholdPrompt) -> Option<wire::GuardDecision> {
        if !self.available() || !self.surfaced().await {
            return None;
        }
        self.engaged = true;
        let rx = wire::register_pending(self.token);
        let ask = || emit_moss_event_to(self.app, PREVIEW_LABEL, MossEvent::ThresholdPrompt(prompt.clone()));
        let app = self.app.clone();
        let alive = move || app.get_webview(PREVIEW_LABEL).is_some();
        if !wire::await_ack(self.token, ask, &alive, ACK_DEADLINE, ACK_POLL).await {
            // Nobody is showing the question — a webview handle without a
            // mounted listener would otherwise hang the open forever.
            wire::clear_pending(self.token);
            log::warn!(
                "[nested_site_guard] threshold prompt not acknowledged within {:?}; \
                 falling back to the dialog",
                ACK_DEADLINE,
            );
            return None;
        }
        let decision = wire::await_decision(rx, alive, ALIVE_POLL).await;
        wire::clear_pending(self.token);
        Some(decision)
    }

    /// The screen path is being abandoned for the dialog chain (no surface
    /// ack, or a question shape the screen has no template for). Take down
    /// any checking narration NOW so the native dialog does not stack on a
    /// live "Checking…" overlay; the restore is the same one a cancel does.
    pub(crate) fn retract(&mut self) {
        if !self.engaged {
            return;
        }
        self.engaged = false;
        emit_moss_event_to(
            self.app,
            PREVIEW_LABEL,
            MossEvent::ThresholdResolved { token: self.token, cancelled: true },
        );
    }

    /// The pass is over. Tells the frontend so a cancelled question restores
    /// whatever the overlay showed before; a committed one leaves the screen
    /// up for the build's own overlay to paint over (no interstitial flash).
    pub(crate) fn finish(&mut self, decision: &super::GuardDecision) {
        if !self.engaged {
            return;
        }
        self.engaged = false;
        emit_moss_event_to(
            self.app,
            PREVIEW_LABEL,
            MossEvent::ThresholdResolved {
                token: self.token,
                cancelled: matches!(decision, super::GuardDecision::Cancel),
            },
        );
    }
}

/// Map the screen's answer for an UNOWNED prompt back through the
/// policy. The screen enforces the same rules in its layout, but the
/// backend owns policy: an answer the table never offered — an unknown nested
/// path, or "open here" — is refused as `Cancel`, never granted.
pub(crate) fn map_unowned_decision(
    decision: wire::GuardDecision,
    report: &NestedRootsReport,
) -> super::GuardDecision {
    match decision {
        wire::GuardDecision::OpenNested { abs_path }
            if report.nested.iter().any(|n| n.abs_path == abs_path) =>
        {
            super::GuardDecision::OpenNested { path: abs_path, unasked: false }
        }
        wire::GuardDecision::Cancel => super::GuardDecision::Cancel,
        other => {
            log::warn!(
                "[nested_site_guard] threshold screen answered outside the table \
                 ({other:?}); treating as cancel"
            );
            super::GuardDecision::Cancel
        }
    }
}

/// The double-vault answer, before its side effects run: which side won, or
/// neither. Separated from the un-vaulting so the mapping is pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OwnedResolution {
    /// The nested site at this absolute path wins; the outer root is un-vaulted.
    OpenNested(String),
    /// The outer folder wins; every nested `.moss` is un-vaulted.
    KeepOuter,
    Cancel,
}

/// Map the screen's answer for an OWNED (double-vault) prompt. Same refusal
/// stance as [`map_unowned_decision`]: a nested path the report never named
/// cannot win — un-vaulting keys off this answer, and a fabricated path must
/// not aim it.
pub(crate) fn map_owned_decision(
    decision: wire::GuardDecision,
    report: &NestedRootsReport,
) -> OwnedResolution {
    match decision {
        wire::GuardDecision::OpenNested { abs_path }
            if report.nested.iter().any(|n| n.abs_path == abs_path) =>
        {
            OwnedResolution::OpenNested(abs_path)
        }
        wire::GuardDecision::OpenHere => OwnedResolution::KeepOuter,
        wire::GuardDecision::Cancel => OwnedResolution::Cancel,
        other => {
            log::warn!(
                "[nested_site_guard] threshold screen named an unknown site \
                 ({other:?}); treating as cancel"
            );
            OwnedResolution::Cancel
        }
    }
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
