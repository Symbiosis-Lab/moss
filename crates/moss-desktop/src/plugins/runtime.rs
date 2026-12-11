//! Plugin runtime.
//!
//! Provides Tauri commands for:
//! - Action panel webview management (open, close, resize, divider)
//! - Cookie management with domain enforcement
//! - HTTP fetch API (bypasses WebKit CORS)
//! - Binary execution for generator plugins
//! - Plugin messaging and console logging
//! - System browser integration

pub mod binary;
pub mod browser;
pub use moss_build::plugins::runtime::download;
pub mod ipc;
pub use moss_build::plugins::runtime::portable;
pub mod window;

// A Tauri command may live in a child module, but `command_list!` in registry.rs
// must then name it by its DEFINING path (`plugin_runtime::binary::resolve_git_path`),
// never through a `pub use` re-export: the command attribute generates hidden
// `__cmd__*` / `__tauri_command_name_*` items that a re-export does not carry, and
// tauri-specta v2 resolves them by fully-qualified module path at macro expansion.
// Re-export the plain fn here anyway so ordinary Rust call sites keep one spelling.

use std::collections::HashMap;

use tauri::State;

use crate::state::AppState;
use moss_build::engine::app_host::PanelReveal;
use crate::tasks::{TaskId, WindowId};
use super::commands::{
    ACTION_PANEL_LABEL,
    CookieInput, FetchResult, MultipartFilePart, MultipartTextField,
    PluginHookState,
};
use super::types::{PluginHook, TriggerContext};

// ============================================================================
// HTTP Fetch Commands (bodies delegated to download::*)
// ============================================================================

/// Fetch a URL using Rust (bypasses WebKit CORS restrictions)
#[tauri::command]
#[specta::specta]
pub async fn fetch_url(url: String, timeout_ms: Option<u64>) -> Result<FetchResult, String> {
    portable::fetch_url(url, timeout_ms).await
}

/// HTTP POST request with JSON body
#[tauri::command]
#[specta::specta]
pub async fn http_post(
    url: String,
    body: String,
    headers: Option<HashMap<String, String>>,
    timeout_ms: Option<u64>,
) -> Result<FetchResult, String> {
    portable::http_post(url, body, headers, timeout_ms).await
}

/// HTTP GET request with optional headers
#[tauri::command]
#[specta::specta]
pub async fn http_get(
    url: String,
    headers: Option<HashMap<String, String>>,
    timeout_ms: Option<u64>,
) -> Result<FetchResult, String> {
    portable::http_get(url, headers, timeout_ms).await
}

/// HTTP POST with a `multipart/form-data` body (ordered text fields + file
/// parts). File bytes arrive base64-encoded (they cross the JS↔Rust IPC and
/// plugins read them via `read_site_file`, which is already base64). Used for
/// binary uploads the JSON-only `http_post` cannot express — e.g. uploading
/// image/audio bytes to a syndication target's GraphQL `singleFileUpload`.
#[tauri::command]
#[specta::specta]
pub async fn http_post_multipart(
    url: String,
    text_fields: Vec<MultipartTextField>,
    files: Vec<MultipartFilePart>,
    headers: Option<HashMap<String, String>>,
    timeout_ms: Option<u64>,
) -> Result<FetchResult, String> {
    portable::http_post_multipart(url, text_fields, files, headers, timeout_ms).await
}

/// Convert an HTML fragment to Markdown using moss's bundled `htmd` converter.
///
/// Plugins (e.g. the Matters import) call this instead of hand-rolling an
/// HTML→Markdown pass, so the whole app shares ONE converter and inherits
/// htmd's correct hard-break handling — two trailing spaces, not a lone `\`.
/// On conversion error the input HTML is returned unchanged so a malformed
/// fragment never fails the import.
#[tauri::command]
#[specta::specta]
pub async fn html_to_markdown(html: String) -> Result<String, String> {
    portable::html_to_markdown(html).await
}

// ============================================================================
// Cookie Commands
// ============================================================================

/// Get cookies for a plugin with domain enforcement
#[tauri::command]
#[specta::specta]
pub async fn get_plugin_cookie(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_name: String,
) -> Result<Vec<crate::system::window::ExtractedCookie>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    // Converged onto the shared fn: fixes the dead action-panel
    // WebviewWindow fallback (child webview ≠ WebviewWindow — cookies probe fact 3)
    // for the quickjs engine path.
    crate::plugins::cookie_store::read_plugin_cookies(&app, &plugin_name, &project_path)
        .await
}

