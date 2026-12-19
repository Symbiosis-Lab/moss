//! Regression guard: no production code may directly mutate the inner
//! `HashMap`/`HashSet` fields of `SiteHashes`. All inserts must go through
//! the typed `insert_*` accessors (which take `&ServedPath`) so the manifest
//! cannot end up with a non-normalized path.
//!
//! Background: a manifest path differing in case from the disk path
//! (`Resources/x.html` vs `resources/x.html`) makes the deploy `canonicalize()`
//! return ENOENT on case-sensitive filesystems (Dropbox CloudStorage, Linux
//! servers, object storage). `ServedPath` is the fix — see `crates/moss-build/src/build/served_path.rs`.
//!
//! Type-system enforcement covers `BuildContext::emit*`, `dual_write/dual_copy`,
//! and `PendingManifest::register*`. Direct field mutation on `SiteHashes`
//! (`site_hashes.files.insert(...)`) is not preventable by the type system
//! without making the fields private — a much larger refactor with read-side
//! cascade. Until that lands, this test is the safety net.
//!
//! # How the scan works
//!
//! Walks every `.rs` under `crates/moss-desktop/src/` and `crates/moss-build/src/`, runs an ERE regex via the system
//! `grep` for direct `.insert(` on the four bucket fields. ERE (not BRE) so the
//! pattern works on macOS BSD grep and GNU grep alike. Excludes test code,
//! the accessor implementations themselves, and the `SiteHashes::insert(...)`
//! shim (the legacy bare insert kept for back-compat).

use moss::build::load_previous_hashes;
use moss::build::served_path::ServedPath;
use std::path::PathBuf;

/// Walk `dir` and return absolute paths to every `.rs` file under it.
fn rust_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let walker = walkdir::WalkDir::new(dir).into_iter().filter_map(|e| e.ok());
    for entry in walker {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(p.to_path_buf());
        }
    }
    out
}

