//! A waiting draft's load: the network may have published it since moss last
//! saw it, so before a fill puts anything in, what the editor was answered as
//! it opened says how the draft stands. `watch_page.js` keeps those answers
//! from document start; the plugin declares which they are, and the engine's
//! [`DraftCheck`] reads them. The page can fake one.
//!
//! Once a send is over, each draft it left in an editor is looked at once: the
//! author may have published it there. It is loaded in a webview of its own,
//! never the panel, so a look can't show a page, fill one or hold the panel.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use moss_build::engine::app_host::FillError;
use moss_build::syndication::found::{self, Left};
use moss_build::syndication::landing;
use moss_build::syndication::plan::ChannelInfo;
use moss_build::syndication::send::Sent;
use moss_build::syndication::signals::{Answer, DraftCheck, On, Seen, Standing};
use regex::Regex;
use serde_json::{json, Value};
use tauri::async_runtime::JoinHandle;
use tauri::webview::PageLoadEvent;
use tauri::{LogicalPosition, LogicalSize, Manager};

use super::fill::{again_if_cut_off, run_in, step, EditorFill, LOAD_SETTLE};
use super::park::{self, Line};
use super::write::{STATE_KEYS, STATE_VALUES};
use super::{opener, popup, watch};

const SAY_MS: u64 = 2_000;
/// Beyond the editor's own wait: `LOADED_MS` in `fill_editor.js`, and a margin.
const READ_MARGIN_MS: u64 = 8_000;

/// The event name the panel's load reader hears, new with each panel; `None`
/// where the folder has no channel.
static READER: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn reader() -> Option<String> {
    READER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The channels whose pages are read in the panel. One with no editor to fill
/// is among them: its page goes on to the network's, where the author publishes.
pub(super) fn channels(app: &tauri::AppHandle) -> BTreeMap<String, ChannelInfo> {
    let folder = app.try_state::<crate::state::AppState>().and_then(|s| s.require_project_path().ok());
    folder.filter(|_| crate::platform::FILLS_EDITORS).map(|f| landing::channels(&f)).unwrap_or_default()
}

/// The script a new panel runs at document start, if the folder has a channel.
pub(super) fn script(app: &tauri::AppHandle) -> Option<String> {
    let channels: Vec<_> = channels(app).into_values().collect();
    let name = (!channels.is_empty()).then(|| format!("moss-{}", uuid::Uuid::new_v4().simple()));
    READER.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&name);
    name.map(|panel| watch::page_script(&page_job(&panel, &channels)))
}

fn page_job(panel: &str, channels: &[ChannelInfo]) -> Value {
    let domains: BTreeSet<_> = channels.iter().flat_map(|c| &c.domains).collect();
    let press: Vec<_> = channels.iter().filter_map(|c| Some(json!({ "domains": c.domains, "answers": answers(c, On::Publish)? }))).collect();
    json!({ "panel": panel, "domains": domains, "editors": editors(channels.iter()), "press": press, "keys": STATE_KEYS, "values": STATE_VALUES })
}

/// Each declared editor: its address, and its load's answers.
fn editors<'a>(channels: impl Iterator<Item = &'a ChannelInfo>) -> Vec<Value> {
    channels
        .filter_map(|c| {
            let (host, path) = c.spec.signals.as_ref()?.editor()?;
            Some(json!({ "host": host, "path": path, "domains": c.domains, "answers": answers(c, On::Load)? }))
        })
        .collect()
}

/// The answers `c` declares for `on`, if it reads them.
fn answers(c: &ChannelInfo, on: On) -> Option<Vec<&Answer>> {
    let signals = c.spec.signals.as_ref().filter(|s| s.reads(on))?;
    Some(signals.answers.iter().filter(|a| a.on == on).collect())
}

fn waiting_draft(app: &tauri::AppHandle) -> Option<Arc<DraftCheck>> {
    crate::plugins::syndicate::open_manager(app)?.waiting_draft(&opener()?)
}

