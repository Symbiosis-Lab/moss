//! What is left of the analytics event log after it crossed.
//!
//! The log itself — its storage layout, the atomic cursor, and the delta-sync
//! paging loop a publish runs — is `moss_build::vault::analytics`, because the publish body calls `sync_events` and the
//! open binary has to be able to reach it. Nothing about appending JSONL to a
//! folder was app-shaped.
//!
//! What did not cross is the app's side: the commands reading that log for
//! the Analytics panel, which need `AppState` to learn which folder is open,
//! and the callers of an analytics plugin's journey (the manager's), which go
//! through the app's own manager so the folder-trust gate holds.

use moss_build::plugins::manager::analytics::{read_visits, VISITS_FILE};
use moss_build::plugins::manager::part_call::{DailyCount, PartRefusal};

/// Tauri command: the locally-cached analytics events for the open project.
///
/// Returns the raw JSONL text; parsing and aggregation stay in the frontend,
/// which re-aggregates from these rows on every range and country filter
/// change. Only file *access* lives here.
///
/// Deliberately separate from `deploy::sync_analytics_events` rather than folded
/// into it: the panel paints from this local read *before* touching the network,
/// so folding the two would put a server round-trip in front of the first frame
/// — and on an offline or unauthorized site there would be no first frame at
/// all, which is the failure mode this path exists to avoid.
#[tauri::command]
#[specta::specta]
pub async fn read_analytics_events(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<String>, String> {
    let folder_path = state.require_project_path()?;
    moss_build::vault::analytics::read_local_events(&folder_path)
        .map_err(|e| format!("Failed to read analytics events: {e}"))
}

/// Keep `key` as `plugin`'s token (or use the one kept, when `None`) and
/// connect the site's analytics to it. Returns the site's id at the service.
#[tauri::command]
#[specta::specta]
pub async fn connect_analytics(app: tauri::AppHandle, folder_path: String, plugin: String, key: Option<String>) -> Result<String, PartRefusal> {
    let manager = crate::plugins::tauri_app_host::managers(&app).get_or_create(&folder_path).map_err(|message| PartRefusal::Failed { message })?;
    manager.connect_analytics(&plugin, key.as_deref()).await
}

/// Why the Analytics panel's sync read nothing: moss hosting could not be
/// reached, or the site's analytics plugin refused, in words for the person.
#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncFailure {
    Unreachable { message: String },
    Refused { words: String },
}

/// Read what the site's analytics plugin counted into the folder. `None` when
/// the site names no analytics plugin, so the caller reads moss hosting's log.
pub async fn read_from_plugin(app: &tauri::AppHandle, folder_path: &str) -> Option<Result<usize, String>> {
    let plugin = named_plugin(folder_path)?;
    let read = match crate::plugins::tauri_app_host::managers(app).get_or_create(folder_path) {
        Ok(manager) => manager.read_analytics().await,
        Err(message) => Err(PartRefusal::Failed { message }),
    };
    Some(read.map_err(|refusal| refusal.words(&plugin, None)))
}

/// The visits an analytics plugin counted, as kept in the folder.
#[tauri::command]
#[specta::specta]
pub async fn read_analytics_visits(state: tauri::State<'_, crate::state::AppState>) -> Result<Vec<DailyCount>, String> {
    let folder_path = state.require_project_path()?;
    let file = moss_build::moss_paths::MossPaths::from_project_str(&folder_path.to_string_lossy()).data_dir().join(VISITS_FILE);
    Ok(read_visits(&file))
}

/// The plugin the site's `[services.analytics]` names, if any.
#[tauri::command]
#[specta::specta]
pub async fn analytics_plugin(folder_path: String) -> Result<Option<String>, String> {
    Ok(named_plugin(&folder_path))
}

fn named_plugin(folder_path: &str) -> Option<String> {
    let services = moss_build::build::site_config::get_services_config(folder_path).ok()?;
    Some(services.analytics.as_ref()?.plugin()?.0.to_string())
}
