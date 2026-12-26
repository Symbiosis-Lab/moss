//! Auto-Update Management
//!
//! Checks for an update, offers it, and installs it. The whole flow lives here:
//! a window only draws the toasts built in [`feedback`] and sends back the key
//! of the button that was pressed.
//!
//! # Architecture
//!
//! The updater checks in the background shortly after launch, then about once
//! a day and after a wake ([`schedule`]), whether or not any window is open.
//! What it finds is kept in `PendingUpdateState`.
//! A window that opens later is handed the offer as it mounts ([`standing_toast`]),
//! so an update found while no window existed is not lost.
//!
//! A background find is NOT announced when it is found. It is announced once the
//! installer has been fetched and verified, and once per version, so the offer
//! the user sees is one whose button only restarts — nobody is asked to decide
//! and then wait through a 38 MB download. If the pre-download fails the offer is made anyway, with the
//! button back to downloading on click. A manual check is announced immediately:
//! the user is watching a check and is owed its answer.
//!
//! After the offer, the update stays on one quiet line in the launcher and its
//! settings ([`line`]) until it is installed.
//!
//! The app menu "Check for Updates..." item calls `start_manual_check`, which
//! answers with a toast whatever it finds. The offer's button calls
//! [`start_install`]: download what is missing, install, restart.

use crate::infra::app_config::AppLanguage;
use crate::system::utils::ToastPayload;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;

pub mod feedback;
pub mod line;
pub mod network_failure;
mod place;
pub mod progress;
mod proxy;
pub mod record;
pub mod schedule;
pub mod site_requirement;
/// Parking the verified installer on disk between the pre-download and the
/// click. Split out because its integrity rules (version, length, content
/// hash) are a self-contained concern with one caller — `ensure_downloaded`.
pub mod spool;
pub use network_failure::{classify_network_failure, NetworkFailureClass};
use line::{line_changed, note_check};
use proxy::{apply_system_proxy, updater_endpoint};
use progress::{percent_of, ProgressThrottle};
use spool::{invalidate_stale_installer, spool_dir, spool_installer, SpooledInstaller};

/// Bound for the updater request so the check can never hang. The
/// `tauri-plugin-updater` `check()` is otherwise unbounded; on a black-holed
/// network the spinner would spin forever ("click does nothing"). 10s is the
/// same order as the deployment-probe timeout.
const UPDATER_TIMEOUT: Duration = Duration::from_secs(10);

/// The updater both checks use: bounded by [`UPDATER_TIMEOUT`] (`app.updater()`
/// has no timeout, so a black-holed network would spin forever), and routed
/// like the browser by [`apply_system_proxy`], so the check works behind the
/// GFW.
fn build_updater(app: &tauri::AppHandle) -> tauri_plugin_updater::Result<tauri_plugin_updater::Updater> {
    use tauri_plugin_updater::UpdaterExt;
    apply_system_proxy(app, app.updater_builder().timeout(UPDATER_TIMEOUT)).build()
}

/// Stores a pending update discovered by a check, so the user's click can act
/// on it directly.
///
/// This state persists across window opens/closes, so a window that opens
/// later can be handed the offer ([`standing_toast`]).
///
/// `update` is the live plugin handle. Keeping it is what lets the click go
/// straight to work: before 0.9.1 only `version`/`notes` survived, so pressing
/// "Update & Restart" had to REDISCOVER the update over the network — a second
/// round trip that, unlike the Rust check, went out without the browser's
/// system proxy and so was the one leg still broken behind the GFW.
pub struct PendingUpdateState {
    pub version: Mutex<Option<String>>,
    pub notes: Mutex<Option<String>>,
    pub update: Mutex<Option<tauri_plugin_updater::Update>>,
    /// Where the verified installer is parked, once a download has completed.
    ///
    /// The installer is ~38 MB and moss runs all day in the tray, so
    /// it lives on disk rather than on the heap: a user who never presses the
    /// button pays a file in the OS cache directory, not a session-long
    /// allocation. What stays in memory is the note saying where it is. The
    /// click still has nothing to download — reading 38 MB back is milliseconds
    /// against the transfer it replaces.
    ///
    /// An ASYNC mutex, held for the whole transfer on purpose: it is what makes
    /// a click that lands while the background pre-download is running WAIT for
    /// those bytes instead of starting a second 38 MB download.
    pub installer: tokio::sync::Mutex<Option<SpooledInstaller>>,
    /// Where the install the user asked for stands.
    install: Mutex<Install>,
    /// Held for the whole of a background check, so a second one (a site
    /// that needs a newer moss, opened during the startup check) waits and
    /// then reads the handle the first stored instead of checking again.
    checking: tokio::sync::Mutex<()>,
    /// Percent of the current download, or [`NO_PERCENT`]. Kept for every
    /// download, so a press that lands mid-pre-download draws the real
    /// percentage on its first frame instead of a bar starting over.
    percent: AtomicI32,
    /// This session made the offer. A version offered in an earlier session
    /// is not offered again to each window that opens; it waits on the line.
    offered: AtomicBool,
    /// Why this moss can never be replaced where it runs ([`place`]): then no
    /// installer is downloaded and the offer says to move moss instead.
    stuck: Option<&'static str>,
}

