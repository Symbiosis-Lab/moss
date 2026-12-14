//! A panel opened to show its page only once the fill has put the article in:
//! kept out of sight with its page running, then revealed by the fill's end, a
//! deadline or a sign-in.

use std::time::Duration;

use moss_build::engine::app_host::PanelReveal;
use moss_build::syndication::signals::Standing;
use tauri::Manager;

use super::fill::step;
use super::{next_navigation, opener, with_panel_load, BROWSER_PANEL_LABEL};

/// How long a parked page waits for a fill to start.
const PARK_DEADLINE: Duration = Duration::from_secs(30);
const SIGN_IN_PROBE_MS: u64 = 2_000;
const GUARD_TRIES: u32 = 3;
const GUARD_RETRY: Duration = Duration::from_millis(500);

/// A step of the open panel's send. Holds only fixed words and counts: a log
/// line may leave the computer.
pub(super) enum Line {
    PanelOpen(PanelReveal),
    Reveal(&'static str),
    /// `read`: the pictures whose file the plugin could give.
    FillStart { parts: usize, pictures: usize, read: usize, cover: bool },
    /// `why`: the exit a refusal took, in `fill_editor.js`'s fixed words.
    FillEnd { result: &'static str, placed: u64, missing: usize, at: &'static str, why: &'static str },
    /// One the editor ignored as a paste, so the host dropped it.
    Picture { number: usize, result: &'static str },
    /// One step of a picture through the editor's own control, and the ms it took.
    PictureStep { number: usize, step: &'static str, found: bool, ms: u64 },
    /// How one picture's paste ended in the editor.
    Paste { number: usize, result: &'static str },
    /// How the waiting draft stands, as its load said.
    Load(Standing),
    /// The cover's own step, and whether the page showed what it needs.
    Cover { step: &'static str, found: bool },
    /// The shapes of the other GETs a page made when its load was not seen.
    LoadOthers(Vec<String>),
    CoverCutOff,
    /// Its dialog was left over the editor, so the page starts again.
    CoverLeftOpen,
    /// What the person meets once the page is theirs.
    HandOver { dialog: bool, editable: bool },
}

fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PanelOpen(PanelReveal::AfterFill) => write!(f, "panel-open shown=after-fill"),
            Self::PanelOpen(_) => write!(f, "panel-open shown=on-load"),
            Self::Reveal(why) => write!(f, "reveal why={why}"),
            Self::FillStart { parts, pictures, read, cover } => write!(f, "fill-start parts={parts} pictures={pictures} read={read} cover={cover}"),
            Self::FillEnd { result, placed, missing, at, why: "" } => write!(f, "fill-end result={result} placed={placed} missing={missing} at={at}"),
            Self::FillEnd { result, placed, missing, at, why } => write!(f, "fill-end result={result} placed={placed} missing={missing} at={at} why={why}"),
            Self::Picture { number, result } => write!(f, "picture number={number} result={result}"),
            Self::PictureStep { number, step, found, ms } => write!(f, "picture number={number} step={step} found={} ms={ms}", yes_no(*found)),
            Self::Paste { number, result } => write!(f, "picture number={number} paste={result}"),
            Self::Load(standing) => write!(f, "load {standing}"),
            Self::Cover { step, found } => write!(f, "cover step={step} found={}", yes_no(*found)),
            Self::LoadOthers(shapes) if shapes.is_empty() => write!(f, "load others none"),
            Self::LoadOthers(shapes) => write!(f, "load others {}", shapes.join(" · ")),
            Self::CoverCutOff => write!(f, "cover result=cut-off"),
            Self::CoverLeftOpen => write!(f, "cover result=left-open"),
            Self::HandOver { dialog, editable } => write!(f, "hand-over guard=off dialog={} editable={}", yes_no(*dialog), yes_no(*editable)),
        }
    }
}

impl Line {
    /// From the answer that says the guard is off.
    pub(super) fn hand_over(answer: &serde_json::Value) -> Self {
        Self::HandOver { dialog: answer["dialog"] == true, editable: answer["editable"] == true }
    }

    pub(super) fn fill_start(fill: &super::fill::EditorFill) -> Self {
        let read = fill.pictures().filter(|p| !p.base64.is_empty()).count();
        Self::FillStart { parts: fill.parts.len(), pictures: fill.pictures().count(), read, cover: fill.cover.is_some() }
    }

    pub(super) fn fill_end(answer: &Result<serde_json::Value, String>, at: &'static str) -> Self {
        let Ok(a) = answer else { return Self::FillEnd { result: "failed", placed: 0, missing: 0, at, why: "" } };
        let result = ["filled", "refused", "no-editor"].into_iter().find(|r| a["result"] == *r).unwrap_or("other");
        let why = ["no-upload", "no-body", "no-change", "not-cleared", "repeated", "differs", "threw"].into_iter().find(|w| a["why"] == *w).unwrap_or("");
        Self::FillEnd { result, placed: a["placed"].as_u64().unwrap_or(0), missing: a["missing"].as_array().map_or(0, Vec::len), at, why }
    }

    /// One line per picture the fill tried to paste (`answer.pastes` in `fill_editor.js`).
    pub(super) fn pastes(answer: &Result<serde_json::Value, String>) -> Vec<Self> {
        let Some(pastes) = answer.as_ref().ok().and_then(|a| a["pastes"].as_array()) else { return Vec::new() };
        let word = |p: &serde_json::Value| ["placed", "slow", "ignored", "skipped", "no-mark"].into_iter().find(|w| p == *w).unwrap_or("other");
        pastes.iter().enumerate().map(|(i, p)| Self::Paste { number: i + 1, result: word(p) }).collect()
    }
}

pub(super) fn note(line: Line) {
    if let Some(plugin) = opener() {
        note_for(&plugin, line);
    }
}

fn note_for(plugin: &str, line: Line) {
    log::info!(target: "copy", "{} {line}", moss_build::plugins::registry::listed_name(plugin));
}

/// How a panel opened by `plugin` shows its page. A platform that cannot keep a
/// page running out of sight shows it on load: a hidden page stalls its editor.
pub(super) fn opened(plugin: Option<&str>, reveal: PanelReveal) -> PanelReveal {
    let reveal = if crate::platform::webview_parks() { reveal } else { PanelReveal::OnLoad };
    if let Some(plugin) = plugin {
        note_for(plugin, Line::PanelOpen(reveal));
    }
    reveal
}

/// Out of sight with the page running, or back in place (shown by the caller).
pub(super) fn park(webview: &tauri::Webview, parked: bool) {
    let _ = webview.with_webview(move |native| crate::platform::park_webview(&native, parked));
    if parked {
        let _ = webview.show();
    }
}

/// Start a navigation whose page stays parked until its fill ends.
pub(super) fn begin_navigation(app: &tauri::AppHandle) {
    let id = next_navigation();
    with_panel_load(|s| s.begin_parked_navigation(id));
    spawn_deadline(app.clone(), id);
}

fn spawn_deadline(app: tauri::AppHandle, token: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PARK_DEADLINE).await;
        if with_panel_load(|s| s.park_deadline(token)) {
            reveal(&app, "deadline");
        }
    });
}

