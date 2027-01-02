//! Ephemeral `browser-panel` webview lifecycle.
//!
//! External URLs and moss-plugin:// HTML pages (everything plugins open that
//! is NOT editor/editor.html) live here, NOT in the persistent editor
//! `action-panel`. Create/destroy flow, the below-titlebar y-offset, the
//! native navigation identity, and the shell's loading-spinner contract (the
//! ActionPanelLoaded hide) are all browser-panel-specific.
//!
//! Single-slot UX (enforced HERE and in editor/commands.rs):
//! - opening the browser panel flush-then-hides a VISIBLE editor (the
//!   close path — the editor webview survives warm, no re-warm needed);
//! - opening the editor/composer destroys the browser panel (the
//!   browser-closed contract fires so moss-api BrowserHandle.closed
//!   resolves — packages/moss-api/src/utils/browser.ts:139).

use moss_build::engine::app_host::{FillError, PanelReveal};
use tauri::Manager;

use super::super::commands::{
    BrowserCloseReason, BrowserClosedPayload, BROWSER_PANEL_LABEL,
    DIVIDER_BUMP_SCRIPT, RELOAD_KEYS_SCRIPT, URL_OBSERVER_SCRIPT,
};
use crate::system::utils::{
    golden_ratio_browser_width, panel_slot_geometry, DividerState,
    DEFAULT_ACTION_PANEL_WIDTH,
};

mod loading;
mod fill;
mod park;
pub(super) use park::cover;
pub use fill::{CodeRule, EditorFill, EditorFillControl, EditorFillCover, EditorFillPart, EditorFillPicture, EditorFillRules, EditorFillTarget, HeadingsRule, TablesRule};
pub(crate) use fill::deadline;
/// Public so that `tests/panel_input_native.rs` runs the app's own drops.
pub use fill::pictures;
pub mod chrome;
pub mod divider;
mod hold;
pub(crate) mod load;
mod popup;
pub mod transition;
mod watch;
mod write;
pub(crate) use hold::{hold_browser_panel, open_panel_opener, slide_shut};
pub(crate) use popup::log_failure as log_sign_in_failure;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use chrome::Leaving;
use loading::PanelLoad;
use moss_build::types::events::LoginKind;

/// The one browser-panel webview's loading state and the URL the host last began
/// or committed in it, behind one lock. Retry reads the URL, not `webview.url()`,
/// which wry unwraps from a possibly nil WKWebView.URL.
struct PanelRecord {
    load: PanelLoad,
    url: Option<String>,
    login: Option<LoginKind>,
    title: Option<String>,
    identity: chrome::Identity,
    /// The watch that may run over the page; see `watch::Token`.
    watch: u64,
    /// The document the article is in, with no fill to follow: its `documentId` in `fill_editor.js`.
    filled: Option<f64>,
}
#[derive(serde::Serialize, specta::Type)]
pub struct BrowserSnapshot {
    panel: super::window::ActionPanelOpened,
    state: BrowserDisplay,
}

#[derive(serde::Serialize, specta::Type, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
enum BrowserDisplay {
    Loading,
    Failed,
    Ready,
}

#[derive(Debug, PartialEq)]
enum Deadline {
    Ignore,
    Retry { requested: bool },
    Show,
}

impl PanelRecord {
    fn open(&mut self, url: Option<String>, title: Option<String>, login: Option<LoginKind>) {
        self.identity.reset(url.is_some());
        self.url = url;
        self.title = title;
        self.login = login;
    }
    /// The strip's title and the login it shows, which the shell draws in its own words.
    fn chrome(&self) -> (String, Option<LoginKind>) {
        (derive_panel_title(self.url.as_deref().unwrap_or_default(), self.title.clone()), self.login)
    }
    fn snapshot(&self, width: f64) -> Option<BrowserSnapshot> {
        let state = match self.load {
            PanelLoad::Absent => return None,
            PanelLoad::Loading { .. } => BrowserDisplay::Loading,
            PanelLoad::Failed { .. } => BrowserDisplay::Failed,
            _ => BrowserDisplay::Ready,
        };
        let (title, login) = self.chrome();
        Some(BrowserSnapshot { panel: super::window::opened_for_browser(width, title, login, None), state })
    }
    fn owns_ghost(&self, origin: &url::Origin) -> bool {
        self.login == Some(LoginKind::Ghost) && self.url.as_deref().and_then(|value| url::Url::parse(value).ok())
            .is_some_and(|url| &url.origin() == origin)
    }

    fn transfer_ghost(&mut self, origin: &url::Origin) -> Result<(u64, u64), String> {
        if !self.owns_ghost(origin) { return Err("Import cancelled.".into()); }
        self.open(None, Some("Ghost".into()), None);
        self.load.open_without_url();
        Ok(self.identity.page())
    }

    fn retire_page(&mut self, expected: (u64, u64)) -> Option<Leaving> {
        (expected.0 != 0 && self.identity.page() == expected)
            .then(|| self.hand_to(None, None, Self::close))
    }

    fn pending_login(&self) -> Option<(u64, u64)> {
        self.login?;
        let id = self.load.navigation()?;
        self.identity.awaits_commit().then_some((self.identity.instance, id))
    }

    fn fail_pending(&mut self, attempt: (u64, u64)) -> bool {
        self.pending_login() == Some(attempt) && self.load.fail()
    }

