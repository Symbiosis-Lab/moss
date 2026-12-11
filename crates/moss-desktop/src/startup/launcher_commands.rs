//! Tauri commands exposed to the launcher (persistent top-level window).
//!
//! Kept beside `launcher.rs` so the launcher's whole surface area
//! (window lifecycle, dispatch, IPC) lives in one folder. The commands are
//! thin: they delegate to `system::build_with_preview_window`, which mounts
//! the preview into the persistent `main` shell and — on success — hides the
//! launcher window (the launcher is never closed, only hidden).

/// Open the OS-native folder picker, then either open the picked folder in
/// the persistent shell (the launcher hides after the open succeeds) or — on
/// cancel — leave the launcher visible so the user can retry.
///
/// No dock-icon dance needed: the launcher window already holds Regular
/// activation policy via `show_launcher`. The picker sheets off this
/// (visible) launcher window.
///
/// Returns the picked folder path on success, or `None` if the user cancelled.
/// Errors only on IPC / window-creation failures, not user cancellation.
#[tauri::command]
#[specta::specta]
pub async fn launcher_pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let picked = crate::system::utils::pick_folder_dialog(
        &app,
        crate::infra::app_strings::app_t(
            crate::infra::app_config::app_language(),
            "picker_select_folder",
        ),
    )
    .await?;

    match picked {
        Some(path_str) => {
            // build_with_preview_window mounts the preview into the persistent
            // shell and hides the launcher window on success.
            crate::system::build_with_preview_window(&app, &path_str, None)
                .await
                .map_err(|e| format!("Failed to open folder: {e}"))?;
            Ok(Some(path_str))
        }
        None => {
            // User cancelled — leave the launcher visible so they can retry.
            Ok(None)
        }
    }
}

/// Open a site clicked in the launcher's site list (File → Open Recent opens
/// through `build_with_preview_window` directly). Behaves the same as a fresh pick: mounts
/// the preview into the persistent shell; the launcher hides on success.
#[tauri::command]
#[specta::specta]
pub async fn launcher_open_recent_folder(
    app: tauri::AppHandle,
    folder_path: String,
) -> Result<(), String> {
    if !std::path::Path::new(&folder_path).is_dir() {
        return Err(format!("Folder no longer exists: {folder_path}"));
    }
    crate::system::build_with_preview_window(&app, &folder_path, None)
        .await
        .map_err(|e| format!("Failed to open folder: {e}"))?;
    Ok(())
}

fn app_data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data directory: {e}"))
}

/// The launcher's site list: every site moss has opened here, newest first,
/// followed to where each lives now. Runs off the main thread: resolving
/// bookmarks touches the disk.
#[tauri::command]
#[specta::specta]
pub async fn launcher_list_sites(
    app: tauri::AppHandle,
) -> Result<Vec<crate::startup::recent_folders::SiteRow>, String> {
    use crate::startup::recent_folders::{is_scratch_path, list_sites_in_dir};
    use tauri::Manager;
    let dir = app_data_dir(&app)?;
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    let (rows, changed) = tauri::async_runtime::spawn_blocking(move || {
        list_sites_in_dir(&dir, &home, is_scratch_path)
    })
    .await
    .map_err(|e| format!("Listing sites failed: {e}"))?;
    if changed {
        crate::startup::recent_folders::site_list_changed(&app);
    }
    Ok(rows)
}

/// Take a site off the list (the folder itself is never touched) and say so
/// in a toast whose Undo puts it back.
#[tauri::command]
#[specta::specta]
pub fn launcher_remove_site(app: tauri::AppHandle, path: String) -> Result<(), String> {
    use crate::startup::recent_folders as sites;
    let Some(removed) = sites::remove_site_in_dir(&app_data_dir(&app)?, &path)? else {
        return Ok(());
    };
    let lang = crate::infra::app_config::app_language();
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    let toast = crate::system::utils::ToastPayload {
        actions: Some(vec![crate::system::utils::ToastAction::new(t("site_removed_undo"), sites::RESTORE_SITE_ACTION)]),
        dismissible: Some(true),
        ..crate::system::utils::ToastPayload::ack(t("site_removed").replace("{name}", &removed.name))
            .with_id("site-removed")
            .with_duration(6000)
    };
    sites::remember_removed(removed);
    sites::site_list_changed(&app);
    crate::system::feedback_router::present_toast_feedback(
        &app,
        crate::events::MossEvent::ShowToast(toast),
        true,
    );
    Ok(())
}

