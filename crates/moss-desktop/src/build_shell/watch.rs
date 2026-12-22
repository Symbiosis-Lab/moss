//! The app's half of the file watcher: host construction and the rebuild
//! bodies — everything that reads managed state or emits to a shell.
//!
//! # Module map
//!
//! * The *decisions* — whether a change should rebuild, the content-hash
//!   gate, rename pairing, the refresh diff — live in
//!   [`crate::build::watch`] (moss-build).
//! * The *driver* — debouncer sessions, the event pump, the per-folder
//!   worker/supervision machinery — lives in [`moss_build::ops::watch`].
//!
//! What stays here is the host glue: the two
//! construction paths (GUI and headless), the managed-state
//! lookups (`FileWatcherState`, `RebuildState`, `AppState` hash stashes,
//! `ProgressChannelState`), the publish-freeze coupling, and event emission.
//!
//! The rebuild bodies below take a [`RebuildHost`] — every capability they
//! need, resolved once at construction — and never a mode flag. See its
//! docs for why.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::Manager;

use crate::build::{run_pipeline, BuildReason, BuildTrigger, PipelineConfig, PluginMode};
use crate::build_shell::ProgressChannelState;
use crate::types::{events::ProgressUpdate, runtime::RebuildState};

use moss_build::ops::watch::{EventRelay, RebuildAttempt, RebuildDispatch, WatchConfig};
use moss_build::ops::watch::worker;

// Renames the app itself performed, until a rebuild has seen them.
pub(crate) mod announced;

// The worker's admission attempt and the publish's catch-up for what it parked.
mod admission;
use admission::attempt_admitted_rebuild;
pub(crate) use admission::{build_parked_now, take_parked_while_hidden};

#[cfg(test)]
#[path = "watch/relay_tests.rs"]
mod relay_tests;

#[cfg(test)]
#[path = "watch/open_race_tests.rs"]
mod open_race_tests;

#[cfg(test)]
#[path = "watch/hidden_defer_tests.rs"]
mod hidden_defer_tests;

#[cfg(test)]
#[path = "watch/consent_rebuild_tests.rs"]
mod consent_rebuild_tests;

#[cfg(all(test, unix))]
#[path = "watch/save_hand_off_tests.rs"]
mod save_hand_off_tests;

/// Start file watching for the GUI: the one construction path with a shell.
///
/// The shutdown sender lands in managed `FileWatcherState` so a window close
/// stops the watch; events go to the typed Tauri bus (which also feeds the
/// SSE carrier when a browser is attached — see `events::emit_moss_event`).
pub async fn start_file_watching(
    app: tauri::AppHandle,
    session: Arc<crate::system::folder_session::FolderSession>,
    server_port: Option<u16>,
) {
    let emit: EventRelay = {
        let app = app.clone();
        Arc::new(move |event| crate::events::emit_moss_event(&app, event))
    };
    let state = app.try_state::<crate::types::runtime::FileWatcherState>();
    arm_watch(
        Some(app.clone()),
        session,
        server_port,
        state.as_deref(),
        emit,
        Arc::new(crate::events::TauriSpawner),
    )
    .await;
}

/// Record `shutdown_tx` as `folder_path`'s watcher shutdown sender, telling any
/// previous watcher task for the folder to stop.
///
/// DROPPING an unclaimed sender resolves the receiver immediately — stopping
/// the watcher on its first select — so with no state to hold it, the sender
/// is kept open for the life of the process instead (same rule as
/// `ops/serve.rs`'s forgotten shutdown sender).
fn claim_watcher_slot(
    state: Option<&crate::types::runtime::FileWatcherState>,
    folder_path: &str,
    shutdown_tx: tokio::sync::oneshot::Sender<()>,
) {
    let Some(state) = state else {
        std::mem::forget(shutdown_tx);
        return;
    };
    let Ok(mut senders) = state.shutdown_senders.lock() else {
        std::mem::forget(shutdown_tx);
        return;
    };
    // Replace in place: send (), don't just drop — dropping trips
    // ops/watch.rs's "stopped unrequested" warning, meant for a genuinely
    // unexpected exit. A folder's watcher survives across `build_folder` calls,
    // so a reopen or a second build comes through here.
    if let Some(old) = senders.remove(folder_path) {
        let _ = old.send(());
    }
    senders.insert(folder_path.to_string(), shutdown_tx);
}

