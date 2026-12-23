//! Sync test: no raw file read of a **vault input** may bypass
//! `build::cloud_readiness`.
//!
//! ## Why this exists
//!
//! `output_write_invariant_test` covers the write side of the same rule. The
//! write side is about `O_TRUNC` needing materialization; the read side is
//! about two things at once:
//!
//! 1. **`EDEADLK`.** Under the process-wide dataless fail-fast policy
//!    (`platform::macos::iopolicy`), any read of a cloud-evicted file returns
//!    `Resource deadlock avoided (os error 11)` instead of blocking. Publish
//!    died on an evicted `.moss/identity/secret-key` this way.
//! 2. **"Unreadable is not absent."** Pre-Sonoma macOS evicts by *replacing*
//!    the file with a hidden `.name.icloud` sibling, so an evicted input
//!    answers `path.exists() == false` and `ErrorKind::NotFound`. Every
//!    `if !path.exists() { treat as fresh }` in front of a read-modify-write is
//!    therefore an erase: it rewrites the file from nothing.
//!
//! The primitive is `build::cloud_readiness`:
//!
//! - `read_input_if_present` — the absent-vs-offline verdict. `Ok(None)` means
//!   genuinely gone; `Err` means present-but-unreadable, and a caller that
//!   writes the file back must stop rather than write from empty.
//! - `read_to_string_with_materialize_wait` / `read_with_materialize_wait` —
//!   ask the provider for the bytes and wait a bounded deadline.
//! - `materialize_input` — for a caller that must hold its own handle.
//! - `read_optional_build_input` / `read_page_source` — the build's own shapes.
//!
//! ## The marker convention
//!
//! Raw reads are not banned. Most reads under the scanned roots are of files
//! that cannot be evicted — the app-support directory, the log directory, the
//! regenerable `.moss/build.nosync/` tree (under `.moss/build.nosync/`, dataless IS
//! absent). Each must carry an `// allow:raw_read <reason>` marker on the same
//! or one of the two preceding lines, and the reason must say *why the path is
//! not a vault input*.
//!
//! ## Scope
//!
//! `src/build/` is deliberately NOT scanned. Reads there already answer to
//! `outcome::io_stop` and the `BuildStopped` type, which is a stronger
//! discipline than a marker (it makes "would waiting help?" unforgeable), and
//! adding this scanner over ~40 modules would be marker noise, not review
//! signal. The roots below are the ones that read vault inputs from *outside*
//! the build — identity, publish, domain setup, newsletter, `.moss` plumbing.
//!
//! ## What this test does NOT catch
//!
//! - A third-party API that takes a path and opens it itself (`toml::from_str`
//!   is fine, a hypothetical `toml::from_path` would not be). Same blind spot
//!   the write-side scanner documents; PR review is the backstop.
//! - An aliased import (`use std::fs::read_to_string;` then a bare call). The
//!   patterns want the `fs::` qualifier, which is the form the tree uses.
//! - Reads through a helper that itself does a raw read — the helper is where
//!   the marker lands, which is the point.

use std::fs;
use std::path::{Path, PathBuf};

use crate::scanned_roots_nonempty as support;
use support::scanned_roots_nonempty;

/// What gets scanned: the modules that read vault inputs outside the build.
/// moss-build scans its own `deploy`, `vault` and `identity` modules
/// (crates/moss-build/tests/it/read_input_invariant_test.rs).
const SOURCE_ROOTS: &[&str] = &[
    "src/identity",
    "src/domain",
    "src/deploy",
    "src/deploy.rs",
    "src/infra",
];

/// Files exempt from the scan. `cloud_readiness.rs` IS the primitive — it is
/// under `src/build/` and so out of scope anyway, listed here so a future root
/// widening cannot accidentally require the primitive to call itself.
const EXEMPT_FILES: &[&str] = &["cloud_readiness.rs"];

