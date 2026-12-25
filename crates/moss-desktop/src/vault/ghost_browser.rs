//! Thin WebKit binding for the Ghost import service. One session owns the
//! process-shared cookie jar; folder cancellation never skips native cleanup.
use std::sync::{Arc, atomic::{AtomicU8, Ordering}};
use tauri::Manager;
use crate::plugins::runtime::browser;
use crate::system::FolderSession;
use crate::scrape::{ImportError, ImportTask};
use super::ghost_import::{self, LoginPanel, Signal};

/// The running import: the admin origin its panel may show, and what the
/// person last asked of it.
struct Active {
    origin: url::Origin,
    signal: AtomicU8,
    cancel: moss_build::vault::import::CancellationToken,
}

impl Active {
    fn signal(&self) -> Signal {
        Signal::from(self.signal.load(Ordering::Acquire))
    }

    fn send(&self, signal: Signal) {
        self.signal.store(signal as u8, Ordering::Release);
        if signal == Signal::Cancel { self.cancel.cancel(); }
    }
}

// WebKit shares a cookie jar even across folder changes. Cancelling the
// previous folder does not release it until logout and clearing finish.
static ACTIVE: std::sync::Mutex<Option<Arc<Active>>> = std::sync::Mutex::new(None);

fn active() -> Option<Arc<Active>> {
    ACTIVE.lock().unwrap().clone()
}

/// Whether an import holds the panel's slot, which the editor an empty site
/// opens by itself must leave alone: closing the slot cancels the import.
pub(crate) fn holds_slot() -> bool {
    active().is_some()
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

struct NativePanel<'a> {
    task: &'a ImportTask,
    transfer: std::sync::OnceLock<(u64, u64)>,
    app: tauri::AppHandle,
    active: Arc<Active>,
    opened: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl LoginPanel for NativePanel<'_> {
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
    async fn transferring(&self) -> Result<(), String> {
        let page = browser::ghost_transfer(&self.app, &self.active.origin).await?;
        let _ = self.transfer.set(page);
        self.task.handle.progress(None, Some(crate::infra::app_advisory::t("ghost_exporting")));
        Ok(())
    }
    async fn close(&self) -> Result<(), String> {
        if let Some(&page) = self.transfer.get() {
            return browser::retire_ghost_child(&self.app, page).await;
        }
        // A switch can already have replaced the panel with another workflow.
        if self.opened.load(Ordering::Acquire) {
            browser::close_ghost_login(&self.app, &self.active.origin).await;
        }
        Ok(())
    }
    fn signal(&self) -> Signal {
        let owns = self.transfer.get().map_or_else(|| browser::has_panel_origin(&self.active.origin), |&page| browser::owns_transfer(page));
        if self.task.cancel.is_cancelled() || (self.opened.load(Ordering::Acquire) && !owns) {
            return Signal::Cancel;
        }
        self.active.signal()
    }
}

impl Drop for NativePanel<'_> {
    fn drop(&mut self) {
        if let Some(&page) = self.transfer.get() {
            let app = self.app.clone();
            tauri::async_runtime::spawn(async move { browser::close_ghost_slot(&app, page).await; });
        }
    }
}

struct Lease;

impl Lease {
    fn acquire(owner: Arc<Active>) -> Result<Self, String> {
        let mut current = ACTIVE.lock().unwrap();
        if current.is_some() { return Err(ghost_import::Refusal::ImportRunning.into()); }
        *current = Some(owner);
        Ok(Self)
    }
}

impl Drop for Lease {
    fn drop(&mut self) { *ACTIVE.lock().unwrap() = None; }
}

#[cfg(test)]
static LEASE_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn ghost_cancellation_holds_the_cookie_jar_until_cleanup_even_for_the_same_site() {
    let _one_at_a_time = LEASE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let owner = || Arc::new(Active {
        origin: url::Url::parse("https://writer.example/").unwrap().origin(),
        cancel: Default::default(), signal: AtomicU8::new(Signal::Continue as u8),
    });
    let first = owner();
    let lease = Lease::acquire(first.clone()).unwrap();
    first.cancel.cancel();
    assert!(Lease::acquire(owner()).is_err());
    drop(lease);
    assert!(Lease::acquire(owner()).is_ok());
}

