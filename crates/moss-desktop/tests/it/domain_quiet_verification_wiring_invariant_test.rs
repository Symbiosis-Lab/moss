//! Regression guard: a domain verdict needs evidence.
//!
//! Publishing a domain whose quick probe misses against an already-good
//! verdict must still verify quietly in the background — that is the whole
//! point of `connect::contradiction::spawn_quiet_verification`. The call has
//! no other effect a running test can observe cheaply (it spawns a detached
//! task against real Tauri state and a real network probe), so nothing in
//! the existing suite fails if the call is deleted — proven by ablation
//! during review, and the reason this file exists at all: `run_orchestrator`
//! needs a Tauri app and a live seta double to execute for real
//! (`folder_session_replace_wiring_invariant_test.rs`'s documented boundary
//! for the identical reason), so this is the wiring half, checked
//! structurally, in the style of that file.
//!
//! Count-based, not line-position-based, for the same reason that file gives:
//! an unconditional call added anywhere outside the `ReadyOnGoodVerdict` arm
//! — before `decide_fast_path` even runs, in `ReadyConfirmed`, or after the
//! `match` altogether — would still trip a bare occurrence-count check only
//! if it were a SECOND call; the arm-boundary check below is what catches a
//! call that moved to the wrong arm without being duplicated.
//!
//! Ablate by deleting the call inside the `ReadyOnGoodVerdict` arm (the
//! exactly-one count goes red), or by moving it into a different arm — e.g.
//! `RunFullOrchestration` — while keeping the count at one (the span check
//! goes red instead).

use std::fs;
use std::path::PathBuf;

fn read_orchestrator_rs() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/domain/orchestrator.rs");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn run_orchestrator_starts_quiet_verification_exactly_once_and_only_on_a_good_verdict_miss() {
    let src = read_orchestrator_rs();

    const CALL: &str = "connect::contradiction::spawn_quiet_verification(";
    assert_eq!(
        src.matches(CALL).count(),
        1,
        "{CALL} must be called exactly once — a second call site would start \
         a second background cycle for a publish that only ever needs one"
    );

    let fn_start = src
        .find("async fn run_orchestrator(")
        .expect("run_orchestrator not found");
    let body = &src[fn_start..];

    let call_idx = body
        .find(CALL)
        .expect("the call must be reachable from inside run_orchestrator");

    let ready_on_good_verdict_idx = body
        .find("FastPathOutcome::ReadyOnGoodVerdict =>")
        .expect("FastPathOutcome::ReadyOnGoodVerdict arm not found");
    let run_full_orchestration_idx = body
        .find("FastPathOutcome::RunFullOrchestration =>")
        .expect("FastPathOutcome::RunFullOrchestration arm not found");

    assert!(
        ready_on_good_verdict_idx < run_full_orchestration_idx,
        "test assumption broken: the arms are not in the order this test expects — \
         update the span check rather than deleting it"
    );
    assert!(
        call_idx > ready_on_good_verdict_idx && call_idx < run_full_orchestration_idx,
        "the call must sit inside the ReadyOnGoodVerdict arm, between it and the \
         next arm (RunFullOrchestration) — a publish must only verify quietly in \
         the background when the fast path found a good verdict but could not \
         confirm it live, never on every publish and never when there was no \
         verdict to protect in the first place"
    );
}