/// [`start_file_watching`]'s body with the shell parts injected, so a test can
/// drive the real arm sequence without an `AppHandle`.
async fn arm_watch(
    app: Option<tauri::AppHandle>,
    session: Arc<crate::system::folder_session::FolderSession>,
    server_port: Option<u16>,
    state: Option<&crate::types::runtime::FileWatcherState>,
    emit: EventRelay,
    spawner: Arc<dyn crate::build::ports::spawner::Spawner>,
) {
    let folder_path = session.folder.to_string_lossy().into_owned();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    claim_watcher_slot(state, &folder_path, shutdown_tx);

    // Resolved once for the life of this watch, not per rebuild.
    let host = Arc::new(RebuildHost::resolve(app.clone(), &session));
    let dispatch: RebuildDispatch = {
        let host = host.clone();
        Arc::new(move |req| {
            let host = host.clone();
            Box::pin(async move {
                request_rebuild(&host, server_port, req).await;
            })
        })
    };
    let attempt: RebuildAttempt = {
        let host = host.clone();
        Arc::new(move |req, handle| {
            let host = host.clone();
            Box::pin(async move { attempt_admitted_rebuild(&host, server_port, req, &handle).await })
        })
    };

    // The real, live-updating cadence receiver.
    // Headless's own `headless::start` still builds a constant-`Live` one.
    let cadence = crate::system::cadence::receiver_for(app.as_ref());

    moss_build::ops::watch::start(WatchConfig {
        folder_path: folder_path.clone(),
        session,
        spawner,
        shutdown_rx,
        emit,
        dispatch,
        attempt,
        cadence,
    })
    .await;
}

/// Start file watching with no shell: headless `moss build --serve --watch`.
///
/// The rebuild bodies live in `moss_build::ops::watch::headless`:
/// the no-shell specialization has no managed state to reach, so moss-cli
/// constructs through the same code and the two headless watches cannot
/// drift. What this side adds is the app-flavored host ports (real plugin
/// runtime, config writers); `headless::start` runs the sweep beside the watcher.
#[must_use = "dropping the shutdown sender stops the watcher immediately"]
pub async fn start_file_watching_headless(
    session: Arc<crate::system::folder_session::FolderSession>,
    plugins: PluginMode,
) -> tokio::sync::oneshot::Sender<()> {
    let shutdown_tx = moss_build::ops::watch::headless::start(
        moss_build::ops::watch::headless::HeadlessWatchConfig {
            folder_path: session.folder.to_string_lossy().into_owned(),
            session,
            host_ports: Arc::new(|session| crate::events::host_ports(None, session)),
            plugins,
        },
    )
    .await;

    shutdown_tx
}

/// Start the folder's reconciliation sweep (the engine's, `ops::watch::sweep`)
/// for the GUI open path, bound to `session`.
///
/// Started at open, BEFORE the first build: when that build defers on the
/// cloud gate, the sweep's download requests and arrival-paced rebuilds are
/// what eventually lift it. `moss build` and `moss deploy` build the same
/// session and exit, so they do not start one. Dispatch is the same
/// [`request_rebuild`] the watcher's closure runs; health goes out through the
/// typed Tauri bus (and the SSE carrier), cloud-sync progress through the
/// app's reporter.
pub(crate) async fn start_sweep(app: tauri::AppHandle, session: Arc<crate::system::folder_session::FolderSession>) {
    let host = Arc::new(RebuildHost::resolve(Some(app.clone()), &session));
    let dispatch: RebuildDispatch = Arc::new(move |req| {
        let host = host.clone();
        Box::pin(async move {
            request_rebuild(&host, None, req).await;
        })
    });
    let emit: EventRelay = {
        let app = app.clone();
        Arc::new(move |event| crate::events::emit_moss_event(&app, event))
    };
    let cadence = crate::system::cadence::receiver_for(Some(&app));
    let reporter = Arc::new(crate::events::TauriReporter::tier2(app));
    moss_build::ops::watch::sweep::start(
        session,
        moss_build::ops::watch::sweep::SweepHost { dispatch, reporter, emit, cadence },
    )
    .await;
}