/// Set cookies for a plugin with domain enforcement
#[tauri::command]
#[specta::specta]
pub async fn set_plugin_cookie(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_name: String,
    cookies: Vec<CookieInput>,
) -> Result<(), String> {
    let cookie_names: Vec<String> = cookies.iter().map(|c| c.name.clone()).collect();
    log::info!(target: "plugin", "set_plugin_cookie: plugin={plugin_name} names={cookie_names:?}");
    let outcome = async {
        let project_path = state.require_project_path()?.to_string_lossy().to_string();
        // Converged onto the shared fn: fixes the dead action-panel
        // WebviewWindow fallback for both engine paths.
        crate::plugins::cookie_store::write_plugin_cookies(
            &app, &plugin_name, &project_path, cookies).await
    }.await;
    match &outcome {
        Ok(_) => log::info!(target: "plugin", "set_plugin_cookie ok: plugin={plugin_name}"),
        Err(e) => log::warn!(target: "plugin", "set_plugin_cookie failed: plugin={plugin_name}: {e}"),
    }
    outcome
}

/// Clear ALL cookies on a plugin's manifest domain from the shared WebKit store
/// (force-fresh login). Domain-enforced; `project_path` resolved from AppState
/// (the JS-sent projectPath is ignored, mirroring set_plugin_cookie).
#[tauri::command]
#[specta::specta]
pub async fn clear_plugin_cookies(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_name: String,
) -> Result<(), String> {
    log::info!(target: "plugin", "clear_plugin_cookies: plugin={plugin_name}");
    let outcome = async {
        let project_path = state.require_project_path()?.to_string_lossy().to_string();
        crate::plugins::cookie_store::clear_plugin_cookies(
            &app, &plugin_name, &project_path).await
    }.await;
    match &outcome {
        Ok(_) => log::info!(target: "plugin", "clear_plugin_cookies ok: plugin={plugin_name}"),
        Err(e) => log::warn!(target: "plugin", "clear_plugin_cookies failed: plugin={plugin_name}: {e}"),
    }
    outcome
}

// ============================================================================
// Action Panel Commands
// ============================================================================

/// Open an external/plugin URL in the ephemeral `browser-panel` webview
/// The persistent `action-panel` is editor-only;
/// opening the browser panel flush-then-hides a visible editor (single
/// slot — the editor webview survives warm). `reveal` says when its page
/// shows: when it loads, or after the fill that follows.
///
/// Slot gate: rejects a Browser open while the email
/// Composer owns the slot. Matters' own draft room is ALSO a Browser open, but
/// it is issued by the conductor AFTER the composer releases — so only a Browser
/// request that arrives while a live Composer is present is the clobber we block.
/// No caller id here: a panel titled after a plugin is how the user answers
/// "whose window is this", so the name is resolved by the seam that knows who
/// called ([`plugin_panel_title`], from the engine host) and never taken from
/// an argument any webview could set to a neighbour's name.
#[tauri::command]
#[specta::specta]
pub async fn open_action_panel(
    app: tauri::AppHandle,
    url: Option<String>,
    title: Option<String>,
    reveal: Option<PanelReveal>,
) -> Result<(), String> {
    open_action_panel_for(app, url, title, reveal.unwrap_or_default(), None).await
}

pub(crate) async fn open_action_panel_for(
    app: tauri::AppHandle, url: Option<String>, title: Option<String>,
    reveal: PanelReveal, plugin: Option<String>,
) -> Result<(), String> {
    // Derive the current occupant, including the Composer distinction that
    // `slot_occupant` omits (both Composer and Editor share ACTION_PANEL_LABEL;
    // only the URL query distinguishes them).
    let occ = current_slot_occupant_full(&app);
    browser_open_allowed(occ)?;

    match url {
        Some(url) => browser::open_browser_panel(app, url, title, plugin, reveal).await,
        None => browser::open_loading_browser_panel(app, title, plugin).await,
    }
}

/// The shell's name for a plugin's panel: whatever the plugin's manifest calls
/// it. `None` when there is no caller id or no loaded plugin claims it, leaving
/// the URL-derived fallback in `browser::derive_panel_title` in charge. Called
/// from the engine host, the only seam that knows the caller.
pub(crate) fn plugin_panel_title(
    app: &tauri::AppHandle,
    plugin: Option<String>,
) -> Option<String> {
    let plugin = plugin?;
    super::tauri_app_host::managers(app).plugin_human_name(&plugin)
}

