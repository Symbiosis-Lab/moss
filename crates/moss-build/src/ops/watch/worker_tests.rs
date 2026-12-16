//! Tests for the per-folder rebuild worker (phase 1a).
//!
//! The loop is generic over the admission attempt, so everything here runs
//! with closures — no AppHandle, no real build.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

fn content_only(path: &str) -> RebuildRequest {
    RebuildRequest {
        rename_pairs: Vec::new(),
        trigger: BuildTrigger::ContentOnly(vec![std::path::PathBuf::from(path)]),
        gate_paths: None,
        reason: None,
    }
}

fn with_pairs(pairs: &[(&str, &str)]) -> RebuildRequest {
    RebuildRequest {
        rename_pairs: pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        trigger: BuildTrigger::Structural(vec![]),
        gate_paths: None,
        reason: None,
    }
}

fn gated(paths: &[&str]) -> RebuildRequest {
    RebuildRequest {
        gate_paths: Some(paths.iter().map(std::path::PathBuf::from).collect()),
        ..RebuildRequest::full()
    }
}

// ── The merge rule ──────────────────────────────────────────────────────────

#[test]
fn a_merged_request_keeps_the_reason_that_says_most() {
    use crate::build::BuildReason::{Plugins, Watch};
    let ask = |reason| RebuildRequest { reason, ..content_only("a.md") };
    assert_eq!(merge_requests(ask(Some(Watch)), ask(Some(Plugins))).reason, Some(Plugins));
    assert_eq!(merge_requests(ask(None), ask(Some(Watch))).reason, Some(Watch));
    assert_eq!(merge_requests(ask(Some(Plugins)), ask(None)).reason, Some(Plugins));
}

#[test]
fn a_lone_request_keeps_its_rename_pairs_and_trigger() {
    let handle = WorkerHandle::new();
    handle.enqueue(with_pairs(&[("a.md", "b.md")]));
    let got = handle.take().expect("slot should hold the request");
    assert_eq!(got.rename_pairs, vec![("a.md".to_string(), "b.md".to_string())]);
    assert!(matches!(got.trigger, BuildTrigger::Structural(_)));
}

/// The merge preserves the classification instead of degrading it to `Full`.
///
/// Replaces `merging_coalesces_to_full_with_no_pairs`, which pinned the old
/// rule ("two batches never classified together have no narrower honest
/// trigger than Full"). That rule cost every save landing mid-build its
/// incremental gates, which on a large vault is a 223-page render instead of a
/// one-page one — and a full build being slower is what makes the NEXT save
/// land mid-build too.
#[test]
fn merging_preserves_the_narrowest_honest_trigger() {
    let paths = |t: &BuildTrigger| match t {
        BuildTrigger::ContentOnly(p) | BuildTrigger::Structural(p) => p.clone(),
        BuildTrigger::Full | BuildTrigger::Unobserved | BuildTrigger::ImagesSettled { .. } | BuildTrigger::VideosSettled => vec![],
    };

    // Two content-only batches union their paths and STAY content-only: the
    // gates are predicates over the path set, so the union carries exactly the
    // evidence a single batch holding both paths would have.
    let merged = merge_requests(content_only("a.md"), content_only("b.md"));
    assert!(matches!(merged.trigger, BuildTrigger::ContentOnly(_)), "got {:?}", merged.trigger);
    assert_eq!(
        paths(&merged.trigger),
        vec![std::path::PathBuf::from("a.md"), std::path::PathBuf::from("b.md")]
    );

    // A structural side wins — a create/remove anywhere in the union makes the
    // union structural — and rename pairs are kept, since the manifest diff
    // alone would report the rename as a delete plus a create.
    let merged = merge_requests(with_pairs(&[("a.md", "b.md")]), content_only("c.md"));
    assert!(matches!(merged.trigger, BuildTrigger::Structural(_)), "got {:?}", merged.trigger);
    assert_eq!(paths(&merged.trigger), vec![std::path::PathBuf::from("c.md")]);
    assert_eq!(merged.rename_pairs, vec![("a.md".to_string(), "b.md".to_string())]);

    // `Full` carries no paths and therefore no evidence, so it absorbs both
    // sides in either order — the one place over-approximating is still right.
    assert_eq!(
        merge_requests(RebuildRequest::full(), content_only("a.md")).trigger,
        BuildTrigger::Full
    );
    assert_eq!(
        merge_requests(content_only("a.md"), RebuildRequest::full()).trigger,
        BuildTrigger::Full
    );

    // The pictures a settle owes still render when an edit joins it, and its
    // proof walks the whole disk, so it sees the edit too; `Full` still wins.
    // The edit makes it the user's build, so it announces itself.
    let edited = BuildTrigger::ImagesSettled { edited: true };
    assert_eq!(merge_requests(content_only("a.md"), RebuildRequest::images_settled()).trigger, edited);
    assert_eq!(merge_requests(RebuildRequest::images_settled(), with_pairs(&[("a.md", "b.md")])).trigger, edited);
    assert!(edited.announces());
    let quiet = merge_requests(RebuildRequest::images_settled(), RebuildRequest::images_settled()).trigger;
    assert!(!quiet.announces(), "two settles are still nobody's save");

    // A video settle renders every page: beside a save that is `Full`, beside a
    // picture settle it stays a settle.
    assert_eq!(merge_requests(RebuildRequest::videos_settled(), content_only("a.md")).trigger, BuildTrigger::Full);
    assert_eq!(merge_requests(RebuildRequest::images_settled(), RebuildRequest::videos_settled()).trigger, BuildTrigger::VideosSettled);
    assert!(!BuildTrigger::VideosSettled.announces());
    assert_eq!(
        merge_requests(RebuildRequest::images_settled(), RebuildRequest::full()).trigger,
        BuildTrigger::Full
    );
}

/// The admission gate only widens under merge: two suppressible requests
/// union their paths; one unconditional side voids the gate entirely.
#[test]
fn merging_unions_gate_paths_and_unconditional_wins() {
    let merged = merge_requests(gated(&["a.md"]), gated(&["b.md", "a.md"]));
    assert_eq!(
        merged.gate_paths,
        Some(vec![std::path::PathBuf::from("a.md"), std::path::PathBuf::from("b.md")])
    );

    let merged = merge_requests(gated(&["a.md"]), content_only("c.md"));
    assert_eq!(
        merged.gate_paths, None,
        "an unconditional request must never become suppressible by merging"
    );
}

