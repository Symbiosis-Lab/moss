//! The GUI open flow: folder validation, window title, and
//! `build_with_preview_window` (ex `system/utils.rs`).

use super::{teardown_plugin_system, DividerState};
use crate::infra::app_config::AppLanguage;
use std::path::{Path, PathBuf};
use tauri::Emitter;
use tauri::Manager;

/// Extract the last two directory levels from a path for display purposes
///
/// Examples:
/// - "/Users/username/Documents/my-blog" -> "Documents/my-blog"
/// - "/home/user/projects" -> "user/projects"
/// - "/single" -> "single"
pub fn get_short_path(path: &str) -> String {
    let path_buf = std::path::Path::new(path);
    let components: Vec<_> = path_buf.components().collect();

    match components.len() {
        0 => "Unknown".to_string(),
        1 => path_buf
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown")
            .to_string(),
        _ => {
            let last_two: Vec<String> = components
                .iter()
                .rev()
                .take(2)
                .rev()
                .filter_map(|component| match component {
                    std::path::Component::Normal(name) => name.to_str().map(|s| s.to_string()),
                    _ => None,
                })
                .collect();

            if last_two.is_empty() {
                "Unknown".to_string()
            } else {
                last_two.join("/")
            }
        }
    }
}

/// Validates that a folder path exists and is a directory
///
/// Pure business logic function for path validation.
/// Used by build workflow to fail fast on invalid inputs.
///
/// # Arguments
/// * `path` - String path to validate
///
/// # Returns
/// * `Ok(())` - Path exists and is a directory
/// * `Err(String)` - Path is invalid with descriptive error message
///
/// # Examples
/// ```ignore
/// let result = validate_folder_path("/tmp");
/// assert!(result.is_ok());
///
/// let result = validate_folder_path("");
/// assert!(result.is_err());
/// ```
pub fn validate_folder_path(path: &str) -> Result<(), String> {
    // Check for empty or whitespace-only path
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Empty folder path provided".to_string());
    }

    // Check if path exists
    let path_buf = Path::new(trimmed);
    if !path_buf.exists() {
        return Err(format!("Folder path does not exist: {}", trimmed));
    }

    // Check if path is a directory (not a file)
    if !path_buf.is_dir() {
        return Err(format!("Path is a file, not a directory: {}", trimmed));
    }

    Ok(())
}

/// Generates the preview window's title from the folder path, in the app's
/// language.
///
/// On Windows and Linux this string IS the title bar the user reads, so it is
/// localized for the same reason the launcher's caption is; macOS hides it
/// behind an Overlay and draws its own. The label comes from `app_strings` and
/// the path is appended after an em dash — see `preview_window_title` there for
/// why the path is not interpolated into a sentence.
///
/// # Arguments
/// * `lang` - The app language, i.e. `ensure_language_detected` at the call site
/// * `folder_path` - Absolute path to folder being built
///
/// # Returns
/// * Window title string in the format `{label} — {short path}`
pub fn generate_preview_window_title(lang: AppLanguage, folder_path: &str) -> String {
    format!(
        "{} \u{2014} {}",
        crate::infra::app_strings::app_t(lang, "preview_window_title"),
        get_short_path(folder_path)
    )
}

/// The folder's display name and quiet parent-path line, computed ONCE at
/// open time from the already-resolved [`VaultRoot`](crate::vault::paths::VaultRoot)
/// and threaded to the frontend through every channel that already carries
/// `folder_path` (`__MOSS_BUILD_CONFIG__`, `config-ready`, `build-config-changed`)
/// — the wait/loading screen's title and quiet location line read these
/// rather than re-deriving a folder name or parent path of their own.
///
/// `folder_name` is `VaultRoot::name()` — the one folder-name owner.
/// `parent_display`
/// is the parent directory, home-abbreviated via the same `redact_home_dir`
/// the logs use, so the frontend's own middle-truncation has an already-tidy
/// string to work with rather than a raw absolute path. `cloud_provider_label`
/// reuses the existing path-based detector (`build::cloud_readiness::provider`) so a
/// vault living inside iCloud/Dropbox/Google Drive/OneDrive/Box reads as a
/// friendly product name instead of the technical container path.
struct VaultLocationInfo {
    folder_name: String,
    parent_display: String,
    cloud_provider_label: Option<String>,
}