/// Derive the current slot occupant, including the `Composer` variant.
///
/// `crate::system::utils::slot_occupant` is pure and takes booleans — it
/// returns `Editor` for any action-panel surface (Composer and Editor share
/// `ACTION_PANEL_LABEL`). Here we refine that: if the action-panel currently
/// hosts the email composer, the occupant is `Composer`.
///
/// The composer/editor distinction is read from `DividerState.panel_is_composer`
/// (set at every action-panel open), NOT from `webview.url()`: sniffing the URL
/// would call wry's `url_from_webview`, which `.unwrap()`s a nil `WKWebView.URL`
/// on a mid-navigation panel and crashes the app (see
/// `editor::panel::panel_is_editor_surface`). The flag is gated on the panel
/// actually existing so a stale value can't misreport an empty slot as Composer.
fn current_slot_occupant_full(app: &tauri::AppHandle) -> Option<crate::system::utils::PanelOccupant> {
    use tauri::Manager;
    use crate::system::utils::PanelOccupant;

    let browser_exists = app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_some();
    let action_exists = app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some();

    // If the action-panel is a composer surface, return Composer. We only check
    // when no browser-panel exists: browser takes precedence in `slot_occupant`,
    // so if one were present that fallthrough would return Browser (not Composer)
    // anyway. (In practice open_email_composer closes the browser-panel first.)
    if !browser_exists
        && action_exists
        && app
            .try_state::<crate::system::utils::DividerState>()
            .map(|s| s.get_panel_is_composer())
            .unwrap_or(false)
    {
        return Some(PanelOccupant::Composer);
    }

    crate::system::utils::slot_occupant(browser_exists, action_exists)
}

/// Slot gate: a `Browser` open is allowed unless a `Composer` currently holds
/// the slot. All other occupants (Editor, Browser, empty) are compatible.
///
/// Pure predicate — unit-testable without Tauri.
fn browser_open_allowed(occ: Option<crate::system::utils::PanelOccupant>) -> Result<(), String> {
    if matches!(occ, Some(crate::system::utils::PanelOccupant::Composer)) {
        return Err("slot busy: a compose session owns the action panel — wait for it to close before opening a panel".into());
    }
    Ok(())
}

/// Internal action-panel open for the EDITOR-SURFACE callers (open_editor's
/// legacy fallback + open_email_composer). The public
/// open_action_panel command routes to browser::open_browser_panel instead —
/// plugin/external URLs never reach this create anymore.
///
/// `animate_open` creates the panel COLLAPSED so the frontend's
/// `animateEditorOpen()` can grow it from the seam without a full-width flash.
pub(crate) async fn open_action_panel_impl(
    app: tauri::AppHandle,
    url: String,
    title: Option<String>,
    animate_open: bool,
    occupant: crate::system::utils::PanelOccupant,
) -> Result<(), String> {
    use tauri::Manager;

    if url.is_empty() {
        return Err("URL cannot be empty".to_string());
    }

    // Record which editor.html surface the action-panel now hosts, so
    // `current_slot_occupant_full` can tell Composer from Editor WITHOUT reading
    // `webview.url()` (which crashes on a mid-navigation panel — see
    // `editor::panel::panel_is_editor_surface`). Runs before both the
    // navigate-existing and the fresh-create paths so either way the flag tracks
    // the occupant we are about to load. `open_action_panel_impl` is only ever
    // called with `Editor`/`Composer`; anything else records `false`.
    if let Some(state) = app.try_state::<crate::system::utils::DividerState>() {
        state.set_panel_is_composer(matches!(
            occupant,
            crate::system::utils::PanelOccupant::Composer
        ));
    }

    // Editor and Composer only: both are moss's own surfaces, and the Composer
    // paints its own header (`shows_plugin_titlebar` is false for it), so there
    // is nothing to derive here.
    let plugin_title = title.unwrap_or_default();

    if let Some(webview) = app.get_webview(ACTION_PANEL_LABEL) {
        // The panel webview already exists, so we only navigate it — we do
        // NOT close+recreate (that close/reopen churn is the divider/overlap bug
        // class). But the shell side may have torn down its split chrome (a stale
        // `ActionPanelClosed` could have hidden the divider and reset
        // `--action-panel-width`). Re-emit `ActionPanelOpened` AFTER navigating so
        // the shell idempotently re-runs `showDivider()` + re-asserts the split at
        // the width it opens at (the window when it fills it, else the live split).
        // This makes a reopen-into-an-existing-panel converge on a correct split
        // instead of an overlapping/half-hidden editor.
        let parsed_url: url::Url = url
            .parse()
            .map_err(|e| format!("Invalid URL: {}", e))?;
        webview
            .navigate(parsed_url)
            .map_err(|e| format!("Failed to navigate: {}", e))?;

        // The existing panel may be the HIDDEN warm
        // editor panel — navigating it (composer, or a plugin claiming the
        // slot) must also PRESENT it, or the content loads into an
        // invisible view. No-op when already visible.
        crate::editor::panel::present_action_panel_at_split(&app);

        let window = app.get_window("main").ok_or("Main window not found")?;
        let (_, width) = crate::editor::panel::open_layout(&app, crate::platform::content_logical_size(&window)?.0);
        crate::events::emit_moss_event(
            &app,
            crate::events::MossEvent::ActionPanelOpened(window::opened_for_occupant(
                width,
                plugin_title.clone(),
                occupant,
            )),
        );
        return Ok(());
    }

    crate::system::window_controller::prepare_to_show(&app).await;

    let result =
        window::create_action_panel_multiwebview(&app, &url, &plugin_title, animate_open, occupant).await;
    crate::system::window_controller::reconcile_activation_policy(&app);
    result
}

