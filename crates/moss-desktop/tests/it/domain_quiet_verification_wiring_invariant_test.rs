//! Regression guard: a domain verdict needs evidence.
//!
//! `connect::contradiction::spawn_quiet_verification` reads the DNS in the
//! background and is the only writer of a good verdict for a site another host
//! serves. Starting it has no effect a running test can observe cheaply: it
//! spawns a detached task against real Tauri state and a real network probe. So
//! the cycle is tested beside its code, and this file checks the wiring in the
//! source.
//!
//! Two places start it, and each must:
//!
//! * the `ReadyOnGoodVerdict` arm, when a publish has a good verdict that the
//!   quick probe couldn't confirm;
//! * the end of `poll_and_notify`, when a page on another host answered. Without
//!   it every publish there would run the whole way until the panel is opened.
//!
//! Ablate by deleting either call, or by moving one into another arm.

use std::fs;
use std::path::PathBuf;

const CALL: &str = "connect::contradiction::spawn_quiet_verification(";

/// The orchestrator's source from `start` up to the next `end`.
fn between(start: &str, end: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/domain/orchestrator.rs");
    let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let from = src.find(start).unwrap_or_else(|| panic!("{start:?} not found"));
    let rest = &src[from..];
    let to = rest.find(end).unwrap_or_else(|| panic!("{end:?} not found after {start:?}"));
    rest[..to].to_string()
}

#[test]
fn a_publish_verifies_quietly_for_an_unconfirmed_good_verdict_and_for_another_host_that_answered() {
    let arm = between("FastPathOutcome::ReadyOnGoodVerdict =>", "FastPathOutcome::RunFullOrchestration =>");
    assert_eq!(arm.matches(CALL).count(), 1, "a good verdict the quick probe missed must be checked");

    let answered = between("async fn poll_and_notify(", "// Polling timed out");
    let guarded = answered
        .split("if let Some(dns_target) = verify {")
        .nth(1)
        .expect("only another host hands its records to the poll");
    assert_eq!(guarded.matches(CALL).count(), 1, "another host that answered must have its DNS read");

    let whole = between("async fn run_orchestrator(", "#[cfg(test)]");
    assert_eq!(whole.matches(CALL).count(), 2, "nothing else may start a cycle");
}
