//! Unresolved inputs of the selected sealed generation, for the publish gate.
//!
//! A later provider arrival does not repair an earlier generation. The
//! manifest's attempt evidence is the same evidence the public publish gate
//! consumes, so this command must not query the live cloud sweep.

use crate::system::folder_session::FolderSession;
use moss_build::moss_paths::MossPaths;

async fn selected_unresolved_inputs(session: &FolderSession) -> Result<Vec<String>, String> {
    let folder = session.folder.clone();
    let paths = MossPaths::new(&folder);
    let sealed = session.extension::<crate::infra::folder_state::DesktopFolderState>().current_sealed_manifest.lock().await.clone()
        .ok_or("No sealed build is ready for publishing")?;

    if sealed.input_evidence().is_none() {
        return Err("The selected build has no input-readiness evidence".into());
    }
    // Identical content can produce the same generation ID in two folders, so
    // the directory alone cannot prove ownership. The frozen evidence root can.
    if !sealed.belongs_to(&folder) || !paths.generation_dir(sealed.generation_id()).is_dir() {
        return Err("No sealed build is ready for the active folder".into());
    }
    Ok(sealed.unresolved_inputs())
}

/// Return every unresolved source of the selected sealed build. An empty list
/// means that this generation's input evidence is complete.
#[tauri::command]
#[specta::specta]
pub async fn list_stale_sources() -> Result<Vec<String>, String> {
    let session = crate::system::folder_session::registry().current()
        .ok_or(crate::vault::paths::NO_PROJECT_OPEN)?;
    selected_unresolved_inputs(&session).await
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
        let (first_session, second_session) = (FolderSession::new(first.path().to_path_buf()), FolderSession::new(second.path().to_path_buf()));
        assert!(selected_unresolved_inputs(&first_session).await.is_err());

        let sealed = PendingManifest::new(SiteHashes::default()).seal();
        std::fs::create_dir_all(MossPaths::new(first.path()).generation_dir(sealed.generation_id())).unwrap();
        *first_session.extension::<crate::infra::folder_state::DesktopFolderState>().current_sealed_manifest.lock().await = Some(sealed.clone());
        assert!(selected_unresolved_inputs(&second_session).await.is_err());

        // A seal carried into another folder's session does not belong to it.
        *second_session.extension::<crate::infra::folder_state::DesktopFolderState>().current_sealed_manifest.lock().await = Some(sealed);
        assert!(selected_unresolved_inputs(&second_session).await.is_err());
    }
}
