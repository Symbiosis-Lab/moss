//! While nobody is looking, rebuilds wait (`system::cadence`'s module doc).
//!
//! Driven through the real chain: `trigger_rebuild_with_lock` enqueues, the
//! folder's worker loop runs the real `attempt_admitted_rebuild`, and the
//! cadence comes from a real `CadenceState` flipped by the same functions the
//! `set_watch_cadence` command and the viewer poll call. Real builds of a
//! one-page fixture; the host's `progress` closure counts them, once per
//! `run_pipeline` (see `open_race_tests::counting_host`).
//!
//! No test here needs to serialize against another's `poke_all()`: a stray
//! wake while hidden is exactly what the admission gate must absorb, and test
//! (a) pokes on purpose to prove it does.

use super::*;
use crate::system::cadence::{follow_viewers, window_visibility_changed, CadenceState};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub(super) struct Rig {
    _tmp: tempfile::TempDir,
    pub(super) folder: String,
    builds: Arc<AtomicUsize>,
    pub(super) host: Arc<RebuildHost>,
    pub(super) handle: Arc<worker::WorkerHandle>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.handle.request_shutdown();
        self.handle.poke();
    }
}

/// A fixture folder with its worker registered and running, reading `state`.
fn rig(state: &CadenceState) -> Rig {
    let (tmp, folder) = super::open_race_tests::fixture_folder();
    rig_in(state, tmp, folder)
}

/// [`rig`] on a folder the caller made, opened by the spelling `folder`.
pub(super) fn rig_in(state: &CadenceState, tmp: tempfile::TempDir, folder: String) -> Rig {
    let builds = Arc::new(AtomicUsize::new(0));
    let host = Arc::new(RebuildHost {
        folder: folder.clone(),
        app: None,
        live_port: None,
        progress: Arc::new({
            let builds = builds.clone();
            move || {
                builds.fetch_add(1, Ordering::SeqCst);
                crate::build::null_sink()
            }
        }),
        ports: Arc::new({
            let session = crate::system::folder_session::FolderSession::new(folder.clone().into());
            move || crate::events::host_ports(None, &session)
        }),
        cadence: state.receiver(),
    });
    let handle = worker::register(&folder);
    tokio::spawn({
        let host = host.clone();
        let handle = handle.clone();
        async move {
            worker::run_worker_loop(handle.clone(), move |req| {
                let host = host.clone();
                let handle = handle.clone();
                async move { attempt_admitted_rebuild(&host, None, req, &handle).await }
            })
            .await;
        }
    });
    Rig { _tmp: tmp, folder, builds, host, handle }
}

impl Rig {
    async fn save(&self) {
        trigger_rebuild_with_lock(&self.host, None, &[], BuildTrigger::Full, crate::build::BuildReason::Watch).await;
    }

    pub(super) fn builds(&self) -> usize {
        self.builds.load(Ordering::SeqCst)
    }

    /// Wait until the worker has drained everything and stopped building,
    /// then a little longer, so a build that should NOT happen has its chance.
    pub(super) async fn quiesce(&self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while self.handle.is_building() && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    /// Build the fixture once while Live and wait out the follow-up a first
    /// build enqueues for itself, so every later save costs exactly one
    /// build. Returns the builds so far.
    pub(super) async fn warm(&self) -> usize {
        self.save().await;
        self.wait_for_builds(1).await;
        let mut seen = self.builds();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.quiesce().await;
            if self.builds() == seen && !self.handle.slot_occupied() {
                return seen;
            }
            seen = self.builds();
        }
    }