fn describe_vault_location(root: &crate::vault::paths::VaultRoot) -> VaultLocationInfo {
    use crate::types::runtime::redact_home_dir;
    let parent_display = root
        .path()
        .parent()
        .map(|p| redact_home_dir(&p.to_string_lossy()))
        .unwrap_or_default();
    let cloud_provider_label = crate::build::cloud_readiness::provider::detect_from_path(root.path())
        .and_then(|p| p.display_name())
        .map(str::to_string);
    VaultLocationInfo {
        folder_name: root.name().to_string(),
        parent_display,
        cloud_provider_label,
    }
}

/// Replace the live folder's session and everything scoped to it EXCEPT
/// this folder's own file watcher: cancel + reconstruct `FolderSession`
/// (firing the cancel token the video/image/notebook conversion bridges
/// and `stack_serving`'s watch are bound to), re-register the rebuild
/// worker and the sweep, kill stale ffmpeg children, and drain every
/// *other* folder's watcher. Called once, only when
/// `plan.replaces_folder_session()` — never for `NavigateInPlace`, which
/// reuses all of this untouched. Does NOT arm this folder's watcher:
/// `build_folder` (`build_shell.rs`) owns that, ahead of its pipeline's
/// `?`, so arming survives a failed build and a joined singleflight build
/// alike
/// arming here, at open time, would be wrong: it can run a pipeline
/// before the folder's own first build, ahead of any baseline).
async fn replace_folder_session(
    app: &tauri::AppHandle,
    folder_path: &str,
    ticket: crate::system::folder_session::SessionId,
) -> Result<std::sync::Arc<crate::system::FolderSession>, OpenError> {
    // Complete the folder being switched away from's pending seal rather
    // than abandon it: the debounced materialize phase
    // (moss_build::build::seal_phase) is keyed independently of the
    // FolderSession registry below, so opening the next session does
    // not stop it — it would still finish on its own, up to the seal's idle
    // window later — but the last edit before a switch should not sit
    // un-materialized for up to that long when finishing it now is cheap.
    // `settle_all_pending` rather than a specific `MossPaths`: moss enforces
    // one open folder at a time, so this settles whichever single folder was
    // actually active, without this function having to look it up first.
    // Settling here also lets that drain's `shutdown` drop the prior
    // folder's debounce lane, which it declines while a seal is pending.
    moss_build::build::seal_phase::settle_all_pending().await;

    // Retire any prior FolderSession, construct a new one, make it current in
    // the process-global registry; a later open requested meanwhile wins and
    // this one is cancelled. Takeover reuses this session when it gains
    // ownership, so both entry paths share its startup state. After
    // this call, `session.cancel.cancel()` is the single source of truth —
    // firing the token propagates to video, image, and notebook cancellation
    // via the bridges those consumers install against it (see
    // folder_session.rs's own module doc).
    let session = crate::system::folder_session::registry()
        .open_requested(ticket, Path::new(folder_path))
        .await
        .ok_or(OpenError::Cancelled)?;
    if let Some(owner) = crate::preview::takeover::local_guard(app, Path::new(folder_path)) {
        crate::preview::takeover::start_local_session(
            app, &owner, session.clone(), crate::preview::takeover::StartupStage::Prepare,
        ).await?;
    }

    // ChildProcessRegistry.kill_all() and FileWatcherState shutdown stay
    // because they aren't bridged today — child processes (ffmpeg) are
    // tracked separately, and the file watcher has its own shutdown
    // channel rather than reading an AtomicBool. Only OTHER folders'
    // watchers are drained here: this folder's own watcher, if one exists,
    // survives untouched until `build_folder`'s `start_file_watching`
    // replaces it in place — draining it here would re-open the
    // "drained, never re-armed" window on a build failure or a joined
    // singleflight build.
    if let Some(registry) = app.try_state::<std::sync::Arc<crate::types::runtime::ChildProcessRegistry>>() {
        registry.kill_all();
    }
    if let Some(state) = app.try_state::<crate::types::runtime::FileWatcherState>() {
        crate::system::shutdown::drain_watchers(state.inner(), Some(folder_path));
    }

    Ok(session)
}

/// Tears down the plugin system of the folder this open replaces; the new
/// folder's own manager is built by its first build.
fn teardown_previous_plugin_system(app: &tauri::AppHandle, previous: Option<&Path>) {
    if let Some(previous) = previous {
        teardown_plugin_system(app, &previous.to_string_lossy());
    }
}