/// Call patterns that open a path for reading.
const READ_CALL_PATTERNS: &[&str] = &[
    "fs::read_to_string(",
    "fs::read(",
    "File::open(",
];

const MARKER: &str = "allow:raw_read";

fn is_call_site_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("*") {
        return false;
    }
    READ_CALL_PATTERNS.iter().any(|p| line.contains(p))
}

/// Line numbers (0-indexed) that sit inside a `#[cfg(test)]` item.
///
/// Same shape as the write-side scanner, including the brace-less
/// `#[cfg(test)] mod tests;` case (the sibling-file form this repo uses): an
/// item that opens no block ends at its `;`, and a scan that waits for a
/// closing brace would run to EOF and blind itself to the rest of the module.
fn cfg_test_lines(lines: &[&str]) -> Vec<bool> {
    let mut skipped = vec![false; lines.len()];
    let mut idx = 0;
    while idx < lines.len() {
        if !lines[idx].contains("#[cfg(test)]") {
            idx += 1;
            continue;
        }
        let mut depth = 0usize;
        let mut opened = false;
        let mut j = idx;
        while j < lines.len() {
            skipped[j] = true;
            let mut ended = false;
            for ch in lines[j].chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        opened = true;
                    }
                    '}' => depth = depth.saturating_sub(1),
                    ';' if !opened => ended = true,
                    _ => {}
                }
            }
            if ended || (opened && depth == 0) {
                break;
            }
            j += 1;
        }
        idx = j + 1;
    }
    skipped
}

/// Every unmarked raw-read call site under a root, as
/// `(path, 1-indexed line, source)`.
fn scan(root: &Path) -> Vec<(PathBuf, usize, String)> {
    let mut violations = Vec::new();
    walk_rust_files(root, &mut |path| {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // `*_tests.rs` sibling files hold ONLY test code — a scanner walking
        // Rust source for a production invariant must skip them.
        if name.ends_with("_tests.rs") || EXEMPT_FILES.contains(&name) {
            return;
        }
        let Ok(content) = fs::read_to_string(path) else {
            return;
        };
        let lines: Vec<&str> = content.lines().collect();
        let in_test = cfg_test_lines(&lines);
        for (idx, line) in lines.iter().enumerate() {
            if in_test[idx] || !is_call_site_line(line) {
                continue;
            }
            let marked = line.contains(MARKER)
                || (idx > 0 && lines[idx - 1].contains(MARKER))
                || (idx > 1 && lines[idx - 2].contains(MARKER));
            if !marked {
                violations.push((path.to_path_buf(), idx + 1, line.trim().to_string()));
            }
        }
    });
    violations
}

#[test]
fn raw_reads_outside_the_build_carry_allow_marker() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut violations = Vec::new();
    let mut scanned = 0usize;
    for rel in SOURCE_ROOTS {
        let root = crate_root.join(rel);
        assert!(root.exists(), "{} not found — did it move?", root.display());
        walk_rust_files(&root, &mut |_| scanned += 1);
        violations.extend(scan(&root));
    }
    scanned_roots_nonempty(&crate_root, SOURCE_ROOTS, scanned);
    if violations.is_empty() {
        return;
    }

    let mut msg = String::from(
        "Found raw file read(s) without an `// allow:raw_read <reason>` marker.\n\n\
         A file inside the user's vault can be cloud-evicted. Under moss's dataless\n\
         fail-fast policy a raw read of one returns EDEADLK, and on pre-Sonoma macOS it\n\
         reports NotFound instead — so `if !path.exists() { start fresh }` in front of a\n\
         read-modify-write silently ERASES the file.\n\n\
         Recovery:\n  \
         1. If the path is a vault input: use `crate::build::cloud_readiness`.\n     \
            `read_input_if_present` when you need absent-vs-offline apart (any caller\n     \
            that writes the file back needs this), `read_to_string_with_materialize_wait`\n     \
            when you just need the bytes, `materialize_input` when you must hold your\n     \
            own handle.\n  \
         2. If it is NOT a vault input — the app-support dir, the log dir, the\n     \
            regenerable `.moss/build.nosync/` tree, a temp file — add a same-line or\n     \
            preceding-line `// allow:raw_read <reason>` saying which.\n\n\
         Violations:\n",
    );
    for (path, line_num, line) in &violations {
        let rel = path.strip_prefix(&crate_root).unwrap_or(path).display();
        msg.push_str(&format!("  - {}:{}: {}\n", rel, line_num, line));
    }
    panic!("{}", msg);
}

