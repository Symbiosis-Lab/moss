//! `moss://` deep-link registration and dispatch.
//!
//! Handles both startup deep-link arguments and runtime `moss://` URL events.

use crate::vault::paths::{VaultRoot, VaultTarget};

/// Extract and decode the vault root from a `moss://` deep-link URL.
///
/// # Format
/// `moss://deploy?path=<url-encoded-path>`
///
/// Percent-decoding alone is not enough: `path=.` and `path=My%20Site` are relative,
/// and `validate_folder_path` only checks `exists()`/`is_dir()` — both true for `.`
/// against the process CWD — so every folder-name consumer downstream saw `None`.
///
/// # Returns
/// * `Some(VaultRoot)` — resolved root if the URL is valid
/// * `None` — if URL format is unrecognised
pub fn extract_root_from_deep_link(url: &str) -> Option<VaultRoot> {
    extract_root_from_deep_link_in(url, &std::env::current_dir().unwrap_or_default())
}

/// Testable core of [`extract_root_from_deep_link`] with the working directory passed in.
pub fn extract_root_from_deep_link_in(url: &str, cwd: &std::path::Path) -> Option<VaultRoot> {
    if url.starts_with("moss://deploy?path=") {
        if let Some((_, encoded_path)) = url.split_once("path=") {
            // Percent-decode the WHOLE path — the same decoder the pasteboard
            // `file://` path uses (`system::path_extractor::file_url_to_path`,
            // `urlencoding::decode`). A `%20`-only replace would leave every other
            // escape literal, so a CJK path like `%E6%BD%AE%E6%B1%90` would reach the
            // build spelled `%E5…` instead of `潮汐`. Fall back to the raw bytes
            // on a malformed escape rather than dropping the deep link entirely.
            let decoded_path = urlencoding::decode(encoded_path)
                .map(|s| s.into_owned())
                .unwrap_or_else(|_| encoded_path.to_string());
            return Some(VaultRoot::resolve_in(
                std::path::Path::new(&decoded_path),
                cwd,
            ));
        }
    }
    None
}

/// Decode only the import envelope. No recogniser, filesystem or network runs
/// here: the launcher must show the host and wait for Continue first.
pub fn import_source_from_deep_link(input: &str) -> Option<String> {
    if input.len() > 8192 { return None; }
    let link = url::Url::parse(input).ok()?;
    if link.scheme() != "moss" || link.host_str() != Some("import")
        || !matches!(link.path(), "" | "/") || link.port().is_some()
        || !link.username().is_empty() || link.password().is_some() || link.fragment().is_some() {
        return None;
    }
    let mut pairs = link.query_pairs();
    let (key, source) = pairs.next()?;
    if key != "from" || pairs.next().is_some() { return None; }
    web_address(&source)
}

/// An `http(s)` address with a host and no user info, normalised; anything
/// else is not something an import door may show.
pub fn web_address(input: &str) -> Option<String> {
    if input.len() > 8192 { return None; }
    let source = url::Url::parse(input.trim()).ok()?;
    if !matches!(source.scheme(), "http" | "https") || source.host_str().is_none()
        || !source.username().is_empty() || source.password().is_some() { return None; }
    Some(source.to_string())
}

/// An import the launcher is asked to show. `typed` is false when a link gave
/// the address.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PendingImport {
    pub source: String,
    pub typed: bool,
}

static PENDING_IMPORT: std::sync::Mutex<Option<PendingImport>> = std::sync::Mutex::new(None);

/// Menu uses an empty source; external links carry only a validated address.
/// Queue before showing the persistent launcher so a cold init cannot lose it.
pub fn request_import(app: &tauri::AppHandle, source: String, typed: bool) {
    *PENDING_IMPORT.lock().unwrap() = Some(PendingImport { source, typed });
    crate::startup::first_surface::claim();
    if crate::startup::launcher::show_launcher(app).is_ok() {
        crate::events::emit_signal_to(app, crate::startup::launcher::LAUNCHER_LABEL, "import-requested");
    }
}

#[tauri::command]
#[specta::specta]
pub fn take_pending_import() -> Option<PendingImport> {
    PENDING_IMPORT.lock().unwrap().take()
}

/// Opens File > Import from URL with `source` filled in, for a door that
/// cannot ask what that import asks.
#[tauri::command]
#[specta::specta]
pub fn offer_import(app: tauri::AppHandle, source: String, typed: bool) {
    request_import(&app, source, typed);
}

/// Handle a `moss://` deep-link URL.
///
/// Workflow: Build → Preview → (user can then Deploy/Syndicate)
///
/// If the main window already exists the frontend handles the deep-link via
/// its own routing. Otherwise a new preview window is opened via
/// [`system::build_with_preview_window`].
pub fn handle_deep_link_url(app: &tauri::AppHandle, url: &str) {
    use tauri::Manager;

    if let Some(source) = import_source_from_deep_link(url) {
        request_import(app, source, false);
        return;
    }
    if let Some(root) = extract_root_from_deep_link(url) {
        // Main window exists → the unified frontend-backend communication handles it.
        if app.get_webview_window("main").is_some() {
            return;
        }

        // No main window — open one with the deep-link folder path.
        crate::startup::first_surface::claim();
        let app_handle = app.clone();
        let folder_path_owned = root.into_path_string();
        tauri::async_runtime::spawn(async move {
            match crate::system::build_with_preview_window(&app_handle, &folder_path_owned, None)
                .await
            {
                Ok(_) => {}
                Err(e) => {
                    log::error!("❌ Failed to create deep link preview window: {}", e);
                }
            }
        });
    }
}