#[test]
fn enqueue_onto_an_occupied_slot_merges() {
    let handle = WorkerHandle::new();
    handle.enqueue(content_only("a.md"));
    handle.enqueue(content_only("b.md"));
    // The slot's subject: ONE request comes out, carrying both batches. The
    // trigger it carries is `merge_requests`' business — asserted next door in
    // `merging_preserves_the_narrowest_honest_trigger` — but pinning it here
    // too is what would catch the slot silently substituting its own.
    assert_eq!(
        handle.take(),
        Some(RebuildRequest {
            rename_pairs: vec![],
            trigger: BuildTrigger::ContentOnly(vec![
                std::path::PathBuf::from("a.md"),
                std::path::PathBuf::from("b.md")
            ]),
            gate_paths: None,
            reason: None,
        })
    );
    assert_eq!(handle.take(), None, "merge must not leave a second request");
}

/// A page made in the editor and saved a moment later: the save's request is
/// content-only and waits on the hash check, and it must not narrow the
/// create's.
#[test]
fn a_create_merged_with_a_gated_save_stays_structural_and_unconditional() {
    let page = "/site/untitled.md";
    let save = RebuildRequest { trigger: BuildTrigger::ContentOnly(vec![page.into()]), ..gated(&[page]) };
    let made = [page.to_string()];
    let create = || super::super::request_for(std::path::Path::new("/site"), crate::commands::Change::Created(&made)).unwrap();
    for (first, second) in [(create(), save.clone()), (save, create())] {
        let merged = merge_requests(first, second);
        assert!(matches!(merged.trigger, BuildTrigger::Structural(_)), "got {:?}", merged.trigger);
        assert_eq!(merged.gate_paths, None);
    }
}

#[test]
fn restore_preserves_a_deferred_request_and_merges_late_arrivals() {
    let handle = WorkerHandle::new();
    // Deferred alone: the request survives byte-for-byte (a frozen-out rename
    // keeps its pairs for the thaw's catch-up).
    let req = with_pairs(&[("a.md", "b.md")]);
    handle.restore(req.clone());
    assert_eq!(handle.take(), Some(req.clone()));
    // Deferred with a new arrival in between: merged, not lost.
    handle.enqueue(with_pairs(&[("c.md", "d.md"), ("a.md", "b.md")]));
    handle.restore(req);
    let merged = handle.take().expect("restore onto an occupied slot must merge, not drop");
    assert!(matches!(merged.trigger, BuildTrigger::Structural(_)), "got {:?}", merged.trigger);
    assert_eq!(
        merged.rename_pairs,
        vec![("a.md".to_string(), "b.md".to_string()), ("c.md".to_string(), "d.md".to_string())],
        "the deferred request's pairs, then the arrival's, without repeats"
    );
}

/// BLOCKER regression (phase 1b review): admission clears `rebuild_pending`
/// at dequeue, and `deploy::wait_for_rebuild_quiet` reads only
/// `is_rebuilding || rebuild_pending` — so a lock-busy or failed-build park
/// that restored WITHOUT re-raising the flag let a publish read the window
/// as "quiet" and upload output missing the user's last save. Pre-1b the
/// build blocked on the lock with `is_rebuilding = true`, so this is new
/// surface, not old behavior.
#[test]
fn restore_visibly_reraises_the_pending_flag_a_dequeue_cleared() {
    let handle = WorkerHandle::new();
    // The state after dequeue: flag cleared, no build running.
    let rebuild_pending = AtomicBool::new(false);
    let is_rebuilding = false;

    handle.restore_visibly(Some(&rebuild_pending), content_only("a.md"));

    let quiet = !is_rebuilding && !rebuild_pending.load(Ordering::SeqCst);
    assert!(
        !quiet,
        "a parked request (lock-busy / failed-build backoff) must keep the quiet-wait waiting"
    );
    assert!(handle.slot_occupied(), "the request itself survives the park");

    // No flag wired (headless): still just a restore.
    handle.restore_visibly(None, content_only("b.md"));
    assert!(handle.slot_occupied());
}

// ── The no-lost-request guarantee ───────────────────────────────────────────

/// A request enqueued while the worker is mid-build MUST result in a second
/// build, with no further poke — the core property the slot replaces the old
/// `rebuild_pending` bit for.
#[tokio::test]
async fn a_request_arriving_mid_build_is_built_next() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let builds = std::sync::Arc::new(AtomicUsize::new(0));
    let (first_started_tx, first_started_rx) = tokio::sync::oneshot::channel::<()>();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
    let (second_done_tx, second_done_rx) = tokio::sync::oneshot::channel::<()>();

    let b = builds.clone();
    let mut first_started = Some(first_started_tx);
    let mut release = Some(release_rx);
    let mut second_done = Some(second_done_tx);
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |_req| {
        let n = b.fetch_add(1, Ordering::SeqCst) + 1;
        let started = if n == 1 { first_started.take() } else { None };
        let gate = if n == 1 { release.take() } else { None };
        let done = if n == 2 { second_done.take() } else { None };
        async move {
            if let Some(tx) = started {
                tx.send(()).ok();
            }
            if let Some(rx) = gate {
                rx.await.ok(); // the first build is "in flight" until released
            }
            if let Some(tx) = done {
                tx.send(()).ok();
            }
            AttemptOutcome::Completed
        }
    }));

    handle.enqueue(content_only("a.md"));
    first_started_rx.await.expect("first build should start");
    // Mid-build: this must be picked up on the worker's next iteration.
    handle.enqueue(gated(&["b.md"]));
    release_tx.send(()).ok();

    tokio::time::timeout(Duration::from_secs(5), second_done_rx)
        .await
        .expect("the mid-build request must trigger a second build")
        .expect("second build should signal");
    assert_eq!(builds.load(Ordering::SeqCst), 2);

    handle.request_shutdown();
    tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("worker should exit on shutdown")
        .unwrap();
}

