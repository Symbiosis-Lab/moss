//! The no-shell watch host: the rebuild bodies for a headless
//! `build --serve --watch`, and the process-global content-hash stash they
//! read.
//!
//! On the GUI the rebuild bodies are managed-state glue and stay host-side
//! (the driver is `ops/watch.rs`). Headless there is no `RebuildState`, no
//! publish freeze (a headless process cannot deploy), no progress channel and
//! no live-port resolver — what remains is worker admission, the stage-lock
//! probe, the content-hash gate and one `run_pipeline` call. Both headless
//! hosts — the app binary's `moss build` arm and `moss-cli` — construct
//! through here, so there is one copy of these bodies.
//!
//! What a host still decides arrives as [`HeadlessWatchConfig`] values: the
//! [`HostPorts`] each rebuild runs with (both are `HostPorts::headless`; the
//! two differ only in the `HostStore` — the app binary migrates `.moss` on
//! disk, moss-cli in memory), and the rebuild's [`PluginMode`].
//!
//! [`start`] also starts the folder's sweep (`ops/watch/sweep.rs`) beside the
//! watcher, on the same `dispatch` closure — the disk-vs-baseline backbone
//! that backstops a watcher stream dying silently is no longer app-only, so
//! `moss build --watch` gets it too.

use std::sync::Arc;

use crate::build::{run_pipeline, BuildTrigger, HostPorts, PipelineConfig, PluginMode};
use crate::ops::serve::events::CarrierReporter;
use crate::system::folder_session::FolderSession;
use crate::ops::watch::{worker, EventRelay, RebuildAttempt, RebuildDispatch, WatchConfig};

pub(crate) fn absolute_watch_root(folder_path: &str) -> String {
    let path = std::path::Path::new(folder_path);
    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."))
                .join(path)
        }
    });
    absolute.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::absolute_watch_root;

    #[test]
    fn relative_watch_root_is_canonicalized_for_absolute_notify_paths() {
        let expected = std::fs::canonicalize(".").expect("current directory is readable");
        assert_eq!(std::path::Path::new(&absolute_watch_root(".")), expected);
    }
}

/// Resolve the [`HostPorts`] a build of the session's folder runs with. A factory rather
/// than a value because every watch rebuild constructs a fresh set (ports are
/// not `Clone`), exactly as the app's `host_ports(app, folder)` is called per
/// rebuild.
pub type HostPortsFactory = Arc<dyn Fn(&Arc<FolderSession>) -> HostPorts + Send + Sync>;

/// A [`HostPortsFactory`] with the session it makes ports for.
#[derive(Clone)]
struct SessionPorts {
    factory: HostPortsFactory,
    session: Arc<FolderSession>,
}

impl SessionPorts {
    fn build(&self) -> HostPorts {
        (self.factory)(&self.session)
    }
}

/// Everything [`start`] needs from its host.
pub struct HeadlessWatchConfig {
    /// The watched project root.
    pub folder_path: String,
    /// The folder's open session: the watch's cancel scope and the session
    /// every rebuild's host ports are made for.
    pub session: Arc<FolderSession>,
    /// See [`HostPortsFactory`].
    pub host_ports: HostPortsFactory,
    /// Plugin participation for watch rebuilds, decided by
    /// [`crate::ops::run_headless_build`] and passed through unchanged.
    pub plugins: PluginMode,
}