    fn on_deadline(&mut self, instance: u64, id: u64) -> Deadline {
        if self.identity.instance != instance || self.load.is_failed() || self.load.navigation() != Some(id) {
            return Deadline::Ignore;
        }
        if !self.identity.has_commit() { return self.fail_missing(); }
        if self.load.reveal(id, false) { Deadline::Show } else { Deadline::Ignore }
    }

    fn fail_missing(&mut self) -> Deadline {
        self.load.fail();
        Deadline::Retry { requested: self.identity.requested }
    }

    /// Whether `plugin`'s page is the one that failed to load.
    fn failed_for(&self, plugin: &str) -> bool {
        self.load.is_failed() && self.opener().as_deref() == Some(plugin)
    }

    /// A failed Ghost sign-in takes no late page: its retry is a new webview.
    fn refuses_late_page(&self) -> bool {
        self.load.is_failed() && self.login == Some(LoginKind::Ghost)
    }

    fn restart_ghost(&mut self, page: (u64, u64)) -> Option<(url::Url, (u64, u64))> {
        if self.identity.page() != page || self.login != Some(LoginKind::Ghost)
            || !self.identity.awaits_commit() { return None; }
        let url = url::Url::parse(self.url.as_deref()?).ok()?;
        self.identity.reset(true);
        self.identity.instance = next_navigation();
        self.load.open_without_url();
        Some((url, self.identity.page()))
    }

    fn abandon_retry(&mut self, page: (u64, u64)) -> bool {
        if self.identity.page() != page { return false; }
        // The add failed. Close as a slot waiting without a child.
        self.load.open_without_url();
        true
    }
    fn close(&mut self) {
        self.load.closed();
        self.open(None, None, None);
        self.identity.instance = 0;
    }
}
/// Every change of the panel's page and opener: see [`PanelRecord::hand_to`].
fn change_page(next: Option<String>, by: Option<&str>, change: impl FnOnce(&mut PanelRecord)) -> Leaving {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).hand_to(next, by, change)
}

/// Process-wide like the webview's label.
static PANEL: Mutex<PanelRecord> = Mutex::new(PanelRecord {
    load: PanelLoad::Absent,
    url: None,
    login: None,
    title: None,
    identity: chrome::Identity::new(),
    watch: 0,
    filled: None,
});
/// Source of navigation ids. A deadline or Finished for an older id is ignored.
static NAVIGATION_SEQ: AtomicU64 = AtomicU64::new(0);
/// A slow document may be shown here. A missing one needs Retry.
const LOAD_DEADLINE: std::time::Duration = std::time::Duration::from_secs(15);

fn with_panel_load<T>(f: impl FnOnce(&mut PanelLoad) -> T) -> T {
    f(&mut PANEL.lock().unwrap_or_else(|e| e.into_inner()).load)
}

/// The page the browser panel shows now, if any.
pub(crate) fn panel_url() -> Option<String> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).url.clone()
}

/// Whether the page last opened in the panel has yet to commit its document.
pub(crate) fn panel_awaits_commit() -> bool {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.awaits_commit()
}

pub(crate) fn has_panel_origin(origin: &url::Origin) -> bool {
    let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
    record.owns_ghost(origin)
}

/// Keep the same divider while Ghost gives its slot to the local import.
/// Reset native identity before hiding the child so late page callbacks cannot reveal it.
pub(crate) async fn ghost_transfer(app: &tauri::AppHandle, origin: &url::Origin) -> Result<(u64, u64), String> {
    let _opening = OPENING.lock().await;
    let page = PANEL.lock().unwrap_or_else(|e| e.into_inner()).transfer_ghost(origin)?;
    if let Err(error) = enter_loading(app, LoadStart::NoUrl, divider_width(app), None, |_| Ok(())) {
        retire_slot(app, page);
        return Err(error);
    }
    Ok(page)
}

// OPENING excludes reuse of the webview label between retirement and cleanup.
fn retire_slot(app: &tauri::AppHandle, page: (u64, u64)) {
    let leaving = PANEL.lock().unwrap_or_else(|e| e.into_inner()).retire_page(page);
    if let Some(leaving) = leaving {
        if !destroy_left(app, BrowserCloseReason::Programmatic, leaving) { end_wait(app); }
        super::window::restore_preview_full_width(app);
    }
}

pub(crate) async fn close_ghost_slot(app: &tauri::AppHandle, page: (u64, u64)) {
    let _opening = OPENING.lock().await;
    retire_slot(app, page);
}

pub(crate) async fn close_ghost_login(app: &tauri::AppHandle, origin: &url::Origin) {
    let _opening = OPENING.lock().await;
    let page = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        record.owns_ghost(origin).then(|| record.identity.page())
    };
    if let Some(page) = page { retire_slot(app, page); }
}

pub(crate) fn owns_transfer(page: (u64, u64)) -> bool {
    hold::is_open_page(page)
}

/// End the signed-in webview before clearing cookies. Its empty slot belongs to the import.
pub(crate) async fn retire_ghost_child(app: &tauri::AppHandle, page: (u64, u64)) -> Result<(), String> {
    let _opening = OPENING.lock().await;
    if let Some(view) = app.get_webview(BROWSER_PANEL_LABEL).filter(|_| hold::is_open_page(page)) {
        crate::platform::close_webview(&view).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn opener() -> Option<String> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).opener()
}

fn next_navigation() -> u64 {
    NAVIGATION_SEQ.fetch_add(1, Ordering::Relaxed) + 1
}

pub(super) fn open_snapshot(app: &tauri::AppHandle) -> Option<BrowserSnapshot> {
    let width = divider_width(app);
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).snapshot(width)
}