// ── A save's own request beside the watcher's ───────────────────────────────

#[derive(Clone, Copy)]
enum Ask {
    Save,
    /// An editor rename of `O.md` to the page.
    Move,
    /// The watcher's event; a stitched rename names `O.md` and the page.
    Event(notify::EventKind),
    /// A sweep pass that found the page edited against the baseline its walk read.
    Sweep,
    /// The same, against a seal newer than this process's stash: another moss
    /// process built the folder.
    SweepAgainstANewerSeal,
    Full,
}

#[derive(Clone, Copy, PartialEq)]
enum When {
    InTheSlot,
    DuringTheFirstBuild,
    AfterTheFirstBuild,
}

async fn request_for(ask: Ask, root: &std::path::Path, page: &std::path::Path) -> RebuildRequest {
    match ask {
        Ask::Save => crate::ops::watch::request_for(root, crate::commands::Change::Wrote(page)).expect("a save of a page asks for a rebuild"),
        Ask::Move => crate::ops::watch::request_for(root, crate::commands::Change::Moved(&[("O.md".into(), "P.md".into())])).unwrap(),
        Ask::Event(kind) => {
            let held = std::sync::Arc::new(std::sync::Mutex::new(None));
            let h = held.clone();
            let dispatch: crate::ops::watch::RebuildDispatch = std::sync::Arc::new(move |req| {
                *h.lock().unwrap() = Some(req);
                Box::pin(async {})
            });
            let emit: crate::ops::watch::EventRelay = std::sync::Arc::new(|_| {});
            let mut event = notify::Event::new(kind);
            event.paths = vec![page.to_path_buf()];
            if kind == notify::EventKind::Modify(notify::event::ModifyKind::Name(notify::event::RenameMode::Both)) {
                event.paths.insert(0, root.join("O.md"));
            }
            let batch = vec![notify_debouncer_full::DebouncedEvent::new(event, std::time::Instant::now())];
            crate::ops::watch::handle_debounced_batch(batch, root.to_str().unwrap(), &emit, &dispatch).await;
            let request = held.lock().unwrap().take();
            request.expect("the watcher asks for a rebuild")
        }
        Ask::Sweep | Ask::SweepAgainstANewerSeal => {
            use crate::build::watch::drift::{Drift, DriftKind, DriftReport};
            let mut report = DriftReport::default();
            report.drifted.insert("P.md".into(), Drift { kind: DriftKind::Edited, stamp: crate::build::stat::FileStat::of(&std::fs::metadata(page).unwrap()) });
            let stash_at = crate::system::build_records::records().content_hashes(root.to_str().unwrap()).and_then(|s| s.captured_at);
            let judged_at = if matches!(ask, Ask::Sweep) { stash_at } else { Some(stash_at.unwrap_or(0) + 1) };
            crate::ops::watch::sweep::request_for_drift(root, &report, &["P.md".into()], judged_at)
        }
        Ask::Full => RebuildRequest::full(),
    }
}

