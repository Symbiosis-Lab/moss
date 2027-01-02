//! A panel opened to show its page only once the fill has put the article in:
//! kept out of sight with its page running, then revealed by the fill's end, a
//! deadline or a sign-in.

use std::time::Duration;

use moss_build::engine::app_host::PanelReveal;
use tauri::Manager;

use super::fill::step;
use super::{next_navigation, opener, with_panel_load, Deadline, PanelLoad, BROWSER_PANEL_LABEL};

/// How long a parked page waits for a fill to start.
const PARK_DEADLINE: Duration = Duration::from_secs(30);
/// How long a refused page keeps its input guard for the second fill the plugin may make.
const GUARD_DEADLINE: Duration = Duration::from_secs(20);
/// The longest a second fill keeps that guard, whether or not it answers.
const GUARD_FILL_LIMIT: Duration = Duration::from_secs(60);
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
    /// `held`: what kept a refused editor from being filled, in `fill_editor.js`'s fixed words.
    FillEnd { result: &'static str, placed: u64, missing: usize, at: &'static str, why: &'static str, held: &'static str, shape: String },
    /// One the editor ignored as a paste, so the host dropped it.
    Picture { number: usize, result: &'static str },
    /// One step of a picture through the editor's own control, and the ms it took.
    PictureStep { number: usize, step: &'static str, found: bool, ms: u64 },
    /// How the editor's body differs from what was pasted: lengths and the first difference's place, never text.
    Differs { half: &'static str, want: u64, have: u64, at: u64, node: String, lost: u64 },
    /// What the page showed at one point of a picture's control, as counts (`probe` in `fill_editor.js`).
    Probe { at: &'static str, n: [u64; 8] },
    /// How one picture's paste ended in the editor.
    Paste { number: usize, result: &'static str },
    /// The cover's own step, and whether the page showed what it needs.
    Cover { step: &'static str, found: bool },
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
            Self::FillEnd { result, placed, missing, at, why: "", .. } => write!(f, "fill-end result={result} placed={placed} missing={missing} at={at}"),
            Self::FillEnd { result, placed, missing, at, why, held: "", .. } => write!(f, "fill-end result={result} placed={placed} missing={missing} at={at} why={why}"),
            Self::FillEnd { result, placed, missing, at, why, held, shape } => write!(f, "fill-end result={result} placed={placed} missing={missing} at={at} why={why} held={held} shape={shape}"),
            Self::Picture { number, result } => write!(f, "picture number={number} result={result}"),
            Self::PictureStep { number, step, found, ms } => write!(f, "picture number={number} step={step} found={} ms={ms}", yes_no(*found)),
            Self::Differs { half, want, have, at, node, lost } => write!(f, "fill-diff half={half} want={want} have={have} at={at} node={node} lost={lost}"),
            Self::Probe { at, n } => write!(f, "probe at={at} figures={} dialog={} inputs={} files={} field={} confirms={} enabled={} own={}", n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7]),
            Self::Paste { number, result } => write!(f, "picture number={number} paste={result}"),
            Self::Cover { step, found } => write!(f, "cover step={step} found={}", yes_no(*found)),
            Self::CoverCutOff => write!(f, "cover result=cut-off"),
            Self::CoverLeftOpen => write!(f, "cover result=left-open"),
            Self::HandOver { dialog, editable } => write!(f, "hand-over guard=off dialog={} editable={}", yes_no(*dialog), yes_no(*editable)),
        }
    }
}

/// What kept an editor from being filled, in the script's fixed words.
pub(super) fn held_word(v: &serde_json::Value) -> &'static str {
    ["title", "body-text", "body-short", "body-node", "page-changed"].into_iter().find(|w| *v == *w).unwrap_or("")
}

/// The body's shape as the script writes it: tag names, `!` for a non-editable node, and a text length.
/// Checked again here, since the page can write its own answer: it carries no content.
pub(super) fn shape_word(v: &serde_json::Value) -> String {
    static SHAPE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^(?:[a-z0-9]{1,10}!?(?:,[a-z0-9]{1,10}!?){0,7})?/[0-9]{1,5}$").expect("shape grammar"));
    v.as_str().filter(|s| SHAPE.is_match(s)).map(str::to_owned).unwrap_or_default()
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
        let Ok(a) = answer else { return Self::FillEnd { result: "failed", placed: 0, missing: 0, at, why: "", held: "", shape: String::new() } };
        let result = ["filled", "refused", "no-editor"].into_iter().find(|r| a["result"] == *r).unwrap_or("other");
        let why = ["no-upload", "no-body", "no-change", "not-cleared", "differs", "cut", "threw"].into_iter().find(|w| a["why"] == *w).unwrap_or("");
        let held = held_word(&a["held"]);
        Self::FillEnd { result, placed: a["placed"].as_u64().unwrap_or(0), missing: a["missing"].as_array().map_or(0, Vec::len), at, why, held, shape: shape_word(&a["shape"]) }
    }

    /// The page's counts at `at` (`probe`'s answer, capped here since the page writes its own answer).
    pub(super) fn probe(at: &'static str, answer: &serde_json::Value) -> Self {
        let n = ["figures", "dialog", "inputs", "files", "field", "confirms", "enabled", "own"].map(|k| answer[k].as_u64().unwrap_or(0).min(999));
        Self::Probe { at, n }
    }

    /// The body's difference from the paste (`answer.diff` in `fill_editor.js`), re-checked here since the page writes its own answer.
    pub(super) fn differs(answer: &Result<serde_json::Value, String>) -> Option<Self> {
        static NODE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^[a-z0-9]{0,10}$").expect("node grammar"));
        let d = answer.as_ref().ok().map(|a| &a["diff"]).filter(|d| d.is_object())?;
        let half = ["text", "media"].into_iter().find(|h| d["half"] == *h)?;
        let n = |k: &str| d[k].as_u64().unwrap_or(0).min(99_999);
        let node = d["node"].as_str().filter(|s| NODE.is_match(s)).unwrap_or("").to_owned();
        Some(Self::Differs { half, want: n("want"), have: n("have"), at: n("at"), node, lost: n("lost") })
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
    spawn_deadline(app.clone(), id, PARK_DEADLINE);
}

impl super::PanelRecord {
    /// The park deadline `token` passed. A page that never came fails even while
    /// a fill runs: that fill has nothing to put the article in.
    pub(super) fn on_park_deadline(&mut self, token: u64) -> Deadline {
        let waits = matches!(self.load, PanelLoad::Parked { token: current, .. } | PanelLoad::Loading { navigation: Some(current) } if current == token);
        if waits && !self.identity.has_commit() { return self.fail_missing(); }
        if self.load.park_deadline(token) || self.load.reveal(token, false) { Deadline::Show } else { Deadline::Ignore }
    }

    /// Whether the fill that ended had no page, which ends the park.
    pub(super) fn fill_missed(&mut self) -> bool {
        !self.identity.has_commit() && self.load.fill_missed()
    }
}

fn spawn_deadline(app: tauri::AppHandle, token: u64, wait: Duration) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let on_main = app.clone();
        // Pages commit on the main thread: decided here, none can come between the decision and the message.
        let _ = app.run_on_main_thread(move || {
            let (guarded, outcome) = {
                let mut record = super::PANEL.lock().unwrap_or_else(|e| e.into_inner());
                (record.load.is_guarded(), record.on_park_deadline(token))
            };
            match outcome {
                Deadline::Ignore => {}
                Deadline::Retry { requested } => super::report_not_loaded(&on_main, requested),
                Deadline::Show if guarded => release(&on_main, "deadline"),
                Deadline::Show => reveal(&on_main, "deadline"),
            }
        });
    });
}

