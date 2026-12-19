//! Sync test: every `fs::hard_link` invocation must carry a `// allow:hard_link <reason>` marker.
//!
//! ## Why this exists
//!
//! APFS hardlinks interact badly with iCloud Drive's "optimize storage"
//! eviction: iCloud zeroing a shared-inode blob zeroes every hardlinked output,
//! leaving video and image covers as zero-byte stubs. The "disk-sharing
//! benefit" of hardlinks is not worth it — APFS `fs::copy` already gives it
//! (it calls `fclonefileat`). Files that
//! land in a user-visible output path (`.moss/build.nosync/site/`,
//! `.moss/build.nosync/staging/`, and anything the CAS hardlinks INTO) must
//! NEVER be created via `fs::hard_link`. Use `fs::copy` — on APFS the
//! kernel turns it into a COW reflink (`fclonefileat(2)`); on other
//! filesystems it pays for the byte copy as the cost of cloud-eviction
//! safety.
//!
//! ## The marker convention
//!
//! `fs::hard_link` is not banned outright — test scaffolds legitimately
//! synthesize the shared-inode state to exercise recovery paths.
//! Every legitimate call MUST be paired with a `// allow:hard_link <reason>`
//! comment on the same line OR the immediately preceding line. The reason
//! must explain why this is not a production path that lands in output.
//!
//! A new `fs::hard_link` without an `allow:hard_link` marker fails this
//! test loudly with the recovery flow (switch to `fs::copy`, or add the
//! marker if the call is genuinely test-only).
//!
//! ## What this test does NOT catch
//!
//! - Indirect hardlinks via `std::os::unix::fs::link` (the lower-level FFI
//!   wrapper). If a future refactor reaches for that, extend the scanner.
//! - `nix::unistd::linkat` or other crate-level wrappers.
//! - Process-level `ln(1)` invocations via `std::process::Command`.
//!
//! These are low-probability future regressions. The scanner targets the
//! identifiers the rust stdlib exposes, which is what moss actually uses.

use std::fs;
use std::path::PathBuf;

use crate::scanned_roots_nonempty as support;
use support::scanned_roots_nonempty;

/// Roots to scan. Tests live alongside source, so this covers test scaffolds too.
/// moss-build's tests run the other half of this lint.
const SOURCE_ROOTS: &[&str] = &["src", "tests"];

/// Pattern matched at the call site. Both fully-qualified and `use`-imported
/// forms are covered; the function-name boundary (`(`) prevents matching
/// substrings inside identifiers.
const HARDLINK_CALL_PATTERNS: &[&str] = &[
    "fs::hard_link(",
    "hard_link(",
];

/// Substrings whose presence on a line indicates a hit that is NOT a function
/// call (doc comment mention, identifier with the substring, etc.). Pre-
/// filtered before the marker check.
fn is_call_site_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    // Skip line comments — they're prose, not invocations.
    if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("*") {
        return false;
    }
    // Must contain at least one of the call patterns.
    HARDLINK_CALL_PATTERNS.iter().any(|p| line.contains(p))
}

fn has_allow_marker(this_line: &str, prev_line: Option<&str>) -> bool {
    let marker = "allow:hard_link";
    this_line.contains(marker) || prev_line.map_or(false, |p| p.contains(marker))
}

#[test]
fn hard_link_calls_carry_allow_marker() {
    // Resolve to the crate root (where Cargo.toml lives), then walk SOURCE_ROOTS.
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    let mut violations: Vec<(PathBuf, usize, String)> = Vec::new();
    let mut scanned = 0usize;

    for root in SOURCE_ROOTS {
        let root_path = crate_root.join(root);
        assert!(root_path.exists(), "{} not found — did it move?", root_path.display());
        walk_rust_files(&root_path, &mut |_| scanned += 1);
        walk_rust_files(&root_path, &mut |path| {
            // Don't scan this test file itself — it intentionally contains
            // the call patterns inside string constants for the scanner.
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map_or(false, |n| n == "hardlink_invariant_test.rs")
            {
                return;
            }

            let content = match fs::read_to_string(path) {
                Ok(c) => c,
                Err(_) => return,
            };
            let lines: Vec<&str> = content.lines().collect();
            for (idx, line) in lines.iter().enumerate() {
                if !is_call_site_line(line) {
                    continue;
                }
                let prev = if idx > 0 { Some(lines[idx - 1]) } else { None };
                if !has_allow_marker(line, prev) {
                    violations.push((
                        path.to_path_buf(),
                        idx + 1, // 1-indexed
                        line.trim().to_string(),
                    ));
                }
            }
        });
    }

    scanned_roots_nonempty(&crate_root, SOURCE_ROOTS, scanned);

    if !violations.is_empty() {
        let mut msg = String::from(
            "Found `fs::hard_link` call(s) without an `// allow:hard_link <reason>` marker.\n\n\
             moss must NOT create hardlinks at user-visible output paths — iCloud Drive's\n\
             \"optimize storage\" eviction zeros files via their shared inode, leaving 0-byte\n\
             stubs that subsequent builds skip.\n\n\
             Recovery:\n  \
             1. If the call is in PRODUCTION code: replace with `fs::copy` (on APFS this is\n     \
                COW via `fclonefileat(2)`; on other filesystems it accepts the byte copy\n     \
                as the cost of cloud-eviction safety). See `cache::ObjectStore::link_to` for\n     \
                the canonical pattern.\n  \
             2. If the call is in TEST code synthesizing the pre-fix state: add a same-line\n     \
                or preceding-line marker `// allow:hard_link <reason>` explaining why the\n     \
                hardlink is not a production output path.\n\nViolations:\n",
        );
        for (path, line_num, line) in &violations {
            let rel = path
                .strip_prefix(&crate_root)
                .unwrap_or(path)
                .display();
            msg.push_str(&format!("  - {}:{}: {}\n", rel, line_num, line));
        }
        panic!("{}", msg);
    }
}

fn walk_rust_files(dir: &std::path::Path, visit: &mut dyn FnMut(&std::path::Path)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // Skip target/, build artifacts, etc.
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "target" || name.starts_with('.') {
                continue;
            }
            walk_rust_files(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            visit(&path);
        }
    }
}