fn panel_chrome() -> (String, Option<LoginKind>) {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).chrome()
}

/// Start a navigation the panel waits for: the webview stays hidden until its
/// page reports Finished, or the deadline shows it.
fn begin_loading_navigation(app: &tauri::AppHandle) {
    let id = next_navigation();
    let instance = {
        let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        record.load.begin_navigation(id);
        record.identity.instance
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LOAD_DEADLINE).await;
        let on_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            let app = on_main;
            let outcome = PANEL.lock().unwrap_or_else(|e| e.into_inner()).on_deadline(instance, id);
            match outcome {
                Deadline::Ignore => return,
                Deadline::Retry { requested } => {
                    report_not_loaded(&app, requested);
                    return;
                }
                Deadline::Show => {}
            }
            log::info!(
                target: "plugin",
                "[browser-panel] load deadline: showing page that never reported Finished",
            );
            if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
                let _ = webview.show();
            }
            crate::events::emit_moss_event(&app, crate::events::MossEvent::ActionPanelLoaded);
        });
    });
}

/// No page came by the deadline: the shell says so over the hidden webview.
fn report_not_loaded(app: &tauri::AppHandle, requested: bool) {
    hide_failed(app);
    crate::events::emit_moss_event_to(app, "main", crate::events::MossEvent::LoginBrowserFailed {
        reason: crate::plugins::login_probe::LoginFailureReason::NotLoaded,
        host: String::new(),
    });
    log::warn!(target: "plugin", "[browser-panel] no page at deadline (navigation accepted: {requested})");
}

fn hide_failed(app: &tauri::AppHandle) {
    if let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) {
        park::park(&webview, false);
        let _ = webview.hide();
    }
}

/// Where a load starts: `Navigation` waits for the navigation the caller
/// begins, `NoUrl` waits for a later one.
#[derive(Clone, Copy)]
enum LoadStart {
    Navigation,
    /// A navigation whose page stays parked until its fill ends.
    Parked,
    NoUrl,
}

/// The one entry into the Loading state. Hides the panel webview when one
/// exists, unless the closing drop holds its page, begins the wait with its deadline, runs `act` on the webview (the
/// navigation itself), then emits ActionPanelOpened as the create path does, so
/// the shell raises #moss-panel-loading. `act` runs after the wait has begun,
/// since a Finished that arrived earlier would be ignored.
fn enter_loading(
    app: &tauri::AppHandle,
    start: LoadStart,
    width: f64,
    cover: Option<u32>,
    act: impl FnOnce(&tauri::Webview) -> Result<(), String>,
) -> Result<(), String> {
    let (title, login) = panel_chrome();
    let webview = app.get_webview(BROWSER_PANEL_LABEL);
    if let Some(webview) = webview.as_ref().filter(|_| with_panel_load(|s| s.hides_for_navigation())) {
        cover_page(webview, &start)?;
    }
    match start {
        LoadStart::Navigation => begin_loading_navigation(app),
        LoadStart::Parked => park::begin_navigation(app),
        LoadStart::NoUrl => with_panel_load(|s| s.open_without_url()),
    }
    if let Some(webview) = &webview {
        act(webview)?;
    }
    log::info!(
        target: "plugin",
        "[browser-panel] ActionPanelOpened (width={:.0}, title={:?}, login={:?})",
        width,
        title,
        login,
    );
    crate::events::emit_moss_event(
        app,
        crate::events::MossEvent::ActionPanelOpened(super::window::opened_for_browser(
            width, title, login, cover,
        )),
    );
    Ok(())
}

/// Out of sight while it loads: parked when its page fills first, else hidden.
fn cover_page(webview: &tauri::Webview, start: &LoadStart) -> Result<(), String> {
    if matches!(start, LoadStart::Parked) {
        park::park(webview, true);
        return Ok(());
    }
    park::park(webview, false);
    webview.hide().map_err(|e| format!("Failed to hide browser-panel: {}", e))
}

/// The panel's width as the divider holds it.
fn divider_width(app: &tauri::AppHandle) -> f64 {
    app.try_state::<DividerState>().map(|s| s.get_position()).unwrap_or(DEFAULT_ACTION_PANEL_WIDTH)
}

/// Loading label before a native page identity exists. Plugin HTML never
/// derives a name from its internal store URL; its caller supplies the name.
pub(crate) fn derive_panel_title(url: &str, title: Option<String>) -> String {
    title.unwrap_or_else(|| {
        url::Url::parse(url)
            .ok()
            .filter(|u| u.scheme() != "moss-plugin")
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.split('.').next().unwrap_or("Plugin").to_string())
            })
            .map(|s| {
                let mut chars = s.chars();
                match chars.next() {
                    None => String::new(),
                    Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                }
            })
            .unwrap_or_else(|| "Plugin".to_string())
    })
}

/// Extract the `PluginHtmlStore` id from a `moss-plugin://local/<id>` URL,
/// or `None` for any other scheme. Mirrors the id encoding in
/// `runtime.rs::set_action_panel_html` (`moss-plugin://local/{id}`).
/// Used to track which moss-plugin page the browser panel is showing so its
/// store entry can be freed at teardown WITHOUT reading the live webview URL.
fn moss_plugin_id_from_url(url: &url::Url) -> Option<String> {
    if url.scheme() == "moss-plugin" {
        Some(url.path().trim_start_matches('/').to_string())
    } else {
        None
    }
}