/// The builds two requests for one page give, and the bytes the last build
/// read. The page holds "saved" and the stash says so. It is saved again as
/// "saved again" before `first` is enqueued, or written with `in_first` inside
/// the first build after it read the page; `second` arrives `when`. The build
/// stashes the hash of the bytes it read, as a real one does.
async fn two_asks(first: Ask, second: Ask, when: When, in_first: Option<&'static [u8]>) -> (usize, Vec<u8>) {
    use sha2::{Digest, Sha256};
    fn stash(folder: &str, stat: crate::build::stat::FileStat, bytes: &[u8]) {
        let mut hashes = crate::types::content::SiteHashes::new();
        hashes.sources.insert("P.md".into(), crate::build::types::SourceMetadata::from_stat(format!("{:x}", Sha256::digest(bytes)), stat));
        crate::system::build_records::records().record_content_hashes(folder, hashes);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let folder = root.to_str().unwrap().to_string();
    let page = root.join("P.md");
    std::fs::write(&page, b"saved").unwrap();
    stash(&folder, crate::build::stat::FileStat::of(&std::fs::metadata(&page).unwrap()), b"saved");
    if in_first.is_none() {
        std::fs::write(&page, b"saved again").unwrap();
    }

    let handle = std::sync::Arc::new(WorkerHandle::new());
    let attempts = std::sync::Arc::new(AtomicUsize::new(0));
    let builds = std::sync::Arc::new(AtomicUsize::new(0));
    let served = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let pause = when == When::DuringTheFirstBuild || in_first.is_some();
    let (read_tx, read_rx) = tokio::sync::oneshot::channel::<()>();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
    let (mut read, mut release) = (pause.then_some(read_tx), pause.then_some(release_rx));
    let (a, b, s, f, p) = (attempts.clone(), builds.clone(), served.clone(), folder.clone(), page.clone());
    let attempt = move |req: RebuildRequest| {
        let (a, b, s, f, p) = (a.clone(), b.clone(), s.clone(), f.clone(), p.clone());
        let (read, release) = (read.take(), release.take());
        async move {
            if req.gate_admits(&f, "test").await {
                b.fetch_add(1, Ordering::SeqCst);
                let stat = crate::build::stat::FileStat::of(&std::fs::metadata(&p).unwrap());
                let bytes = std::fs::read(&p).unwrap();
                if let (Some(tx), Some(rx)) = (read, release) {
                    tx.send(()).ok();
                    rx.await.ok();
                }
                stash(&f, stat, &bytes);
                *s.lock().unwrap() = bytes;
            }
            a.fetch_add(1, Ordering::SeqCst);
            AttemptOutcome::Completed
        }
    };
    let attempted = |n: usize| {
        let attempts = attempts.clone();
        async move {
            tokio::time::timeout(Duration::from_secs(5), async {
                while attempts.load(Ordering::SeqCst) < n {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("every request is admitted or gated");
        }
    };

    handle.enqueue(request_for(first, &root, &page).await);
    if when == When::InTheSlot {
        handle.enqueue(request_for(second, &root, &page).await);
    }
    let worker = tokio::spawn(run_worker_loop(handle.clone(), attempt));
    if pause {
        read_rx.await.expect("the first build reads the page");
        if let Some(bytes) = in_first {
            std::fs::write(&page, bytes).unwrap();
        }
    }
    if when == When::DuringTheFirstBuild {
        handle.enqueue(request_for(second, &root, &page).await);
    }
    release_tx.send(()).ok();
    if when == When::AfterTheFirstBuild {
        attempted(1).await;
        handle.enqueue(request_for(second, &root, &page).await);
    }
    attempted(if when == When::InTheSlot { 1 } else { 2 }).await;

    handle.request_shutdown();
    tokio::time::timeout(Duration::from_secs(5), worker).await.expect("worker exits").unwrap();
    crate::system::build_records::records().forget_content_hashes(&folder);
    let served = served.lock().unwrap().clone();
    (builds.load(Ordering::SeqCst), served)
}

const MODIFY: notify::EventKind = notify::EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Content));

/// The watcher's event for a save moss made, before, during or after the
/// save's own build, gives one build; so does the save's request arriving
/// during or after a build the watcher's event started. Each is gated against
/// the stash the first build recorded.
#[tokio::test]
async fn a_save_and_its_watcher_event_build_once_in_any_order() {
    for (first, second, when) in [
        (Ask::Save, Ask::Event(MODIFY), When::InTheSlot),
        (Ask::Save, Ask::Event(MODIFY), When::DuringTheFirstBuild),
        (Ask::Save, Ask::Event(MODIFY), When::AfterTheFirstBuild),
        (Ask::Event(MODIFY), Ask::Save, When::DuringTheFirstBuild),
        (Ask::Event(MODIFY), Ask::Save, When::AfterTheFirstBuild),
    ] {
        let label = format!("{} first, the other {}", if matches!(first, Ask::Save) { "save" } else { "event" }, ["in the slot", "during", "after"][when as usize]);
        assert_eq!(two_asks(first, second, when, None).await, (1, b"saved again".to_vec()), "{label}");
    }
}

/// An editor rename's echo from the watcher, as one stitched rename or per
/// path, before, during or after the rename's own build, adds no build.
#[tokio::test]
async fn a_move_and_its_watcher_echo_build_once_in_any_order() {
    use notify::event::{ModifyKind, RenameMode};
    for mode in [RenameMode::Both, RenameMode::Any] {
        for when in [When::InTheSlot, When::DuringTheFirstBuild, When::AfterTheFirstBuild] {
            let echo = Ask::Event(notify::EventKind::Modify(ModifyKind::Name(mode)));
            assert_eq!(two_asks(Ask::Move, echo, when, None).await.0, 1, "{mode:?}, {}", ["in the slot", "during", "after"][when as usize]);
        }
    }
}

/// A sweep pass that caught a page a save or the watcher's event is building,
/// or has built, adds no build: the pass judged it against the baseline from
/// before that build.
#[tokio::test]
async fn a_sweep_catch_of_a_page_already_built_builds_nothing_more() {
    for (first, when) in [
        (Ask::Save, When::InTheSlot),
        (Ask::Save, When::DuringTheFirstBuild),
        (Ask::Save, When::AfterTheFirstBuild),
        (Ask::Event(MODIFY), When::DuringTheFirstBuild),
        (Ask::Event(MODIFY), When::AfterTheFirstBuild),
    ] {
        let label = format!("{} first, the sweep {}", if matches!(first, Ask::Save) { "save" } else { "event" }, ["in the slot", "during", "after"][when as usize]);
        assert_eq!(two_asks(first, Ask::Sweep, when, None).await, (1, b"saved again".to_vec()), "{label}");
    }
}

/// A sweep pass that judged the page against a seal another moss process
/// wrote, newer than this process's stash, builds it even though the disk
/// holds the bytes this process last built: the stash cannot vouch for what
/// that other build serves.
#[tokio::test]
async fn a_sweep_catch_against_a_newer_foreign_seal_is_built() {
    assert_eq!(two_asks(Ask::Save, Ask::SweepAgainstANewerSeal, When::AfterTheFirstBuild, None).await, (2, b"saved again".to_vec()));
}

/// A write the watcher never delivered, landing after a build read the page,
/// is built by the sweep's catch alone.
#[tokio::test]
async fn a_write_only_the_sweep_caught_is_built() {
    assert_eq!(two_asks(Ask::Full, Ask::Sweep, When::DuringTheFirstBuild, Some(b"saved again")).await, (2, b"saved again".to_vec()));
}

/// An editor's rename-save that the watcher reports as a bare rename of the
/// page, with no pair, is built, even when it lands after a build read the
/// page; the sweep's later catch of it adds nothing.
#[tokio::test]
async fn a_rename_save_reported_as_a_bare_rename_is_built_once() {
    use notify::event::{ModifyKind, RenameMode};
    let rename = Ask::Event(notify::EventKind::Modify(ModifyKind::Name(RenameMode::Any)));
    assert_eq!(two_asks(Ask::Full, rename, When::DuringTheFirstBuild, Some(b"saved again")).await, (2, b"saved again".to_vec()));
    assert_eq!(two_asks(rename, Ask::Sweep, When::AfterTheFirstBuild, None).await, (1, b"saved again".to_vec()));
}

/// The boundary: a watcher event that arrives as a create is never
/// hash-gated, so it builds the saved page a second time. macOS can report a
/// path's earlier create on a later write to it.
#[tokio::test]
async fn a_create_event_after_a_saves_build_builds_again() {
    let create = notify::EventKind::Create(notify::event::CreateKind::File);
    assert_eq!(two_asks(Ask::Save, Ask::Event(create), When::AfterTheFirstBuild, None).await, (2, b"saved again".to_vec()));
}

/// A save landing during a full build, after it read the page, gets one more
/// build, which reads the saved text.
#[tokio::test]
async fn a_save_during_a_full_build_is_built_next() {
    assert_eq!(two_asks(Ask::Full, Ask::Save, When::DuringTheFirstBuild, Some(b"saved again")).await, (2, b"saved again".to_vec()));
}

/// An event during a build the build has already read, that changes no bytes
/// (a sync client's rename-then-touch), builds nothing more.
#[tokio::test]
async fn an_event_during_the_build_that_changes_no_bytes_builds_nothing_more() {
    assert_eq!(two_asks(Ask::Full, Ask::Event(MODIFY), When::DuringTheFirstBuild, Some(b"saved")).await, (1, b"saved".to_vec()));
}

/// A write landing after the build read the page is built next.
#[tokio::test]
async fn a_save_landing_after_the_build_read_the_page_is_built_next() {
    assert_eq!(two_asks(Ask::Full, Ask::Event(MODIFY), When::DuringTheFirstBuild, Some(b"saved again")).await, (2, b"saved again".to_vec()));
}

// ── Freeze at admission ─────────────────────────────────────────────────────

/// A deferred request (attempt returns false after restoring it) is not lost:
/// the worker parks until poked, then builds it.
#[tokio::test]
async fn a_frozen_out_request_survives_until_the_thaw_poke() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let frozen = std::sync::Arc::new(AtomicBool::new(true));
    let builds = std::sync::Arc::new(AtomicUsize::new(0));
    let deferrals = std::sync::Arc::new(AtomicUsize::new(0));
    let (built_tx, built_rx) = tokio::sync::oneshot::channel::<()>();

    let h = handle.clone();
    let f = frozen.clone();
    let b = builds.clone();
    let d = deferrals.clone();
    let mut built = Some(built_tx);
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |req| {
        let h = h.clone();
        let f = f.clone();
        let b = b.clone();
        let d = d.clone();
        let tx = if f.load(Ordering::SeqCst) { None } else { built.take() };
        async move {
            if f.load(Ordering::SeqCst) {
                d.fetch_add(1, Ordering::SeqCst);
                h.restore(req); // the freeze path: request goes back, no progress
                return AttemptOutcome::Parked;
            }
            b.fetch_add(1, Ordering::SeqCst);
            if let Some(tx) = tx {
                tx.send(()).ok();
            }
            AttemptOutcome::Completed
        }
    }));

    handle.enqueue(content_only("a.md"));
    // Give the worker time to dequeue, defer, and park. The request must
    // still be there (restored), and nothing built.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(builds.load(Ordering::SeqCst), 0, "no build may run while frozen");
    assert!(deferrals.load(Ordering::SeqCst) >= 1, "the worker should have deferred");
    assert!(handle.slot_occupied(), "the deferred request must stay in the slot");

    frozen.store(false, Ordering::SeqCst);
    handle.poke(); // the thaw
    tokio::time::timeout(Duration::from_secs(5), built_rx)
        .await
        .expect("the thaw poke must drain the deferred request")
        .expect("build should signal");
    assert_eq!(builds.load(Ordering::SeqCst), 1);

    handle.request_shutdown();
    tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("worker should exit on shutdown")
        .unwrap();
}