/// Who makes an update offer ([`PendingUpdateState::claim_offer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offerer {
    /// A check nobody asked for, once its installer is on disk.
    Background,
    /// The app menu's "Check for Updates…".
    Asked,
    /// A folder whose `min_moss_version` this moss does not meet.
    Folder,
}

/// [`PendingUpdateState::percent`] before a download has a total.
const NO_PERCENT: i32 = -1;

/// Where the install the user asked for stands. One value, so "is a bar
/// showing", "may this press start an install" and "has the installer already
/// run" cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Install {
    /// The install button has not been pressed, or the last attempt failed.
    NotStarted,
    /// Pressed: downloading what is missing, then running the installer. Only
    /// now is the download's progress drawn: the background pre-download
    /// reports progress too, and a bar nobody asked for is noise.
    Running,
    /// The installer has run and moss is restarting into the new version.
    Restarting,
    /// The installer has run but the restart was called off (the editor could
    /// not save). The next press only has to restart.
    AwaitingRestart,
}

/// What a press of the install button has to do.
#[derive(Debug, PartialEq, Eq)]
enum Press {
    /// Download what is missing and run the installer.
    Install,
    /// The installer already ran: restart.
    Restart,
    /// moss cannot be replaced where it runs, for this reason: say to move it.
    Move(&'static str),
    /// An install or a restart is under way; this press starts nothing.
    Nothing,
}

impl PendingUpdateState {
    pub fn new() -> Self {
        Self::at(&std::env::current_exe().unwrap_or_default())
    }

    /// The state of a moss whose executable is `exe`.
    fn at(exe: &std::path::Path) -> Self {
        Self {
            stuck: place::cannot_update(exe),
            version: Mutex::new(None),
            notes: Mutex::new(None),
            update: Mutex::new(None),
            installer: tokio::sync::Mutex::new(None),
            install: Mutex::new(Install::NotStarted),
            checking: tokio::sync::Mutex::new(()),
            percent: AtomicI32::new(NO_PERCENT),
            offered: AtomicBool::new(false),
        }
    }

    fn percent(&self) -> Option<u8> {
        u8::try_from(self.percent.load(Ordering::Relaxed)).ok()
    }

    fn set_percent(&self, percent: Option<u8>) {
        self.percent.store(percent.map_or(NO_PERCENT, i32::from), Ordering::Relaxed);
    }

    fn install(&self) -> Install {
        *self.install.lock().unwrap()
    }

    fn set_install(&self, to: Install) {
        *self.install.lock().unwrap() = to;
    }

    /// Claim the work this press of the install button has to do. A press
    /// while an install or a restart is under way starts nothing, so there is
    /// one install per update however often the button is pressed.
    fn press_install(&self) -> Press {
        if let Some(why) = self.stuck {
            return Press::Move(why);
        }
        let mut install = self.install.lock().unwrap();
        match *install {
            Install::NotStarted => {
                *install = Install::Running;
                Press::Install
            }
            Install::AwaitingRestart => {
                *install = Install::Restarting;
                Press::Restart
            }
            Install::Running | Install::Restarting => Press::Nothing,
        }
    }

    /// End the install the button started, and return the toast that replaces
    /// its bar, which cannot be closed: "Installing… Restarting" once the
    /// installer ran (the restart, or [`restart_deferred`], follows), or the
    /// failure, which can.
    fn finish_install(&self, lang: AppLanguage, installed: bool) -> ToastPayload {
        if installed {
            self.set_install(Install::Restarting);
            feedback::installing(lang)
        } else {
            self.set_install(Install::NotStarted);
            feedback::install_failed(lang)
        }
    }

    /// Record how far the download is, and return the toast that shows it once
    /// the install button has been pressed.
    fn record_progress(&self, lang: AppLanguage, percent: Option<u8>) -> Option<ToastPayload> {
        self.set_percent(percent);
        (self.install() == Install::Running).then(|| feedback::downloading(lang, percent))
    }

    /// The update toast for where things stand, which a window is handed as it
    /// opens: the install the user started, or else the offer this session
    /// made. A background find stays unannounced until its installer is on
    /// disk, so a window opening mid-pre-download shows nothing yet.
    fn standing(&self, lang: AppLanguage) -> Option<ToastPayload> {
        match self.install() {
            Install::Running => return Some(feedback::downloading(lang, self.percent())),
            Install::Restarting => return Some(feedback::installing(lang)),
            Install::AwaitingRestart => return Some(feedback::restart_deferred(lang)),
            Install::NotStarted => {}
        }
        if !self.offered.load(Ordering::Relaxed) {
            return None;
        }
        let version = self.version.lock().unwrap().clone()?;
        if self.stuck.is_some() {
            return Some(feedback::move_to_applications(lang));
        }
        let notes = self.notes.lock().unwrap().clone();
        Some(feedback::offer(lang, &version, notes.as_deref(), installer_ready(self, &version)))
    }

    /// Record everything a later click needs about a freshly discovered update.
    ///
    /// Deliberately does NOT touch `installer`: one parked for a previous
    /// version is dropped by `invalidate_stale_installer` on the download path,
    /// where awaiting the async mutex is safe.
    fn remember(&self, update: &tauri_plugin_updater::Update) {
        self.remember_handle(update);
        self.remember_announcement(&update.version, update.body.clone());
    }