/// The action panel and the browser panel never span folders (the editor's
/// EntryRegistry and listeners are per-folder): flush the editor (a visible
/// dirty panel saves here; a hidden one is clean by flush-then-hide), destroy
/// both, and let the post-open prewarm mount a fresh editor for the new folder.
async fn retire_folder_panels(app: &tauri::AppHandle) {
    crate::plugins::runtime::browser::destroy_browser_panel(
        app,
        crate::plugins::commands::BrowserCloseReason::User,
        None,
    );
    let Some(panel) = app.get_webview("action-panel") else { return };
    // An in-flight close morph's final tick would otherwise run
    // finish_editor_close on this panel and emit a second ActionPanelClosed.
    crate::system::panel_animator::cancel_morph();
    let _ = crate::system::shutdown::flush_editor(app, crate::system::shutdown::FLUSH_TIMEOUT).await;
    let _ = crate::platform::close_webview(&panel);
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_full_width_and_visible(false, false);
    }
    crate::system::preview_tiling::apply_preview_placement(app);
    crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelClosed);
}

/// Seed the same session the first build will read before opening a target.
fn focus_open_target(
    session: &crate::system::FolderSession,
    root: &std::path::Path,
    target: &str,
) -> Result<(), String> {
    use crate::system::folder_session::PreviewSource;

    let relative = std::path::Path::new(target);
    let page_source = relative.extension().and_then(|ext| ext.to_str())
        .is_some_and(crate::build::scan::classify::is_page_source);
    let url = if page_source {
        crate::editor::resolve::links::resolve_expected_url_for_file(target, root)
    } else {
        crate::editor::resolve::links::resolve_url_for_folder_inner(target, root).ok().flatten()
    };
    if let Some(url) = url {
        let source = if page_source {
            PreviewSource::File(target.to_string())
        } else {
            crate::preview::commands::preview_source_for(root, &url)
        };
        session.set_preview_requirement(url, source)?;
    }
    Ok(())
}

/// Open a site in the preview window, logging the start and the outcome with
/// its duration. The work is [`open_with_preview_window`].
pub async fn build_with_preview_window(
    app: &tauri::AppHandle,
    folder_path: &str,
    target_file: Option<&str>,
) -> Result<tauri::Webview, String> {
    let started = std::time::Instant::now();
    let shown = crate::types::runtime::redact_home_dir(folder_path);
    log::info!("open_site: start {shown}");
    // With nothing on screen, the window is shown first and the open runs
    // under its "Starting moss" screen. A path that does not exist opens nothing.
    let state = crate::system::main_window_state(app);
    let shown_first = state.opens_window_first()
        && validate_folder_path(folder_path).is_ok()
        && show_starting_preview(app)
            .await
            .map_err(|e| log::warn!("open_site: could not show the window first: {e}"))
            .is_ok();
    let opened = open_with_preview_window(app, folder_path, target_file, state, shown_first).await;
    let ms = started.elapsed().as_millis();
    match opened {
        Ok(preview) => {
            log::info!("open_site: window ready ms={ms} {shown}");
            Ok(preview)
        }
        Err(OpenError::Cancelled) => {
            log::info!("open_site: cancelled ms={ms} {shown}");
            if shown_first {
                retire_starting_preview(app);
            }
            Err(OPEN_CANCELLED.to_string())
        }
        Err(OpenError::Failed(e)) => {
            log::warn!("open_site: failed ms={ms} {shown}: {e}");
            if shown_first {
                show_open_failure(app, folder_path, &e);
            }
            Err(e)
        }
    }
}

/// Why an open did not happen: the person cancelled the nested-site question
/// or a later open took over,
/// or something went wrong.
enum OpenError {
    Cancelled,
    Failed(String),
}

impl From<String> for OpenError {
    fn from(e: String) -> Self {
        OpenError::Failed(e)
    }
}

/// What callers of [`build_with_preview_window`] see for a cancel.
const OPEN_CANCELLED: &str = "Open cancelled by the nested-site guard";