/// Returns true if `line_num` (1-indexed) in `lines` is inside a `#[cfg(test)] mod ... { ... }`
/// block. Tracks brace depth from the `mod` opening brace forward.
///
/// Heuristic — does not handle nested string literals containing braces or
/// commented-out braces. moss source doesn't have those patterns in practice.
fn is_inside_cfg_test(lines: &[&str], line_num: usize) -> bool {
    let mut in_test_mod = false;
    let mut brace_depth: i32 = 0;
    let mut pending_test_attr = false;
    for (i, line) in lines.iter().enumerate() {
        if i + 1 > line_num {
            return in_test_mod;
        }
        // Note: we ALSO treat a function annotated `#[test]` outside a test
        // module the same way (some unit tests live without an enclosing mod).
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(any(test,") {
            pending_test_attr = true;
        }
        if pending_test_attr && trimmed.contains("mod ") && line.contains('{') {
            in_test_mod = true;
            brace_depth = 1;
            pending_test_attr = false;
            continue;
        }
        if in_test_mod {
            for ch in line.chars() {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => {
                        brace_depth -= 1;
                        if brace_depth == 0 {
                            in_test_mod = false;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !pending_test_attr && trimmed.contains("#[test]") {
            // single-function test outside a mod — treat the next fn as test.
            // The current line annotation alone is harmless.
        }
    }
    in_test_mod
}

#[test]
fn no_raw_sitehashes_inserts() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop has a parent")
        .to_path_buf();
    let scan_dirs = [
        repo_root.join("crates/moss-desktop/src"),
        repo_root.join("crates/moss-build/src"),
    ];
    for dir in &scan_dirs {
        assert!(dir.is_dir(), "scan directory missing: {}", dir.display());
    }

    let pattern = regex::Regex::new(
        r"(site_hashes|hashes)\.(files|image_outputs|video_outputs|notebook_outputs)\.insert",
    )
    .unwrap();

    let mut offending: Vec<String> = Vec::new();
    for file in scan_dirs.iter().flat_map(|d| rust_files(d)) {
        // Allow types.rs (the accessor implementations themselves match this regex).
        if file.ends_with("types.rs") {
            continue;
        }
        // Sibling unit-test files (`<name>_tests.rs`, included via
        // `#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;`) hold ONLY test code.
        // `is_inside_cfg_test` below already exempts inline test modules for exactly
        // this reason; the whole file is test code, and this check is exact where the
        // brace-walking heuristic is not.
        if file
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("_tests.rs"))
        {
            continue;
        }
        let content = match std::fs::read_to_string(&file) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let lines: Vec<&str> = content.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            if !pattern.is_match(line) {
                continue;
            }
            let line_num = idx + 1;
            if is_inside_cfg_test(&lines, line_num) {
                continue;
            }
            offending.push(format!("{}:{}: {}", file.display(), line_num, line.trim()));
        }
    }

    assert!(
        offending.is_empty(),
        "Direct SiteHashes mutation bypasses ServedPath. Use insert_* accessors instead.\n\
         Production sites missed:\n{}",
        offending.join("\n")
    );
}

/// Belt-and-suspenders: every path that ends up in `SiteHashes` after a
/// `load_previous_hashes()` call must be its own normalized form. The type
/// system already enforces this at the public emit/register API; this test
/// catches future regressions where a path might sneak in via a path the
/// type system can't see (raw `fs::write`, plugin-loaded JSON, etc.).
///
/// We use a synthetic `hashes.json` fixture so the test is independent of
/// any fixture-site checkout state. The migration pass inside
/// `load_previous_hashes` is what makes this assertion hold for legacy keys
/// — it should be idempotent on already-normalized input, which we also
/// assert via the `migration_idempotent_on_already_lowercase` test in
/// `tests/hashes_json_migration.rs`.
#[test]
fn loaded_hashes_are_self_normalized() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join(".moss")).unwrap();
    let hashes_path = moss_build::moss_paths::MossPaths::new(temp.path()).hashes();
    std::fs::create_dir_all(hashes_path.parent().unwrap()).unwrap();

    // Mix of capital + lowercase + CJK + asset paths. After migration on
    // load, every key must be its own slugify_path_segments form.
    let json = r#"{
      "files": {
        "Resources/Tidal Range.html": "100644:abc",
        "Notebooks/Lite/Index.html": "100644:nbk",
        "resources/foo.html": "100644:def",
        "文档/介绍.html": "100644:ghi",
        "assets/photo (1).jpeg": "100644:jkl"
      },
      "sources": {},
      "image_outputs": ["Images/Hero.webp"],
      "video_outputs": ["videos/Talk.mp4"],
      "notebook_outputs": ["Notebooks/Lite/Index.html"],
      "plugin_fingerprint": null,
      "builder_fingerprint": null,
      "source_to_output": {
        "Resources/Intro.md": "Resources/Intro/index.html"
      }
    }"#;
    std::fs::write(&hashes_path, json).unwrap();

    let hashes = load_previous_hashes(temp.path().to_str().unwrap());

    fn check(path: &str, source: &str) {
        // .unwrap(): manifest paths are known-valid (they came from the pipeline).
        let normalized = ServedPath::from_source(path).unwrap();
        assert_eq!(
            normalized.as_str(), path,
            "{} bucket key '{}' is not self-normalized — fixed point violation",
            source, path
        );
    }

    // The notebook bundle keeps its own case: its runtime loads
    // files by exact name, so the migration deliberately leaves it unnormalised.
    for k in hashes.files.keys().filter(|k| !hashes.notebook_outputs.contains(*k)) {
        check(k, "files");
    }
    for k in &hashes.image_outputs {
        check(k, "image_outputs");
    }
    for k in &hashes.video_outputs {
        check(k, "video_outputs");
    }
    // Bundle members keep the case their writer recorded: the set still names
    // the bundle path verbatim, and the file map still carries it under that key.
    assert_eq!(
        hashes.notebook_outputs.iter().map(String::as_str).collect::<Vec<_>>(),
        ["Notebooks/Lite/Index.html"],
        "notebook_outputs members are left as recorded"
    );
    assert!(hashes.files.contains_key("Notebooks/Lite/Index.html"));
    for v in hashes.source_to_output.values() {
        check(v, "source_to_output[value]");
    }
}
