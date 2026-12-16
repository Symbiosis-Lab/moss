//! moss-api `fillEditor`: what a fill puts where, and the host steps around
//! moss's one fill script (the cover, a native click, the script itself).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use moss_build::engine::app_host::FillError;
use tauri::Manager;

pub mod pictures;

use super::park::{self, Line};
use super::{with_panel_load, BROWSER_PANEL_LABEL};

/// moss-api `fillEditor`: moss's fixed fill script, given a plugin's data only.
pub(super) const FILL_SCRIPT: &str = include_str!("fill/fill_editor.js");

/// Time for a native click to reach the page before the next step looks.
const CLICK_SETTLE: Duration = Duration::from_millis(300);
const EDITOR_MS: u32 = 20_000;
const PICTURE_MS: u32 = 15_000;
const PASTED_PICTURES_MS: u64 = 15_000;
/// The click in the editor looks briefly; the fill script does the real wait.
const BODY_CLICK_MS: u64 = 2_000;
const COVER_OPEN_MS: u64 = 10_000;
/// The control was just seen.
const CLICK_AGAIN_MS: u64 = 1_000;
const COVER_FIELD_MS: u64 = 5_000;
/// The control that confirms can wait for the picture's preview.
const COVER_PREVIEW_MS: u64 = 15_000;
const COVER_DONE_MS: u64 = 20_000;
/// Time for a page that cut a script off to finish loading.
pub(super) const LOAD_SETTLE: Duration = Duration::from_millis(1_500);
const RELOAD_MS: u64 = 15_000;
/// Beyond a step's own wait, for the script call around it.
const STEP_MARGIN_MS: u64 = 5_000;

/// What `fillEditor` puts where; mirrors moss-api's `EditorFill`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFill {
    pub editor: EditorFillTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The title an earlier fill of this draft put there, so a draft that holds it and nothing else is moss's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titled: Option<String>,
    /// The draft is the one this send made and its page has not been shown: nothing in its body is a person's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    pub parts: Vec<EditorFillPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<EditorFillRules>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_ms: Option<u32>,
    /// Another fill follows: a panel opened to show after its fill stays out of sight.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<EditorFillCover>,
}

/// An editor's own control that takes one picture: `open` it, give `field` the
/// picture, click `confirm`, and wait for one more `done`. Each is a CSS selector
/// or `text:<words>` (`control` in `fill_editor.js`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFillControl {
    pub open: String,
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    pub done: String,
}

/// The article's cover, placed through the editor's own control before the body.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFillCover {
    #[serde(flatten)]
    pub control: EditorFillControl,
    pub picture: EditorFillPicture,
}

/// The editor's elements on the network's page, as CSS selectors.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFillTarget {
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<String>,
    /// A file field that takes the pictures before the editor appears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<String>,
    /// The network keeps pasted pictures at addresses of its own, so one left at
    /// the site's address was not taken.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rehosts: bool,
    /// What the editor's addresses begin with. Nothing is put in anywhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Vec<String>>,
    /// The editor's own control for a picture at the caret, for an editor that
    /// only previews a pasted one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<EditorFillControl>,
}

impl EditorFillTarget {

    /// Whether `url` is the editor's, in the log's fixed words: the address names the account.
    fn at_word(&self, url: &str) -> &'static str {
        match &self.at {
            None => "unset",
            Some(at) if at.iter().any(|at| url.starts_with(at.as_str())) => "yes",
            Some(_) => "no",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(untagged)]
pub enum EditorFillPart {
    Html { html: String },
    Picture { picture: EditorFillPicture },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFillPicture {
    pub url: String,
    pub name: String,
    #[serde(rename = "type")]
    pub mime: String,
    pub base64: String,
}

/// Which of moss's reshapings the editor needs.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct EditorFillRules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headings: Option<HeadingsRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tables: Option<TablesRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<CodeRule>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum HeadingsRule { TwoLevels }

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum TablesRule { Rows }

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum CodeRule { Paragraphs }

impl EditorFill {
    pub(super) fn puts_in(&self) -> bool {
        self.title.is_some() || !self.parts.is_empty() || self.cover.is_some()
    }

    /// How long the page has to show its editor.
    pub(super) fn editor_ms(&self) -> u64 {
        u64::from(self.timeout_ms.unwrap_or(EDITOR_MS))
    }

