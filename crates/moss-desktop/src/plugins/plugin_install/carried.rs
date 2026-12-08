//! What the one question at open needs: the folder's answer, and the plugins
//! it carries that moss did not ship.

use std::path::Path;

use moss_build::plugins::Capability;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use crate::plugins::install::registry_client::enforce::{self, Refusal};
use crate::state::AppState;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct FolderTrust {
    /// `None` until the person answers. Trusted when nothing enforces trust.
    pub answer: Option<bool>,
    pub plugins: Vec<CarriedPlugin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CarriedPlugin {
    pub id: String,
    pub display_name: String,
    /// Publishing waits for a deploy plugin that is off.
    pub deploys: bool,
    /// Off until the folder is trusted. A plugin refused for another reason,
    /// or running, is not waiting.
    pub waiting: bool,
}

/// Reads the folder's answer first: for a folder never asked, that records the
/// answer the earlier per-plugin approvals settle, before any verdict reads it.
pub fn folder_trust(project_path: &str) -> FolderTrust {
    let folder = Path::new(project_path);
    let answer = enforce::folder_answer(folder);
    let mut plugins: Vec<CarriedPlugin> = enforce::carried(folder)
        .into_iter()
        .filter_map(|(dir, _)| {
            let manifest = crate::plugins::bundled::read_installed_manifest(&dir)?;
            Some(CarriedPlugin {
                id: dir.file_name()?.to_string_lossy().into_owned(),
                display_name: crate::plugins::registry::plugin_human_name(&manifest),
                deploys: manifest.has_capability(&Capability::Deploy),
                waiting: enforce::verdict(&manifest, &dir) == Some(Refusal::Untrusted),
            })
        })
        .collect();
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    FolderTrust { answer, plugins }
}

/// An install is the folder's answer when the folder was never asked and the
/// new plugin is the only one in it moss did not ship. Any other unasked case
/// is asked first by the catalog, which cancels the install on a no.
pub fn trust_on_first_install(project_path: &str, plugin_id: &str) {
    let folder = Path::new(project_path);
    if enforce::folder_answer(folder).is_some() {
        return;
    }
    let carried = enforce::carried(folder);
    let only_this = matches!(carried.as_slice(), [(dir, _)] if dir.file_name().is_some_and(|name| name == plugin_id));
    if only_this {
        if let Err(error) = enforce::set_folder_trust(folder, true) {
            log::warn!(target: "plugin", "could not record {project_path} as trusted: {error}");
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_folder_trust(state: State<'_, AppState>) -> Result<FolderTrust, String> {
    let project_path = state.require_project_path()?.to_string_lossy().into_owned();
    tokio::task::spawn_blocking(move || folder_trust(&project_path))
        .await
        .map_err(|e| format!("could not read this folder's plugins: {e}"))
}

#[cfg(test)]
#[path = "carried_tests.rs"]
mod tests;
