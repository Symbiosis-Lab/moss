//! Regression guard: reopening the same folder must not kill its watcher.
//!
//! `open.rs`'s `build_with_preview_window` must replace the live folder's
//! session (cancel + reconstruct `FolderSession`, kill stale ffmpeg
//! children, drain every OTHER folder's watcher) through exactly one gated
//! helper — `replace_folder_session` — and must never itself arm a file
//! watcher: that decision belongs to `build_folder`
//! (`build_shell_tests.rs`'s
//! `build_folder_arms_the_watcher_through_should_arm_watcher_before_propagating_the_pipeline_result`
//! pins it there), ahead of its pipeline's `?`, so arming survives
//! a failed build and a joined singleflight build alike. Arming any earlier
//! — at open time, before the folder's own first `run_pipeline` call — can
//! admit a rebuild ahead of any baseline.
//!
//! Count-based, not line-position-based: every needle below is checked by exact
//! occurrence count across the whole file, so an unconditional call added
//! anywhere outside `replace_folder_session` — before the gate, after it, or
//! wedged between the two teardown blocks — trips a count mismatch
//! regardless of where it lands.
//!
//! Both `open.rs` (needs a live `AppHandle` to actually run) and
//! `build_folder`'s own regression are structural properties this repo
//! cannot drive behaviorally without a mock Tauri runtime it deliberately
//! does not build (`build_shell/watch/open_race_tests.rs`'s own documented
//! boundary) — this is the wiring half; `should_arm_watcher`'s tests in
//! `build_shell_tests.rs` cover the *decision* behaviorally against a real
//! `FolderSessionRegistry`.

use std::fs;
use std::path::PathBuf;

fn read_open_rs() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/system/utils/open.rs");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// `open.rs` must not construct a session, kill child processes, or drain
/// watchers anywhere outside `replace_folder_session`, and must never touch
/// `shutdown_senders` directly or call `shutdown::drain_watchers` with the
/// full-drain `None` (that would drain THIS folder's own watcher too,
/// re-opening the window `build_folder`'s arm-before-`?` closes) or
/// `start_file_watching` (arming must stay in `build_folder`, not move to
/// open time).
///
/// Ablate by moving the `replace_folder_session(...).await` call outside its
/// `if plan.replaces_folder_session()` guard (the `guard_idx < call_idx`
/// check below goes red), by duplicating the call so it fires more than once
/// (the exactly-one count below goes red), or by re-adding a
/// `start_file_watching(` call directly in `open.rs` (the zero-count
/// assertion for it goes red).
#[test]
fn open_replaces_folder_session_through_exactly_one_gated_helper_and_never_arms() {
    let open = read_open_rs();

    for needle in [
        ".open_requested(",
        "registry.kill_all()",
        "shutdown::drain_watchers(",
    ] {
        assert_eq!(
            open.matches(needle).count(),
            1,
            "{needle} must appear exactly once, inside fn replace_folder_session"
        );
    }
    assert_eq!(
        open.matches("shutdown_senders").count(),
        0,
        "open.rs must not touch the watcher map directly — go through \
         shutdown::drain_watchers"
    );
    assert_eq!(
        open.matches("shutdown::drain_watchers(state.inner(), None)").count(),
        0,
        "open.rs must drain OTHER folders' watchers only (Some(folder_path)), \
         never the full drain (None) — draining this folder's own watcher here \
         re-opens the window build_folder's arm-before-`?` closes"
    );
    assert_eq!(
        open.matches("watch::start_file_watching(").count(),
        0,
        "start_file_watching must stay in build_folder, not move to open time — \
         arming here can run a pipeline before the folder's first build has a \
         baseline"
    );
    assert_eq!(
        open.matches("replace_folder_session(app, folder_path, ticket)").count(),
        1,
        "replace_folder_session(app, folder_path, ticket) must be called exactly once — \
         a second call site would replace the session twice per open"
    );

    let fn_start = open
        .find("pub async fn build_with_preview_window")
        .expect("build_with_preview_window not found");
    let body = &open[fn_start..];
    let guard_idx = body
        .find("replaces_folder_session()")
        .expect("build_with_preview_window must gate the call on MountPlan::replaces_folder_session()");
    let call_idx = body
        .find("replace_folder_session(app, folder_path, ticket)")
        .expect("replace_folder_session(app, folder_path, ticket) call not found");
    assert!(guard_idx < call_idx, "the gate must precede the call");
}
