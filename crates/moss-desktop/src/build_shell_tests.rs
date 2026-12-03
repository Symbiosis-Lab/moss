//! Tests for the app-side build shell.
//!
//! One contract test for `port_in`'s key derivation — the port is stored by
//! `start_preview_server` under the canonicalized `.moss` dir and must be read
//! back under the same key, which is the part that can drift.
//!
//! It calls the real function: `resolve_preview_server_port` needs a live
//! `AppHandle`, which is a two-line wrapper over `port_in`, and a test that
//! hand-copies the logic it guards cannot catch the copies drifting apart.
//!
//! *When* the live port lookup happens is tested where it is decided:
//! `build_tests.rs`'s `every_completion_reports_the_port_that_came_up_during_the_build`
//! drives a real build whose server comes up mid-flight and asserts the emitted
//! `complete` carries it (the helper is `build::ports::port_of_this_build`).

use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;

use crate::build_shell::{port_in, run_with_admission_epoch, served_dir_in, should_arm_watcher};
use crate::system::folder_session::{FolderSession, FolderSessionRegistry};
use crate::types::runtime::{ServerHandle, ServerState};

/// A test directory with a non-hidden name, removed on drop.
fn create_test_dir() -> (std::path::PathBuf, impl Drop) {
    let test_dir = std::env::temp_dir().join(format!("moss_shell_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&test_dir).unwrap();

    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    (test_dir.clone(), Cleanup(test_dir))
}

/// Test: Verifies build_folder port lookup logic matches start_preview_server storage
///
/// This test simulates the exact key derivation used in both functions to ensure they match.
#[test]
fn test_build_folder_port_lookup_matches_server_storage() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_string_lossy().to_string();

    // The .moss dir is created by the build; use it as the dedup key
    let moss_dir = format!("{}/.moss", folder_path);
    std::fs::create_dir_all(&moss_dir).unwrap();

    // Simulate start_preview_server: stores port keyed by canonical .moss dir
    let server_key = std::fs::canonicalize(&moss_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap();

    let mut state = ServerState::default();
    let (tx, _rx) = tokio::sync::oneshot::channel::<()>();
    state.active_servers.insert(
        server_key.clone(),
        ServerHandle {
            port: 9000,
            shutdown_tx: Some(tx),
            site_dir: crate::build_shell::nothing_served().into_cell(),
            carrier: None,
        },
    );

    // The real lookup — not a hand-copy of it — finds what the server stored.
    assert_eq!(
        port_in(&state, &folder_path),
        Some(9000),
        "port_in must find the port stored by start_preview_server"
    );

    // And a folder nothing is serving gets no port rather than someone else's.
    let (other_dir, _cleanup2) = create_test_dir();
    std::fs::create_dir_all(other_dir.join(".moss")).unwrap();
    assert_eq!(port_in(&state, &other_dir.to_string_lossy()), None);
}

/// `served_dir_in` shares `port_in`'s key derivation — same canonicalized
/// `.moss` dir, same `ServerState` — so it must find the SAME entry's
/// `site_dir`, not just some port. This is what `resolve_url_for_file` and
/// `get_all_pages` rely on to read the live preview server's actual served
/// directory instead of recomputing a guess.
#[test]
fn served_dir_in_finds_the_live_dir_stored_by_start_preview_server() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_string_lossy().to_string();

    let moss_dir = format!("{}/.moss", folder_path);
    std::fs::create_dir_all(&moss_dir).unwrap();
    let server_key = std::fs::canonicalize(&moss_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap();

    let mut state = ServerState::default();
    let (tx, _rx) = tokio::sync::oneshot::channel::<()>();
    let served = std::path::PathBuf::from(format!("{}/.moss/build.nosync/staging", folder_path));
    state.active_servers.insert(
        server_key,
        ServerHandle {
            port: 9000,
            shutdown_tx: Some(tx),
            site_dir: moss_build::moss_paths::Served::of(
                &moss_build::moss_paths::MossPaths::new(std::path::Path::new(&folder_path)),
                served.clone(),
            )
            .into_cell(),
            carrier: None,
        },
    );

    assert_eq!(
        served_dir_in(&state, &folder_path),
        Some(served),
        "served_dir_in must find the live dir stored by start_preview_server"
    );

    // A folder nothing is serving gets no dir rather than someone else's.
    let (other_dir, _cleanup2) = create_test_dir();
    std::fs::create_dir_all(other_dir.join(".moss")).unwrap();
    assert_eq!(served_dir_in(&state, &other_dir.to_string_lossy()), None);
}

/// Pins `run_with_admission_epoch`'s whole reason to exist: `mint` must
/// complete before `run` starts, so nothing `run` does — including a
/// concurrent worker admission's own mint, simulated here by minting again
/// from inside `run` — can ever land on an epoch lower than ours. Against the
/// real global counter (`ship::next_promotion_epoch`), not a fake one, so
/// this is sensitive to the actual function under test.
///
/// Ablated (the function body scratch-edited to call `run` with a placeholder
/// before calling `mint`), the inner assertion fails because the "concurrent"
/// mint — genuinely earlier now — is smaller than the placeholder handed to
/// `run`; restored, it passes.
#[test]
fn admission_epoch_is_minted_before_run_starts() {
    let our_epoch = run_with_admission_epoch(
        crate::build::ship::next_promotion_epoch,
        |our_epoch| {
            let concurrent_epoch = crate::build::ship::next_promotion_epoch();
            assert!(
                concurrent_epoch > our_epoch,
                "a mint performed once `run` has started must land after ours \
                 ({our_epoch}); got {concurrent_epoch} — `mint` did not \
                 complete before `run` started"
            );
            our_epoch
        },
    );
    assert!(our_epoch > 0);
}

// ── should_arm_watcher ──────────────────────────────────────────────────
//
// `FolderSessionRegistry` is plain data (a `Mutex<HashMap<..>>` behind a few
// `pub` methods), so these drive `should_arm_watcher` against a real one.

/// The ordinary case: this folder's session is exactly what's registered.
/// Ablate by deleting the `should_arm_watcher` call from `build_folder`'s
/// guard (or hardcoding it to `false`) — this test itself stays green (it
/// calls the function directly), but the companion call-site test below
/// goes red, since it requires the arm to route through `should_arm_watcher(`.
#[test]
fn should_arm_watcher_true_for_the_live_current_folder() {
    let reg = FolderSessionRegistry::new();
    reg.insert(
        "/tmp/should-arm-live".to_string(),
        FolderSession::new(PathBuf::from("/tmp/should-arm-live")),
    );
    assert!(should_arm_watcher(&reg, "/tmp/should-arm-live"));
}

/// A folder switch drains the prior folder's registry entry
/// (`register_session_in_registry`'s `reg.drain()`, reproduced here without
/// its `AppHandle`-bound wrapper) before the new folder's session is
/// inserted — so a build that finishes for the OLD folder after the user
/// switched away must not arm a watcher for it.
#[test]
fn should_arm_watcher_false_for_a_folder_switched_away_from() {
    let reg = FolderSessionRegistry::new();
    reg.insert(
        "/tmp/should-arm-a".to_string(),
        FolderSession::new(PathBuf::from("/tmp/should-arm-a")),
    );
    let _ = reg.drain(); // what a folder switch does to the prior entry
    reg.insert(
        "/tmp/should-arm-b".to_string(),
        FolderSession::new(PathBuf::from("/tmp/should-arm-b")),
    );
    assert!(!should_arm_watcher(&reg, "/tmp/should-arm-a"));
}

/// The narrower "belt-and-suspenders" race the registry's own doc names: a
/// session whose token was cancelled but is still (somehow) the registered
/// entry. `.get().is_some()` alone would wrongly arm here — the cancel check
/// is load-bearing on top of presence.
#[test]
fn should_arm_watcher_false_for_a_cancelled_session() {
    let reg = FolderSessionRegistry::new();
    let session = FolderSession::new(PathBuf::from("/tmp/should-arm-cancelled"));
    session.cancel.cancel();
    reg.insert("/tmp/should-arm-cancelled".to_string(), session);
    assert!(!should_arm_watcher(&reg, "/tmp/should-arm-cancelled"));
}

/// The open build's picture batch draws encode cores from the session's gate,
/// which reads the cadence at every take. The cadence must be attached before
/// that build starts: the watcher attaches it only after the build returns,
/// and until then the batch may take every core instead of the window's
/// quarter. `build_folder` needs a live `AppHandle`, so this pins the call
/// site; the budget itself is tested in moss-build's `derived_work_tests`.
#[test]
fn build_folder_attaches_the_window_cadence_before_the_open_build() {
    let src = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/build_shell.rs"))
        .expect("read build_shell.rs");
    let body = &src[src.find("pub async fn build_folder").expect("build_folder not found")..];
    let attach = body
        .find("session.follow_cadence(crate::system::cadence::receiver_for(Some(&app)))")
        .expect("build_folder must attach the window's cadence to the open session");
    let build = body.find("run_with_admission_epoch(").expect("pipeline call not found");
    assert!(attach < build, "the cadence must be attached before the open build runs");
}

/// `build_folder` must arm the watcher by routing through `should_arm_watcher(`
/// — not a weaker or additional condition — after the pipeline call returns
/// but before `pipeline_result` is unwrapped with `?`, and nothing in that
/// gap may inspect the pipeline's `Result` or exit early.
///
/// This checks the call site in the source: `build_folder` is a
/// `#[tauri::command]` reachable only with a live `AppHandle`, which this
/// repo deliberately does not mock (`build_shell/watch/open_race_tests.rs`'s
/// own documented boundary), so the property "a failed build still arms"
/// cannot be driven behaviorally end-to-end. The gate's own substance
/// (`should_arm_watcher`'s logic) is tested behaviorally above; this test
/// pins that `build_folder` actually reaches it, unconditionally on the
/// pipeline's outcome.
///
/// A pure `pipeline_call < arm_call < unwrap_point` ordering check is NOT
/// enough: `if watch.unwrap_or(false) && pipeline_result.is_ok() &&
/// should_arm_watcher(...)` (or an early `if let Err(_) = &pipeline_result {
/// return ...; }` spliced in before the arm) keeps that order intact while
/// leaving a folder whose build failed unwatched. The per-line scan
/// below forbids both by construction.
///
/// Ablate any of: deleting the arm block outright; moving
/// `let result = pipeline_result?;` above the arm block; splicing
/// `pipeline_result.is_ok() &&` into the guard; or an early
/// `if pipeline_result.is_err() { return ...; }` before the arm — all four
/// go red.
#[test]
fn build_folder_arms_the_watcher_through_should_arm_watcher_before_propagating_the_pipeline_result() {
    let src = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/build_shell.rs"))
        .expect("read build_shell.rs");
    let fn_start = src
        .find("pub async fn build_folder")
        .expect("build_folder not found in build_shell.rs");
    let body = &src[fn_start..];

    let pipeline_call = body
        .find("run_with_admission_epoch(")
        .expect("pipeline call (run_with_admission_epoch) not found");
    let arm_gate = body
        .find("should_arm_watcher(")
        .expect("build_folder must gate the arm on should_arm_watcher(...)");
    let arm_call = body
        .find("watch::start_file_watching(")
        .expect("arm call (start_file_watching) not found");
    let unwrap_point = body
        .find("pipeline_result?")
        .expect("pipeline_result? not found — build_folder must defer the \
                 pipeline's `?` past the arm call");

    assert!(
        pipeline_call < arm_gate && arm_gate < arm_call && arm_call < unwrap_point,
        "should_arm_watcher must gate start_file_watching, reached after \
         run_with_admission_epoch returns but before pipeline_result is \
         unwrapped with `?`"
    );

    // The text between the pipeline call and the arm must not inspect the
    // Result or exit early — either would leave a failed (or superseded)
    // build unarmed while still passing the pure ordering check above.
    // Comments are stripped so a doc line mentioning either word can't trip
    // this (matches window_invariant_test.rs's own idiom).
    for (i, raw) in body[pipeline_call..arm_call].lines().enumerate() {
        let code = raw.split("//").next().unwrap_or("");
        assert!(
            !code.contains("pipeline_result") && !code.contains("return "),
            "line {} between the pipeline call and the arm mentions \
             pipeline_result or returns early — the arm must be reached \
             unconditionally on the Result itself, gated only on `watch` and \
             should_arm_watcher: {raw:?}",
            i + 1
        );
    }
}