    /// Mark `version`'s offer as made, in the record at `record`, and say
    /// whether to show it. The background offer shows once per version across
    /// launches; an asked-for check and a folder's notice always show. A
    /// window that opens is handed the offer this session showed, except the
    /// folder's, which is a toast of its own.
    fn claim_offer(&self, record: Option<&std::path::Path>, version: &str, by: Offerer) -> bool {
        let first = record::update_at(record, |record| record.announce(version));
        let show = first || by != Offerer::Background;
        if show && by != Offerer::Folder {
            self.offered.store(true, Ordering::Relaxed);
        }
        show
    }

    /// The handle half of [`remember`]. The background path stores this alone,
    /// so `ensure_downloaded` has something to fetch while the update stays
    /// unannounced — [`standing_toast`] reads `version`, which is still None,
    /// so a window opening mid-pre-download shows nothing yet.
    fn remember_handle(&self, update: &tauri_plugin_updater::Update) {
        *self.update.lock().unwrap() = Some(update.clone());
    }

    /// The version/notes half of [`remember`], split out so tests can drive a
    /// version change without a `tauri_plugin_updater::Update` (its fields are
    /// private and it cannot be constructed outside the plugin).
    fn remember_announcement(&self, version: &str, notes: Option<String>) {
        *self.version.lock().unwrap() = Some(version.to_string());
        *self.notes.lock().unwrap() = notes;
    }

    /// The pending update's plugin handle, if a check has found one.
    fn handle(&self) -> Option<tauri_plugin_updater::Update> {
        self.update.lock().unwrap().clone()
    }

    /// The pending update, for a download: refused where moss could not
    /// install it.
    fn downloadable(&self) -> Result<tauri_plugin_updater::Update, String> {
        match self.stuck {
            Some(why) => Err(format!("{why}, where an update cannot be installed")),
            None => self.handle().ok_or_else(|| "no pending update to download".to_string()),
        }
    }
}

impl Default for PendingUpdateState {
    fn default() -> Self {
        Self::new()
    }
}

/// What a background check found, for a caller that has to say something
/// about it ([`site_requirement`]); the startup check ignores it.
#[derive(Debug)]
pub enum CheckOutcome {
    Found(String),
    UpToDate,
    Failed,
}

/// Silent background update check, run by [`schedule`] and when a folder
/// needs a newer moss. Does not require any window.
/// On an update newer than any held: stores the handle in `PendingUpdateState`
/// and starts the pre-download, which drops a superseded installer and offers
/// the update when it ends. An update already held stays held otherwise, and
/// an install under way is never checked past.
/// On no update or error: shows nothing; [`record`] keeps the outcome, so a
/// long run of failures reaches the settings line.
pub async fn check_for_updates_background(app: &tauri::AppHandle) -> CheckOutcome {
    let state = app.try_state::<PendingUpdateState>();
    let _one_check = match &state {
        Some(state) => Some(state.checking.lock().await),
        None => None,
    };
    let held = state.as_ref().and_then(|s| s.handle()).map(|update| update.version);
    if let (Some(held), Some(state)) = (&held, &state) {
        if state.install() != Install::NotStarted {
            return CheckOutcome::Found(held.clone());
        }
    }

    match run_check(app, "Background").await {
        Ok(Some(update)) if !supersedes(held.as_deref(), &update.version) => {
            CheckOutcome::Found(held.unwrap_or(update.version))
        }
        Ok(Some(update)) => {
            // Store the handle so the pre-download has something to fetch. The
            // version/notes — what the offer reads — are written later, by
            // `announce_background_update`, so nothing offers this update
            // before its bytes are on disk.
            if let Some(state) = app.try_state::<PendingUpdateState>() {
                state.remember_handle(&update);
            }

            // Fetch the installer now, while the user keeps working, and only
            // then ask. Only from the background path: a manual check is a
            // check, and the user watching it did not ask to spend 38 MB.
            let app_for_predownload = app.clone();
            tauri::async_runtime::spawn(async move {
                predownload_pending_update(app_for_predownload).await;
            });
            CheckOutcome::Found(update.version)
        }
        // A release pulled since, or a check that did not get through, leaves
        // the update already held as it is.
        Ok(None) | Err(_) if held.is_some() => CheckOutcome::Found(held.unwrap_or_default()),
        Ok(None) => CheckOutcome::UpToDate,
        Err(_) => CheckOutcome::Failed,
    }
}

/// Whether a check that found `found` replaces the update held: only a newer
/// one does, so a moss that sits for days on a downloaded 0.15.21 still
/// hears of 0.15.22, and a re-check of 0.15.21 downloads nothing again.
fn supersedes(held: Option<&str>, found: &str) -> bool {
    use moss_build::system::version_core;
    held.is_none_or(|held| version_core(found) > version_core(held))
}

/// Ask the update server once, for either path, and record whether the check
/// got through ([`record`]). A failure comes back classified; one that never
/// reached the network (the updater could not be built) is `Unknown`.
async fn run_check(
    app: &tauri::AppHandle,
    path: &str,
) -> Result<Option<tauri_plugin_updater::Update>, NetworkFailureClass> {
    if updater_endpoint(app).is_none() {
        log::info!("[Update] {path} update check skipped: this build takes no updates");
        return Ok(None);
    }
    log::info!("[Update] {path} update check starting...");
    let result = match build_updater(app) {
        Err(e) => {
            log::warn!("[Update] Failed to create updater: {e}");
            Err(NetworkFailureClass::Unknown)
        }
        Ok(updater) => updater.check().await.map_err(|e| {
            // Recover the real failure class the plugin boundary dropped.
            let class = classify_network_failure(&e as &dyn std::error::Error);
            log::warn!("[Update] {path} check failed ({class:?}): {e}");
            class
        }),
    };
    match &result {
        Ok(Some(update)) => log::info!("[Update] Update available: v{}", update.version),
        Ok(None) => log::info!("[Update] No update available (current: v{})", app.package_info().version),
        Err(_) => {}
    }
    note_check(app, result.is_ok());
    result
}

/// User-triggered update check from menu item.
///
/// Performs the check and reports its outcome as a toast: "up to date", the
/// failure, or the offer.
async fn check_for_updates_manual(app: &tauri::AppHandle) {
    use crate::events::MossEvent;
    use crate::system::feedback_router::present_toast_feedback;

    let lang = crate::infra::app_config::app_language();

    match run_check(app, "Manual").await {
        Ok(Some(update)) => {
            if let Some(state) = app.try_state::<PendingUpdateState>() {
                state.remember(&update);
                state.claim_offer(record::path(app).as_deref(), &update.version, Offerer::Asked);
                show(app, state.standing(lang));
            }
        }
        Ok(None) => {
            let version = app.package_info().version.to_string();
            present_toast_feedback(
                app,
                MossEvent::ShowToast(feedback::up_to_date(lang, &version)),
                true,
            );
        }
        Err(class) => {
            // Show the FAST class-based toast immediately so the user is never
            // left waiting on the (slower) consolidated diagnosis.
            present_toast_feedback(
                app,
                MossEvent::ShowToast(feedback::check_failed(lang, class)),
                true,
            );

            // PART 3: run ONE consolidated diagnosis — but ONLY here, on the
            // user-initiated failure path, never from the background/launch
            // silent check (no probing on every background hiccup). Best-effort
            // and time-bounded; logs the full per-probe table (surfaces via
            // send-logs) and refines the verdict for a follow-up toast.
            let app_for_diag = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::system::net_diagnosis::run_update_diagnosis(&app_for_diag).await;
            });
        }
    }
}

