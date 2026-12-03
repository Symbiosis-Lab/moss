//! A waiting draft's load: the network may have published it since moss last
//! saw it, so before a fill puts anything in, what the editor was answered as
//! it opened says how the draft stands. `watch_page.js` keeps those answers
//! from document start; the plugin declares which they are, and the engine's
//! [`DraftCheck`] reads them. The page can fake one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use moss_build::engine::app_host::FillError;
use moss_build::syndication::landing;
use moss_build::syndication::plan::ChannelInfo;
use moss_build::syndication::signals::{DraftCheck, On, Seen, Standing};
use serde_json::{json, Value};
use tauri::Manager;

use super::fill::{again_if_cut_off, step, EditorFill, LOAD_SETTLE};
use super::park::{self, Line};
use super::write::{STATE_KEYS, STATE_VALUES};
use super::{opener, watch};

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
    json!({ "panel": panel, "domains": domains, "editors": editors(channels.iter()), "keys": STATE_KEYS, "values": STATE_VALUES })
}

/// Each declared editor: its address, and its load's answers.
fn editors<'a>(channels: impl Iterator<Item = &'a ChannelInfo>) -> Vec<Value> {
    channels
        .filter_map(|c| {
            let signals = c.spec.signals.as_ref().filter(|s| s.reads(On::Load))?;
            let (host, path) = signals.editor()?;
            let answers: Vec<_> = signals.answers.iter().filter(|a| a.on == On::Load).collect();
            Some(json!({ "host": host, "path": path, "domains": c.domains, "answers": answers }))
        })
        .collect()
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
        Standing::NotSeen { .. } => Next::Leave(standing),
    }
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

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;