/// Ensure `folder_path`'s rebuild worker exists — before the folder's own
/// first build starts, not after.
///
/// [`start_file_watching`] registers the worker only after `build_folder`'s
/// initial `run_pipeline` has returned. A trigger landing before that —
/// chiefly the sweep's arrival-driven dispatch, started at open (see
/// `start_sweep`'s doc comment) — would find `worker::get` empty and build
/// inline: a second, uncoordinated `run_pipeline` racing the open build
/// against the same `stage_dir`. Calling this at open, alongside the sweep
/// spawn, makes any such trigger enqueue into the worker's slot, which admits
/// it only once the open build releases the stage-write lock (the
/// `try_lock_stage_write` probe in `attempt_admitted_rebuild`).
///
/// Calls [`moss_build::ops::watch::register_worker`], not `ensure_worker`:
/// this IS the open sequence's first registration, so a stale entry already
/// in the registry (a re-open racing its own previous session's teardown,
/// which sends its shutdown signal asynchronously and may not have been
/// processed yet) must be evicted, not reused — reusing it would enqueue
/// into a handle whose loop can see `shutdown_requested()` and exit without
/// draining anything. `start_file_watching`'s own later registration (inside
/// `ops::watch::start`, via `ensure_worker`) is the one call site allowed to
/// reuse — by then nothing else could have touched this folder's entry since
/// this call ran.
///
/// `server_port: None` here is harmless: the preview server has not started
/// yet at this point in the open sequence, and every admitted rebuild
/// resolves the LIVE port itself via [`RebuildHost::preview_port`], falling
/// back to whatever this closure captured only if that lookup fails.
pub(crate) fn ensure_rebuild_worker(app: Option<tauri::AppHandle>, session: &Arc<crate::system::folder_session::FolderSession>) {
    let folder_path = session.folder.to_string_lossy().into_owned();
    if app.as_ref().is_some_and(|app| crate::preview::takeover::local_guard(app, std::path::Path::new(&folder_path)).is_none()) { return; }
    let host = Arc::new(RebuildHost::resolve(app, session));
    let attempt: RebuildAttempt = {
        let host = host.clone();
        Arc::new(move |req, handle| {
            let host = host.clone();
            Box::pin(async move { attempt_admitted_rebuild(&host, None, req, &handle).await })
        })
    };
    let spawner: Arc<dyn crate::build::ports::spawner::Spawner> =
        Arc::new(crate::events::TauriSpawner);
    moss_build::ops::watch::register_worker(&folder_path, &spawner, attempt);
}

/// One folder's rebuild capabilities, resolved ONCE at construction.
///
/// Every branch on "is there a shell?" lives in [`RebuildHost::resolve`] and
/// nowhere else — the same rule `events::host_ports` states for the pipeline's
/// host seam ("resolved HERE, once, at the entry point"). Threading an
/// `Option<AppHandle>` through the chain would re-answer the question per
/// rebuild (progress reporter, live port, host ports, tier-2 reporter), a
/// dead mode flag in another shape.
///
/// `app` survives only for the managed-state lookups the module doc keeps
/// here (`RebuildState`); it is state access, not a mode.
pub(crate) struct RebuildHost {
    /// The folder every capability below is bound to.
    folder: String,
    app: Option<tauri::AppHandle>,
    /// What is serving the preview at COMPLETION. Folder-scoped
    /// and shell-only, so it resolves to a value.
    live_port: Option<crate::build::ports::LivePortResolver>,
    /// The tier-1 (loading-screen) sink. A closure, not a value: the GUI's
    /// progress channel is registered and dropped between rebuilds, so the
    /// LOOKUP must stay per-build even though the branch does not.
    progress: Arc<dyn Fn() -> crate::build::ProgressSink + Send + Sync>,
    /// The pipeline's host seam. A closure because `HostPorts` is consumed by
    /// each run; the shell branch inside it is already resolved.
    ports: Arc<dyn Fn() -> crate::build::HostPorts + Send + Sync>,
    /// The current cadence, read fresh at each admission
    /// (`*cadence.borrow()`) — a test can hand this a receiver it drives
    /// directly, no mock `AppHandle` needed (this repo has none — see
    /// `counting_host`).
    cadence: tokio::sync::watch::Receiver<moss_build::ops::watch::cadence::Cadence>,
}

