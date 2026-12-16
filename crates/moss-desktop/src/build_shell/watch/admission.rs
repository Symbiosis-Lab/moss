//! The rebuild worker's admission attempt — every gate a dequeued request
//! passes before it builds (the publish freeze, nobody looking, the
//! stage-write lock, the content-hash gate) — and the quiet-wait's catch-up
//! for a request the nobody-looking gate parked. Split out of `watch.rs` to keep
//! that file within its size budget.

use std::sync::atomic::Ordering;

use super::{do_rebuild_and_notify, trigger_rebuild_inline, worker, RebuildHost};

/// One admission attempt by the folder's worker: consume the derived pending
/// flag, check the publish freeze, mint the build's promotion epoch, run the
/// build. Reports how the attempt ended (`worker::AttemptOutcome`); every
/// deferring outcome restores the request to the slot first, and the worker
/// loop owns the corresponding wait (park / lock-retry tick / failure
/// backoff).
pub(super) async fn attempt_admitted_rebuild(
    host: &RebuildHost,
    server_port: Option<u16>,
    req: worker::RebuildRequest,
    handle: &std::sync::Arc<worker::WorkerHandle>,
) -> worker::AttemptOutcome {
    let folder_path = host.folder.as_str();
    let _owner = host.app().and_then(|app| crate::preview::takeover::local_guard(app, std::path::Path::new(folder_path)));
    if host.app().is_some() && _owner.is_none() { return worker::AttemptOutcome::Completed; }
    let rebuild_state = host.rebuild_state();
    // Dequeued: no longer "queued", whatever happens next. Cleared even on
    // the freeze path below — mirroring the old swap-then-gate order, where a
    // follow-up that hit the freeze had already consumed `rebuild_pending` —
    // so a deploy's quiet-wait inside its own freeze cannot stall on a
    // request the freeze itself is holding.
    if let Some(rs) = &rebuild_state {
        rs.rebuild_pending.store(false, Ordering::SeqCst);
    }

    // THE FREEZE, checked at ADMISSION. No rebuild is admitted
    // while a publish is in flight, so the publish's drain waits on a set
    // that only shrinks. The request is NOT lost: it returns to the slot and
    // `deploy::PublishGuard::drop` (the thaw) pokes every slot.
    if crate::deploy::publish_in_flight() {
        log::info!(
            target: "moss::build::watch",
            "Build frozen by a publish — request parked until the thaw"
        );
        handle.restore(req);
        return worker::AttemptOutcome::Parked;
    }

    // NOBODY LOOKING (`system::cadence`): no rebuild while `Background`,
    // unless the folder has no promoted site yet. The
    // request goes back to the slot and waits for the flip to `Live`, whose
    // `poke_all` runs it once. Here at admission rather than at the enqueue,
    // so no wake can leak a build: a stored permit, a backoff or lock-busy
    // retry, the publish thaw. Invisible to the quiet-wait like the freeze's
    // park: `deploy::wait_for_rebuild_quiet` builds it itself for every reader
    // of a sealed generation, which would otherwise stall until the window shows.
    if host.rebuild_waits_for_a_viewer() {
        crate::log_report::paint::dropped();
        handle.restore(req);
        return worker::AttemptOutcome::Parked;
    }

    // Kill switch: with MOSS_REBUILD_WORKER=off the worker still drains the
    // slot (it is how the publish thaw's catch-up is recorded), but it must
    // go through the inline body — which takes the old `is_rebuilding` CAS
    // lock and mints the epoch at the old post-build point — or a catch-up
    // here could run CONCURRENTLY with an inline watcher build of the same
    // folder. The freeze was already checked above, so the inline body's own
    // freeze branch (which would re-enqueue and spin the loop) is unreachable
    // in the common case and merely re-parks the request if a new publish
    // starts in between.
    if !worker::worker_enabled() {
        trigger_rebuild_inline(host, server_port, &req.rename_pairs, req.trigger.clone(), req.reason).await;
        return worker::AttemptOutcome::Completed;
    }

    // Re-admission is try-lock, not pile-up. The build takes the folder's stage-write
    // lock on a blocking-pool thread; admitting while a wedged holder sits on
    // it would park one such thread per retry behind it, forever. Probe first
    // — acquire-and-release — and re-park the request when held. The probe is
    // advisory (the seal tail can grab the lock between here and the build's
    // own acquisition; that brief wait is today's behavior and bounded), so
    // releasing immediately is sound. A missing session skips the probe, which
    // is a fallback and not a claim about safety: both CLI entry points
    // register one, so it only occurs in code paths that build without one.
    //
    // Ordered BEFORE the content-hash gate: the probe is one atomic try_lock,
    // the gate is a stat+SHA-256 pass over every deferred path (possibly
    // evicted cloud files) — running the gate first would re-hash the whole
    // set on every 500ms lock-busy tick for nothing. The gate's answer is
    // only consumed when admission proceeds, so nothing goes stale here.
    if let Some(session) = crate::infra::folder_state::session_for(std::path::Path::new(folder_path)) {
        if session.try_lock_stage_write().is_none() {
            // The worker loop logs the wait once, at its start and its end.
            // restore_VISIBLY: dequeue cleared `rebuild_pending`, and the
            // quiet-wait a publish runs must keep seeing this parked request
            // — the lock-busy window recurs after every build (seal tail).
            handle.restore_visibly(
                rebuild_state.as_ref().map(|rs| &rs.rebuild_pending),
                req,
            );
            return worker::AttemptOutcome::LockBusy;
        }
    }

    // ADMISSION-TIME CONTENT-HASH GATE (first version): the stat+SHA-256 pass
    // runs here, on the blocking pool, against the
    // freshest in-memory baseline. A request whose every producing event was
    // a gate-eligible Modify is disposed of when nothing actually changed —
    // that costs one no-op admission instead of a pump that can wedge on an
    // evicted file. `RebuildRequest::gate_admits` owns the check for both
    // hosts and both arms.
    if !req.gate_admits(folder_path, "at admission").await {
        crate::log_report::paint::dropped();
        return worker::AttemptOutcome::Completed;
    }

    if !run_admitted(host, server_port, &req, handle).await {
        // The slot survives failure: the request goes
        // back so the worker retries after backoff — without this, a failed
        // batch is never retried until the next unrelated change event.
        // restore_VISIBLY: a publish's quiet-wait must not read the 2–64s
        // backoff window as "quiet" and ship output missing the change this
        // request carries.
        handle.restore_visibly(rebuild_state.as_ref().map(|rs| &rs.rebuild_pending), req);
        return worker::AttemptOutcome::Failed;
    }
    worker::AttemptOutcome::Completed
}