/// Show the main window now, on a preview webview that has no folder yet: its
/// first picture is index.html's "Starting moss" screen, and the
/// `MountFreshPreview` arm below gives it the folder.
async fn show_starting_preview(app: &tauri::AppHandle) -> Result<(), String> {
    crate::system::window_controller::prepare_to_show(app).await;
    let window = crate::system::window_controller::ensure_main_shell(app)?;
    crate::system::window_controller::mount_preview(app, &window)?;
    crate::startup::first_surface::claim();
    Ok(())
}

/// Show the failure on the starting page.
fn show_open_failure(app: &tauri::AppHandle, folder_path: &str, reason: &str) {
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    crate::system::utils::preview_page::open_failed(app, serde_json::json!({
        "folder_path": root.as_str(),
        "folder_name": describe_vault_location(&root).folder_name,
        "detail": reason,
    }));
}

/// An open that showed its window first and then was cancelled: put the empty
/// shell back as it was.
fn retire_starting_preview(app: &tauri::AppHandle) {
    if let Some(preview) = app.get_webview(crate::system::window_controller::PREVIEW_LABEL) {
        let _ = crate::platform::close_webview(&preview);
    }
    crate::system::window_controller::hide_main(app);
}

/// The vault that owns `folder_path` and the open's target inside it, or the
/// folder itself when no vault above it claims it.
fn up_resolve(folder_path: &str, target_file: Option<&str>) -> (String, Option<String>) {
    match crate::system::nested_site_guard::owning_vault_redirect(folder_path) {
        Some((root, rel)) => {
            log::info!(
                "\u{1F9ED} '{}' belongs to the vault at '{}'; re-rooting the open",
                crate::types::runtime::redact_home_dir(folder_path),
                crate::types::runtime::redact_home_dir(&root),
            );
            let target = crate::system::nested_site_guard::redirected_target(&rel, target_file);
            (root, Some(target))
        }
        None => (folder_path.to_string(), target_file.map(str::to_string)),
    }
}