impl RebuildHost {
    /// The one place that asks which host this is.
    pub(crate) fn resolve(app: Option<tauri::AppHandle>, session: &Arc<crate::system::folder_session::FolderSession>) -> Self {
        let folder = session.folder.to_string_lossy().into_owned();
        let live_port = crate::build_shell::live_port_resolver(app.as_ref(), &folder);
        let progress: Arc<dyn Fn() -> crate::build::ProgressSink + Send + Sync> = match app.clone() {
            // GUI: the loading-screen channel when one is registered, else
            // nothing (Tier-2 events go through the host ports).
            Some(a) => Arc::new(move || {
                let channel: Option<tauri::ipc::Channel<ProgressUpdate>> = a
                    .try_state::<ProgressChannelState>()
                    .and_then(|state| state.channel.lock().ok().map(|guard| guard.clone()))
                    .flatten();
                match channel {
                    Some(ch) => Arc::new(crate::events::TauriReporter::new(ch, a.clone()))
                        as crate::build::ProgressSink,
                    None => crate::build::null_sink(),
                }
            }),
            // Headless: the SSE carrier, so a browser attached to
            // `moss build --serve --watch` hears the rebuild's `BuildComplete`
            // (its refresh signal) instead of a discarding sink.
            None => Arc::new(|| Arc::new(crate::preview::server::events::CarrierReporter)),
        };
        let ports = {
            let app = app.clone();
            let session = session.clone();
            Arc::new(move || crate::events::host_ports(app.as_ref(), &session))
                as Arc<dyn Fn() -> crate::build::HostPorts + Send + Sync>
        };
        let cadence = crate::system::cadence::receiver_for(app.as_ref());
        Self { folder, app, live_port, progress, ports, cadence }
    }

    /// [`resolve`](Self::resolve) for the folder at `folder`: its open session,
    /// or a standalone one when it is not the open folder (as a headless build
    /// has).
    pub(crate) fn resolve_open(app: Option<tauri::AppHandle>, folder: &str) -> Self {
        let folder = std::path::Path::new(folder);
        Self::resolve(app, &crate::infra::folder_state::session_or_standalone(folder))
    }

    pub(crate) fn app(&self) -> Option<&tauri::AppHandle> {
        self.app.as_ref()
    }

    /// The folder's rebuild flags, when a shell manages them. A borrow of
    /// managed state, so it is fetched per use rather than stored.
    pub(crate) fn rebuild_state(&self) -> Option<tauri::State<'_, RebuildState>> {
        self.app.as_ref().and_then(|a| a.try_state::<RebuildState>())
    }

    /// Nobody can see the site (`system::cadence`) and it has one to show:
    /// rebuilds wait. A folder with nothing to show yet builds anyway, so a
    /// person who opened it and switched away comes back to the preview.
    fn rebuild_waits_for_a_viewer(&self) -> bool {
        matches!(*self.cadence.borrow(), moss_build::ops::watch::cadence::Cadence::Background)
            && moss_build::moss_paths::MossPaths::new(std::path::Path::new(&self.folder)).has_servable_generation()
    }

    /// The port to report on this rebuild's `complete`: what the shell has
    /// registered for the folder right now, else the caller's. Asked per
    /// dispatch (a server can be re-keyed between them), branch-free.
    pub(crate) fn preview_port(&self, fallback: Option<u16>) -> Option<u16> {
        self.app
            .as_ref()
            .and_then(|a| crate::build_shell::resolve_preview_server_port(a, &self.folder))
            .or(fallback)
    }
}

/// Request a rebuild of `folder_path`. Returns after ENQUEUEING — the build
/// itself runs on the folder's dedicated worker task, one at a time, so no
/// caller (the watcher's select loop, the reconciler, the cloud supervisor,
/// the publish thaw) can be parked by a wedged build.
///
/// Requests coalesce in a capacity-1 slot: a request landing while one is
/// queued merges with it (`worker::merge_requests` — the old
/// `rebuild_pending` degradation rule), and a request landing mid-build is
/// picked up by the worker's next iteration, guaranteed (see the no-lost-
/// request note in `worker`). The publish freeze is checked by the
/// worker at ADMISSION, not here: a frozen-out request stays parked in its
/// folder's slot and the thaw pokes every slot, so no folder's catch-up can
/// be lost.
///
/// `MOSS_REBUILD_WORKER=off` routes to [`trigger_rebuild_inline`], the
/// pre-worker body.
pub(crate) async fn trigger_rebuild_with_lock(
    host: &RebuildHost,
    server_port: Option<u16>,
    rename_pairs: &[(String, String)],
    trigger: BuildTrigger,
    reason: BuildReason,
) {
    request_rebuild(
        host,
        server_port,
        worker::RebuildRequest {
            rename_pairs: rename_pairs.to_vec(),
            trigger,
            gate_paths: None,
            reason: Some(reason),
        },
    )
    .await
}