    pub(super) async fn wait_for_site(&self) {
        let paths = moss_build::moss_paths::MossPaths::new(std::path::Path::new(&self.folder));
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !paths.has_servable_generation() {
            assert!(std::time::Instant::now() < deadline, "the build never promoted a site");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub(super) async fn wait_for_builds(&self, n: usize) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while self.builds() < n {
            assert!(std::time::Instant::now() < deadline, "expected {n} build(s), saw {}", self.builds());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.quiesce().await;
    }
}

/// (a) Saves while hidden build nothing, even when something wakes the
/// worker; showing the window builds them all, once.
#[tokio::test(flavor = "multi_thread")]
async fn hidden_saves_build_nothing_until_the_window_shows_then_build_once() {
    let state = CadenceState::new();
    let rig = rig(&state);
    let base = rig.warm().await;
    // A folder with nothing to show builds even while hidden.
    rig.wait_for_site().await;
    window_visibility_changed(&state, false);

    for _ in 0..5 {
        rig.save().await;
    }
    // A stray wake (a stored permit, a backoff retry, the publish thaw)
    // must not leak a build either.
    rig.handle.poke();
    rig.quiesce().await;
    assert_eq!(rig.builds(), base, "no rebuild may run while nobody is looking");
    assert!(rig.handle.slot_occupied(), "the hidden saves must be parked, not dropped");

    window_visibility_changed(&state, true);
    rig.wait_for_builds(base + 1).await;
    assert_eq!(rig.builds(), base + 1, "the flip to Live must run exactly one rebuild of everything parked");
    assert!(!rig.handle.slot_occupied());
}

/// (b) A browser loading a preview page counts as looking: a hidden app with
/// one behaves as Live. A plain page load, as an "Open in browser" tab makes
/// it, through the real preview server and the real viewer subscription.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_load_makes_a_hidden_app_rebuild_as_if_visible() {
    // Viewer activity is process-global: another HTTP fixture can wake this
    // hidden host before its own page load. Keep the real server chain in a
    // single-test child instead of weakening its pre-navigation assertion.
    let test_name = std::thread::current().name().expect("libtest names its test thread").to_owned();
    let args: Vec<String> = std::env::args().collect();
    let isolated = args.windows(2).any(|pair| pair[0] == "--exact" && pair[1] == test_name);
    if !isolated {
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args(["--exact", &test_name, "--test-threads=1"])
            .output()
            .expect("run isolated viewer fixture");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "isolated viewer fixture failed:\n{stdout}\n{stderr}");
        assert!(stdout.contains("running 1 test") && stdout.contains("test result: ok. 1 passed; 0 failed"),
            "isolated viewer fixture must execute exactly one test:\n{stdout}\n{stderr}");
        return;
    }

    let state = Arc::new(CadenceState::new());
    let rig = rig(&state);
    let base = rig.warm().await;
    // A folder with nothing to show builds even while hidden.
    rig.wait_for_site().await;
    window_visibility_changed(&state, false);
    tokio::spawn({
        let state = state.clone();
        async move { follow_viewers(&state).await }
    });
    rig.save().await;
    rig.quiesce().await;
    assert_eq!(rig.builds(), base);

    let moss_dir = std::path::Path::new(&rig.folder).join(".moss");
    let site_dir = moss_build::ops::serve::serve_dir_for_site_path(moss_dir.to_str().unwrap());
    let cell = site_dir.into_cell();
    let (port, _, _shutdown_tx) =
        moss_build::ops::serve::start_server(moss_build::ops::serve::ServeConfig::new(cell, 63710))
            .await
            .expect("preview server should start");
    tokio::task::spawn_blocking(move || {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
        write!(stream, "GET / HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nSec-Fetch-Dest: document\r\n\r\n").unwrap();
        let _ = stream.read_to_end(&mut Vec::new());
    })
    .await
    .unwrap();

    rig.wait_for_builds(base + 1).await;
    assert_eq!(rig.builds(), base + 1, "the parked save must build once a browser loads a page");
    assert_eq!(state.current(), moss_build::ops::watch::cadence::Cadence::Live);

    // And while it watches, a save builds straight away.
    rig.save().await;
    rig.wait_for_builds(base + 2).await;
    assert_eq!(rig.builds(), base + 2);
}

/// (c) A reader of a sealed generation while hidden (publish, save/restore
/// a version) builds the parked saves itself, immediately — the worker will
/// not, inside the publish freeze, and the rebuild flags do not show them.
#[tokio::test(flavor = "multi_thread")]
async fn the_quiet_wait_while_hidden_builds_the_parked_saves_now() {
    let state = CadenceState::new();
    let rig = rig(&state);
    let base = rig.warm().await;
    // A folder with nothing to show builds even while hidden.
    rig.wait_for_site().await;
    window_visibility_changed(&state, false);
    rig.save().await;
    rig.quiesce().await;
    assert_eq!(rig.builds(), base);

    crate::deploy::wait_for_rebuild_quiet(&rig.host, &crate::deploy::progress::silent())
        .await
        .expect("the parked save builds");
    assert_eq!(rig.builds(), base + 1, "the quiet-wait must build the parked save before anything reads the generation");
    assert!(!rig.handle.slot_occupied(), "nothing left for the flip to Live to rebuild");
}

/// (d) A folder with no site to show yet builds while hidden; once it has
/// one, hidden saves wait for the window again.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_no_site_yet_builds_while_hidden_then_waits() {
    let state = CadenceState::new();
    let rig = rig(&state);
    let paths = moss_build::moss_paths::MossPaths::new(std::path::Path::new(&rig.folder));
    assert!(!paths.has_servable_generation(), "precondition: never built");
    window_visibility_changed(&state, false);

    rig.save().await;
    rig.wait_for_builds(1).await;
    rig.wait_for_site().await;
    rig.quiesce().await;
    let base = rig.builds();

    rig.save().await;
    rig.quiesce().await;
    assert_eq!(rig.builds(), base, "with a site to show, a hidden save waits for the window");
    assert!(rig.handle.slot_occupied());
}