/// Two-injection falsifier ("staged enforcement"): the scanner must
/// go red on a NEW unmarked read, and must not be satisfiable by a marker that
/// is merely somewhere in the file.
#[test]
fn scanner_catches_an_unmarked_read_and_accepts_a_marked_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    fs::write(
        root.join("unmarked.rs"),
        "fn f(p: &Path) {\n    let s = std::fs::read_to_string(p).unwrap();\n}\n",
    )
    .unwrap();
    let hits = scan(root);
    assert_eq!(hits.len(), 1, "unmarked read must be reported: {hits:?}");
    assert_eq!(hits[0].1, 2, "line number must point at the call");

    fs::write(
        root.join("unmarked.rs"),
        "fn f(p: &Path) {\n    // allow:raw_read app-support dir, never synced\n    let s = std::fs::read_to_string(p).unwrap();\n}\n",
    )
    .unwrap();
    assert!(scan(root).is_empty(), "a preceding-line marker must satisfy the scanner");

    // A marker far away in the file must NOT launder a later read.
    fs::write(
        root.join("unmarked.rs"),
        "// allow:raw_read not this one\nfn a() {}\nfn b() {}\nfn c() {}\nfn f(p: &Path) {\n    let s = std::fs::read_to_string(p).unwrap();\n}\n",
    )
    .unwrap();
    assert_eq!(scan(root).len(), 1, "a distant marker must not count");
    fs::remove_file(root.join("unmarked.rs")).unwrap();

    // Test code is exempt, and a `*_tests.rs` sibling is skipped wholesale.
    fs::write(
        root.join("with_tests.rs"),
        "fn prod() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let s = std::fs::read_to_string(\"x\").unwrap();\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("thing_tests.rs"),
        "fn t() { let s = std::fs::read_to_string(\"x\").unwrap(); }\n",
    )
    .unwrap();
    assert!(scan(root).is_empty(), "test code must be exempt");

    // ...but production code AFTER a cfg(test) block must still be scanned.
    fs::write(
        root.join("post_test_block.rs"),
        "#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn prod(p: &Path) {\n    let s = std::fs::read_to_string(p).unwrap();\n}\n",
    )
    .unwrap();
    assert_eq!(
        scan(root).len(),
        1,
        "the cfg(test) skip must end at the closing brace, not run to EOF"
    );
    fs::remove_file(root.join("post_test_block.rs")).unwrap();

    // The sibling-file form opens no block at all.
    fs::write(
        root.join("brace_less.rs"),
        "#[cfg(test)]\n#[path = \"x_tests.rs\"]\nmod tests;\nfn prod(p: &Path) {\n    let s = std::fs::read_to_string(p).unwrap();\n}\n",
    )
    .unwrap();
    assert_eq!(
        scan(root).len(),
        1,
        "a brace-less `mod tests;` must end at its semicolon, not run to EOF"
    );
    fs::remove_file(root.join("brace_less.rs")).unwrap();

    // `File::open` is the same read wearing a different name.
    fs::write(
        root.join("opened.rs"),
        "fn f(p: &Path) {\n    let f = std::fs::File::open(p).unwrap();\n}\n",
    )
    .unwrap();
    assert_eq!(scan(root).len(), 1, "a File::open must be caught");
}

/// Walks a directory, or visits a single `.rs` file — `SOURCE_ROOTS` holds both.
fn walk_rust_files(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    if dir.is_file() {
        visit(dir);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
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