/// Full-fidelity enqueue: the driver's [`RebuildDispatch`], carrying the
/// deferred content-hash gate paths alongside the trigger.
/// [`trigger_rebuild_with_lock`] is the unconditional wrapper every non-pump
/// producer keeps using.
async fn request_rebuild(
    host: &RebuildHost,
    server_port: Option<u16>,
    req: worker::RebuildRequest,
) {
    let folder_path = host.folder.as_str();
    if host.app().is_some_and(|app| crate::preview::takeover::local_guard(app, std::path::Path::new(folder_path)).is_none()) { return; }
    let Err(req) = enqueue_on_worker(host.app.as_ref(), folder_path, req) else { return };
    // Building inline is routine only under the MOSS_REBUILD_WORKER=off kill
    // switch, where no worker is ever registered for anyone.
    if worker::worker_enabled() {
        // In the GUI the open path registers this folder's worker before
        // the first build
        // and it stays registered while the folder is watched, so a miss
        // there is a bug: `debug_assert` catches it in dev and tests.
        // Headless-style `RebuildHost`s (including ad-hoc test setups
        // that deliberately exercise this fallback — see
        // `relay_tests.rs`): routine degradation, nothing asserts.
        debug_assert!(
            host.app.is_none(),
            "rebuild dispatched for '{}' with the worker enabled but no worker \
             registered — every open path must call ensure_rebuild_worker before \
             any trigger can fire",
            folder_path
        );
        log::warn!("No rebuild worker registered for '{}' — building inline", folder_path);
    }
    inline_with_pump_gate(host, server_port, req).await
}

/// Queue `req` on the folder's worker. Hands it back when the worker is
/// switched off or none is registered for the folder.
fn enqueue_on_worker(app: Option<&tauri::AppHandle>, folder: &str, req: worker::RebuildRequest) -> Result<(), worker::RebuildRequest> {
    let handle = if worker::worker_enabled() { worker::get(folder) } else { None };
    let Some(handle) = handle else { return Err(req) };
    note_queued(app);
    crate::log_report::paint::requested(&req.trigger);
    handle.enqueue(req);
    Ok(())
}

/// Derived signal, not coordination: `rebuild_pending` = "a request is
/// queued", read by `deploy::wait_for_rebuild_quiet`. Stored BEFORE the
/// enqueue: the worker clears it at admission, and this store must
/// happen-before that clear — enqueue-then-store lets a fast worker
/// consume the request and clear the flag first, leaving it stale-true
/// over an empty slot, and a later deploy's quiet-wait then stalls on a
/// build that already ran. Skipped while a publish holds the freeze — the
/// parked request is deliberately invisible to the quiet-wait, or a deploy
/// waiting inside its own freeze would stall on it.
fn note_queued(app: Option<&tauri::AppHandle>) {
    if crate::deploy::publish_in_flight() {
        return;
    }
    if let Some(state) = app.and_then(|a| a.try_state::<RebuildState>()) {
        state.rebuild_pending.store(true, Ordering::SeqCst);
    }
}

/// A complete import batch can change the whole site, including the home
/// page and theme. A folder switch must not send it to the next session.
pub(crate) fn import_ready(app: Option<&tauri::AppHandle>, session: &Arc<crate::system::folder_session::FolderSession>) {
    let folder = &session.folder;
    if session.cancel.is_cancelled() { return; }
    if let Some(app) = app {
        if !crate::infra::folder_state::session_for(folder).is_some_and(|open| Arc::ptr_eq(&open, session))
            || crate::preview::takeover::local_guard(app, folder).is_none() { return; }
    }
    let request = worker::RebuildRequest {
        reason: Some(BuildReason::Watch),
        ..worker::RebuildRequest::full()
    };
    let _ = enqueue_on_worker(app, &folder.to_string_lossy(), request);
}