    pub(super) fn pictures(&self) -> impl Iterator<Item = &EditorFillPicture> {
        self.parts.iter().filter_map(|p| match p {
            EditorFillPart::Picture { picture } => Some(picture),
            EditorFillPart::Html { .. } => None,
        })
    }
}

/// The fill script's time: the editor's wait, each picture's, the check of the
/// pictures after the paste (`HOST_MS` in `fill_editor.js`), and a margin for the
/// text. The cover's steps before it are timed on their own.
pub(crate) fn deadline(fill: &EditorFill) -> std::time::Duration {
    let (pictures, parts) = (fill.pictures().count() as u64, fill.parts.len() as u64);
    let ms = fill.editor_ms() + pictures * u64::from(fill.picture_ms.unwrap_or(PICTURE_MS)) + parts * 3_000 + PASTED_PICTURES_MS + 10_000;
    std::time::Duration::from_millis(ms).min(std::time::Duration::from_secs(15 * 60))
}

/// Run one script in moss's world of the panel.
pub(super) async fn run(app: &tauri::AppHandle, job: serde_json::Value, timeout_ms: u64) -> Result<serde_json::Value, String> {
    run_in(app, BROWSER_PANEL_LABEL, job, timeout_ms).await
}

/// [`run`] in the webview `label`.
pub(super) async fn run_in(app: &tauri::AppHandle, label: &str, job: serde_json::Value, timeout_ms: u64) -> Result<serde_json::Value, String> {
    let job = job.to_string();
    let (worker, label) = (app.clone(), label.to_string());
    let answer = tauri::async_runtime::spawn_blocking(move || {
        crate::platform::call_async_script(&worker, &label, FILL_SCRIPT, &job, Duration::from_millis(timeout_ms))
    })
    .await
    .map_err(|e| e.to_string())?;
    serde_json::from_str(&answer?).map_err(|e| format!("the editor's answer is not JSON: {e}"))
}

/// [`run`], and a parked panel gives the person's focus back after it, since a
/// script's `focus()` takes it.
pub(super) async fn step(app: &tauri::AppHandle, job: serde_json::Value, timeout_ms: u64) -> Result<serde_json::Value, String> {
    let answer = run(app, job, timeout_ms).await;
    if with_panel_load(|s| s.is_parked()) {
        if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
            park::park(&webview, true);
        }
    }
    answer
}

/// `job` with the editor's addresses, outside which the script finds nothing.
fn at_editor(fill: &EditorFill, mut job: serde_json::Value) -> serde_json::Value {
    if let Some(at) = &fill.editor.at {
        job["at"] = serde_json::json!(at);
    }
    job
}

/// [`step`] for a step of `fill`: every one goes through here.
async fn fill_step(app: &tauri::AppHandle, fill: &EditorFill, job: serde_json::Value, timeout_ms: u64) -> Result<serde_json::Value, String> {
    step(app, at_editor(fill, job), timeout_ms).await
}

/// Click `target` as the person would, once it appears within `ms`.
async fn click(app: &tauri::AppHandle, fill: &EditorFill, target: &str, ms: u64) -> Result<bool, String> {
    if !crate::platform::webview_parks() {
        let answer = fill_step(app, fill, serde_json::json!({ "step": "click", "target": target, "ms": ms }), ms + STEP_MARGIN_MS).await?;
        return Ok(answer["clicked"] == true);
    }
    let at = fill_step(app, fill, serde_json::json!({ "step": "locate", "target": target, "ms": ms }), ms + STEP_MARGIN_MS).await?;
    let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else { return Ok(false) };
    let webview = app.get_webview(BROWSER_PANEL_LABEL).ok_or("the panel closed")?;
    let _ = webview.with_webview(move |native| { crate::platform::click_webview(&native, x, y); });
    tokio::time::sleep(CLICK_SETTLE).await;
    Ok(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cover {
    Placed,
    /// The draft showed one before moss did anything.
    Kept,
    Blocked,
    Missing,
}

/// What held the page when the cover step found it blocked, for the refusal's answer and log.
static BLOCKED: std::sync::Mutex<(&'static str, String)> = std::sync::Mutex::new(("", String::new()));

fn blocked_by(answer: &serde_json::Value) {
    *BLOCKED.lock().unwrap_or_else(|e| e.into_inner()) = (park::held_word(&answer["held"]), park::shape_word(&answer["shape"]));
}

/// The editor's own cover control: open it, give its field the picture,
/// confirm, and wait until the editor shows the cover. A draft that shows one
/// already keeps it: its control to add one is gone. `bare` outlives a try that
/// is cut off: once a look found no cover, one that shows later is moss's.
async fn place_cover<S, C>(
    cover: &EditorFillCover,
    bare: &AtomicBool,
    step: impl Fn(serde_json::Value, u64) -> S,
    click: impl Fn(String, u64) -> C,
    note: impl Fn(&'static str, bool),
) -> Result<Cover, String>
where
    S: std::future::Future<Output = Result<serde_json::Value, String>>,
    C: std::future::Future<Output = Result<bool, String>>,
{
    let control = &cover.control;
    let first = serde_json::json!({ "step": "first", "targets": [control.done, control.open], "ms": COVER_OPEN_MS });
    let check = step(first, COVER_OPEN_MS + STEP_MARGIN_MS).await?;
    if check["first"] == 0 {
        note("already", true);
        return Ok(if bare.load(Ordering::Relaxed) { Cover::Placed } else { Cover::Kept });
    }
    if check["first"] != 1 {
        note("open", false);
        return Ok(Cover::Missing);
    }
    if check["safe"] != true {
        blocked_by(&check);
        return Ok(Cover::Blocked);
    }
    bare.store(true, Ordering::Relaxed);
    Ok(match through_control(control, &cover.picture, &step, &click, &note).await? {
        Ok(()) => Cover::Placed,
        Err("draft") => Cover::Blocked,
        Err(_) => Cover::Missing,
    })
}

/// One picture through the editor's own control: open it, give its field the
/// picture, confirm, and wait for one more `done` than before. `note` hears each
/// step as it ends, and whether it found what it needed; the answer names the
/// step that did not.
pub(super) async fn through_control<S, C>(
    control: &EditorFillControl,
    picture: &EditorFillPicture,
    step: &impl Fn(serde_json::Value, u64) -> S,
    click: &impl Fn(String, u64) -> C,
    note: &impl Fn(&'static str, bool),
) -> Result<Result<(), &'static str>, String>
where
    S: std::future::Future<Output = Result<serde_json::Value, String>>,
    C: std::future::Future<Output = Result<bool, String>>,
{
    let told = |step, found| {
        note(step, found);
        if found { Ok(()) } else { Err(step) }
    };
    let before = step(serde_json::json!({ "step": "count", "target": control.done }), STEP_MARGIN_MS).await?["count"].as_u64().unwrap_or(0);
    if let Err(step) = told("open", click(control.open.clone(), CLICK_AGAIN_MS).await?) {
        return Ok(Err(step));
    }
    let file = serde_json::json!({ "step": "file", "target": control.field, "ms": COVER_FIELD_MS, "picture": picture });
    let file = step(file, COVER_FIELD_MS + STEP_MARGIN_MS).await?;
    if file["blocked"] == true {
        blocked_by(&file);
        return Ok(Err("draft"));
    }
    if let Err(step) = told("file", file["placed"] == true) {
        return Ok(Err(step));
    }
    let looked = |at| async move {
        let probe = serde_json::json!({ "step": "probe", "target": control.done, "done": control.done, "field": control.field, "confirm": control.confirm });
        if let Ok(seen) = step(probe, STEP_MARGIN_MS).await { park::note(Line::probe(at, &seen)); }
    };
    looked("file").await;
    if let Some(confirm) = &control.confirm {
        if let Err(step) = told("confirm", click(confirm.clone(), COVER_PREVIEW_MS).await?) {
            return Ok(Err(step));
        }
        looked("confirm").await;
    }
    let done = serde_json::json!({ "step": "wait", "target": control.done, "than": before, "ms": COVER_DONE_MS });
    let found = step(done, COVER_DONE_MS + STEP_MARGIN_MS).await?["found"] == true;
    if !found { looked("end").await; }
    Ok(told("done", found))
}

/// A cover that failed can leave its dialog over the editor. Nothing is in the
/// page yet, so it starts again: no network's dialog has to be known to be closed.
async fn clear_cover(app: &tauri::AppHandle, fill: &EditorFill) {
    let state = || fill_step(app, fill, serde_json::json!({ "step": "state", "target": fill.editor.body }), STEP_MARGIN_MS);
    let Ok(before) = state().await else { return };
    if before["covered"] != true {
        return;
    }
    park::note(Line::CoverLeftOpen);
    if !app.get_webview(BROWSER_PANEL_LABEL).is_some_and(|webview| webview.reload().is_ok()) {
        return;
    }
    let until = tokio::time::Instant::now() + Duration::from_millis(RELOAD_MS);
    while tokio::time::Instant::now() < until {
        tokio::time::sleep(CLICK_SETTLE).await;
        if state().await.is_ok_and(|now| now["page"] != before["page"]) {
            return;
        }
    }
}

/// The fill's host steps around the one fill script: the cover, a real click
/// in the editor (some editors ignore a paste after `focus()` alone), then the
/// script. A fill that puts something in ends the park unless `more` follows
/// it, or the engine is about to close the page of an article that is out.
pub(super) async fn fill(app: &tauri::AppHandle, fill: &EditorFill, timeout: Duration) -> Result<serde_json::Value, FillError> {
    after_commit(super::panel_awaits_commit, COMMIT_LIMIT, COMMIT_POLL, fill_now(app, fill, timeout)).await
}

/// Time a fill gives the page it was asked for to commit before it goes on.
const COMMIT_LIMIT: Duration = Duration::from_secs(5);
const COMMIT_POLL: Duration = Duration::from_millis(50);

/// Run `first` once the panel's page has committed. A page opened in place keeps
/// the old document alive until then, and a script sent meanwhile dies with it,
/// unanswered, after the whole script timeout. A redirect still commits; a page
/// that never does is gone on from at `limit`, as before.
async fn after_commit<T>(awaiting: impl Fn() -> bool, limit: Duration, poll: Duration, first: impl std::future::Future<Output = T>) -> T {
    let until = tokio::time::Instant::now() + limit;
    while awaiting() && tokio::time::Instant::now() < until {
        tokio::time::sleep(poll).await;
    }
    first.await
}

async fn fill_now(app: &tauri::AppHandle, fill: &EditorFill, timeout: Duration) -> Result<serde_json::Value, FillError> {
    if !fill.puts_in() {
        return run_fill(app, fill, timeout).await.map_err(FillError::CutOff);
    }
    park::fill_started(app);
    park::note(Line::fill_start(fill));
    let answer = fill_steps(app, fill, timeout).await;
    let url = answer.as_ref().ok().and_then(|a| a["url"].as_str().map(str::to_owned)).or_else(super::panel_url);
    Line::pastes(&answer).into_iter().for_each(park::note);
    Line::differs(&answer).into_iter().for_each(park::note);
    park::note(Line::fill_end(&answer, fill.editor.at_word(&url.unwrap_or_default())));
    let answer = answer.map_err(FillError::CutOff);
    park::fill_ended(app, another_follows(&answer, fill.more), unchanged(&answer));
    answer
}

/// Whether the editor took no paste and the plugin may try once more.
fn unchanged(answer: &Result<serde_json::Value, FillError>) -> bool {
    answer.as_ref().is_ok_and(|a| a["result"] == "refused" && a["why"] == "no-change")
}

/// Whether the page is held for another step instead of shown: a fill that put the
/// article in and more follows.
fn another_follows(answer: &Result<serde_json::Value, FillError>, more: bool) -> bool {
    more && answer.as_ref().is_ok_and(|a| a["result"] == "filled")
}

/// Run `attempt`, and once more after `settle` when its script was cut off: a
/// page that commits while a step runs takes the script down with it, and the
/// panel must not be shown for that. WebKit answers the same for an exception
/// in the script, which then takes its time twice.
pub(super) async fn again_if_cut_off<T, F>(settle: Duration, attempt: impl Fn() -> F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    match attempt().await {
        Err(e) if e.starts_with(crate::platform::SCRIPT_FAILED) => {
            log::info!(target: "plugin", "[browser-panel] fill starts again: {e}");
            tokio::time::sleep(settle).await;
            attempt().await
        }
        answer => answer,
    }
}

async fn fill_steps(app: &tauri::AppHandle, fill: &EditorFill, timeout: Duration) -> Result<serde_json::Value, String> {
    let bare = AtomicBool::new(false);
    let cover = fill.cover.as_ref().map(|cover| || {
        place_cover(
            cover,
            &bare,
            |mut job, ms| {
                // Only the cover precedes the article. Check again at file handoff
                // in case the draft arrived while the dialog opened.
                if job["step"] == "first" || job["step"] == "file" {
                    job["editor"] = serde_json::json!(fill.editor);
                    job["done"] = serde_json::json!(cover.control.done);
                    job["titled"] = serde_json::json!(fill.titled);
                    job["fresh"] = serde_json::json!(fill.fresh);
                }
                fill_step(app, fill, job, ms)
            },
            |target, ms| async move { click(app, fill, &target, ms).await },
            |step, found| park::note(Line::Cover { step, found }),
        )
    });
    let answer = run_steps(LOAD_SETTLE, cover, || clear_cover(app, fill), || run_fill(app, fill, timeout), || park::note(Line::CoverCutOff)).await?;
    // Outside the steps that start again: a second text would go in over the pictures.
    let click = |target: String, ms| async move { click(app, fill, &target, ms).await };
    Ok(pictures::drop_left(fill, answer, |job, ms| fill_step(app, fill, job, ms), |drag| drag_file(app, drag), click, |number, result| park::note(Line::Picture { number, result }), |number, step, found, ms| park::note(Line::PictureStep { number, step, found, ms })).await)
}

async fn drag_file(app: &tauri::AppHandle, drag: crate::platform::FileDrag) {
    if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
        let _ = webview.with_webview(move |native| crate::platform::drag_webview(&native, drag));
    }
    tokio::time::sleep(pictures::DRAG_SETTLE).await;
}

/// The cover, then the text; each is tried again on its own, so a cut-off text
/// never places a second cover. A cover that failed is cleared away first.
async fn run_steps<C, K, T>(
    settle: Duration,
    cover: Option<impl Fn() -> C>,
    clear: impl Fn() -> K,
    text: impl Fn() -> T,
    cut_off: impl Fn(),
) -> Result<serde_json::Value, String>
where
    C: std::future::Future<Output = Result<Cover, String>>,
    K: std::future::Future<Output = ()>,
    T: std::future::Future<Output = Result<serde_json::Value, String>>,
{
    let cover = match cover {
        Some(place) => Some(again_if_cut_off(settle, place).await.unwrap_or_else(|_| {
            cut_off();
            Cover::Missing
        })),
        None => None,
    };
    if cover == Some(Cover::Blocked) {
        return Ok(serde_json::json!({
            "result": "refused", "why": "not-cleared", "placed": 0, "missing": [],
            "held": BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).0, "shape": BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).1,
            "url": super::panel_url().unwrap_or_default(), "cover": "missing"
        }));
    }
    if cover == Some(Cover::Missing) {
        clear().await;
    }
    let mut answer = again_if_cut_off(settle, text).await?;
    if let Some(cover) = cover {
        answer["cover"] = serde_json::json!(if cover == Cover::Missing { "missing" } else { "placed" });
        if cover == Cover::Kept {
            // Its own field: delivered plugins take any other word in `cover` for a missing one.
            answer["cover_kept"] = serde_json::json!(true);
        }
    }
    Ok(answer)
}

async fn run_fill(app: &tauri::AppHandle, fill: &EditorFill, timeout: Duration) -> Result<serde_json::Value, String> {
    if fill.editor.upload.is_none() && !fill.parts.is_empty() {
        click(app, fill, &fill.editor.body, BODY_CLICK_MS).await?;
    }
    let mut job = serde_json::to_value(fill).map_err(|e| e.to_string())?;
    job["drops"] = serde_json::json!(crate::platform::webview_parks());
    fill_step(app, fill, job, timeout.as_millis() as u64).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::cell::Cell;

    #[tokio::test]
    async fn a_fill_asked_before_the_new_page_commits_runs_after_it() {
        let committed = Cell::new(false);
        let polls = Cell::new(0);
        let awaiting = || {
            polls.set(polls.get() + 1);
            if polls.get() == 3 { committed.set(true); }
            !committed.get()
        };
        let ran_committed = after_commit(awaiting, Duration::from_secs(5), Duration::from_millis(1), async { committed.get() }).await;
        assert!(ran_committed, "the first script ran while the old document was still committed");
    }

    #[tokio::test]
    async fn a_page_that_never_commits_is_gone_on_from_at_the_limit() {
        let ran = after_commit(|| true, Duration::from_millis(20), Duration::from_millis(1), async { true }).await;
        assert!(ran);
    }

    #[test]
    fn a_page_opened_in_place_awaits_its_commit_until_one_arrives() {
        let mut identity = super::super::chrome::Identity::new();
        identity.instance = 1;
        assert!(!identity.awaits_commit(), "no page opened");
        identity.reset(true);
        assert!(identity.awaits_commit());
        assert!(identity.commit(1, "https://example.com/editor"));
        assert!(!identity.awaits_commit());
        identity.reset(true);
        assert!(identity.awaits_commit(), "the next page opened in place waits again");
    }

    fn cut_off() -> String {
        format!("{}: A JavaScript exception occurred", crate::platform::SCRIPT_FAILED)
    }

    /// Both steps' run counts, and the answer, when each step's first run ends as given.
    async fn runs(cover: Option<Result<Cover, String>>, text: Result<(), String>) -> (u32, u32, Result<serde_json::Value, String>) {
        let (covers, texts) = (Cell::new(0), Cell::new(0));
        let place = cover.map(|first| {
            let covers = &covers;
            move || {
                covers.set(covers.get() + 1);
                let answer = if covers.get() == 1 { first.clone() } else { Ok(Cover::Placed) };
                async move { answer }
            }
        });
        let answer = run_steps(Duration::ZERO, place, || async {}, || {
            texts.set(texts.get() + 1);
            let answer = if texts.get() == 1 { text.clone() } else { Ok(()) };
            async move { answer.map(|()| serde_json::json!({ "result": "filled" })) }
        }, || ()).await;
        (covers.get(), texts.get(), answer)
    }

    #[tokio::test]
    async fn a_text_cut_off_by_the_page_loading_starts_again_without_a_second_cover() {
        let (covers, texts, answer) = runs(Some(Ok(Cover::Placed)), Err(cut_off())).await;
        assert_eq!((covers, texts, answer.unwrap()), (1, 2, serde_json::json!({ "result": "filled", "cover": "placed" })));
    }

    #[tokio::test]
    async fn a_cover_cut_off_by_the_page_loading_starts_again() {
        let (covers, texts, answer) = runs(Some(Err(cut_off())), Ok(())).await;
        assert_eq!((covers, texts, answer.unwrap()["cover"].as_str()), (2, 1, Some("placed")));
    }

    #[tokio::test]
    async fn a_failed_cover_is_cleared_away_before_the_text_and_a_placed_one_is_not() {
        for (cover, steps) in [
            (Ok(Cover::Missing), "clear text "),
            (Ok(Cover::Blocked), ""),
            (Err("the panel closed".to_string()), "clear text "),
            (Ok(Cover::Placed), "text "),
            (Ok(Cover::Kept), "text "),
        ] {
            let order = std::cell::RefCell::new(String::new());
            let place = || async { cover.clone() };
            let text = || async { order.borrow_mut().push_str("text "); Ok(serde_json::json!({})) };
            run_steps(Duration::ZERO, Some(place), || async { order.borrow_mut().push_str("clear ") }, text, || ()).await.unwrap();
            assert_eq!(order.into_inner(), steps);
        }
    }

    fn cover_job() -> EditorFillCover {
        let picture = EditorFillPicture { url: String::new(), name: String::new(), mime: String::new(), base64: String::new() };
        let control = EditorFillControl { open: "open".into(), field: "file".into(), confirm: Some("confirm".into()), done: "done".into() };
        EditorFillCover { control, picture }
    }

    /// Places a cover on a page that shows its control at `first`, and lacks `missing`.
    async fn placed(first: i64, missing: &str) -> (Cover, String) {
        let cover = cover_job();
        let log = std::cell::RefCell::new(String::new());
        let started = AtomicBool::new(false);
        let answer = place_cover(
            &cover,
            &started,
            |job, _| async move {
                let there = job["target"] != missing;
                Ok(serde_json::json!({ "first": first, "safe": missing != "safe", "blocked": missing == "draft", "placed": there, "found": there }))
            },
            |target, _| async move { Ok(target != missing) },
            |step, found| log.borrow_mut().push_str(&format!("{} ", if found { step.to_string() } else { format!("no-{step}") })),
        );
        let placed = answer.await.unwrap();
        (placed, log.into_inner())
    }

    #[tokio::test]
    async fn a_cover_goes_through_its_steps_and_the_one_that_ends_it_is_told() {
        assert_eq!(placed(1, "").await, (Cover::Placed, "open file confirm done ".into()));
        assert_eq!(placed(-1, "open").await, (Cover::Missing, "no-open ".into()));
        assert_eq!(placed(1, "open").await, (Cover::Missing, "no-open ".into()));
        assert_eq!(placed(1, "file").await, (Cover::Missing, "open no-file ".into()));
        assert_eq!(placed(1, "confirm").await, (Cover::Missing, "open file no-confirm ".into()));
        assert_eq!(placed(1, "done").await, (Cover::Missing, "open file confirm no-done ".into()));
    }

    #[tokio::test]
    async fn a_draft_seen_before_or_during_a_cover_stops_the_fill() {
        assert_eq!(placed(1, "safe").await, (Cover::Blocked, "".into()));
        assert_eq!(placed(1, "draft").await, (Cover::Blocked, "open ".into()));
        let (covers, texts, answer) = runs(Some(Ok(Cover::Blocked)), Ok(())).await;
        assert_eq!((covers, texts, answer.unwrap()["result"].as_str()), (1, 0, Some("refused")));
    }

    #[tokio::test]
    async fn a_draft_that_shows_a_cover_keeps_it() {
        assert_eq!(placed(0, "").await, (Cover::Kept, "already ".into()));
    }

    /// The fill's answer on a draft that shows a cover or not, when its page cuts off `cut` once.
    async fn told_after_a_cut(shown: bool, cut: &str) -> String {
        let (job, bare, shown, cuts) = (cover_job(), AtomicBool::new(false), Cell::new(shown), Cell::new(0));
        let place = || {
            place_cover(
                &job,
                &bare,
                |job, _| {
                    let cut_now = job["step"] == cut && cuts.replace(cuts.get() + 1) == 0;
                    let answer = serde_json::json!({ "first": if shown.get() { 0 } else { 1 }, "safe": true, "placed": true, "found": shown.get() });
                    async move { if cut_now { Err(cut_off()) } else { Ok(answer) } }
                },
                |target, _| {
                    shown.set(shown.get() || target == "confirm");
                    async { Ok(true) }
                },
                |_, _| (),
            )
        };
        let answer = run_steps(Duration::ZERO, Some(place), || async {}, || async { Ok(serde_json::json!({})) }, || ()).await.unwrap();
        assert!(cuts.get() > 0, "the page never reached {cut}");
        answer.to_string()
    }

    #[tokio::test]
    async fn a_cover_is_kept_only_when_the_first_look_that_came_back_showed_it() {
        let (placed, kept) = (r#"{"cover":"placed"}"#, r#"{"cover":"placed","cover_kept":true}"#);
        assert_eq!(told_after_a_cut(false, "wait").await, placed, "moss had placed it when the page loaded again");
        assert_eq!(told_after_a_cut(true, "first").await, kept, "a look that was cut off pressed nothing");
        assert_eq!(told_after_a_cut(false, "first").await, placed);
    }

    #[test]
    fn a_step_carries_the_editors_addresses_and_the_log_says_only_whether_it_was_there() {
        let fill = |at: Value| serde_json::from_value::<EditorFill>(json!({ "editor": { "body": "#ed", "at": at }, "parts": [] })).unwrap();
        let (named, unset) = (fill(json!(["https://x.com/compose/articles"])), fill(Value::Null));
        let step = json!({ "step": "click" });
        assert_eq!(at_editor(&named, step.clone()), json!({ "step": "click", "at": ["https://x.com/compose/articles"] }));
        assert_eq!(at_editor(&unset, step.clone()), step);
        let word = |fill: &EditorFill, url| fill.editor.at_word(url);
        assert_eq!(word(&named, "https://x.com/compose/articles/edit/7"), "yes");
        assert_eq!(word(&named, "https://x.com/someone/article/7"), "no");
        assert_eq!(word(&unset, "https://x.com/compose/articles/edit/7"), "unset");
    }

    #[test]
    fn only_a_paste_that_changed_nothing_keeps_the_page_guarded() {
        let say = |v| unchanged(&Ok(v));
        assert!(say(json!({ "result": "refused", "why": "no-change" })));
        assert!(!say(json!({ "result": "refused", "why": "no-body" })));
        assert!(!say(json!({ "result": "filled" })));
        assert!(!unchanged(&Err(FillError::CutOff("x".into()))));
    }

    #[tokio::test]
    async fn any_other_answer_stands() {
        let (_, texts, answer) = runs(None, Err("the panel closed".into())).await;
        assert_eq!((texts, answer), (1, Err("the panel closed".into())));
        assert_eq!(runs(Some(Ok(Cover::Missing)), Ok(())).await.0, 1);
    }
}
