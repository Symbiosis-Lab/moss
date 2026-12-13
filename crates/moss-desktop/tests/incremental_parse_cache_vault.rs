//! Real-vault acceptance run for the parse cache.
//!
//! Ignored by default and gated on `MOSS_REFERENCE_VAULT`, which must point at
//! a WRITABLE SCRATCH COPY of a large (200+ page) test vault (the
//! run edits pages and mints uids). A synthetic fixture cannot stand in for it
//! — determinism bugs in the render skip were found here and were invisible on
//! a four-page fixture.
//!
//!   rsync -a --exclude='.moss/build.nosync/generations' --exclude='.moss/build.nosync/staging' \
//!         --exclude='.moss/build.nosync/current' /path/to/reference-vault/ /tmp/moss-vault-scratch/
//!   MOSS_REFERENCE_VAULT=/tmp/moss-vault-scratch \
//!     xvfb-run -a cargo test --test incremental_parse_cache_vault -- --ignored --nocapture
//!
//! One test, not five: each scenario builds on the previous one's warm cache,
//! and cargo would otherwise run them in parallel against one process-global
//! store.

#[path = "../../moss-build/tests/it/skipped.rs"]
mod skipped;

use moss::build::BuildTrigger;
use moss::build::parse_cache::{last_stats, reset_for_tests, ParseCacheStats};
use std::fs;
use std::path::{Path, PathBuf};

fn vault() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var("MOSS_REFERENCE_VAULT").ok()?);
    assert!(path.is_dir(), "MOSS_REFERENCE_VAULT is not a directory");
    Some(path)
}

fn markdown_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_path_buf())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .filter(|p| !p.components().any(|c| c.as_os_str() == ".moss"))
        .collect();
    files.sort();
    files
}

fn rebuild(root: &str, paths: &[&Path]) -> ParseCacheStats {
    timed_rebuild(root, paths).0
}

fn timed_rebuild(root: &str, paths: &[&Path]) -> (ParseCacheStats, std::time::Duration) {
    let started = std::time::Instant::now();
    moss::build_sync_with_trigger(
        root,
        false,
        BuildTrigger::ContentOnly(paths.iter().map(|p| p.to_path_buf()).collect()),
    )
    .expect("rebuild");
    (last_stats().expect("stats"), started.elapsed())
}

fn append_line(path: &Path, line: &str) {
    let mut body = fs::read_to_string(path).unwrap();
    body.push('\n');
    body.push_str(line);
    body.push('\n');
    fs::write(path, body).unwrap();
}

fn report(label: &str, stats: &ParseCacheStats) {
    println!(
        "[{label}] eligible={} shadow={} total={} hits={} misses={} stale_hits={:?}\n         reparsed: {:?}",
        stats.eligible,
        stats.shadow,
        stats.total,
        stats.hits,
        stats.misses.len(),
        stats.stale_hits,
        stats.misses,
    );
}