/// Set HTML content in the action panel. No caller id — see
/// [`open_action_panel`]. The webview-facing command can never claim an
/// owner for the page it stores; see [`set_action_panel_html_impl`].
#[tauri::command]
#[specta::specta]
pub async fn set_action_panel_html(
    app: tauri::AppHandle,
    html: String,
    title: Option<String>,
) -> Result<(), String> {
    set_action_panel_html_impl(app, html, title, None).await
}

/// Shared body for `set_action_panel_html`.
///
/// `owning_plugin` is NOT a webview-reachable parameter — the
/// `#[tauri::command]` above always passes `None`. Only
/// [`crate::plugins::tauri_app_host::TauriAppHost`]'s `AppHost` impl, the
/// trusted engine seam, may supply a real id (from `host.plugin`, which the
/// engine resolves structurally and a webview cannot spoof). That id is
/// recorded in `PluginHtmlStore` against the page and is what
/// `read_project_file` later checks a claimed `plugin_name` against for a
/// caller in the browser panel — see
/// `plugin_config.rs::verify_caller_plugin_identity`.
pub(crate) async fn set_action_panel_html_impl(
    app: tauri::AppHandle,
    html: String,
    title: Option<String>,
    owning_plugin: Option<String>,
) -> Result<(), String> {
    use tauri::Manager;

    if html.is_empty() {
        return Err("HTML content cannot be empty".to_string());
    }

    let html_store = app.state::<crate::types::services::PluginHtmlStore>();
    let id = html_store.store(html, owning_plugin.clone());
    let protocol_url = format!("moss-plugin://local/{}", id);

    open_action_panel_for(app, Some(protocol_url), title, PanelReveal::OnLoad, owning_plugin).await
}

/// Open a URL in the system's default browser
#[tauri::command]
#[specta::specta]
pub async fn open_system_browser(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    if url.is_empty() {
        return Err("URL cannot be empty".to_string());
    }

    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| format!("Failed to open URL in browser: {}", e))
}

/// Reload or close the browser panel from its shell toolbar.
#[tauri::command]
#[specta::specta]
pub async fn browser_chrome_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    match action.as_str() {
        "reload" => browser::reload_browser_panel(&app),
        "close" => {
            browser::close_browser_panel(&app, None);
            Ok(())
        }
        other => Err(format!("Unknown browser chrome action: {other}")),
    }
}

/// Whether the browser panel holds the slot. A shell that started after the
/// panel opened never saw its `ActionPanelOpened`, so it asks before opening
/// the editor by itself.
#[tauri::command]
#[specta::specta]
pub fn browser_panel_open(app: tauri::AppHandle) -> bool {
    use tauri::Manager;
    app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_some()
}

/// Retry a failed login page load: the host reloads the browser-panel webview
/// and keeps it hidden until that load reports Finished.
///
/// The host owns the panel's visibility; the
/// overlay only paints the failure view and asks for a retry.
#[tauri::command]
#[specta::specta]
pub fn retry_browser_panel(app: tauri::AppHandle) -> Result<(), String> {
    browser::retry_browser_panel(&app)
}

/// Draw the drop over `panel`'s page and resolve at the dot: true while that
/// panel is still the open one (`browser::transition::shrink_drop`).
#[tauri::command]
#[specta::specta]
pub async fn drop_over_panel(app: tauri::AppHandle, panel: u64, look: browser::transition::DropLook) -> Result<bool, String> {
    Ok(browser::transition::shrink_drop(&app, panel, &look).await)
}