// ── Failed-build backoff (phase 1b) ─────────────────────────────────────────

#[test]
fn backoff_doubles_from_base_and_caps() {
    assert_eq!(backoff_delay(1), Duration::from_secs(2));
    assert_eq!(backoff_delay(2), Duration::from_secs(4));
    assert_eq!(backoff_delay(3), Duration::from_secs(8));
    assert_eq!(backoff_delay(6), Duration::from_secs(64));
    assert_eq!(backoff_delay(7), BACKOFF_CAP, "delay must cap, not overflow");
    assert_eq!(backoff_delay(1000), BACKOFF_CAP);
}

/// Scripted attempt: each call runs the step for its ordinal, restoring the
/// request itself when the outcome defers (mirroring the contract
/// `attempt_admitted_rebuild` keeps in production).
fn scripted_attempts(
    handle: &std::sync::Arc<WorkerHandle>,
    script: Vec<AttemptOutcome>,
    times: &std::sync::Arc<Mutex<Vec<tokio::time::Instant>>>,
    done_tx: tokio::sync::oneshot::Sender<()>,
) -> impl FnMut(RebuildRequest) -> std::pin::Pin<Box<dyn std::future::Future<Output = AttemptOutcome> + Send>> {
    let handle = handle.clone();
    let times = times.clone();
    let mut done_tx = Some(done_tx);
    let mut step = 0usize;
    move |req| {
        let outcome = script.get(step).copied().unwrap_or(AttemptOutcome::Completed);
        step += 1;
        times.lock().unwrap().push(tokio::time::Instant::now());
        if !matches!(outcome, AttemptOutcome::Completed) {
            handle.restore(req);
        }
        if step == script.len() {
            if let Some(tx) = done_tx.take() {
                tx.send(()).ok();
            }
        }
        Box::pin(async move { outcome })
    }
}

/// A deterministically failing build retries with exponentially growing gaps
/// (2s, 4s, 8s) instead of spinning at event cadence.
#[tokio::test(start_paused = true)]
async fn failed_builds_back_off_exponentially() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    use AttemptOutcome::*;
    let attempt = scripted_attempts(&handle, vec![Failed, Failed, Failed, Completed], &times, done_tx);
    let worker = tokio::spawn(run_worker_loop(handle.clone(), attempt));

    handle.enqueue(content_only("broken.md"));
    done_rx.await.expect("all scripted attempts should run");

    let t = times.lock().unwrap().clone();
    assert_eq!(t.len(), 4);
    assert_eq!(t[1] - t[0], Duration::from_secs(2), "first retry after 2^1 base");
    assert_eq!(t[2] - t[1], Duration::from_secs(4), "second retry doubles");
    assert_eq!(t[3] - t[2], Duration::from_secs(8), "third retry doubles again");

    handle.request_shutdown();
    worker.await.unwrap();
}