/// Creates the preview window, shared by both the menu bar and deep-link entry
/// points.
///
/// Uses Tauri's multi-webview feature (unstable) to host the main "preview"
/// webview alongside an "action-panel" webview added later via
/// `open_action_panel`.
///
/// Switches the app to Regular activation policy (adds the dock icon) before
/// creating the window and waits `ACTIVATION_POLICY_DELAY_MS` for that to
/// propagate; on error it attempts to restore Accessory mode. Closes any
/// existing "main" window first.
///
/// `target_file`, if given, is a path relative to `folder_path` to navigate to
/// once the build completes.
///
/// Requires a live Tauri runtime, so this is covered by manual testing rather
/// than a unit test.
async fn open_with_preview_window(
    app: &tauri::AppHandle,
    folder_path: &str,
    target_file: Option<&str>,
    state: crate::system::MainWindowState,
    shown_first: bool,
) -> Result<tauri::Webview, OpenError> {
    use crate::types::runtime::redact_home_dir;

    // Step 1: Validate folder path (fail fast on invalid input)
    validate_folder_path(folder_path)?;

    // Claimed before the guard's dialog: of two opens in flight, the later
    // request wins, whichever resumes first.
    let ticket = crate::system::folder_session::registry().request();

    // Step 1a-pre: up-resolve. Picker,
    // recents, deep-link and bare-dir opens hand this funnel raw paths
    // without walking up; a folder INSIDE an existing vault re-roots to
    // that vault here, with the leftover rel path threaded into
    // `target_file` so the user still lands on the folder they pointed at.
    // Must precede the guard: the guard then sees the vault root itself,
    // so a suspicious vault reached via a subdir still gets its
    // question.
    let (resolved_path, target_file) = up_resolve(folder_path, target_file);
    let rerooted_from = (resolved_path != folder_path).then(|| PathBuf::from(folder_path));
    let folder_path = resolved_path;
    let folder_path: &str = &folder_path;
    let target_file: Option<&str> = target_file.as_deref();

    // Step 1a: Nested-site guard. Resolves what this open actually targets —
    // the folder itself, the vault that owns it, or a moss site nested below
    // it — and asks the user when the answer is ambiguous or the folder is
    // drive/home-shaped. Runs BEFORE any state mutation (SHUTDOWN_GEN bump /
    // session registration / dock-icon) and before the recents record at the
    // open tail, so a cancel leaves NOTHING written (no `.moss`, no recents
    // entry). A redirect re-targets `folder_path` to the chosen root, which
    // the guard checks again before it is returned. See
    // system::nested_site_guard.
    let crate::system::nested_site_guard::GuardOpen { path: effective_path, asked_for } =
        match crate::system::nested_site_guard::guard_gui_open(app, folder_path).await {
            Some(opened) => opened,
            None => return Err(OpenError::Cancelled),
        };
    // Re-validate when the guard redirected to a child, closing the scan->open
    // race (the child could vanish between detection and mount).
    if effective_path != folder_path {
        validate_folder_path(&effective_path)?;
    }
    // Resolve the effective folder ONCE to the owner's canonical root. Every
    // consumer below — the folder-session key, `set_project`, the same-folder
    // check, the window title, and the recents record — then reads a single
    // owner-blessed value instead of whatever spelling the caller (folder
    // picker, launcher arg, deep link) handed in or the nested-site guard
    // redirected to. Idempotent for the absolute paths callers pass today; the
    // point is that this choke point, not each caller, owns canonicalization.
    let root = crate::vault::paths::VaultRoot::resolve(&effective_path);
    let folder_path: &str = root.as_str();
    // Folder name + quiet parent-path line for the wait/loading screen's
    // title and location line — computed once here, alongside the root
    // resolve it depends on, and threaded through every channel below that
    // already carries `folder_path`.
    let location = describe_vault_location(&root);

    // No await from here to `set_project`: an open superseded while the guard
    // was asking must not touch the project or the session.
    if !crate::system::folder_session::registry().is_latest(ticket) {
        return Err(OpenError::Cancelled);
    }

    // Re-open cancellation: bump the shutdown generation on the re-open mount
    // path so a pending WorkspaceClose teardown no-ops on its gen re-check
    // (the re-mounted webviews share stable labels — a stale close() would
    // otherwise resolve to the fresh webview). See
    // crate::system::shutdown::SHUTDOWN_GEN.
    //
    // MUST stay AFTER validate_folder_path: an invalid-path re-open early-returns
    // here without mounting anything or draining the prior session, so it must
    // NOT cancel a pending teardown (doing so would leak the prior folder's
    // server/watcher/plugins). Still runs before the session swap +
    // all webview mounting, so it remains the earliest re-open signal for any
    // path that actually mounts.
    crate::system::shutdown::SHUTDOWN_GEN
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);

    // Captured BEFORE Step 1b's set_project overwrites it. Feeds plan_open's
    // same_folder so a folder SWITCH is correctly detected (else it always
    // reads as "same" and mis-routes to NavigateInPlace).
    let previous_project_path = app
        .try_state::<crate::state::AppState>()
        .and_then(|s| s.project_path());

    // Step 1b: Set project path early so frontend can query plugins
    // when it receives config-ready. This is idempotent — build_folder()
    // will call set_project() again with the same path.
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        state.set_project(std::path::PathBuf::from(folder_path));
        crate::system::menu_gates::set_send_logs_enabled(true);
    }
    let engine = crate::preview::takeover::resolve(app, root.path()).await?;
    let owns_engine = engine.local().is_some();
    crate::preview::takeover::retire(app, Some(root.path()));

    // Before the first build, so it already sees every installed channel.
    if owns_engine {
    if let Err(e) = crate::plugins::plugin_config::heal_plugin_contributions(folder_path).await {
        log::warn!("[channel] could not add the missing channel tables: {e}");
    }
    }
    crate::updater::site_requirement::check_on_open(app, folder_path);

    // Step 2: Show dock icon (switch to Regular activation policy)
    // Uses helper function with proper error logging and 100ms delay; a
    // window shown first already did.
    if !shown_first {
        crate::system::window_controller::prepare_to_show(app).await;
    }

    // Step 3: what the page is told about the folder it opens.
    let folder = serde_json::json!({
        "folder_path": folder_path,
        "auto_serve": true,
        "target_file": target_file,
        "folder_name": location.folder_name,
        "parent_display": location.parent_display,
        "cloud_provider_label": location.cloud_provider_label,
    });

    // Step 4: Generate user-friendly window title
    let lang = crate::infra::app_config::ensure_language_detected(app);
    let title = generate_preview_window_title(lang, folder_path);

    // Decide what to do based on the liveness before this open (`state`, read
    // before any starting preview the caller mounted), whether this is the
    // same folder, and whether a target file was requested. No
    // destroy-and-rebuild path exists — the main window is created once and
    // never destroyed.
    let same_folder = previous_project_path
        .as_deref()
        .map(|current| std::path::Path::new(folder_path) == current)
        .unwrap_or(false);
    let plan = crate::system::plan_open(state, same_folder, target_file.is_some());

    // Replace the live folder's session and everything scoped to it — except
    // this folder's own file watcher — only when the plan requires it.
    // NavigateInPlace reuses all of it untouched (the "reuse live
    // preview"). See MountPlan::replaces_folder_session.
    let session = if plan.replaces_folder_session() {
        Some(replace_folder_session(app, folder_path, ticket).await?)
    } else {
        None
    };
    if let Some(target) = target_file {
        let active = session.clone().or_else(|| crate::infra::folder_state::session_for(Path::new(folder_path)));
        if let Some(active) = active {
            if let Err(e) = focus_open_target(&active, std::path::Path::new(folder_path), target) {
                log::warn!("Could not focus preview target: {e}");
            }
        }
    }

    let result = async { match plan {
        crate::system::MountPlan::NavigateInPlace => {
            // Same folder + target + live preview: navigate, skip recompile.
            // Diagnostic-only insurance: NavigateInPlace reuses whatever
            // watcher liveness already existed rather than repairing it — a
            // still-running first build for this folder is a legitimate
            // unarmed state, not a bug.
            if let Some(fw_state) = app.try_state::<crate::types::runtime::FileWatcherState>() {
                if !fw_state.is_watching(folder_path) {
                    log::warn!(
                        "\u{1F440} NavigateInPlace found no registered file watcher for {} \
                         — the folder's first build may still be running",
                        redact_home_dir(folder_path)
                    );
                }
            }
            if let Some(target) = target_file {
                log::info!("\u{1F4CD} Same folder, navigating to target: {}", target);
                let _ = app.emit(
                    "navigate-to-target",
                    serde_json::json!({ "target_file": target }),
                );
            }
            crate::system::window_controller::bring_to_front(app);
            app.get_webview("preview")
                .ok_or_else(|| "preview webview vanished during navigate".to_string())
        }
        crate::system::MountPlan::ReuseLivePreview => {
            // Same-folder re-entry leaves a live (possibly open) panel untouched.
            if !same_folder {
                retire_folder_panels(app).await;
                teardown_previous_plugin_system(app, previous_project_path.as_deref());
            }
            // Main + live preview (different folder or no target): give the
            // page its new folder in place. Server handles stay in ServerState — the
            // new folder's start_preview_server re-keys them; SiteDirectoryState
            // switches via 'initial-build-complete'.
            if let Some(window) = app.get_window("main") {
                let _ = window.set_title(&title);
            }
            let preview_webview = app
                .get_webview("preview")
                .ok_or_else(|| "preview webview vanished during reuse".to_string())?;
            crate::system::utils::preview_page::open_folder(app, folder, "build-config-changed");
            crate::system::window_controller::bring_to_front(app);
            Ok(preview_webview)
        }
        crate::system::MountPlan::MountFreshPreview => {
            // Dormant (post-close) or Absent: ensure the persistent shell and
            // mount a fresh preview child into it. This replaces the old
            // destroy()+WindowBuilder rebuild that raced on the "main" label.
            // Leaving document mode: the document's editor is rooted
            // at the document's folder, so the site gets a fresh one.
            if state == crate::system::MainWindowState::Document {
                retire_folder_panels(app).await;
            }
            teardown_previous_plugin_system(app, previous_project_path.as_deref());
            let window = crate::system::window_controller::ensure_main_shell(app)?;
            let _ = window.set_title(&title);
            let preview_webview = match app.get_webview("preview") {
                Some(starting) if shown_first => starting,
                _ => crate::system::window_controller::mount_preview(app, &window)?,
            };
            crate::system::utils::preview_page::open_folder(app, folder, "config-ready");
            Ok(preview_webview)
        }
    } }.await;
    if result.is_ok() {
        // Pre-warm the hidden editor panel right after
        // the preview is live. Idempotent (no-op when a panel already exists —
        // the NavigateInPlace / same-folder arms keep their live panel),
        // fire-and-forget on the main thread, and always AFTER the preview
        // child so the z-order invariant holds (panel overlays).
        crate::editor::panel::prewarm_editor_panel(app);
        // Record the open in recents Rust-side — the one choke point every
        // successful open passes through (cold-start, launcher pick, recents
        // click, tray publish, deep link).
        if let Err(e) =
            crate::startup::recent_folders::record_recent_folder_path(app, folder_path)
        {
            log::warn!("Failed to record recent folder: {e}");
        }
        if let Some(toast) = crate::system::nested_site_guard::open_notice(
            crate::infra::app_config::app_language(),
            asked_for.as_deref(),
            rerooted_from.as_deref(),
            Path::new(folder_path),
        ) {
            crate::system::feedback_router::present_workspace_toast(app, crate::events::MossEvent::ShowToast(toast));
        }
        // A successful mount admits serving verification; preparation ran
        // before config-ready could trigger the first build. Takeover uses
        // this same session startup after its own readiness build.
        if let (Some(session), Some(owner)) = (session.as_ref(), crate::preview::takeover::local_guard(app, Path::new(folder_path))) {
            crate::preview::takeover::start_local_session(
                app, &owner, session.clone(), crate::preview::takeover::StartupStage::Opened,
            ).await?;
        }
        // Any successful open — including in-place navigation — fronts main above; the launcher yields last.
        crate::system::window_controller::hide_launcher_after_open(app);
    } else {
        // Open failed after the pre-show Regular flip — re-derive policy from
        // live state so the e2e shadow can't go stale.
        crate::system::window_controller::reconcile_activation_policy(app);
    }
    Ok(result?)
}

