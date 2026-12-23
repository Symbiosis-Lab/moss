//! Shared harness for the incremental-build integration tests.
//!
//! `incremental_render_skip.rs` and `incremental_parse_cache.rs`
//! test two different mechanisms, but both need the same four things
//! to observe either one at all: a process-wide lock (both features are gated
//! on `MOSS_NO_INCREMENTAL`, and cargo runs a test binary's tests in parallel
//! threads), a throwaway vault, a two-build seed to reach steady state, and a
//! frontmatter-preserving body edit.
//!
//! Included with `#[path = "support/incremental_build.rs"] mod support;` rather
//! than a `tests/common/mod.rs`: moss uses the Rust-2018 sibling-file module
//! form everywhere and does not create `mod.rs` files.
//! Files under a `tests/` SUBDIRECTORY are not auto-discovered as test targets,
//! so this compiles once into each including binary and never runs on its own.
//!
//! Each including binary gets its own copy of the statics below, which is
//! correct: a test binary is a process, and the locks guard process-global
//! state (the environment, `parse_cache`'s store).

// Each including binary uses a subset of these.
#![allow(dead_code)]

use moss::build::BuildTrigger;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use moss_build::moss_paths::MossPaths;

/// Serialize every test in the including binary.
///
/// Both features read `MOSS_NO_INCREMENTAL` from the process environment, and
/// the parse cache's store is process-global. A panic in one test must not
/// cascade into a `PoisonError` in the rest — the lock guards ambient state,
/// not invariants over shared data — so a poisoned lock is taken anyway.
pub fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// A uniquely-named scratch vault, removed when the returned guard drops.
pub fn create_test_dir(name: &str) -> (PathBuf, impl Drop) {
    let dir = std::env::temp_dir().join(format!(
        "moss_incremental_test_{}_{}",
        name,
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).expect("create test dir");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    (dir.clone(), Cleanup(dir))
}

/// Build twice to reach a steady state before measuring anything.
///
/// The FIRST build of a vault mints a `uid:` for every page missing one and
/// writes it back into the source frontmatter, so its fingerprints — and the
/// parse cache's content hashes — describe files that no longer exist by the
/// time it finishes. The practical effect is that the first save after a cold
/// build always renders and reparses everything; every save after that can
/// skip. Tests want the steady state.
///
/// The parse cache's store is reset first so a previous test in the same binary
/// cannot leak entries in (it is keyed by root, so this is belt-and-braces).
pub fn seed(root_str: &str) {
    moss::build::parse_cache::reset_for_tests();
    moss::build_sync(root_str, false).expect("seed build");
    moss::build_sync(root_str, false).expect("second seed build");
}

/// Replace a page's BODY, leaving its frontmatter byte-for-byte intact.
///
/// Load-bearing: moss writes a generated `uid:` back into the frontmatter on
/// the first build, and `uid` is a surface field. Rewriting the whole file the
/// way a naive test would drops that line, mints a fresh uid, and moves the
/// surface — which is a real (and correct) full-render trigger, just not the
/// one under test. Editors preserve frontmatter; so does this.
pub fn edit_body(path: &Path, body: &str) {
    let existing = fs::read_to_string(path).unwrap();
    let end = existing[3..].find("---").expect("frontmatter delimiter") + 3;
    let frontmatter = &existing[..end + 3];
    fs::write(path, format!("{frontmatter}\n\n{body}\n")).unwrap();
}

/// The trigger only the watch loop produces — the one both features require.
pub fn content_only(paths: &[&Path]) -> BuildTrigger {
    BuildTrigger::ContentOnly(paths.iter().map(|p| p.to_path_buf()).collect())
}

/// Where a build leaves the persistent staged HTML.
pub fn stage_dir(root: &Path) -> PathBuf {
    MossPaths::new(&root).staging_dir()
}