/// Start a headless watch: the crate-side driver ([`super::start`]) wired to
/// the no-shell rebuild bodies below. Events go to the SSE carrier's bus —
/// the `CarrierReporter`/`publish` half of "one publisher per carrier"
/// (`ops/serve/events.rs`).
///
/// Returns the shutdown sender for the caller to hold: headless has no
/// managed watcher state to claim it, and dropping it stops the watch
/// immediately.
#[must_use = "dropping the shutdown sender stops the watcher immediately"]
pub async fn start(config: HeadlessWatchConfig) -> tokio::sync::oneshot::Sender<()> {
    // notify reports absolute paths. Keep the root in the same coordinate
    // system so vault-relative filtering does not judge the checkout's parent
    // directories or discard every event from a relative CLI argument.
    let folder_path = absolute_watch_root(&config.folder_path);
    // The caller's sender stops BOTH the watcher and the sweep: this task
    // relays it, cancelling the folder's session (which ends the sweep and
    // frees its claim, so a resumed process starts a fresh one) and then
    // handing the watcher its own shutdown. A dropped sender resolves the
    // await too.
    let (shutdown_tx, outer_rx) = tokio::sync::oneshot::channel::<()>();
    let (inner_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let session = config.session.clone();
    {
        let session = session.clone();
        tokio::spawn(async move {
            let _ = outer_rx.await;
            session.cancel.cancel();
            let _ = inner_tx.send(());
        });
    }

    let emit: EventRelay = Arc::new(|event| crate::ops::serve::events::publish(&event));
    let dispatch: RebuildDispatch = {
        let folder = folder_path.clone();
        let host_ports = SessionPorts { factory: config.host_ports.clone(), session: session.clone() };
        let plugins = config.plugins.clone();
        Arc::new(move |req| {
            let folder = folder.clone();
            let host_ports = host_ports.clone();
            let plugins = plugins.clone();
            Box::pin(async move {
                request_rebuild(&folder, &host_ports, plugins, req).await;
            })
        })
    };
    let attempt = rebuild_attempt(&folder_path, &SessionPorts { factory: config.host_ports.clone(), session: session.clone() }, config.plugins);

    // Headless has no visibility signal (no window, no webview) — the
    // cadence-aware timers this receiver drives must never throttle, so it
    // is pinned to `Live` for the life of the watch. The sender drops
    // normally at the end of this function (`super::start(...).await`
    // below only completes setup and returns almost immediately — it
    // spawns the long-lived session task and hands back — so a sender
    // meant to outlive that session could never have been scoped to this
    // function correctly anyway): `CadenceTicker` treats a closed channel
    // as "the cadence is fixed from here" and just keeps waiting out the
    // last-known interval, so there is nothing that needs to stay alive.
    let (_sender, always_live) =
        tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Live);
    super::start(WatchConfig {
        folder_path: folder_path.clone(),
        session: session.clone(),
        spawner: Arc::new(crate::build::ports::spawner::TokioSpawner),
        shutdown_rx,
        emit: emit.clone(),
        dispatch: dispatch.clone(),
        attempt,
        cadence: always_live.clone(),
    })
    .await;

    // The correctness backbone beside the accelerator: same folder, same
    // `dispatch` (so a sweep trigger takes the identical worker-slot →
    // admission → content-hash-gate → build path a watcher trigger does),
    // the carrier reporter for cloud-sync progress (a no-op today — nothing
    // headless renders it yet, same as before this crossed). Started AFTER
    // `super::start` so the worker it just registered is in place for the
    // sweep's first stat pass.
    super::sweep::start(
        session,
        super::sweep::SweepHost { dispatch, reporter: Arc::new(CarrierReporter), emit, cadence: always_live },
    )
    .await;

    shutdown_tx
}

/// The folder's worker's admission attempt, see [`attempt_admitted_rebuild`].
fn rebuild_attempt(folder_path: &str, host_ports: &SessionPorts, plugins: PluginMode) -> RebuildAttempt {
    let (folder, host_ports) = (folder_path.to_string(), host_ports.clone());
    Arc::new(move |req, handle| {
        let (folder, host_ports) = (folder.clone(), host_ports.clone());
        Box::pin(async move { attempt_admitted_rebuild(&folder, &host_ports, plugins, req, &handle).await })
    })
}

/// Register the folder's rebuild worker before its first build, so a change
/// moss itself makes while that build runs (a save or a rename in an editor
/// the server already serves) has a worker to ask. Its build takes the
/// folder's stage lock like any rebuild, so it waits out the write the first
/// build is in. [`start`] then finds this worker instead of registering one.
/// The first build now sees a worker: a plugin's background read is adopted
/// and its result re-rendered by the worker, not awaited. A video's encode
/// still holds the seal, since a headless build has no spawner to detach it
/// on. On a tokio runtime.
pub fn register_worker(
    folder_path: &str,
    session: &Arc<FolderSession>,
    host_ports: &HostPortsFactory,
    plugins: PluginMode,
) {
    let host_ports = SessionPorts { factory: host_ports.clone(), session: session.clone() };
    let folder_path = absolute_watch_root(folder_path);
    let spawner: Arc<dyn crate::build::ports::spawner::Spawner> = Arc::new(crate::build::ports::spawner::TokioSpawner);
    super::register_worker(&folder_path, &spawner, rebuild_attempt(&folder_path, &host_ports, plugins));
}

/// Enqueue a rebuild with the folder's worker — the headless
/// [`RebuildDispatch`]. No `rebuild_pending` bookkeeping and no publish-freeze
/// check: both exist for the GUI's deploy quiet-wait, and a headless process
/// cannot publish.
async fn request_rebuild(
    folder_path: &str,
    host_ports: &SessionPorts,
    plugins: PluginMode,
    req: worker::RebuildRequest,
) {
    if !worker::worker_enabled() {
        return inline_with_pump_gate(folder_path, host_ports, plugins, req).await;
    }
    let Some(handle) = worker::get(folder_path) else {
        // Every caller is watcher-adjacent, so a worker should exist; if one
        // doesn't, building inline loses nothing (the app's fallback rule).
        log::warn!("No rebuild worker registered for '{}' — building inline", folder_path);
        return inline_with_pump_gate(folder_path, host_ports, plugins, req).await;
    };
    handle.enqueue(req);
}