/// Start a manual check: the "Check for Updates…" menu item, and the Retry
/// button on a failed check's toast. The spinner goes up first, so the click
/// visibly registers before the network round trip; the outcome then replaces
/// it in place (same toast id).
pub fn start_manual_check(app: &tauri::AppHandle) {
    crate::system::feedback_router::present_toast_feedback(
        app,
        crate::events::MossEvent::ShowToast(feedback::checking(
            crate::infra::app_config::app_language(),
        )),
        true,
    );
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        check_for_updates_manual(&app).await;
    });
}

/// The update toast a window should show as it opens
/// ([`PendingUpdateState::standing`]). An update found before any window
/// existed reaches the user this way.
pub fn standing_toast(app: &tauri::AppHandle) -> Option<ToastPayload> {
    app.try_state::<PendingUpdateState>()?.standing(crate::infra::app_config::app_language())
}

/// Whether the verified installer for `version` is parked on disk right now —
/// i.e. whether the button about to be drawn can promise a plain restart.
///
/// Non-blocking on purpose: `try_lock` failing means a download holds the slot,
/// which is itself the answer (the bytes are not ready yet). Blocking here would
/// stall a window opening mid-pre-download behind 38 MB of transfer.
fn installer_ready(state: &PendingUpdateState, version: &str) -> bool {
    state
        .installer
        .try_lock()
        .is_ok_and(|slot| slot.as_ref().is_some_and(|s| s.version() == version))
}

/// The install button, on the offer and on the notice of a called-off restart:
/// download what is missing, install, restart.
///
/// A toast for where things stand goes up before any I/O, and again on every
/// repeat press, so a press always visibly registers; only the first one
/// starts the install. Until 0.9.1 the first sign of life sat behind a network
/// round trip, and a user on a slow connection pressed again and again, each
/// press starting its own download.
pub fn start_install(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<PendingUpdateState>() else {
        return;
    };
    // Claimed first: the background announce checks it before it offers.
    let press = state.press_install();
    let lang = crate::infra::app_config::app_language();
    show(app, if matches!(press, Press::Move(_)) { Some(feedback::move_to_applications(lang)) } else { state.standing(lang) });
    // The folder's notice carried this button; the bar now says what it does.
    crate::system::feedback_router::dismiss_workspace_toast(app, feedback::SITE_NEEDS_TOAST_ID);
    line_changed(app);

    let app = app.clone();
    match press {
        Press::Nothing => log::info!("[Update] Install already in progress"),
        Press::Move(why) => log::warn!("[Update] Not installing: {why}"),
        Press::Restart => {
            tauri::async_runtime::spawn(async move { restart_into_update(&app).await });
        }
        Press::Install => {
            tauri::async_runtime::spawn(async move {
                let outcome = install_pending_update(&app).await;
                let Some(state) = app.try_state::<PendingUpdateState>() else {
                    return;
                };
                if let Err(e) = &outcome {
                    log::error!("[Update] Download/install failed: {e}");
                }
                show(&app, Some(state.finish_install(crate::infra::app_config::app_language(), outcome.is_ok())));
                line_changed(&app);
                if outcome.is_ok() {
                    restart_into_update(&app).await;
                }
            });
        }
    }
}

