//! Tauri commands for `[editor] attachment_folder` — where dropped/pasted
//! images land.
//!
//! This file is the command layer and nothing else. The placement and
//! validation rules are pure path arithmetic and live in
//! [`moss_core::attachment`]; reading the value out of `.moss/config.toml`
//! lives beside the config accessor it wraps, in
//! `moss_build::build::site_config::load_attachment_folder`. The build asks
//! the same two questions from the other side of the crate boundary — which
//! is why neither answer is stated here.

use crate::state::AppState;
use moss_core::attachment::{site_wide_folder, validate_attachment_folder};
use std::path::Path;
use tauri::State;

/// Raw setting value for the Site settings tab ("" when unset/invalid).
#[tauri::command]
#[specta::specta]
pub fn get_attachment_folder_setting(state: State<'_, AppState>) -> Result<String, String> {
    let project_root = state.require_project_path()?;
    Ok(crate::build::site_config::load_attachment_folder(
        &project_root.to_string_lossy(),
    ))
}

/// What became of a folder the settings page asked to store.
#[derive(Debug, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentFolderSave {
    /// Written; `folder` is the stored string.
    Stored { folder: String },
    /// A site-wide folder that is not inside the site. Nothing was written.
    Outside,
}

/// Persist `[editor].attachment_folder` from what a person typed or picked.
/// `""` and `./name` are stored as given; anything else names a site-wide
/// folder and is stored as its path inside the site.
#[tauri::command]
#[specta::specta]
pub fn save_attachment_folder_setting(
    value: String,
    state: State<'_, AppState>,
) -> Result<AttachmentFolderSave, String> {
    save_attachment_folder(&state.require_project_path()?, &value)
}

/// Where the folder dialog opens: the stored site-wide folder when it exists,
/// else the site folder. A dialog given a missing folder opens wherever it
/// was last, which may be outside the site.
#[tauri::command]
#[specta::specta]
pub fn attachment_folder_dialog_start(state: State<'_, AppState>) -> Result<String, String> {
    Ok(dialog_start(&state.require_project_path()?).to_string_lossy().into_owned())
}

fn dialog_start(project_root: &Path) -> std::path::PathBuf {
    let stored = crate::build::site_config::load_attachment_folder(&project_root.to_string_lossy());
    let folder = project_root.join(&stored);
    if !stored.starts_with("./") && folder.is_dir() { folder } else { project_root.to_path_buf() }
}

fn save_attachment_folder(project_root: &Path, value: &str) -> Result<AttachmentFolderSave, String> {
    let folder = if value.is_empty() || value.starts_with("./") {
        validate_attachment_folder(value)?;
        value.to_string()
    } else {
        // A file dialog answers the resolved path (`/private/var/…` for a
        // site opened as `/var/…`), so both sides are resolved before the
        // string comparison.
        let resolved = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let root = resolved(project_root);
        let picked = if Path::new(value).is_absolute() { resolved(Path::new(value)) } else { value.into() };
        match site_wide_folder(&root.to_string_lossy(), &picked.to_string_lossy()) {
            Some(folder) => folder,
            None => return Ok(AttachmentFolderSave::Outside),
        }
    };
    crate::domain::config::save_editor_attachment_folder(&project_root.to_string_lossy(), &folder)?;
    Ok(AttachmentFolderSave::Stored { folder })
}

#[cfg(test)]
mod tests {
    use super::*;
    use AttachmentFolderSave::{Outside, Stored};

    fn stored(root: &Path) -> String {
        crate::build::site_config::load_attachment_folder(&root.to_string_lossy())
    }

    #[test]
    fn a_picked_folder_is_stored_as_its_path_inside_the_site() {
        let site = tempfile::tempdir().unwrap();
        // The dialog's answer is resolved; the site's own path here may not be.
        let picked = std::fs::canonicalize(site.path()).unwrap().join("media/photos");
        std::fs::create_dir_all(&picked).unwrap();
        let saved = save_attachment_folder(site.path(), &picked.to_string_lossy()).unwrap();
        assert_eq!(saved, Stored { folder: "media/photos".into() });
        assert_eq!(stored(site.path()), "media/photos");
    }

    #[test]
    fn a_folder_outside_the_site_is_refused_and_nothing_is_written() {
        let site = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        save_attachment_folder(site.path(), "Bilder").unwrap();
        for value in [elsewhere.path().to_string_lossy().as_ref(), site.path().to_string_lossy().as_ref(), "../x"] {
            assert_eq!(save_attachment_folder(site.path(), value), Ok(Outside), "{value}");
            assert_eq!(stored(site.path()), "Bilder", "{value}");
        }
    }

    #[test]
    fn the_dialog_opens_at_the_stored_folder_once_it_exists() {
        let site = tempfile::tempdir().unwrap();
        save_attachment_folder(site.path(), "Bilder").unwrap();
        assert_eq!(dialog_start(site.path()), site.path());
        std::fs::create_dir(site.path().join("Bilder")).unwrap();
        assert_eq!(dialog_start(site.path()), site.path().join("Bilder"));
        save_attachment_folder(site.path(), "./Bilder").unwrap();
        assert_eq!(dialog_start(site.path()), site.path());
    }

    #[test]
    fn next_to_the_page_and_a_subfolder_are_stored_as_given() {
        let site = tempfile::tempdir().unwrap();
        assert_eq!(save_attachment_folder(site.path(), "./assets"), Ok(Stored { folder: "./assets".into() }));
        assert_eq!(save_attachment_folder(site.path(), ""), Ok(Stored { folder: String::new() }));
        assert!(save_attachment_folder(site.path(), "./../x").is_err());
    }
}