/// Run a request past every admission gate: the build itself, under the
/// folder's promotion epoch, `is_rebuilding` and the overdue watchdog.
/// Returns whether the pipeline succeeded.
async fn run_admitted(
    host: &RebuildHost,
    server_port: Option<u16>,
    req: &worker::RebuildRequest,
    handle: &std::sync::Arc<worker::WorkerHandle>,
) -> bool {
    let folder_path = host.folder.as_str();
    let rebuild_state = host.rebuild_state();
    // Admission-time epoch: minted when the request is
    // dequeued, not when the build finishes, so a build that wedges and
    // un-wedges after its successor can never promote stale output over it —
    // `try_promote` compares epochs, and admitted-later means minted-later.
    let admission_epoch = crate::build::ship::next_promotion_epoch();

    // `is_rebuilding` = the worker is executing a build. Released by a guard
    // so a panic inside the build cannot leave it set for the life of the
    // process (every publish would then fail waiting for quiet).
    struct Running<'a>(Option<&'a std::sync::atomic::AtomicBool>);
    impl Drop for Running<'_> {
        fn drop(&mut self) {
            if let Some(flag) = self.0 {
                flag.store(false, Ordering::SeqCst);
            }
        }
    }
    if let Some(rs) = &rebuild_state {
        rs.is_rebuilding.store(true, Ordering::SeqCst);
    }
    let _running = Running(rebuild_state.as_ref().map(|rs| &rs.is_rebuilding));

    // Timeout = diagnostics only (first version): an over-deadline build gets an
    // ERROR and a degraded flag, never an abort — see `OverdueWatchdog`.
    let _watchdog = worker::OverdueWatchdog::arm(
        handle.clone(),
        folder_path,
        worker::REBUILD_OVERDUE_AFTER,
    );

    let diag_rebuild_start = std::time::Instant::now();
    // Past every admission gate above; the resource heartbeat drains it.
    crate::system::resource_heartbeat::build_started(&req.trigger);
    crate::log_report::paint::started(&req.trigger);
    let built = do_rebuild_and_notify(
        host,
        server_port,
        &req.rename_pairs,
        req.trigger.clone(),
        req.reason,
        Some(admission_epoch),
    )
    .await;
    log::debug!(
        "[diag] preview-wait: watcher rebuild finished in {} ms",
        diag_rebuild_start.elapsed().as_millis()
    );
    built
}

/// What a reader of a sealed generation must build itself
/// (`deploy::wait_for_rebuild_quiet`): the request the worker parked while
/// nobody was looking. Inside the publish freeze the worker cannot admit it,
/// and the rebuild flags do not show it, so without this a publish or a
/// saved version taken while hidden misses the last saves. `None` while `Live`,
/// where the slot is the worker's to drain.
///
/// The worker can hold the request for an instant on its way to parking it
/// (`take_for_attempt` sets `building`); that is waited out, not missed.
/// Called after the quiet-wait's flag wait, so no real build is in flight by
/// then.
pub(crate) async fn take_parked_while_hidden(host: &RebuildHost) -> Option<worker::RebuildRequest> {
    if !host.rebuild_waits_for_a_viewer() {
        return None;
    }
    let handle = worker::get(&host.folder)?;
    loop {
        if let Some(req) = handle.take() {
            return Some(req);
        }
        if !handle.is_building() {
            return None;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Build a request taken by [`take_parked_while_hidden`] now, through the
/// worker's own body so the preview hears its `FileChanged` too. A failed
/// build puts the request back for the flip to `Live` and fails the publish,
/// rather than shipping output without it.
pub(crate) async fn build_parked_now(host: &RebuildHost, req: worker::RebuildRequest) -> Result<(), String> {
    let Some(handle) = worker::get(&host.folder) else {
        return Err("Pre-deploy rebuild failed: the folder's rebuild worker is gone".into());
    };
    if !req.gate_admits(&host.folder, "before publish").await {
        return Ok(());
    }
    if run_admitted(host, host.preview_port(None), &req, &handle).await {
        return Ok(());
    }
    handle.restore(req);
    Err("Pre-deploy rebuild failed: the site's latest changes did not build".into())
}
