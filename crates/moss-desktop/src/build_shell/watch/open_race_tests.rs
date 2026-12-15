//! A trigger that lands while a folder's first build is still running must
//! queue in the worker's slot, never build inline: a second `run_pipeline` on
//! the same `stage_dir` ends in a 404 for files the first one wrote.
//! `build_with_preview_window` calls `ensure_rebuild_worker` before anything can
//! dispatch; these tests drive the branch that depends on it, `request_rebuild`'s
//! `worker::get`, without a Tauri app or a timing window.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A tiny buildable fixture — enough for `run_pipeline` to succeed fast.
pub(super) fn fixture_folder() -> (tempfile::TempDir, String) {
    let tmp = tempfile::tempdir().unwrap();
    // Not the tempdir root itself: `tempfile` names it `.tmpXXXX`, which
    // scans as a hidden/empty vault (see relay_tests.rs's own note).
    let vault = tmp.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("index.md"), "# Home\n\nbody\n").unwrap();
    let folder = vault.to_string_lossy().to_string();
    (tmp, folder)
}

/// A standalone session for `folder`, the unit the rebuild machinery now runs under.
pub(super) fn a_session(folder: &str) -> Arc<crate::system::folder_session::FolderSession> {
    crate::system::folder_session::FolderSession::new(folder.into())
}

/// A headless [`RebuildHost`] whose `progress` closure counts how many times
/// a rebuild body (`do_rebuild_and_notify`) asked it for a fresh sink — which
/// happens exactly once per REAL `run_pipeline` call the rebuild machinery
/// makes, whether that call ran inline (inside the dispatch's own await) or
/// was admitted later by the worker. Counting the closure invocation, not an
/// event it reports, is the injected counter — no log scraping.
fn counting_host(folder: &str, counter: Arc<AtomicUsize>) -> RebuildHost {
    RebuildHost {
        folder: folder.to_string(),
        app: None,
        live_port: None,
        progress: Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            crate::build::null_sink()
        }),
        ports: Arc::new({
            let session = a_session(folder);
            move || crate::events::host_ports(None, &session)
        }),
        cadence: crate::system::cadence::receiver_for(None),
    }
}

/// A headless `RebuildHost` (`app: None`) with no worker registered builds
/// inline without a panic. With a real `AppHandle` the same miss is a bug, since
/// every open path calls `ensure_rebuild_worker` first, and `request_rebuild`
/// asserts on it; that arm needs an `AppHandle`, which no test here has.
#[tokio::test(flavor = "multi_thread")]
async fn no_worker_registered_without_an_app_handle_still_builds_inline() {
    let (_tmp, folder) = fixture_folder();
    let counter = Arc::new(AtomicUsize::new(0));
    let host = counting_host(&folder, counter.clone());
    assert!(host.app.is_none(), "counting_host is the headless-style constructor");

    assert!(
        worker::get(&folder).is_none(),
        "fresh fixture folder must start with no registered worker"
    );

    // Must NOT panic (no debug_assert without an app handle) and must still
    // run the pipeline inline, as with no worker at all.
    trigger_rebuild_with_lock(&host, None, &[], BuildTrigger::Full, crate::build::BuildReason::Watch).await;

    assert_eq!(
        counter.load(Ordering::SeqCst),
        1,
        "a headless-style RebuildHost with no worker registered must still \
         fall back to building inline, not silently drop the request"
    );
}

