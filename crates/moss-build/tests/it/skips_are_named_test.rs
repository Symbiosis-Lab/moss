//! A test that cannot run here calls `skipped::skipped`, which the gate reads
//! and names. A test that prints "skipping" and returns instead is counted as
//! passed, and nobody sees the check never ran. The scan catches the printed
//! "skip" (after any leading spaces or brackets); a bare early return it cannot
//! tell from an ordinary one.

use std::fs;
use std::path::{Path, PathBuf};

use crate::rust_scan::{cfg_test_lines, walk_rust_files};
use crate::scanned_roots_nonempty::scanned_roots_nonempty;

const SOURCE_ROOTS: &[&str] = &[
    "src",
    "tests",
    "../moss-cli/src",
    "../moss-cli/tests",
    "../moss-core/src",
    "../moss-core/tests",
    "../moss-desktop/src",
    "../moss-desktop/tests",
];

#[test]
fn a_test_that_cannot_run_names_its_skip() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let print_skip = regex::Regex::new(r#"\be?print(ln)?!\(\s*(&?format!\(\s*)?"[\s\[\(\-:*]*(?i:skip)"#).unwrap();
    let mut scanned = 0;
    let mut found = Vec::new();
    for root in SOURCE_ROOTS {
        walk_rust_files(&crate_root.join(root), &mut |path: &Path| {
            let rel = path.strip_prefix(&crate_root).unwrap_or(path).to_string_lossy().replace('\\', "/");
            if rel.ends_with("/skipped.rs") {
                return;
            }
            scanned += 1;
            let text = fs::read_to_string(path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let test_file = rel.contains("/tests/") || rel.starts_with("tests/") || rel.ends_with("tests.rs");
            let in_test = cfg_test_lines(&lines);
            for m in print_skip.find_iter(&text) {
                let line = text[..m.start()].matches('\n').count();
                if test_file || in_test[line] {
                    found.push(format!("{rel}:{}: {}", line + 1, lines[line].trim()));
                }
            }
        });
    }
    scanned_roots_nonempty(&crate_root, SOURCE_ROOTS, scanned);
    assert!(
        found.is_empty(),
        "call skipped::skipped(\"<reason>\") and return, so the gate names the skip:\n{}",
        found.join("\n")
    );
}

#[test]
#[should_panic(expected = "cannot write to MOSS_SKIPPED_LOG")]
fn a_skip_the_log_cannot_take_fails_the_test() {
    let dir = tempfile::tempdir().unwrap();
    // A directory cannot be opened for appending.
    crate::skipped::append(dir.path(), "SKIPPED example\n");
}