// `graceful_shutdown` moved to `system::shutdown::teardown_and_exit` (the Quit
// tail of the unified `begin_shutdown` funnel).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_page_target_is_focused_before_the_first_build() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("article.md"), "# Article").unwrap();
        let session = crate::system::FolderSession::new(root.path().to_path_buf());
        focus_open_target(&session, root.path(), "article.md").unwrap();
        let requirement = session.preview_requirement().unwrap();
        assert_eq!(requirement.url_path, "/article/");
        assert_eq!(requirement.source,
            crate::system::folder_session::PreviewSource::File("article.md".into()));
    }

    #[test]
    fn cold_folder_target_is_resolved_like_any_navigation() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("places")).unwrap();
        let session = crate::system::FolderSession::new(root.path().to_path_buf());
        focus_open_target(&session, root.path(), "places").unwrap();
        let requirement = session.preview_requirement().unwrap();
        assert_eq!(requirement.url_path, "/places/");
        assert_eq!(requirement.source,
            crate::system::folder_session::PreviewSource::Generated);
    }

    /// Test suite for validate_folder_path
    /// Tests path validation business logic
    #[test]
    fn test_validate_folder_path_valid_directory() {
        // Behavior: Valid directory should return Ok(())
        // Use the platform temp dir, which exists on every OS (no hardcoded
        // Unix `/tmp` that is absent on Windows).
        let temp_dir = std::env::temp_dir();
        let result = validate_folder_path(temp_dir.to_str().unwrap());
        assert!(result.is_ok(), "Valid directory should be accepted");
    }

    #[test]
    fn test_validate_folder_path_nonexistent() {
        // Behavior: Non-existent path should return descriptive error
        let result = validate_folder_path("/this/path/does/not/exist/hopefully");
        assert!(result.is_err(), "Non-existent path should be rejected");

        let error = result.unwrap_err();
        assert!(
            error.contains("does not exist") || error.contains("not found"),
            "Error should indicate path doesn't exist, got: {}",
            error
        );
    }

    #[test]
    fn test_validate_folder_path_file_not_directory() {
        // Behavior: File path should be rejected (not a directory)
        // Create a temporary file for testing
        let temp_file = std::env::temp_dir().join("moss_test_file.txt");
        std::fs::write(&temp_file, "test").unwrap();

        let result = validate_folder_path(temp_file.to_str().unwrap());

        // Cleanup
        let _ = std::fs::remove_file(&temp_file);

        assert!(result.is_err(), "File path should be rejected");
        let error = result.unwrap_err();
        assert!(
            error.contains("not a directory") || error.contains("is a file"),
            "Error should indicate path is not a directory, got: {}",
            error
        );
    }

    #[test]
    fn test_validate_folder_path_empty_string() {
        // Behavior: Empty string should be rejected
        let result = validate_folder_path("");
        assert!(result.is_err(), "Empty string should be rejected");

        let error = result.unwrap_err();
        assert!(
            error.contains("empty") || error.contains("Empty"),
            "Error should mention empty path, got: {}",
            error
        );
    }

    #[test]
    fn test_validate_folder_path_whitespace_only() {
        // Behavior: Whitespace-only string should be rejected
        let result = validate_folder_path("   ");
        assert!(result.is_err(), "Whitespace-only string should be rejected");

        let error = result.unwrap_err();
        assert!(
            error.contains("empty") || error.contains("Empty") || error.contains("invalid"),
            "Error should indicate invalid path, got: {}",
            error
        );
    }

    /// `get_short_path` is the whole of the title's path half, and until now
    /// had no tests of its own — six near-identical title tests reached it
    /// through the wrapper. Tested here at its own layer, because it is the
    /// part that varies; the label in front of it is a table lookup, checked
    /// below.
    #[test]
    fn get_short_path_keeps_the_last_two_components() {
        for (path, expected) in [
            ("/Users/test/blog", "test/blog"),
            ("/single", "single"),
            ("/a/b/c/d/e", "d/e"),
            ("/Users/test/My Documents", "test/My Documents"),
            ("", "Unknown"),
        ] {
            assert_eq!(get_short_path(path), expected, "short path of {path:?}");
        }
        // The root has no components to keep. Anything that still names
        // something and does not panic is a reasonable fallback.
        let root = get_short_path("/");
        assert!(
            root == "Unknown" || root.ends_with('/'),
            "root path should have a reasonable short form, got: {root}"
        );
    }

    /// The title is that path behind a label, and the label is localized:
    /// on Windows and Linux this string IS the preview window's title bar,
    /// so an English one sits above a Chinese app. That was the bug.
    #[test]
    fn the_preview_window_title_speaks_the_app_s_language() {
        assert_eq!(
            generate_preview_window_title(AppLanguage::En, "/Users/test/blog"),
            "Website preview \u{2014} test/blog"
        );
        for lang in [AppLanguage::De, AppLanguage::ZhHans, AppLanguage::ZhHant] {
            let title = generate_preview_window_title(lang, "/Users/test/blog");
            assert!(
                title.ends_with("\u{2014} test/blog"),
                "{lang:?} title should still name the folder, got: {title}"
            );
            assert!(
                !title.contains("Website preview"),
                "{lang:?} title is still in English, got: {title}"
            );
        }
    }

    /// `describe_vault_location` is the single computation the wait/loading
    /// screen's title and location line read through every channel
    /// (`__MOSS_BUILD_CONFIG__`, `config-ready`, `build-config-changed`) — it
    /// must not re-derive the folder name (`VaultRoot::name()` owns that) and
    /// must home-abbreviate the parent the same way the logs do.
    #[test]
    fn describe_vault_location_names_folder_and_abbreviates_parent() {
        let home = dirs::home_dir().expect("home dir");
        let folder = home.join("Sites").join("blog");
        let root = crate::vault::paths::VaultRoot::resolve(&folder);
        let location = describe_vault_location(&root);
        assert_eq!(location.folder_name, "blog");
        assert_eq!(location.parent_display, format!("~{}Sites", std::path::MAIN_SEPARATOR));
        assert_eq!(location.cloud_provider_label, None);
    }

    // Windows mounts Google Drive as a drive letter, which detection does not read yet.
    #[cfg(not(windows))]
    #[test]
    fn describe_vault_location_detects_cloud_provider() {
        let home = dirs::home_dir().expect("home dir");
        let folder = home
            .join("Library/CloudStorage/GoogleDrive-user@gmail.com/My Drive/Sites/blog");
        let root = crate::vault::paths::VaultRoot::resolve(&folder);
        let location = describe_vault_location(&root);
        assert_eq!(location.folder_name, "blog");
        assert_eq!(location.cloud_provider_label.as_deref(), Some("Google Drive"));
    }

    #[test]
    fn describe_vault_location_local_folder_has_no_cloud_label() {
        let root = crate::vault::paths::VaultRoot::resolve("/tmp/some-site");
        let location = describe_vault_location(&root);
        assert_eq!(location.cloud_provider_label, None);
    }
}