/// A page committed at `url`: its load is read on if it is the waiting draft's.
pub(super) fn committed(app: &tauri::AppHandle, url: &str) {
    let Some(panel) = reader() else { return };
    let (app, url) = (app.clone(), url.to_owned());
    tauri::async_runtime::spawn(async move {
        let say = if waiting_draft(&app).is_some_and(|d| d.is_at(&url)) { "load-hold" } else { "load-stop" };
        let job = json!({ "step": say, "panel": panel, "url": url });
        let _ = again_if_cut_off(Duration::from_millis(300), || step(&app, job.clone(), SAY_MS)).await;
    });
}

/// What a fill does with the draft its panel opened.
#[derive(Debug, PartialEq)]
enum Next {
    Fill,
    /// The same answer a fill gives there.
    NoEditor(Value),
    Leave(Standing),
}

/// No editor and no word that the article is out is a page to sign in on, or
/// one that never opened: the plugin knows what to do there.
fn next(answer: &Value, standing: Standing) -> Next {
    match standing {
        Standing::Published { .. } | Standing::Scheduled => Next::Leave(standing),
        _ if answer["editor"] != true => Next::NoEditor(super::no_editor_at(answer["url"].as_str().unwrap_or_default())),
        Standing::Draft => Next::Fill,
        Standing::NotSeen { .. } | Standing::Gone => Next::Leave(standing),
    }
}

/// The grammar `watch_page.js` writes in `shapeOf` and `shown`, checked again
/// here because the page can write its own answer: no query, token or address
/// gets into a log that may leave the computer.
static SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    let key = r"(?:\*?[A-Za-z_$]{1,40}(?:\[\])*|\?)";
    let path = format!(r"{key}(?:\.{key})*");
    Regex::new(&format!(r"^GET [A-Za-z0-9.-]{{1,253}}(?:/(?:[A-Za-z]{{1,40}}|\{{id\}}|\*)?)*(?:#{path}(?:,{path})*)?$")).expect("shape grammar")
});

/// The page's other GETs, as the page script shaped them.
fn others(answer: &Value) -> Vec<String> {
    let shape = |s: &str| s.len() <= 516 && SHAPE.is_match(s);
    let all = answer["others"].as_array().map(Vec::as_slice).unwrap_or_default();
    all.iter().filter_map(Value::as_str).filter(|s| shape(s)).take(12).map(str::to_owned).collect()
}

/// Before `fill` puts anything in: `Ok(None)` to go on, else its whole answer.
pub(super) async fn before_fill(app: &tauri::AppHandle, fill: &EditorFill) -> Result<Option<Value>, FillError> {
    let Some(draft) = waiting_draft(app) else { return Ok(None) };
    let panel = reader().unwrap_or_default();
    let ms = fill.editor_ms();
    let job = json!({ "step": "load-read", "panel": panel, "id": draft.id, "target": fill.editor.first(), "ms": ms });
    let answer = again_if_cut_off(LOAD_SETTLE, || step(app, job.clone(), ms + READ_MARGIN_MS)).await.map_err(FillError::NotRun)?;
    let seen: Vec<Seen> = serde_json::from_value(answer["seen"].clone()).unwrap_or_default();
    let standing = draft.standing(&seen);
    park::note(Line::Load(standing.clone()));
    if matches!(standing, Standing::NotSeen { .. }) {
        park::note(Line::LoadOthers(others(&answer)));
    }
    match next(&answer, standing) {
        Next::Fill => Ok(None),
        Next::NoEditor(answer) => Ok(Some(answer)),
        Next::Leave(standing) => {
            let stop = json!({ "step": "load-stop", "panel": panel, "url": answer["url"] });
            let _ = step(app, stop, SAY_MS).await;
            Err(FillError::Found(standing))
        }
    }
}

