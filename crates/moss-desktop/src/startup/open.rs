//! Opening a target at startup — folder, folder-with-file, or document.
//!
//! The three `RunMode` arms that put something on screen for the user share one
//! home so the differences between them read side by side. All three are
//! fire-and-forget spawns: `run()`'s setup hook must return promptly, and there
//! is no surface to report an error to yet, so failures are logged.
//!
//! - [`start_preview`] — a folder becomes a site: build, server, watcher.
//! - [`start_edit`] — the same mount, then the editor on a file inside it.
//! - [`start_document`] — an OS-opened `.md` file: editor only.
//!
//! Lives in `startup/` rather than inline in `lib.rs`, which stays composition-only.

use crate::types::runtime::redact_home_dir;

/// Open an absolute path arriving from OUTSIDE the normal argv parse — the
/// single-instance plugin (a second double-click on Windows/Linux forwards
/// argv) and the macOS `RunEvent::Opened` handler (Finder delivers an Apple
/// Event, never argv) both land here. Routes through the same
/// [`run_mode::bare_path_target`] cold start uses, so no two entry points can
/// disagree about what a path means.
///
/// [`run_mode::bare_path_target`]: crate::startup::run_mode::bare_path_target
pub fn open_bare_path(app: &tauri::AppHandle, abs: &std::path::Path) {
    let mode = match crate::startup::run_mode::bare_path_target(abs) {
        Ok(Some(mode)) => mode,
        Ok(None) => {
            log::warn!(
                "⚠️ Ignoring forwarded path that names nothing on disk: {}",
                redact_home_dir(&abs.to_string_lossy())
            );
            return;
        }
        Err(e) => {
            log::error!("❌ Cannot open forwarded path: {}", e);
            return;
        }
    };
    dispatch_mode(app, mode, &abs.to_string_lossy());
}

/// The half of [`open_bare_path`] that acts on an already-resolved
/// [`RunMode`], shared with `startup::deep_link::handle_single_instance_args`
/// so a forwarded `preview`/`build`/`edit` argv on a warm instance and a bare
/// path on a cold one cannot disagree about what a resolved mode does.
/// `label` is only for the log lines below.
///
/// [`RunMode`]: crate::startup::run_mode::RunMode
pub fn dispatch_mode(app: &tauri::AppHandle, mode: crate::startup::run_mode::RunMode, label: &str) {
    use crate::startup::run_mode::RunMode;

    if let RunMode::Document { file_path } = mode {
        log::info!("Opening forwarded document {}", redact_home_dir(label));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = open_markdown(&app, file_path).await {
                log::error!("❌ {e}");
            }
        });
        return;
    }

    crate::startup::first_surface::claim();
    match mode {
        RunMode::Preview {
            folder_path,
            target_file,
        } => start_preview(app, folder_path, target_file),
        RunMode::Edit {
            folder_path,
            target_file,
        } => start_edit(app, folder_path, target_file),
        // `bare_path_target` and `deep_link::forwarded_mode` return only the
        // three above.
        _ => {}
    }
}

/// The macOS `RunEvent::Opened` handler: open the FIRST `file://` URL via
/// [`open_bare_path`]. First only — a Finder multi-select delivers several
/// URLs in one event, and N concurrent `start_document` spawns would race
/// over one shell (multi-document is deferred).
pub fn open_first_opened_url(app: &tauri::AppHandle, urls: &[tauri::Url]) {
    let paths = opened_urls_to_paths(urls);
    if paths.len() > 1 {
        log::warn!(
            "⚠️ {} files opened at once; opening the first only",
            paths.len()
        );
    }
    // A cold Finder launch delivers this event before `setup` has registered
    // `AppState`; opening then fails (no document flag, no window) and the file
    // is lost, so the user has to double-click a second time. Hold it until
    // `drain_deferred_opens` runs at the end of setup.
    let ready = tauri::Manager::try_state::<crate::infra::state::AppState>(app).is_some();
    if let Some(first) = route_opened(ready, paths) {
        open_bare_path(app, &first);
    }
}

/// Open the file a cold launch was started for, now that `setup` is done.
pub fn drain_deferred_opens(app: &tauri::AppHandle) {
    if let Some(first) = DEFERRED_OPENS.lock().unwrap().take() {
        open_bare_path(app, &first);
    }
}

static DEFERRED_OPENS: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);

/// The path to open right now, or `None` when there is none or the app is not
/// ready (the paths are then parked for [`drain_deferred_opens`]).
fn route_opened(ready: bool, paths: Vec<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    if ready {
        return paths.into_iter().next();
    }
    // First only, like the live path: a later event must not replace it.
    let mut held = DEFERRED_OPENS.lock().unwrap();
    if held.is_none() {
        *held = paths.into_iter().next();
    }
    None
}