/// Present an update toast as the answer to the user's own press.
fn show(app: &tauri::AppHandle, toast: Option<ToastPayload>) {
    if let Some(toast) = toast {
        crate::system::feedback_router::present_toast_feedback(app, crate::events::MossEvent::ShowToast(toast), true);
    }
}

/// Remember the folder to reopen, and restart into the installed update.
async fn restart_into_update(app: &tauri::AppHandle) {
    if let Some(folder) = app.try_state::<crate::state::AppState>().and_then(|state| state.project_path()) {
        if let Err(e) = crate::system::utils::write_restore_state(app, &folder.to_string_lossy()) {
            log::error!("[Update] Failed to save the folder to reopen: {e}");
        }
    }
    // Long enough for the toast to be read as the reason the window goes away.
    tokio::time::sleep(Duration::from_millis(500)).await;
    // Saves the editor's unsaved text before restarting. A failed save keeps
    // the window open instead, and `restart_deferred` says so.
    crate::system::shutdown::begin_shutdown(app, crate::system::shutdown::ShutdownOutcome::Restart);
}

/// The restart did not happen: the editor could not save, and restarting would
/// have lost the text. The update is installed and starts with the next
/// launch; say that in place of "Restarting", which would otherwise stay, and
/// offer the restart again.
pub fn restart_deferred(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<PendingUpdateState>() else {
        return;
    };
    state.set_install(Install::AwaitingRestart);
    show(app, state.standing(crate::infra::app_config::app_language()));
    line_changed(app);
}

/// Download (if needed) and install the update this process already found.
/// It needs no pre-flight network round trip, and it inherits
/// `apply_system_proxy` from the check that discovered the update, so the
/// download follows the browser's proxy the same way the check does.
async fn install_pending_update(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<PendingUpdateState>()
        .ok_or_else(|| "updater state unavailable".to_string())?;
    let update = state.handle().ok_or_else(|| "no pending update to install".to_string())?;

    // Usually a no-op: the background pre-download already parked the
    // installer, so the click goes straight to installing. If a pre-download is
    // still in flight this waits for it rather than starting a second one — and
    // if the parked file has since disappeared, it downloads it again.
    ensure_downloaded(app).await?;

    log::info!("[Update] Installing pending update v{}", update.version);
    // Re-check at the point of use rather than trusting `ensure_downloaded`'s
    // outcome: the platform installer runs on whatever bytes it is handed and
    // re-verifies nothing, so this is the last place the version and the
    // content can still be asserted. `read()` re-hashes the file — a spool an
    // attacker overwrote fails here rather than being installed. Any miss is an
    // error, never a silent success: the user must not be told moss updated
    // when nothing was.
    let bytes = {
        let slot = state.installer.lock().await;
        slot.as_ref()
            .filter(|spooled| spooled.version() == update.version)
            .and_then(|spooled| spooled.read())
            .ok_or_else(|| "installer bytes missing after download".to_string())?
    };

    update.install(bytes).map_err(|e| {
        log::error!("[Update] Install failed: {}", e);
        format!("{}", e)
    })
}

/// Download and signature-verify the pending update's installer, parking it in
/// the cache directory — unless THIS version's installer is already parked and
/// still intact.
///
/// A parked installer carrying any other version is a miss, not a hit: a later
/// check can replace the update handle while an earlier version's installer is
/// still on disk, and `Update::install` would happily install it (see
/// [`SpooledInstaller`]). One that has vanished from disk is also a miss, so a
/// swept cache costs a re-download rather than a failed click.
///
/// Both callers — the background pre-download and the user's click — go through
/// here, and the async `installer` mutex serializes them, so the bytes are
/// fetched exactly once however the two interleave.
///
/// Progress is recorded for every download, including the background
/// pre-download nobody asked for, and drawn only once the install button has
/// been pressed ([`report_progress`]).
async fn ensure_downloaded(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<PendingUpdateState>()
        .ok_or_else(|| "updater state unavailable".to_string())?;
    let update = state.downloadable()?;

    let mut slot = state.installer.lock().await;
    if invalidate_stale_installer(&mut slot, &update.version) {
        return Ok(());
    }
    let dir = spool_dir(app)?;

    let mut downloaded: u64 = 0;
    let mut throttle = ProgressThrottle::default();
    let app_chunk = app.clone();
    state.set_percent(None);

    let bytes = update
        .download(
            move |chunk_len, content_length| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                if !throttle.should_emit(downloaded, content_length) {
                    return;
                }
                report_progress(&app_chunk, percent_of(downloaded, content_length));
            },
            // The plugin calls this the moment the last chunk lands — BEFORE it
            // verifies the signature. Nothing user-facing may be concluded here.
            || log::info!("[Update] Transfer complete; verifying signature"),
        )
        .await
        .map_err(|e| {
            log::warn!("[Update] Download failed: {}", e);
            format!("{}", e)
        })?;

    // Park the verified bytes on disk and let the heap copy go. From here the
    // session carries a path, not 38 MB.
    let spooled = spool_installer(&dir, &update.version, &bytes)
        .map_err(|e| format!("could not store the installer in {}: {}", dir.display(), e))?;
    drop(bytes);

    log::info!("[Update] Download finished and signature verified");

    *slot = Some(spooled);
    Ok(())
}