/// The shell's loading view for open `token` is on screen: its panel webview may be added.
/// Async, so the answer never queues behind the main thread it was painted on.
#[tauri::command]
#[specta::specta]
pub async fn action_panel_loading_painted(token: u32) {
    browser::cover::painted(token);
}

/// The countdown's end: close `panel` only while it is still the open panel,
/// so a page opened during the count is never closed by it.
#[tauri::command]
#[specta::specta]
pub async fn close_signed_in_panel(app: tauri::AppHandle, panel: u64) -> Result<(), String> {
    let Some(opener) = browser::open_panel_opener(panel) else { return Ok(()) };
    if browser::slide_shut(&app, opener.clone()) {
        return Ok(());
    }
    close_slot(app, opener.as_deref()).await
}

/// Run the TCP reachability probe and emit `LoginBrowserFailed` with the
/// resulting classification.
///
/// Called by the shell when blank-DOM detection fires (init-script emitted
/// `login-browser-dom-empty` event) or when the navigation timeout fires.
/// Runs the probe on the current tokio executor — never on the UI thread.
#[tauri::command]
#[specta::specta]
pub async fn probe_login_reachability(app: tauri::AppHandle) -> Result<(), String> {
    use crate::plugins::login_probe::{classify, run_login_probe};
    use crate::events::MossEvent;

    log::info!("[login-probe] Starting reachability probe (blank/timeout detected)");
    let results = run_login_probe().await;
    log::info!(
        "[login-probe] controls: {}/{}, target: {:?}",
        results.control1_ok,
        results.control2_ok,
        results.target
    );
    let reason = classify(&results);
    log::info!("[login-probe] classified as: {:?}", reason);
    if let Some(url) = browser::panel_url().and_then(|u| url::Url::parse(&u).ok()) {
        browser::log_sign_in_failure(&url, &format!("{reason:?}"));
    }

    // The panel hides before the shell learns of the failure, so no reveal can
    // show the page over the failure view.
    let blank = matches!(reason, crate::plugins::login_probe::LoginFailureReason::LoadedBlank);
    if !browser::fail_browser_panel(&app, blank) {
        return Ok(());
    }

    // Emit to the shell ("main" webview) only — NOT broadcast.
    use tauri::Emitter;
    let event = MossEvent::LoginBrowserFailed { reason };
    let json = serde_json::to_value(&event)
        .map_err(|e| format!("Failed to serialize LoginBrowserFailed: {}", e))?;
    app.emit_to("main", crate::events::MOSS_EVENT_CHANNEL, json)
        .map_err(|e| format!("Failed to emit LoginBrowserFailed: {}", e))?;

    Ok(())
}

/// Close the slot's CURRENT occupant. A live
/// browser-panel is what plugins mean by "the panel" (moss-api
/// closeBrowser) — destroying it leaves the warm editor panel untouched,
/// so NO re-warm is needed. With no browser-panel, fall through to the
/// legacy action-panel destroy + re-warm (email-compositor close and other
/// editor-surface destroy callers).
#[tauri::command]
#[specta::specta]
pub async fn close_action_panel(app: tauri::AppHandle) -> Result<(), String> {
    close_slot(app, None).await
}

/// `closer`: the plugin closing its own page, `None` for the person or moss.
pub(crate) async fn close_slot(app: tauri::AppHandle, closer: Option<&str>) -> Result<(), String> {
    if browser::close_browser_panel(&app, closer) {
        return Ok(());
    }
    close_action_panel_inner(app, true).await
}

/// `rewarm`: after destroying the webview, pre-warm a fresh hidden editor
/// panel so the next editor open is warm. Teardown
/// paths close the webview directly and never re-warm.
///
/// This destroys an EDITOR-SURFACE panel only
/// (editor/composer) — plugin pages live in browser-panel. The
/// moss-plugin:// store cleanup and the browser-closed contract emits
/// moved to browser::destroy_browser_panel: emitting browser-closed for an
/// editor destroy would falsely resolve a plugin's BrowserHandle.closed
/// while its browser-panel is still open.
pub(crate) async fn close_action_panel_inner(
    app: tauri::AppHandle,
    rewarm: bool,
) -> Result<(), String> {
    use tauri::Manager;

    if let Some(webview) = app.get_webview(ACTION_PANEL_LABEL) {
        crate::platform::close_webview(&webview)
            .map_err(|e| format!("Failed to close action-panel webview: {}", e))?;

        if let Some(state) = app.try_state::<crate::system::utils::DividerState>() {
            // Use the single-lock paired writer so full_width + panel_visible
            // are never observable in a partial-write window.
            state.set_full_width_and_visible(false, false);
            // The slot is empty now — clear the composer flag so a later prewarm
            // (plain editor) is never misreported as a composer.
            state.set_panel_is_composer(false);
        }

        window::restore_preview_full_width(&app);

        // prewarm re-checks preview liveness + label freeness on the main
        // thread, so a close racing a folder teardown degrades to a no-op.
        if rewarm {
            crate::editor::panel::prewarm_editor_panel(&app);
        }
    }

    Ok(())
}