/// Open `url` in the browser panel (the body of the public
/// `open_action_panel` command).
pub(crate) async fn open_browser_panel(
    app: tauri::AppHandle,
    url: String,
    title: Option<String>,
    plugin: Option<String>,
    reveal: PanelReveal,
) -> Result<(), String> {
    let parsed = super::window::parse_browser_url(&url)?;
    let login = super::window::is_matters_login_url(&parsed).then_some(LoginKind::Matters);
    let reveal = park::opened(plugin.as_deref(), reveal);
    let start = if reveal == PanelReveal::AfterFill { LoadStart::Parked } else { LoadStart::Navigation };
    open_browser_panel_as(app.clone(), url, title, login, plugin.clone(), start).await?;
    if let Some(plugin) = plugin {
        watch::opened(&app, &plugin);
    }
    Ok(())
}

pub(crate) async fn open_ghost_login(app: tauri::AppHandle, url: String) -> Result<(), String> {
    open_browser_panel_as(app, url, Some("Ghost".into()), Some(LoginKind::Ghost), None, LoadStart::Navigation).await
}

/// One page opens in the panel at a time: a second one waits, and then finds the
/// webview there to navigate instead of creating it again.
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn open_browser_panel_as(
    app: tauri::AppHandle, url: String, title: Option<String>, login: Option<LoginKind>, plugin: Option<String>,
    start: LoadStart,
) -> Result<(), String> {
    let parsed_url = super::window::parse_browser_url(&url)?;
    let _opening = OPENING.lock().await;
    if login != Some(LoginKind::Ghost) {
        crate::vault::ghost_browser::cancel_ghost_import(false);
    }
    crate::vault::ghost_browser::navigating_to(&parsed_url);
    // Track which moss-plugin:// page (if any) the panel will show, so teardown
    // frees its store entry by this id instead of reading the live WKWebView URL
    // (which panics when the URL is nil). None for a
    // non-plugin page (Matters/OAuth login, web).
    let plugin_id = moss_plugin_id_from_url(&parsed_url);
    // Captured before parsed_url is moved into navigate()/create() below —
    // this is the correlator begin_browser_panel_navigation records and the
    // wry page-load hook compares its committed URL against.
    let target_url = parsed_url.as_str().to_string();

    // A live browser-panel is navigated in place (never
    // close+recreate — the divider/overlap churn bug class), then the
    // shell's split chrome is idempotently re-asserted at the CURRENT
    // width via a re-emitted ActionPanelOpened.
    if panel_open(&app) {
        log::info!(
            target: "plugin",
            "[browser-panel] navigate-in-place → {} (login: {:?})",
            parsed_url.origin().ascii_serialization(),
            login,
        );
        let html_store = app.state::<crate::types::services::PluginHtmlStore>();
        // MUST run before navigate(): navigate() only dispatches, so the
        // OLD page's JS stays alive until the new document commits — this
        // clears the committed owner for that whole window BEFORE the old
        // page could possibly exploit it (see BrowserPanelNavigation's doc).
        html_store.begin_browser_panel_navigation(&target_url, plugin_id.clone());
        let by = plugin.clone();
        change_page(plugin, by.as_deref(), |r| r.open_in_place(target_url.clone(), title, login)).end(&app);
        // Re-assert the slot-visible state before the shell's divider is emitted.
        if let Some(state) = app.try_state::<DividerState>() {
            state.set_full_width_and_visible(false, true);
        }
        let width = divider_width(&app);
        hold::regrow_if_sliding(&app, width);
        // The helper emits ActionPanelOpened FIRST so the shell's showDivider()
        // runs before apply_preview_placement fires PreviewTiling{tiled:false,
        // inset:x}; that event corrects tiledMode and leaves the InsetLeft model.
        enter_loading(&app, start, width, None, move |webview| {
            webview
                .navigate(parsed_url)
                .map_err(|e| format!("Failed to navigate: {}", e))?;
            html_store.set_current_browser_page(plugin_id);
            Ok(())
        })?;
        // Tile the preview after the shell has set up its chrome (InsetLeft:
        // keeps preview at full-window, emits PreviewTiling{tiled:false,inset:x}).
        crate::system::preview_tiling::apply_preview_placement(&app);
        return Ok(());
    }

    hide_visible_editor_for_browser(&app).await;

    crate::system::window_controller::prepare_to_show(&app).await;

    // Login-path diagnostic: read parsed_url before the create call
    // moves it.
    log::info!(
        target: "plugin",
        "[browser-panel] create → {} (login: {:?})",
        parsed_url.origin().ascii_serialization(),
        login,
    );
    // Record the HTML owner before mounting; only the native commit grants it.
    let html_store = app.state::<crate::types::services::PluginHtmlStore>();
    html_store.begin_browser_panel_navigation(&target_url, plugin_id.clone());
    let by = plugin.clone();
    change_page(plugin, by.as_deref(), |r| r.open(Some(target_url.clone()), title, login)).end(&app);
    let result = create_browser_panel_multiwebview(&app, parsed_url, start).await;
    if result.is_err() {
        change_page(None, by.as_deref(), PanelRecord::close).end(&app);
    }
    crate::system::window_controller::reconcile_activation_policy(&app);
    result?;
    html_store.set_current_browser_page(plugin_id);
    Ok(())
}