/// Show the parked page and take the loading view down.
fn reveal(app: &tauri::AppHandle, why: &'static str) {
    note(Line::Reveal(why));
    if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
        park(&webview, false);
        let _ = webview.show();
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move { hand_over(&app2).await });
    crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelLoaded);
}

/// Give the person's input back to the page, and say so: a page whose guard
/// stays on looks right and answers nothing. Never to a page parked since.
async fn hand_over(app: &tauri::AppHandle) {
    for attempt in 1..=GUARD_TRIES {
        if with_panel_load(|s| s.is_parked()) {
            return;
        }
        match step(app, serde_json::json!({ "step": "guard", "on": false }), 2_000).await {
            Ok(a) if a["on"] == false => {
                log::info!(target: "plugin", "[browser-panel] input guard off (try {attempt})");
                note(Line::hand_over(&a));
                return;
            }
            answer => log::warn!(target: "plugin", "[browser-panel] input guard not off (try {attempt}): {answer:?}"),
        }
        tokio::time::sleep(GUARD_RETRY).await;
    }
}

/// A parked page committed: keep the person's input off it.
pub(super) fn committed(app: &tauri::AppHandle) {
    if !with_panel_load(|s| s.is_parked()) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { let _ = step(&app, serde_json::json!({ "step": "guard", "on": true }), 2_000).await; });
}

/// A parked page finished loading: a sign-in or challenge shows it at once.
pub(super) fn finished(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let job = serde_json::json!({ "step": "sign-in", "ms": SIGN_IN_PROBE_MS });
        let seen = step(&app, job, SIGN_IN_PROBE_MS + 3_000).await.is_ok_and(|a| a["signIn"] == true);
        if seen && with_panel_load(|s| s.sign_in_seen()) {
            reveal(&app, "sign-in");
        }
    });
}

/// A fill that puts something in began.
pub(super) fn fill_started() {
    with_panel_load(|s| s.fill_started());
}

/// That fill ended: reveal, unless it put the article in and another follows.
pub(super) fn fill_ended(app: &tauri::AppHandle, more: bool) {
    let next = more.then(next_navigation);
    if with_panel_load(|s| s.fill_ended(next)) {
        reveal(app, "fill");
    } else if let Some(token) = next {
        spawn_deadline(app.clone(), token);
    }
}