/// `RunEvent::Opened` filter: the `file://` URLs, as paths. Skipping non-file
/// schemes is what keeps a `moss://` deep link handled exactly once — by the
/// deep-link plugin's `on_open_url` route — never twice. (`Url::to_file_path`
/// refuses non-file schemes, so the filter is the conversion itself.)
fn opened_urls_to_paths(urls: &[tauri::Url]) -> Vec<std::path::PathBuf> {
    urls.iter().filter_map(|u| u.to_file_path().ok()).collect()
}

/// Mount `folder_path` as a site. `target_file` (relative) navigates the
/// preview to a specific page; `then_edit` additionally opens that file in the
/// editor once the preview is up — the scriptable entrypoint for agent-driven
/// editor automation.
///
/// Editing waits for the mount because it reuses the exact preview startup: the
/// action panel overlays a live preview, so the preview must exist
/// first.
fn start_folder(
    app: &tauri::AppHandle,
    folder_path: String,
    target_file: Option<String>,
    then_edit: bool,
) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mounted =
            crate::system::build_with_preview_window(&app, &folder_path, target_file.as_deref())
                .await;
        if let Err(e) = mounted {
            log::error!("❌ Failed to open preview window: {}", e);
            return;
        }
        log::info!(
            "✅ Preview window opened for: {}",
            redact_home_dir(&folder_path)
        );

        if !then_edit {
            return;
        }
        // `open_editor` is the same command the Edit toolbar button invokes; it
        // wants an absolute path.
        let source_path = target_file.as_ref().map(|t| {
            std::path::Path::new(&folder_path)
                .join(t)
                .to_string_lossy()
                .to_string()
        });
        if let Err(e) =
            crate::editor::commands::open_editor(app.clone(), source_path, false, None).await
        {
            log::error!("❌ Failed to open editor on target: {}", e);
        }
    });
}

/// `moss preview <folder>` — build the folder and show the live site.
pub fn start_preview(app: &tauri::AppHandle, folder_path: String, target_file: Option<String>) {
    start_folder(app, folder_path, target_file, false);
}

/// `moss edit <folder> <file>` — as [`start_preview`], plus the editor on the
/// target file.
pub fn start_edit(app: &tauri::AppHandle, folder_path: String, target_file: Option<String>) {
    start_folder(app, folder_path, target_file, true);
}

/// `moss <file.md>` — open an editor on the file and nothing else: no
/// build, no preview server, no file watcher, and nothing written into the
/// containing folder.
///
/// **The absence is the mechanism.** `build_with_preview_window` does not run
/// the pipeline; it injects `__MOSS_BUILD_CONFIG__` into the *preview* webview
/// and the build starts frontend-side in `preview-manager.ts`. So declining to
/// mount a preview yields all three absences for free. There is no Rust-side
/// suppression here and no `PipelineConfig` "no build" arm — that would be the
/// routing fork that is kept out on purpose.
pub fn start_document(app: &tauri::AppHandle, file_path: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = open_document(&app, file_path).await {
            log::error!("❌ {e}");
        }
    });
}

/// Open a Markdown file wherever it belongs: in the open site's editor when the
/// file is inside that site, in place of the site when it is not, on its own
/// when nothing is open. A drop on the launcher and a file forwarded from the
/// OS both come here.
pub async fn open_markdown(app: &tauri::AppHandle, path: String) -> Result<(), String> {
    match open_site_root(app) {
        Some(site) if crate::startup::run_mode::in_site(std::path::Path::new(&path), &site) => {
            crate::editor::commands::open_editor(app.clone(), Some(path), false, None).await?;
            crate::system::window_controller::bring_to_front(app);
            crate::system::window_controller::hide_launcher_after_open(app);
        }
        Some(_) => switch_to_document(app, path).await?,
        None => {
            crate::startup::first_surface::claim();
            open_document(app, path).await?;
        }
    }
    Ok(())
}

/// The root of the site open in the main window, if one is live.
pub(crate) fn open_site_root(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    app.get_webview(crate::system::window_controller::PREVIEW_LABEL)?;
    app.try_state::<crate::infra::state::AppState>()?.project_path()
}