#[test]
fn a_ghost_import_holds_the_slot_until_it_ends() {
    let _one_at_a_time = LEASE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!holds_slot());
    let lease = Lease::acquire(Arc::new(Active {
        origin: url::Url::parse("https://writer.example/").unwrap().origin(),
        cancel: Default::default(), signal: AtomicU8::new(Signal::Continue as u8),
    })).unwrap();
    assert!(holds_slot());
    drop(lease);
    assert!(!holds_slot());
}

#[test]
fn a_cancelled_or_failed_sign_in_gives_an_empty_site_its_editor_back() {
    let site = tempfile::tempdir().unwrap();
    assert!(owes_editor(false, site.path(), true));
    assert!(!owes_editor(true, site.path(), true), "the import brought the content");
    assert!(!owes_editor(false, site.path(), false), "another site is open now");
    std::fs::write(site.path().join("mine.md"), "Mine").unwrap();
    assert!(!owes_editor(false, site.path(), true), "a site with files opens no editor unasked");
    // Asked once the import has ended, whichever way it ended.
    let source = include_str!("ghost_browser.rs");
    let body = &source[source.find("\npub async fn start_ghost_import(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.find("task.track(").unwrap() < body.find("if owes_editor(").expect("the end of an import asks"));
}

#[tokio::test]
async fn ghost_reopening_the_folder_retires_the_old_import_before_cancellation() {
    let registry = crate::system::FolderSessionRegistry::new();
    let folder = tempfile::tempdir().unwrap();
    let first = registry.open(folder.path()).await;
    let reopened = registry.open(folder.path()).await;
    assert!(!first.cancel.is_cancelled());
    assert!(!current(&first));
    assert!(current(&reopened));
}

fn current(session: &FolderSession) -> bool {
    session.is_current() && !session.cancel.is_cancelled()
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
) -> Result<crate::scrape::ScrapeResult, crate::scrape::ImportError> {
    let session = state.project_path().as_deref().and_then(crate::infra::folder_state::session_for)
        .ok_or("The import folder is no longer open.")?;
    let project = session.folder.clone();
    let folder = crate::vault::fs::validate_entry_path(&project, &folder)?;
    if !current(&session) || folder.canonicalize().map_err(|_| "Import folder unavailable.")? != project.canonicalize().map_err(|_| "Site unavailable.")? {
        return Err("The import folder is no longer open.".into());
    }
    let folder_str = folder.to_string_lossy().into_owned();
    let registry = app.state::<Arc<crate::tasks::TaskRegistry>>().inner().clone();
    let name = url::Url::parse(&source).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default();
    if !ghost_import::bundle::PRIVATE_STORAGE {
        let options = moss_build::vault::import::ImportOptions { recursive: true, own_site: crate::scrape::own_site(&source, typed), ..Default::default() };
        return crate::scrape::run_import_with_registry(source, folder_str, options, &name, registry, "main".into()).await;
    }
    let destination = ghost_import::destination(&project, || current(&session))?;
    let cache = app.path().app_cache_dir().map_err(|_| "Private import cache is unavailable.")?;
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    let cache = ghost_import::bundle::storage_outside_site(&cache, &project)?;
    let data = ghost_import::bundle::storage_outside_site(&data, &project)?;
    if ghost_import::bundle::pending_members(&data, &project)?.is_some() {
        return Err(String::from(ghost_import::Refusal::ReadersWaiting).into());
    }
    if !destination() { return Err("The import folder is no longer open.".into()); }
    let task = ImportTask::start(registry, "main".into(), session.cancel.child_token(), Some("Ghost"));
    task.handle.progress(None, Some(crate::infra::app_advisory::t("ghost_opening")));
    let run = async {
        let admin_url = tokio::select! {
            _ = task.cancel.cancelled() => return Err(ImportError::from("Import cancelled.")),
            result = ghost_import::resolve_admin(&source) => result?,
        };
        if admin_url.as_str() != shown_admin {
            return Err(String::from(ghost_import::Refusal::AddressChanged).into());
        }
        let active = Arc::new(Active { origin: admin_url.origin(), cancel: task.cancel.clone(), signal: AtomicU8::new(Signal::Continue as u8) });
        let _lease = Lease::acquire(active.clone())?;
        if !destination() || task.cancel.is_cancelled() { return Err("Import cancelled.".into()); }
        let mut panel = NativePanel {
            app: app.clone(), active, opened: false.into(), transfer: Default::default(), task: &task,
        };
        let exported = match ghost_import::export(&panel, &source, &cache, admin_url).await {
            Ok(exported) => exported,
            Err(error) => {
                if let Some(page) = panel.transfer.take() { browser::close_ghost_slot(&app, page).await; }
                return Err(error.into());
            }
        };
        let signed_in = matches!(&exported, ghost_import::Export::Bundle(_));
        let own_site = crate::scrape::own_site(&source, typed);
        let job = &task;
        let live = || destination() && !job.cancel.is_cancelled();
        let (result, kept) = import_and_tell(exported, own_site, &data, &project, &live, |staged, options, missing| {
            let app = app.clone();
            let session = session.clone();
            async move {
                let options = moss_build::vault::import::ImportOptions { recursive: true, ..options };
                if missing { toast(&app, ghost_import::Refusal::ContentOnly.into()); }
                let input = staged.map_or(source, |export| export.to_string_lossy().into_owned());
                if !live() { return Err(ImportError::from("Import cancelled.")); }
                job.run(input, folder_str, options, &name, || {
                    crate::build_shell::watch::import_ready(Some(&app), &session);
                }).await
            }
        }, |left_out| crate::system::feedback_router::present_toast_feedback(&app, crate::events::MossEvent::ShowToast(left_out), true)).await;
        if let Some(page) = panel.transfer.take() {
            browser::close_ghost_slot(&app, page).await;
        }
        if signed_in && result.is_ok() && live() {
            let readers = if kept { ghost_import::bundle::queue_subscribers(&data, &project).map(Some) } else { Ok(None) };
            let ready = readers.is_ok();
            if live() { readers_changed(&app, readers); }
            if ghost_import::bundle::subscribers::transfer::TRANSFER_ENABLED && live() {
                Box::pin(install_newsletter(&app, &project, &live)).await?;
                if ready && kept && live() { ghost_import::bundle::subscribers::transfer::resume(&app, &session); }
            }
        }
        result
    };
    let result = task.track(Box::pin(run)).await;
    if owes_editor(result.is_ok(), &project, current(&session)) {
        let _ = crate::onboarding::return_to_editor(app.clone());
    }
    task.finish(result)
}

/// An import that ended without content leaves its empty site the editor that
/// the sign-in hid or kept from opening.
fn owes_editor(imported: bool, site: &std::path::Path, open: bool) -> bool {
    !imported && open && crate::scrape::is_empty_site(site, site)
}

/// [`ghost_import::import_export`], then `announce` when it brought the public
/// site only: nothing else on screen says that the readers stayed behind.
pub(super) async fn import_and_tell<T, E, F, Fut>(exported: ghost_import::Export, own_site: Option<String>, data: &std::path::Path, folder: &std::path::Path,
    live: impl Fn() -> bool, import: F, announce: impl FnOnce(crate::system::utils::ToastPayload)) -> (Result<T, E>, bool)
where F: FnOnce(Option<std::path::PathBuf>, moss_build::vault::import::ImportOptions, bool) -> Fut,
      Fut: std::future::Future<Output = Result<T, E>>,
      E: From<String> {
    let public_only = matches!(exported, ghost_import::Export::PublicOnly);
    let (result, kept) = ghost_import::import_export(exported, own_site, data, folder, live, import).await;
    if public_only && result.is_ok() {
        let words = crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), "ghost_readers_left_out");
        announce(crate::system::utils::ToastPayload::advisory(words, moss_build::advisory::Severity::ShippedDegraded).persistent());
    }
    (result, kept)
}

// A restart may resume a transfer, never an installation the publisher undid.
async fn install_newsletter(app: &tauri::AppHandle, folder: &std::path::Path, live: impl Fn() -> bool) -> Result<(), String> {
    use crate::preview::takeover::{require_runtime, RuntimeAction};
    let path = folder.to_str().ok_or("Site unavailable.")?;
    let _owner = require_runtime(app, folder, RuntimeAction::Plugins).await?;
    finish_install(path, live, crate::plugins::plugin_install::rebuild_after_config_write(app, path), || {
        crate::events::emit_moss_event(app, crate::events::MossEvent::EmailChannelInstalled { folder: path.into() });
    }).await
}

pub(super) async fn finish_install(path: &str, live: impl Fn() -> bool,
    rebuild: impl std::future::Future<Output = Result<(), String>>, announce: impl FnOnce()) -> Result<(), String> {
    if !live() { return Err("Import cancelled.".into()); }
    // The write is committed before the rebuild, even if rebuilding fails.
    crate::plugins::plugin_config::install_imported_email_channel_impl(path, async {
        if !live() { return Err("Import cancelled.".into()); }
        let result = rebuild.await;
        if !live() { return Err("Import cancelled.".into()); }
        announce();
        result
    }).await?;
    if !live() { return Err("Import cancelled.".into()); }
    Ok(())
}

#[tokio::test]
async fn ghost_committed_channel_refreshes_even_when_rebuilding_fails() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().to_str().unwrap();
    let mut notices = 0;
    let fail = async { Err("build failed".to_string()) };
    assert_eq!(finish_install(path, || true, fail, || notices += 1).await.unwrap_err(), "build failed");
    finish_install(path, || true, async { panic!("already installed") }, || notices += 1).await.unwrap();
    assert_eq!(notices, 1);
}

#[tokio::test]
async fn ghost_retired_import_cannot_install_or_announce_to_the_next_folder() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().to_str().unwrap();
    let live = std::cell::Cell::new(false);
    assert!(finish_install(path, || live.get(), async { panic!("retired") }, || panic!("stale")).await.is_err());
    assert!(!root.path().join(".moss/config.toml").exists());
    live.set(true);
    assert!(finish_install(path, || live.get(), async { live.set(false); Ok(()) }, || panic!("stale")).await.is_err());
}