/// A build that stopped on a file still in the cloud waits for the arrival
/// that enqueues its retry, with no timer and without counting toward the
/// backoff: a real failure after it still starts at the base delay.
#[tokio::test(start_paused = true)]
async fn a_build_waiting_on_the_cloud_waits_for_an_arrival_not_a_backoff() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_string_lossy().into_owned();
    let handle = register(&folder);
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (h, f, t) = (handle.clone(), folder.clone(), times.clone());
    let mut step = 0usize;
    let attempt = move |req: RebuildRequest| {
        step += 1;
        t.lock().unwrap().push(tokio::time::Instant::now());
        let outcome = match step {
            1 => {
                crate::build::cloud_readiness::raise_gate_for_a_deferred_build(&f, 0, &[], crate::build::ports::reporter::discarding(), "a page is still in the cloud");
                AttemptOutcome::Failed
            }
            2 => AttemptOutcome::Failed,
            _ => AttemptOutcome::Completed,
        };
        if outcome == AttemptOutcome::Failed { h.restore(req) }
        async move { outcome }
    };
    let worker = tokio::spawn(run_worker_loop(handle.clone(), attempt));
    handle.enqueue(content_only("index.md"));
    let attempts = |n: usize| { let t = times.clone(); async move { while t.lock().unwrap().len() < n { tokio::time::sleep(Duration::from_millis(1)).await } } };
    attempts(1).await;
    tokio::time::sleep(BACKOFF_CAP * 10).await;
    assert_eq!(times.lock().unwrap().len(), 1, "no timer retries a build waiting on the cloud");
    let arrived = tokio::time::Instant::now();
    handle.enqueue(content_only("index.md"));
    attempts(3).await;

    let t = times.lock().unwrap().clone();
    assert_eq!(t[1], arrived, "the arrival's enqueue retries at once");
    assert_eq!(t[2] - t[1], BACKOFF_BASE, "a real failure after a cloud wait backs off from the base");

    handle.request_shutdown();
    worker.await.unwrap();
    deregister(&folder, &handle);
    crate::build::cloud_readiness::take_gate(&folder);
}

/// One success resets the backoff counter: a later failure starts again at
/// the base delay, not where the previous streak left off.
#[tokio::test(start_paused = true)]
async fn a_successful_build_resets_the_backoff_counter() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    use AttemptOutcome::*;
    // Fail, succeed (streak broken), fail again, final attempt. The enqueue
    // for the post-success request is injected below via a scripted wrapper.
    let mut inner = scripted_attempts(&handle, vec![Failed, Completed, Failed, Completed], &times, done_tx);
    let h = handle.clone();
    let mut step = 0usize;
    let attempt = move |req: RebuildRequest| {
        step += 1;
        if step == 2 {
            // The success disposes of its request; hand the worker a fresh
            // one so the next (failing) attempt has something to chew on.
            h.enqueue(content_only("still-broken.md"));
        }
        inner(req)
    };
    let worker = tokio::spawn(run_worker_loop(handle.clone(), attempt));

    handle.enqueue(content_only("broken.md"));
    done_rx.await.expect("all scripted attempts should run");

    let t = times.lock().unwrap().clone();
    assert_eq!(t.len(), 4);
    assert_eq!(
        t[3] - t[2],
        Duration::from_secs(2),
        "the failure after a success must wait the BASE delay again (counter reset)"
    );

    handle.request_shutdown();
    worker.await.unwrap();
}

/// A new change event landing during a backoff wait cuts it short — a fixed
/// site rebuilds promptly instead of serving out the failure's sentence.
#[tokio::test(start_paused = true)]
async fn a_new_enqueue_cuts_a_backoff_wait_short() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (first_tx, first_rx) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let h = handle.clone();
    let ts = times.clone();
    let mut first_tx = Some(first_tx);
    let mut done_tx = Some(done_tx);
    let mut step = 0usize;
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |req| {
        step += 1;
        ts.lock().unwrap().push(tokio::time::Instant::now());
        let outcome = if step == 1 {
            h.restore(req);
            if let Some(tx) = first_tx.take() {
                tx.send(()).ok();
            }
            AttemptOutcome::Failed
        } else {
            if let Some(tx) = done_tx.take() {
                tx.send(()).ok();
            }
            AttemptOutcome::Completed
        };
        async move { outcome }
    }));

    handle.enqueue(content_only("broken.md"));
    first_rx.await.expect("first attempt should run");
    // The user saves a fix while the worker is serving its 2s backoff.
    handle.enqueue(content_only("fixed.md"));
    done_rx.await.expect("second attempt should run");

    let t = times.lock().unwrap().clone();
    assert_eq!(t.len(), 2);
    assert!(
        t[1] - t[0] < BACKOFF_BASE,
        "the enqueue's poke must end the backoff wait early (waited {:?})",
        t[1] - t[0]
    );

    handle.request_shutdown();
    worker.await.unwrap();
}

/// A wake that arrives DURING attempt N is spent on attempt N+1's immediate
/// admission — its leftover `Notify` permit must not ALSO shorten attempt
/// N+1's own backoff wait. Pin: after the preempting enqueue cuts wait N
/// short, wait N+1 runs its full scheduled length.
#[tokio::test(start_paused = true)]
async fn a_spent_preempting_wake_does_not_shorten_the_next_backoff_wait() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let h = handle.clone();
    let ts = times.clone();
    let mut done_tx = Some(done_tx);
    let mut step = 0usize;
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |req| {
        step += 1;
        ts.lock().unwrap().push(tokio::time::Instant::now());
        if step == 1 {
            // A new change lands while attempt 1 is running: bumps wake_seq
            // AND stores a Notify permit nobody is waiting on yet.
            h.enqueue(content_only("more.md"));
        }
        let outcome = if step <= 2 {
            h.restore(req);
            AttemptOutcome::Failed
        } else {
            if let Some(tx) = done_tx.take() {
                tx.send(()).ok();
            }
            AttemptOutcome::Completed
        };
        async move { outcome }
    }));

    handle.enqueue(content_only("broken.md"));
    done_rx.await.expect("all attempts should run");

    let t = times.lock().unwrap().clone();
    assert_eq!(t.len(), 3);
    assert!(
        t[1] - t[0] < BACKOFF_BASE,
        "the mid-attempt enqueue must cut wait 1 short (waited {:?})",
        t[1] - t[0]
    );
    assert_eq!(
        t[2] - t[1],
        backoff_delay(2),
        "wait 2 must run FULL length — the spent wake's leftover permit is stale, not a pass"
    );

    handle.request_shutdown();
    worker.await.unwrap();
}

// ── Panic isolation ─────────────────────────────────────────────────────────