/// The `MOSS_REBUILD_WORKER=off` / no-worker route: run the deferred
/// content-hash gate inline (as the pre-worker pump did), then build.
async fn inline_with_pump_gate(
    folder_path: &str,
    host_ports: &SessionPorts,
    plugins: PluginMode,
    req: worker::RebuildRequest,
) {
    if !req.gate_admits(folder_path, "inline").await {
        return;
    }
    do_rebuild(folder_path, host_ports, plugins, &req.rename_pairs, req.trigger, req.reason, None)
        .await;
}

/// One admission attempt by the folder's worker — the headless
/// [`RebuildAttempt`]: stage-lock probe → content-hash gate → admission epoch
/// → build. The GUI arm's freeze check and `rebuild_pending`/`is_rebuilding`
/// stores have no headless counterpart (nothing deploys, nothing waits for
/// quiet), so the restores here are plain `restore`, never `restore_visibly`.
async fn attempt_admitted_rebuild(
    folder_path: &str,
    host_ports: &SessionPorts,
    plugins: PluginMode,
    req: worker::RebuildRequest,
    handle: &Arc<worker::WorkerHandle>,
) -> worker::AttemptOutcome {
    if !worker::worker_enabled() {
        inline_with_pump_gate(folder_path, host_ports, plugins, req).await;
        return worker::AttemptOutcome::Completed;
    }

    // STAGE-LOCK TRY-ADMISSION (phase 1b): probe — acquire-and-release — and
    // re-park when held, so a wedged holder cannot stack blocked admissions.
    // The probe is advisory; see the app arm's comment for the full rationale.
    if host_ports.session.try_lock_stage_write().is_none() {
        handle.restore(req);
        return worker::AttemptOutcome::LockBusy;
    }

    // ADMISSION-TIME CONTENT-HASH GATE (phase 1b): the stat+SHA-256 pass runs
    // on the blocking pool against the freshest stashed baseline; fail open.
    // Same owner as the app arm — see `RebuildRequest::gate_admits`.
    if !req.gate_admits(folder_path, "at admission").await {
        return worker::AttemptOutcome::Completed;
    }

    // Admission-time epoch: minted at dequeue so a build that wedges and
    // un-wedges after its successor can never promote stale output over it.
    let admission_epoch = crate::build::ship::next_promotion_epoch();

    let _watchdog =
        worker::OverdueWatchdog::arm(handle.clone(), folder_path, worker::REBUILD_OVERDUE_AFTER);

    let diag_rebuild_start = std::time::Instant::now();
    let built = do_rebuild(
        folder_path,
        host_ports,
        plugins,
        &req.rename_pairs,
        req.trigger.clone(),
        req.reason,
        Some(admission_epoch),
    )
    .await;
    log::info!(
        "[diag] preview-wait: watcher rebuild finished in {} ms",
        diag_rebuild_start.elapsed().as_millis()
    );
    if !built {
        // The slot survives failure: restore so the worker retries after
        // backoff instead of waiting for the next unrelated change event.
        handle.restore(req);
        return worker::AttemptOutcome::Failed;
    }
    worker::AttemptOutcome::Completed
}

/// Run one watch rebuild; its FileChanged reaches the SSE carrier from inside
/// the pipeline. `start_server: false`: the server is already running and
/// shares the session's serve state.
async fn do_rebuild(
    folder_path: &str,
    host_ports: &SessionPorts,
    plugins: PluginMode,
    rename_pairs: &[(String, String)],
    trigger: BuildTrigger,
    reason: Option<crate::build::BuildReason>,
    admission_epoch: Option<u64>,
) -> bool {
    let root = crate::vault::paths::VaultRoot::resolve(std::path::Path::new(folder_path));
    let server_port = worker::get(folder_path).and_then(|h| h.served_port());
    let result = run_pipeline(PipelineConfig {
        root,
        // Tier-1 progress goes to the carrier too, so an attached browser
        // hears the rebuild's BuildComplete receipt.
        progress: Arc::new(CarrierReporter),
        plugins,
        watch: false,         // don't restart watching from within a rebuild
        start_server: false,  // server already running
        server_port,
        live_port: None,
        host: host_ports.build(),
        trigger, reason,
        // Watch rebuilds run inside the long-lived serve process.
        exits_after_build: false,
        site_url_override: None,
        admission_epoch,
        // The pipeline sends this rebuild's FileChanged to the carrier itself,
        // when it shows the render.
        rename_pairs: rename_pairs.to_vec(),
    })
    .await;

    if let Err(e) = result {
        log::error!("❌ Rebuild failed: {}", e);
        return false;
    }
    true
}