/// Ask the folder's worker for the rebuild that a change the app just made
/// needs, so the preview does not wait for the OS to report it. Never builds
/// inline: with no worker running, the watcher's own event is the fallback.
pub(crate) fn hand_off(app: Option<&tauri::AppHandle>, folder: &std::path::Path, change: moss_build::commands::Change<'_>) {
    let Some(req) = moss_build::ops::watch::request_for(folder, change) else { return };
    if enqueue_on_worker(app, &folder.to_string_lossy(), req).is_err() && worker::worker_enabled() {
        log::warn!(target: "moss::build::watch", "No rebuild worker for '{}': a {} waits for the watcher", folder.display(), change.what());
    }
}

/// The `MOSS_REBUILD_WORKER=off` / no-worker route for a pump request: in the
/// pre-worker world the content-hash gate ran on the pump, so a request that
/// deferred it must run it here — inline, blocking this caller exactly as the
/// old body did — before the inline build.
async fn inline_with_pump_gate(
    host: &RebuildHost,
    server_port: Option<u16>,
    req: worker::RebuildRequest,
) {
    if !req.gate_admits(host.folder.as_str(), "inline").await {
        return;
    }
    trigger_rebuild_inline(host, server_port, &req.rename_pairs, req.trigger, req.reason).await
}

/// The pre-worker rebuild body (inline await, app-global lock), which
/// `MOSS_REBUILD_WORKER=off` selects.
///
/// This function implements a rebuild lock with a queue of max length 1:
/// - If no rebuild is in progress, start one immediately
/// - If a rebuild is in progress, mark `rebuild_pending` and return
/// - After rebuild completes, check `rebuild_pending` and do one follow-up rebuild
async fn trigger_rebuild_inline(
    host: &RebuildHost,
    server_port: Option<u16>,
    rename_pairs: &[(String, String)],
    trigger: BuildTrigger,
    reason: Option<BuildReason>,
) {
    let folder_path = host.folder.as_str();
    // THE FREEZE (rationale in deploy/freeze.rs). No rebuild is admitted
    // while a publish is in flight, so the
    // publish's drain waits on a set that only shrinks. The old global
    // `deferred_rebuild` side channel is gone; the deferral is recorded in
    // the folder's request slot, which the thaw pokes — the worker runs the
    // catch-up even while this kill-switch path handles ordinary triggers.
    if crate::deploy::publish_in_flight() {
        log::info!(target: "moss::build::watch", "Build frozen by a publish — deferring this rebuild");
        if let Some(handle) = worker::get(folder_path) {
            handle.enqueue(worker::RebuildRequest { reason, ..worker::RebuildRequest::full() });
        }
        return;
    }

    // Get rebuild state from app
    let rebuild_state = match host.rebuild_state() {
        Some(state) => state,
        None => {
            // Fallback: if state not available, just do the rebuild directly
            log::warn!("RebuildState not available, falling back to direct rebuild");
            do_rebuild_and_notify(host, server_port, rename_pairs, trigger, reason, None).await;
            return;
        }
    };

    // Try to acquire the rebuild lock using compare_exchange
    // This is atomic: only one thread can successfully change false -> true
    let acquired = rebuild_state.is_rebuilding.compare_exchange(
        false, // expected: not currently rebuilding
        true,  // new value: mark as rebuilding
        Ordering::SeqCst,
        Ordering::SeqCst,
    );

    if acquired.is_err() {
        // Another rebuild is in progress - mark pending and return.
        // The follow-up rebuild below will catch up with whatever the
        // pre-rebuild manifest diff sees — we lose this batch's rename
        // pairs in favor of the pair the next watcher batch surfaces.
        // (A rename event that races a concurrent build is rare; the
        // subsequent debouncer tick re-emits the stitched pair on the
        // next quiet window.)
        // [diag] preview-wait: this batch is coalesced into the in-flight build's
        // single follow-up rebuild; it does NOT start its own refresh now.
        log::info!("[diag] preview-wait: rebuild already in flight → deferring this batch (pending=1)");
        rebuild_state.rebuild_pending.store(true, Ordering::SeqCst);
        return;
    }

    // We acquired the lock - do the rebuild.
    //
    // Released by a guard, not a trailing `store`. `is_rebuilding` is a single
    // app-global that nothing ever resets, so a task dropped at the await below
    // — a cancelled caller, a panic — would leave it set for the life of the
    // process: every later watcher batch would queue a rebuild nothing drains,
    // and every publish would fail waiting for a rebuild that never reports
    // quiet. Scoped so it releases BEFORE the follow-up rebuild below, which
    // has to be able to acquire it.
    {
        struct RebuildLock<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for RebuildLock<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _lock = RebuildLock(&rebuild_state.is_rebuilding);
        let diag_rebuild_start = std::time::Instant::now();
        do_rebuild_and_notify(host, server_port, rename_pairs, trigger, reason, None).await;
        log::debug!(
            "[diag] preview-wait: watcher rebuild finished in {} ms",
            diag_rebuild_start.elapsed().as_millis()
        );
    }

    // Check if there's a pending rebuild (changes occurred during our rebuild)
    let was_pending = rebuild_state
        .rebuild_pending
        .swap(false, Ordering::SeqCst);
    if was_pending {
        // Recursive call to handle pending changes. The follow-up rebuild
        // has no rename pairs of its own — the manifest diff still
        // surfaces the structural changes (deleted/new) so the iframe
        // gets refreshed. Trigger is Full: whatever changed during the
        // in-flight rebuild was never classified (this path exists
        // precisely because that batch's own pump call deferred rather
        // than ran), so there is no narrower trigger to pass — same
        // over-approximate-when-unsure rule as `classify_trigger`.
        Box::pin(trigger_rebuild_inline(host, server_port, &[], BuildTrigger::Full, None)).await;
    }
}