/// Show the parked page and take the loading view down.
fn reveal(app: &tauri::AppHandle, why: &'static str) {
    note(Line::Reveal(why));
    show(app);
    hand_over_page(app);
    crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelLoaded);
}

/// What a page kept guarded for a second fill says, in the app's language.
fn filling_line(app: &tauri::AppHandle) -> &'static str {
    use moss_build::i18n::AppLanguage::*;
    match crate::infra::app_config::ensure_language_detected(app) {
        En => "Still filling in your article\u{2026}",
        De => "Dein Artikel wird noch eingef\u{fc}gt\u{2026}",
        ZhHans => "\u{6b63}\u{5728}\u{586b}\u{5165}\u{4f60}\u{7684}\u{6587}\u{7ae0}\u{2026}",
        ZhHant => "\u{6b63}\u{5728}\u{586b}\u{5165}\u{4f60}\u{7684}\u{6587}\u{7ae0}\u{2026}",
    }
}

/// Show the parked page, input guard left on.
fn show(app: &tauri::AppHandle) {
    if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
        park(&webview, false);
        let _ = webview.show();
    }
}

fn hand_over_page(app: &tauri::AppHandle) {
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move { hand_over(&app2).await });
}

/// End a refused page's guard; the page is already showing.
fn release(app: &tauri::AppHandle, why: &'static str) {
    note(Line::Reveal(why));
    hand_over_page(app);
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
        let guarded = with_panel_load(|s| s.is_guarded());
        if seen && with_panel_load(|s| s.sign_in_seen()) {
            if guarded {
                release(&app, "sign-in");
            } else {
                reveal(&app, "sign-in");
            }
        }
    });
}

/// A fill that puts something in began.
pub(super) fn fill_started(app: &tauri::AppHandle) {
    if let Some(token) = with_panel_load(|s| {
        s.fill_started();
        s.guard_token()
    }) {
        tauri::async_runtime::spawn({
            let app = app.clone();
            async move {
                tokio::time::sleep(GUARD_FILL_LIMIT).await;
                if with_panel_load(|s| s.guard_limit(token)) {
                    release(&app, "limit");
                }
            }
        });
    }
}

/// That fill ended: reveal, unless it put the article in and another follows.
/// `refused`: the editor took no paste, so the page shows with its guard on until
/// the next fill ends; a page already so kept is released instead.
pub(super) fn fill_ended(app: &tauri::AppHandle, more: bool, refused: bool) {
    if super::PANEL.lock().unwrap_or_else(|e| e.into_inner()).fill_missed() {
        return;
    }
    let guarded = with_panel_load(|s| s.is_guarded());
    if refused && !guarded {
        let token = next_navigation();
        if with_panel_load(|s| s.fill_refused(token)) {
            note(Line::Reveal("refused"));
            show(app);
            let (app2, line) = (app.clone(), filling_line(app));
            tauri::async_runtime::spawn(async move {
                let job = serde_json::json!({ "step": "guard", "on": true, "sign": line });
                let _ = step(&app2, job, 2_000).await;
            });
            crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelLoaded);
            spawn_deadline(app.clone(), token, GUARD_DEADLINE);
            return;
        }
    }
    let next = (more && !guarded).then(next_navigation);
    if with_panel_load(|s| s.fill_ended(next)) {
        if guarded {
            release(app, "fill");
        } else {
            reveal(app, "fill");
        }
    } else if let Some(token) = next {
        spawn_deadline(app.clone(), token, PARK_DEADLINE);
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