fn readers_changed(app: &tauri::AppHandle, result: Result<Option<usize>, String>) {
    match result {
        Ok(None) => return,
        Ok(Some(_)) => return crate::events::emit_moss_event(app, crate::events::MossEvent::LocalSubscribersChanged),
        Err(_) => (),
    }
    let lang = crate::infra::app_config::app_language();
    toast(app, crate::infra::app_strings::app_t(lang, "ghost_readers_retry").into());
}

/// Only a completed, signed-in import may resume its local handoff.
pub(crate) fn resume_readers(app: &tauri::AppHandle, session: &Arc<FolderSession>) {
    if !ghost_import::bundle::PRIVATE_STORAGE { return; }
    let Ok(data) = app.path().app_data_dir() else { return; };
    if !data.join("imports").is_dir() { return; }
    let app = app.clone();
    let session = session.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if !current(&session) { return; }
        let result = ghost_import::bundle::recover_subscribers(&data, &session.folder);
        let ready = result.is_ok();
        if current(&session) { readers_changed(&app, result); }
        if ready && current(&session) { ghost_import::bundle::subscribers::transfer::resume(&app, &session); }
    });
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
pub async fn add_import_members(app: tauri::AppHandle, webview: tauri::Webview, folder: String, id: String) -> Result<usize, String> {
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    let path = std::path::Path::new(&folder);
    if let Some(session) = ghost_import::bundle::subscribers::transfer::manual_session(webview.label(), path)? {
        let count = ghost_import::bundle::subscribers::append_csv(&data, path, &id)?;
        ghost_import::bundle::subscribers::transfer::resume(&app, &session);
        if session.is_current() && !session.cancel.is_cancelled() { readers_changed(&app, Ok(Some(count))); }
        return Ok(count);
    }
    let rows: Vec<_> = ghost_import::bundle::pending_emails(&data, path, &id)?.into_iter()
        .map(|email| crate::email::types::ImportRow { email, scope: String::new() })
        .collect();
    let added = rows.len();
    crate::email::commands::legacy_import(app, folder.clone(), rows).await?;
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
