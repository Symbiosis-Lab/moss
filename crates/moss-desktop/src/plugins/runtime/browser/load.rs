//! The page script: it runs at document start and keeps the answers a page gets.
//! In the panel the engine reads them for a press. A draft's load is read in a
//! page of its own, opened out of sight beside the window, never the panel: it
//! takes no focus, shows nothing, fills nothing, and closes with its ask.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::Duration;

use moss_build::syndication::landing;
use moss_build::syndication::plan::ChannelInfo;
use moss_build::syndication::signals::{Answer, DraftCheck, On, Seen};
use serde_json::{json, Value};
use tauri::webview::PageLoadEvent;
use tauri::{LogicalPosition, LogicalSize, Manager};

use super::fill::{again_if_cut_off, run_in, LOAD_SETTLE};
use super::{popup, watch};
use super::write::{STATE_KEYS, STATE_VALUES};

/// The event name the panel's reader hears, new with each panel; `None`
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
    json!({ "panel": panel, "domains": domains, "press": press, "keys": STATE_KEYS, "values": STATE_VALUES })
}

/// The answers `c` declares for `on`, if it reads them.
fn answers(c: &ChannelInfo, on: On) -> Option<Vec<&Answer>> {
    let signals = c.spec.signals.as_ref().filter(|s| s.reads(on))?;
    Some(signals.answers.iter().filter(|a| a.on == on).collect())
}

/// One draft's page, from its request to its answers.
const PAGE_LIMIT: Duration = Duration::from_secs(40);
const ANSWER_MS: u64 = 20_000;
const MARGIN_MS: u64 = 5_000;

/// The page is out of sight: it takes no focus from the person and asks them nothing.
const STILL: &str = "HTMLElement.prototype.focus = window.focus = window.alert = function () {}; window.confirm = function () { return false; }; window.prompt = function () { return null; };";

/// Closes its webview when dropped, so a look that ends any way leaves no page.
struct Page(tauri::Webview);

impl Drop for Page {
    fn drop(&mut self) {
        let _ = crate::platform::close_webview(&self.0);
    }
}

/// What the network answers `draft`'s editor as it opens, read in a page of its
/// own. The page runs the reader of the load and no reader of a press, so
/// nothing it loads reaches the panel's watch.
pub(crate) async fn load_aside(app: &tauri::AppHandle, channel: &str, draft: DraftCheck) -> Option<Vec<Seen>> {
    let info = channels(app).remove(channel)?;
    let (host, path) = info.spec.signals.as_ref()?.editor()?;
    let answers = answers(&info, On::Load)?;
    let url = super::super::window::parse_browser_url(&draft.url).ok().filter(|u| draft.is_at(u.as_str()))?;
    let name = format!("moss-{}", uuid::Uuid::new_v4().simple());
    let label = format!("draft-{name}");
    let job = json!({ "panel": name, "domains": info.domains, "editor": { "host": host, "path": path, "domains": info.domains, "answers": answers } });
    let (commits, mut committed) = tokio::sync::mpsc::unbounded_channel();
    let builder = crate::system::window_controller::webview_builder(&label, tauri::WebviewUrl::External(url))
        .focused(false)
        .initialization_script_for_all_frames(STILL)
        .initialization_script(watch::page_script(&job))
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
        while !draft.is_at(&committed.recv().await?) {}
        let job = json!({ "step": "load-read", "panel": name, "id": draft.id, "ms": ANSWER_MS });
        let answer = again_if_cut_off(LOAD_SETTLE, || run_in(app, &label, job.clone(), ANSWER_MS + MARGIN_MS)).await.ok()?;
        serde_json::from_value(answer["seen"].clone()).ok()
    };
    tokio::time::timeout(PAGE_LIMIT, read).await.ok().flatten()
}