/// Single-slot: a VISIBLE editor flush-then-hides before a browser panel takes
/// the slot. The editor webview survives warm.
async fn hide_visible_editor_for_browser(app: &tauri::AppHandle) {
    // Single-slot: a VISIBLE editor flush-then-hides (close path —
    // close_editor_panel flushes WHILE VISIBLE, normalizes, hides, and
    // emits ActionPanelClosed so the shell drops the editor's split chrome
    // before the browser's ActionPanelOpened rebuilds it). The editor
    // webview is NOT destroyed — it stays warm for the next open. A hidden
    // warm panel needs nothing (clean + already chrome-less).
    let editor_visible = app
        .try_state::<DividerState>()
        .map(|s| s.get_panel_visible())
        .unwrap_or(false);
    if editor_visible && crate::editor::panel::panel_is_editor_surface(&app) {
        let _ = crate::editor::panel::close_editor_panel(app.clone()).await;

        // A still-running close morph would shrink the new browser panel and later
        // hide its slot with a late ActionPanelClosed. Stop it and finish the close
        // here, so the editor's one ActionPanelClosed precedes ActionPanelOpened.
        if crate::system::panel_animator::is_closing() {
            crate::system::panel_animator::cancel_morph();
            let app_for_close = app.clone();
            let _ = app.run_on_main_thread(move || {
                crate::editor::panel::finish_editor_close(&app_for_close);
                crate::system::panel_animator::end_close();
            });
        }
    }
}

/// Create the browser-panel child webview (today's external-URL create flow,
/// re-homed): golden-ratio width, below-titlebar frame, navigation identity +
/// bump scripts, ActionPanelLoaded on finish, ActionPanelOpened emit.
async fn create_browser_panel_multiwebview(
    app: &tauri::AppHandle,
    parsed_url: url::Url,
    start: LoadStart,
 ) -> Result<(), String> {

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let (logical_width, logical_height) = crate::platform::content_logical_size(&main_window)?;

    let browser_width = golden_ratio_browser_width(logical_width);
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_position(browser_width);
        // Mark the slot VISIBLE, in the split — mirroring the editor
        // present_panel. This is what lets `apply_preview_placement` plan `Tiled`
        // for the browser-panel; without it the preview stayed `Full` at origin 0
        // while the shell inset `<body>` from the right, shoving the preview to
        // the centre with a right-hand gap (the matters-panel
        // case). `destroy_browser_panel` clears these on every close path.
        state.set_full_width_and_visible(false, true);
    }

    let (slot_x, slot_y, slot_w, slot_h) = panel_slot_geometry(true, browser_width, logical_height);

    // Z-order invariant: any preview (re)mount
    // precedes panel creation, so the panel (added later via add_child)
    // always overlays the full-window preview. Fail loudly in ALL builds.
    if app.get_webview("preview").is_none() {
        return Err(
            "browser-panel mount requires a live preview child (z-order invariant: \
             preview mounts before the panel so the panel always overlays)"
                .to_string(),
        );
    }
    // Same fresh pre-add re-check as the action-panel create (the 18x
    // duplicate-webview race class): a sibling call may have registered the
    // label while this async fn awaited the macOS activation sleep.
    if panel_open(app) {
        return Ok(());
    }

    // The shell's showDivider() must run before apply_preview_placement fires
    // PreviewTiling{tiled:false, inset:browser_width}; the helper emits first.
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.instance = next_navigation();
    let (token, paint) = cover::expect();
    enter_loading(app, start, browser_width, Some(token), |_| Ok(()))?;
    let slot = (slot_x, slot_y, slot_w, slot_h);
    let added = cover::then(paint, cover::CAP, || add_on_main_thread(app, main_window, parsed_url, start, slot))
        .await
        .ok_or_else(|| "browser-panel closed while opening".to_string())?;
    added.await.map_err(|_| "browser-panel was never added".to_string())??;

    // Place the preview at full-window with the InsetLeft model (origin 0,
    // auto-resize on; PreviewTiling{tiled:false, inset:browser_width} drives
    // --action-panel-width in the shell). The browser-panel webview exists now
    // (add_child above), so the panel_rect write positions both rects correctly.
    crate::system::preview_tiling::apply_preview_placement(app);

    Ok(())
}

/// `add_child` and the park or hide share one main-thread turn, so the new
/// webview never paints a frame of its own over the loading view.
fn add_on_main_thread(
    app: &tauri::AppHandle,
    main_window: tauri::Window,
    parsed_url: url::Url,
    start: LoadStart,
    slot: (f64, f64, f64, f64),
) -> tokio::sync::oneshot::Receiver<Result<(), String>> {
    let (done, added) = tokio::sync::oneshot::channel();
    let on_main = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = done.send(add_panel_webview(&on_main, &main_window, parsed_url, start, slot));
    });
    added
}