/// Record how far the download is and, once the install button has been
/// pressed, move the bar. Shown again rather than patched, so the bar follows
/// the user to another window or layout; on the same surface a toast shown
/// again under its id is redrawn in place. Not as the user's own action: with
/// every window closed that would bring the launcher up once per percent, and
/// a window that opens later is handed the bar anyway ([`standing_toast`]).
fn report_progress(app: &tauri::AppHandle, percent: Option<u64>) {
    let Some(state) = app.try_state::<PendingUpdateState>() else {
        return;
    };
    let percent = percent.map(|p| p.min(100) as u8);
    if let Some(toast) = state.record_progress(crate::infra::app_config::app_language(), percent) {
        crate::system::feedback_router::present_toast_feedback(
            app,
            crate::events::MossEvent::ShowToast(toast),
            false,
        );
    }
}

/// How long the pre-download waits for the initial build before going ahead.
///
/// Bounded because the event it waits for may never come: moss opened to the
/// launcher has no folder, so it runs no build.
const PREDOWNLOAD_BUILD_WAIT: Duration = Duration::from_secs(60);

/// Fetch the update in the background, then announce it.
///
/// Nothing waits on this, which is exactly why it must never compete with work
/// the user IS waiting on: it yields to the initial build first, and then runs
/// on its own task off the build and UI threads — the same shape as the video
/// worker, which does its encoding on a background worker under a semaphore
/// rather than inline in the pipeline.
///
/// A failed or refused download is not a reason to withhold the news: the
/// offer goes out either way, worded for where things stand.
async fn predownload_pending_update(app: tauri::AppHandle) {
    wait_for_initial_build(&app).await;

    log::info!("[Update] Pre-downloading the update in the background");
    match ensure_downloaded(&app).await {
        Ok(()) => log::info!("[Update] Pre-download complete — the update installs on click"),
        Err(e) => log::warn!("[Update] Pre-download did not complete: {e}"),
    }

    announce_background_update(&app);
}

/// Publish the background find the user has not been told about yet.
///
/// This is the only place the background path writes `version`/`notes`, which is
/// what makes "found" and "announced" distinguishable: until it runs,
/// [`standing_toast`] returns None and a window that opens shows nothing.
///
/// The toast goes up once per version, across launches; after that the
/// update waits on the quiet line.
fn announce_background_update(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<PendingUpdateState>() else {
        return;
    };
    let Some(update) = state.handle() else {
        return;
    };
    state.remember_announcement(&update.version, update.body.clone());
    line_changed(app);
    // A manual check may already have offered this update and the user pressed
    // install: the offer would replace the download bar they are watching.
    if state.install() != Install::NotStarted {
        return;
    }
    if !state.claim_offer(record::path(app).as_deref(), &update.version, Offerer::Background) {
        log::info!("[Update] v{} was offered before; it waits on the update line", update.version);
        return;
    }

    // Not the user's own action: a background result never brings a window up.
    if let Some(toast) = state.standing(crate::infra::app_config::app_language()) {
        crate::system::feedback_router::present_toast_feedback(app, crate::events::MossEvent::ShowToast(toast), false);
    }
}