fn drop_inputs(
    app: &tauri::AppHandle,
    paths: Vec<String>,
) -> Result<(Vec<std::path::PathBuf>, Option<std::path::PathBuf>, std::path::PathBuf), String> {
    use tauri::Manager;
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    Ok((paths.into_iter().map(Into::into).collect(), crate::startup::open::open_site_root(app), home))
}

/// What a drop of `paths` would do, for the overlay shown while it is held.
#[tauri::command]
#[specta::specta]
pub async fn launcher_classify_drop(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<crate::startup::run_mode::DropVerdict, String> {
    let (paths, open_site, home) = drop_inputs(&app, paths)?;
    // Off the main thread: the walk upward stats every folder to home, which
    // on a network or File Provider path can take a while.
    tauri::async_runtime::spawn_blocking(move || {
        crate::startup::run_mode::classify_drop(&paths, open_site.as_deref(), &home)
    })
    .await
    .map_err(|e| format!("Classifying the drop failed: {e}"))
}

/// The site address a drag with no files carries (a link from a browser).
/// Sync, so it runs on the main thread where AppKit expects pasteboard reads.
#[tauri::command]
#[specta::specta]
pub fn launcher_drag_address() -> Option<String> {
    crate::platform::dragged_link().and_then(|text| crate::startup::deep_link::web_address(&text))
}

/// Act on a drop, by the same verdict the overlay showed. Folders open through
/// the one folder funnel (which re-roots a folder inside a site and asks the
/// nested-site question when it must); a Markdown file opens in the open
/// site's editor when it belongs to it, and on its own otherwise.
#[tauri::command]
#[specta::specta]
pub async fn launcher_open_drop(app: tauri::AppHandle, paths: Vec<String>) -> Result<(), String> {
    use crate::startup::run_mode::{classify_drop, DropVerdict};
    let (paths, open_site, home) = drop_inputs(&app, paths)?;
    let verdict = classify_drop(&paths, open_site.as_deref(), &home);
    let Some(path) = paths.first().map(|p| p.to_string_lossy().into_owned()) else {
        return Ok(());
    };
    match verdict {
        DropVerdict::Site { .. } | DropVerdict::InsideSite { .. } | DropVerdict::NewSite { .. } => {
            crate::system::build_with_preview_window(&app, &path, None)
                .await
                .map_err(|e| format!("Failed to open folder: {e}"))?;
        }
        DropVerdict::DocumentInOpenSite { .. } | DropVerdict::Document { .. } => {
            crate::startup::open::open_markdown(&app, path).await?;
        }
        DropVerdict::Unsupported { .. } | DropVerdict::Several { .. } => {}
    }
    Ok(())
}

/// How Locate… ended, for the launcher to say in its own words.
#[derive(serde::Serialize, serde::Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum LocateOutcome {
    Cancelled,
    /// The chosen folder is not a site and is not inside one.
    NotASite { name: String },
    Opened { path: String },
}

/// Locate… on a missing site: pick where it went, repair the entry in place,
/// then open the site. Only a site (or a folder inside one) is accepted.
#[tauri::command]
#[specta::specta]
pub async fn launcher_locate_site(
    app: tauri::AppHandle,
    old_path: String,
) -> Result<LocateOutcome, String> {
    use crate::startup::recent_folders as sites;
    use tauri::Manager;
    let name = std::path::Path::new(&old_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = crate::infra::app_strings::app_t(
        crate::infra::app_config::app_language(),
        "picker_locate_site",
    )
    .replace("{name}", &name);
    let Some(chosen) = crate::system::utils::pick_folder_dialog(&app, &title).await? else {
        return Ok(LocateOutcome::Cancelled);
    };
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    let chosen = std::path::PathBuf::from(chosen);
    let Some(root) = crate::startup::run_mode::site_root_of(&chosen, &home) else {
        return Ok(LocateOutcome::NotASite {
            name: chosen.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        });
    };
    let root = root.to_string_lossy().into_owned();
    sites::relocate_in_dir(&app_data_dir(&app)?, &old_path, &root)?;
    sites::site_list_changed(&app);
    crate::system::build_with_preview_window(&app, &root, None)
        .await
        .map_err(|e| format!("Failed to open folder: {e}"))?;
    Ok(LocateOutcome::Opened { path: root })
}

/// Why a new site cannot go where the save panel pointed. moss never deletes
/// or replaces anything there, even when the panel offered to.
#[derive(serde::Serialize, serde::Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum NewSiteRefusal {
    /// Something other than an empty folder already has this name.
    Exists { name: String },
    InsideSite { site: String },
}