/// Add the panel webview over the painted loading view, parked or hidden at once.
fn add_panel_webview(
    app: &tauri::AppHandle,
    main_window: &tauri::Window,
    parsed_url: url::Url,
    start: LoadStart,
    (slot_x, slot_y, slot_w, slot_h): (f64, f64, f64, f64),
) -> Result<(), String> {
    use tauri::{LogicalPosition, LogicalSize};

    // Locale parity with the legacy create (harmless for external pages,
    // load-bearing for moss-plugin:// pages that read __MOSS_LOCALE__).
    let locale = crate::infra::app_config::ensure_language_detected(app);
    let is_login = panel_chrome().1.is_some();
    let locale_script = format!("window.__MOSS_LOCALE__ = {:?};", locale.as_locale_str());
    let instance = PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.instance;
    if instance == 0 { return Err("Panel closed before opening".into()); }
    let mut builder = crate::system::window_controller::webview_builder(
        BROWSER_PANEL_LABEL,
        tauri::WebviewUrl::External(parsed_url),
    )
    .initialization_script(&locale_script)
    // Tauri's own handler answers every drag itself, and the page would see none.
    .disable_drag_drop_handler()
    .on_navigation(move |url| {
        // A picture dropped where the page has no use for one would open over the draft.
        if url.scheme() == "file" || !crate::vault::ghost_browser::allow_navigation(url) { return false; }
        let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        if record.refuses_late_page() || !record.identity.accepts_navigation(instance) { return false; }
        record.identity.requested = true;
        true
    });
    builder = popup::attach(builder, app);
    for script in panel_scripts() {
        builder = builder.initialization_script(script);
    }
    if let Some(script) = load::script(app) {
        builder = builder.initialization_script(script);
    }
    builder = builder.on_page_load(move |webview, payload| {
        use tauri::webview::PageLoadEvent;
        match payload.event() {
            PageLoadEvent::Started => {
                log::info!(
                    target: "plugin",
                    "[browser-panel] page-load Started: {}",
                    payload.url().origin().ascii_serialization(),
                );
                let late = {
                    let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
                    if record.refuses_late_page() || !record.identity.commit(instance, payload.url().as_str()) { return; }
                    record.url = Some(payload.url().to_string());
                    record.load.arrive_late()
                };
                if late {
                    let _ = webview.show();
                    crate::events::emit_moss_event(&webview, crate::events::MossEvent::ActionPanelLoaded);
                }
                transition::redraw_on_commit(&webview, instance);
                crate::events::emit_panel_chrome_changed(webview.app_handle());
                // A document is arriving: however long its scripts take, the
                // connection works, so the shell's no-load watchdog stands down.
                if is_login {
                    crate::events::emit_moss_event(&webview, crate::events::MossEvent::LoginDocumentArrived);
                }
                // The commit point on every desktop backend wry supports —
                // WKWebView's didCommitNavigation, WebView2's ContentLoading,
                // WebKitGTK's LoadEvent::Committed — so the previous
                // document's JS context is guaranteed dead by the time this
                // fires. Only a commit whose URL still matches the most
                // recent begin_browser_panel_navigation call is honored; see
                // BrowserPanelNavigation's doc for why that is the correct
                // (and sufficient) per-navigation correlator.
                use tauri::Manager;
                if let Some(store) =
                    webview.app_handle().try_state::<crate::types::services::PluginHtmlStore>()
                {
                    store.commit_browser_panel_navigation(payload.url().as_str());
                }
                popup::hide_all(webview.app_handle());
                park::committed(webview.app_handle());
            }
            PageLoadEvent::Finished => {
                let (reveal, parked) = {
                    let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
                    if record.load.is_failed() || !record.identity.is_current(instance, payload.url().as_str()) { return; }
                    let load = &mut record.load;
                    let reveal = load.navigation().is_some_and(|id| load.reveal(id, true));
                    (reveal, load.is_parked() || load.is_guarded())
                };
                crate::events::emit_panel_chrome_changed(webview.app_handle());
                log::info!(
                    target: "plugin",
                    "[browser-panel] page-load Finished: {}",
                    payload.url().origin().ascii_serialization(),
                );
                // The loading view stays up over a parked page until its reveal.
                if parked {
                    park::finished(webview.app_handle());
                    return;
                }
                if reveal {
                    // Still parked when its fill ended before it came.
                    park::park(&webview, false);
                    let _ = webview.show();
                }
                crate::events::emit_moss_event(
                    &webview,
                    crate::events::MossEvent::ActionPanelLoaded,
                );
            }
        }
    });
    let browser_panel = main_window
        .add_child(builder, LogicalPosition::new(slot_x, slot_y), LogicalSize::new(slot_w, slot_h))
        .map_err(|e| format!("Failed to add browser-panel webview: {}", e))?;
    crate::platform::place_new_child_webview(&browser_panel, crate::system::utils::logical_rect(slot_x, slot_y, slot_w, slot_h));
    let _ = browser_panel.with_webview(|native| crate::platform::isolate_page_from_user_fonts(&native));
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::system::window_chrome::reconcile_chrome(main_window);
    cover_page(&browser_panel, &start)
}

/// Open the browser panel with no URL yet: the shell paints its loading view
/// until a page is navigated to. A live webview is hidden and keeps its place;
/// otherwise the single-slot editor is flushed and no webview is created.
pub(crate) async fn open_loading_browser_panel(
    app: tauri::AppHandle,
    title: Option<String>,
    plugin: Option<String>,
) -> Result<(), String> {
    let _opening = OPENING.lock().await;
    crate::vault::ghost_browser::cancel_ghost_import(false);
    if !panel_open(&app) {
        hide_visible_editor_for_browser(&app).await;
        crate::system::window_controller::prepare_to_show(&app).await;
        let main_window = app
            .get_window("main")
            .ok_or_else(|| "Main window not found".to_string())?;
        let (logical_width, _) = crate::platform::content_logical_size(&main_window)?;
        if let Some(state) = app.try_state::<DividerState>() {
            state.set_position(golden_ratio_browser_width(logical_width));
        }
    }
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_full_width_and_visible(false, true);
    }
    let width = divider_width(&app);
    let by = plugin.clone();
    change_page(plugin, by.as_deref(), |r| r.open(None, title, None)).end(&app);
    enter_loading(&app, LoadStart::NoUrl, width, None, |_| Ok(()))?;
    crate::system::preview_tiling::apply_preview_placement(&app);
    Ok(())
}