/// Query the current divider position and total window width
#[tauri::command]
#[specta::specta]
pub async fn get_divider_info(app: tauri::AppHandle) -> Result<(f64, f64), String> {
    divider_info(&app)
}

/// Where a drag starts: the panel's width on screen and the window's width.
/// The shell's drag and the native one both start from this.
pub(crate) fn divider_info(app: &tauri::AppHandle) -> Result<(f64, f64), String> {
    use crate::system::utils::DividerState;
    use tauri::Manager;

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let (logical_width, _) = crate::platform::content_logical_size(&main_window)?;

    // A drag anchors to what is on screen; the committed split is the
    // fallback when no panel webview exists.
    let live_width = live_panel_logical_width(app);

    let position = live_width.unwrap_or_else(|| {
        app.try_state::<DividerState>()
            .map(|state| state.get_position())
            .unwrap_or(crate::system::utils::DEFAULT_ACTION_PANEL_WIDTH)
    });

    Ok((position, logical_width))
}

/// The action/browser panel's LIVE on-screen logical width, or `None` when no
/// panel webview exists. The live width never lags the visual geometry —
/// unlike the COMMITTED `DividerState.position`, which transient drag/merge
/// frames intentionally do not update — so collapse + drag anchors read this.
/// The browser-panel is checked first: the editor stays alive, hidden, under
/// it, and its width is not what is on screen.
pub(crate) fn live_panel_logical_width(app: &tauri::AppHandle) -> Option<f64> {
    use tauri::Manager;
    let scale = app.get_window("main").and_then(|w| w.scale_factor().ok())?;
    app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL)
        .or_else(|| app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL))
        .and_then(|w| crate::platform::child_webview_frame(&w))
        .map(|(_, size)| size.width as f64 / scale)
}

/// Set the divider position between action panel and preview webviews.
/// `commit=false` is a transient frame (drag move / morph sweep) — bounds
/// only; `commit=true` also persists the value as the user's chosen split
/// (`DividerState.position`). See `divider_commit_value` for the rationale.
#[tauri::command]
#[specta::specta]
pub async fn set_divider_position(
    app: tauri::AppHandle,
    position: f64,
    commit: bool,
) -> Result<(), String> {
    use tauri::Manager;

    // A drag during a close is almost always accidental (the divider is
    // sliding away under the cursor): the close finishes. Otherwise the drag
    // takes over from an open sweep.
    if !crate::system::panel_animator::cancel_for_drag() {
        return Ok(());
    }

    if !crate::platform::divider_shell_write_goes_through(commit) {
        return Ok(());
    }

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let (logical_width, logical_height) = crate::platform::content_logical_size(&main_window)?;

    crate::system::panel_animator::write_boundary(&app, position, logical_width, logical_height, commit)?;

    // A split chosen by dragging the edge of a full-width panel is a split.
    if commit {
        let full = app.try_state::<crate::system::utils::DividerState>().filter(|s| s.get_is_full_width());
        if let Some(state) = full {
            state.set_is_full_width(false);
            crate::system::preview_tiling::apply_preview_placement(&app);
        }
    }

    Ok(())
}

