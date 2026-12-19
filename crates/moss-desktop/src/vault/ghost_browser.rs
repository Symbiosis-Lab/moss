//! Thin WebKit binding for the Ghost import service. One session owns the
//! process-shared cookie jar; folder cancellation never skips native cleanup.
use std::sync::{Arc, atomic::{AtomicU8, Ordering}};
use tauri::Manager;
use super::ghost_import::{self, LoginPanel, Signal};

/// The running import: the admin origin its panel may show, and what the
/// person last asked of it.
pub(crate) struct Active {
    origin: url::Origin,
    signal: AtomicU8,
}

impl Active {
    fn signal(&self) -> Signal {
        Signal::from(self.signal.load(Ordering::Acquire))
    }

    fn send(&self, signal: Signal) {
        self.signal.store(signal as u8, Ordering::Release);
    }
}

fn state() -> Option<Arc<crate::infra::folder_state::DesktopFolderState>> {
    crate::system::folder_session::registry().current().map(|s| s.extension())
}

fn active() -> Option<Arc<Active>> {
    state()?.ghost_import.lock().unwrap().clone()
}

pub fn allow_navigation(url: &url::Url) -> bool {
    active().is_none_or(|active| active.signal() != Signal::Continue || active.origin == url.origin())
}

/// A trusted host workflow replacing this browser cancels the import first.
pub fn navigating_to(url: &url::Url) {
    if let Some(active) = active() {
        if active.origin != url.origin() {
            active.send(Signal::Cancel);
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn cancel_ghost_import(public_only: bool) {
    if let Some(active) = active() {
        active.send(if public_only { Signal::PublicOnly } else { Signal::Cancel });
    }
}

struct NativePanel {
    app: tauri::AppHandle,
    active: Arc<Active>,
    session: Arc<crate::system::folder_session::FolderSession>,
    opened: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl LoginPanel for NativePanel {
    async fn clear(&self, domain: &str) -> Result<(), String> {
        crate::platform::clear_cookies_for_domains(&self.app, &[domain.to_string()])
            .map_err(|_| "Could not clear Ghost's cookies. Import stopped.".into())
    }
    async fn open(&self, url: &url::Url) -> Result<(), String> {
        crate::plugins::runtime::browser::open_ghost_login(self.app.clone(), url.to_string()).await?;
        self.opened.store(true, Ordering::Release);
        Ok(())
    }
    async fn cookies(&self, domain: &str) -> Result<Vec<crate::system::window::ExtractedCookie>, String> {
        crate::system::window::get_any_webview_cookies(&self.app, domain).await
    }
    async fn close(&self) -> Result<(), String> {
        // A switch can already have replaced the panel with another workflow.
        if self.opened.load(Ordering::Acquire)
            && crate::plugins::runtime::browser::has_panel_origin(&self.active.origin) {
            crate::plugins::runtime::browser::close_browser_panel(&self.app, None);
        }
        Ok(())
    }
    fn signal(&self) -> Signal {
        if self.session.cancel.is_cancelled() || (self.opened.load(Ordering::Acquire)
            && self.app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_none()) {
            return Signal::Cancel;
        }
        self.active.signal()
    }
}

struct Lease(Arc<crate::infra::folder_state::DesktopFolderState>);
impl Drop for Lease {
    fn drop(&mut self) { *self.0.ghost_import.lock().unwrap() = None; }
}

#[tauri::command]
#[specta::specta]
pub async fn start_ghost_import(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    source: String,
    folder: String,
    shown_admin: String,
    typed: bool,
    recursive: bool,
) -> Result<crate::scrape::ScrapeResult, crate::scrape::ImportError> {
    let folder = crate::vault::fs::validate_entry_path(&state.require_project_path()?, &folder)?;
    let folder_str = folder.to_string_lossy().into_owned();
    let registry = app.state::<Arc<crate::tasks::TaskRegistry>>().inner().clone();
    let name = url::Url::parse(&source).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default();
    if !ghost_import::bundle::PRIVATE_STORAGE {
        let options = moss_build::vault::import::ImportOptions { recursive, own_site: crate::scrape::own_site(&source, typed), ..Default::default() };
        return crate::scrape::run_import_with_registry(source, folder_str, options, &name, registry, "main".into()).await;
    }
    let project = state.require_project_path()?;
    let session = crate::infra::folder_state::session_for(&project).ok_or("The import folder is no longer open.")?;
    let cache = app.path().app_cache_dir().map_err(|_| "Private import cache is unavailable.")?;
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    let cache = ghost_import::bundle::storage_outside_site(&cache, &project)?;
    let data = ghost_import::bundle::storage_outside_site(&data, &project)?;
    if ghost_import::bundle::pending_members(&data, &project)?.is_some() {
        return Err("Readers from your last import are still waiting. Discard them first.".into());
    }
    let admin_url = ghost_import::resolve_admin(&source).await?;
    if admin_url.as_str() != shown_admin {
        return Err("Ghost's sign-in address changed. Continue again to see it.".into());
    }
    let active = Arc::new(Active { origin: admin_url.origin(), signal: AtomicU8::new(Signal::Continue as u8) });
    let folder_state = session.extension::<crate::infra::folder_state::DesktopFolderState>();
    {
        let mut current = folder_state.ghost_import.lock().unwrap();
        if current.is_some() {
            return Err("Finish the current Ghost import first.".into());
        }
        *current = Some(active.clone());
    }
    let lease = Lease(folder_state);
    let panel = NativePanel { app: app.clone(), active, session: session.clone(), opened: false.into() };
    let exported = ghost_import::export(&panel, &source, &cache, admin_url).await?;
    drop(lease);
    let toast_app = app.clone();
    let own_site = crate::scrape::own_site(&source, typed);
    let (result, kept) = ghost_import::import_export(exported, own_site, &data, &project, |staged, options, missing| async move {
        let options = moss_build::vault::import::ImportOptions { recursive, ..options };
        if missing {
            toast(&toast_app, "This Ghost account could export content only.".into());
        }
        let input = staged.map_or(source, |export| export.to_string_lossy().into_owned());
        crate::scrape::run_import_with_registry(input, folder_str, options, &name, registry, "main".into()).await
    }).await;
    if kept {
        announce_waiting_readers(&app, &data, &project);
    }
    result
}

fn toast(app: &tauri::AppHandle, message: String) {
    crate::system::feedback_router::present_toast_feedback(app,
        crate::events::MossEvent::ShowToast(crate::system::utils::ToastPayload::ack(message)), true);
}

/// The toast key of [`waiting_readers_toast`]'s one action: Settings ▸ Subscribers.
pub const OPEN_SUBSCRIBERS_ACTION: &str = "readers:open";

/// Says how many readers an import left waiting, and opens the place to add them.
fn waiting_readers_toast(lang: crate::infra::app_config::AppLanguage, readers: usize) -> crate::system::utils::ToastPayload {
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    let what = if readers == 1 { t("readers_waiting_one").to_string() } else {
        t("readers_waiting").replace("{count}", &readers.to_string())
    };
    crate::system::utils::ToastPayload {
        actions: Some(vec![crate::system::utils::ToastAction::new(t("readers_open"), OPEN_SUBSCRIBERS_ACTION)]),
        // Readers nobody adds get no email, so the toast waits to be seen.
        await_attention: Some(true),
        ..crate::system::utils::ToastPayload::advisory(what, moss_build::advisory::Severity::ShippedDegraded)
    }
}

/// Says how many readers an import left waiting for the folder, if any.
pub(crate) fn announce_waiting_readers(app: &tauri::AppHandle, data: &std::path::Path, folder: &std::path::Path) {
    if let Ok(Some(waiting)) = ghost_import::bundle::pending_members(data, folder) {
        if waiting.readers == 0 { return; }
        let toast = waiting_readers_toast(crate::infra::app_config::app_language(), waiting.readers);
        crate::system::feedback_router::present_toast_feedback(app, crate::events::MossEvent::ShowToast(toast), true);
    }
}

/// The readers an earlier import left for `folder`, asked before a folder is
/// prepared, so it may not exist yet. Counts and an opaque id only, never
/// member paths or data.
#[tauri::command]
#[specta::specta]
pub fn pending_import_members(app: tauri::AppHandle, folder: String)
    -> Result<Option<ghost_import::bundle::MemberReport>, String> {
    let folder = std::path::PathBuf::from(folder);
    if !folder.is_absolute() {
        return Err("Choose a folder.".into());
    }
    if !folder.exists() {
        return Ok(None);
    }
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    Ok(ghost_import::bundle::pending_members(&data, &folder)?.map(|record| record.report()))
}

/// Adds the readers of the list `pending_import_members` reported as
/// subscribers to the whole site, then deletes the list. The addresses stay
/// native; the renderer gets only how many were added.
#[tauri::command]
#[specta::specta]
pub async fn add_import_members(app: tauri::AppHandle, folder: String, id: String) -> Result<usize, String> {
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    let path = std::path::Path::new(&folder);
    let rows: Vec<_> = ghost_import::bundle::pending_emails(&data, path, &id)?.into_iter()
        .map(|email| crate::email::types::ImportRow { email, scope: String::new() })
        .collect();
    let added = rows.len();
    crate::email::commands::email_import_subscribers(app, folder.clone(), rows).await?;
    ghost_import::bundle::remove_pending_members(&data, path, &id)?;
    Ok(added)
}

/// Deletes the list `pending_import_members` reported, by its id.
#[tauri::command]
#[specta::specta]
pub fn discard_import_members(app: tauri::AppHandle, folder: String, id: String) -> Result<(), String> {
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    ghost_import::bundle::remove_pending_members(&data, std::path::Path::new(&folder), &id)
}