/// A panic anywhere in the admission attempt must not kill the worker: the
/// registry would still hand out the handle, so every later enqueue would
/// land in a slot nobody drains — a permanent silent dead preview, the exact
/// failure this worker exists to prevent. The panic is caught, the request
/// restored, and backoff absorbs it.
#[tokio::test(start_paused = true)]
async fn a_panicking_build_leaves_the_worker_alive_and_retrying() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let attempts = std::sync::Arc::new(AtomicUsize::new(0));
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let a = attempts.clone();
    let mut done_tx = Some(done_tx);
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |req| {
        let n = a.fetch_add(1, Ordering::SeqCst) + 1;
        let tx = if n > 1 { done_tx.take() } else { None };
        async move {
            if n == 1 {
                panic!("build exploded before it could restore {:?}", req.trigger);
            }
            if let Some(tx) = tx {
                tx.send(()).ok();
            }
            AttemptOutcome::Completed
        }
    }));

    handle.enqueue(content_only("cursed.md"));
    done_rx
        .await
        .expect("the worker must survive the panic and retry the restored request");
    assert_eq!(attempts.load(Ordering::SeqCst), 2);

    // Still a functioning worker: it hears shutdown.
    handle.request_shutdown();
    worker.await.unwrap();
}

// ── Stage-lock try-admission (phase 1b) ─────────────────────────────────────

/// A lock-busy deferral retries on its own tick — the seal tail that holds
/// the stage lock releases it without poking the slot, so the retry cannot
/// be poke-driven.
#[tokio::test(start_paused = true)]
async fn a_lock_busy_deferral_retries_on_the_tick_without_a_poke() {
    crate::build::cache::tests::logged_count(log::Level::Info, "");
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let times = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    use AttemptOutcome::*;
    let attempt = scripted_attempts(&handle, vec![LockBusy, LockBusy, Completed], &times, done_tx);
    let worker = tokio::spawn(run_worker_loop(handle.clone(), attempt));

    handle.enqueue(content_only("a.md"));
    done_rx.await.expect("all scripted attempts should run");

    let t = times.lock().unwrap().clone();
    assert_eq!(t.len(), 3);
    assert_eq!(t[1] - t[0], LOCK_RETRY_TICK, "retry after one tick, unpoked");
    assert_eq!(t[2] - t[1], LOCK_RETRY_TICK, "lock-busy retries do not back off");
    assert!(
        crate::build::cache::tests::logged_count(log::Level::Info, "Stage-write lock wait ended after") >= 1,
        "the loop logs the end of the wait"
    );

    handle.request_shutdown();
    worker.await.unwrap();
}

/// A wait on the stage lock logs where it starts and where it ends, not on
/// every retry tick.
#[test]
fn a_lock_wait_logs_its_start_and_its_length_once() {
    use AttemptOutcome::*;
    let t0 = std::time::Instant::now();
    let mut wait = LockWait::default();
    let lines: Vec<String> = [LockBusy, LockBusy, LockBusy, Completed, Completed, LockBusy]
        .iter()
        .enumerate()
        .filter_map(|(i, o)| wait.note(*o, t0 + LOCK_RETRY_TICK * i as u32))
        .collect();
    assert_eq!(lines.len(), 3, "start, end, and the next wait's start: {lines:?}");
    assert!(lines[1].contains("1.5s"), "the end names the wait's length: {}", lines[1]);
}

// ── Overdue watchdog: diagnostics only (phase 1b) ───────────────────────────

/// The watchdog marks the handle degraded once the deadline passes, and ONLY
/// reports — the build it watches is never touched. Dropping it (the build
/// finished) clears the state.
#[tokio::test(start_paused = true)]
async fn the_watchdog_marks_overdue_builds_degraded_and_clears_on_finish() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let wd = OverdueWatchdog::arm(handle.clone(), "/tmp/slow-site", Duration::from_secs(5));

    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!handle.is_degraded(), "not degraded before the deadline");

    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(handle.is_degraded(), "degraded once the deadline passes");

    drop(wd); // the build finally finished
    assert!(!handle.is_degraded(), "finishing clears the degraded state");
}

/// A build finishing EXACTLY at the deadline must not leave a stale verdict:
/// the timer body has no await after its sleep, so once the sleep completes
/// `abort()` can no longer stop it — whichever side of the race the fired
/// timer lands on (before the drop: degraded set, then cleared; after: it
/// must see the disarm flag and stand down), the end state is not-degraded.
/// Without the disarm flag this pinned a real bug: a false "overdue" ERROR
/// for a finished build plus `degraded` stuck true forever on an idle folder.
#[tokio::test(start_paused = true)]
async fn a_finish_at_the_deadline_never_leaves_degraded_behind() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let wd = OverdueWatchdog::arm(handle.clone(), "/tmp/edge-site", Duration::from_secs(5));
    // Land exactly on the deadline: the timer is due NOW, scheduled or even
    // already run, when the build "finishes".
    tokio::time::sleep(Duration::from_secs(5)).await;
    drop(wd);
    // Let any already-fired timer body run to completion.
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(
        !handle.is_degraded(),
        "a finished build must never stay degraded, whichever side of the race the timer won"
    );
}

/// A build that finishes in time never degrades, even after its watchdog's
/// deadline would have elapsed — disarming must actually cancel the timer.
#[tokio::test(start_paused = true)]
async fn a_timely_finish_disarms_the_watchdog() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let wd = OverdueWatchdog::arm(handle.clone(), "/tmp/fast-site", Duration::from_secs(5));
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(wd);
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert!(!handle.is_degraded(), "a disarmed watchdog must never fire");
}

// ── Lifecycle ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn shutdown_wakes_an_idle_worker_and_it_exits() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    let worker = tokio::spawn(run_worker_loop(handle.clone(), |_req| async {
        AttemptOutcome::Completed
    }));
    // Let it reach the idle wait, then ask it to exit.
    tokio::time::sleep(Duration::from_millis(50)).await;
    handle.request_shutdown();
    tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("an idle worker must hear shutdown")
        .unwrap();
}