/// Update the surface tension bump SVGs in the action panel webview
#[tauri::command]
#[specta::specta]
pub async fn update_action_panel_bump(
    app: tauri::AppHandle,
    path_d: String,
    fill_d: String,
    stroke: String,
    stroke_width: f64,
    fill_color: String,
    visible: bool,
    conseq: Option<String>,
) -> Result<(), String> {
    use tauri::Manager;

    // Active-panel targeting: during a drag the bump SVGs render
    // in whichever panel occupies the slot — both creates inject
    // DIVIDER_BUMP_SCRIPT.
    let panel = app
        .get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL)
        .or_else(|| app.get_webview(ACTION_PANEL_LABEL));
    if let Some(panel) = panel {
        let bump_script = if visible {
            format!(
                "if(window.__moss_bump)window.__moss_bump({},{},{},{},{},true)",
                serde_json::to_string(&path_d).unwrap_or_default(),
                serde_json::to_string(&fill_d).unwrap_or_default(),
                serde_json::to_string(&stroke).unwrap_or_default(),
                stroke_width,
                serde_json::to_string(&fill_color).unwrap_or_default(),
            )
        } else {
            "if(window.__moss_bump)window.__moss_bump('','','',0,'',false)".to_string()
        };

        let conseq_script = if let Some(ref c) = conseq {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(c) {
                if v.get("visible").and_then(|v| v.as_bool()).unwrap_or(false) {
                    format!(
                        "if(window.__moss_conseq)window.__moss_conseq({},{},{},{},{},true)",
                        serde_json::to_string(
                            v.get("pathD").and_then(|v| v.as_str()).unwrap_or("")
                        )
                        .unwrap_or_default(),
                        serde_json::to_string(
                            v.get("fillD").and_then(|v| v.as_str()).unwrap_or("")
                        )
                        .unwrap_or_default(),
                        serde_json::to_string(
                            v.get("stroke").and_then(|v| v.as_str()).unwrap_or("")
                        )
                        .unwrap_or_default(),
                        v.get("strokeWidth").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        serde_json::to_string(
                            v.get("fillColor").and_then(|v| v.as_str()).unwrap_or("")
                        )
                        .unwrap_or_default(),
                    )
                } else {
                    "if(window.__moss_conseq)window.__moss_conseq('','','',0,'',false)"
                        .to_string()
                }
            } else {
                "if(window.__moss_conseq)window.__moss_conseq('','','',0,'',false)".to_string()
            }
        } else {
            "if(window.__moss_conseq)window.__moss_conseq('','','',0,'',false)".to_string()
        };

        let _ = panel.eval(&format!("{};{}", bump_script, conseq_script));
    }
    Ok(())
}

/// Toggle the thin accent line at the editor's right edge. A web page has none.
#[tauri::command]
#[specta::specta]
pub async fn set_action_panel_edge(
    app: tauri::AppHandle,
    visible: bool,
    color: String,
) -> Result<(), String> {
    use tauri::Manager;

    browser::divider::sync_input(&app);

    if let Some(panel) = app.get_webview(ACTION_PANEL_LABEL) {
        let script = format!(
            "if(window.__moss_edge)window.__moss_edge({},{})",
            visible,
            serde_json::to_string(&color).unwrap_or_else(|_| "\"\"".to_string()),
        );
        let _ = panel.eval(&script);
    }
    Ok(())
}

/// Fill the window with the panel's occupant, or restore it to the saved split.
#[tauri::command]
#[specta::specta]
pub async fn set_panel_full_width(
    app: tauri::AppHandle,
    full: bool,
    restore_position: Option<f64>,
) -> Result<(), String> {
    use crate::system::utils::{clamp_panel_width_to_window, DividerState, DEFAULT_ACTION_PANEL_WIDTH, MIN_PANEL_WIDTH};
    use tauri::Manager;

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let (logical_width, _) = crate::platform::content_logical_size(&main_window)?;
    let state = app.try_state::<DividerState>();
    if let Some(state) = &state {
        // The toggle only applies to an open panel.
        state.set_full_width_and_visible(full, true);
    }
    if !full {
        let raw = restore_position.unwrap_or(DEFAULT_ACTION_PANEL_WIDTH).max(MIN_PANEL_WIDTH);
        let position = clamp_panel_width_to_window(raw, logical_width);
        if let Some(state) = &state {
            state.set_position(position);
        }
        crate::events::emit_moss_event(&app, crate::events::MossEvent::DividerPositionChanged { position });
    }
    // Writes the panel's rect and the preview's placement from the state above.
    crate::system::preview_tiling::apply_preview_placement(&app);
    Ok(())
}

// ============================================================================
// Plugin Messaging Commands
// ============================================================================

/// Receive messages from plugins during hook execution.
///
/// One arm: the signal goes through `signal_route::route_signal`, the same
/// door the QuickJS host dispatch uses, so both paths feed the SAME
/// `PluginHookState` and the same reporter.
#[tauri::command]
#[specta::specta]
pub fn plugin_message(
    plugin_name: String,
    hook_name: String,
    message: super::signal_route::HookSignal,
    state: tauri::State<'_, PluginHookState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    super::signal_route::route_signal(
        &state,
        &*crate::events::tier2_reporter(Some(&app)),
        &plugin_name,
        &hook_name,
        message,
    );
    Ok(())
}