/// Run one watch rebuild through `run_pipeline()`, which tells the preview
/// what changed when it shows the render. Called by
/// `trigger_rebuild_with_lock` after acquiring the lock.
///
/// `admission_epoch` is the promotion epoch the worker minted when it
/// dequeued the request (`Some` only on the worker path); `None` lets
/// `run_pipeline` mint at the old post-build point.
///
/// Returns `false` when the pipeline failed (including a cloud-gate
/// deferral) — the worker uses this to restore the request and back off.
async fn do_rebuild_and_notify(
    host: &RebuildHost,
    server_port: Option<u16>,
    rename_pairs: &[(String, String)],
    trigger: BuildTrigger,
    reason: Option<BuildReason>,
    admission_epoch: Option<u64>,
) -> bool {
    let _owner = host.app().and_then(|app| crate::preview::takeover::local_guard(app, std::path::Path::new(host.folder.as_str())));
    if host.app().is_some() && _owner.is_none() { return false; }
    #[cfg(feature = "timing")]
    let rebuild_start = std::time::Instant::now();

    let source = std::path::PathBuf::from(host.folder.as_str());
    // The engine sends this rebuild's FileChanged when it shows the render,
    // with the renames it used; the app's own announced renames ride along
    // and leave the record when a FileChanged names them.
    let rename_pairs = announced::with_held(&source, rename_pairs);
    let mut ports = (host.ports)();
    ports.events = announced::forgetting(&source, ports.events);

    // Delegate to the unified pipeline (single code path for all builds)
    // Note: run_pipeline() handles plugins, staging, and the build itself.
    // We pass watch: false and start_server: false because the server is already
    // running and we don't want to restart file watching from within a rebuild.
    let result = run_pipeline(PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(&source),
        progress: (host.progress)(),
        plugins: PluginMode::SlotsOnly,
        watch: false,  // Don't restart watching from within a rebuild
        start_server: false,  // Server already running
        // ...and its port is what the caller resolved. Reported on `complete`
        // so a frontend that never got one (a build that stopped `Deferred`
        // returns Err before emitting `complete`) can still learn it from the
        // rebuild that lifts the cloud gate. See `PipelineConfig::server_port`.
        server_port,
        // ...and what is serving it at COMPLETION, which is a different
        // question with a different answer.
        live_port: host.live_port.clone(),
        host: ports,
        trigger,
        reason,
        // Watch-mode rebuild runs inside the long-lived process (GUI or
        // CLI `--watch`). Either way, the existing async `spawn_native_
        // process_sync` handles prewarm — synchronous prewarm here would
        // add 10-40s to every file save. Always `false`.
        exits_after_build: false,
        site_url_override: None,
        admission_epoch,
        rename_pairs,
    })
    .await;

    if let Err(e) = result {
        log::error!("❌ Rebuild failed: {}", e);
        return false;
    }
    #[cfg(feature = "timing")]
    log::debug!(target: "timing", "[rebuild] total: {:?}", rebuild_start.elapsed());
    true
}