/// The single-instance plugin's callback. **Always hop to the main thread first** —
/// never call [`handle_single_instance_args`] directly from the plugin closure.
///
/// tauri-plugin-single-instance's macOS backend runs a *blocking*
/// `UnixListener::incoming()` loop inside an async task with no `.await` points, so it
/// permanently occupies one tokio worker and this callback runs inside that worker's
/// `poll()`. Anything spawned from there takes tokio's worker-local fast path and lands
/// in that worker's LIFO slot with `should_notify = false`. The LIFO slot is not
/// stealable, so no other worker ever picks the task up: the open wedges until the *next*
/// CLI message evicts it — the observed chain where each `moss preview` finishes the
/// wedged open and then wedges itself. Finder/NSServices never hit this
/// because it already arrives on the main thread, so its spawn reaches the global inject
/// queue and wakes a parked worker.
///
/// Hopping here (rather than inside `handle_single_instance_args`) also covers the
/// `moss://` arm, whose own spawn has the same defect.
#[cfg(not(debug_assertions))]
pub fn on_single_instance(app: &tauri::AppHandle, args: Vec<String>, cwd: &str) {
    let app_handle = app.clone();
    let cwd = cwd.to_string();
    let _ = app.run_on_main_thread(move || {
        handle_single_instance_args(&app_handle, args, &cwd);
    });
}

/// The path-carrying verbs a running instance accepts from a forwarded argv,
/// resolved to a [`RunMode`] against the ORIGINATING shell's `cwd` — not this
/// process's, since `VaultTarget::resolve` would otherwise read
/// `std::env::current_dir()`.
///
/// `None` when `args` names none of these verbs, or the verb has no path
/// argument; `Some(Err(_))` when the path itself fails to resolve.
///
/// `preview` and `build` both mount the live preview — a warm instance always
/// shows a site rather than building headlessly, so the two verbs resolve
/// identically — while `edit` resolves through
/// [`run_mode::edit_or_document`], which can also land on `RunMode::Document`
/// for a loose file, mirroring the cold-start `moss edit <path>` arm.
///
/// [`RunMode`]: crate::startup::run_mode::RunMode
/// [`run_mode::edit_or_document`]: crate::startup::run_mode::edit_or_document
pub fn forwarded_mode(
    args: &[String],
    cwd: &str,
) -> Option<Result<crate::startup::run_mode::RunMode, String>> {
    use crate::startup::run_mode::RunMode;

    let verb = args.get(1)?.as_str();
    if !matches!(verb, "preview" | "build" | "edit") {
        return None;
    }
    let path = args.get(2)?;
    let abs_path =
        crate::vault::paths::resolve_input_in(std::path::Path::new(path), std::path::Path::new(cwd));

    Some(match VaultTarget::resolve(&abs_path) {
        Ok(t) => Ok(if verb == "edit" {
            crate::startup::run_mode::edit_or_document(t)
        } else {
            RunMode::Preview {
                folder_path: t.root.into_path_string(),
                target_file: t.target_file,
            }
        }),
        Err(e) => Err(e.to_string()),
    })
}

/// Handle CLI arguments forwarded from a running instance via the single-instance plugin.
///
/// This enables the dev workflow where `npm run moss -- preview /path/to/folder`
/// routes to the already-running dev instance instead of starting a new process,
/// and it is why `edit` has an arm here at all: a warm `moss edit <folder>`
/// handed off by `moss-cli` arrives at a running app as exactly this argv.
///
/// Supported commands:
/// - `preview <path>` — open preview window for folder
/// - `build <path>` — build folder (background)
/// - `edit <path>` — open preview, then the editor on the target
/// - `moss://…` — deep-link URLs
pub fn handle_single_instance_args(app: &tauri::AppHandle, args: Vec<String>, cwd: &str) {
    log::info!("📨 Received {} single-instance arguments", args.len());

    // A second launch with no argument (Start menu, desktop icon, dock) has
    // nothing to open: it brings the running window back.
    if args.len() < 2 {
        crate::startup::bringup::bring_moss_to_front(app);
        return;
    }

    match args[1].as_str() {
        "preview" | "build" | "edit" => match forwarded_mode(&args, cwd) {
            Some(Ok(mode)) => {
                log::info!("🖼️ Dispatching forwarded `{}`: {:?}", args[1], mode);
                crate::startup::open::dispatch_mode(app, mode, &args[2]);
            }
            Some(Err(e)) => log::error!("❌ Failed to resolve path: {}", e),
            None => log::warn!("⚠️ {} command requires a path", args[1]),
        },
        url if url.starts_with("moss://") => {
            handle_deep_link_url(app, url);
        }
        _ => {
            let mut saw_url = false;
            for arg in &args[1..] {
                if arg.starts_with("moss://") {
                    handle_deep_link_url(app, arg);
                    saw_url = true;
                }
            }
            if !saw_url {
                open_forwarded_path(app, &args[1], cwd);
            }
        }
    }
}

/// A bare path forwarded to the running instance — what a Windows registry verb
/// and a Linux `.desktop` `%f` send on a second double-click. Before this, every
/// such argument fell into the `moss://` scan above and was silently dropped, so
/// double-clicking a `.md` file with moss already running did nothing at all.
///
/// Thin argv wrapper over [`crate::startup::open::open_bare_path`], which the
/// macOS `RunEvent::Opened` handler shares, so the entry points cannot disagree
/// about what a path means.
fn open_forwarded_path(app: &tauri::AppHandle, arg: &str, cwd: &str) {
    // The forwarded `cwd` is the ORIGINATING shell's working directory, not this
    // process's — resolve against it explicitly.
    let abs =
        crate::vault::paths::resolve_input_in(std::path::Path::new(arg), std::path::Path::new(cwd));
    crate::startup::open::open_bare_path(app, &abs);
}

#[cfg(test)]
#[path = "deep_link_tests.rs"]
mod tests;