/// For all the drafts of one send.
const LIMIT: Duration = Duration::from_secs(90);
/// For one draft's page, from its request to its answers.
const PAGE_LIMIT: Duration = Duration::from_secs(40);
const ANSWER_MS: u64 = 20_000;
const MARGIN_MS: u64 = 5_000;

/// The page is out of sight: it takes no focus from the person and asks them nothing.
const STILL: &str = "HTMLElement.prototype.focus = window.focus = window.alert = function () {}; window.confirm = function () { return false; }; window.prompt = function () { return null; };";

static LOOK: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// End the look under way. It has ended, its webview closed, once the handle answers.
pub(crate) fn end_look() -> Option<JoinHandle<()>> {
    let look = LOOK.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    look.abort();
    Some(look)
}

/// Look at what a send of `folder` left; `said` hears each copy that is out.
pub(crate) fn look_after_send(app: &tauri::AppHandle, folder: String, site_url: String, left: Vec<Left>, said: tauri::ipc::Channel<Sent>) {
    let Some(manager) = crate::plugins::tauri_app_host::managers(app).get_existing(&folder) else { return };
    if left.is_empty() || super::panel_open(app) {
        return;
    }
    let app = app.clone();
    let look = tauri::async_runtime::spawn(async move {
        let all = async {
            for left in &left {
                let load = |draft| async { load_aside(&app, &left.channel, draft).await.unwrap_or_default() };
                if let Some(sent) = found::look(Path::new(&folder), &manager, left, &site_url, load).await {
                    let _ = said.send(sent);
                }
            }
        };
        let _ = tokio::time::timeout(LIMIT, all).await;
    });
    if let Some(last) = LOOK.lock().unwrap_or_else(|e| e.into_inner()).replace(look) {
        last.abort();
    }
}

struct Page(tauri::Webview);

impl Drop for Page {
    fn drop(&mut self) {
        let _ = crate::platform::close_webview(&self.0);
    }
}

/// What the network answers `draft`'s editor as it opens.
async fn load_aside(app: &tauri::AppHandle, channel: &str, draft: DraftCheck) -> Option<Vec<Seen>> {
    let info = channels(app).remove(channel)?;
    let url = super::super::window::parse_browser_url(&draft.url).ok().filter(|u| draft.is_at(u.as_str()))?;
    let name = format!("moss-{}", uuid::Uuid::new_v4().simple());
    let label = format!("draft-{name}");
    let (commits, mut committed) = tokio::sync::mpsc::unbounded_channel();
    let builder = crate::system::window_controller::webview_builder(&label, tauri::WebviewUrl::External(url))
        .focused(false)
        .initialization_script_for_all_frames(STILL)
        .initialization_script(watch::page_script(&page_job(&name, &[info])))
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Started) {
                let _ = commits.send(payload.url().to_string());
            }
        });
    let window = app.get_window("main")?;
    let (width, height) = crate::platform::content_logical_size(&window).ok()?;
    // Beside the window, not hidden: a hidden page's timers and frames stall.
    let _page = Page(window.add_child(popup::refuse(builder), LogicalPosition::new(-2.0 * width, 0.0), LogicalSize::new(width, height)).ok()?);
    let read = async {
        let url = loop {
            let at = committed.recv().await?;
            if draft.is_at(&at) {
                break at;
            }
        };
        let hold = json!({ "step": "load-hold", "panel": name, "url": url });
        let _ = again_if_cut_off(LOAD_SETTLE, || run_in(app, &label, hold.clone(), SAY_MS)).await;
        let job = json!({ "step": "load-read", "panel": name, "id": draft.id, "ms": ANSWER_MS });
        let answer = again_if_cut_off(LOAD_SETTLE, || run_in(app, &label, job.clone(), ANSWER_MS + MARGIN_MS)).await.ok()?;
        serde_json::from_value(answer["seen"].clone()).ok()
    };
    tokio::time::timeout(PAGE_LIMIT, read).await.ok().flatten()
}

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;