/// With the worker registered first, a dispatch runs no pipeline inline: it
/// waits in the worker's slot, and the worker completes it exactly once.
#[tokio::test(flavor = "multi_thread")]
async fn worker_registered_early_a_dispatch_coalesces_instead_of_building_inline() {
    let (_tmp, folder) = fixture_folder();
    let counter = Arc::new(AtomicUsize::new(0));
    let host = counting_host(&folder, counter.clone());

    ensure_rebuild_worker(None, &a_session(&folder));
    assert!(
        worker::get(&folder).is_some(),
        "ensure_rebuild_worker must register a worker synchronously"
    );

    trigger_rebuild_with_lock(&host, None, &[], BuildTrigger::Full, crate::build::BuildReason::Watch).await;

    assert_eq!(
        counter.load(Ordering::SeqCst),
        0,
        "a worker exists, so the dispatch must only enqueue — running a \
         pipeline synchronously here is the double-pipeline bug"
    );

    // Not lost: the worker's own admission loop (through its OWN host, not
    // the counting one above — this step only proves the request was
    // honored, not who built it) must complete the enqueued request shortly
    // after.
    let handle = worker::get(&folder).expect("worker still registered");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while handle.last_completed().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the coalesced request was never admitted — it was lost, not merely delayed"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// The worker builds a request with the reason it was asked with, so the
/// folder's build record can tell a watcher batch from a person's action.
#[tokio::test(flavor = "multi_thread")]
async fn a_watch_rebuild_records_watch_as_its_reason() {
    let (_tmp, folder) = fixture_folder();
    let host = counting_host(&folder, Arc::new(AtomicUsize::new(0)));
    ensure_rebuild_worker(None, &a_session(&folder));

    trigger_rebuild_with_lock(&host, None, &[], BuildTrigger::Full, crate::build::BuildReason::Watch).await;

    let handle = worker::get(&folder).expect("worker still registered");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while handle.last_completed().is_none() {
        assert!(std::time::Instant::now() < deadline, "the worker never admitted the request");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let profile = moss_build::moss_paths::MossPaths::new(std::path::Path::new(&folder)).profile();
    let text = std::fs::read_to_string(&profile).expect("the build wrote its record");
    let reasons: Vec<serde_json::Value> = text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|r| r["reason"].clone())
        .collect();
    assert!(reasons.iter().any(|r| r == "watch"), "build records' reasons: {reasons:?}");
}

/// Re-open safety: `ensure_rebuild_worker` must register FRESH, never reuse
/// — an entry already in the registry at open time can be a STALE handle
/// from a torn-down previous session of the SAME folder whose shutdown
/// signal has been sent (`build_with_preview_window`'s `FileWatcherState`
/// teardown) but not yet processed by that session's own async task.
/// Reusing it would enqueue into a handle whose loop, once it next wakes,
/// sees `shutdown_requested()` and exits without draining anything —
/// silently dropping the re-open's own triggers. This is why the open path
/// calls `moss_build::ops::watch::register_worker` (always fresh) rather
/// than `ensure_worker` (reuse-if-present, sound only for `start()`'s later,
/// same-sequence call).
#[tokio::test(flavor = "multi_thread")]
async fn reopening_the_same_folder_evicts_a_worker_whose_shutdown_is_already_requested() {
    let (_tmp, folder) = fixture_folder();

    ensure_rebuild_worker(None, &a_session(&folder));
    let stale = worker::get(&folder).expect("first open registers a worker");
    // The gap `register_worker`'s unconditional eviction exists to survive:
    // shutdown requested, but not yet deregistered.
    stale.request_shutdown();
    assert!(
        worker::get(&folder).is_some(),
        "the stale handle is still registered — deregister has not run yet"
    );

    ensure_rebuild_worker(None, &a_session(&folder));
    let fresh = worker::get(&folder).expect("re-open registers a worker");

    assert!(
        !Arc::ptr_eq(&stale, &fresh),
        "re-open reused a worker whose shutdown was already requested instead \
         of registering a fresh one"
    );
}

/// The frontend asks the backend to build a freshly opened folder twice
/// (`config-ready` and `waitForConfig()`, see `build-singleflight.ts`), and
/// the second call lands after the first has settled — so `build_folder`
/// arms the same folder's watcher a second time. The first watcher task, on its
/// way out, must leave the worker handle it shares with its successor: with
/// none registered, the next file change panics in a debug build and the sweep
/// waits for good.
#[tokio::test(flavor = "multi_thread")]
async fn rearming_a_watched_folder_keeps_its_worker_registered() {
    let (_tmp, folder) = fixture_folder();
    let state = crate::types::runtime::FileWatcherState::default();
    let emit: EventRelay = Arc::new(|_| {});
    let spawner: Arc<dyn crate::build::ports::spawner::Spawner> =
        Arc::new(moss_build::build::ports::spawner::TokioSpawner);

    // Open registers the worker; each `build_folder` then arms the watcher.
    ensure_rebuild_worker(None, &a_session(&folder));
    arm_watch(None, a_session(&folder), None, Some(&state), emit.clone(), spawner.clone()).await;
    arm_watch(None, a_session(&folder), None, Some(&state), emit, spawner).await;

    // The replaced watcher task processes its shutdown asynchronously; watch
    // the registry across that window rather than guess how long it takes.
    let until = std::time::Instant::now() + std::time::Duration::from_millis(150);
    while std::time::Instant::now() < until {
        assert!(
            worker::get(&folder).is_some(),
            "re-arming the watcher must leave a worker registered for the folder"
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }

    // Close the folder like the app does, so no watcher or worker outlives
    // the fixture directory and builds into the process-global carrier.
    let senders: Vec<_> = state.shutdown_senders.lock().unwrap().drain().collect();
    for (_, tx) in senders {
        let _ = tx.send(());
    }
    while worker::get(&folder).is_some() {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}