/// [`start_document`], awaited: resolves once the editor shows the file.
pub async fn open_document(app: &tauri::AppHandle, file_path: String) -> Result<(), String> {
    // Announce document mode BEFORE creating anything. The z-order guards
    // in `editor/panel.rs` and `plugins/runtime/window.rs` consult this to
    // allow a panel with no preview; setting it afterwards loses the race
    // and the panel silently refuses to mount.
    if let Some(state) = tauri::Manager::try_state::<crate::infra::state::AppState>(app) {
        state.set_document_file(Some(std::path::PathBuf::from(&file_path)));
    }

    let window = crate::system::window_controller::ensure_main_shell(app)
        .map_err(|e| format!("Failed to create shell for document: {e}"))?;
    // Every folder open titles the window; a document window is named for its file.
    let _ = window.set_title(&crate::system::utils::open::get_short_path(&file_path));

    // The editor does not care that there is no site behind the file
    // (it renders source, so it works pre-build and offline).
    crate::editor::commands::open_editor(app.clone(), Some(file_path.clone()), false, None)
        .await
        .map_err(|e| format!("Failed to open document: {e}"))?;

    // Full-width is the only layout a document window can wear, and the
    // panel creators (`create_action_panel_multiwebview`, `present_panel`)
    // already open it that way in document mode. Re-asserting the bounds
    // here is idempotent.
    crate::system::preview_tiling::apply_preview_placement(app);

    // `ensure_main_shell` builds the shell hidden ALWAYS — its contract is
    // that "the mount_* fns own the first show() AFTER sizing the content
    // child", and the only two `main.show()` sites are `mount_preview` and
    // `bring_to_front`. Document mode calls neither, so without this the
    // editor mounts into a window that is never shown: a successful launch
    // with zero visible windows. `bring_to_front` is the sanctioned site
    // and its content assert now passes, because the
    // panel exists by this point — which is also why this must follow
    // `open_editor` rather than precede it.
    crate::system::window_controller::bring_to_front(app);

    // A late open (the launcher's 400ms intent window already elapsed)
    // leaves the launcher on screen; the folder path hides it inside
    // `build_with_preview_window`, the document path must do it itself.
    // Ordering: main fronted first, THEN the launcher
    // hides. This also runs `reconcile_activation_policy` — which must
    // come after the show above: moss ships LSUIElement, and the policy is
    // derived from `is_visible()`, so reconciling against the hidden shell
    // would pin Accessory (no Dock tile, no menu bar).
    crate::system::window_controller::hide_launcher_after_open(app);

    log::info!("✅ Document opened: {}", redact_home_dir(&file_path));
    Ok(())
}

/// Open a document while a site is open: close the site the way the close
/// button does (its editor flushes first), then open the file on its own once
/// the site's preview is gone. Opening in place would leave the stale-flag
/// state [`dispatch_mode`] refuses. If the flush fails the site stays, and
/// the caller hears why.
pub async fn switch_to_document(app: &tauri::AppHandle, file_path: String) -> Result<(), String> {
    let closing = app.clone();
    app.run_on_main_thread(move || {
        crate::system::shutdown::begin_shutdown(
            &closing,
            crate::system::shutdown::ShutdownOutcome::WorkspaceClose,
        );
    })
    .map_err(|e| format!("Could not close the open site: {e}"))?;
    // The close is fire-and-forget (it flushes the editor first), so wait for
    // its last visible effect: the preview webview going away.
    for _ in 0..100 {
        if tauri::Manager::get_webview(app, crate::system::window_controller::PREVIEW_LABEL).is_none() {
            return open_document(app, file_path).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Err("The open site did not close, so the file was not opened.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `Opened` handler must keep `moss://` URLs out of the path route —
    /// they belong to the deep-link plugin, and feeding them here would handle
    /// a deep link twice. Percent-encoded (CJK) paths must decode, matching
    /// the deep-link decoder.
    #[test]
    fn opened_urls_keep_only_file_paths_and_decode_them() {
        let notes = std::env::temp_dir().join("notes.md");
        let cjk_note = std::env::temp_dir().join("\u{6f6e}\u{6c50}").join("note.md");
        let urls = vec![
            tauri::Url::from_file_path(&notes).unwrap(),
            tauri::Url::parse("moss://deploy?path=My%20Site").unwrap(),
            tauri::Url::from_file_path(&cjk_note).unwrap(),
            tauri::Url::parse("https://example.com/readme.md").unwrap(),
        ];
        let paths = opened_urls_to_paths(&urls);
        assert_eq!(paths, vec![notes, cjk_note]);
    }

    /// A file-open event that beats `setup` must wait, not be dropped: the
    /// cold-launch double-click opened nothing and needed a second one.
    #[test]
    fn an_open_before_setup_is_held_until_drained() {
        let note = std::path::PathBuf::from("/tmp/note.md");
        let later = std::path::PathBuf::from("/tmp/later.md");
        assert_eq!(route_opened(false, vec![note.clone()]), None);
        assert_eq!(route_opened(false, vec![later]), None);
        assert_eq!(DEFERRED_OPENS.lock().unwrap().take(), Some(note.clone()));
        assert_eq!(route_opened(true, vec![note.clone()]), Some(note));
        assert!(DEFERRED_OPENS.lock().unwrap().is_none());
    }
}