/// Wait for the first build of an opened folder to finish, or for
/// [`PREDOWNLOAD_BUILD_WAIT`] to elapse — whichever comes first.
async fn wait_for_initial_build(app: &tauri::AppHandle) {
    use tauri::Listener;

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let tx = Mutex::new(Some(tx));
    let id = app.once("initial-build-complete", move |_| {
        if let Ok(mut slot) = tx.lock() {
            if let Some(tx) = slot.take() {
                let _ = tx.send(());
            }
        }
    });

    if tokio::time::timeout(PREDOWNLOAD_BUILD_WAIT, rx).await.is_err() {
        // No build to wait for (launcher), or one still running well past the
        // bound. Either way the download is I/O, not CPU, so proceed.
        app.unlisten(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pending_update_state_new_is_empty() {
        let state = PendingUpdateState::new();
        assert!(state.version.lock().unwrap().is_none());
        assert!(state.notes.lock().unwrap().is_none());
    }

    /// What a window is handed as it opens. Nothing for an update that was
    /// found but not announced (the background path announces only once the
    /// installer is on disk); the offer once it is; the download bar, at the
    /// real percentage, once the user has pressed install.
    #[tokio::test]
    async fn a_window_that_opens_is_handed_the_offer_or_the_running_download() {
        let lang = AppLanguage::En;
        let dir = tempfile::tempdir().unwrap();
        let state = PendingUpdateState::new();
        assert!(state.standing(lang).is_none(), "nothing found");

        state.remember_announcement("1.2.3", None);
        assert!(state.standing(lang).is_none(), "announced in an earlier session: it waits on the line");
        state.claim_offer(None, "1.2.3", Offerer::Asked);
        let offer = state.standing(lang).expect("an update offered this session is handed to the window");
        assert_eq!(offer.what, "moss update available");
        assert_eq!(offer.actions.as_ref().unwrap()[0].label, "Update");

        *state.installer.lock().await = Some(spool_installer(dir.path(), "1.2.3", &[0xAA; 8]).unwrap());
        let ready = state.standing(lang).unwrap();
        assert_eq!(ready.actions.as_ref().unwrap()[0].label, "Restart", "the installer is on disk");

        assert_eq!(state.press_install(), Press::Install);
        state.set_percent(Some(40));
        let bar = state.standing(lang).unwrap();
        assert_eq!(bar.progress, Some(40));
        assert!(bar.actions.is_none());

        state.set_install(Install::Restarting);
        assert_eq!(state.standing(lang).unwrap().what, feedback::installing(lang).what);
    }

    /// Where moss cannot be replaced nothing is downloaded, and the offer and
    /// every press of the install button say to move it. Anywhere else the
    /// update goes ahead.
    #[test]
    fn a_moss_that_cannot_be_replaced_says_to_move_it_and_downloads_nothing() {
        let lang = AppLanguage::En;
        let found = |state: &PendingUpdateState| {
            state.remember_announcement("1.2.3", None);
            state.claim_offer(None, "1.2.3", Offerer::Asked);
            state.standing(lang).unwrap()
        };

        let stuck = PendingUpdateState::at(std::path::Path::new("/T/AppTranslocation/6D1A/d/moss.app/Contents/MacOS/moss"));
        if cfg!(unix) {
            let toast = found(&stuck);
            assert_eq!(toast.what, "To update, quit moss, drag it to Applications in the Finder and open it again. If it is already there, drag it out and back in.");
            assert!(toast.actions.is_none(), "no button that cannot work");
            assert!(stuck.downloadable().err().unwrap().contains("translocated"));
            assert!(matches!(stuck.press_install(), Press::Move(_)));
        }

        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("moss.app/Contents/MacOS/moss");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let free = PendingUpdateState::at(&exe);
        assert_eq!(found(&free).what, "moss update available");
        assert_eq!(free.downloadable().err().unwrap(), "no pending update to download", "only the check's find is missing");
        assert_eq!(free.press_install(), Press::Install);
    }

    #[test]
    fn only_a_newer_release_replaces_the_update_held() {
        assert!(supersedes(None, "0.15.21"), "nothing held");
        assert!(supersedes(Some("0.15.21"), "0.15.22"), "a newer release while one waits");
        assert!(!supersedes(Some("0.15.21"), "0.15.21"), "the same one: no second download or offer");
        assert!(!supersedes(Some("0.15.22"), "0.15.21"), "never back to an older one");
    }

    /// The folder's notice carries the install button; pressing it hands over
    /// to the bar, which says what the button does.
    #[test]
    fn pressing_install_withdraws_the_folder_notice() {
        let src = include_str!("updater.rs");
        let body = &src[src.find("pub fn start_install(").expect("start_install")..];
        let body = &body[..body.find("fn show(").expect("the next function")];
        assert!(body.contains("dismiss_workspace_toast(app, feedback::SITE_NEEDS_TOAST_ID)"), "{body}");
    }

    /// The background offer shows once per version across launches; an asked
    /// check and a folder's notice always show, and only the folder's is not
    /// handed to a window that opens.
    #[test]
    fn an_offer_is_claimed_once_per_version_by_the_background_only() {
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join("update-state.json");
        let record = Some(record.as_path());
        let offered = |state: &PendingUpdateState| state.offered.load(Ordering::Relaxed);

        let first = PendingUpdateState::new();
        assert!(first.claim_offer(record, "1.2.3", Offerer::Background));
        assert!(offered(&first));

        let next_launch = PendingUpdateState::new();
        assert!(!next_launch.claim_offer(record, "1.2.3", Offerer::Background), "offered in an earlier launch");
        assert!(!offered(&next_launch), "so a window that opens is not handed it");
        assert!(next_launch.claim_offer(record, "1.2.3", Offerer::Folder), "a folder that needs it still says so");
        assert!(!offered(&next_launch), "on its own toast");
        assert!(next_launch.claim_offer(record, "1.2.3", Offerer::Asked), "an asked check always answers");
        assert!(offered(&next_launch));

        let after_folder = PendingUpdateState::new();
        assert!(after_folder.claim_offer(record, "1.2.4", Offerer::Folder));
        assert!(!after_folder.claim_offer(record, "1.2.4", Offerer::Background), "the folder's toast was the offer");
    }

    /// The download bar and "Installing…" cannot be closed, so every way an
    /// install ends puts a toast under the same id that either leaves by
    /// itself or can be closed: the failure, or, past "Installing…", the
    /// restart (the process ends) or the called-off restart's notice.
    #[test]
    fn every_end_of_an_install_replaces_the_bar_it_cannot_close() {
        let lang = AppLanguage::En;
        let state = PendingUpdateState::new();
        state.remember_announcement("1.2.3", None);
        let closable = |t: &ToastPayload| t.dismissible != Some(false) || t.duration.is_some();

        state.press_install();
        let bar = state.standing(lang).unwrap();
        assert!(!closable(&bar), "the bar cannot be closed: something has to replace it");

        let failed = state.finish_install(lang, false);
        assert_eq!(failed.id.as_deref(), Some(feedback::TOAST_ID));
        assert!(closable(&failed) && failed.duration.is_some(), "a failed install leaves by itself");
        assert_eq!(state.press_install(), Press::Install, "and can be tried again");

        let installing = state.finish_install(lang, true);
        assert_eq!(installing.id.as_deref(), Some(feedback::TOAST_ID));
        state.set_install(Install::AwaitingRestart);
        let deferred = state.standing(lang).unwrap();
        assert_eq!(deferred.id.as_deref(), Some(feedback::TOAST_ID));
        assert!(closable(&deferred), "a called-off restart says so, and can be closed");
    }

    /// One install per update however often the button is pressed, and a
    /// failed one can be tried again.
    #[test]
    fn a_second_press_does_not_start_a_second_install() {
        let state = PendingUpdateState::new();
        assert_eq!(state.press_install(), Press::Install, "the first press starts it");
        assert_eq!(state.press_install(), Press::Nothing, "a repeat press does not");
        state.set_install(Install::Restarting);
        assert_eq!(state.press_install(), Press::Nothing, "nor one during the restart");
        state.set_install(Install::NotStarted);
        assert_eq!(state.press_install(), Press::Install, "after a failure the next press starts again");
    }

    /// The installer ran but the editor could not save, so moss stayed open.
    /// The notice offers the restart again, and pressing it restarts without
    /// running the installer a second time.
    #[test]
    fn after_a_called_off_restart_the_next_press_only_restarts() {
        let lang = AppLanguage::En;
        let state = PendingUpdateState::new();
        state.remember_announcement("1.2.3", None);
        state.press_install();
        state.set_install(Install::AwaitingRestart);
        assert_eq!(
            line::line(&state, lang, "1.2.2", false).action.expect("the line offers the restart again").event,
            feedback::INSTALL_ACTION
        );

        let notice = state.standing(lang).expect("the notice replaces the offer");
        assert_eq!(notice.what, feedback::restart_deferred(lang).what);
        assert_eq!(notice.actions.unwrap()[0].event, feedback::INSTALL_ACTION);

        assert_eq!(state.press_install(), Press::Restart);
        assert_eq!(state.press_install(), Press::Nothing);
    }

    /// The restart path tells the updater when it calls the restart off. With
    /// that call gone, "Installing update... Restarting." would stay on a
    /// window that is not restarting, with no way to close it.
    #[test]
    fn a_called_off_restart_is_reported_to_the_updater() {
        let shutdown = include_str!("system/shutdown.rs");
        let abort = &shutdown[shutdown.find("ShutdownAction::Abort => {").expect("the abort arm")..];
        let arm = &abort[..abort.find("ShutdownAction::TeardownWorkspace => {").expect("the next arm")];
        assert!(arm.contains("crate::updater::restart_deferred(&app)"), "{arm}");
    }

    /// The background pre-download reports progress too. It is remembered, so
    /// a press mid-download starts the bar where the download is, but it draws
    /// nothing until the user has pressed install.
    #[test]
    fn progress_is_drawn_only_after_the_install_button_is_pressed() {
        let lang = AppLanguage::En;
        let state = PendingUpdateState::new();
        assert!(state.record_progress(lang, Some(30)).is_none(), "nobody asked for this download");
        assert_eq!(state.percent(), Some(30), "but where it is, is remembered");

        state.press_install();
        assert_eq!(state.record_progress(lang, Some(31)).expect("now it is drawn").progress, Some(31));
        assert_eq!(state.record_progress(lang, None).unwrap().progress, Some(-1), "no total yet");
        assert_eq!(state.percent(), None);
    }

    /// `ready` on the offer is a claim about bytes on disk, and the button's
    /// label rests on it: a stale spool from an earlier release must read as
    /// NOT ready, or "Restart" sits above a 38 MB download.
    #[tokio::test]
    async fn installer_ready_only_for_the_version_actually_parked() {
        let dir = tempfile::tempdir().unwrap();
        let state = PendingUpdateState::new();
        assert!(!installer_ready(&state, "1.0.0"), "nothing parked yet");

        *state.installer.lock().await =
            Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());
        assert!(installer_ready(&state, "1.0.0"));
        assert!(!installer_ready(&state, "1.0.1"), "a superseded spool is a miss");

        // A download in flight holds the lock; the honest answer is "not yet".
        let held = state.installer.lock().await;
        assert!(!installer_ready(&state, "1.0.0"));
        drop(held);
    }

    /// The installer never becomes a session-long allocation: what the state
    /// holds after a download is a note pointing at a file, and the bytes are
    /// read back from that file on click. If this ever regresses to an
    /// in-memory `Vec<u8>`, deleting the file could not change what install
    /// receives — which is exactly what this asserts.
    #[tokio::test]
    async fn a_downloaded_installer_lives_on_disk_not_in_the_state() {
        let dir = tempfile::tempdir().unwrap();
        let state = PendingUpdateState::new();
        state.remember_announcement("1.0.0", None);
        *state.installer.lock().await =
            Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());

        let slot = state.installer.lock().await;
        let spooled = slot.as_ref().unwrap();
        assert_eq!(spooled.read(), Some(vec![0xAA; 8]));

        // Deleting the FILE changes what install would receive — only true if
        // the state holds a note rather than the bytes themselves.
        std::fs::remove_file(dir.path().join("installer")).unwrap();
        assert_eq!(
            spooled.read(),
            None,
            "with the file gone there are no bytes left to install"
        );
    }
}