/// A new panel webview is added only once the shell has painted its loading
/// view in the slot. Parked or hidden, the webview shows whatever lies beneath
/// it, and beneath it is the shell: until the shell repaints, its old layout.
pub(crate) mod cover {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;
    use tokio::sync::oneshot;

    /// Longest a create waits for the shell. Past it the panel opens anyway.
    pub(crate) const CAP: Duration = Duration::from_millis(400);

    static SEQ: AtomicU32 = AtomicU32::new(0);
    static WAITING: Mutex<Option<(u32, oneshot::Sender<()>)>> = Mutex::new(None);

    fn waiting() -> std::sync::MutexGuard<'static, Option<(u32, oneshot::Sender<()>)>> {
        WAITING.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A token for the open about to be announced, and where its paint arrives.
    /// An earlier open still waiting is dropped.
    pub(crate) fn expect() -> (u32, oneshot::Receiver<()>) {
        let token = SEQ.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let (tx, rx) = oneshot::channel();
        *waiting() = Some((token, tx));
        (token, rx)
    }

    /// The shell painted the loading view for `token`. A late one is ignored.
    pub(crate) fn painted(token: u32) {
        let mut slot = waiting();
        if slot.as_ref().is_some_and(|(t, _)| *t == token) {
            if let Some((_, tx)) = slot.take() {
                let _ = tx.send(());
            }
        }
    }

    /// A close ends the open still waiting. `true` when there was one.
    pub(crate) fn drop_waiting() -> bool {
        waiting().take().is_some()
    }

    /// Runs `create` once the shell has painted or `cap` has passed, never on the
    /// main thread, where WebKit paints the shell. `None` when a close dropped the open.
    pub(crate) async fn then<T>(paint: oneshot::Receiver<()>, cap: Duration, create: impl FnOnce() -> T) -> Option<T> {
        match tokio::time::timeout(cap, paint).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return None,
            Err(_) => log::info!(target: "plugin", "[browser-panel] loading view not painted in {cap:?}; opening anyway"),
        }
        Some(create())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;

        // One global wait slot: the tests take turns.
        static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

        fn spawn_create(paint: oneshot::Receiver<()>) -> (Arc<AtomicBool>, tokio::task::JoinHandle<Option<()>>) {
            let created = Arc::new(AtomicBool::new(false));
            let flag = created.clone();
            let task = tokio::spawn(then(paint, CAP, move || flag.store(true, Ordering::SeqCst)));
            (created, task)
        }

        async fn settle() {
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
        }

        #[tokio::test(start_paused = true)]
        async fn the_webview_is_added_only_after_the_shell_paints() {
            let _turn = SERIAL.lock().await;
            let (token, paint) = expect();
            let (created, task) = spawn_create(paint);
            tokio::time::advance(CAP / 2).await;
            settle().await;
            assert!(!created.load(Ordering::SeqCst), "added before the loading view was painted");
            painted(token);
            assert_eq!(task.await.unwrap(), Some(()));
            assert!(created.load(Ordering::SeqCst));
        }

        #[tokio::test(start_paused = true)]
        async fn a_shell_that_never_paints_holds_the_open_only_to_the_cap() {
            let _turn = SERIAL.lock().await;
            let (_token, paint) = expect();
            let (created, task) = spawn_create(paint);
            tokio::time::advance(CAP - Duration::from_millis(1)).await;
            settle().await;
            assert!(!created.load(Ordering::SeqCst));
            tokio::time::advance(Duration::from_millis(2)).await;
            assert_eq!(task.await.unwrap(), Some(()));
            drop_waiting();
        }

        #[tokio::test(start_paused = true)]
        async fn a_paint_for_an_earlier_open_does_not_release_the_next() {
            let _turn = SERIAL.lock().await;
            let (first, first_paint) = expect();
            let (second, paint) = expect();
            let (created, task) = spawn_create(paint);
            painted(first);
            settle().await;
            assert!(!created.load(Ordering::SeqCst), "a stale paint released the open");
            assert!(first_paint.await.is_err(), "the replaced open is dropped");
            painted(second);
            assert_eq!(task.await.unwrap(), Some(()));
        }

        #[tokio::test(start_paused = true)]
        async fn a_close_while_waiting_adds_no_webview() {
            let _turn = SERIAL.lock().await;
            let (_token, paint) = expect();
            let (created, task) = spawn_create(paint);
            assert!(drop_waiting());
            assert_eq!(task.await.unwrap(), None);
            assert!(!created.load(Ordering::SeqCst));
            assert!(!drop_waiting(), "nothing left waiting");
        }
    }
}