#[test]
#[ignore = "requires MOSS_REFERENCE_VAULT (a writable scratch copy of a large vault)"]
fn parse_cache_against_the_reference_vault() {
    let Some(root) = vault() else {
        skipped::skipped("MOSS_REFERENCE_VAULT unset");
        return;
    };
    let root_str = root.to_string_lossy().to_string();
    let files = markdown_files(&root);
    println!("vault: {} markdown files", files.len());
    assert!(files.len() > 100, "this is not the test vault");

    // Two full builds to reach steady state (the first mints uids and writes
    // them back, so its hashes describe files that no longer exist).
    reset_for_tests();
    moss::build_sync(&root_str, false).expect("cold build");
    moss::build_sync(&root_str, false).expect("warm build");

    // --- Scenario 0: three consecutive no-op rebuilds, zero invalidations ---
    let untouched = files[0].clone();
    for round in 1..=3 {
        let stats = rebuild(&root_str, &[&untouched]);
        report(&format!("no-op {round}"), &stats);
        assert!(stats.eligible, "no-op {round}: {}", stats.reason);
        assert!(
            stats.misses.is_empty(),
            "no-op {round} invalidated pages: {:?}",
            stats.misses
        );
    }

    // --- Scenario 1: leaf-page edit ---
    // A page nothing embeds: pick one whose relative path no other file
    // mentions in an `![[...]]`.
    let embedded_names: Vec<String> = files
        .iter()
        .flat_map(|p| {
            let text = fs::read_to_string(p).unwrap_or_default();
            text.match_indices("![[")
                .map(|(i, _)| {
                    text[i + 3..]
                        .split("]]")
                        .next()
                        .unwrap_or("")
                        .split(['|', '#'])
                        .next()
                        .unwrap_or("")
                        .to_string()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let leaf = files
        .iter()
        .rev()
        .find(|p| {
            let stem = p.file_stem().unwrap().to_string_lossy().to_string();
            !embedded_names.iter().any(|n| n.contains(&stem))
        })
        .expect("a page nothing embeds")
        .clone();
    let leaf_rel = leaf.strip_prefix(&root).unwrap().to_string_lossy().to_string();
    append_line(&leaf, "\nEdited by the acceptance run.");
    let stats = rebuild(&root_str, &[&leaf]);
    report("leaf edit", &stats);
    assert!(stats.eligible, "{}", stats.reason);
    assert_eq!(
        stats.misses,
        vec![leaf_rel.clone()],
        "a leaf edit should reparse exactly one page"
    );

    // --- Scenario 2/3: a two-hop transclusion chain, built in the vault ---
    // The vault has real embeds, but not a guaranteed A→B→C chain, so make one out
    // of three untouched pages and revert afterwards.
    let chain: Vec<PathBuf> = files
        .iter()
        .filter(|p| **p != leaf)
        .take(3)
        .cloned()
        .collect();
    let (top, middle, bottom) = (chain[0].clone(), chain[1].clone(), chain[2].clone());
    let originals: Vec<(PathBuf, String)> = chain
        .iter()
        .map(|p| (p.clone(), fs::read_to_string(p).unwrap()))
        .collect();
    let rel = |p: &Path| p.strip_prefix(&root).unwrap().to_string_lossy().to_string();
    append_line(
        &top,
        &format!("![[{}]]", middle.file_stem().unwrap().to_string_lossy()),
    );
    append_line(
        &middle,
        &format!("![[{}]]", bottom.file_stem().unwrap().to_string_lossy()),
    );
    // Two rebuilds: the first records the new chain, the second is the steady
    // state the depth test measures from.
    rebuild(&root_str, &[&top, &middle]);
    let quiet = rebuild(&root_str, &[&top]);
    report("chain steady state", &quiet);
    assert!(quiet.misses.is_empty(), "chain not settled: {:?}", quiet.misses);

    // depth 1: edit the middle → middle and its embedder.
    append_line(&middle, "\nDepth-1 edit.");
    let stats = rebuild(&root_str, &[&middle]);
    report("depth-1 transclusion edit", &stats);
    assert!(stats.missed(&rel(&middle)), "{:?}", stats.misses);
    assert!(stats.missed(&rel(&top)), "embedder: {:?}", stats.misses);
    assert!(!stats.missed(&leaf_rel), "unrelated page: {:?}", stats.misses);

    rebuild(&root_str, &[&middle]); // settle

    // depth 2: edit the bottom → bottom, middle AND top.
    append_line(&bottom, "\nDepth-2 edit.");
    let stats = rebuild(&root_str, &[&bottom]);
    report("depth-2 transclusion edit", &stats);
    assert!(stats.missed(&rel(&bottom)), "{:?}", stats.misses);
    assert!(stats.missed(&rel(&middle)), "{:?}", stats.misses);
    assert!(
        stats.missed(&rel(&top)),
        "TWO-HOP ancestor must reparse: {:?}",
        stats.misses
    );
    assert!(!stats.missed(&leaf_rel), "unrelated page: {:?}", stats.misses);

    for (path, body) in &originals {
        fs::write(path, body).unwrap();
    }
    rebuild(&root_str, &[&top, &middle, &bottom]); // settle after the revert
    rebuild(&root_str, &[&top]);

    // --- Scenario 4: a folder index's `url:` override ---
    let folder_index = files
        .iter()
        .find(|p| {
            p.parent() != Some(root.as_path())
                && fs::read_to_string(p).unwrap_or_default().starts_with("---")
        })
        .expect("a nested page with frontmatter")
        .clone();
    let before = fs::read_to_string(&folder_index).unwrap();
    fs::write(
        &folder_index,
        before.replacen("---\n", "---\nurl: stage7-acceptance\n", 1),
    )
    .unwrap();
    let stats = rebuild(&root_str, &[&folder_index]);
    report("url: frontmatter edit", &stats);
    assert!(
        !stats.eligible,
        "a page_map-moving edit must bypass the cache for the whole build"
    );
    assert!(stats.reason.contains("parse inputs"), "{}", stats.reason);
    fs::write(&folder_index, &before).unwrap();
    rebuild(&root_str, &[&folder_index]);
    rebuild(&root_str, &[&folder_index]);

    // --- Scenario 5: a non-markdown edit in the batch ---
    let image = walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(|e| e.ok())
        .find(|e| {
            e.file_type().is_file()
                && !e.path().components().any(|c| c.as_os_str() == ".moss")
                && e.path()
                    .extension()
                    .is_some_and(|x| x == "jpg" || x == "png" || x == "jpeg")
        })
        .map(|e| e.path().to_path_buf());
    if let Some(image) = image {
        append_line(&leaf, "\nEdited alongside an image.");
        let stats = rebuild(&root_str, &[&leaf, &image]);
        report("image in the batch", &stats);
        assert!(
            !stats.eligible,
            "a non-markdown path must bypass the cache for the whole build"
        );
    } else {
        println!("[image in the batch] SKIPPED — no image in this vault copy");
    }

    // --- What it buys: the same one-file edit, cache on vs. cache off ---
    // Not a benchmark (one debug-build sample each, background asset work
    // included), just the order of magnitude the feature is claimed to move.
    rebuild(&root_str, &[&leaf]);
    append_line(&leaf, "\nTiming sample, cache on.");
    let (on, on_elapsed) = timed_rebuild(&root_str, &[&leaf]);
    append_line(&leaf, "\nTiming sample, cache off.");
    // SAFETY: single-threaded test, no other reader of the environment.
    unsafe { std::env::set_var("MOSS_NO_INCREMENTAL", "1") };
    let (off, off_elapsed) = timed_rebuild(&root_str, &[&leaf]);
    unsafe { std::env::remove_var("MOSS_NO_INCREMENTAL") };
    println!(
        "[timing] one-file edit: cache ON {:?} ({} reparsed) vs MOSS_NO_INCREMENTAL {:?} ({} reparsed)",
        on_elapsed,
        on.misses.len(),
        off_elapsed,
        off.misses.len()
    );

    reset_for_tests();
}