pub(super) fn login_probe_target() -> Option<((u64, u64), url::Url)> {
    let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
    Some((record.pending_login()?, url::Url::parse(record.url.as_deref()?).ok()?))
}

pub(super) fn fail_browser_panel(app: &tauri::AppHandle, attempt: (u64, u64)) -> bool {
    if !PANEL.lock().unwrap_or_else(|e| e.into_inner()).fail_pending(attempt) { return false; }
    hide_failed(app);
    true
}

/// Sign in pressed again over `plugin`'s page that failed to load: load it
/// again. The sign-in that opened it still runs and sees the page through.
pub(crate) fn retry_failed_page(app: &tauri::AppHandle, plugin: &str) -> Result<(), String> {
    if !PANEL.lock().unwrap_or_else(|e| e.into_inner()).failed_for(plugin) { return Ok(()); }
    retry_browser_panel(app)
}

/// Retry after a failure: reload the page as a new navigation, hidden until it
/// reports Finished or the deadline shows it. No-op when the panel is closed.
pub(crate) fn retry_browser_panel(app: &tauri::AppHandle) -> Result<(), String> {
    if !panel_open(app) {
        return Ok(());
    }
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_panel_visible(true);
    }
    reload_as_navigation(app)?;
    crate::system::preview_tiling::apply_preview_placement(app);
    Ok(())
}

/// The toolbar's Reload: a shown page reloads in place, a hidden one (failed or
/// waiting) as a new navigation, the only kind whose finish shows it. Unlike
/// Retry it keeps the divider: the toolbar exists only while the panel holds its slot.
pub(crate) fn reload_browser_panel(app: &tauri::AppHandle) -> Result<(), String> {
    let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) else {
        return Ok(());
    };
    if with_panel_load(|s| s.is_shown()) {
        return webview.reload().map_err(|e| format!("Failed to reload browser-panel: {}", e));
    }
    reload_as_navigation(app)
}

fn reload_as_navigation(app: &tauri::AppHandle) -> Result<(), String> {
    let width = divider_width(app);
    let ghost = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        (record.login == Some(LoginKind::Ghost) && record.identity.awaits_commit())
            .then_some(record.identity.page())
    };
    if let Some(page) = ghost {
        return retry_ghost(app, page);
    }
    // A page that never committed has nothing to reload, and its first load may
    // still be pending: go to the address it was opened at instead.
    let uncommitted = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        (!record.identity.has_commit()).then(|| record.url.clone()).flatten()
    };
    enter_loading(app, LoadStart::Navigation, width, None, move |webview| {
        match uncommitted.as_deref().and_then(|u| url::Url::parse(u).ok()) {
            Some(url) => webview.navigate(url),
            None => webview.reload(),
        }
        .map_err(|e| format!("Failed to reload browser-panel: {}", e))
    })
}

/// Wry does not expose the WKNavigation of a callback. A fresh child
/// distinguishes two attempts at the same address without closing the slot.
fn retry_ghost(app: &tauri::AppHandle, page: (u64, u64)) -> Result<(), String> {
    let on_main = app.clone();
    app.run_on_main_thread(move || {
        // Never wait on the UI thread for an open that itself needs the UI thread.
        let Ok(_opening) = OPENING.try_lock() else { return; };
        let app = &on_main;
        let Some(window) = app.get_window("main") else { return; };
        let Some(old) = app.get_webview(BROWSER_PANEL_LABEL) else { return; };
        let Ok((_, height)) = crate::platform::content_logical_size(&window) else { return; };
        let width = divider_width(app);
        let slot = panel_slot_geometry(true, width, height);
        let retry = PANEL.lock().unwrap_or_else(|e| e.into_inner()).restart_ghost(page);
        let Some((url, attempt)) = retry else { return; };
        let result = crate::platform::close_webview(&old).map_err(|e| e.to_string())
            .and_then(|_| enter_loading(app, LoadStart::Navigation, width, None, |_| Ok(())))
            .and_then(|_| add_panel_webview(app, &window, url, LoadStart::Navigation, slot));
        if let Err(error) = result {
            log::warn!(target: "plugin", "[browser-panel] Ghost retry failed: {error}");
            if PANEL.lock().unwrap_or_else(|e| e.into_inner()).abandon_retry(attempt) {
                retire_slot(app, attempt);
            }
        }
    }).map_err(|e| e.to_string())
}

/// Whether a browser panel is open, shown or not.
pub(crate) fn panel_open(app: &tauri::AppHandle) -> bool {
    app.get_webview(BROWSER_PANEL_LABEL).is_some()
}

/// Destroy the browser-panel webview synchronously, firing the browser-closed
/// contract; every teardown runs through here. Returns whether a panel existed.
/// `closer` is the plugin closing its own page; any other close ends the
/// opener's copy (`syndicate::end_copy`). The emit targets `EventTarget::App`,
/// never a broadcast: the quickjs engine bridge listens there, and moss-api's
/// browser.ts awaits it.
pub(crate) fn destroy_browser_panel(app: &tauri::AppHandle, reason: BrowserCloseReason, closer: Option<&str>) -> bool {
    // A panel opened on a press waits with no webview until a page comes.
    let waiting = with_panel_load(|s| matches!(*s, PanelLoad::Loading { navigation: None })) | cover::drop_waiting();
    destroy_left(app, reason, change_page(None, closer, PanelRecord::close)) || (waiting && end_wait(app))
}

/// Close a loading panel that never got its page: no webview to close and no
/// plugin waiting on `browser-closed`.
fn end_wait(app: &tauri::AppHandle) -> bool {
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_full_width_and_visible(false, false);
    }
    true
}