/// Whether a new site may be made at `path`: a new name, or an empty folder,
/// that is not inside an existing site.
pub fn new_site_target(path: &std::path::Path, home: &std::path::Path) -> Result<(), NewSiteRefusal> {
    let name = || path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if path.exists() {
        let empty_dir = std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none());
        if !empty_dir {
            return Err(NewSiteRefusal::Exists { name: name() });
        }
    }
    if let Some(site) = crate::startup::run_mode::site_root_of(path.parent().unwrap_or(path), home) {
        return Err(NewSiteRefusal::InsideSite {
            site: site.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        });
    }
    Ok(())
}

/// Where the save panel starts: beside the newest site that is not inside
/// another, so the panel opens where sites already live and never inside one.
fn new_site_start_dir(app_data_dir: &std::path::Path, home: &std::path::Path) -> std::path::PathBuf {
    crate::startup::recent_folders::load_recent_folder_paths(app_data_dir)
        .iter()
        .filter_map(|p| std::path::Path::new(p).parent().map(std::path::Path::to_path_buf))
        .find(|parent| parent.is_dir() && crate::startup::run_mode::site_root_of(parent, home).is_none())
        .unwrap_or_else(|| home.to_path_buf())
}

/// The folder New from starter just made, so the editor opens the starter
/// picker on it instead of the four empty-folder cards. Keyed by folder, so it
/// can only ever apply to the folder it was set for, and only once.
static PENDING_STARTER_PICKER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn set_pending_starter_picker(folder: Option<String>) {
    *PENDING_STARTER_PICKER.lock().unwrap() = folder;
}

/// Asked by the editor when it shows an empty folder: should the starter
/// picker open straight away?
#[tauri::command]
#[specta::specta]
pub fn take_pending_starter_picker(folder_path: String) -> bool {
    let mut pending = PENDING_STARTER_PICKER.lock().unwrap();
    let matches = pending.as_deref().is_some_and(|p| {
        crate::vault::paths::VaultRoot::resolve(p).as_str()
            == crate::vault::paths::VaultRoot::resolve(&folder_path).as_str()
    });
    if matches {
        *pending = None;
    }
    matches
}

/// How New from starter ended, for the launcher to say in its own words.
#[derive(serde::Serialize, serde::Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum NewSiteOutcome {
    Cancelled,
    Refused { refusal: NewSiteRefusal },
    Opened { path: String },
}

/// From an existing site: name the folder the import goes into, without
/// creating or opening it.
#[tauri::command]
#[specta::specta]
pub async fn launcher_pick_import_target(app: tauri::AppHandle) -> Result<Option<String>, String> {
    pick_site_folder(app, "import_site_panel_message").await
}

