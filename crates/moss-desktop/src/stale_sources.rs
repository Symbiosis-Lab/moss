//! Unresolved inputs of the selected sealed generation, for the publish gate.
//!
//! A later provider arrival does not repair an earlier generation. The
//! manifest's attempt evidence is the same evidence the public publish gate
//! consumes, so this command must not query the live cloud sweep.

use crate::infra::state::AppState;
use moss_build::moss_paths::MossPaths;

async fn selected_unresolved_inputs(state: &AppState) -> Result<Vec<String>, String> {
    let folder = state.require_project_path()?;
    let paths = MossPaths::new(&folder);
    let sealed = state.current_sealed_manifest.lock().await.clone()
        .ok_or("No sealed build is ready for publishing")?;

    if sealed.input_evidence().is_none() {
        return Err("The selected build has no input-readiness evidence".into());
    }
    // The slot is process-wide and survives folder switches. Identical
    // content can produce the same generation ID in two folders, so the
    // directory alone cannot prove ownership. The frozen evidence root can.
    if !sealed.belongs_to(&folder) || !paths.generation_dir(sealed.generation_id()).is_dir() {
        return Err("No sealed build is ready for the active folder".into());
    }
    Ok(sealed.unresolved_inputs())
}

/// Return every unresolved source of the selected sealed build. An empty list
/// means that this generation's input evidence is complete.
#[tauri::command]
#[specta::specta]
pub async fn list_stale_sources(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    selected_unresolved_inputs(&state).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_build::build::manifest::PendingManifest;
    use moss_build::types::content::SiteHashes;

    #[tokio::test]
    async fn missing_or_other_folder_seal_is_not_a_clean_answer() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let state = AppState::new();
        state.set_project(first.path().to_path_buf());
        assert!(selected_unresolved_inputs(&state).await.is_err());

        let sealed = PendingManifest::new(SiteHashes::default()).seal();
        std::fs::create_dir_all(MossPaths::new(first.path()).generation_dir(sealed.generation_id())).unwrap();
        *state.current_sealed_manifest.lock().await = Some(sealed);
        state.set_project(second.path().to_path_buf());
        assert!(selected_unresolved_inputs(&state).await.is_err());
    }
}
