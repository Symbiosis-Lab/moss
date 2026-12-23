//! Real-vault wall-clock measurement for the search index.
//!
//! Ignored by default and gated on `MOSS_REFERENCE_VAULT`, which must point at
//! a WRITABLE SCRATCH COPY of the vault (the
//! build mints uids and writes them back). Same vault as
//! `incremental_parse_cache_vault.rs`, for the same reason: the question here
//! is which phase dominates on a large majority-Chinese site, and a
//! four-page Latin fixture answers it wrongly in both directions — it has no
//! Han text to segment and no corpus for `build_indexes` to chew on.
//!
//!   rsync -a --exclude='.moss/build.nosync/generations' --exclude='.moss/build.nosync/staging' \
//!         --exclude='.moss/build.nosync/current' /path/to/reference-vault/ /tmp/moss-search-scratch/
//!   MOSS_REFERENCE_VAULT=/tmp/moss-search-scratch \
//!     cargo test --test search_index_vault -- --ignored --nocapture
//!
//! **Wall-clock is the deliverable, not a green tick.** The assertions here are
//! only sanity rails (the index was actually built, over the real corpus); the
//! numbers printed to stdout are what decides whether a
//! retained `PagefindIndex` gets built at all. A retained index pays for itself
//! only if per-page work (segment + fossick) dominates `build_indexes`, which
//! Pagefind always re-runs whole.

use moss::build::feeds::search::{build_search_index, last_index_timing};
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

fn vault() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var("MOSS_REFERENCE_VAULT").ok()?);
    assert!(path.is_dir(), "MOSS_REFERENCE_VAULT is not a directory");
    Some(path)
}

#[test]
#[ignore = "requires MOSS_REFERENCE_VAULT (a scratch copy of the test vault)"]
fn search_index_timing_against_the_reference_vault() {
    let Some(root) = vault() else {
        crate::skipped::skipped("MOSS_REFERENCE_VAULT unset");
        return;
    };
    let root_str = root.to_string_lossy().to_string();

    // Two builds: the first mints uids and writes them back, so only the
    // second describes a settled tree.
    moss::build_sync(&root_str, false).expect("cold build");
    moss::build_sync(&root_str, false).expect("warm build");

    let output = MossPaths::new(&root).current_ptr();
    assert!(
        output.is_dir(),
        "no build output at {} — did the build succeed?",
        output.display()
    );

    // Three rounds. The first pays `Jieba::new()`'s one-time dictionary load
    // inside its segmentation phase; rounds 2-3 are the steady state a preview
    // reindex would actually see, and the gap between them is the size of the
    // cost that hoisting the dictionary to a `LazyLock` removed.
    for round in 1..=3 {
        let started = std::time::Instant::now();
        let index = build_search_index(&output).expect("index build");
        let total = started.elapsed();
        let t = last_index_timing().expect("timing recorded");

        println!(
            "[round {round}] {} pages, {} bundle files | total {:?} = segment {}ms + fossick {}ms + emit_bundle {}ms",
            t.pages,
            index.files.len(),
            total,
            t.segment_ms,
            t.fossick_ms,
            t.emit_bundle_ms,
        );

        assert!(t.pages > 100, "this is not the test vault: {} pages", t.pages);
        assert!(!index.files.is_empty(), "index produced no bundle files");
        assert_eq!(index.skipped, 0, "the test vault must index without skips");
    }
}