/// The save panel both flows share; `message_key` says what the flow does next.
async fn pick_site_folder(app: tauri::AppHandle, message_key: &str) -> Result<Option<String>, String> {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    let lang = crate::infra::app_config::app_language();
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_directory(new_site_start_dir(&app_data_dir(&app)?, &home))
        .set_title(t(message_key))
        .set_file_name(t("new_site_default_name"))
        .set_can_create_directories(true);
    if let Some(ref win) = app.get_webview_window(crate::startup::launcher::LAUNCHER_LABEL) {
        if win.is_visible().unwrap_or(false) {
            // allow:dialog-parent visible launcher window only
            builder = builder.set_parent(win);
        }
    }
    builder.save_file(move |path| {
        let _ = sender.send(path);
    });
    let Some(picked) = receiver.await.ok().flatten() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// New from starter…: the save panel names the site and where it goes; moss
/// makes the folder and opens it on the starter picker.
#[tauri::command]
#[specta::specta]
pub async fn launcher_new_site(app: tauri::AppHandle) -> Result<NewSiteOutcome, String> {
    use tauri::Manager;
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    let Some(folder) = pick_site_folder(app.clone(), "new_site_panel_message").await? else {
        return Ok(NewSiteOutcome::Cancelled);
    };
    let path = std::path::PathBuf::from(folder);
    if let Err(refusal) = new_site_target(&path, &home) {
        return Ok(NewSiteOutcome::Refused { refusal });
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("Could not make the folder: {e}"))?;
    let folder = path.to_string_lossy().into_owned();
    set_pending_starter_picker(Some(folder.clone()));
    if let Err(e) = crate::system::build_with_preview_window(&app, &folder, None).await {
        set_pending_starter_picker(None);
        return Err(format!("Failed to open folder: {e}"));
    }
    Ok(NewSiteOutcome::Opened { path: folder })
}

/// Show in Finder for a listed site. Only a path on the list is revealed.
#[tauri::command]
#[specta::specta]
pub fn launcher_reveal_site(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let listed = crate::startup::recent_folders::load_recent_folder_paths(&app_data_dir(&app)?);
    if !listed.contains(&path) {
        return Err("Not a listed site".to_string());
    }
    crate::editor::commands::reveal_path(std::path::Path::new(&path))
}

/// Read + clear the "open App Settings" flag (set by `show_launcher_window`
/// when the launcher is surfaced via tray / app-menu Settings). The launcher
/// calls this on its own init — a race-free pull.
#[tauri::command]
#[specta::specta]
pub fn launcher_take_pending_settings() -> bool {
    crate::system::window_controller::take_pending_launcher_settings()
}

/// Surface the persistent launcher window without opening App Settings.
/// Used by the cloud-download waiting screen's "Choose a different folder"
/// action —
/// the one frontend-reachable path to `show_launcher_window`, which is
/// otherwise only called from tray/app-menu Rust code.
#[tauri::command]
#[specta::specta]
pub fn show_launcher(app: tauri::AppHandle) -> Result<(), String> {
    crate::system::window_controller::show_launcher_window(&app, false)
}

/// Front the launcher with its App Settings form open — the same dispatch the
/// tray and app-menu "Settings" use (`startup::launcher::open_app_settings`),
/// made frontend-invocable for the settings modal's "App Settings" button
/// (the modal is purely This Site; one quiet pointer to the app-scope
/// surface, never a second host).
#[tauri::command]
#[specta::specta]
pub fn open_app_settings(app: tauri::AppHandle) {
    crate::startup::launcher::open_app_settings(&app);
}

/// App Settings' About section, drawn off macOS, where no app menu holds
/// these items. Worded from the menu's own strings.
#[derive(serde::Serialize, specta::Type, Debug, Clone)]
pub struct AboutSection {
    pub about: String,
    pub name: String,
    pub version: String,
    pub shortcuts: String,
    /// Sent back through `toast_action`, like a toast button.
    pub check: crate::system::utils::ToastAction,
    pub quit: crate::system::utils::ToastAction,
}

#[tauri::command]
#[specta::specta]
pub fn about_section(app: tauri::AppHandle) -> AboutSection {
    about_section_in(crate::infra::app_config::app_language(), &app.package_info().version.to_string())
}

fn about_section_in(lang: crate::infra::app_config::AppLanguage, running: &str) -> AboutSection {
    use crate::system::utils::ToastAction;
    let t = |key: &str| crate::infra::app_strings::app_t(lang, key);
    AboutSection {
        about: t("menu_about").into(),
        name: t("menu_app_name").into(),
        version: t("about_version").replace("{v}", running),
        shortcuts: t("menu_keyboard_shortcuts").into(),
        check: ToastAction::new(t("menu_check_updates"), crate::updater::feedback::RETRY_ACTION),
        quit: ToastAction::new(t("menu_quit"), crate::system::shutdown::QUIT_ACTION),
    }
}

/// E2E window-coordination probe, driven via the mcp
/// bridge (`execute_js` + `__TAURI_INTERNALS__.invoke`, global-stash pattern).
/// NOT `#[specta::specta]` → never enters bindings.ts; registered only in
/// `generate_handler!`. Mutating actions are `#[cfg(debug_assertions)]`-gated.
///
/// Actions: `snapshot` (JSON state), `set_fullscreen` (arg "true"/"false"),
/// `open_app_settings` (the real tray/app-menu dispatch), `close_main` (the
/// real close-button path), `show_window` (the real tray Show Window path),
/// `show_launcher` (surface the persistent launcher window), `close_launcher`
/// (the launcher close-button path: hide + reconcile).
#[tauri::command]
pub fn e2e_window(app: tauri::AppHandle, action: String, arg: Option<String>) -> Result<String, String> {
    #[cfg(not(debug_assertions))]
    {
        let _ = (app, action, arg);
        Err("e2e_window is disabled in release builds".to_string())
    }
    #[cfg(debug_assertions)]
    {
        use tauri::Manager;
        match action.as_str() {
            "snapshot" => Ok(window_snapshot(&app)),
            "set_fullscreen" => {
                let on = arg.as_deref() == Some("true");
                if let Some(w) = app.get_window("main") {
                    let _ = w.set_fullscreen(on);
                }
                Ok("ok".to_string())
            }
            "open_app_settings" => {
                crate::startup::launcher::open_app_settings(&app);
                Ok("ok".to_string())
            }
            "close_main" => {
                crate::system::shutdown::begin_shutdown(
                    &app,
                    crate::system::shutdown::ShutdownOutcome::WorkspaceClose,
                );
                Ok("ok".to_string())
            }
            "show_window" => {
                crate::startup::bringup::bring_moss_to_front(&app);
                Ok("ok".to_string())
            }
            "show_launcher" => {
                crate::system::window_controller::show_launcher_window(&app, false)?;
                Ok(window_snapshot(&app))
            }
            "close_launcher" => {
                // The close-button path: hide + reconcile (never the funnel).
                if let Some(w) = app.get_webview_window("launcher") {
                    let _ = w.hide();
                }
                crate::system::window_controller::reconcile_activation_policy(&app);
                Ok(window_snapshot(&app))
            }
            other => Err(format!("unknown e2e_window action: {other}")),
        }
    }
}

/// JSON snapshot of the window-coordination state, as a string for the debug
/// CLI. The shape lives in `system::main_window` — one definition, shared with
/// the `DIAGNOSTIC SUMMARY` of a "Send Logs" upload, so the state a developer
/// reads here and the state a user's ticket reports can never drift.
#[cfg(debug_assertions)]
fn window_snapshot(app: &tauri::AppHandle) -> String {
    crate::system::main_window::window_snapshot(app).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests pass this folder as `home`, so a `.moss/` above it on the
    /// machine running them (a real home's cache under Wine) is never found.
    fn tmp() -> tempfile::TempDir {
        let base = std::env::current_dir().unwrap().join("target/test-tmp/new-site");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::TempDir::new_in(&base).unwrap()
    }

    #[test]
    fn new_site_target_accepts_a_new_name_or_an_empty_folder() {
        let t = tmp();
        let home = t.path().to_path_buf();
        assert_eq!(new_site_target(&t.path().join("Untitled site"), &home), Ok(()));
        std::fs::create_dir(t.path().join("empty")).unwrap();
        assert_eq!(new_site_target(&t.path().join("empty"), &home), Ok(()));
    }

    #[test]
    fn new_site_target_refuses_a_non_empty_folder_or_a_file() {
        let t = tmp();
        let home = t.path().to_path_buf();
        std::fs::create_dir(t.path().join("full")).unwrap();
        std::fs::write(t.path().join("full/notes.md"), "#").unwrap();
        std::fs::write(t.path().join("a-file"), "x").unwrap();
        assert_eq!(new_site_target(&t.path().join("full"), &home), Err(NewSiteRefusal::Exists { name: "full".into() }));
        assert_eq!(new_site_target(&t.path().join("a-file"), &home), Err(NewSiteRefusal::Exists { name: "a-file".into() }));
    }

    #[test]
    fn new_site_target_refuses_inside_a_site() {
        let t = tmp();
        let home = t.path().to_path_buf();
        std::fs::create_dir_all(t.path().join("Garden/.moss")).unwrap();
        assert_eq!(
            new_site_target(&t.path().join("Garden/new"), &home),
            Err(NewSiteRefusal::InsideSite { site: "Garden".into() })
        );
    }

    /// Every label is worded in every language, and the two buttons send keys
    /// `toast_action` runs.
    #[test]
    fn the_about_section_is_worded_and_its_buttons_run() {
        use crate::infra::app_config::AppLanguage;
        for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
            let s = about_section_in(lang, "1.2.3");
            for text in [&s.about, &s.name, &s.version, &s.shortcuts, &s.check.label, &s.quit.label] {
                assert!(!text.is_empty() && !text.contains('_') && !text.contains('{'), "{lang:?}: {text}");
            }
            assert!(s.version.contains("1.2.3"), "{lang:?}: {}", s.version);
        }
        let s = about_section_in(AppLanguage::En, "1.2.3");
        assert_eq!((s.check.event.as_str(), s.quit.event.as_str()), ("update:check", "app:quit"));
    }

    #[test]
    fn the_starter_picker_intent_is_for_one_folder_once() {
        set_pending_starter_picker(Some("/a/new".into()));
        assert!(!take_pending_starter_picker("/a/other".into()));
        assert!(take_pending_starter_picker("/a/new".into()));
        assert!(!take_pending_starter_picker("/a/new".into()));
    }
}
