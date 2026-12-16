//! A test that cannot run on this machine says so here and returns.
//!
//! `cargo test` hides what a passing test prints through `eprintln!`, so the
//! line goes straight to stderr. nextest holds back a passing test's stderr
//! too, so when `MOSS_SKIPPED_LOG` names a file the line is also appended
//! there. The gate reads either and names every skip, so a check that never
//! ran cannot read as one that passed.
//!
//! Shared by `#[path]` with every test binary that can skip.

use std::io::Write;

/// Report that the calling test did not run, and why. The caller returns.
#[track_caller]
pub fn skipped(reason: &str) {
    let at = std::panic::Location::caller();
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("?");
    let line = format!("SKIPPED {test} ({}:{}): {reason}\n", at.file(), at.line());
    // A leading newline and one write: no other test's output lands inside it.
    let _ = std::io::stderr().write_all(format!("\n{line}").as_bytes());
    if let Some(log) = std::env::var_os("MOSS_SKIPPED_LOG") {
        append(log.as_ref(), &line);
    }
}

/// Panics when the line cannot be written: under nextest the log is the only
/// place a skip shows, so losing it would turn the skip into a pass.
#[track_caller]
pub fn append(log: &std::path::Path, line: &str) {
    // One append-mode write per line, so parallel test processes don't interleave.
    let file = std::fs::OpenOptions::new().create(true).append(true).open(log);
    if let Err(e) = file.and_then(|mut f| f.write_all(line.as_bytes())) {
        panic!("cannot write to MOSS_SKIPPED_LOG ({e}): {line}");
    }
}