#[test]
fn deregister_only_removes_its_own_registration() {
    let folder = "/tmp/worker-registry-test";
    let first = register(folder);
    let second = register(folder); // replaces; asks `first` to shut down
    assert!(first.shutdown_requested(), "a replaced worker is asked to exit");
    deregister(folder, &first); // late deregistration of the replaced worker
    assert!(
        get(folder).is_some_and(|h| Arc::ptr_eq(&h, &second)),
        "the successor's registration must survive"
    );
    deregister(folder, &second);
    assert!(get(folder).is_none());
}

// ── The completion signal (phase 3) ─────────────────────────────────────────

/// A completed admission records when it finished and how long it ran — the
/// sweep's measured-from-finish pacing input. Failures record nothing: a
/// failing build's cadence is the backoff's business, and its duration must
/// not lengthen arrival pacing.
#[tokio::test]
async fn a_completed_admission_records_finish_time_and_duration() {
    let handle = std::sync::Arc::new(WorkerHandle::new());
    assert!(handle.last_completed().is_none(), "no signal before the first completion");

    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let done_tx = std::sync::Arc::new(Mutex::new(Some(done_tx)));
    let worker = tokio::spawn(run_worker_loop(handle.clone(), move |_req| {
        let done_tx = done_tx.clone();
        async move {
            // A real (if tiny) build duration, so the recorded duration
            // provably measures the attempt rather than the enqueue.
            tokio::time::sleep(Duration::from_millis(30)).await;
            if let Some(tx) = done_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            AttemptOutcome::Completed
        }
    }));

    let before = std::time::Instant::now();
    handle.enqueue(RebuildRequest::full());
    done_rx.await.expect("the attempt should run");
    // The record lands on the loop's next poll after the attempt returns.
    let mut recorded = None;
    for _ in 0..200 {
        recorded = handle.last_completed();
        if recorded.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let (finished, duration) = recorded.expect("a completed admission records its finish");
    assert!(finished >= before, "finish time postdates the enqueue");
    assert!(
        duration >= Duration::from_millis(30),
        "duration measures the attempt's span, not the enqueue"
    );

    handle.request_shutdown();
    worker.await.unwrap();
}

#[test]
fn merged_rename_pairs_chain_instead_of_piling_up() {
    let pairs = |r: &RebuildRequest| r.rename_pairs.clone();
    let p = |a: &str, b: &str| (a.to_string(), b.to_string());

    let chained = merge_requests(with_pairs(&[("a", "b")]), with_pairs(&[("b", "c")]));
    assert_eq!(pairs(&chained), vec![p("a", "c")]);

    let undone = merge_requests(with_pairs(&[("a", "b")]), with_pairs(&[("b", "a")]));
    assert!(pairs(&undone).is_empty());

    let repeated = merge_requests(with_pairs(&[("a", "b")]), with_pairs(&[("a", "b")]));
    assert_eq!(pairs(&repeated), vec![p("a", "b")]);

    let unrelated = merge_requests(with_pairs(&[("a", "b")]), with_pairs(&[("c", "d")]));
    assert_eq!(pairs(&unrelated), vec![p("a", "b"), p("c", "d")]);
}

/// A renamed picture, or a create that made nothing.
#[test]
fn a_change_of_no_file_asks_for_no_rebuild() {
    use crate::commands::Change;
    assert!(super::super::request_for(std::path::Path::new("/site"), Change::Moved(&[])).is_none());
    assert!(super::super::request_for(std::path::Path::new("/site"), Change::Created(&[])).is_none());
}

/// A page made outside moss and saved in the editor before the watcher's create
/// arrives. Telling it from a known page would clone the build's whole record
/// on every save, so the save asks for a gated content-only build like any
/// other; the gate builds it, since the record has no entry for the page, and
/// the render verdict renders in full for a page it has not seen.
#[test]
fn a_save_of_a_page_the_records_do_not_know_is_content_only_and_gets_past_the_gate() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("made-elsewhere.md");
    std::fs::write(&page, b"Text.\n").unwrap();
    let request = super::super::request_for(dir.path(), crate::commands::Change::Wrote(&page)).unwrap();
    assert_eq!(request.trigger, BuildTrigger::ContentOnly(vec![page.clone()]));
    assert_eq!(request.gate_paths, Some(vec![page.clone()]));
    let known = crate::types::content::SiteHashes::new();
    assert!(crate::build::watch::should_rebuild_for_paths(&dir.path().to_string_lossy(), &[page], Some(&known)));
}

/// What a save of each kind of file asks for: a page waits on the hash check,
/// any other watched file builds unconditionally, and moss's own output asks
/// for nothing, as the watcher's event for the same write would.
#[test]
fn a_save_asks_what_the_watchers_event_for_it_would() {
    let dir = tempfile::tempdir().unwrap();
    let ask = |name: &str| super::super::request_for(dir.path(), crate::commands::Change::Wrote(&dir.path().join(name)));
    assert!(ask("page.md").unwrap().gate_paths.is_some());
    let style = ask("style.css").unwrap();
    assert_eq!((style.trigger, style.gate_paths), (BuildTrigger::ContentOnly(vec![dir.path().join("style.css")]), None));
    assert!(ask(".moss/build.nosync/site/index.html").is_none());
}

/// A build that lost a page gives way to a queued change at most
/// `GIVE_WAY_LIMIT` times in a row, so a folder that never stops changing
/// still ships; a build that ships starts the count again. With nothing
/// queued, or no watcher at all (a one-shot build), a lost page ships.
#[test]
fn a_lost_page_queues_a_fresh_walk_a_bounded_number_of_times_in_a_row() {
    let folder = "/give-way-bound";
    assert!(!gives_way(folder, true), "no watcher: a one-shot build ships");
    let handle = register(folder);
    assert!(!gives_way(folder, false), "a build that read every page ships");
    assert!(!handle.slot_occupied(), "and queues nothing");
    for n in 0..GIVE_WAY_LIMIT {
        assert!(gives_way(folder, true), "give way {n}");
    }
    assert!(handle.take().is_some(), "each one that gave way queued a fresh walk");
    assert!(!gives_way(folder, true), "the next one ships");
    assert!(!handle.slot_occupied(), "and queues nothing");
    assert!(gives_way(folder, true), "and the count starts again");
    deregister(folder, &handle);
}