/// Read an allow-listed environment variable into the plugin engine.
///
/// Plugins (which run in QuickJS, not a Node context) have no direct
/// `process.env` access. The matters e2e harness needs the
/// `MOSS_MATTERS_TEST_PROFILE` value at plugin startup to
/// bypass auth and switch to public-fetch mode; without a Rust→TS bridge there's no path.
///
/// The allow-list lives in [`get_plugin_env_var_impl`] so this command
/// can't be abused as a generic env-var leak.
/// `async` so Tauri runs it on a worker instead of the main thread: resolving
/// the active environment reads `config.toml`, which the cloud can evict.
#[tauri::command]
#[specta::specta]
///
/// Takes the `AppHandle` rather than `State<'_, _>` because an async command
/// holding a borrowed input must return `Result`, and this one's `Option`
/// return is part of the plugin API surface.
pub async fn get_plugin_env_var(app: tauri::AppHandle, name: String) -> Option<String> {
    use tauri::Manager;
    let state = app.state::<AppState>();
    get_plugin_env_var_impl(&name, &state.active_environment())
}

// `resolve_matters_domain` lives beside `MATTERS_DOMAIN_FALLBACK` in
// `build::features::comment` — the build's comment renderer
// needs it, and the compiler stays clear of the plugin runtime, so
// the runtime names the build rather than the reverse. Re-exported here for
// the env-var allow-list above and its tests.
pub use crate::build::features::comment::resolve_matters_domain;

/// Tauri command bridge. Plugin TS code calls this via
/// `invoke("report_plugin_task_lifecycle_command", { ... })` — see
/// `packages/moss-api/src/utils/messaging.ts` `startTask()`.
///
/// The window context defaults to "main" if the command somehow lacks a
/// webview window (shouldn't happen in production but defensive for tests
/// that mock the invoker). WindowId is derived from the calling Tauri window
/// context at task-spawn time.
#[tauri::command]
#[specta::specta]
pub fn report_plugin_task_lifecycle_command(
    plugin_name: String,
    hook: PluginHook,
    trigger: TriggerContext,
    task_id: Option<TaskId>,
    lifecycle: PluginTaskLifecycle,
    window: tauri::Window,
    app: tauri::AppHandle,
    plugin_managers: tauri::State<'_, std::sync::Arc<crate::plugins::manager::ManagerCache>>,
) -> Result<TaskId, String> {
    let window_id = WindowId::from(window.label().to_string());

    // Same body as the QuickJS host arm (engine/host_fns.rs), over the same
    // managed singletons, so the two routes cannot diverge on what a report
    // means for the watchdog. A command always has a window, hence attended.
    let state = super::tauri_app_host::host_state_from_app(&app);
    let resolved = resolve_started_job_descriptor(&plugin_managers, &plugin_name, &lifecycle);
    report_plugin_task_lifecycle_with_descriptor(
        &state,
        true,
        resolved,
        window_id,
        &plugin_name,
        hook,
        trigger,
        task_id,
        lifecycle,
    )
}

/// The webview route's descriptor lookup: the manager cache. The QuickJS host
/// arm looks the same job up in the caller's grant snapshot; the normalization
/// both apply lives in `portable::resolve_started_job_descriptor`.
pub(crate) fn resolve_started_job_descriptor(
    plugin_managers: &crate::plugins::manager::ManagerCache,
    plugin_name: &str,
    lifecycle: &PluginTaskLifecycle,
) -> Option<ResolvedJobDescriptor> {
    moss_build::plugins::runtime::portable::resolve_started_job_descriptor(lifecycle, |id| {
        plugin_managers.resolve_job_descriptor(plugin_name, id)
    })
}

// ============================================================================
// Enumerated re-exports for non-command public symbols
// ============================================================================

pub use window::parse_browser_url;

// The headless (crossing) half extracted to `portable` — re-exported so
// existing `plugins::runtime::…` spellings keep resolving. The five HTTP/
// markdown COMMAND names stay defined above (thin wrappers): `command_list!`
// needs the defining path, and a re-export would collide with them anyway.
pub use portable::{
    get_plugin_env_var_impl, report_plugin_task_lifecycle,
    report_plugin_task_lifecycle_with_descriptor, PluginTaskHandleStore,
    PluginTaskLifecycle, ResolvedJobDescriptor,
};

// Native-binary seams moved to the `binary` sibling. Re-exported
// so existing `plugins::runtime::resolve_git_path`-style call sites — and the
// `command_list!` registry, whose order is fixed — keep their spelling.
pub use binary::{download_tool, resolve_git_path};

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