fn destroy_left(app: &tauri::AppHandle, reason: BrowserCloseReason, leaving: Leaving) -> bool {
    popup::destroy_all(app);
    let Some(webview) = app.get_webview(BROWSER_PANEL_LABEL) else {
        return false;
    };
    // Free a moss-plugin:// page's store entry by the id tracked at open, never
    // `webview.url()`: wry unwraps `WKWebView.URL`, nil before the first commit.
    let html_store = app.state::<crate::types::services::PluginHtmlStore>();
    if let Some(id) = html_store.take_current_browser_page() {
        html_store.remove(&id);
    }
    // Clear the open path's `panel_visible`, or the next preview placement would
    // tile the preview at the panel's width with no panel on screen.
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_full_width_and_visible(false, false);
    }
    let payload = BrowserClosedPayload { reason };
    close_in_order(
        leaving.ends(),
        |plugin| crate::plugins::syndicate::shut_copy(app, plugin),
        || {
            use tauri::Emitter;
            let _ = app.emit_to(tauri::EventTarget::App, "browser-closed", &payload);
        },
        || {
            let _ = crate::platform::close_webview(&webview);
        },
        |plugin| crate::plugins::syndicate::copy_page_closed(app, plugin),
    );
    true
}

/// The order of a close: the copy of whoever did not close its own page is shut
/// first, so a hook answering the `announce` at once cannot win; the webview closes
/// before `freed` lets the send open another page, so that page never navigates
/// the closing one in place.
fn close_in_order(ends: Option<&str>, shut: impl FnOnce(&str) -> bool, announce: impl FnOnce(), close: impl FnOnce(), freed: impl FnOnce(&str)) {
    let ending = ends.filter(|plugin| shut(plugin));
    announce();
    close();
    if let Some(plugin) = ending {
        freed(plugin);
    }
}

/// Programmatic close: destroy, then re-assert the preview's bounds. Returns
/// whether a panel was closed. The warm editor panel is untouched, so nothing
/// re-warms.
pub(crate) fn close_browser_panel(app: &tauri::AppHandle, closer: Option<&str>) -> bool {
    if !destroy_browser_panel(app, BrowserCloseReason::Programmatic, closer) {
        return false;
    }
    super::window::restore_preview_full_width(app);
    true
}

/// Close `opener`'s page as its own change; another's page stays.
pub(crate) fn close_panel_of(app: &tauri::AppHandle, opener: &str) {
    let leaving = PANEL.lock().unwrap_or_else(|e| e.into_inner()).close_of(opener);
    if leaving.is_some_and(|l| destroy_left(app, BrowserCloseReason::Programmatic, l)) {
        super::window::restore_preview_full_width(app);
    }
}

/// The fixed init scripts every browser-panel page gets after its locale.
/// `RELOAD_KEYS_SCRIPT` only on Windows: only WebView2 reloads a page on a
/// key, and on macOS a page's preventDefault would keep Cmd+R from reaching
/// View ▸ Reload Preview.
fn panel_scripts() -> Vec<&'static str> {
    let mut scripts = vec![DIVIDER_BUMP_SCRIPT, URL_OBSERVER_SCRIPT];
    if cfg!(target_os = "windows") {
        scripts.push(RELOAD_KEYS_SCRIPT);
    }
    scripts
}

// --- moss-api fillEditor -------------------------------------------------

/// Whether `panel_url` is an https page on one of `domains` or a subdomain of one.
pub(crate) fn on_plugin_domain(panel_url: &str, domains: &[String]) -> bool {
    let Ok(url) = url::Url::parse(panel_url) else { return false };
    url.scheme() == "https" && url.host_str().is_some_and(|host| domains.iter().any(|d| crate::plugins::cookie_store::cookie_on_domain(Some(host), d)))
}

/// The answer where no script may run: the panel is closed, or on another site,
/// a sign-in page say.
fn no_editor(panel_url: Option<&str>, domains: &[String]) -> Option<serde_json::Value> {
    let url = panel_url.unwrap_or_default();
    (!on_plugin_domain(url, domains)).then(|| no_editor_at(url))
}

fn no_editor_at(url: &str) -> serde_json::Value {
    serde_json::json!({ "result": "no-editor", "placed": 0, "missing": [], "url": url })
}

/// Whose pages `plugin_name` may fill. `here`: this platform can fill at all.
fn fillable_domains(here: bool, project_path: &str, plugin_name: &str) -> Result<Vec<String>, FillError> {
    if !here {
        return Err(FillError::NotRun("filling an editor in the panel is only available on macOS".into()));
    }
    crate::plugins::cookie_store::resolve_plugin_domains(project_path, plugin_name).map_err(FillError::NotRun)
}

/// Fill the panel's editor for `plugin`, once its caller is known to be
/// `plugin`: the panel must be on one of `plugin`'s own domains.
pub(crate) async fn fill_panel_for_plugin(
    app: tauri::AppHandle,
    project_path: &str,
    plugin_name: &str,
    fill: EditorFill,
) -> Result<serde_json::Value, FillError> {
    let domains = fillable_domains(crate::platform::FILLS_EDITORS, project_path, plugin_name)?;
    if let Some(answer) = no_editor(panel_url().as_deref(), &domains) {
        return Ok(answer);
    }
    let timeout = deadline(&fill);
    let answer = fill::fill(&app, &fill, timeout).await?;
    watch::filled(&fill, &answer);
    Ok(answer)
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
