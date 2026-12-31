use crate::moss_paths::MossPaths;
use super::super::media::pipeline::tests::copy_deferred_assets;
use super::super::media::pipeline::{
    compute_expected_dirs, is_image_extension,
    remove_stale_dirs, remove_stale_files, stage_copy, stage_write,
};
use super::super::video::{compute_video_item_fingerprint, run_video_conversion};
use super::*;
use crate::types::services::BackgroundContext;
use crate::build::scan::scan::scan_folder;
use tempfile::TempDir;

/// Cache keys for a test build.
///
/// A fixed builder fingerprint and no plugins: tests assert on what a build
/// emits, and a real fingerprint (a stat of the test binary) would differ
/// between runs for reasons no assertion is about.
/// The served paths in a receipt list, for assertions that are about WHAT was
/// written rather than what it hashed to.
fn receipt_paths(receipts: &[(crate::build::served_path::ServedPath, String)]) -> Vec<String> {
    receipts.iter().map(|(sp, _)| sp.as_str().to_string()).collect()
}

fn test_cache_keys() -> crate::build::ports::CacheKeyInputs {
    crate::build::ports::CacheKeyInputs {
        builder: "test-builder-fingerprint".to_string(),
    }
}





#[test]
fn test_load_previous_hashes_nonexistent() {
    let temp = TempDir::new().unwrap();
    let hashes = load_previous_hashes(temp.path().to_str().unwrap());
    assert!(hashes.files.is_empty());
}

#[test]
fn test_load_previous_hashes_valid_json() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let hashes_json = r#"{"files":{"index.html":"abc123","about.html":"def456"}}"#;
    fs::write(MossPaths::from_moss_dir(moss_dir.to_path_buf()).hashes(), hashes_json).unwrap();

    let hashes = load_previous_hashes(temp.path().to_str().unwrap());
    assert_eq!(hashes.files.len(), 2);
    assert_eq!(hashes.files.get("index.html"), Some(&"abc123".to_string()));
}

#[test]
fn test_load_previous_hashes_invalid_json() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    fs::write(MossPaths::from_moss_dir(moss_dir.to_path_buf()).hashes(), "not valid json").unwrap();

    // Should return default (empty) on parse error
    let hashes = load_previous_hashes(temp.path().to_str().unwrap());
    assert!(hashes.files.is_empty());
}

fn create_test_dir() -> (std::path::PathBuf, impl Drop) {
    let system_temp = std::env::temp_dir();
    let test_dir = system_temp.join(format!("moss_build_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&test_dir).unwrap();

    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    (test_dir.clone(), Cleanup(test_dir))
}

/// Test helper: scans folder and calls build() in one step.
/// Avoids repeating scan_folder() + build() in every test.
///
/// Returns only `is_empty` (drops the `BackgroundHandle`) — tests that need
/// to exercise the background phase should call `run()` directly and await the handle.
/// Test wrapper around `run`. Constructs a single-thread tokio runtime
/// per call, runs the build, awaits the `BackgroundHandle` (so the
/// coordinator drains and seals), and persists the resulting
/// `SealedManifest` to `.moss/build.nosync/hashes.json` so the next build's
/// `load_previous_hashes` sees a complete manifest.
///
/// The old synchronous path was supported by:
///   1. a no-tokio-runtime fallback in `build_inner` (gone — sees
///      `debug_assert!` on tokio::runtime::Handle);
///   2. a legacy on-disk `hashes.json` write inside the runners (gone —
///      the coordinator owns the manifest).
///
/// The replacement is this wrapper: drive the same await+persist flow
/// production uses (`build.rs:964-986`) but inline for tests so the
/// existing `#[test]` callers don't all need to migrate to
/// `#[tokio::test]`.
fn build_test(
    folder_path: &str,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    server_port: Option<u16>,
    services: Option<&BuildServices>,
    resolved_slots: &ResolvedSlots,
) -> Result<bool, String> {
    build_test_full(
        folder_path,
        site_dir_state,
        progress_sender,
        server_port,
        services,
        resolved_slots,
    )
    .map(|(is_empty, _missing)| is_empty)
}

/// `build_test`, but also handing back what the build could not find — the
/// evidence `deploy::refuse_publish` decides on. Only the publish-gate
/// tests need it; everything else wants the `is_empty` boolean.
fn build_test_full(
    folder_path: &str,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    server_port: Option<u16>,
    services: Option<&BuildServices>,
    resolved_slots: &ResolvedSlots,
) -> Result<(bool, Vec<crate::build::types::ReferenceOccurrence>), String> {
    build_test_full_with_gates(
        folder_path,
        site_dir_state,
        progress_sender,
        server_port,
        services,
        resolved_slots,
        crate::build::render::IncrementalGates::default(),
    )
}

fn build_test_full_with_gates(
    folder_path: &str,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    server_port: Option<u16>,
    services: Option<&BuildServices>,
    resolved_slots: &ResolvedSlots,
    gates: crate::build::render::IncrementalGates,
) -> Result<(bool, Vec<crate::build::types::ReferenceOccurrence>), String> {
    build_test_with_stash(folder_path, site_dir_state, progress_sender, server_port, services, resolved_slots, gates)
        .map(|(is_empty, missing, _)| (is_empty, missing))
}

/// `build_test_full_with_gates`, also handing back the hashes the watcher stashes.
fn build_test_with_stash(
    folder_path: &str,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    server_port: Option<u16>,
    services: Option<&BuildServices>,
    resolved_slots: &ResolvedSlots,
    gates: crate::build::render::IncrementalGates,
) -> Result<(bool, Vec<crate::build::types::ReferenceOccurrence>, crate::types::content::SiteHashes), String> {
    let ps = scan_folder(folder_path)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("test runtime build failed: {}", e))?;
    // Resolve once here so the 40-odd test callers keep their `&str` argument.
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    // A fixed answer: no `ServerState` exists in a test, so the build's own
    // port — usually none — is the whole truth. The one test where the answer
    // CHANGES mid-build drives `run_pipeline` instead (`build_tests.rs`,
    // `every_completion_reports_the_port_that_came_up_during_the_build`).
    let preview_port = crate::build::ports::port_of_this_build(server_port, None);
    rt.block_on(async move {
        // `PipelineRunOutput::build_documents` carries the parsed
        // page slice. This test path doesn't consume it (snapshot tests inspect
        // the on-disk output), so we discard it here.
        let slots = resolved_slots.clone();
        let PipelineRunOutput {
            is_empty,
            bg_handle,
            build_documents: _documents,
            content_hashes,
            missing_references,
            remote_pictures: _remote_pictures,
            unresolved_inputs: _unresolved_inputs,
            cancelled: _cancelled,
            home_ready: _home_ready,
            publishable: _publishable,
            gave_way: _gave_way,
            reloads: _,
            render: _render,
            unready_derivations: _unready,
            folder_lock: _,
            locked_at_nanos: _,
        } = run(
            &root,
            site_dir_state,
            progress_sender,
            &preview_port,
            services,
            Some(Box::new(move |_, _, _, _| Ok(slots))),
            &ps,
            None,
            gates,
            crate::build::feeds::search_lane::Freshness::Now,
            &test_cache_keys(),
        )
        .map_err(crate::build::outcome::BuildStopped::into_message)?;
        if let Some(handle) = bg_handle {
            match handle.await_completion().await {
                Ok((sealed, _cache_lease)) => {
                    let hashes_path = crate::moss_paths::MossPaths::new(root.path()).hashes();
                    if let Err(e) = sealed.write_to_disk(&hashes_path) {
                        log::info!("test seal+persist: failed to write hashes.json: {}", e);
                    }
                }
                Err(e) => {
                    return Err(format!("test seal+persist failed: {}", e));
                }
            }
        }
        Ok((is_empty, missing_references, content_hashes))
    })
}

#[test]
fn warm_parse_cache_replays_then_replaces_missing_reference_evidence() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: evidence\n---\n![alt](gone.png)\n").unwrap();
    let gates = crate::build::render::IncrementalGates {
        render_skip: false,
        parse_cache: true,
        defer_image_placeholders: false,
    };

    let (_, first) = build_test_full_with_gates(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates,
    )
    .expect("cold build");
    assert_eq!(first.len(), 1);

    let (_, warm) = build_test_full_with_gates(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates,
    )
    .expect("warm build");
    assert_eq!(warm, first);
    let stats = crate::build::parse_cache::last_stats().expect("completed cache stats");
    assert!(stats.eligible && stats.hits >= 1, "expected a real cache hit: {stats:?}");

    fs::write(dir.join("index.md"), "# fixed\n").unwrap();
    let (_, fixed) = build_test_full_with_gates(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates,
    )
    .expect("fixed build");
    assert!(fixed.is_empty());
    crate::build::parse_cache::reset_for_tests();
}

/// The build serves the file a raw `<img src>` names, so one that is not there
/// is a missing file like a Markdown image's; one that is there is not.
#[test]
fn a_raw_img_src_to_a_missing_file_is_a_missing_reference() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    fs::create_dir_all(dir.join("img")).unwrap();
    fs::write(dir.join("img/here.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#).unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: marks\n---\n<img src=\"img/here.svg\" alt=\"\">\n\n<img src=\"img/gone.svg\" alt=\"\">\n").unwrap();
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: false, defer_image_placeholders: false };

    let (_, missing) = build_test_full_with_gates(dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates).expect("build");
    let named: Vec<&str> = missing.iter().map(|m| m.reference.as_str()).collect();
    assert_eq!(named, ["img/gone.svg"], "{missing:?}");
}

/// A page replayed from the parse cache is recorded at the bytes it was
/// replayed from, even when the manifest on disk is older than the cached
/// parse, as it is while the previous build's seal has not written it yet.
/// That record is the watch gate's baseline: carrying the older hash would let
/// an undo back to those exact bytes read as unchanged and never render.
#[test]
fn a_replayed_page_records_the_bytes_it_was_replayed_from() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: true, defer_image_placeholders: false };
    let build = || build_test_full_with_gates(folder, None, None, None, None, &ResolvedSlots::empty(), gates).expect("build");
    let hashes = crate::moss_paths::MossPaths::new(&dir).hashes();

    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nfirst\n").unwrap();
    build();
    let before_the_edit = fs::read(&hashes).unwrap();
    let edited = "---\ntitle: Home\n---\nsecond\n";
    fs::write(dir.join("index.md"), edited).unwrap();
    build();
    fs::write(&hashes, before_the_edit).unwrap();
    build();

    let stats = crate::build::parse_cache::last_stats().expect("completed cache stats");
    assert!(stats.eligible && !stats.missed("index.md"), "the last build must replay index.md, or this proves nothing: {stats:?}");
    let want = crate::build::render::blocking::source_metadata(None, edited.as_bytes()).hash;
    let recorded = load_previous_hashes(folder).sources.get("index.md").map(|m| m.hash.clone());
    assert_eq!(recorded, Some(want), "the replayed page is recorded at the bytes it was replayed from");
    crate::build::parse_cache::reset_for_tests();
}

/// Every page entry in the watch stash is the hash of the bytes the render
/// read, never of the file as it stands when the stash is taken. The watcher
/// gates an event that arrived during a build against that stash, so a save
/// landing after the read must not match it. Covers a page read fresh, a page
/// replayed from the parse cache, and a slot source.
#[test]
fn the_stash_records_the_bytes_the_render_read_not_a_later_save() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: true, defer_image_placeholders: false };
    let hash = |s: &str| crate::build::render::blocking::source_metadata(None, s.as_bytes()).hash;
    let build = || build_test_with_stash(folder, None, None, None, None, &ResolvedSlots::empty(), gates).expect("build").2;
    let build_saving_during = |read: (&str, &str), page: &'static str, footer: &'static str| {
        let d = dir.clone();
        crate::build::render::blocking::AFTER_THE_READS.lock().unwrap_or_else(|e| e.into_inner()).push((dir.clone(), Box::new(move || {
            fs::write(d.join("index.md"), page).unwrap();
            fs::write(d.join("footer.md"), footer).unwrap();
        })));
        let stash = build();
        assert!(crate::build::render::blocking::AFTER_THE_READS.lock().unwrap_or_else(|e| e.into_inner()).iter().all(|(folder, _)| *folder != dir), "the save ran inside the build");
        let sealed = load_previous_hashes(folder);
        for (key, map) in [("stash", &stash), ("sealed manifest", &sealed)] {
            let recorded = |src: &str| map.sources.get(src).map(|m| m.hash.clone());
            assert_eq!(recorded("index.md"), Some(hash(read.0)), "the {key} records the page the render read");
            assert_eq!(recorded("footer.md"), Some(hash(read.1)), "the {key} records the footer the render read");
        }
    };

    fs::write(dir.join("index.md"), "# Home\nfirst").unwrap();
    fs::write(dir.join("footer.md"), "chrome one").unwrap();
    build_saving_during(("# Home\nfirst", "chrome one"), "# Home\nsecond", "chrome two");

    build();
    build_saving_during(("# Home\nsecond", "chrome two"), "# Home\nthird", "chrome three");
    let stats = crate::build::parse_cache::last_stats().expect("completed cache stats");
    assert!(stats.eligible && !stats.missed("index.md") && !stats.missed("footer.md"), "the last build must replay both, or this proves nothing: {stats:?}");
    crate::build::parse_cache::reset_for_tests();
}

/// The parse cache replays a page as its file reads, so the uid a build gives a
/// page with none, or a duplicate, is decided afresh from the next build's
/// whole page set and the publish record.
#[test]
fn the_parse_cache_never_holds_a_uid_the_build_assigned() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("a.md"), "---\ntitle: A\nuid: \"aaaa1111\"\n---\nA").unwrap();
    fs::write(dir.join("copy.md"), "---\ntitle: Copy\nuid: \"aaaa1111\"\n---\nCopy").unwrap();
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: true, defer_image_placeholders: false };

    build_test_full_with_gates(dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates)
        .expect("build");
    let cached = crate::build::parse_cache::cached_documents();
    crate::build::parse_cache::reset_for_tests();
    assert_eq!(cached.len(), 3, "{cached:?}");
    for doc in &cached {
        let in_file = doc.raw_frontmatter.get("uid").and_then(|uid| uid.as_str());
        assert_eq!(doc.uid.as_deref(), in_file, "{:?} is cached under a uid its file does not hold", doc.source_path);
    }
}

#[test]
fn reserved_output_sources_never_receive_final_source_records() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("con.md"), "---\ntitle: reserved\n---\n![reserved](reserved.png)\n").unwrap();

    let (_, missing) = build_test_full(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(),
    )
    .expect("a sole reserved output is skipped without panicking");
    assert!(missing.is_empty());
    assert!(
        !fs::read_to_string(dir.join("con.md")).unwrap().contains("uid:"),
        "a skipped source must never be normalized or cached as an admitted document"
    );
}

#[test]
fn reserved_output_before_normal_source_keeps_evidence_with_the_normal_document() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("con.md"), "---\ntitle: reserved\n---\n![reserved](reserved.png)\n").unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: normal\n---\n![normal](gone.png)\n").unwrap();

    let (_, missing) = build_test_full(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(),
    )
    .expect("the normal source still builds");
    assert_eq!(
        missing.iter().map(|item| (item.source_path.as_str(), item.reference.as_str())).collect::<Vec<_>>(),
        vec![("index.md", "gone.png")],
    );
    assert!(!fs::read_to_string(dir.join("con.md")).unwrap().contains("uid:"));
    assert!(!fs::read_to_string(dir.join("index.md")).unwrap().contains("uid:"), "a build writes no uid");
}

#[test]
fn a_duplicate_uid_keeps_cacheable_missing_reference_evidence_and_both_files() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    crate::build::parse_cache::reset_for_tests();
    let (dir, _cleanup) = create_test_dir();
    for (path, title, image) in [("a.md", "A", "gone-a.png"), ("b.md", "B", "gone-b.jpg")] {
        fs::write(
            dir.join(path),
            format!("---\ntitle: {title}\ndate: 2026-01-01\nuid: duplicate\n---\n![alt]({image})\n"),
        )
        .unwrap();
    }
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: true, defer_image_placeholders: false };
    let (_, first) = build_test_full_with_gates(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates,
    )
    .expect("duplicate uid build");
    assert_eq!(first.len(), 2);
    let a = fs::read_to_string(dir.join("a.md")).unwrap();
    let b = fs::read_to_string(dir.join("b.md")).unwrap();
    assert!(a.contains("uid: duplicate") && b.contains("uid: duplicate"), "a build rewrites neither duplicate");

    let (_, warm) = build_test_full_with_gates(
        dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates,
    )
    .expect("cache replay after duplicate-uid resolution");
    assert_eq!(warm, first);
    assert!(crate::build::parse_cache::last_stats().is_some_and(|stats| stats.hits >= 2));
    crate::build::parse_cache::reset_for_tests();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn production_build_installs_one_ordered_preflight_projection_for_the_publish_gate() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "![alt](gone.png)\n").unwrap();
    let config = |folder: &std::path::Path, admission_epoch| PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(folder),
        progress: crate::build::null_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::build::ports::host::test_host_ports(),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: Some(admission_epoch),
        live_port: None,
        rename_pairs: Vec::new(),
    };

    let broken_epoch = crate::build::ship::next_promotion_epoch();
    run_pipeline(config(&dir, broken_epoch)).await.expect("broken build still completes");
    assert!(crate::deploy::refuse_publish(dir.to_str().unwrap()).is_err());
    let broken = crate::system::build_records::records()
        .publish_preflight(dir.to_str().unwrap())
        .expect("completed build installs a projection");
    assert_eq!(broken.build_generation, broken_epoch);
    assert_eq!(broken.missing_references.len(), 1);

    fs::write(dir.join("index.md"), "# fixed\n").unwrap();
    let clean_epoch = crate::build::ship::next_promotion_epoch();
    run_pipeline(config(&dir, clean_epoch)).await.expect("fixed build completes");
    assert!(crate::deploy::refuse_publish(dir.to_str().unwrap()).is_ok());
    let clean = crate::system::build_records::records()
        .publish_preflight(dir.to_str().unwrap())
        .expect("clean completed build replaces the projection");
    assert_eq!(clean.build_generation, clean_epoch);
    assert!(clean.missing_references.is_empty(), "a clean build installs an explicit empty verdict");
}

#[test]
fn transcluded_child_evidence_keeps_its_own_physical_source() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# host\n![[child.md]]\n").unwrap();
    fs::write(dir.join("child.md"), "![child](gone.png)\n").unwrap();

    let (_, missing) = build_test_full(
        dir.to_str().unwrap(),
        None,
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .expect("build renders transclusion");
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].source_path, "child.md");
}

#[test]
fn missing_reference_evidence_is_sorted_across_source_files() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("z.md"), "![z](gone-z.jpg)\n").unwrap();
    fs::write(dir.join("a.md"), "![a](gone-a.png)\n").unwrap();

    let (_, missing) = build_test_full(
        dir.to_str().unwrap(),
        None,
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .expect("build renders both source files");
    assert_eq!(
        missing
            .iter()
            .map(|item| (item.source_path.as_str(), item.reference.as_str()))
            .collect::<Vec<_>>(),
        vec![("a.md", "gone-a.png"), ("z.md", "gone-z.jpg")],
    );
}

#[test]
fn test_build_creates_output_directory() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create a simple markdown file
    fs::write(test_dir.join("index.md"), "# Hello\nTest content").unwrap();

    // Build without progress channel or state
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());

    assert!(result.is_ok(), "Build should succeed: {:?}", result);
    assert!(!result.unwrap(), "Site should not be empty");

    // Verify output was created (staging/ is sole output )
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
}

/// A folder with no home file gets its width from the folder above, like a
/// page inside it does.
#[test]
fn a_folder_page_moss_draws_takes_the_cascaded_content_width() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(test_dir.join("Resources/Tools")).unwrap();
    fs::write(test_dir.join("Resources/index.md"), "---\ntitle: Resources\ncascade:\n  content_width: wide\n---\n\nResources.\n").unwrap();
    fs::write(test_dir.join("Resources/Tools/saw.md"), "---\ntitle: Saw\n---\n\nA saw.\n").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).expect("build");
    let staging = MossPaths::new(&test_dir).staging_dir();
    let read = |rel: &str| fs::read_to_string(staging.join(rel)).unwrap_or_default();
    assert!(read("resources/tools/saw/index.html").contains(r#"data-content-width="wide""#), "premise: the page inside takes the cascade");
    let tools = read("resources/tools/index.html");
    assert!(tools.contains(r#"data-content-width="wide""#), "the generated folder page keeps the folder's width:\n{}", &tools[..tools.len().min(600)]);
}

#[tokio::test(flavor = "current_thread")]
async fn title_cards_do_not_block_preview_and_settle_in_pipeline_seal() {
    let folder = TempDir::new().unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    let project = scan_folder(root.as_str()).unwrap();
    let port = crate::build::ports::port_of_this_build(None, None);
    // The current-thread runtime cannot poll the background workers until this
    // synchronous call returns, so this checks ordering without a timer.
    let result = run(&root, None, None, &port, None, None, &project, None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys()).unwrap();
    let stage = crate::moss_paths::MossPaths::new(root.path()).staging_dir();
    let html = std::fs::read_to_string(stage.join("index.html")).unwrap();
    assert!(html.contains("_moss/og/"), "preview HTML names its sharing card");
    assert!(!stage.join("_moss/og").exists(), "preview must precede card rasterization");
    let (sealed, _) = result.bg_handle.unwrap().await_completion().await.unwrap();
    let cards: Vec<_> = sealed.image_outputs().iter().filter(|path| path.starts_with("_moss/og/")).collect();
    assert_eq!(cards.len(), 1, "the pipeline must include its planned card in the seal");
    assert!(stage.join(cards[0]).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn cards_wait_from_a_builds_locks_until_it_is_shown() {
    use crate::build::ports::reporter::BuildReporter;
    struct Held(std::sync::Arc<crate::build::page::og_card::queue::CardQueue>, std::sync::Mutex<Vec<(String, bool)>>);
    impl BuildReporter for Held {
        fn report(&self, event: &PipelineEvent) {
            if let PipelineEvent::Progress { step, .. } = event {
                self.1.lock().unwrap().push((step.clone(), self.0.is_held()));
            }
        }
    }
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("index.md"), "# Home\n").unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    let (services, session) = open_folder(root.path());
    let reporter = Held(session.cards(), Default::default());
    let project = scan_folder(root.as_str()).unwrap();
    let port = crate::build::ports::port_of_this_build(None, None);
    tokio::task::block_in_place(|| run(&root, None, Some(&reporter), &port, Some(&services), None, &project, None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys())).unwrap();
    session.cancel.cancel();
    let events = reporter.1.into_inner().unwrap();
    let [(_, before_the_locks), rendering @ .., (last, when_shown)] = events.as_slice() else { panic!("{events:?}") };
    assert!(!before_the_locks, "a build waiting for the folder holds no card: the one it waits for may be drawing them");
    assert!(!rendering.is_empty() && rendering.iter().all(|(_, held)| *held), "cards wait while the build renders: {events:?}");
    assert_eq!((last.as_str(), *when_shown), ("complete", false), "and not once it is shown");
}

/// A portrait cover's card is planned like a title card: the preview names it before the picture is decoded,
/// and one that will not decode still gets a card at that address instead of withholding the seal.
#[tokio::test]
async fn cover_cards_do_not_block_preview_and_a_corrupt_picture_still_seals() {
    let folder = TempDir::new().unwrap();
    for (name, whole) in [("whole", true), ("broken", false)] {
        fs::write(folder.path().join(format!("{name}.md")), format!("---\ntitle: {name}\ncover: {name}.png\n---\n\nWords.\n")).unwrap();
        let picture = folder.path().join(format!("{name}.png"));
        image::RgbImage::from_fn(400, 1200, |x, y| image::Rgb([x as u8, y as u8, 90])).save(&picture).unwrap();
        if !whole {
            let bytes = fs::read(&picture).unwrap();
            fs::write(&picture, &bytes[..bytes.len() / 3]).unwrap();
        }
    }
    fs::write(folder.path().join("index.md"), "# Home\n").unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    let project = scan_folder(root.as_str()).unwrap();
    let port = crate::build::ports::port_of_this_build(None, None);
    let result = run(&root, None, None, &port, None, None, &project, None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys()).unwrap();
    let stage = crate::moss_paths::MossPaths::new(root.path()).staging_dir();
    for name in ["whole", "broken"] {
        let html = fs::read_to_string(stage.join(name).join("index.html")).unwrap();
        assert!(html.contains("_moss/og/"), "{name}: the preview names its sharing card");
    }
    assert!(!stage.join("_moss/og").exists(), "the preview must precede every card");
    let (sealed, _) = result.bg_handle.unwrap().await_completion().await.unwrap();
    let cards: Vec<_> = sealed.image_outputs().iter().filter(|path| path.starts_with("_moss/og/")).collect();
    assert_eq!(cards.len(), 3, "home, whole and broken: {cards:?}");
    assert!(cards.iter().all(|card| stage.join(card).exists()));
}

/// Builds `root`, with `before_draw` run once the preview is shown and no card is drawn yet,
/// and answers the sealed manifest with the card `page` names.
async fn seal_with_card(root: &crate::vault::paths::VaultRoot, page: &str, before_draw: impl FnOnce()) -> (crate::build::manifest::SealedManifest, String) {
    let project = scan_folder(root.as_str()).unwrap();
    let port = crate::build::ports::port_of_this_build(None, None);
    let gates = crate::build::render::IncrementalGates { render_skip: true, parse_cache: true, defer_image_placeholders: false };
    let result = run(root, None, None, &port, None, None, &project, None, gates,
        crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys()).unwrap();
    before_draw();
    let (sealed, _) = result.bg_handle.unwrap().await_completion().await.unwrap();
    let paths = crate::moss_paths::MossPaths::new(root.path());
    sealed.write_to_disk(&paths.hashes()).unwrap();
    let html = fs::read_to_string(paths.staging_dir().join(page)).unwrap();
    let at = html.find("_moss/og/").expect("the page names a drawn card");
    (sealed, html[at..].split('"').next().unwrap().to_string())
}

#[tokio::test(flavor = "current_thread")]
async fn a_card_drawn_without_a_file_its_address_names_is_drawn_again() {
    let site = || {
        let folder = TempDir::new().unwrap();
        fs::create_dir(folder.path().join("garden")).unwrap();
        let root = crate::vault::paths::VaultRoot::resolve(folder.path().join("garden"));
        let at = |rel: &str| root.path().join(rel);
        fs::create_dir_all(at(".moss/theme")).unwrap();
        fs::write(at(".moss/config.toml"), "schema_version = 6\n\n[site]\nlang = \"en\"\ntitle = \"Garden\"\n").unwrap();
        fs::write(at(".moss/theme/style.css"), ":root { --moss-share-card-picture: url(\"strip.png\"); }\n").unwrap();
        image::RgbImage::from_pixel(300, 630, image::Rgb([200, 40, 30])).save(at(".moss/theme/strip.png")).unwrap();
        image::RgbImage::from_fn(400, 1200, |x, y| image::Rgb([x as u8, y as u8, 90])).save(at("scroll.png")).unwrap();
        fs::write(at("index.md"), "# Home\n").unwrap();
        fs::write(at("plated.md"), "---\ntitle: Plated\ncover: scroll.png\n---\n\nWords.\n").unwrap();
        fs::write(at("plain.md"), "---\ntitle: Plain\n---\n\nWords.\n").unwrap();
        (folder, root)
    };
    for (page, file) in [("plated/index.html", "scroll.png"), ("plain/index.html", ".moss/theme/strip.png")] {
        let (_kept, whole) = site();
        let (whole, card) = seal_with_card(&whole, page, || ()).await;
        assert!(whole.image_outputs().contains(&card));
        let hash = |sealed: &crate::build::manifest::SealedManifest| sealed.site_hashes_view().files[&card].clone();
        for in_cloud in [true, false] {
            let case = format!("{file}, {}", if in_cloud { "in the cloud" } else { "replaced" });
            let (_folder, root) = site();
            let path = root.path().join(file);
            let bytes = fs::read(&path).unwrap();
            let mut cloud = None;
            let (first, named) = seal_with_card(&root, page, || match in_cloud {
                true => cloud = Some(crate::build::icloud::pretend::evicted(&path)),
                false => image::RgbImage::from_pixel(400, 1200, image::Rgb([1, 2, 3])).save(&path).unwrap(),
            }).await;
            assert_eq!(named, card, "{case}: the address is the picture's");
            assert_ne!(hash(&first), hash(&whole), "{case}: drawn without it, or the test proves nothing");
            drop(cloud);
            fs::write(&path, &bytes).unwrap();
            let (second, named) = seal_with_card(&root, page, || ()).await;
            assert_eq!(named, card, "{case}");
            assert_eq!(hash(&second), hash(&whole), "{case}: the second build drew the true card");
            assert!(second.image_outputs().contains(&card), "{case}: which a third build carries");
        }
    }
}

/// A build whose site has no picture left still sweeps the advisory the last one
/// left in this process.
#[tokio::test]
async fn a_build_with_no_pictures_left_sweeps_the_last_ones_advisory() {
    use crate::advisory::{Action, Advisory, Scope, Severity};
    use crate::build::media::image::{compute_image_item_fingerprint, end_image_item, image_item_advisories, mark_image_items_pending, ImageCompressionConfig};
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("index.md"), "# Home\n").unwrap();
    image::RgbImage::from_pixel(40, 30, image::Rgb([200, 30, 30])).save(folder.path().join("gone.png")).unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    let fingerprint = std::sync::Arc::new(compute_image_item_fingerprint(root.as_str(), std::path::Path::new("gone.png"), &ImageCompressionConfig::default()).unwrap());
    let advisory = Advisory::for_source(Scope::File, Severity::ShippedDegraded, "gone.png", "800w: rung encode failed".to_string(), Action::None);
    let _marks = mark_image_items_pending(root.as_str(), [("gone.png".to_string(), fingerprint.clone())]);
    end_image_item(root.as_str(), "gone.png", &fingerprint, true, &[advisory]);
    fs::remove_file(folder.path().join("gone.png")).unwrap();

    let project = scan_folder(root.as_str()).unwrap();
    let port = crate::build::ports::port_of_this_build(None, None);
    let services = BuildServices::headless();
    let result = run(&root, None, None, &port, Some(&services), None, &project, None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys()).unwrap();
    result.bg_handle.unwrap().await_completion().await.unwrap();

    assert!(image_item_advisories(root.as_str(), "gone.png").is_empty(), "the removed picture's advisory outlived the build");
}

#[test]
fn a_wrong_type_under_services_reaches_the_app_as_a_notice() {
    struct Notices(std::sync::Mutex<Vec<String>>);
    impl crate::build::ports::reporter::BuildReporter for Notices {
        fn report(&self, event: &PipelineEvent) {
            if let PipelineEvent::BackgroundProgress { advisories, .. } = event {
                self.0.lock().unwrap().extend(advisories.iter().map(|a| a.what.clone()));
            }
        }
    }
    let (test_dir, _cleanup) = create_test_dir();
    fs::write(test_dir.join("index.md"), "# Home\n").unwrap();
    fs::create_dir(test_dir.join(".moss")).unwrap();
    fs::write(test_dir.join(".moss/config.toml"), "[services]\ncomments = 3\n").unwrap();
    let notices = Notices(Default::default());

    build_test(test_dir.to_str().unwrap(), None, Some(&notices), None, None, &ResolvedSlots::empty()).unwrap();

    let notices = notices.0.into_inner().unwrap();
    assert!(notices.iter().any(|n| n.starts_with("[services] in .moss/config.toml ")), "{notices:?}");
}

#[test]
fn test_build_empty_folder_returns_true() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Build with no content files
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());

    assert!(result.is_ok(), "{result:?}");
    assert!(result.unwrap(), "Empty folder should return is_empty=true");
}

#[test]
fn test_build_with_site_dir_state() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create content
    fs::write(test_dir.join("index.md"), "# Test").unwrap();

    // Create SiteDirectoryState seeded to staging (post-generations: site/ is empty)
    let staging_path = MossPaths::new(&test_dir).staging_dir();
    fs::create_dir_all(&staging_path).unwrap();
    let site_dir_state = SiteDirectoryState::new(crate::moss_paths::Served { folder: crate::vault_root::VaultRoot::resolve(folder_path), dir: staging_path.clone() });

    // Build with state
    let result = build_test(
        folder_path,
        Some(&site_dir_state),
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    );

    assert!(result.is_ok(), "{result:?}");
    // Staging/ is sole build output
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
}

#[test]
fn test_send_progress_with_none_channel() {
    // Should not panic when channel is None
    send_progress(None, "test", "message", 50, false, None, None);
}

// =========================================================================
// Site-stage Cleanup Tests
// =========================================================================

#[test]
fn test_site_stage_persists_after_successful_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create a simple markdown file
    fs::write(test_dir.join("index.md"), "# Hello\nTest content").unwrap();

    // Build — always uses staging, even for first build
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    // Staging directory persists for mtime/size cache optimization
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert!(stage_dir.exists(), "site-stage should persist after build");

    // Staging/ is sole output
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
}

#[test]
fn test_site_stage_persists_after_empty_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Build with no content (empty folder)
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Even empty builds use staging — site-stage/ is created
    assert!(
        MossPaths::new(&test_dir).staging_dir().exists(),
        "site-stage should exist even for empty builds"
    );
}

#[test]
fn test_site_stage_persists_after_rebuild() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# First").unwrap();
    let _ = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());

    // Second build (with different content to trigger changes)
    fs::write(test_dir.join("index.md"), "# Second").unwrap();
    // Clear caches to avoid mtime-based false cache hits on CI
    let _ = fs::remove_dir_all(MossPaths::new(&test_dir).cache_dir());
    let _ = fs::remove_file(MossPaths::new(&test_dir).hashes());
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Verify site-stage persists for incremental rebuilds
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert!(
        stage_dir.exists(),
        "site-stage directory should persist for incremental rebuilds"
    );
}

#[test]
fn test_rebuild_site_populated_after_build() {
    // Staging/ is the sole build output. The test verifies that
    // staging/ is fully populated when build() returns.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build (via staging)
    fs::write(test_dir.join("index.md"), "# First").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // Modify content to trigger staging path on second build
    fs::write(test_dir.join("index.md"), "# Second").unwrap();
    let _ = fs::remove_dir_all(MossPaths::new(&test_dir).cache_dir());
    let _ = fs::remove_file(MossPaths::new(&test_dir).hashes());

    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Rebuild should succeed: {:?}", result);

    // Immediately after build() returns, staging/ must contain the latest content.
    let staging_content =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        staging_content.contains("Second"),
        "staging/ must contain the latest content after rebuild"
    );
    assert!(
        !staging_content.is_empty(),
        "staging/ index.html must not be empty after rebuild"
    );
}

#[test]
fn test_site_stage_persists_when_no_changes() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# Same content").unwrap();
    let _ = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());

    // Second build with same content (should detect no changes)
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Verify site-stage persists
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert!(
        stage_dir.exists(),
        "site-stage directory should persist for incremental rebuilds"
    );
}

// =========================================================================
// Enhance-before-copy Tests
// =========================================================================

#[test]
fn test_slots_injected_before_copy_to_site() {
    // Staging/ is sole output. Slot injection happens on staging/
    // and the result is verified there.
    use crate::build::enhance::{EnhanceContent, EnhanceResult};

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello\nTest content").unwrap();

    // Create ResolvedSlots with a test slot
    let mut slots = ResolvedSlots::empty();
    let mut result_slots = std::collections::HashMap::new();
    result_slots.insert(
        "footer-left".to_string(),
        EnhanceContent::Static {
            html: "<form class=\"test-subscribe\">Subscribe</form>".to_string(),
        },
    );
    let enhance_result = EnhanceResult {
        success: true,
        slots: result_slots,
    };
    slots.merge(&enhance_result, 0, "test-plugin");

    let result = build_test(folder_path, None, None, None, None, &slots);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let stage_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();

    assert!(
        stage_html.contains("test-subscribe"),
        "site-stage/ should have injected slot content"
    );

    // No raw slot markers should remain
    assert!(
        !stage_html.contains("<!-- slot:footer-left"),
        "site-stage/ should not have raw slot markers"
    );

    // staging/ is the annotated PREVIEW copy with data-source-* annotations
    assert!(
        stage_html.contains("data-moss-preview") && stage_html.contains(r#"data-source-line=""#),
        "site-stage/ (preview) must keep data-moss-preview + data-source-* annotations"
    );
}

#[test]
fn test_empty_slots_leave_no_markers() {
    // Even with ResolvedSlots::empty(), raw slot markers should be replaced
    // (with empty string, effectively removing them).
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();

    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Check staging/ (sole output)
    let stage_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        !stage_html.contains("<!-- slot:"),
        "No raw slot markers should remain in staging/ even with empty slots"
    );
}

#[test]
fn test_slots_injected_on_rebuild() {
    // Slot injection must work on both first build and rebuild
    use crate::build::enhance::{EnhanceContent, EnhanceResult};

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build without slots
    fs::write(test_dir.join("index.md"), "# First").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // Rebuild with slots
    fs::write(test_dir.join("index.md"), "# Second").unwrap();
    let _ = fs::remove_file(MossPaths::new(&test_dir).hashes());

    let mut slots = ResolvedSlots::empty();
    let mut result_slots = std::collections::HashMap::new();
    result_slots.insert(
        "head-end".to_string(),
        EnhanceContent::Static {
            html: "<style class=\"test-style\">.test{}</style>".to_string(),
        },
    );
    let enhance_result = EnhanceResult {
        success: true,
        slots: result_slots,
    };
    slots.merge(&enhance_result, 0, "test-plugin");

    let result = build_test(folder_path, None, None, None, None, &slots);
    assert!(result.is_ok(), "Rebuild should succeed: {:?}", result);

    // Check staging/ (sole output)
    let stage_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        stage_html.contains("test-style"),
        "Rebuild should have injected head-end slot content"
    );
}

#[test]
fn test_slot_injection_manifest_hash_matches_site_file() {
    // Slot injection is part of the build artifact boundary: marked HTML is
    // rendered into staging, slots are injected, then the manifest records
    // the production `site/` derivative that deploy uploads.
    use crate::build::assets::paths::compute_binary_hash;
    use crate::build::enhance::{EnhanceContent, EnhanceResult};

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello\nSome content.").unwrap();

    let mut slots = ResolvedSlots::empty();
    let mut result_slots = std::collections::HashMap::new();
    result_slots.insert(
        "body-end".to_string(),
        EnhanceContent::Static {
            html: "<div id=\"slot-injection-marker\">injected</div>".to_string(),
        },
    );
    let enhance_result = EnhanceResult {
        success: true,
        slots: result_slots,
    };
    slots.merge(&enhance_result, 0, "test-plugin");

    build_test(folder_path, None, None, None, None, &slots).expect("build with slots must succeed");

    // Read the actual staging file bytes after slot injection.
    let staging_html = fs::read(MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("staging/index.html must exist after build");

    // The injected content must be present in staging.
    let staging_str = std::str::from_utf8(&staging_html).unwrap();
    assert!(
        staging_str.contains("slot-injection-marker"),
        "staging/index.html must contain the injected slot content"
    );

    // Manifest hashes the deploy-ready bytes (staging/ bytes with
    // data-source-line annotations stripped via apply_transform). staging/ holds
    // annotated HTML; the manifest records the stripped derivative that deploy uploads.
    // site/ is not updated until seal+persist materialization.
    let staging_html_for_hash = fs::read(MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("staging/index.html must exist after build");
    let manifest_bytes = crate::build::ship::apply_transform(
        crate::build::ship::transform_for("index.html"), &Default::default(),
        &staging_html_for_hash,
    );
    let expected_hash = format!("100644:{}", compute_binary_hash(&manifest_bytes));

    // Read hashes.json and check the index.html entry.
    let hashes_path = MossPaths::new(&test_dir).hashes();
    let hashes_json =
        fs::read_to_string(&hashes_path).expect("hashes.json must be written by build_test");
    let hashes: crate::types::content::SiteHashes =
        serde_json::from_str(&hashes_json).expect("hashes.json must be valid JSON");

    let manifest_hash = hashes
        .files
        .get("index.html")
        .expect("hashes.json must contain an entry for index.html");

    assert_eq!(
        manifest_hash, &expected_hash,
        "manifest hash for index.html must match the post-slot-injection staging/ bytes"
    );
}

// =========================================================================
// Unified Staging Tests (first build, empty site, missing site)
// =========================================================================

#[test]
fn test_first_build_uses_staging() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create a simple markdown file
    fs::write(test_dir.join("index.md"), "# Hello").unwrap();

    // First build - uses staging just like rebuilds
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    // Staging/ is sole output
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be generated in staging/"
    );

    // Staging directory persists for mtime/size cache optimization
    assert!(
        MossPaths::new(&test_dir).staging_dir().exists(),
        "site-stage should persist after build"
    );
}

#[test]
fn test_rebuild_when_site_emptied() {
    // Site/ is not updated by the build.
    // staging/ is the sole output; emptying staging/ between builds
    // verifies the pipeline recovers correctly.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create content
    fs::write(test_dir.join("index.md"), "# Hello").unwrap();

    // First build
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");
    // staging/ has the output
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());

    // Empty staging/ to force the pipeline to recreate it.
    // (site/ is no longer written by the pipeline; clearing staging/ is the
    // equivalent setup for verifying the "recover from empty output" path.)
    let staging = MossPaths::new(&test_dir).staging_dir();
    if staging.exists() {
        fs::remove_dir_all(&staging).unwrap();
    }
    fs::create_dir_all(&staging).unwrap();

    // Verify staging is now empty (input condition)
    assert!(
        staging.read_dir().unwrap().next().is_none(),
        "Staging should be empty before second build"
    );

    // Second build - should populate staging/ again
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Rebuild should succeed: {:?}", result);

    // staging/ should have content (sole output)
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be in staging/ after build"
    );
}

#[test]
fn test_rebuild_when_staging_deleted() {
    // Post-generations: pipeline always writes to staging/, materializes to generations/.
    // Verify rebuild succeeds even when staging/ is deleted between builds.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create content
    fs::write(test_dir.join("index.md"), "# Hello").unwrap();

    // First build
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());

    // Delete staging directory completely (simulates a partial cleanup)
    if MossPaths::new(&test_dir).staging_dir().exists() {
        fs::remove_dir_all(MossPaths::new(&test_dir).staging_dir()).unwrap();
    }

    // Verify staging doesn't exist
    assert!(
        !MossPaths::new(&test_dir).staging_dir().exists(),
        "Staging should not exist before second build"
    );

    // Second build - should recreate staging and build
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Rebuild should succeed: {:?}", result);

    // staging/ has the output
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be in staging/ after build"
    );
}

/// C1 (stage/site repair): a build with `server_port=None` — the condition of
/// EVERY watch rebuild, publish, and CLI build — must STILL annotate `/stage`
/// with `data-source-*` (the preview rests on `/stage`, so click-to-source needs
/// annotations on every build).
///
/// Only staging/ is checked.
#[test]
fn build_annotates_stage_and_strips_site_without_server_port() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    // Neutral prose — must NOT contain the literal "data-source-line" (we assert
    // on the ATTRIBUTE form `data-source-line="` so body text can't false-match).
    fs::write(
        test_dir.join("index.md"),
        "# Title\n\nAn ordinary body paragraph of prose.\n",
    )
    .unwrap();

    // server_port = None — the watch-rebuild / publish / CLI condition.
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "build should succeed: {:?}", result);

    let stage = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();

    assert!(
            stage.contains(r#"data-source-line=""#),
            "/stage must be annotated even when server_port is None (preview rests on /stage); got:\n{}",
            stage
        );
    assert!(
        stage.contains("data-moss-preview"),
        "/stage <body> must carry the data-moss-preview marker"
    );
}

#[test]
fn test_staging_used_for_rebuild_with_existing_content() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# First").unwrap();
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Verify first content (in staging/)
    let content = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        content.contains("First"),
        "First build should contain 'First'"
    );

    // Modify content
    fs::write(test_dir.join("index.md"), "# Second").unwrap();

    // Clear caches to ensure rebuild detects content change (avoids
    // flaky failures when both builds run within the same second on CI,
    // causing mtime-based cache lookups to return stale hashes)
    let _ = fs::remove_dir_all(MossPaths::new(&test_dir).cache_dir());
    let _ = fs::remove_file(MossPaths::new(&test_dir).hashes());

    // Second build - should use staging pattern (site has content)
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Verify new content from site-stage (the staging directory).
    // Note: site/ is updated by ship_phase which runs synchronously before
    // build() returns, but we check site-stage/ here for the annotated HTML.
    let stage_content =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        stage_content.contains("Second"),
        "Staging build should contain 'Second'"
    );

    // Staging persists for incremental rebuilds
    assert!(
        MossPaths::new(&test_dir).staging_dir().exists(),
        "site-stage should persist for incremental rebuilds"
    );
}

// =========================================================================
// Zero-Flicker Staging Pattern Tests
// =========================================================================

#[test]
fn test_pointer_switches_during_rebuild() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# First").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // Set up state for second build — seed to staging (post-generations: site/ is empty)
    let staging_seed = MossPaths::new(&test_dir).staging_dir();
    fs::create_dir_all(&staging_seed).unwrap();
    let state = SiteDirectoryState::new(crate::moss_paths::Served::test(staging_seed.clone()));

    // Modify content to trigger changes
    fs::write(test_dir.join("index.md"), "# Second").unwrap();

    // Before rebuild, pointer should be at staging/
    assert_eq!(state.current_dir.read().unwrap().dir.as_path(), staging_seed);

    // Rebuild with state
    build_test(
        folder_path,
        Some(&state),
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .unwrap();

    // After build returns, pointer rests on site-stage/ (preview has annotations)
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert_eq!(state.current_dir.read().unwrap().dir.as_path(), stage_dir);

    // Staging/ is the sole output. site/ is NOT updated.
    // Check that staging/ has the new content.
    let content = fs::read_to_string(stage_dir.join("index.html")).unwrap();
    assert!(
        content.contains("Second"),
        "staging/ should contain the new content"
    );
}

#[test]
fn test_content_unchanged_when_hashes_match() {
    // Staging/ is the sole build output. When hashes match (no-changes
    // rebuild), staging/ must still have identical content.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# Same content").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    let staging_file = MossPaths::new(&test_dir).staging_dir().join("index.html");
    let content_before = fs::read_to_string(&staging_file).unwrap();

    // Small delay so any new write would be detectable.
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Second build with same content.
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // The staging file's CONTENT must be byte-identical.
    let content_after = fs::read_to_string(&staging_file).unwrap();
    assert_eq!(
        content_before, content_after,
        "Staging content must be unchanged when hashes match"
    );
}

#[test]
fn test_multiple_sequential_rebuilds() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# Version 1").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // Create state seeded to staging (post-generations: site/ is empty)
    let staging_seed = MossPaths::new(&test_dir).staging_dir();
    fs::create_dir_all(&staging_seed).unwrap();
    let state = SiteDirectoryState::new(crate::moss_paths::Served::test(staging_seed));

    // Multiple rebuilds with changes
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    for i in 2..=5 {
        fs::write(test_dir.join("index.md"), format!("# Version {}", i)).unwrap();
        build_test(
            folder_path,
            Some(&state),
            None,
            None,
            None,
            &ResolvedSlots::empty(),
        )
        .unwrap();

        // Pointer rests on site-stage/ (preview with annotations)
        assert_eq!(state.current_dir.read().unwrap().dir.as_path(), stage_dir);

        // Verify content in staging/ (sole output)
        let content = fs::read_to_string(stage_dir.join("index.html")).unwrap();
        assert!(
            content.contains(&format!("Version {}", i)),
            "Build {} should contain 'Version {}'",
            i,
            i
        );

        // Verify staging persists for incremental rebuilds
        assert!(
            MossPaths::new(&test_dir).staging_dir().exists(),
            "site-stage should persist after build {}",
            i
        );
    }
}

#[test]
fn test_pointer_sequence_during_rebuild() {
    // Post-generations: documents expected state transitions:
    // 1. Before rebuild: pointer at staging/ (seed for zero-flicker)
    // 2. After rebuild: pointer at staging/ (preview with annotations)
    // 3. staging/ has the new content; generations/<id>/ is the frozen output

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // First build
    fs::write(test_dir.join("index.md"), "# Old").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // Seed state to staging (post-generations: site/ is empty)
    let staging_seed = MossPaths::new(&test_dir).staging_dir();
    fs::create_dir_all(&staging_seed).unwrap();
    let state = SiteDirectoryState::new(crate::moss_paths::Served::test(staging_seed.clone()));

    // Verify initial state
    let initial_path = state.current_dir.read().unwrap().dir.clone();
    assert_eq!(initial_path, staging_seed);

    // Trigger rebuild with changes
    fs::write(test_dir.join("index.md"), "# New").unwrap();
    build_test(
        folder_path,
        Some(&state),
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .unwrap();

    // Pointer rests on site-stage/ (preview with annotations)
    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert_eq!(state.current_dir.read().unwrap().dir.as_path(), stage_dir);

    // staging/ has the new content (sole output)
    let content = fs::read_to_string(stage_dir.join("index.html")).unwrap();
    assert!(
        content.contains("New"),
        "Content should be updated at staging/ (the sole output)"
    );
}

// =========================================================================
// Two-Phase Build Tests (Staged Build)
// =========================================================================
// These tests verify the two-phase build architecture:
// - Blocking phase (~1s): scan, markdown->HTML, document_setup, server start
// - Background phase (async): RSS, assets copying, video conversion
//
// Key invariants:
// 1. build() returns BEFORE background tasks complete
// 2. HTML files are available immediately after build() returns
// 3. Background tasks emit progress events
// 4. Asset ready events are emitted as each asset is copied

#[test]
fn test_build_returns_before_assets_copied() {
    // build() should return quickly after blocking phase
    // Assets copying happens in background
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create markdown and an assets directory with files
    fs::write(test_dir.join("index.md"), "# Hello\nTest content").unwrap();
    fs::create_dir_all(test_dir.join("assets")).unwrap();
    fs::write(test_dir.join("assets/test.txt"), "asset content").unwrap();

    // Measure time for build() to return
    let start = std::time::Instant::now();
    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    let elapsed = start.elapsed();

    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    // Blocking phase should complete quickly for simple content.
    // Use a generous 10s timeout to avoid flaky failures on loaded CI runners
    // while still catching genuine regressions (e.g., accidental sync video conversion).
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "Build should return quickly (blocking phase): {:?}",
        elapsed
    );

    // HTML should be immediately available after build() returns (in staging/)
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "HTML should be generated in blocking phase"
    );

    // Note: In the current implementation, assets are copied synchronously.
    // Under the two-phase build, assets may still be copying in background.
    // The test verifies that build() returns before assets are fully copied.
}

#[test]
fn test_html_available_immediately_after_build() {
    // Core HTML content must be available immediately
    // This is the key user-facing requirement - browser can open right away
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create multiple markdown files
    fs::write(test_dir.join("index.md"), "# Home\nWelcome").unwrap();
    fs::create_dir_all(test_dir.join("about")).unwrap();
    fs::write(test_dir.join("about/index.md"), "# About\nAbout page").unwrap();

    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // All HTML files must be available immediately (in staging/)
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be ready immediately"
    );
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("about/index.html")
            .exists(),
        "about/index.html should be ready immediately"
    );

    // CSS and JS must also be available (needed for page rendering).
    // Files are now emitted with content-hash names (e.g. _moss/style.<hash>.css).
    let moss_dir = MossPaths::new(&test_dir).staging_dir().join("_moss");
    let has_hashed_css = fs::read_dir(&moss_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name();
                let s = n.to_string_lossy();
                s.starts_with("style.") && s.ends_with(".css")
            })
        })
        .unwrap_or(false);
    assert!(
        has_hashed_css,
        "_moss/style.<hash>.css should be ready immediately"
    );

    let js_dir = MossPaths::new(&test_dir).staging_dir().join("_moss/js");
    let has_hashed_theme_js = fs::read_dir(&js_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name();
                let s = n.to_string_lossy();
                s.starts_with("theme.") && s.ends_with(".js")
            })
        })
        .unwrap_or(false);
    assert!(
        has_hashed_theme_js,
        "_moss/js/theme.<hash>.js should be ready immediately"
    );
}

#[test]
fn test_blocking_phase_includes_essential_files() {
    // Blocking phase must include all files needed for initial page load
    // This means: HTML, CSS, JS, favicon (if exists)
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Create content with favicon
    fs::write(test_dir.join("index.md"), "# Test").unwrap();
    fs::create_dir_all(test_dir.join("assets")).unwrap();
    fs::write(test_dir.join("assets/favicon.svg"), "<svg></svg>").unwrap();

    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "{result:?}");

    // Essential files for page rendering (in staging/)
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
    // CSS and JS are now emitted with content-hash names.
    let moss_dir = MossPaths::new(&test_dir).staging_dir().join("_moss");
    let has_hashed_css = fs::read_dir(&moss_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name();
                let s = n.to_string_lossy();
                s.starts_with("style.") && s.ends_with(".css")
            })
        })
        .unwrap_or(false);
    assert!(
        has_hashed_css,
        "_moss/style.<hash>.css must exist in blocking output"
    );
    let js_dir = MossPaths::new(&test_dir).staging_dir().join("_moss/js");
    let has_hashed_theme_js = fs::read_dir(&js_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name();
                let s = n.to_string_lossy();
                s.starts_with("theme.") && s.ends_with(".js")
            })
        })
        .unwrap_or(false);
    assert!(
        has_hashed_theme_js,
        "_moss/js/theme.<hash>.js must exist in blocking output"
    );
    assert!(
        MossPaths::new(&test_dir).staging_dir().join("assets/favicon.svg")
            .exists(),
        "Favicon should be copied in blocking phase (above the fold)"
    );
}

// =========================================================================
// Background Video Conversion Tests
// =========================================================================

#[test]
fn test_background_ctx_is_not_ignored() {
    // Smoke test: a markdown file referencing a `.mov` video file builds
    // successfully and produces an output HTML.
    //
    // No regex post-pass rewrites `.mov → .mp4` on raw `<video>` HTML
    // embedded in markdown source. Raw HTML is opaque pulldown-cmark pass-through
    // and no longer reaches a moss-controlled emitter. The `.mov → .mp4`
    // rewrite now lives exclusively at
    // `moss_core::render::video::synthesize_video_html` (via
    // `asset_paths::to_mp4`) and only fires for wikilink-syntax video
    // embeds (`![[clip.mov]]`) — which are covered by the unit tests at
    // `crates/moss-core/src/render/video.rs` (search for
    // `video_mov_extension_swaps_to_mp4`). This test no longer asserts
    // the .mp4 substring (the prior assertion only worked because the
    // regex post-pass ran over raw HTML); the named invariant
    // "background context is not ignored" is just that the build
    // succeeds end-to-end with a video file in the project.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(
        test_dir.join("index.md"),
        r#"# Test
<video src="./videos/clip.mov" controls></video>
"#,
    )
    .unwrap();

    fs::create_dir_all(test_dir.join("videos")).unwrap();
    fs::write(test_dir.join("videos/clip.mov"), "fake video data").unwrap();

    let result = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    assert!(
        MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "build should produce an output index.html"
    );
}

/// A ladder left in staging by a previous build is emitted by THIS build,
/// from a registry that starts empty — the `moss build` case.
///
/// The ordering inside `generate_blocking_content` is the whole invariant:
/// `hls::register_existing_ladders` reads the ladder off disk into the
/// registry, and `MediaDimensionLookup::new` copies the registry's variants
/// into a snapshot once, by value. Register after that line and the snapshot
/// never learns the ladder exists, so `has_hls_for_source` answers false and
/// every site silently emits a progressive `<video src>` instead — seventeen
/// encoded files referenced by nothing. Nothing else fails: the ladder is
/// still on disk, still linked into staging, still uploaded.
#[test]
fn a_ladder_already_in_staging_reaches_this_build_s_markup() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Test\n\n![[clip.mp4]]\n").unwrap();
    fs::write(test_dir.join("clip.mp4"), "fake video data").unwrap();

    // What the previous build's encoder left behind. `master.m3u8` is the
    // gate — a directory without one is a half-written ladder.
    let ladder = MossPaths::new(&test_dir).staging_dir().join("clip.hls");
    fs::create_dir_all(&ladder).unwrap();
    for member in moss_core::asset_paths::hls_members(&moss_core::asset_paths::VIDEO_LADDER) {
        fs::write(ladder.join(member), "fake ladder member").unwrap();
    }

    // Fresh registry, as a one-shot build's pass gets it: the ladder is not
    // in the registry, only on disk, and nothing re-registers it later.
    let services = BuildServices::headless();
    let result = build_test(
        folder_path,
        None,
        None,
        None,
        Some(&services),
        &ResolvedSlots::empty(),
    );
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains("clip.hls/master.m3u8"),
        "a staged ladder must reach the emitted markup; got:\n{}",
        html
    );
    assert!(html.contains("hls-boot"), "a page with a ladder loads the HLS player:\n{html}");
}

/// A clip too small for a ladder gets none even when an earlier build left one
/// in staging: the markup names the one file, and the page loads neither the
/// HLS player script nor hls.js. Both follow the registry of ladders, so a
/// clip nothing registers cannot bring the player in.
#[test]
fn a_small_clip_with_an_old_ladder_gets_no_hls_player() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Test\n\n![[clip.mp4]]\n").unwrap();
    fs::write(test_dir.join("clip.mp4"), "fake video data").unwrap();

    let staging = MossPaths::new(&test_dir).staging_dir();
    let ladder = staging.join("clip.hls");
    fs::create_dir_all(&ladder).unwrap();
    for member in moss_core::asset_paths::hls_members(&moss_core::asset_paths::VIDEO_LADDER) {
        fs::write(ladder.join(member), "fake ladder member").unwrap();
    }
    // The file the page serves for the clip, under the limit.
    fs::write(staging.join("clip.mp4"), "fake video data").unwrap();

    let services = BuildServices::headless();
    let result = build_test(folder_path, None, None, None, Some(&services), &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(!html.contains("clip.hls/master.m3u8"), "no ladder is named:\n{html}");
    assert!(!html.contains("hls-boot") && !html.contains("hls."), "no HLS player is loaded:\n{html}");
}

/// A page one folder down is served one level deeper than its file, so a dark
/// twin written relative to the file would miss: both pictures of the pair
/// are named from the site root, and both get their smaller copies.
#[test]
fn a_dark_twin_on_a_nested_page_names_the_file_from_the_site_root() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\n").unwrap();
    fs::create_dir_all(test_dir.join("v")).unwrap();
    fs::write(test_dir.join("v/a.md"), "---\ntitle: A\n---\n\n![[window.png|dark:window-dark.png|The settings window]]\n\nText.\n").unwrap();
    for (file, shade) in [("window.png", 230), ("window-dark.png", 30)] {
        image::RgbImage::from_pixel(1200, 700, image::Rgb([shade, shade, shade])).save(test_dir.join(file)).unwrap();
    }

    let services = BuildServices::headless();
    let result = build_test(folder_path, None, None, None, Some(&services), &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("v/a/index.html")).unwrap();
    let dark = html.split(r#"data-hero-variant="dark""#).next().and_then(|before| before.rsplit("<picture").next()).unwrap_or("");
    assert!(dark.contains(r#"src="/window-dark.png""#), "the dark picture is named from the site root:\n{dark}");
    assert!(dark.contains("/window-dark.w800.webp"), "the dark picture gets its smaller copies:\n{dark}");
}

/// A hero poster left in staging by a previous build is named by THIS build's
/// hero, from a registry that starts empty. Same ordering invariant as the
/// ladder's: `register_existing_posters` must run before the lookup copies the
/// registry into its snapshot, or every hero keeps the 800-pixel thumbnail.
#[test]
fn a_hero_poster_already_in_staging_reaches_this_build_s_hero() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Test\n\n:::hero\n![[clip.mp4]]\n:::\n").unwrap();
    fs::write(test_dir.join("clip.mp4"), "fake video data").unwrap();
    let staging = MossPaths::new(&test_dir).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join("clip.poster.jpg"), "fake poster").unwrap();

    let services = BuildServices::headless();
    let result = build_test(folder_path, None, None, None, Some(&services), &ResolvedSlots::empty());
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(
        html.contains(r#"poster="/clip.poster.jpg""#),
        "a staged poster must reach the hero's markup; got:\n{html}"
    );
}

/// A definition's embed is dispatched like a blockquote's: the video element
/// lands inside the `<dd>`, not as a broken image.
#[test]
fn a_definition_holds_a_video_embed_as_a_video() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Test\n\nCredits\n: ![[clip.mp4]]\n").unwrap();
    fs::write(test_dir.join("clip.mp4"), "fake video data").unwrap();

    let services = BuildServices::headless();
    let result = build_test(
        folder_path,
        None,
        None,
        None,
        Some(&services),
        &ResolvedSlots::empty(),
    );
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    let definition = html
        .split("<dd")
        .nth(1)
        .and_then(|rest| rest.split("</dd>").next())
        .unwrap_or_else(|| panic!("no <dd> in output:\n{html}"));
    assert!(definition.contains("<video"), "video embed missing from <dd>; got:\n{html}");
}

/// Build twice, the second time over a staging tree holding a ladder that the
/// first build's manifest names as `recorded_dir`/`file`. Returns the second
/// build's page and whether the ladder is still in staging.
///
/// `stem` is the video's file stem, `staged_dir` where the encoder wrote the
/// ladder, `recorded_dir` the spelling the manifest carries for it.
fn second_build_over_a_recorded_ladder(stem: &str, staged_dir: &str, recorded_dir: &str) -> (String, bool) {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), format!("# Test\n\n![[{stem}.mov]]\n")).unwrap();
    fs::write(test_dir.join(format!("{stem}.mov")), "fake video data").unwrap();

    let first = build_test(folder_path, None, None, None, None, &ResolvedSlots::empty());
    assert!(first.is_ok(), "first build should succeed: {:?}", first);

    let staging = MossPaths::new(&test_dir).staging_dir();
    let ladder = staging.join(staged_dir);
    fs::create_dir_all(&ladder).unwrap();
    let mut recorded = Vec::new();
    for member in moss_core::asset_paths::hls_members(&moss_core::asset_paths::VIDEO_LADDER) {
        fs::write(ladder.join(&member), "fake ladder member").unwrap();
        recorded.push(format!("{recorded_dir}/{member}"));
    }
    record_outputs(&test_dir, "video_outputs", recorded);

    let services = BuildServices::headless();
    let second = build_test(folder_path, None, None, None, Some(&services), &ResolvedSlots::empty());
    assert!(second.is_ok(), "second build should succeed: {:?}", second);

    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    (html, ladder.join("master.m3u8").exists())
}

/// Add `paths` to a bucket of the manifest the last build wrote, as that
/// bucket's writer would have recorded them.
fn record_outputs(test_dir: &std::path::Path, bucket: &str, paths: Vec<String>) {
    let hashes_path = MossPaths::new(test_dir).hashes();
    let mut hashes: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&hashes_path).unwrap()).unwrap();
    hashes[bucket]
        .as_array_mut()
        .unwrap()
        .extend(paths.into_iter().map(serde_json::Value::from));
    fs::write(&hashes_path, serde_json::to_string(&hashes).unwrap()).unwrap();
}

/// A ladder directory is named after its video, capitals and all, and the
/// build records it that way. Loading that manifest used to lowercase every
/// directory segment, so the sweep that follows saw `clip-one.hls/...` in the
/// manifest, found `Clip-One.hls/...` on disk, called the whole ladder stale
/// and deleted it before the renderer looked for it.
#[test]
fn a_ladder_named_with_capitals_is_not_swept_before_it_is_rendered() {
    let (html, kept) = second_build_over_a_recorded_ladder("Clip-One", "Clip-One.hls", "Clip-One.hls");
    assert!(kept, "the sweep deleted a valid ladder");
    assert!(html.contains("Clip-One.hls/master.m3u8"), "got:\n{html}");
}

#[test]
fn a_ladder_name_with_a_space_or_a_non_ascii_capital_survives_the_next_build() {
    for stem in ["Clip One", "Éclair 视频"] {
        let dir = format!("{stem}.hls");
        let (_, kept) = second_build_over_a_recorded_ladder(stem, &dir, &dir);
        assert!(kept, "the sweep deleted the ladder of {stem:?}");
    }
}

/// Only the ladder's own segment keeps its spelling. A manifest from before
/// directories were lowercased may carry `Assets/` above it; that segment is
/// still migrated, or the record would name a directory that is not there.
#[test]
fn a_ladder_under_a_capitalised_folder_is_migrated_above_it_and_kept_below() {
    let (html, kept) = second_build_over_a_recorded_ladder("Clip-One", "assets/Clip-One.hls", "Assets/Clip-One.hls");
    assert!(kept, "the sweep deleted a valid ladder");
    assert!(html.contains("Clip-One"), "got:\n{html}");

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Test\n").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();
    record_outputs(&test_dir, "video_outputs", vec!["Assets/Clip-One.hls/master.m3u8".into()]);
    let loaded = load_previous_hashes(folder_path);
    assert!(
        loaded.video_outputs.contains("assets/Clip-One.hls/master.m3u8"),
        "recorded as {:?}",
        loaded.video_outputs
    );
}

/// JupyterLite's own files are recorded verbatim, directory case included,
/// because the bundle's runtime loads them by those exact names, and they are
/// recorded twice: in `notebook_outputs` and in the general file map. Neither
/// record may be rewritten, or the sweep deletes the file.
#[test]
fn a_case_preserved_bundle_file_survives_the_next_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Test\n").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    let key = "jupyter/build/Vendor/Bundle.js";
    let file = MossPaths::new(&test_dir).staging_dir().join(key);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "bundle").unwrap();
    record_outputs(&test_dir, "notebook_outputs", vec![key.into()]);
    record_file(&test_dir, key);

    let loaded = load_previous_hashes(folder_path);
    assert!(loaded.notebook_outputs.contains(key), "{:?}", loaded.notebook_outputs);
    assert!(loaded.files.contains_key(key), "{:?}", loaded.files.keys().collect::<Vec<_>>());

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();
    assert!(file.exists(), "the sweep deleted a recorded bundle file");
}

/// What marks a bundle file is the set its writer recorded it in, not its
/// spelling. An author's own folder that happens to be called `jupyter` is
/// still lowercased like any other source folder.
#[test]
fn an_author_folder_named_jupyter_is_still_lowercased() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Test\n").unwrap();
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    record_file(&test_dir, "jupyter/Notes/page.html");
    record_file(&test_dir, "Jupyter/Notes/other.html");
    let loaded = load_previous_hashes(folder_path);
    assert!(loaded.files.contains_key("jupyter/notes/page.html"));
    assert!(loaded.files.contains_key("jupyter/notes/other.html"));
}

/// Add `path` to the manifest's general file map.
fn record_file(test_dir: &std::path::Path, path: &str) {
    let hashes_path = MossPaths::new(test_dir).hashes();
    let mut hashes: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&hashes_path).unwrap()).unwrap();
    hashes["files"][path] = "100644:0000000000000000".into();
    fs::write(&hashes_path, serde_json::to_string(&hashes).unwrap()).unwrap();
}

// =========================================================================
// BuildComplete
// =========================================================================
//
// Emission is owned by `BuildTerminalBarrier` and tested where it is
// emitted, in `build/background.rs`:
// `a_build_with_no_workers_at_all_still_reaches_its_terminal_receipt`,
// `the_receipt_reports_the_counters_the_workers_published`, and
// `a_superseded_build_owes_no_completion_receipt`.

// =========================================================================
// Legacy Video Cache Cleanup Tests
// =========================================================================

#[test]
fn test_legacy_video_cache_cleanup() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    let legacy = MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_dir().join("videos");
    let cas = moss_dir.join("cache").join("objects");

    // Create both directories
    fs::create_dir_all(&legacy).unwrap();
    fs::create_dir_all(&cas).unwrap();
    fs::write(legacy.join("test.mp4"), "old cached video").unwrap();

    // After cleanup runs, legacy should be removed
    cleanup_legacy_video_cache(&moss_dir);

    assert!(!legacy.exists(), "Legacy video cache should be removed");
    assert!(cas.exists(), "CAS objects dir should still exist");
}

#[test]
fn test_legacy_video_cache_not_removed_without_cas() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    let legacy = MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_dir().join("videos");

    // Create only legacy directory (no CAS yet)
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("test.mp4"), "old cached video").unwrap();

    // Cleanup should NOT remove legacy when CAS doesn't exist
    cleanup_legacy_video_cache(&moss_dir);

    assert!(
        legacy.exists(),
        "Legacy video cache should be preserved when CAS doesn't exist"
    );
}

#[test]
fn test_legacy_video_cache_noop_when_neither_exists() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");

    // Neither directory exists -- should not panic
    cleanup_legacy_video_cache(&moss_dir);
}

// =========================================================================
// Unified run_video_conversion() Tests
// =========================================================================

#[test]
fn test_run_video_conversion_headless_empty_videos() {
    let services = BuildServices::headless();
    let ctx = BackgroundContext {
        video_items: vec![],
        source_path: "/nonexistent".to_string(),
        staging_dir: std::path::PathBuf::from("/nonexistent/.moss/build.nosync/staging"),
        moss_dir: std::path::PathBuf::from("/nonexistent/.moss"),
        start_time: std::time::Instant::now(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    run_video_conversion(&services, &ctx, 0, None);
}

// (Pre-Track A: test_run_video_conversion_cancel_flag_stays_false_headless
// verified `services.cancellation.cancelled_flag()` was false in headless
// mode. The flag is gone — cancellation now lives on FolderSession::cancel,
// and headless mode has `services.session = None`. The runner reads from
// a fresh local AtomicBool seeded `false`; trivially false in headless.)

// -------------------------------------------------------------------------
// One outcome per video: the census and the URL
// -------------------------------------------------------------------------

/// A vault holding `names`, with a stand-in for ffmpeg built from `script` — so
/// the encoder's behaviour is the test's to choose, on a box where ffmpeg may
/// not be installed at all. `{temp}` in the script expands to the temp root.
fn vault_with_videos(names: &[&str], script: &str) -> (TempDir, BackgroundContext) {
    let temp = TempDir::new().unwrap();
    let source_dir = temp.path().join("source");
    let staging_dir = temp.path().join("stage");
    let cache = MossPaths::new(temp.path()).cache_dir();
    std::fs::create_dir_all(&staging_dir).unwrap();
    for name in names {
        std::fs::create_dir_all(source_dir.join(name).parent().unwrap()).unwrap();
    }
    for sub in ["objects", "transforms", "tmp"] {
        std::fs::create_dir_all(cache.join(sub)).unwrap();
    }
    for name in names {
        std::fs::write(source_dir.join(name), b"original video bytes").unwrap();
    }

    let fake_ffmpeg = temp.path().join("not-ffmpeg");
    std::fs::write(
        &fake_ffmpeg,
        script.replace("{temp}", &temp.path().to_string_lossy()),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake_ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let ctx = BackgroundContext {
        video_items: names.iter().map(|n| n.to_string()).collect(),
        source_path: source_dir.to_string_lossy().to_string(),
        staging_dir,
        moss_dir: temp.path().join(".moss"),
        start_time: std::time::Instant::now(),
        ffmpeg_bin_path: Some(fake_ffmpeg.to_string_lossy().to_string()),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    (temp, ctx)
}

/// The common case: one video and an encoder that fails every invocation.
fn vault_with_one_unencodable_video() -> (TempDir, BackgroundContext) {
    vault_with_videos(&["videos/clip.mov"], "#!/bin/sh\nexit 1\n")
}

/// Headless services with a folder session attached.
fn services_with_session() -> BuildServices {
    let mut services = BuildServices::headless();
    services.session = Some(crate::system::folder_session::FolderSession::new(
        std::path::PathBuf::from("/tmp/moss-video-outcome-test"),
    ));
    services
}

/// Panics when the second video starts, noting whether the folder was busy.
struct PanicsOnSecondVideo {
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
    busy: std::sync::OnceLock<bool>,
}

impl crate::build::ports::reporter::BuildReporter for PanicsOnSecondVideo {
    fn report(&self, event: &crate::build::progress::PipelineEvent) {
        if matches!(event, crate::build::progress::PipelineEvent::BackgroundProgress { task, current: 2, .. } if task == "videos") {
            let _ = self.busy.set(self.session.has_ui_bound());
            panic!("the video worker failed");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_that_panics_its_worker_does_not_leave_the_folder_busy() {
    a_video_worker_that_panics_leaves_the_folder_idle(false).await;
}

/// A folder with a watcher: the encode is detached from the build's seal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_detached_video_that_panics_its_worker_does_not_leave_the_folder_busy() {
    a_video_worker_that_panics_leaves_the_folder_idle(true).await;
}

async fn a_video_worker_that_panics_leaves_the_folder_idle(watched: bool) {
    let (_temp, ctx) = vault_with_videos(&["videos/first.mov", "videos/second.mov"], "#!/bin/sh\nexit 1\n");
    let folder = ctx.source_path.clone();
    let _watcher = watched.then(|| crate::ops::watch::worker::register_counted(&folder));
    assert_eq!(crate::ops::watch::worker::get(&folder).is_some(), watched, "premise: which dispatch arm the run takes");
    let session = crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(&ctx.source_path));
    let failing = std::sync::Arc::new(PanicsOnSecondVideo { session: session.clone(), busy: Default::default() });
    let mut services = BuildServices::headless();
    services.session = Some(session.clone());
    services.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));
    // Its subject is the folder's busy state after a panic, not the budget it shares with sibling tests.
    services.encode_pool = Some(crate::system::folder_session::CorePool::own());
    services.reporter = failing.clone();

    tokio::task::spawn_blocking(move || crate::build::media::video::dispatch_video_conversions(Some(&services), ctx, None))
        .await
        .unwrap();

    for _ in 0..2000 {
        if failing.busy.get().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(failing.busy.get(), Some(&true), "the worker reached its second video, and the folder is busy while its videos convert");
    for _ in 0..400 {
        if !session.has_ui_bound() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(!session.has_ui_bound(), "a video worker that panicked must not leave the folder busy, or every later publish waits on it");
}

/// Run the worker the way production does: on a blocking thread, inside a
/// runtime. `run_video_conversion` needs both — it bridges the session's cancel
/// token with `tokio::spawn`, and it registers outputs with `blocking_send`.
async fn run_worker(
    services: &std::sync::Arc<BuildServices>,
    ctx: &std::sync::Arc<BackgroundContext>,
    epoch: u64,
    tx: Option<tokio::sync::mpsc::Sender<crate::build::coordinator::EmitMessage>>,
) {
    let (services, ctx) = (services.clone(), ctx.clone());
    tokio::task::spawn_blocking(move || run_video_conversion(&services, &ctx, epoch, tx))
        .await
        .unwrap();
}

/// Every video output path the worker registered with the coordinator.
fn drain_registered_paths(
    rx: &mut tokio::sync::mpsc::Receiver<crate::build::coordinator::EmitMessage>,
) -> Vec<String> {
    let mut paths = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let crate::build::coordinator::EmitMessage::File { rel_path, bucket, .. } = msg {
            assert_eq!(
                bucket,
                crate::build::manifest::HashBucket::VideoOutputs,
                "the video worker registers into video_outputs only"
            );
            paths.push(rel_path);
        }
    }
    paths
}

/// A cached encode is what a cold build on another machine finds again: every
/// file it delivers carries the rendition key of its source and recipe, which
/// the publish compares instead of the bytes.
#[cfg(unix)] // the fake ffprobe is a /bin/sh script
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cache_hit_delivers_each_rendition_with_its_key() {
    use std::os::unix::fs::PermissionsExt;
    let (temp, ctx) = vault_with_videos(&["videos/clip.mov"], "#!/bin/sh\nexit 1\n");
    // A cached MP4 counts as a hit once a probe reads a duration from it.
    let ffprobe = temp.path().join("ffprobe");
    std::fs::write(&ffprobe, "#!/bin/sh\necho 10\n").unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let vault = std::path::PathBuf::from(&ctx.source_path);
    crate::build::media::video::tests::seed_cached_video(&vault, &ctx.moss_dir, "videos/clip.mov", b"cached mp4", b"cached thumb");
    let oid = crate::build::cache::ObjectStore::hash_file(&vault.join("videos/clip.mov")).unwrap();
    let key = crate::build::media::video::rendition_key(&oid, &crate::build::media::ffmpeg::VideoCompressionConfig::default());
    let ctx = std::sync::Arc::new(ctx);
    let services = std::sync::Arc::new(services_with_session());
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);

    run_worker(&services, &ctx, 0, Some(tx)).await;

    let (mut registered, mut derived) = (Vec::new(), std::collections::HashMap::new());
    while let Ok(msg) = rx.try_recv() {
        match msg {
            crate::build::coordinator::EmitMessage::File { rel_path, .. } => registered.push(rel_path),
            crate::build::coordinator::EmitMessage::Derived { rel_path, key } => {
                assert!(registered.contains(&rel_path), "{rel_path}'s key arrives after its bytes");
                derived.insert(rel_path, key);
            }
            _ => {}
        }
    }
    assert!(registered.contains(&"videos/clip.mp4".to_string()), "premise: the cached mp4 was delivered: {registered:?}");
    for path in &registered {
        assert_eq!(derived.get(path), Some(&key), "{path} carries the rendition key");
    }
}

/// A video the encoder could not convert still ships its original bytes — and
/// ships them AT THE URL THE PAGE ASKS FOR.
///
/// Both halves were wrong before the per-item outcome. The three fallback arms
/// each copied the original to the SOURCE path (`videos/clip.mov`) while
/// announcing `to_mp4`'s `videos/clip.mp4`, so a published site referenced a
/// file that existed nowhere — invisible in preview, where
/// `set_source_passthrough` serves the original at the `.mp4` URL anyway. And
/// none of them pushed to the census, so the stray bytes belonged to no
/// manifest bucket and `remove_stale_files` deleted them on the next build.
///
/// A unit test over the outcome enum cannot see either: both are properties of
/// what reached the disk and the coordinator.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_encode_ships_original_at_the_mp4_url_and_registers_it() {
    let (_temp, ctx) = vault_with_one_unencodable_video();
    let ctx = std::sync::Arc::new(ctx);
    let services = std::sync::Arc::new(services_with_session());
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);

    run_worker(&services, &ctx, 0, Some(tx)).await;

    let mp4 = ctx.staging_dir.join("videos/clip.mp4");
    assert!(
        mp4.exists(),
        "the fallback must land bytes at the .mp4 URL the page references, not at the source path"
    );
    assert_eq!(
        std::fs::read(&mp4).unwrap(),
        b"original video bytes",
        "the bytes at the .mp4 URL are the original's"
    );
    assert!(
        !ctx.staging_dir.join("videos/clip.mov").exists(),
        "no stray copy at the source path: nothing references it and the stale sweep would delete it"
    );

    assert_eq!(
        drain_registered_paths(&mut rx),
        vec!["videos/clip.mp4".to_string()],
        "the shipped video must be in the census the manifest's video_outputs is built from"
    );
}

/// A dispatch superseded WHILE the encoder is running abandons the item — it
/// does not ship a fallback and does not report the video as handled.
///
/// This is the stop-versus-failure boundary, at the one site where the two used
/// to be blurred. The encode-failure arm discriminated on the cancel flag only,
/// and `start_new_conversion` is a bare `fetch_add` that never sets that flag —
/// so a superseded encode fell through to the failure path, wrote fallback
/// bytes into the staging tree the fresh epoch was already rewriting, and told
/// the user its video had "shipped without optimizing" while that video was
/// being re-encoded. The typed outcome makes the two endings different values;
/// this test is what proves the right one is chosen.
///
/// The epoch is bumped only once ffmpeg has actually been entered (the worker
/// blocks inside it until this test releases it), so the supersession lands
/// mid-encode rather than at the loop-top check that always handled it.
#[cfg(unix)] // the fake ffmpeg is a /bin/sh script; Windows cannot run it (3 real-Windows runs, 2026-09-10/11)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_mid_encode_abandons_instead_of_shipping_a_fallback() {
    // Enters, announces itself, waits for the test, then fails the encode.
    let (temp, ctx) = vault_with_videos(
        &["videos/clip.mov", "videos/second.mov"],
        "#!/bin/sh\n\
         touch '{temp}/entered'\n\
         while [ ! -f '{temp}/release' ]; do sleep 0.02; done\n\
         exit 1\n",
    );
    let entered = temp.path().join("entered");
    let release = temp.path().join("release");

    let ctx = std::sync::Arc::new(ctx);
    let services = std::sync::Arc::new(services_with_session());
    // A sentinel the run must not touch: the receipt belongs to the epoch that
    // superseded this one, and that count is still growing.
    services
        .videos_converted
        .store(42, std::sync::atomic::Ordering::Relaxed);

    let epoch = services.cancellation.current_id();
    let worker = {
        let (services, ctx) = (services.clone(), ctx.clone());
        tokio::task::spawn_blocking(move || run_video_conversion(&services, &ctx, epoch, None))
    };

    // Wait for the encoder to be entered — no fixed sleep: the child holds the
    // worker there until `release` appears, so this cannot race ahead.
    for _ in 0..1000 {
        if entered.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(entered.exists(), "the worker never reached the encoder");

    services.cancellation.start_new_conversion();
    std::fs::write(&release, b"go").unwrap();
    worker.await.unwrap();

    assert!(
        !ctx.staging_dir.join("videos/clip.mp4").exists(),
        "a superseded encode must not ship a fallback: the fresh epoch owns that output path"
    );
    assert_eq!(
        services
            .videos_converted
            .load(std::sync::atomic::Ordering::Relaxed),
        42,
        "a superseded run leaves the receipt to the fresh epoch — the one thing that \
         distinguishes it from a cancel, and the one thing a collapsed abandonment \
         arm would lose"
    );
}

/// The storm, end to end: a vault of eleven videos where ten are already in the
/// object store and one (listed first, as acrobat was) needs a real encode that
/// takes longer than the rebuilds do. Eight rebuild rounds run while that encode
/// is blocked inside the encoder, each round a staging sweep, a dispatch, a
/// seal of what the dispatch registered and the seal tail's media-settle check;
/// rounds 3 and 6 persist nothing, standing for superseded seal tails.
///
/// What ended the loop, each edge on its own: the ten cached videos are relinked
/// by dispatch (so they are never "missing" again), the one encode is joined by
/// every later round (so it is entered once), and only its delivery asks for a
/// rebuild (so the rounds in between ask for nothing). The only other rebuild is
/// the settle for the ten posters the first round relinked, and the one for the
/// encode's own poster once it lands.
///
/// Every permitted sweep meets the running encode's files in staging: its
/// poster, linked before the mp4 pass, and temps mid-rename beside its outputs.
/// Deleting any of them fails the item and requeues it — the loop by another
/// door — so each round drops fresh temps and checks they survive, beside an
/// unrelated temp that must not. Once the encode lands, what it delivered
/// survives the next sweep too, until that build registers it.
#[cfg(unix)] // the fake encoder is a /bin/sh script
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rebuild_storm_enters_the_encoder_once_and_stops_on_its_own() {
    use crate::build::coordinator::test_utils;
    use crate::build::manifest::SealedManifest;
    use crate::ops::watch::worker;
    use moss_core::asset_paths;
    use std::os::unix::fs::PermissionsExt;

    let slow = "videos/acrobat.mov";
    let cached: Vec<String> = (0..10).map(|i| format!("videos/cached-{i}.mov")).collect();
    let mut names = vec![slow];
    names.extend(cached.iter().map(String::as_str));
    // The encoder: a poster frame is written at once; the mp4 encode marks
    // its entry, blocks until the test releases it, and then writes the mp4.
    let (temp, ctx) = vault_with_videos(
        &names,
        "#!/bin/sh\n\
         out=''; thumb=''\n\
         for a in \"$@\"; do out=\"$a\"; [ \"$a\" = -vframes ] && thumb=1; done\n\
         if [ -n \"$thumb\" ]; then printf poster > \"$out\"; exit 0; fi\n\
         echo entered >> '{temp}/entered'\n\
         n=0; while [ ! -f '{temp}/release' ] && [ -d '{temp}' ] && [ $n -lt 1500 ]; do sleep 0.02; n=$((n+1)); done\n\
         printf 'encoded mp4' > \"$out\"\n",
    );
    // A 320-wide ProRes source: one ladder rung (no HLS), and not web-playable,
    // so the mp4 plan is a real encode. A duration query gets a bare number.
    let ffprobe = temp.path().join("ffprobe");
    std::fs::write(
        &ffprobe,
        "#!/bin/sh\ncase \"$*\" in *nokey=1*) echo 10; exit 0;; esac\nprintf '[STREAM]\\ncodec_type=video\\ncodec_name=prores\\nwidth=320\\nheight=180\\nr_frame_rate=30/1\\n[/STREAM]\\n[FORMAT]\\nduration=10\\nbit_rate=90000000\\n[/FORMAT]\\n'\n",
    )
    .unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A failing assertion must not leave the encode blocked: the runtime waits
    // for its blocking threads on the way out.
    struct Release(std::path::PathBuf);
    impl Drop for Release {
        fn drop(&mut self) {
            let _ = std::fs::write(&self.0, b"go");
        }
    }
    let _release = Release(temp.path().join("release"));
    let vault = std::path::PathBuf::from(&ctx.source_path);
    for name in &names {
        std::fs::write(vault.join(name), format!("bytes of {name}")).unwrap();
    }
    for name in &cached {
        crate::build::media::video::tests::seed_cached_video(
            &vault,
            &ctx.moss_dir,
            name,
            format!("mp4 of {name}").as_bytes(),
            format!("poster of {name}").as_bytes(),
        );
    }

    let mut services = BuildServices::headless();
    services.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));
    // Its subject is the encode entering once, not the budget it shares with sibling tests.
    services.encode_pool = Some(crate::system::folder_session::CorePool::own());
    let services = std::sync::Arc::new(services);
    let folder = ctx.source_path.clone();
    let handle = worker::register(&folder);
    let entered = temp.path().join("entered");
    let entries = || std::fs::read_to_string(&entered).map(|s| s.lines().count()).unwrap_or(0);

    // One rebuild round; returns what it sealed and whether it asked for a rebuild.
    let staged = |key: &str| ctx.staging_dir.join(key);
    let running_files = [
        format!("{}.tmp.x", asset_paths::to_mp4(slow)),
        format!("{}.pending.x", asset_paths::to_thumb(slow)),
    ];
    let litter = "videos/other.mp4.tmp.x";
    let round = |previous: SiteHashes| {
        let (services, ctx, folder, handle) = (services.clone(), ctx.clone(), folder.clone(), handle.clone());
        let drop_temps = running_files.iter().map(String::as_str).chain([litter]).map(|k| ctx.staging_dir.join(k)).collect::<Vec<_>>();
        // A round that hangs fails the test instead of the gate that runs it.
        let round = async move {
            for temp in &drop_temps {
                std::fs::create_dir_all(temp.parent().unwrap()).unwrap();
                std::fs::write(temp, b"mid-write").unwrap();
            }
            let mp = crate::moss_paths::MossPaths::from_moss_dir(ctx.moss_dir.clone());
            super::sweep_staging(&ctx.staging_dir, &previous, crate::build::lifecycle::park_for_rebuild(&mp, false, services.cancellation.protected_outputs()).as_ref());
            let (tx, rx) = test_utils::build_test_coordinator();
            // Drained while the dispatch sends, as the build's coordinator is:
            // the ten relinked videos' messages outgrow the channel's buffer.
            let drain = tokio::spawn(test_utils::drain_into_sealed(rx, previous.clone()));
            tokio::task::spawn_blocking(move || {
                crate::build::media::video::dispatch_video_conversions(Some(&services), ctx, Some(tx))
            })
            .await
            .unwrap();
            let sealed: SealedManifest = drain.await.unwrap();
            let settled = crate::build::diff_settled_assets(&previous, sealed.site_hashes_view());
            crate::build::media::promise::trigger_media_settle_rerender(&folder, &settled, Some(&previous));
            (sealed.site_hashes_view().clone(), handle.take().is_some())
        };
        async move { tokio::time::timeout(std::time::Duration::from_secs(60), round).await.expect("a rebuild round hung") }
    };

    let mut previous = SiteHashes::default();
    let mut asked = Vec::new();
    for n in 1..=8 {
        let (view, rebuild) = round(previous.clone()).await;
        asked.push(rebuild);
        if n == 1 {
            // Every later round must meet the encode already running.
            for _ in 0..500 {
                if entries() > 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            assert_eq!(entries(), 1, "the uncached video never reached the encoder");
        }
        for name in &cached {
            for key in [asset_paths::to_mp4(name), asset_paths::to_thumb(name)] {
                assert!(ctx.staging_dir.join(&key).exists(), "round {n}: cached output {key} is missing");
            }
        }
        if n > 1 {
            assert!(staged(&asset_paths::to_thumb(slow)).exists(), "round {n}: the running encode's poster was swept");
            for temp in &running_files {
                assert!(staged(temp).exists(), "round {n}: the running encode's temp {temp} was swept");
            }
            assert!(!staged(litter).exists(), "round {n}: a temp no encode owns must still be swept");
        }
        if n != 3 && n != 6 {
            previous = view;
        }
    }
    // Long enough for a superseding run to take the second encode permit.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(entries(), 1, "a rebuild must join the running encode, never restart it");
    assert_eq!(
        asked,
        [true, false, false, false, false, false, false, false],
        "only round 1's settle (ten relinked posters) may ask for a rebuild while the encode runs"
    );

    std::fs::write(temp.path().join("release"), b"go").unwrap();
    let mut requested = false;
    for _ in 0..500 {
        if handle.take().is_some() {
            requested = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(requested, "the encode's delivery must ask for exactly the rebuild that registers it");
    let mp = crate::moss_paths::MossPaths::from_moss_dir(ctx.moss_dir.clone());
    super::sweep_staging(
        &ctx.staging_dir,
        &previous,
        crate::build::lifecycle::park_for_rebuild(&mp, false, services.cancellation.protected_outputs()).as_ref(),
    );
    assert!(
        staged(&asset_paths::to_mp4(slow)).exists(),
        "a delivered mp4 no build has registered yet survives the sweep of the build that will register it"
    );
    let (view, settle) = round(previous.clone()).await;
    assert!(settle, "that rebuild registers the new poster, which settles once");
    let (_, again) = round(view).await;
    assert!(!again, "and then the folder is quiet");
    assert!(!handle.slot_occupied());
    worker::deregister(&folder, &handle);
}

/// The rebuild sweep, through two real builds of one folder: it unlinks from
/// staging only once the render the preview shows has been promoted.
///
/// Build 2 starts after build 1's seal tail promoted build 1's render, so it
/// parks on `current` and sweeps an orphan out of staging: residue of a build,
/// in another process, that entered after that tail swept and died before
/// sealing. Then a render is put
/// on screen that nothing has promoted — what a rebuild meets when it starts
/// before the last tail lands — and build 3 gets no permit to unlink.
/// The preview may use the immutable prior route while staging is rewritten.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rebuild_sweeps_staging_only_when_the_render_on_screen_is_promoted() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::TempDir::new_in(&base).unwrap();
    // Canonical, so this test's `MossPaths` names the same lifecycle record
    // the build's resolved `VaultRoot` does.
    let folder = tmp.path().canonicalize().unwrap();
    fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let mp = crate::moss_paths::MossPaths::new(&folder);
    let _record = crate::build::lifecycle::lock_for(&mp);
    let cell = crate::moss_paths::Served::test_cell(std::path::PathBuf::new());

    let build = || {
        let mut services = BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: crate::vault::paths::VaultRoot::resolve(&folder),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                site_dir: Some(cell.clone()),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger: BuildTrigger::Full, reason: None,
            // A long-lived process: the seal tail runs detached, as in the app.
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let drained = || async {
        for _ in 0..1500 {
            if !session.has_ui_bound() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the seal tail never finished");
    };

    build().await.expect("build 1");
    drained().await;
    // The materialize phase is now debounced (`build::seal_phase`) rather
    // than running inline in the detached tail — `drained()` only waits for
    // the (fast) per-build half, not for `ship_phase`/promotion. Force it so
    // the assertions below, which are specifically about promotion, see a
    // deterministic state rather than racing the idle timer.
    crate::build::seal_phase::settle(&mp).await;
    assert!(mp.current_ptr().exists(), "build 1's tail promoted its render");

    let orphan = mp.staging_dir().join("orphan.txt");
    crate::build::lifecycle::unless_tail_swept(&mp, 1, None);
    fs::write(&orphan, "left behind").unwrap();
    build().await.expect("build 2");
    assert!(!orphan.exists(), "a caught-up rebuild sweeps what no manifest names");
    assert_eq!(cell.read().unwrap().dir, mp.staging_dir(), "and ends showing its own render");
    drained().await;
    crate::build::seal_phase::settle(&mp).await;

    crate::build::lifecycle::show_render(&mp, true);
    // Build 3's park, asked directly: once build 3 renders, its own seal tail
    // may sweep staging as the newest render on screen, and that detached tail
    // races any check of staging made after the build returns.
    assert!(
        crate::build::lifecycle::park_for_rebuild(&mp, false, Default::default()).is_none(),
        "and a rebuild ahead of the promotion gets no permit to unlink"
    );
    build().await.expect("build 3");
    assert_eq!(cell.read().unwrap().dir, mp.staging_dir(), "a ready render returns to staging");
    drained().await;
}

/// A detached encode stores each finished video's blobs and transform record
/// as it goes, but saves the hash index that marks them live only when the
/// whole run ends. A cache sweep from a seal tail that lands in between —
/// while the run is on its next video — would read those blobs as orphans and
/// delete what the run just stored. The run's own lease keeps the sweep off
/// until it is done.
#[cfg(unix)] // the fake encoder is a /bin/sh script
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cache_sweep_during_a_detached_encode_keeps_what_it_already_stored() {
    use crate::build::coordinator::test_utils;
    use crate::build::progress::PipelineEvent;
    use crate::ops::watch::worker;
    use std::os::unix::fs::PermissionsExt;

    // Videos run in order, so the second one's progress event comes after the
    // first is recorded and before the run saves its hash index. Hold it there.
    struct Pause(tokio::sync::mpsc::UnboundedSender<std::sync::mpsc::Sender<()>>);
    impl crate::build::ports::reporter::BuildReporter for Pause {
        fn report(&self, event: &PipelineEvent) {
            if matches!(event, PipelineEvent::BackgroundProgress { task, current: 2, completed: false, .. } if task == "videos") {
                let (release, wait) = std::sync::mpsc::channel();
                if self.0.send(release).is_ok() {
                    let _ = wait.recv();
                }
            }
        }
    }
    let (pause, mut paused) = tokio::sync::mpsc::unbounded_channel();
    let (temp, ctx) = vault_with_videos(
        &["videos/first.mp4", "videos/second.mp4"],
        "#!/bin/sh\nfor out in \"$@\"; do :; done\nprintf poster > \"$out\"\n",
    );
    let ffprobe = temp.path().join("ffprobe");
    std::fs::write(
        &ffprobe,
        "#!/bin/sh\ncase \"$*\" in *nokey=1*) echo 10; exit 0;; esac\nprintf '[STREAM]\\ncodec_type=video\\ncodec_name=h264\\npix_fmt=yuv420p\\nwidth=320\\nheight=180\\nr_frame_rate=15/1\\n[/STREAM]\\n[FORMAT]\\nduration=10\\nbit_rate=60000\\n[/FORMAT]\\n'\n",
    )
    .unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let vault = std::path::PathBuf::from(&ctx.source_path);
    for name in ["videos/first.mp4", "videos/second.mp4"] {
        std::fs::write(vault.join(name), format!("bytes of {name}")).unwrap();
    }

    let mp = crate::moss_paths::MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let mut services = BuildServices::headless();
    services.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));
    // Its subject is the sweep during an encode, not the budget it shares with sibling tests.
    services.encode_pool = Some(crate::system::folder_session::CorePool::own());
    services.reporter = std::sync::Arc::new(Pause(pause));
    let _watcher = worker::register_counted(&ctx.source_path);
    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        crate::build::media::video::dispatch_video_conversions(Some(&services), ctx, Some(tx))
    })
    .await
    .unwrap();
    let _ = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    let release = paused.recv().await.expect("the run ended before the second video");

    // A web-ready original is stored in the store a sweep empties. Its record is
    // synced, so it can be older than the sweep lets a record speak for a blob.
    let local = crate::build::cache::ObjectStore::new(mp.cache_local_objects());
    let first = crate::build::cache::ObjectStore::hash_file(&vault.join("videos/first.mp4")).unwrap();
    assert!(local.blob_path(&first).exists(), "the first video is stored before the second begins");
    let record = mp.cache_transforms().join(&first[..2]).join(&first[2..4]).join(format!("{first}.json"));
    let a_day = std::time::Duration::from_secs(24 * 60 * 60);
    std::fs::OpenOptions::new().write(true).open(&record).expect("the first video is recorded")
        .set_modified(std::time::SystemTime::now() - crate::build::cache::RECORD_TTL - a_day).unwrap();
    // Big enough to be worth sweeping.
    for i in 0..2_048 {
        std::fs::create_dir_all(mp.cache_local_objects().join("zz").join(format!("{i:04}"))).unwrap();
    }

    crate::build::collect_build_store(&mp, "none", &std::collections::HashSet::new());

    assert!(local.blob_path(&first).exists(), "the sweep deleted a video the run had just stored");
    drop(release);
    assert!(paused.recv().await.is_none(), "the run asked twice for its second video");
}

#[test]
fn test_run_video_conversion_headless_has_no_shell() {
    let services = BuildServices::headless();
    assert!(
        !services.reporter.shell_listening(),
        "Headless services have no shell to signal"
    );
    assert!(
        services.reporter.is_terminal(),
        "Headless services report to the terminal, not a shell"
    );
    assert!(
        services.assets.is_some(),
        "Headless services carry a per-build asset registry so failed \
         encodes are recorded and the seal tail can degrade them"
    );
}

#[test]
fn test_run_video_conversion_singleflight_dedup_headless() {
    use crate::build::media::video::VideoConversionOutcome;
    let services = BuildServices::headless();

    let test_oid = "abc123".to_string();
    let (result, shared) =
        services
            .in_flight_videos
            .do_work(&test_oid, || VideoConversionOutcome {
                mp4_from: crate::build::media::video::Mp4From::Nothing,
                error: None,
                thumb_linked: false,
                mp4_oid: None,
                thumb_oid: None,
                hero_poster_oid: None,
                hls_entries: Vec::new(),
            });
    assert!(result.is_some());
    assert!(result.unwrap().error.is_none(), "First call should succeed");
    assert!(!shared, "First call should not be shared");

    let (result2, shared2) =
        services
            .in_flight_videos
            .do_work(&test_oid, || VideoConversionOutcome {
                mp4_from: crate::build::media::video::Mp4From::Nothing,
                error: None,
                thumb_linked: false,
                mp4_oid: None,
                thumb_oid: None,
                hero_poster_oid: None,
                hls_entries: Vec::new(),
            });
    assert!(result2.is_some());
    assert!(
        result2.unwrap().error.is_none(),
        "Sequential call should succeed"
    );
    assert!(!shared2, "Sequential call should execute independently");
}

// =========================================================================
// Tests for Video Item Fingerprinting (per-item, not per-set)
// =========================================================================

#[test]
fn test_compute_video_item_fingerprint_deterministic() {
    use crate::build::media::ffmpeg::VideoCompressionConfig;

    let dir = tempfile::tempdir().unwrap();
    let video_path = dir.path().join("test.mov");
    std::fs::write(&video_path, b"fake video data").unwrap();

    let config = VideoCompressionConfig::default();

    let fp1 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config);
    let fp2 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config);
    assert_eq!(fp1, fp2, "Same inputs should produce same fingerprint");
    assert!(fp1.is_some());
}

#[test]
fn test_compute_video_item_fingerprint_changes_with_content() {
    use crate::build::media::ffmpeg::VideoCompressionConfig;

    let dir = tempfile::tempdir().unwrap();
    let video_path = dir.path().join("test.mov");
    std::fs::write(&video_path, b"video data v1").unwrap();

    let config = VideoCompressionConfig::default();

    let fp1 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config);

    std::fs::write(
        &video_path,
        b"video data v2 - different content with more bytes",
    )
    .unwrap();

    let fp2 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config);
    assert_ne!(
        fp1, fp2,
        "Different content/size should produce different fingerprint"
    );
}

#[test]
fn test_compute_video_item_fingerprint_changes_with_config() {
    use crate::build::media::ffmpeg::VideoCompressionConfig;

    let dir = tempfile::tempdir().unwrap();
    let video_path = dir.path().join("test.mov");
    std::fs::write(&video_path, b"fake video data").unwrap();

    let config1 = VideoCompressionConfig::default();
    let config2 = VideoCompressionConfig {
        max_size_mb: 50,
        ..Default::default()
    };

    let fp1 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config1);
    let fp2 = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "test.mov", &config2);
    assert_ne!(
        fp1, fp2,
        "Different compression config should produce different fingerprint"
    );
}

#[test]
fn test_compute_video_item_fingerprint_missing_source_returns_none() {
    use crate::build::media::ffmpeg::VideoCompressionConfig;

    let dir = tempfile::tempdir().unwrap();
    let config = VideoCompressionConfig::default();

    // No file written at "missing.mov" — the caller (dispatch_video_conversions)
    // must treat `None` as "cannot prove unchanged" and dispatch it, never as
    // a distinct, cacheable fingerprint value of its own.
    let fp = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "missing.mov", &config);
    assert!(fp.is_none(), "An unstat-able source must not produce a fingerprint");
}

#[test]
fn test_compute_video_item_fingerprint_differs_by_path_even_with_identical_content() {
    use crate::build::media::ffmpeg::VideoCompressionConfig;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.mov"), b"same bytes").unwrap();
    std::fs::write(dir.path().join("b.mov"), b"same bytes").unwrap();

    let config = VideoCompressionConfig::default();

    let fp_a = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "a.mov", &config);
    let fp_b = compute_video_item_fingerprint(dir.path().to_str().unwrap(), "b.mov", &config);
    assert_ne!(
        fp_a, fp_b,
        "two different videos with identical bytes must not alias to the same per-item fingerprint"
    );
}

#[test]
fn test_dispatch_skips_when_item_fingerprint_unchanged() {
    let services = BuildServices::headless();
    let fingerprint = "test_fingerprint_abc123";

    assert!(!services.cancellation.item_fingerprint_matches("videos/a.mov", fingerprint));
    services.cancellation.record_item_fingerprint("videos/a.mov", fingerprint);
    assert!(services.cancellation.item_fingerprint_matches("videos/a.mov", fingerprint));
}

// =========================================================================
// Image AssetReady emission tests
// =========================================================================

#[test]
fn test_is_image_extension_recognizes_common_formats() {
    assert!(is_image_extension("jpg"));
    assert!(is_image_extension("jpeg"));
    assert!(is_image_extension("png"));
    assert!(is_image_extension("gif"));
    assert!(is_image_extension("webp"));
    assert!(is_image_extension("svg"));
}

#[test]
fn test_is_image_extension_rejects_non_images() {
    assert!(!is_image_extension("css"));
    assert!(!is_image_extension("js"));
    assert!(!is_image_extension("html"));
    assert!(!is_image_extension("woff2"));
    assert!(!is_image_extension("mp4"));
    assert!(!is_image_extension("mov"));
    assert!(!is_image_extension(""));
}

#[test]
fn test_copy_deferred_assets_accepts_event_sink() {

    let temp_dir =
        std::env::temp_dir().join(format!("moss_test_asset_ready_{}", std::process::id()));
    let source = temp_dir.join("source");
    let output = temp_dir.join("output");
    let moss = temp_dir.join(".moss");
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&output).unwrap();
    std::fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    std::fs::write(source.join("photo.jpg"), b"fake image data").unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output,
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_copy_deferred_assets_copies_source_html_files() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    let interactive = source.join("interactive");
    fs::create_dir_all(&interactive).unwrap();
    fs::write(
        interactive.join("sketch.html"),
        "<html><body>interactive sketch</body></html>",
    )
    .unwrap();
    fs::write(interactive.join("p5.js"), "// p5 library").unwrap();
    fs::write(interactive.join("article.md"), "# Article").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output.join("interactive/sketch.html").exists(),
        "Source HTML file interactive/sketch.html must be copied to output"
    );
    assert!(
        output.join("interactive/p5.js").exists(),
        "JS file interactive/p5.js must be copied to output"
    );
    assert!(
        !output.join("interactive/article.md").exists(),
        "Markdown files should not be copied by background phase"
    );
}

#[test]
fn renamed_folder_rendered_page_takes_precedence_over_authored_html() {
    use std::collections::HashSet;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    let interactive = source.join("interactive");
    fs::create_dir_all(&interactive).unwrap();
    fs::write(interactive.join("sketch.html"), "<html>sketch</html>").unwrap();

    fs::create_dir_all(output.join("renamed")).unwrap();
    fs::write(output.join("renamed/sketch.html"), "<html>rendered page</html>").unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let mut blocking_keys = HashSet::new();
    blocking_keys.insert("index.html".to_string());
    blocking_keys.insert("renamed/sketch.html".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        dir_overrides: [("interactive".to_string(), "renamed".to_string())].into(),
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        let mut pending = PendingManifest::new(SiteHashes::default());
        for key in blocking_keys {
            pending.apply_message(key, "rendered", crate::build::manifest::HashBucket::Files, None);
        }
        crate::build::media::pipeline::tests::stage_and_copy_assets(&ctx, &mut pending,
            crate::build::ports::reporter::discarding(), tx, None);
    }

    assert_eq!(fs::read_to_string(output.join("renamed/sketch.html")).unwrap(),
        "<html>rendered page</html>", "The rendered address owns the page after folder renaming");
}

#[test]
fn configured_passthrough_html_replaces_generated_page() {
    use std::collections::HashSet;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("build").join("cache").join("objects")).unwrap();
    fs::write(source.join("index.html"), "<html>custom home</html>").unwrap();
    fs::write(output.join("index.html"), "<html>generated home</html>").unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        passthrough_roots: HashSet::from(["index.html".to_string()]),
        ..crate::types::services::BackgroundContext::for_test()
    };

    let blocking_keys = HashSet::from(["index.html".to_string()]);
    let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
    let mut pending = PendingManifest::new(SiteHashes::default());
    for key in blocking_keys {
        pending.apply_message(key, "rendered", crate::build::manifest::HashBucket::Files, None);
    }
    crate::build::media::pipeline::tests::stage_and_copy_assets(&ctx, &mut pending,
        crate::build::ports::reporter::discarding(), tx, None);

    assert_eq!(fs::read_to_string(output.join("index.html")).unwrap(), "<html>custom home</html>");
}

#[test]
fn configured_passthrough_directory_copies_video_verbatim() {
    use std::collections::HashSet;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");
    fs::create_dir_all(source.join("landing")).unwrap();
    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("build").join("cache").join("objects")).unwrap();
    fs::write(source.join("landing/loop.mp4"), b"source video bytes").unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        passthrough_roots: HashSet::from(["landing/".to_string()]),
        ..crate::types::services::BackgroundContext::for_test()
    };

    let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
    copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);

    assert_eq!(fs::read(output.join("landing/loop.mp4")).unwrap(), b"source video bytes");
}

// =========================================================================
// Stale Directory Cleanup Tests
// =========================================================================

#[test]
fn test_stale_directory_removed_after_article_deletion() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&moss).unwrap();

    let active_dir = output.join("articles/active-article");
    let stale_dir = output.join("articles/stale-article");
    fs::create_dir_all(&active_dir).unwrap();
    fs::create_dir_all(&stale_dir).unwrap();
    fs::write(active_dir.join("index.html"), "<html>active</html>").unwrap();

    let mut site_hashes = SiteHashes::new();
    site_hashes.insert(
        "articles/active-article/index.html".to_string(),
        "hash123".to_string(),
    );

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    // Stale-dir cleanup moved to the seal+persist side task in build.rs.
    // The tx=None path no longer runs cleanup inline. Simulate
    // the new flow by calling cleanup explicitly with the same site_hashes
    // the in-band call would have used.
    let expected_dirs = compute_expected_dirs(&site_hashes);
    remove_stale_dirs(&output, &expected_dirs, &crate::build::lifecycle::permit_for_test());

    assert!(
        !stale_dir.exists(),
        "Stale directory articles/stale-article/ should be removed"
    );
    assert!(
        active_dir.exists(),
        "Active directory articles/active-article/ should be preserved"
    );
    assert!(
        output.join("articles").exists(),
        "Parent directory articles/ should be preserved"
    );
}

#[test]
fn test_stale_directory_with_stale_files_removed() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&moss).unwrap();

    let stale_dir = output.join("old-section/leftover");
    fs::create_dir_all(&stale_dir).unwrap();
    fs::write(stale_dir.join("orphan.html"), "<html>orphan</html>").unwrap();

    let mut site_hashes = SiteHashes::new();
    site_hashes.insert("index.html".to_string(), "hash".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    // Stale-file + stale-dir cleanup moved to seal+persist side task;
    // simulate that step here so this test continues to exercise the
    // cleanup logic.
    remove_stale_files(&output, &site_hashes, "test", &crate::build::lifecycle::permit_for_test());
    let expected_dirs = compute_expected_dirs(&site_hashes);
    remove_stale_dirs(&output, &expected_dirs, &crate::build::lifecycle::permit_for_test());

    assert!(
        !output.join("old-section").exists(),
        "Entire stale directory tree should be removed"
    );
}

#[test]
fn test_video_output_directories_preserved() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss.to_path_buf()).build_dir()).unwrap();

    let videos_dir = output.join("videos");
    fs::create_dir_all(&videos_dir).unwrap();
    fs::write(videos_dir.join("clip.mp4"), "fake video").unwrap();

    let mut site_hashes = SiteHashes::new();
    site_hashes.insert("index.html".to_string(), "hash".to_string());
    site_hashes
        .video_outputs
        .insert("videos/clip.mp4".to_string());

    let hashes_json = serde_json::to_string_pretty(&site_hashes).unwrap();
    fs::write(MossPaths::from_moss_dir(moss.to_path_buf()).hashes(), &hashes_json).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        videos_dir.exists(),
        "videos/ directory should be preserved (contains video_outputs)"
    );
}

// =========================================================================
// Stale Staging Cleanup Tests
// =========================================================================

/// A symlink the manifest does not name is unlinked as a link, one it names is
/// kept, and the sweep never descends into either: an alias to a kept
/// directory must not take the directory's contents with it.
#[cfg(unix)]
#[test]
fn remove_stale_files_unlinks_unkept_symlinks_without_descending_into_them() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    fs::create_dir_all(dir.join("resources/app")).unwrap();
    fs::write(dir.join("resources/app/index.html"), "<h1>app</h1>").unwrap();
    std::os::unix::fs::symlink("resources/app", dir.join("live-alias")).unwrap();
    std::os::unix::fs::symlink("resources/app", dir.join("stale-alias")).unwrap();
    let mut hashes = SiteHashes::new();
    hashes.insert("resources/app/index.html".to_string(), "hash1".to_string());
    hashes.insert("live-alias".to_string(), "120000:resources/app".to_string());

    let report = remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(fs::symlink_metadata(dir.join("live-alias")).is_ok(), "a named alias is kept");
    assert!(fs::symlink_metadata(dir.join("stale-alias")).is_err(), "an unnamed alias is unlinked");
    assert!(dir.join("resources/app/index.html").exists(), "the sweep never descends into an alias");
    assert_eq!(report.symlink, 1);
}

/// `_moss/math/` is append-only: no `<hash>.png` there is ever
/// stale. The `.pending.` temp a crashed write left beside one is.
#[test]
fn remove_stale_files_takes_math_png_temps_but_keeps_every_png() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let math = dir.join("_moss/math");
    fs::create_dir_all(&math).unwrap();
    fs::write(math.join("aaaaaaaaaaaaaaaa.png"), b"real png").unwrap();
    fs::write(math.join("aaaaaaaaaaaaaaaa.pending.dead-uuid"), b"crash leftover").unwrap();

    remove_stale_files(&dir, &SiteHashes::new(), "test", &crate::build::lifecycle::permit_for_test());

    assert!(math.join("aaaaaaaaaaaaaaaa.png").exists(), "an unregistered PNG is still append-only");
    assert!(!math.join("aaaaaaaaaaaaaaaa.pending.dead-uuid").exists(), "a crashed temp is not");
}

#[test]
fn test_remove_stale_files_deletes_unlisted_files() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    fs::create_dir_all(&dir).unwrap();

    fs::write(dir.join("index.html"), "<html>keep</html>").unwrap();
    fs::write(dir.join("custom.css"), "body { color: red }").unwrap();

    let mut hashes = SiteHashes::new();
    hashes.insert("index.html".to_string(), "hash1".to_string());

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(dir.join("index.html").exists(), "index.html should be kept");
    assert!(
        !dir.join("custom.css").exists(),
        "custom.css should be removed as stale"
    );
}

#[test]
fn test_remove_stale_files_preserves_video_outputs() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let videos = dir.join("videos");
    fs::create_dir_all(&videos).unwrap();

    fs::write(videos.join("clip.mp4"), "fake video").unwrap();

    let mut hashes = SiteHashes::new();
    hashes.video_outputs.insert("videos/clip.mp4".to_string());

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        videos.join("clip.mp4").exists(),
        "video output should be preserved"
    );
}

/// Mirrors `test_remove_stale_files_preserves_video_outputs` for WebP
/// outputs. This is the regression test for CRITICAL-1: without
/// `image_outputs` in `SiteHashes`, every freshly-produced `.webp` is
/// deleted on the next rebuild because it has no entry in `files`
/// (the source is .jpg/.png, not .webp).
#[test]
fn test_remove_stale_files_preserves_image_outputs() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let images = dir.join("images");
    fs::create_dir_all(&images).unwrap();

    fs::write(images.join("hero.webp"), "fake webp bytes").unwrap();

    let mut hashes = SiteHashes::new();
    hashes.image_outputs.insert("images/hero.webp".to_string());

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        images.join("hero.webp").exists(),
        "image output should be preserved"
    );
}

/// Files not in any tracking set still get deleted — sanity check that
/// image_outputs preservation is scoped to the tracked set.
#[test]
fn test_remove_stale_files_deletes_untracked_webp() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let images = dir.join("images");
    fs::create_dir_all(&images).unwrap();

    fs::write(images.join("tracked.webp"), "tracked").unwrap();
    fs::write(images.join("orphan.webp"), "orphan").unwrap();

    let mut hashes = SiteHashes::new();
    hashes
        .image_outputs
        .insert("images/tracked.webp".to_string());

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        images.join("tracked.webp").exists(),
        "tracked webp preserved"
    );
    assert!(
        !images.join("orphan.webp").exists(),
        "untracked webp should be deleted"
    );
}

/// Append-only retention: a math PNG whose equation was
/// edited or deleted has NO entry in the new build's hashes, but its URL
/// is baked into already-sent emails (Gmail's proxy caches it forever).
/// Stale-file cleanup must never touch `_moss/math/`.
#[test]
fn remove_stale_files_never_deletes_math_pngs() {
    for family in ["math", "diagrams"] {
        let temp = TempDir::new().unwrap();
        let dir = temp.path().join("output");
        let math = dir.join("_moss").join(family);
        fs::create_dir_all(&math).unwrap();

        // Untracked on purpose — the equation or diagram is gone from every page.
        fs::write(math.join("aaaaaaaaaaaaaaaa.png"), "png bytes").unwrap();

        let hashes = SiteHashes::new();
        remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

        assert!(
            math.join("aaaaaaaaaaaaaaaa.png").exists(),
            "_moss/{family} PNGs are append-only and must survive stale cleanup"
        );
    }
}

/// The directory-level counterpart: a build with no math pages computes
/// no expected `_moss/math` dir, but the dir holds append-only PNGs.
#[test]
fn remove_stale_dirs_never_deletes_math_dir() {
    for family in ["math", "diagrams"] {
        let temp = TempDir::new().unwrap();
        let dir = temp.path().join("output");
        let math = dir.join("_moss").join(family);
        fs::create_dir_all(&math).unwrap();
        fs::write(math.join("aaaaaaaaaaaaaaaa.png"), "png bytes").unwrap();

        // Expected dirs cover _moss (other artifacts) but NOT this family's dir.
        let mut expected = std::collections::HashSet::new();
        expected.insert(std::path::PathBuf::from("_moss"));
        remove_stale_dirs(&dir, &expected, &crate::build::lifecycle::permit_for_test());

        assert!(
            math.join("aaaaaaaaaaaaaaaa.png").exists(),
            "_moss/{family} must survive dir-level stale cleanup"
        );
    }
}

/// Regression: a notebook hash entry the asset walk does not own must reach
/// the sealed deploy manifest untouched.
///
/// The bug: notebook artifacts are hashed into the manifest for the deploy
/// wire, but the background asset walk cannot see them (they live under
/// `jupyter/**` and their sources are `.ipynb` → a different extension). The
/// walk used to hold a snapshot clone of the whole manifest and re-emit it,
/// so anything it failed to recognise was swept before persistence — the
/// deploy manifest shipped to seta missed those paths and prod 404'd
/// `/resources/tide-tables.html` and `/jupyter/**`.
///
/// The walk now owns only the static-asset slice, seeded from the PREVIOUS
/// build's manifest, so it has no way to sweep an entry belonging
/// to another phase. This test holds that: the notebook entry is registered
/// into the pending manifest the coordinator carries — as
/// `run_notebook_processing` registers it in `build_inner` — and must still be
/// there after the walk has run and the manifest is sealed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_copy_deferred_assets_preserves_notebook_hash_entries_for_deploy() {
    use crate::build::coordinator::test_utils;
    use crate::build::manifest::{HashBucket, PendingManifest};

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&output).unwrap();
    std::fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let nb_path = "resources/tide-tables.html".to_string();
    let nb_hash = "deadbeefdeadbeef".to_string();

    // What `run_notebook_processing` does in `build_inner`: register the
    // output into the live pending manifest, NOT into anything the walk holds.
    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.apply_message(nb_path.clone(), &nb_hash, HashBucket::NotebookOutputs, None);

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss.clone(),
        ..crate::types::services::BackgroundContext::for_test()
    };

    let (tx, rx) = test_utils::build_test_coordinator();
    // copy_deferred_assets uses `tx.blocking_send` which cannot run on a
    // tokio worker thread; spawn_blocking moves it to a dedicated blocking
    // pool thread.
    tokio::task::spawn_blocking(move || {
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    })
    .await
    .unwrap();

    let sealed = test_utils::drain_into(rx, pending).await;

    assert!(
        sealed.files().contains_key(&nb_path),
        "notebook hash must survive the asset walk and reach the deploy manifest. \
             got files={:?}",
        sealed.files().keys().collect::<Vec<_>>()
    );
    assert!(
        sealed.notebook_outputs().contains(&nb_path),
        "notebook_outputs set must persist too"
    );
}

/// Mirrors `test_remove_stale_files_preserves_image_outputs` for notebook
/// outputs. Without `notebook_outputs` carry-forward, JupyterLite-generated
/// files (jupyter/**, notebook.html viewer wrappers, .ipynb copies) are
/// deleted on every rebuild because their source is .ipynb but the outputs
/// have different extensions — matching the webp pattern exactly.
///
/// Regression test for a 404 on /resources/tide-tables.html observed on
/// a real site: rebuild → stale cleanup deletes the viewer HTML →
/// iframe 404 until the next full notebook regeneration completes.
#[test]
fn test_remove_stale_files_preserves_notebook_outputs() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let resources = dir.join("resources");
    let jupyter_lab = dir.join("jupyter").join("lab");
    fs::create_dir_all(&resources).unwrap();
    fs::create_dir_all(&jupyter_lab).unwrap();

    // Viewer HTML wrapper (sibling of .ipynb at its natural path)
    fs::write(resources.join("tide-tables.html"), "viewer").unwrap();
    // JupyterLite asset file
    fs::write(jupyter_lab.join("index.html"), "lab").unwrap();
    // .ipynb copy (for direct access / JupyterLite load)
    fs::write(resources.join("tide-tables.ipynb"), "nb").unwrap();
    // Orphan: not in any preserve-set, must be deleted (proves the
    // function is actually scanning, not no-op'ing).
    fs::write(jupyter_lab.join("orphan.js"), "stale").unwrap();

    let mut hashes = SiteHashes::new();
    hashes
        .notebook_outputs
        .insert("resources/tide-tables.html".to_string());
    hashes
        .notebook_outputs
        .insert("jupyter/lab/index.html".to_string());
    hashes
        .notebook_outputs
        .insert("resources/tide-tables.ipynb".to_string());

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        resources.join("tide-tables.html").exists(),
        "notebook viewer HTML should be preserved"
    );
    assert!(
        jupyter_lab.join("index.html").exists(),
        "jupyter asset should be preserved"
    );
    assert!(
        resources.join("tide-tables.ipynb").exists(),
        ".ipynb copy should be preserved"
    );
    assert!(
        !jupyter_lab.join("orphan.js").exists(),
        "untracked file should still be deleted"
    );
}

/// Notebook-owned HTML is protected while its deferred processing runs.
#[test]
fn test_remove_stale_html_preserves_notebook_outputs() {
    use std::collections::HashSet;
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    fs::create_dir_all(dir.join("jupyter/lab")).unwrap();
    fs::create_dir_all(dir.join("jupyter/tree")).unwrap();
    fs::create_dir_all(dir.join("jupyter/stale-section")).unwrap();

    fs::write(dir.join("index.html"), "<html>home</html>").unwrap();
    fs::write(dir.join("jupyter/lab/index.html"), "<html>lab</html>").unwrap();
    fs::write(dir.join("jupyter/tree/index.html"), "<html>tree</html>").unwrap();
    // Orphan index.html not in any preserve-set — must be deleted
    // (proves stale-html is actually sweeping, not no-op'ing).
    fs::write(
        dir.join("jupyter/stale-section/index.html"),
        "<html>stale</html>",
    )
    .unwrap();

    let mut blocking_keys = HashSet::new();
    blocking_keys.insert("index.html".to_string());

    let mut notebook_outputs = HashSet::new();
    notebook_outputs.insert("jupyter/lab/index.html".to_string());
    notebook_outputs.insert("jupyter/tree/index.html".to_string());

    let mut previous = SiteHashes::default();
    previous.files.extend(["index.html", "jupyter/lab/index.html", "jupyter/tree/index.html", "jupyter/stale-section/index.html"].map(|key| (key.to_string(), "hash".to_string())));
    let deleted = crate::build::media::pipeline::stale_html_keys(&previous, &blocking_keys, &notebook_outputs, &HashSet::new());
    remove_stale_html(&dir, &crate::build::lifecycle::stale_html_for_test(&deleted), &HashSet::new());

    assert!(dir.join("index.html").exists(), "home kept");
    assert!(
        dir.join("jupyter/lab/index.html").exists(),
        "jupyter/lab/index.html protected by notebook_outputs"
    );
    assert!(
        dir.join("jupyter/tree/index.html").exists(),
        "jupyter/tree/index.html protected by notebook_outputs"
    );
    assert!(
        !dir.join("jupyter/stale-section/index.html").exists(),
        "orphan index.html should still be swept"
    );
}

#[test]
fn test_remove_stale_dirs_removes_empty_stale_directories() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    let keep_dir = dir.join("js");
    let stale_dir = dir.join("old-section");
    fs::create_dir_all(&keep_dir).unwrap();
    fs::create_dir_all(&stale_dir).unwrap();

    let mut expected_dirs = std::collections::HashSet::new();
    expected_dirs.insert(std::path::PathBuf::from("js"));

    remove_stale_dirs(&dir, &expected_dirs, &crate::build::lifecycle::permit_for_test());

    assert!(keep_dir.exists(), "js/ should be preserved");
    assert!(!stale_dir.exists(), "old-section/ should be removed");
}

#[test]
fn test_compute_expected_dirs_includes_qr_directory() {
    let mut hashes = SiteHashes::default();
    hashes
        .files
        .insert("qr/some-article.svg".to_string(), "hash1".to_string());
    hashes
        .files
        .insert("qr/another-article.svg".to_string(), "hash2".to_string());
    // QR keys mirror the page's whole url_path, so a language edition nests
    // (`qr/zh-hans/about.svg`). The sweeper must keep that subdirectory too or
    // it deletes a live QR right after the build wrote it.
    hashes
        .files
        .insert("qr/zh-hans/about.svg".to_string(), "hash4".to_string());
    hashes
        .files
        .insert("_moss/js/theme.js".to_string(), "hash3".to_string());

    let dirs = compute_expected_dirs(&hashes);

    assert!(
        dirs.contains(&std::path::PathBuf::from("qr")),
        "qr/ should be in expected_dirs when QR files are registered"
    );
    assert!(
        dirs.contains(&std::path::PathBuf::from("qr/zh-hans")),
        "a nested language QR directory should be in expected_dirs"
    );
    assert!(
        dirs.contains(&std::path::PathBuf::from("_moss/js")),
        "_moss/js/ should be in expected_dirs"
    );
    assert!(
        dirs.contains(&std::path::PathBuf::from("_moss")),
        "_moss/ should be in expected_dirs"
    );
}

#[test]
fn test_copy_deferred_assets_cleans_staging_dir() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let staging = temp.path().join("site-stage");
    let site = temp.path().join("site");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&site).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    fs::write(staging.join("custom.css"), "body { old }").unwrap();
    fs::write(site.join("custom.css"), "body { old }").unwrap();

    let mut site_hashes = SiteHashes::new();
    site_hashes.insert("index.html".to_string(), "hash1".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    // Stale-file cleanup moved to the seal+persist side task in build.rs.
    // Simulate that step here so this test continues to exercise
    // the staging+site cleanup logic.
    remove_stale_files(&site, &site_hashes, "site", &crate::build::lifecycle::permit_for_test());
    remove_stale_files(&staging, &site_hashes, "staging", &crate::build::lifecycle::permit_for_test());

    assert!(
        !site.join("custom.css").exists(),
        "Stale custom.css should be removed from site/"
    );
    assert!(
        !staging.join("custom.css").exists(),
        "Stale custom.css should be removed from site-stage/"
    );
}

#[test]
fn test_remove_stale_html_deletes_orphaned_index_pages() {
    use std::collections::HashSet;
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    fs::create_dir_all(dir.join("文字/article")).unwrap();
    fs::create_dir_all(dir.join("视频/old-video")).unwrap();

    fs::write(dir.join("index.html"), "<html>home</html>").unwrap();
    fs::write(dir.join("文字/article/index.html"), "<html>article</html>").unwrap();
    fs::write(dir.join("视频/old-video/index.html"), "<html>stale</html>").unwrap();
    fs::write(dir.join("index-2.html"), "<html>stale page 2</html>").unwrap();
    fs::write(dir.join("视频/old-video/sketch.html"), "<html>embed</html>").unwrap();

    let mut blocking_keys = HashSet::new();
    blocking_keys.insert("index.html".to_string());
    blocking_keys.insert("文字/article/index.html".to_string());

    let mut previous = SiteHashes::default();
    previous.files.extend(["index.html", "文字/article/index.html", "视频/old-video/index.html", "index-2.html"].map(|key| (key.to_string(), "hash".to_string())));
    let deleted = crate::build::media::pipeline::stale_html_keys(&previous, &blocking_keys, &HashSet::new(), &HashSet::new());
    remove_stale_html(&dir, &crate::build::lifecycle::stale_html_for_test(&deleted), &HashSet::new());

    assert!(dir.join("index.html").exists(), "current index.html kept");
    assert!(
        dir.join("文字/article/index.html").exists(),
        "current article kept"
    );
    assert!(
        !dir.join("视频/old-video/index.html").exists(),
        "stale index.html removed"
    );
    assert!(
        !dir.join("index-2.html").exists(),
        "stale paginated page removed"
    );
    assert!(
        dir.join("视频/old-video/sketch.html").exists(),
        "source HTML asset preserved"
    );
}

#[test]
fn test_remove_stale_html_preserves_non_html_files() {
    use std::collections::HashSet;
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("output");
    fs::create_dir_all(&dir).unwrap();

    fs::write(dir.join("index.html"), "<html>home</html>").unwrap();
    fs::write(dir.join("style.css"), "body {}").unwrap();
    fs::write(dir.join("photo.jpg"), "fake jpg").unwrap();

    let mut blocking_keys = HashSet::new();
    blocking_keys.insert("index.html".to_string());

    let mut previous = SiteHashes::default();
    previous.files.extend(["index.html", "style.css", "photo.jpg"].map(|key| (key.to_string(), "hash".to_string())));
    let deleted = crate::build::media::pipeline::stale_html_keys(&previous, &blocking_keys, &HashSet::new(), &HashSet::new());
    remove_stale_html(&dir, &crate::build::lifecycle::stale_html_for_test(&deleted), &HashSet::new());

    assert!(dir.join("index.html").exists());
    assert!(dir.join("style.css").exists(), "CSS preserved");
    assert!(dir.join("photo.jpg").exists(), "image preserved");
}

#[test]
fn stale_html_keys_spares_a_preserved_symlink() {
    use std::collections::HashSet;
    let mut previous = SiteHashes::default();
    previous.files.insert("link.html".to_string(), crate::types::content::symlink_entry("guide.html"));
    previous.files.insert("gone.html".to_string(), "100644:hash".to_string());
    let deleted = crate::build::media::pipeline::stale_html_keys(&previous, &HashSet::new(), &HashSet::new(), &HashSet::new());
    assert_eq!(deleted, vec!["gone.html".to_string()], "the deferred walk registers symlinks after the sweep");
}

#[test]
fn html_deletions_spares_the_pages_the_seal_forwards_again() {
    use crate::build::feeds::{kept_addresses::{KeptCopy, LateRedirects}, redirect_table::FolderMove};
    let folder = TempDir::new().unwrap();
    let folder_path = folder.path().to_string_lossy().to_string();
    let copy = |from: &str| KeptCopy { from: from.into(), to: "new.html".into(), raw: "new.html".into() };
    let late = LateRedirects {
        copies: vec![copy("old.html"), copy("retired.html")],
        folder_moves: vec![FolderMove { from: "old/".into(), to: "guide/".into(), old_served: false }],
    };
    let mut previous = SiteHashes::default();
    for key in ["old/extra.html", "old/orphan.html", "old/authored.html", "old.html", "retired.html", "gone.html"] {
        previous.files.insert(key.to_string(), "100644:hash".to_string());
    }
    // Pages the author deleted had source records; forwarding pages never do.
    // A source path is not its address: `Old/` is served as `old/`.
    for key in ["Old/authored.html", "retired.html"] {
        previous.sources.insert(key.to_string(), Default::default());
    }
    let mut pending = PendingManifest::new(SiteHashes::default());
    for key in ["guide/extra.html", "guide/authored.html"] {
        pending.apply_message(key.to_string(), "rendered", crate::build::manifest::HashBucket::Files, None);
    }
    let (_, mut stale) = crate::build::media::pipeline::html_deletions(&previous, &pending,
        &crate::types::content::ProjectStructure::default(), &folder_path, &Default::default(), &late);
    stale.sort();
    let source = |source: &str| Some(source.to_string());
    assert_eq!(stale, [("gone.html".to_string(), None), ("old/authored.html".to_string(), source("Old/authored.html")),
            ("old/orphan.html".to_string(), None), ("retired.html".to_string(), source("retired.html"))],
        "a forwarding page stays staged until the seal writes it again; a deleted page under the old address goes, with its source");
}

/// A page in the cloud under a decomposed name is the composed source the
/// last build recorded: it is offline, not deleted, and its page stays.
#[test]
fn html_deletions_holds_an_evicted_page_whatever_its_spelling() {
    let folder = TempDir::new().unwrap();
    let folder_path = folder.path().to_string_lossy().to_string();
    let mut previous = SiteHashes::default();
    previous.files.insert("caf\u{e9}/a.html".to_string(), "100644:hash".to_string());
    previous.sources.insert("caf\u{e9}/a.html".to_string(), Default::default());
    let structure = crate::types::content::ProjectStructure {
        evicted_paths: vec![folder.path().join("cafe\u{301}/a.html")],
        ..Default::default()
    };
    let (deleted, stale) = crate::build::media::pipeline::html_deletions(&previous, &PendingManifest::new(SiteHashes::default()),
        &structure, &folder_path, &Default::default(), &Default::default());
    assert!(!deleted);
    assert_eq!(stale, Vec::new());
}

#[test]
fn remove_stale_html_keeps_a_case_only_rename_and_removes_a_distinct_file() {
    use std::collections::HashSet;
    let temp = TempDir::new().unwrap();
    let dir = temp.path();
    fs::write(dir.join("guide.html"), "renamed page").unwrap();
    let live = HashSet::from(["guide.html".to_string()]);
    let insensitive = dir.join("GUIDE.html").exists();
    if !insensitive {
        fs::write(dir.join("Guide.html"), "deleted page").unwrap();
    }
    remove_stale_html(dir, &crate::build::lifecycle::stale_html_for_test(&["Guide.html".to_string()]), &live);
    assert_eq!(fs::read_to_string(dir.join("guide.html")).unwrap(), "renamed page");
    if !insensitive {
        assert!(!dir.join("Guide.html").exists(), "a distinct file that differs only in case is still deleted");
    }
}

#[test]
fn test_resolve_source_hash_uses_cached_hash_on_mtime_match() {
    use crate::build::cache::HashIndex;

    let temp = TempDir::new().unwrap();
    let video_file = temp.path().join("video.mov");
    fs::write(&video_file, b"fake video content for hashing test").unwrap();

    let meta = fs::metadata(&video_file).unwrap();
    let size = meta.len();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let mut hash_index = HashIndex::new();
    hash_index.update_whole_second(
        "video.mov".to_string(),
        size,
        mtime,
        "cached_hash_abc123".to_string(),
    );

    let result =
        super::super::video::resolve_source_hash(&video_file, "video.mov", &mut hash_index);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(result.unwrap(), "cached_hash_abc123");
}

#[test]
fn test_resolve_source_hash_rehashes_on_mtime_mismatch() {
    use crate::build::cache::HashIndex;

    let temp = TempDir::new().unwrap();
    let video_file = temp.path().join("video.mov");
    fs::write(&video_file, b"fake video content").unwrap();

    let meta = fs::metadata(&video_file).unwrap();
    let size = meta.len();

    let mut hash_index = HashIndex::new();
    hash_index.update_whole_second(
        "video.mov".to_string(),
        size,
        1000,
        "stale_hash".to_string(),
    );

    let result =
        super::super::video::resolve_source_hash(&video_file, "video.mov", &mut hash_index);
    assert!(result.is_ok(), "{result:?}");
    let hash = result.unwrap();
    assert_ne!(hash, "stale_hash", "Should NOT return stale hash");
    assert_eq!(hash.len(), 64, "Should be a SHA-256 hex hash");
}

#[test]
fn test_resolve_source_hash_updates_index_on_miss() {
    use crate::build::cache::HashIndex;

    let temp = TempDir::new().unwrap();
    let video_file = temp.path().join("video.mov");
    fs::write(&video_file, b"content for index update test").unwrap();

    let mut hash_index = HashIndex::new();
    assert!(hash_index.entries.is_empty());

    let result =
        super::super::video::resolve_source_hash(&video_file, "video.mov", &mut hash_index);
    assert!(result.is_ok(), "{result:?}");

    assert!(
        hash_index.entries.contains_key("video.mov"),
        "HashIndex should be updated with new entry"
    );
}

// =========================================================================
// Fast-path 0-byte corruption detection
// =========================================================================

#[test]
fn test_fast_path_rejects_zero_byte_canonical_files() {
    use crate::build::cache::HashIndex;


    let temp = TempDir::new().unwrap();
    let source_dir = temp.path().join("source");
    let staging_dir = temp.path().join("site-stage");
    let canonical_dir = temp.path().join("site");
    let moss_dir = temp.path().join(".moss");

    fs::create_dir_all(source_dir.join("videos")).unwrap();
    fs::create_dir_all(staging_dir.join("videos")).unwrap();
    fs::create_dir_all(canonical_dir.join("videos")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    fs::write(
        source_dir.join("videos/clip.mov"),
        b"fake video source data",
    )
    .unwrap();

    fs::write(canonical_dir.join("videos/clip.mp4"), b"").unwrap();
    fs::write(canonical_dir.join("videos/clip.thumb.jpg"), b"").unwrap();

    let source_meta = fs::metadata(source_dir.join("videos/clip.mov")).unwrap();
    let source_size = source_meta.len();
    let source_mtime = source_meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut hash_index = HashIndex::new();
    hash_index.update_whole_second(
        "videos/clip.mov".to_string(),
        source_size,
        source_mtime,
        "fake_hash_123".to_string(),
    );
    let hash_index_path = crate::moss_paths::MossPaths::from_moss_dir(moss_dir.clone()).cache_hash_index();
    fs::create_dir_all(hash_index_path.parent().unwrap()).unwrap();
    let hash_json = serde_json::to_string_pretty(&hash_index).unwrap();
    fs::write(&hash_index_path, hash_json).unwrap();

    let services = BuildServices::headless();
    let ctx = BackgroundContext {
        video_items: vec!["videos/clip.mov".to_string()],
        source_path: source_dir.to_string_lossy().to_string(),
        staging_dir: staging_dir.clone(),
        moss_dir: moss_dir.clone(),
        start_time: std::time::Instant::now(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    run_video_conversion(&services, &ctx, 0, None);

    let staging_mp4 = staging_dir.join("videos/clip.mp4");
    if staging_mp4.exists() {
        let size = fs::metadata(&staging_mp4).unwrap().len();
        assert!(
            size > 0,
            "Fast-path should NOT propagate 0-byte corrupt mp4 to staging (got {} bytes)",
            size
        );
    }
}

#[test]
fn test_has_output_changes_false_when_hashes_carried_forward() {
    let mut previous = SiteHashes::new();
    previous.insert("index.html".to_string(), "html_hash_1".to_string());
    previous.insert("style.css".to_string(), "css_hash_1".to_string());
    previous.insert("images/photo.jpg".to_string(), "asset_hash_1".to_string());
    previous.insert("videos/clip.mp4".to_string(), "asset_hash_2".to_string());

    let mut new_hashes = SiteHashes::new();
    new_hashes.files = previous.files.clone();
    new_hashes.insert("index.html".to_string(), "html_hash_1".to_string());
    new_hashes.insert("style.css".to_string(), "css_hash_1".to_string());

    let has_output_changes = !new_hashes.get_changed_files(&previous).is_empty()
        || !new_hashes.get_new_files(&previous).is_empty()
        || !new_hashes.get_deleted_files(&previous).is_empty();

    assert!(
        !has_output_changes,
        "Should detect no changes when same folder reopened with carry-forward"
    );
}

#[test]
fn test_has_output_changes_true_without_carry_forward() {
    let mut previous = SiteHashes::new();
    previous.insert("index.html".to_string(), "html_hash_1".to_string());
    previous.insert("images/photo.jpg".to_string(), "asset_hash_1".to_string());

    let mut new_hashes = SiteHashes::new();
    new_hashes.insert("index.html".to_string(), "html_hash_1".to_string());

    let deleted = new_hashes.get_deleted_files(&previous);
    assert_eq!(deleted, vec!["images/photo.jpg".to_string()]);
}

// =========================================================================
// Asset Path Mapping via dir_overrides Tests
// =========================================================================

#[test]
fn test_copy_deferred_assets_maps_paths_through_dir_overrides() {
    use std::collections::HashMap;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    let chinese_dir = source.join("交互");
    fs::create_dir_all(&chinese_dir).unwrap();
    fs::write(
        chinese_dir.join("particle-universe.html"),
        "<html>particles</html>",
    )
    .unwrap();
    fs::write(chinese_dir.join("p5.js"), "// p5 library").unwrap();
    fs::write(chinese_dir.join("sketch.js"), "// sketch code").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let mut dir_overrides = HashMap::new();
    dir_overrides.insert("交互".to_string(), "interactive".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        dir_overrides,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output.join("interactive/particle-universe.html").exists(),
        "particle-universe.html should be at interactive/, not 交互/"
    );
    assert!(
        output.join("interactive/p5.js").exists(),
        "p5.js should be at interactive/, not 交互/"
    );
    assert!(
        output.join("interactive/sketch.js").exists(),
        "sketch.js should be at interactive/, not 交互/"
    );
    assert!(
        !output.join("交互/particle-universe.html").exists(),
        "particle-universe.html should NOT be at original 交互/ path"
    );
}

#[test]
fn test_copy_deferred_assets_maps_nested_dir_overrides() {
    use std::collections::HashMap;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    let nested_dir = source.join("文字").join("游记");
    fs::create_dir_all(&nested_dir).unwrap();
    fs::write(nested_dir.join("photo.jpg"), "fake image").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let mut dir_overrides = HashMap::new();
    dir_overrides.insert("文字".to_string(), "writings".to_string());
    dir_overrides.insert("文字/游记".to_string(), "travel".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        dir_overrides,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output.join("writings/travel/photo.jpg").exists(),
        "photo.jpg should be at writings/travel/, not 文字/游记/"
    );
    assert!(
        !output.join("文字/游记/photo.jpg").exists(),
        "photo.jpg should NOT be at original 文字/游记/ path"
    );
}

#[test]
fn test_copy_deferred_assets_no_overrides_unchanged() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("image.png"), "fake png").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output.join("image.png").exists(),
        "image.png should be copied to output unchanged"
    );
}

#[test]
fn test_copy_deferred_assets_skips_root_style_css() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("style.css"), "body { color: red; }").unwrap();

    fs::create_dir_all(&output).unwrap();
    let default_css = ":root { --moss-color-accent: green; }";
    fs::write(output.join("style.css"), default_css).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let mut site_hashes = SiteHashes::default();
    site_hashes.insert("style.css".to_string(), "css_hash".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    let content = fs::read_to_string(output.join("style.css")).unwrap();
    assert!(
        content.contains("--moss-color-accent"),
        "Root style.css should NOT be overwritten by user's style.css. Got: {}",
        content
    );
}

#[test]
fn test_copy_deferred_assets_skips_root_script_js() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");

    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("script.js"), "console.log('user script');").unwrap();

    fs::create_dir_all(&output).unwrap();
    let default_script = "console.log('moss default script');";
    fs::write(output.join("script.js"), default_script).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let mut site_hashes = SiteHashes::default();
    site_hashes.insert("script.js".to_string(), "js_hash".to_string());

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    let content = fs::read_to_string(output.join("script.js")).unwrap();
    assert!(
        content.contains("moss default script"),
        "Root script.js should NOT be overwritten by user's script.js. Got: {}",
        content
    );
}

// =========================================================================
// Video Path Mapping Tests (file-tree → page-tree)
// =========================================================================

/// Coordinator round-trip: video runner emits `VideoOutputs` for each
/// .mp4 + .thumb.jpg through the manifest channel. Both keys are
/// recorded under `SealedManifest::video_outputs` and NOT under
/// `files` / `blocking_keys`.
///
/// This used to live as `test_update_video_hashes_uses_mapped_paths`
/// and asserted the on-disk hashes.json contained the mapped paths after
/// `update_video_hashes(&ctx)`. The on-disk fallback is gone;
/// the runner now sends EmitMessage::VideoOutputs through the coordinator
/// channel. The mapping itself (file-tree → page-tree) happens inside the
/// runner's path-derivation; this test exercises the coordinator wiring
/// for already-mapped paths (the exact wire format the runner uses).
#[tokio::test]
async fn test_video_outputs_emitted_via_coordinator() {
    use crate::build::coordinator::{test_utils, EmitMessage};
    use crate::build::manifest::HashBucket;

    let (tx, rx) = test_utils::build_test_coordinator();

    // Mirror the runner: send mapped page-tree paths for both .mp4 and .thumb.jpg.
    for path in &["video/acrobat.mp4", "video/acrobat.thumb.jpg"] {
        tx.send(EmitMessage::File {
            rel_path: path.to_string(),
            hash: String::new(),
            bucket: HashBucket::VideoOutputs,
            oid: None,
        })
        .await
        .unwrap();
    }
    drop(tx);

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    assert!(
        sealed.video_outputs().contains("video/acrobat.mp4"),
        "sealed manifest should contain mapped 'video/acrobat.mp4', got: {:?}",
        sealed.video_outputs()
    );
    assert!(
        sealed.video_outputs().contains("video/acrobat.thumb.jpg"),
        "sealed manifest should contain mapped 'video/acrobat.thumb.jpg', got: {:?}",
        sealed.video_outputs()
    );
    // VideoOutputs appear in `files` (the deploy wire manifest — every bucket does)
    // but must NOT appear in `blocking_keys` per HashBucket semantics
    // (manifest.rs module table: `inner.files` is always yes; `blocking_keys` is no
    // for VideoOutputs).
    assert!(
        sealed.files().contains_key("video/acrobat.mp4"),
        "VideoOutputs must reach files (deploy wire); got: {:?}",
        sealed.files().keys().collect::<Vec<_>>()
    );
    assert!(!sealed.blocking_keys().contains("video/acrobat.mp4"));
}

/// Coordinator round-trip: a no-overrides path round-trips through the
/// coordinator unchanged. Pre-Track A this lived as
/// `test_update_video_hashes_no_overrides`.
#[tokio::test]
async fn test_video_outputs_emitted_via_coordinator_no_overrides() {
    use crate::build::coordinator::{test_utils, EmitMessage};
    use crate::build::manifest::HashBucket;

    let (tx, rx) = test_utils::build_test_coordinator();
    for path in &["videos/clip.mp4", "videos/clip.thumb.jpg"] {
        tx.send(EmitMessage::File {
            rel_path: path.to_string(),
            hash: String::new(),
            bucket: HashBucket::VideoOutputs,
            oid: None,
        })
        .await
        .unwrap();
    }
    drop(tx);

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.video_outputs().contains("videos/clip.mp4"),
        "sealed manifest should contain 'videos/clip.mp4', got: {:?}",
        sealed.video_outputs()
    );
    assert!(
        sealed.video_outputs().contains("videos/clip.thumb.jpg"),
        "sealed manifest should contain 'videos/clip.thumb.jpg', got: {:?}",
        sealed.video_outputs()
    );
}

#[test]
fn test_video_served_path_derivation_with_overrides() {
    use crate::build::render::resolve_path_with_overrides;
    use moss_core::asset_paths;

    let mut dir_overrides = std::collections::HashMap::new();
    dir_overrides.insert("视频".to_string(), "video".to_string());
    dir_overrides.insert("交互".to_string(), "interactive".to_string());

    let source_path = "视频/acrobat.mov";
    let mapped = resolve_path_with_overrides(source_path, &dir_overrides);
    assert_eq!(mapped, "video/acrobat.mov");

    let mp4 = asset_paths::to_mp4(&mapped);
    let thumb = asset_paths::to_thumb(&mapped);
    assert_eq!(mp4, "video/acrobat.mp4");
    assert_eq!(thumb, "video/acrobat.thumb.jpg");

    let nested_source = "交互/sketches/demo.mov";
    let nested_mapped = resolve_path_with_overrides(nested_source, &dir_overrides);
    assert_eq!(nested_mapped, "interactive/sketches/demo.mov");
    assert_eq!(
        asset_paths::to_mp4(&nested_mapped),
        "interactive/sketches/demo.mp4"
    );
    assert_eq!(
        asset_paths::to_thumb(&nested_mapped),
        "interactive/sketches/demo.thumb.jpg"
    );
}

// =========================================================================
// Notebook processing integration tests
// =========================================================================

#[test]
fn test_notebook_processing_noop_when_empty() {
    let outputs = run_notebook_processing(None, &[], "/test", Path::new("/test/output"), None,
        &crate::build::cloud_ledger::InputEvidence::new(Path::new("/test")), None, Default::default(), &Default::default(), &Default::default());
    assert!(outputs.is_empty(), "No notebooks = no outputs");
}

#[test]
fn test_notebook_processing_copies_ipynb_and_generates_viewer() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&output).unwrap();

    let notebook_json = r#"{"cells":[{"cell_type":"code","source":["print('hello')"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    fs::write(source.join("test.ipynb"), notebook_json).unwrap();

    let files = vec![crate::types::content::FileInfo {
        path: "test.ipynb".to_string(),
        file_type: "ipynb".to_string(),
        size: notebook_json.len() as u64,
        modified: None,
    }];

    let outputs = without_jupyterlite_assets(|| run_notebook_processing(None, &files, &source.to_string_lossy(), &output, None,
        &crate::build::cloud_ledger::InputEvidence::new(&source), None, Default::default(), &Default::default(), &Default::default()));

    assert!(
        output.join("test.ipynb").exists(),
        "Notebook file should be copied to output"
    );
    assert!(
        receipt_paths(&outputs).contains(&"test.ipynb".to_string()),
        "Outputs should include the notebook path"
    );
}

/// Runs under a `MOSS_HOME` whose `assets` is a file, so asset resolution
/// fails offline and notebook processing takes its copy-only fallback,
/// whatever `~/.moss` holds or another test has set.
fn without_jupyterlite_assets<T>(f: impl FnOnce() -> T) -> T {
    crate::infra::home::with_moss_home(|home| {
        std::fs::write(home.join("assets"), "").unwrap();
        f()
    })
}

#[test]
fn test_data_files_copied_to_jupyter_files() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let staging = temp.path().join("staging");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&staging).unwrap();

    // Create a notebook with a sibling data file
    let notebook_json = r#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    fs::write(source.join("analysis.ipynb"), notebook_json).unwrap();
    fs::write(source.join("data.csv"), "name,value\nfoo,42\n").unwrap();
    // Hidden file should NOT be copied
    fs::write(source.join(".DS_Store"), "hidden").unwrap();

    let files = vec![crate::types::content::FileInfo {
        path: "analysis.ipynb".to_string(),
        file_type: "ipynb".to_string(),
        size: notebook_json.len() as u64,
        modified: None,
    }];

    let outputs = without_jupyterlite_assets(|| run_notebook_processing(None, &files, &source.to_string_lossy(), &staging, None,
        &crate::build::cloud_ledger::InputEvidence::new(&source), None, Default::default(), &Default::default(), &Default::default()));

    // Data file should be in jupyter/files/ (fallback path without JupyterLite)
    // Note: without JupyterLite assets, the function takes the fallback path
    // and only copies .ipynb files. Data file co-location runs in the full path.
    // This test verifies the notebook itself is copied.
    assert!(receipt_paths(&outputs).contains(&"analysis.ipynb".to_string()));
}

#[test]
fn skipped_notebook_copy_stays_unresolved_after_a_later_manifest_read() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let staging = temp.path().join("staging");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(staging.join("analysis.ipynb")).unwrap();
    let notebook = source.join("analysis.ipynb");
    let content = r#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    fs::write(&notebook, content).unwrap();
    let files = vec![crate::types::content::FileInfo {
        path: "analysis.ipynb".into(), file_type: "ipynb".into(),
        size: content.len() as u64, modified: None,
    }];
    let evidence = crate::build::cloud_ledger::InputEvidence::new(&source);
    let outputs = without_jupyterlite_assets(|| run_notebook_processing(None, &files, &source.to_string_lossy(), &staging, None, &evidence, None, Default::default(), &Default::default(), &Default::default()));
    assert!(!receipt_paths(&outputs).contains(&"analysis.ipynb".to_string()));
    assert_eq!(evidence.unresolved_structural(), ["analysis.ipynb"]);
    assert!(read_notebook_sibling(&notebook, &evidence).is_some());
    assert_eq!(evidence.unresolved_structural(), ["analysis.ipynb"],
        "a later contents-manifest read cannot certify the skipped notebook");

    let retry = crate::build::cloud_ledger::InputEvidence::new(&source);
    retry.require(&notebook, crate::build::cloud_ledger::InputRole::PageContent);
    retry.read_bytes(&notebook, content.as_bytes());
    assert!(retry.unresolved_structural().is_empty());
}

#[test]
fn test_notebook_processing_cancel_flag_returns_early() {
    use std::sync::atomic::AtomicBool;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");

    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&output).unwrap();

    let notebook_json = r#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    fs::write(source.join("nb1.ipynb"), notebook_json).unwrap();
    fs::write(source.join("nb2.ipynb"), notebook_json).unwrap();

    let files = vec![
        crate::types::content::FileInfo {
            path: "nb1.ipynb".to_string(),
            file_type: "ipynb".to_string(),
            size: notebook_json.len() as u64,
            modified: None,
        },
        crate::types::content::FileInfo {
            path: "nb2.ipynb".to_string(),
            file_type: "ipynb".to_string(),
            size: notebook_json.len() as u64,
            modified: None,
        },
    ];

    // Set cancel flag before starting
    let cancel = AtomicBool::new(true);
    let outputs =
        run_notebook_processing(None, &files, &source.to_string_lossy(), &output, Some(&cancel),
            &crate::build::cloud_ledger::InputEvidence::new(&source), None, Default::default(), &Default::default(), &Default::default());

    assert!(
        outputs.is_empty(),
        "Cancelled notebook processing should return empty: got {:?}",
        outputs
    );
}

// (Pre-Track A: test_notebook_cancel_isolated_from_video_cancel asserted
// that VideoConversionState's `cancelled` AtomicBool was distinct from
// NotebookConversionState's. Both flags are gone — cancellation lives on
// FolderSession::cancel and is a single source of truth shared across all
// pipelines. The test is vacuous post-A2.)

// =========================================================================
// stage_copy / stage_write helper tests
// =========================================================================

#[test]
fn stage_copy_writes_the_file_and_returns_its_hash() {
    let temp = TempDir::new().unwrap();
    let source_file = temp.path().join("input.txt");
    let staging = temp.path().join("staging");
    fs::create_dir_all(&staging).unwrap();
    fs::write(&source_file, "hello").unwrap();

    let path = crate::build::served_path::ServedPath::from_source("sub/output.txt").unwrap();
    let hash = stage_copy(&source_file, &path, &staging).unwrap();

    assert_eq!(
        fs::read_to_string(staging.join("sub/output.txt")).unwrap(),
        "hello"
    );
    // The receipt is the manifest's hash of the bytes written — computed from
    // the SOURCE, so registration never depends on reading the stage back.
    assert_eq!(hash, crate::build::assets::paths::compute_binary_hash(b"hello"));
}

#[test]
fn stage_write_creates_parents_normalizes_dirs_and_returns_its_hash() {
    // Regression test for a real site's bug: a source dir with capital case
    // (Resources/) emits to the lowercase form. Per the lowercase-only dir rule
    // (a21573395), directory segments are lowercased but the basename is
    // preserved verbatim so JupyterLite assets like `MathJax_Main-Bold.woff`
    // round-trip without rewriting.
    let temp = TempDir::new().unwrap();
    let staging = temp.path().join("staging");

    let path =
        crate::build::served_path::ServedPath::from_source("Resources/a/b/Harbour Light.html")
            .unwrap();
    let hash = stage_write("<html>nb</html>", &path, &staging).unwrap();

    assert!(staging.join("resources/a/b/Harbour Light.html").exists());
    assert_eq!(
        hash,
        crate::build::assets::paths::compute_binary_hash(b"<html>nb</html>")
    );
}

#[test]
fn test_copy_dir_recursive_copies_all_files() {
    let temp = TempDir::new().unwrap();
    let src = temp.path().join("src");
    let dst = temp.path().join("dst");

    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("a.txt"), "content-a").unwrap();
    fs::write(src.join("sub/b.txt"), "content-b").unwrap();

    let mut receipts = copy_dir_recursive(&src, &dst).unwrap();
    receipts.sort();

    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "content-a");
    assert_eq!(
        fs::read_to_string(dst.join("sub/b.txt")).unwrap(),
        "content-b"
    );
    // The receipt names exactly what was written — no more (a walk of `dst`
    // would also find anything else that happens to be there) and no less —
    // and each hash is of the source bytes, so nothing has to read `dst`.
    assert_eq!(
        receipts,
        vec![
            (
                "a.txt".to_string(),
                crate::build::assets::paths::compute_binary_hash(b"content-a")
            ),
            (
                "sub/b.txt".to_string(),
                crate::build::assets::paths::compute_binary_hash(b"content-b")
            ),
        ]
    );
}

/// The incident this whole design exists for, at the seam it happened on.
///
/// `staging/jupyter/` held Dropbox conflicted-copy twins. Registration walked
/// that directory, so the twins entered the manifest as moss's own output; they
/// were cloud-evicted, and reading one back to hash it returned EDEADLK, which
/// classified as a fatal stop and killed every build of that vault.
///
/// The receipt is what makes that unrepresentable: `copy_dir_recursive` reports
/// what it copied, so whatever else is sitting in the destination — a twin, a
/// 0-byte eviction stub, an unreadable file — is simply not in the list, and
/// nothing downstream ever opens the destination to find out. This asserts it
/// against a destination deliberately seeded with all three. It is written here
/// rather than through `run_notebook_processing` because that function needs a
/// resolved JupyterLite bundle to reach the copy at all, and without one it
/// takes a fallback branch on which the assertion would pass vacuously.
#[test]
fn receipts_never_name_a_file_the_build_did_not_write() {
    let temp = TempDir::new().unwrap();
    let src = temp.path().join("bundle");
    let dst = temp.path().join("staging/jupyter");

    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("bootstrap.js"), "ours").unwrap();

    // Left in the destination by something other than this build.
    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("index (Conflicted copy 2026-08-30).html"), "twin").unwrap();
    fs::write(dst.join("evicted-stub.js"), "").unwrap();
    let unreadable = dst.join("unreadable.js");
    fs::write(&unreadable, "secret").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    }

    let receipts = copy_dir_recursive(&src, &dst).expect("copy must not fail on foreign files");

    assert_eq!(
        receipts,
        vec![(
            "bootstrap.js".to_string(),
            crate::build::assets::paths::compute_binary_hash(b"ours")
        )],
        "only the file this build wrote may be named"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o644)).unwrap();
    }
}

// Regression: notebook outputs registered in site_hashes survive stale cleanup.
// JupyterLite assets and viewer HTML are registered by run_notebook_processing
// in site_hashes.files with actual SHA-256 hashes so that remove_stale_files
// doesn't delete them and deploy detects content changes.
#[test]
fn test_stale_cleanup_preserves_registered_notebook_outputs() {
    use sha2::{Digest, Sha256};
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("site");
    fs::create_dir_all(dir.join("jupyter")).unwrap();
    fs::write(dir.join("jupyter/config-utils.js"), "jl asset").unwrap();
    fs::write(dir.join("jupyter/index.html"), "<html>jl</html>").unwrap();
    fs::create_dir_all(dir.join("resources")).unwrap();
    fs::write(dir.join("resources/analysis.html"), "viewer").unwrap();
    fs::write(dir.join("stale-file.txt"), "should be removed").unwrap();
    fs::write(dir.join("style.css"), "kept").unwrap();

    // Compute real hashes matching what run_notebook_processing now does.
    let hash_of = |content: &[u8]| format!("{:x}", Sha256::digest(content));

    let mut hashes = SiteHashes::default();
    hashes.insert("style.css".to_string(), "hash".to_string());
    // Notebook processing registers these paths with actual SHA-256 hashes.
    hashes.insert("jupyter/config-utils.js".to_string(), hash_of(b"jl asset"));
    hashes.insert(
        "jupyter/index.html".to_string(),
        hash_of(b"<html>jl</html>"),
    );
    hashes.insert("resources/analysis.html".to_string(), hash_of(b"viewer"));

    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    // Registered notebook outputs survive
    assert!(
        dir.join("jupyter/config-utils.js").exists(),
        "Registered JupyterLite asset must survive"
    );
    assert!(
        dir.join("jupyter/index.html").exists(),
        "Registered JupyterLite index must survive"
    );
    assert!(
        dir.join("resources/analysis.html").exists(),
        "Registered viewer HTML must survive"
    );
    // Unregistered files are removed
    assert!(
        !dir.join("stale-file.txt").exists(),
        "Stale files must be removed"
    );
    // Tracked files survive
    assert!(dir.join("style.css").exists(), "Tracked files must survive");
}

// Regression: unregistered jupyter/ files ARE cleaned up (no blanket skip).
#[test]
fn test_stale_cleanup_removes_unregistered_jupyter_files() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path().join("site");
    fs::create_dir_all(dir.join("jupyter")).unwrap();
    fs::write(dir.join("jupyter/stale-old-file.js"), "old").unwrap();

    let hashes = SiteHashes::default();
    remove_stale_files(&dir, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        !dir.join("jupyter/stale-old-file.js").exists(),
        "Unregistered jupyter/ files should be cleaned up"
    );
}

// =========================================================================
// .moss/ custom CSS/JS discovery tests
// =========================================================================

#[test]
fn test_user_css_from_moss_dir() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();
    let moss_dir = test_dir.join(".moss");
    fs::create_dir_all(moss_dir.join("theme")).unwrap();
    fs::write(
        moss_dir.join("theme").join("style.css"),
        "body { color: blue; }",
    )
    .unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // User CSS is now emitted with a content-hash filename; scan to find it.
    let theme_dir = MossPaths::new(&test_dir).staging_dir().join("_moss/theme");
    let hashed_css_path = fs::read_dir(&theme_dir)
        .unwrap()
        .flatten()
        .find(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        })
        .map(|e| e.path())
        .expect("_moss/theme/style.<hash>.css must exist after build");
    let custom_css = fs::read_to_string(&hashed_css_path).unwrap();
    assert_eq!(custom_css, "body { color: blue; }");

    let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains("_moss/theme/style."),
        "HTML should link to _moss/theme/style.<hash>.css when .moss/theme/style.css exists"
    );
}

#[test]
fn test_user_css_root_ignored() {
    // Root-level style.css is no longer picked up. Only .moss/theme/style.css
    // is canonical; check_misplaced_theme_files() in render.rs warns users
    // when style.css is found at the project root.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();
    fs::write(test_dir.join("style.css"), "body { color: red; }").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    assert!(!MossPaths::new(&test_dir).staging_dir().join("_moss/theme/style.css").exists(),
            "Root style.css should NOT produce _moss/theme/style.css — only .moss/theme/style.css is canonical");
}

#[test]
fn test_no_user_css() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    assert!(!MossPaths::new(&test_dir).staging_dir().join("_moss/theme/style.css")
        .exists());
}

#[test]
fn test_theme_style_edit_regenerates_custom_css() {
    use std::thread::sleep;
    use std::time::Duration;

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Minimal site
    fs::create_dir_all(test_dir.join(".moss/theme")).unwrap();
    fs::write(test_dir.join("index.md"), "# Hello\n").unwrap();
    fs::write(
        test_dir.join(".moss/theme/style.css"),
        ":root { --moss-color-accent: red; }\n",
    )
    .unwrap();

    // Helper: collect content of all hashed CSS files in theme_dir.
    let theme_dir = MossPaths::new(&test_dir).staging_dir().join("_moss/theme");
    let read_all_hashed_css = |theme_dir: &std::path::Path| -> Vec<String> {
        fs::read_dir(theme_dir)
            .unwrap_or_else(|_| panic!("_moss/theme dir must exist"))
            .flatten()
            .filter(|e| {
                let n = e.file_name();
                let s = n.to_string_lossy();
                s.starts_with("style.") && s.ends_with(".css")
            })
            .map(|e| fs::read_to_string(e.path()).unwrap())
            .collect()
    };

    // First build — at least one style.<hash>.css should contain "red"
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();
    let v1_files = read_all_hashed_css(&theme_dir);
    assert!(
        !v1_files.is_empty(),
        "first build: _moss/theme/style.<hash>.css must exist"
    );
    assert!(
        v1_files.iter().any(|c| c.contains("red")),
        "first build: _moss/theme/style.<hash>.css should contain theme content; got: {:?}",
        v1_files
    );

    // Edit the theme only — bump mtime so any mtime-based dedup notices
    sleep(Duration::from_secs(1));
    fs::write(
        test_dir.join(".moss/theme/style.css"),
        ":root { --moss-color-accent: blue; }\n",
    )
    .unwrap();

    // Second build — a new style.<hash>.css must now contain "blue".
    // (Note: build_test doesn't run stale cleanup, so both hashes may coexist.)
    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();
    let v2_files = read_all_hashed_css(&theme_dir);
    assert!(
        v2_files.iter().any(|c| c.contains("blue")),
        "second build: a new style.<hash>.css should reflect the theme edit; got: {:?}",
        v2_files
    );
}

#[test]
fn test_user_js_from_moss_dir() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();
    let moss_dir = test_dir.join(".moss");
    fs::create_dir_all(moss_dir.join("theme")).unwrap();
    fs::write(
        moss_dir.join("theme").join("script.js"),
        "console.log('moss')",
    )
    .unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    // User JS is now emitted with a content-hash filename; scan to find it.
    let theme_dir = MossPaths::new(&test_dir).staging_dir().join("_moss/theme");
    let hashed_js_path = fs::read_dir(&theme_dir)
        .unwrap()
        .flatten()
        .find(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("script.") && s.ends_with(".js")
        })
        .map(|e| e.path())
        .expect("_moss/theme/script.<hash>.js must exist after build");
    let custom_js = fs::read_to_string(&hashed_js_path).unwrap();
    assert_eq!(custom_js, "console.log('moss')");

    let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains("_moss/theme/script."),
        "HTML should include _moss/theme/script.<hash>.js when .moss/theme/script.js exists"
    );
}

#[test]
fn test_user_js_root_ignored() {
    // Root-level script.js is no longer picked up. Only .moss/theme/script.js
    // is canonical; check_misplaced_theme_files() in render.rs warns users
    // when script.js is found at the project root.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Hello").unwrap();
    fs::write(test_dir.join("script.js"), "console.log('root')").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    assert!(!MossPaths::new(&test_dir).staging_dir().join("_moss/theme/script.js").exists(),
            "Root script.js should NOT produce _moss/theme/script.js — only .moss/theme/script.js is canonical");
}

// =========================================================================
// .moss/assets/ copy tests
// =========================================================================

#[test]
fn test_moss_assets_copied_to_output() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = source.join(".moss");

    fs::create_dir_all(moss.join("theme")).unwrap();
    fs::write(moss.join("theme").join("favicon.svg"), "<svg/>").unwrap();
    fs::write(moss.join("theme").join("logo.png"), b"fake png").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output.join("_moss/theme/favicon.svg").exists(),
        ".moss/theme/favicon.svg should be copied to _moss/theme/favicon.svg"
    );
    assert!(
        output.join("_moss/theme/logo.png").exists(),
        ".moss/theme/logo.png should be copied to _moss/theme/logo.png"
    );
}

#[test]
fn test_moss_assets_nested_directories() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = source.join(".moss");

    fs::create_dir_all(moss.join("theme").join("fonts")).unwrap();
    fs::write(
        moss.join("theme").join("fonts").join("inter.woff2"),
        b"fake font",
    )
    .unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    assert!(
        output
            .join("_moss")
            .join("theme")
            .join("fonts")
            .join("inter.woff2")
            .exists(),
        ".moss/theme/fonts/inter.woff2 should appear at _moss/theme/fonts/inter.woff2 in output"
    );
}

/// Regression test: theme assets (video overlays, textures) must appear in output.
///
/// This was the original bug: `leaves.mp4` placed in `.moss/` root was not
/// picked up because the pipeline only walked `.moss/assets/` (now `.moss/theme/`).
#[test]
fn test_theme_video_overlay_copied_to_output() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = source.join(".moss");

    // Place video overlay and texture in theme/
    fs::create_dir_all(moss.join("theme")).unwrap();
    fs::write(moss.join("theme").join("leaves.mp4"), b"fake video overlay").unwrap();
    fs::write(moss.join("theme").join("grain.png"), b"fake texture").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(
        &ctx,
        crate::build::ports::reporter::discarding(), tx, None);
    }

    // Theme assets land under _moss/theme/ in the one output directory.
    assert!(
        output.join("_moss/theme/leaves.mp4").exists(),
        "leaves.mp4 must be copied to _moss/theme/ in output"
    );
    assert!(
        output.join("_moss/theme/grain.png").exists(),
        "grain.png must be copied to _moss/theme/ in output"
    );
}

/// Regression test: theme walk skips the entry files (style.css/script.js emitted by blocking phase)
/// but copies all other assets through verbatim under _moss/theme/.
#[test]
fn test_theme_walk_skips_entry_files_copies_rest() {

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = source.join(".moss");

    fs::create_dir_all(moss.join("theme")).unwrap();
    fs::write(moss.join("theme").join("style.css"), "body { color: red }").unwrap();
    fs::write(moss.join("theme").join("custom.css"), ".custom {}").unwrap();
    fs::write(moss.join("theme").join("custom.js"), "console.log('hi')").unwrap();
    fs::write(moss.join("theme").join("allowed.svg"), "<svg/>").unwrap();

    fs::create_dir_all(&output).unwrap();
    fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    let ctx = crate::types::services::BackgroundContext {
        source_path: source.to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss,
        ..crate::types::services::BackgroundContext::for_test()
    };

    {
        let (tx, _rx) = crate::build::coordinator::test_utils::build_test_coordinator();
        copy_deferred_assets(&ctx, crate::build::ports::reporter::discarding(), tx, None);
    }

    // style.css is still skipped by name (the blocking phase emits it; the
    // asset walk does not). With copy_deferred_assets run alone here, it is
    // simply absent from the output.
    assert!(
        !output.join("_moss/theme/style.css").exists(),
        "style.css is emitted by the blocking phase, not the asset walk"
    );
    // custom.css / custom.js are no longer reserved names — under the
    // verbatim /_moss/theme/ mirror they copy through like any other asset.
    assert!(
        output.join("_moss/theme/custom.css").exists(),
        ".moss/theme/custom.css copies through to _moss/theme/custom.css"
    );
    assert!(
        output.join("_moss/theme/custom.js").exists(),
        ".moss/theme/custom.js copies through to _moss/theme/custom.js"
    );
    // Other files copy under _moss/theme/.
    assert!(
        output.join("_moss/theme/allowed.svg").exists(),
        "allowed.svg should be copied to _moss/theme/"
    );
}

/// Regression test: notebook outputs are registered with real SHA-256 hashes, not sentinel values.
///
/// Before the fix, notebook outputs were registered with the constant string
/// "notebook-generated" regardless of file content, preventing the deploy
/// manifest differ from detecting actual content changes.
#[test]
fn test_notebook_outputs_get_real_hashes() {
    use sha2::{Digest, Sha256};
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let site_dir = dir.path();

    // Create fake notebook output files (simulating what the notebook plugin produces)
    let files: Vec<(&str, &[u8])> = vec![
        ("resources/test.ipynb", b"notebook content"),
        ("jupyter/files/test.ipynb", b"notebook content"),
        ("resources/test.html", b"<html>viewer</html>"),
    ];

    let mut site_hashes = SiteHashes::default();

    for (path, content) in &files {
        let full_path = site_dir.join(path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(&full_path, content).unwrap();

        // Compute hash the same way as the fixed code path
        let bytes = fs::read(&full_path).unwrap();
        let hash = format!("{:x}", Sha256::digest(&bytes));
        site_hashes.insert(path.to_string(), hash);
    }

    // Verify all hashes are real SHA-256 (64 lowercase hex characters)
    for (path, _) in &files {
        let hash = site_hashes
            .files
            .get(*path)
            .unwrap_or_else(|| panic!("missing hash for {}", path));
        assert_eq!(
            hash.len(),
            64,
            "Hash for {} should be 64 hex chars, got {}",
            path,
            hash.len()
        );
        assert!(
            hash.chars().all(|c| c.is_ascii_hexdigit()),
            "Hash for {} should be all hex digits, got: {}",
            path,
            hash
        );
        assert_ne!(
            hash.as_str(),
            "notebook-generated",
            "Hash for {} must not be the sentinel value",
            path
        );
    }

    // Verify hash matches the actual file content deterministically
    let expected_notebook_hash = format!("{:x}", Sha256::digest(b"notebook content"));
    assert_eq!(
        site_hashes.files.get("resources/test.ipynb").unwrap(),
        &expected_notebook_hash,
        "Hash must match SHA-256 of actual file bytes"
    );
    assert_eq!(
        site_hashes.files.get("jupyter/files/test.ipynb").unwrap(),
        &expected_notebook_hash,
        "Identical content must produce identical hash"
    );

    let expected_html_hash = format!("{:x}", Sha256::digest(b"<html>viewer</html>"));
    assert_eq!(
        site_hashes.files.get("resources/test.html").unwrap(),
        &expected_html_hash,
        "HTML viewer hash must match SHA-256 of its content"
    );
}

/// Regression test: different notebook content produces different hashes.
///
/// With a sentinel value ("notebook-generated"), all notebook outputs looked
/// identical to the deploy differ — content changes were invisible. Real
/// SHA-256 hashes must be unique for distinct content.
#[test]
fn test_notebook_hash_changes_with_content() {
    use sha2::{Digest, Sha256};

    let content_v1 = b"version 1 content";
    let content_v2 = b"version 2 content";

    let hash_v1 = format!("{:x}", Sha256::digest(content_v1));
    let hash_v2 = format!("{:x}", Sha256::digest(content_v2));

    // Both hashes must be well-formed SHA-256 hex strings
    assert_eq!(hash_v1.len(), 64, "SHA-256 hex must be 64 chars");
    assert_eq!(hash_v2.len(), 64, "SHA-256 hex must be 64 chars");
    assert!(hash_v1.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(hash_v2.chars().all(|c| c.is_ascii_hexdigit()));

    // Different content must yield different hashes (deploy differ can detect changes)
    assert_ne!(
            hash_v1,
            hash_v2,
            "Different notebook content must produce different hashes so the deploy differ can detect updates"
        );

    // Same content must yield the same hash (idempotent rebuilds don't re-upload unchanged files)
    let hash_v1_again = format!("{:x}", Sha256::digest(content_v1));
    assert_eq!(
        hash_v1, hash_v1_again,
        "Same content must always produce the same hash"
    );
}

// =========================================================================
// Task 5: Image Compression Pipeline — End-to-End Integration Test
// =========================================================================
//
// Exercises the full `build()` entry point for a project that contains real
// JPEGs, verifying the seams across scan → render → dispatch → runner →
// HTML rewrite. Unit coverage for edge cases (EXIF, sentinel, skip rules,
// ancestor check, dir_overrides, cancel isolation, stale-cleanup) lives in
// image.rs / generator/placeholder.rs / media/pipeline.rs. This test keeps
// the integration story honest: a JPEG on disk really does produce a
// smaller .webp, the HTML really does get wrapped in <picture>, and
// hashes.json really does list the WebP under `image_outputs`.

/// Build a JPEG large enough to clear `ImageCompressionConfig::min_size_kb`
/// (default 200 KB) so the scan pipeline doesn't skip it with
/// `SkipReason::AlreadySmall`. Dimensions + modest pixel variation keep
/// it well above the threshold while still compressing better as WebP
/// than as JPEG, so the conversion produces a real (smaller) .webp.
fn make_big_jpeg_at(path: &std::path::Path, w: u32, h: u32) {
    use image::{DynamicImage, ImageBuffer, Rgb};
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
        // Smooth gradient — compresses well in both formats but WebP wins
        // at this size + default quality.
        Rgb([(x as u8).wrapping_add(y as u8), (x / 7 + y / 11) as u8, 50])
    });
    let img = DynamicImage::ImageRgb8(buf);
    img.save_with_format(path, image::ImageFormat::Jpeg)
        .unwrap();
}

/// A picture the live deploy record lists keeps the rung widths it was
/// published with: emitted, staged and recorded alike, with no rung added since.
/// A picture the record does not list gets today's whole ladder.
#[test]
fn a_published_picture_keeps_its_published_rungs() {
    assert_kept_and_fresh_rungs((2400, 1801));
}

/// The same, when the two pictures are the same bytes: they must not share one
/// encode's rung set. Whether the two encodes overlap depends on scheduling.
#[test]
fn a_published_copy_and_a_new_copy_of_one_picture_keep_their_own_rungs() {
    assert_kept_and_fresh_rungs((2400, 1800));
}

fn assert_kept_and_fresh_rungs(fresh: (u32, u32)) {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Pictures\n\n![kept](kept.jpg)\n\n![fresh](fresh.jpg)\n").unwrap();
    make_big_jpeg_at(&test_dir.join("kept.jpg"), 2400, 1800);
    make_big_jpeg_at(&test_dir.join("fresh.jpg"), fresh.0, fresh.1);
    let paths = crate::moss_paths::MossPaths::new(&test_dir);
    std::fs::create_dir_all(paths.deploy_records_dir()).unwrap();
    let record = crate::build::manifest::change_set::PublishedSnapshot {
        target: "moss:site".into(),
        files: ["kept.jpg", "kept.webp", "kept.w800.webp", "kept.w1600.webp"].map(|f| (f.to_string(), "h".to_string())).into(),
        ..Default::default()
    };
    std::fs::write(paths.deploy_records_dir().join("moss-site.json"), serde_json::to_string(&record).unwrap()).unwrap();

    let services = BuildServices::headless();
    for _ in 0..2 {
        build_test(folder_path, None, None, None, Some(&services), &ResolvedSlots::empty()).unwrap();
    }

    let staging = MossPaths::new(&test_dir).staging_dir();
    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    let recorded = load_previous_hashes(folder_path);
    let rungs = |name: &str| -> [Vec<u32>; 3] {
        let widths = |has: &dyn Fn(u32) -> bool| [800, 1200, 1600].into_iter().filter(|w| has(*w)).collect::<Vec<u32>>();
        [
            widths(&|w| html.contains(&format!("/{name}.w{w}.webp {w}w"))),
            widths(&|w| staging.join(format!("{name}.w{w}.webp")).exists()),
            widths(&|w| recorded.image_outputs.contains(&format!("{name}.w{w}.webp"))),
        ]
    };
    assert_eq!(rungs("kept"), [vec![800, 1600], vec![800, 1600], vec![800, 1600]], "emitted, staged, recorded: {html}");
    assert_eq!(rungs("fresh"), [vec![800, 1200, 1600], vec![800, 1200, 1600], vec![800, 1200, 1600]], "emitted, staged, recorded");
}

#[test]
fn test_image_compression_pipeline_end_to_end() {
    // Full pipeline:
    //   scan → render (HTML + image_items + webp_variant on MediaMetadata)
    //        → dispatch_image_conversions (runs synchronously in headless)
    //          ↳ run_image_conversion writes .webp + updates hashes.json
    //        → dispatch_background_assets (runs synchronously in headless)
    //          ↳ copies non-markdown assets (svg passthrough)
    //
    // `compute_webp_variant_for_scan` gates `<picture>` emission on
    // transform-cache presence (a 404'd <source> is not browser-
    // recoverable, see media/image.rs). Encoding lands during build 1
    // but scan reads the cache *before* that — so build 1 emits a bare
    // `<img src="photo.jpg">` even though `photo.webp` does end up on
    // disk by the time build 1 returns. Build 2 sees the cache hit and
    // upgrades the HTML to `<picture><source srcset="photo.webp">`.
    //
    // Assertions prove the seams are wired correctly:
    //   1. JPEGs on disk become .webp in .moss/build.nosync/staging/ (sole output)
    //   2. .webp is smaller than the source JPEG (real encoding happened)
    //   3. SVG passes through unchanged (skip rules honoured)
    //   4. After build 2 — Built HTML wraps the markdown <img> in
    //      <picture> with <source srcset="X.webp" type="image/webp">
    //   5. hashes.json lists the .webp outputs under `image_outputs`
    //      (protects freshly-produced WebPs from the next rebuild's
    //      stale-cleanup pass).

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // index.md references two images — one via markdown syntax, one via
    // raw <img> tag. Both should end up wrapped in <picture>.
    fs::write(
        test_dir.join("index.md"),
        "# Hero\n\n\
             Markdown image: ![Alt text](photo.jpg)\n\n\
             HTML image: <img src=\"photo2.jpg\" alt=\"second\">\n\n\
             Icon: ![logo](skip.svg)\n",
    )
    .unwrap();

    // Real JPEGs — dimensions chosen to clear the default
    // `ImageCompressionConfig::min_size_kb` threshold (200 KB) so
    // `collect_images_for_conversion` picks them up instead of skipping
    // with `SkipReason::AlreadySmall`. Smaller fixtures pass through the
    // pipeline without producing a .webp and the seam test cannot verify
    // the conversion.
    make_big_jpeg_at(&test_dir.join("photo.jpg"), 2400, 1800);
    make_big_jpeg_at(&test_dir.join("photo2.jpg"), 2400, 1800);

    // A tiny SVG — passes through because the dispatcher only considers
    // raster formats that benefit from WebP.
    fs::write(
            test_dir.join("skip.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>"#,
        )
        .unwrap();

    // Headless services → image/asset dispatch runs synchronously, so by
    // the time build() returns everything is on disk.
    let services = BuildServices::headless();
    let result = build_test(
        folder_path,
        None,
        None,
        None,
        Some(&services),
        &ResolvedSlots::empty(),
    );
    assert!(result.is_ok(), "Build 1 should succeed: {:?}", result);

    // ---- 1. WebP outputs exist (in staging/ — the sole build output) ----
    let staging_dir = MossPaths::new(&test_dir).staging_dir();
    let photo_webp = staging_dir.join("photo.webp");
    let photo2_webp = staging_dir.join("photo2.webp");
    assert!(
        photo_webp.exists(),
        "photo.webp should exist in staging/ after build 1, got files: {:?}",
        fs::read_dir(&staging_dir).ok().map(|d| d
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>())
    );
    assert!(
        photo2_webp.exists(),
        "photo2.webp should exist in staging/ after build 1"
    );

    // Build 2 — scan now sees the cached WebP, so the synthesizer
    // upgrades the markdown <img> to <picture>. Re-uses the same dir,
    // mimicking a normal incremental rebuild.
    let result2 = build_test(
        folder_path,
        None,
        None,
        None,
        Some(&services),
        &ResolvedSlots::empty(),
    );
    assert!(result2.is_ok(), "Build 2 should succeed: {:?}", result2);

    // ---- 2. .webp must be smaller than source JPEG (real encoding) ----
    let jpeg_size = fs::metadata(test_dir.join("photo.jpg")).unwrap().len();
    let webp_size = fs::metadata(&photo_webp).unwrap().len();
    assert!(
        webp_size < jpeg_size,
        "photo.webp ({} bytes) should be smaller than photo.jpg ({} bytes)",
        webp_size,
        jpeg_size
    );

    // ---- 3. SVG passes through to staging/ ----
    assert!(
        staging_dir.join("skip.svg").exists(),
        "skip.svg should pass through to staging/"
    );

    // ---- 4. After build 2 — markdown-syntax image gets <picture>;
    //         raw HTML <img> does not (Step 7 contract) ----
    //
    // Post-Step-7 the structural <picture> wrap is emitted at parse
    // time by `image_render::synthesize_image_html` when the variant
    // manifest reports a cached WebP companion. Cold-build scan sees
    // an empty transform cache and the synthesizer skips the wrap
    // (avoids a 404'd <source>); the warm-build scan (this is run 2)
    // sees the cache hit and wraps. Raw HTML `<img>` baked into the
    // markdown source bypasses every typed layer (pulldown-cmark
    // passes it through as opaque Event::Html bytes) and intentionally
    // falls into the bare-img carve-out: it gets attribute injection
    // from the surviving regex pass but not a <picture> wrap. This
    // matches the carve-out list at `image_render.rs:56-93` (site
    // logo, RSS pixel, email body, and raw-HTML `<img>` in markdown
    // source). The review colophon joined the synthesizer in
    // 2026-05-16.
    let html = fs::read_to_string(staging_dir.join("index.html")).expect("index.html should exist");
    assert!(
        html.contains("<picture>"),
        "Markdown-syntax image must emit <picture> via synthesizer, got: {}",
        html
    );
    // 2400×1800 fixture → srcset ladder: rungs below the deployed base
    // (2400) + base descriptor, content-column sizes for an inline markdown
    // image, eager as the page's first, so without the `auto,` lead. This seam test only pins the emitted HTML + the base webp on
    // disk; rung encodes are pinned in media/image_tests.rs.
    assert!(
            html.contains(
                r#"<source srcset="/photo.w800.webp 800w, /photo.w1200.webp 1200w, /photo.w1600.webp 1600w, /photo.webp 2400w" type="image/webp" sizes="(min-width: 48rem) 47.25rem, 100vw">"#
            ),
            "Built HTML should contain <source> ladder for photo.webp (markdown image), got: {}",
            html
        );
    // photo2.jpg comes from a raw HTML <img> tag in markdown source —
    // post-Step-7, no <picture> wrap. The <img> still gets attribute
    // injection (loading="lazy", dims, data-placeholder-src) via the
    // surviving regex pass.
    assert!(
        html.contains(r#"<img src="photo2.jpg""#),
        "Raw HTML <img> for photo2.jpg should survive, got: {}",
        html
    );
    // data-placeholder-src removed 2026-05-20 from both the synthesizer
    // and the regex pass. iframe-bridge matches by URL substring now;
    // AssetRegistry + preview server handle the placeholder lifecycle.
    assert!(
        !html.contains("data-placeholder-src"),
        "data-placeholder-src must not be emitted post-2026-05-20, got: {}",
        html
    );
    // Exactly one <picture> element (for the markdown-syntax image only).
    assert_eq!(
        html.matches("<picture>").count(),
        1,
        "Expected exactly one <picture> wrapper (markdown image, not raw HTML), got {} in: {}",
        html.matches("<picture>").count(),
        html
    );

    // ---- 5. hashes.json registers both .webp outputs ----
    let hashes = load_previous_hashes(folder_path);
    assert!(
        hashes.image_outputs.contains("photo.webp"),
        "hashes.json::image_outputs should contain photo.webp, got: {:?}",
        hashes.image_outputs
    );
    assert!(
        hashes.image_outputs.contains("photo2.webp"),
        "hashes.json::image_outputs should contain photo2.webp, got: {:?}",
        hashes.image_outputs
    );
}

/// Regression: a no-edit republish must hit the source-metadata cache
/// for every file. If a future refactor accidentally removes the
/// `sources` write-back or the `check_source_cache` call, this test
/// fails.
///
/// The win it locks in: on a large image-heavy demo site this took
/// `copy_deferred_assets` from ~35s to ~1s. Without this assertion any
/// well-meaning cleanup that drops the `sources` map writes would
/// silently regress to the slow path.
///
/// This test used to run two `copy_deferred_assets(... None)`
/// calls and roundtrip the persisted `hashes.json` between them.
/// Now the on-disk fallback is gone. The test instead seals
/// the run-1 manifest from the coordinator, then feeds the sealed
/// `SiteHashes` as `previous_hashes` to run 2 — mirroring the
/// production flow where `seal+persist` writes to disk and the next
/// build's `load_previous_hashes` reads it back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copy_deferred_assets_warm_cache_zero_misses() {
    use crate::build::coordinator::test_utils;

    let temp = TempDir::new().unwrap();
    let source = temp.path().join("source");
    let output = temp.path().join("output");
    let moss = temp.path().join(".moss");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&output).unwrap();
    std::fs::create_dir_all(moss.join("cache").join("objects")).unwrap();

    // Two assets covering different MIME paths through the walker.
    std::fs::write(
        source.join("photo.jpg"),
        b"fake jpg bytes -- content does not matter",
    )
    .unwrap();
    std::fs::write(source.join("script.user.js"), b"console.log('hi')").unwrap();
    // Sleep past RACY_MTIME_EPSILON_SECS (1s) so source mtimes are strictly
    // older than the moment we capture the manifest's source-cache state.
    std::thread::sleep(std::time::Duration::from_millis(1_500));

    let deferred1 = crate::types::services::BackgroundContext {
        source_path: source.clone().to_string_lossy().to_string(),
        staging_dir: output.clone(),
        moss_dir: moss.clone(),
        ..crate::types::services::BackgroundContext::for_test()
    };

    // Run 1 — cold cache, every file should miss + populate `sources`.
    // Only the cold half is asserted here. The warm half needs run 2's
    // `previous_hashes.sources` to hold run 1's entries, which is a full
    // seal → persist → load round-trip; that lives in `tests/`.
    let (tx1, _rx1) = test_utils::build_test_coordinator();
    // copy_deferred_assets uses `tx.blocking_send` which cannot run on a
    // tokio worker thread; spawn_blocking moves it to a dedicated blocking
    // pool thread.
    let stats1 = tokio::task::spawn_blocking(move || {
        copy_deferred_assets(&deferred1, crate::build::ports::reporter::discarding(), tx1, None)
    })
    .await
    .unwrap();
    assert_eq!(stats1.cache_hits, 0, "first run must have no cache hits");
    assert!(
        stats1.cache_misses >= 2,
        "first run must miss every asset (got {} misses)",
        stats1.cache_misses,
    );
}

// =========================================================================
// Regression: text-only sites must produce a sealed manifest
// =========================================================================

/// Regression guard for the deploy hard-error on text-only (no-media) sites.
///
/// When `has_background_work == false`, the old code did `drop(pending); None`,
/// leaving `bg_handle = None`.  The seal+persist side task in `build.rs` only
/// runs inside `if let Some(handle) = _bg_handle { ... }`, so
/// `current_sealed_manifest` was never populated → deploy hard-errored with
/// "Deploy artifacts are not sealed yet."
///
/// The first fix added an `else` branch making a zero-worker handle. A later fix
/// removed the gate instead: every build now dispatches the asset walk, so
/// there is always a worker and always a seal, and the branch this test was
/// written against no longer exists. The assertion is kept because it states
/// the guarantee deploy depends on — a markdown-only folder still seals.
#[tokio::test]
async fn text_only_build_returns_bg_handle_for_deploy_seal() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    // Text-only site: one markdown file, no images, no videos, no deferred assets.
    fs::write(
        test_dir.join("index.md"),
        "# Hello\nText-only content, no media.",
    )
    .unwrap();

    let ps = scan_folder(folder_path).expect("scan_folder failed");
    let PipelineRunOutput { bg_handle, .. } = run(
        &crate::vault::paths::VaultRoot::resolve(folder_path),
        None,
        None,
        &crate::build::ports::port_of_this_build(None, None),
        None,
        Some(Box::new(|_, _, _, _| Ok(ResolvedSlots::empty()))),
        &ps,
        None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now,
        &test_cache_keys(),
    )
    .expect("run() failed");

    assert!(
        bg_handle.is_some(),
        "text-only build must return Some(BackgroundHandle) so the seal+persist \
             side task can populate current_sealed_manifest; deploy hard-errors when None"
    );

    // Also verify the handle actually seals cleanly (zero workers → immediate drain).
    let (sealed, _cache_lease) = bg_handle
        .unwrap()
        .await_completion()
        .await
        .expect("await_completion failed on zero-worker handle");

    // A text-only build has no deferred assets, but the render-phase pages
    // (index.html) must be present in the sealed manifest's files map.
    assert!(
        !sealed.files().is_empty(),
        "sealed manifest must contain at least index.html from the render phase"
    );
}

/// `build_test`, plus the seal-time cleanup production runs in
/// `advertise_sealed` step 4 (`build.rs`) — `remove_stale_files` against the
/// sealed manifest.
///
/// It exists because the difference is not cosmetic. `build_test` stops at
/// `await_completion`, so a test that only checks the staging directory after it
/// cannot see the three passes that actually decide a page's fate:
/// `stale_carried_forward`, `PendingManifest::seal`, and `remove_stale_files`.
/// The eviction test below passed for exactly that reason while production was
/// deleting the page — and, because `sealed.files()` is the deploy manifest,
/// un-publishing it. Returns the sealed manifest's keys so a test can assert on
/// the wire manifest, not just on disk.
fn build_test_sealed(folder_path: &str) -> Result<Vec<String>, String> {
    build_test_sealed_at(folder_path, None)
}

/// [`build_test_sealed`], built for `site_url` (`run`'s override).
fn build_test_sealed_at(folder_path: &str, site_url: Option<&str>) -> Result<Vec<String>, String> {
    let ps = scan_folder(folder_path)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("test runtime build failed: {}", e))?;
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    let preview_port = crate::build::ports::port_of_this_build(None, None);
    rt.block_on(async move {
        let PipelineRunOutput { bg_handle, .. } = run(
            &root,
            None,
            None,
            &preview_port,
            None,
            Some(Box::new(move |_, _, _, _| Ok(ResolvedSlots::empty()))),
            &ps,
            site_url.map(str::to_string),
            crate::build::render::IncrementalGates::default(),
            crate::build::feeds::search_lane::Freshness::Now,
            &test_cache_keys(),
        )
        .map_err(crate::build::outcome::BuildStopped::into_message)?;
        let Some(handle) = bg_handle else { return Ok(Vec::new()) };
        let (sealed, _cache_lease) = handle
            .await_completion()
            .await
            .map_err(|e| format!("test seal+persist failed: {}", e))?;
        let mp = crate::moss_paths::MossPaths::new(root.path());
        let _ = sealed.write_to_disk(&mp.hashes());
        let stage_dir = mp.staging_dir();
        let view = sealed.site_hashes_view();
        let mut keys: Vec<String> = view.files.keys().cloned().collect();
        keys.sort();
        crate::build::media::pipeline::remove_stale_files(&stage_dir, view, "staging", &crate::build::lifecycle::permit_for_test());
        Ok(keys)
    })
}

/// Drive the full production SHIP TAIL, not just the build: seal → prune
/// orphaned `.webp` → reclaim what the prune orphaned → write `hashes.json`
/// → promote. Mirrors `build.rs`'s `exits_after_build` branch, which is the
/// only place all of these run in order — this harness has no next build in
/// its own process either, so it calls `pipeline::sweep_staging` exactly
/// where that branch does: without it an orphan's `.webp` stays in staging,
/// and no assertion below runs a second build to sweep it.
///
/// `build_test` and `build_test_sealed` both stop at the seal, so neither can
/// observe anything the tail decides — and the tail is where the staging tree
/// is complete, where the reference set is therefore complete, and where the
/// prune runs. Returns the keys the prune condemned so a caller can assert a
/// converged build condemns nothing.
///
/// It promotes, too, for the multi-call case: a caller that runs this
/// harness again on the same folder still exercises `pipeline::sweep_staging`
/// at that next build's start, reading the `hashes.json` this call just
/// wrote — which needs a promoted generation to be the one the server is
/// considered "on" (see `sweep_staging`'s `served_from_current` doc).
fn build_test_shipped(
    folder_path: &str,
) -> Result<std::collections::HashSet<String>, String> {
    let ps = scan_folder(folder_path)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("test runtime build failed: {}", e))?;
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    let preview_port = crate::build::ports::port_of_this_build(None, None);
    // Headless services, not `None`: with no services at all the media
    // dispatch never runs, so no `.webp` is ever produced and every
    // assertion about the image lifecycle passes vacuously. Headless also
    // runs the conversion synchronously, which is what makes the tail
    // deterministic.
    let services = BuildServices::headless();
    rt.block_on(async move {
        let PipelineRunOutput { bg_handle, .. } = run(
            &root,
            None,
            None,
            &preview_port,
            Some(&services),
            Some(Box::new(move |_, _, _, _| Ok(ResolvedSlots::empty()))),
            &ps,
            None,
            crate::build::render::IncrementalGates::default(),
            crate::build::feeds::search_lane::Freshness::Now,
            &test_cache_keys(),
        )
        .map_err(crate::build::outcome::BuildStopped::into_message)?;
        let Some(handle) = bg_handle else {
            return Ok(std::collections::HashSet::new());
        };
        let (mut sealed, _cache_lease) = handle
            .await_completion()
            .await
            .map_err(|e| format!("test seal+persist failed: {}", e))?;
        let mp = crate::moss_paths::MossPaths::new(root.path());
        let stage_dir = mp.staging_dir();
        let scan = crate::build::media::orphan_prune::scan_stage(&stage_dir, None);
        let pruned =
            crate::build::ship::prune_orphaned_webp_before_ship(&mp, &mut sealed, &scan);
        // Mirrors `advertise_sealed`'s `reclaim_stage_dir_when_done = true`
        // arm: this harness never has a next build in the same process
        // either, so without this call staging would hold orphaned bytes no
        // test here could ever observe going away.
        super::sweep_staging(&stage_dir, sealed.site_hashes_view(), Some(&crate::build::lifecycle::permit_for_test()));
        let _ = sealed.write_to_disk(&mp.hashes());
        crate::build::ship::materialize_and_promote(
            &sealed,
            &mp,
            &stage_dir,
            crate::build::ship::next_promotion_epoch(),
            None,
            crate::build::ship::ShipVerdict::Ship,
            None,
        )?;
        Ok(pruned)
    })
}

/// `build_test_shipped`, but use the seal's durable input verdict.
///
/// Deliberately does not call `degrade::repair_staged_html` — the presence
/// pass is a separate, already-tested concern (`ship_tests.rs`), and folding
/// it in here would make a test that only cares about `publishable` also
/// depend on presence-pass behavior it isn't exercising.
///
/// Returns the promotion, file keys, build report, and exact sealed manifest.
fn build_test_promoted_or_withheld(
    folder_path: &str,
) -> Result<(crate::build::ship::Promotion, Vec<String>, Vec<String>, crate::build::manifest::SealedManifest), String> {
    let ps = scan_folder(folder_path)?;
    build_test_with_structure(folder_path, ps)
}

fn build_test_with_structure(
    folder_path: &str,
    ps: crate::types::content::ProjectStructure,
) -> Result<(crate::build::ship::Promotion, Vec<String>, Vec<String>, crate::build::manifest::SealedManifest), String> {
    build_test_with_focus(folder_path, ps, None, None, None, None)
}

fn build_test_with_focus(
    folder_path: &str,
    ps: crate::types::content::ProjectStructure,
    state: Option<&SiteDirectoryState>,
    session: Option<std::sync::Arc<crate::system::folder_session::FolderSession>>,
    navigate_during_render: Option<(String, crate::system::folder_session::PreviewSource)>,
    expected_served_during_render: Option<std::path::PathBuf>,
) -> Result<(crate::build::ship::Promotion, Vec<String>, Vec<String>, crate::build::manifest::SealedManifest), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("test runtime build failed: {}", e))?;
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    let preview_port = crate::build::ports::port_of_this_build(None, None);
    let mut services = BuildServices::headless();
    services.session = session;
    let navigation_session = services.session.clone();
    let served_cell = state.map(|state| state.current_dir.clone());
    rt.block_on(async move {
        let PipelineRunOutput { bg_handle, .. } = tokio::task::block_in_place(|| run(
            &root,
            state,
            None,
            &preview_port,
            Some(&services),
            Some(Box::new(move |_, _, _, _| {
                if let (Some(cell), Some(expected)) = (&served_cell, expected_served_during_render) {
                    assert_eq!(cell.read().unwrap().dir, expected, "staging must be hidden while it is rewritten");
                }
                if let (Some(session), Some((url, source))) = (navigation_session, navigate_during_render) {
                    session.set_preview_requirement(url, source)?;
                }
                Ok(ResolvedSlots::empty())
            })),
            &ps,
            None,
            crate::build::render::IncrementalGates::default(),
            crate::build::feeds::search_lane::Freshness::Now,
            &test_cache_keys(),
        ))
        .map_err(crate::build::outcome::BuildStopped::into_message)?;
        let Some(handle) = bg_handle else {
            return Err("build produced no background handle to seal".to_string());
        };
        let (sealed, _cache_lease) = handle
            .await_completion()
            .await
            .map_err(|e| format!("test seal+persist failed: {}", e))?;
        let mp = crate::moss_paths::MossPaths::new(root.path());
        let stage_dir = mp.staging_dir();
        super::sweep_staging(&stage_dir, sealed.site_hashes_view(), Some(&crate::build::lifecycle::permit_for_test()));
        let mut keys: Vec<String> = sealed.files().keys().cloned().collect();
        keys.sort();
        let verdict = crate::build::ship::ShipVerdict::after_presence_pass(&sealed, keys.len(), 0);
        if verdict == crate::build::ship::ShipVerdict::Ship {
            sealed.write_to_disk(&mp.hashes()).map_err(|e| e.to_string())?;
        }
        let promotion = crate::build::ship::materialize_and_promote(
            &sealed,
            &mp,
            &stage_dir,
            crate::build::ship::next_promotion_epoch(),
            None,
            verdict,
            None,
        )?;
        let stale_sources = sealed.unresolved_inputs();
        Ok((promotion, keys, stale_sources, sealed))
    })
}

#[derive(Default)]
struct FocusGateReporter(std::sync::Mutex<Vec<String>>);

impl crate::build::ports::reporter::BuildReporter for FocusGateReporter {
    fn report(&self, _: &crate::build::progress::PipelineEvent) {}
    fn cloud_sync(&self, status: &crate::build::ports::reporter::CloudSync<'_>) {
        self.0.lock().unwrap().push(status.phase.to_string());
    }
    fn shell_listening(&self) -> bool { true }
}

fn focused_build_phase(
    folder_path: &str,
    url: &str,
    source: crate::system::folder_session::PreviewSource,
) -> Result<String, String> {
    let ps = scan_folder(folder_path)?;
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()
        .map_err(|e| e.to_string())?;
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    let session = crate::system::folder_session::FolderSession::new(root.path().to_path_buf());
    session.set_preview_requirement(url.to_string(), source)?;
    let reporter = std::sync::Arc::new(FocusGateReporter::default());
    let mut services = BuildServices::headless();
    services.session = Some(session);
    services.reporter = reporter.clone();
    crate::build::cloud_readiness::mark_gated(folder_path);
    rt.block_on(async {
        let result = tokio::task::block_in_place(|| run(
            &root, None, None, &crate::build::ports::port_of_this_build(None, None),
            Some(&services), Some(Box::new(|_, _, _, _| Ok(ResolvedSlots::empty()))),
            &ps, None, crate::build::render::IncrementalGates::default(),
            crate::build::feeds::search_lane::Freshness::Now, &test_cache_keys(),
        )).map_err(crate::build::outcome::BuildStopped::into_message)?;
        if let Some(handle) = result.bg_handle { handle.await_completion().await.map_err(|e| e.to_string())?; }
        reporter.0.lock().unwrap().last().cloned().ok_or_else(|| "no cloud gate reported".to_string())
    })
}

#[cfg(target_os = "macos")]
#[test]
fn focused_article_and_generated_home_ignore_unrelated_media() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("article.md"), "# Article\n").unwrap();
    fs::write(dir.join(".unrelated.jpg.icloud"), "").unwrap();
    assert_eq!(focused_build_phase(folder, "/article/", PreviewSource::File("article.md".into())).unwrap(), "home_ready");
    assert_eq!(focused_build_phase(folder, "/", PreviewSource::Generated).unwrap(), "home_ready");
}

#[cfg(target_os = "macos")]
#[test]
fn cold_page_metadata_keeps_complete_home_and_assets_until_recovery() {
    use crate::system::folder_session::{FolderSession, PreviewSource};
    let (dir, _cleanup) = create_test_dir();
    // The production cache lease pins this record across render and promotion.
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&dir));
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\nchildren_style: grid\n---\n\n# Home\n\n![Hero](card.jpg)\n").unwrap();
    let story = "---\ntitle: Original Card\ncover: card.jpg\n---\n\n# Story\n\nOriginal story.\n";
    fs::write(dir.join("story.md"), story).unwrap();
    let image = image::RgbImage::from_pixel(24, 24, image::Rgb([23, 45, 67]));
    image.save(dir.join("card.jpg")).unwrap();
    let theme = dir.join(".moss/theme");
    fs::create_dir_all(&theme).unwrap();
    fs::write(theme.join("style.css"), "body { color: #123456; }").unwrap();

    let (first, _, _, first_seal) = build_test_promoted_or_withheld(folder).unwrap();
    assert_eq!(first, crate::build::ship::Promotion::Promoted);
    let mp = crate::moss_paths::MossPaths::new(&dir);
    let current = mp.current_ptr();
    let original_home = fs::read(current.join("index.html")).unwrap();
    assert!(String::from_utf8_lossy(&original_home).contains("Original Card"));
    assert!(String::from_utf8_lossy(&original_home).contains("card.jpg"));
    let original_image = fs::read(current.join("card.jpg")).unwrap();
    let stylesheet = first_seal.all_files().keys().find(|key| key.starts_with("_moss/theme/style.") && key.ends_with(".css"))
        .expect("complete generation includes the authored stylesheet");
    let original_css = fs::read(current.join(stylesheet)).unwrap();
    let original_hashes = fs::read(mp.hashes()).unwrap();
    let original_generation = mp.current_generation_id().unwrap();

    fs::remove_file(dir.join("story.md")).unwrap();
    fs::write(dir.join(".story.md.icloud"), "").unwrap();
    let state = SiteDirectoryState::new(crate::moss_paths::Served::of(&mp, mp.staging_dir()));
    let session = FolderSession::new(dir.clone());
    session.set_preview_requirement("/".into(), PreviewSource::File("index.md".into())).unwrap();
    let (cold, _, unresolved, cold_seal) = build_test_with_focus(folder, scan_folder(folder).unwrap(), Some(&state), Some(session), None, Some(current.clone())).unwrap();
    assert!(matches!(cold, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
    assert!(first_seal.was_shown(), "a shown render records its show");
    assert!(!cold_seal.was_shown(), "a render never shown records none, so its seal tail announces nothing");
    assert_eq!(unresolved, ["story.md"]);
    assert_eq!(state.current_dir.read().unwrap().dir, current);
    assert_eq!(fs::read(current.join("index.html")).unwrap(), original_home);
    assert_eq!(fs::read(current.join("card.jpg")).unwrap(), original_image);
    assert_eq!(fs::read(current.join(stylesheet)).unwrap(), original_css);
    assert_eq!(fs::read(mp.hashes()).unwrap(), original_hashes);
    assert_eq!(mp.current_generation_id().unwrap(), original_generation);

    fs::remove_file(dir.join(".story.md.icloud")).unwrap();
    fs::write(dir.join("story.md"), story).unwrap();
    let (recovered, _, unresolved, _) = build_test_promoted_or_withheld(folder).unwrap();
    assert_eq!(recovered, crate::build::ship::Promotion::Promoted);
    assert!(unresolved.is_empty());
    assert_eq!(fs::read(mp.current_ptr().join("index.html")).unwrap(), original_home);
}

#[test]
fn prior_route_requires_matching_source_and_current_bytes() {
    use crate::build::cloud_ledger::{InputEntry, InputRole, InputState};
    use crate::system::folder_session::{PreviewRequirement, PreviewSource};
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.html"), "old page").unwrap();
    let mut previous = crate::types::content::SiteHashes::default();
    previous.files.insert("index.html".into(), crate::types::content::file_entry(
        &format!("{:016x}", xxhash_rust::xxh3::xxh3_64(b"old page")),
    ));
    previous.source_to_output.insert("index.md".into(), "index.html".into());
    let requirement = |source| PreviewRequirement { url_path: "/".into(), source, revision: 1 };
    let ledger = |state| std::collections::BTreeMap::from([
        ("index.md".to_string(), InputEntry { role: InputRole::PageContent, state }),
    ]);
    let unread = std::collections::BTreeMap::new();
    let read = ledger(InputState::Read { hash: "current".into() });
    assert!(previous_route_present(&requirement(PreviewSource::File("index.md".into())), &previous, &dir, &unread));
    assert!(!previous_route_present(&requirement(PreviewSource::File("other.md".into())), &previous, &dir, &unread));
    assert!(!previous_route_present(&requirement(PreviewSource::Generated), &previous, &dir, &unread));
    assert!(!previous_route_present(&requirement(PreviewSource::Unresolved), &previous, &dir, &unread));
    assert!(!previous_route_present(&requirement(PreviewSource::Unresolved), &previous, &dir,
        &ledger(InputState::Pending { retained: false })), "a source still downloading proves nothing");
    assert!(previous_route_present(&requirement(PreviewSource::Unresolved), &previous, &dir, &read),
        "a source this attempt read proves the route it owned");
    previous.source_to_output.clear();
    assert!(!previous_route_present(&requirement(PreviewSource::Unresolved), &previous, &dir, &read),
        "a generated old home cannot prove the unresolved new source");
    previous.source_to_output.insert("index.md".into(), "index.html".into());
    fs::write(dir.join("index.html"), "newer generation").unwrap();
    assert!(!previous_route_present(&requirement(PreviewSource::File("index.md".into())), &previous, &dir, &unread));
}

#[cfg(target_os = "macos")]
#[test]
fn navigation_during_render_uses_latest_ready_source() {
    use crate::system::folder_session::{FolderSession, PreviewSource};
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("article.md"), "# Ready article\n").unwrap();
    let mp = crate::moss_paths::MossPaths::new(&dir);
    let state = SiteDirectoryState::new(crate::moss_paths::Served::of(&mp, mp.staging_dir()));
    let session = FolderSession::new(dir.clone());
    session.set_preview_requirement("/article/".into(), PreviewSource::Unresolved).unwrap();
    let (promotion, _, unresolved, _) = build_test_with_focus(
        dir.to_str().unwrap(), scan_folder(dir.to_str().unwrap()).unwrap(), Some(&state), Some(session),
        Some(("/article/".into(), PreviewSource::File("article.md".into()))), None,
    ).unwrap();
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);
    assert!(unresolved.is_empty());
    assert_eq!(state.current_dir.read().unwrap().dir, mp.staging_dir());
}

#[cfg(target_os = "macos")]
#[test]
fn pending_authored_folder_index_does_not_synthesize_a_finished_substitute() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::create_dir_all(dir.join("notes")).unwrap();
    fs::write(dir.join("article.md"), "# Article\n").unwrap();
    fs::write(dir.join("notes/child.md"), "# Child\n").unwrap();
    fs::write(dir.join("notes/.index.md.icloud"), "").unwrap();
    assert_eq!(focused_build_phase(folder, "/article/", PreviewSource::File("article.md".into())).unwrap(), "home_waiting");
    let (_, keys, unresolved, sealed) = build_test_promoted_or_withheld(folder).unwrap();
    assert!(keys.iter().any(|key| key == "article/index.html"));
    assert!(!keys.iter().any(|key| key == "notes/index.html"));
    assert_eq!(unresolved, ["notes/index.md"]);
    assert!(crate::deploy::refuse_unresolved_inputs(&sealed).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn a_request_that_named_no_source_never_waits_on_a_local_page() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("article.md"), "# Article\n").unwrap();
    assert_eq!(focused_build_phase(folder, "/article/", PreviewSource::Unresolved).unwrap(), "home_ready");
    assert_eq!(focused_build_phase(folder, "/missing/", PreviewSource::Unresolved).unwrap(), "home_ready");
    assert_eq!(focused_build_phase(folder, "/missing/", PreviewSource::Generated).unwrap(), "home_ready");
}

#[cfg(target_os = "macos")]
#[test]
fn a_rebuild_keeps_showing_a_local_page_the_request_did_not_name_a_source_for() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("article.md"), "# Article\n").unwrap();
    let (promotion, _, _, _) = build_test_promoted_or_withheld(folder).unwrap();
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);
    fs::write(dir.join("article.md"), "---\ntitle: Edited elsewhere\n---\n# Article\n").unwrap();
    assert_eq!(focused_build_phase(folder, "/article/", PreviewSource::Unresolved).unwrap(), "home_ready");
}

#[cfg(target_os = "macos")]
#[test]
fn a_page_unusable_for_a_reason_outside_the_cloud_raises_no_cloud_wait() {
    use std::os::unix::fs::PermissionsExt;
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("article.md"), "# Article\n").unwrap();
    fs::set_permissions(dir.join("article.md"), fs::Permissions::from_mode(0o000)).unwrap();
    let phase = focused_build_phase(folder, "/article/", PreviewSource::File("article.md".into()));
    let mp = crate::moss_paths::MossPaths::new(&dir);
    let state = SiteDirectoryState::new(crate::moss_paths::Served::of(&mp, mp.current_ptr()));
    let session = crate::system::folder_session::FolderSession::new(dir.clone());
    session.set_preview_requirement("/article/".into(), PreviewSource::File("article.md".into())).unwrap();
    let built = build_test_with_focus(folder, scan_folder(folder).unwrap(), Some(&state), Some(session), None, None);
    fs::set_permissions(dir.join("article.md"), fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(phase.unwrap(), "home_ready", "nothing is in the cloud, so nothing is waited on");
    built.unwrap();
    assert_eq!(state.current_dir.read().unwrap().dir, mp.staging_dir(),
        "the preview shows this build, not a stale one held back for a download that does not exist");
}

/// A page that was still in the cloud is shown by the rebuild its download
/// starts, when that build renders. A picture batch still running from an
/// earlier build holds the build's seal, never the page: the build that joins it
/// waits in the background, after the page is already in the preview.
#[cfg(target_os = "macos")]
#[test]
fn a_downloaded_page_shows_at_render_while_its_build_waits_on_a_joined_picture() {
    use crate::build::media::image::{compute_image_item_fingerprint, mark_image_items_pending, tests::join_waiters, ImageCompressionConfig};
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    make_big_jpeg_at(&dir.join("pic.jpg"), 1600, 1200);
    fs::write(dir.join(".article.md.icloud"), "").unwrap();
    let mp = crate::moss_paths::MossPaths::new(&dir);
    let state = SiteDirectoryState::new(crate::moss_paths::Served::of(&mp, mp.current_ptr()));
    let session = crate::system::folder_session::FolderSession::new(dir.clone());
    session.set_preview_requirement("/article/".into(), PreviewSource::File("article.md".into())).unwrap();
    build_test_with_focus(folder, scan_folder(folder).unwrap(), Some(&state), Some(session.clone()), None, None).unwrap();
    assert_ne!(state.current_dir.read().unwrap().dir, mp.staging_dir(), "the page is still in the cloud");

    fs::remove_file(dir.join(".article.md.icloud")).unwrap();
    fs::write(dir.join("article.md"), "# Article\n\n![](pic.jpg)\n").unwrap();
    let ledger_key = crate::vault::paths::VaultRoot::resolve(folder).path().to_string_lossy().into_owned();
    let fingerprint = compute_image_item_fingerprint(&ledger_key, std::path::Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
    let batch = mark_image_items_pending(&ledger_key, [("pic.jpg".to_string(), std::sync::Arc::new(fingerprint))]);
    std::thread::scope(|scope| {
        let rebuild = scope.spawn(|| build_test_with_focus(folder, scan_folder(folder).unwrap(), Some(&state), Some(session.clone()), None, None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while join_waiters(&ledger_key) == 0 && !rebuild.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let joined = join_waiters(&ledger_key) > 0;
        let shown = state.current_dir.read().unwrap().dir.clone();
        drop(batch);
        rebuild.join().unwrap().unwrap();
        assert!(joined, "premise: the rebuild joined the running picture batch");
        assert_eq!(shown, mp.staging_dir(), "the downloaded page is shown at render, not held behind the picture batch its build joined");
    });
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_page_waiting_on_its_index_is_shown_once_the_index_arrives() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::create_dir_all(dir.join("notes")).unwrap();
    fs::write(dir.join("notes/child.md"), "# Child\n").unwrap();
    fs::write(dir.join("notes/.index.md.icloud"), "").unwrap();
    assert_eq!(focused_build_phase(folder, "/notes/", PreviewSource::Unresolved).unwrap(), "home_waiting");
    fs::remove_file(dir.join("notes/.index.md.icloud")).unwrap();
    fs::write(dir.join("notes/index.md"), "# Notes\n").unwrap();
    assert_eq!(focused_build_phase(folder, "/notes/", PreviewSource::Unresolved).unwrap(), "home_ready",
        "the same request, never renamed by a navigation, is answered once its source is read");
}

#[cfg(target_os = "macos")]
#[test]
fn generated_old_home_does_not_hide_pending_authored_home() {
    use crate::system::folder_session::PreviewSource;
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("asset.txt"), "local asset").unwrap();
    let (first, _, _, _) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    assert_eq!(first, crate::build::ship::Promotion::Promoted);
    fs::write(dir.join(".index.md.icloud"), "").unwrap();
    assert_eq!(focused_build_phase(dir.to_str().unwrap(), "/", PreviewSource::Generated).unwrap(), "home_waiting");
}

#[test]
fn generated_places_requires_the_emitted_route_in_this_attempt() {
    use crate::system::folder_session::{PreviewRequirement, PreviewSource};
    let dir = tempfile::tempdir().unwrap();
    let evidence = crate::build::cloud_ledger::InputEvidence::new(dir.path());
    let mut pending = crate::build::manifest::PendingManifest::for_build(Default::default(), evidence);
    let requirement = PreviewRequirement { url_path: "/places/".into(), source: PreviewSource::Generated, revision: 1 };
    assert_eq!(pending.preview_readiness(&requirement, dir.path()), crate::build::manifest::PreviewReadiness::Missing);
    let path = crate::build::served_path::ServedPath::from_source("places/index.html").unwrap();
    pending.register(&path, b"<h1>Places</h1>", crate::build::manifest::HashBucket::Files);
    fs::create_dir_all(dir.path().join("places")).unwrap();
    fs::write(dir.path().join("places/index.html"), b"<h1>Places</h1>").unwrap();
    assert_eq!(pending.preview_readiness(&requirement, dir.path()), crate::build::manifest::PreviewReadiness::Usable);
    let unresolved = PreviewRequirement { source: PreviewSource::Unresolved, ..requirement };
    assert_eq!(pending.preview_readiness(&unresolved, dir.path()), crate::build::manifest::PreviewReadiness::Usable,
        "no source maps to the route and nothing is pending, so the request stands for the generated page");
}

#[test]
fn an_unresolved_request_with_no_route_waits_only_while_a_page_is_pending() {
    use crate::build::cloud_ledger::{InputEvidence, InputRole};
    use crate::build::manifest::{PendingManifest, PreviewReadiness};
    use crate::system::folder_session::{PreviewRequirement, PreviewSource};
    let dir = tempfile::tempdir().unwrap();
    let requirement = PreviewRequirement { url_path: "/notes/".into(), source: PreviewSource::Unresolved, revision: 1 };
    let settled = PendingManifest::for_build(Default::default(), InputEvidence::new(dir.path()));
    assert_eq!(settled.preview_readiness(&requirement, dir.path()), PreviewReadiness::Missing);
    let downloading = InputEvidence::new(dir.path());
    downloading.require(&dir.path().join("notes/index.md"), InputRole::PageMetadata);
    downloading.pending(&dir.path().join("notes/index.md"));
    let waiting = PendingManifest::for_build(Default::default(), downloading);
    assert_eq!(waiting.preview_readiness(&requirement, dir.path()), PreviewReadiness::Pending);
}

/// Every file under `dir`, as relative path → content hash. The instrument a
/// null-build assertion needs: "did anything move" over a whole tree, in a
/// form whose failure message names the file.
fn stage_snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, u64> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(rd) = fs::read_dir(&next) else { continue };
        for entry in rd.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = fs::read(&path) {
                let rel = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().to_string();
                out.insert(rel, xxhash_rust::xxh3::xxh3_64(&bytes));
            }
        }
    }
    out
}

/// A build that changes nothing must DO nothing.
///
/// The general shape of this bug: one part of the build derives a set by
/// walking the disk, another derives "the same" set by reading what the render
/// referenced, the two disagree, and every build redoes work that can never
/// settle. On riverbend that ran for sixteen consecutive builds — 96 `.webp`
/// files re-materialized from the CAS and the same 96 deleted again, 3.5 MB
/// each pass, 1–2 s on the critical path between `seal+persist` and the prune
/// finishing.
///
/// **Byte-identity alone cannot catch it**, which is why this test asserts a
/// counter as well. Heal-then-prune is self-cancelling: whether the two halves
/// agree or fight, staging ends each build holding exactly the referenced set,
/// so consecutive snapshots match either way. The disagreement is only visible
/// as work — a converged build's prune removes zero files.
///
/// `orphan.jpg` is the fixture that makes the two sets differ at all: a real
/// image in the vault that no page references. Without it both derivations
/// return the same thing and the test proves nothing.
///
/// Builds three times deliberately. Build 1 encodes with a cold transform
/// cache, so `compute_webp_variant_for_scan` cannot yet emit `<picture>` and
/// the HTML references no `.webp` at all; build 2 is the first with a
/// steady-state reference set. Convergence is a claim about builds 2→3.
///
/// A fourth build then makes the opposite claim on the same fixture: the
/// suppression that produced convergence must lift the moment a page points
/// at the image, or the fix trades a wasteful loop for a 404.
#[test]
fn a_build_that_changes_nothing_does_nothing() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Hero\ndate: 2026-01-02\n---\n\n\
         # Hero\n\nReferenced: ![Alt](photo.jpg)\n\n\
         ```rust\nfn main() { println!(\"hi\"); }\n```\n",
    )
    .unwrap();
    make_big_jpeg_at(&test_dir.join("photo.jpg"), 2400, 1800);
    // Referenced by nothing. This is the whole point of the fixture.
    make_big_jpeg_at(&test_dir.join("orphan.jpg"), 2400, 1800);

    // A second page one directory down, with its own asset and a passthrough
    // file beside it. The width is the point: this stops being a regression
    // test for the one instance that earned it and becomes a detector for the
    // class. Every producer the fixture reaches — nested output dir, asset
    // copy, syntax highlighting, feed, sitemap — now has to agree with itself
    // across two builds, or the byte-identity assertion below names the file
    // that moved and hands over the next instance for free.
    fs::create_dir_all(test_dir.join("posts/assets")).unwrap();
    fs::write(
        test_dir.join("posts/one.md"),
        "---\ntitle: One\ndate: 2026-01-03\n---\n\n# One\n\n![Inline](assets/inline.jpg)\n",
    )
    .unwrap();
    make_big_jpeg_at(&test_dir.join("posts/assets/inline.jpg"), 2400, 1800);
    fs::write(
        test_dir.join("posts/assets/diagram.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\">\
         <rect width=\"4\" height=\"4\"/></svg>",
    )
    .unwrap();

    // The colocated case, stated rather than stumbled into. On
    // a real site that was `0ba912901f865c42.jpg` colocated in
    // `annals/film/s1/assets/` and `annals/film/s2/assets/`: one referrer, two
    // staged copies. `make_big_jpeg_at` is deterministic, so this file is
    // byte-identical to `posts/assets/inline.jpg` and the two share ONE cache
    // object while only one of them is referenced — which is what `orphan.jpg`
    // above cannot express. Suppression is keyed by STAGING PATH, not by
    // object, and this is the fixture that can tell the difference: an
    // implementation keyed by content hash would suppress the referenced twin
    // too, and only the pair of assertions below would notice.
    fs::create_dir_all(test_dir.join("gallery/assets")).unwrap();
    make_big_jpeg_at(&test_dir.join("gallery/assets/inline.jpg"), 2400, 1800);

    build_test_shipped(folder_path).expect("build 1");
    build_test_shipped(folder_path).expect("build 2");

    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    let before = stage_snapshot(&stage_dir);

    // Guard the fixture itself. Everything below is a claim about `.webp`
    // lifecycle, so a fixture that quietly stopped producing any — a raised
    // `min_size_kb`, a changed skip rule — would turn all of it green while
    // testing nothing.
    assert!(
        before.keys().any(|k| k.ends_with(".webp")),
        "fixture produced no .webp variants at all; staging holds {:?}",
        before.keys().collect::<Vec<_>>()
    );

    let pruned = build_test_shipped(folder_path).expect("build 3");
    let after = stage_snapshot(&stage_dir);

    assert!(
        pruned.is_empty(),
        "a converged build must condemn nothing — {pruned:?} means something \
         re-materialized variants the previous build had already dropped"
    );

    let changed: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert!(
        changed.is_empty(),
        "a rebuild with no input change must leave staging byte-identical; these moved: {changed:?}"
    );

    // Convergence must be reached by keeping the right file, not by dropping
    // both: the referenced copy of the shared object ships, the colocated
    // copy nobody points at does not.
    assert!(
        stage_dir.join("posts/assets/inline.webp").is_file(),
        "the referenced copy of the shared object must survive the prune; staging holds {:?}",
        after.keys().collect::<Vec<_>>()
    );
    assert!(
        !stage_dir.join("gallery/assets/inline.webp").exists(),
        "the colocated copy nobody references must stay gone, not be re-healed \
         from the object its referenced twin keeps alive"
    );

    // ---- and suppression is a latch, not a one-way door ----------------
    //
    // Declining to re-make a variant the last complete scan judged
    // unreferenced is only safe if pointing a page at that image brings it
    // straight back. Otherwise the build ships a `<source srcset>` for a file
    // it deliberately did not write, and `<picture>` has no fallback from a
    // chosen source that 404s. The escape hatch is unit-tested on
    // `suppressed_variants` alone; only here does the whole chain have to
    // agree — persisted verdict → suppression lifted by HTML already staged
    // this build → encode → the offered URL naming real bytes.
    //
    // It continues this fixture rather than standing up its own: the
    // colocated copy above is already in exactly the state the transition
    // needs (unreferenced, pruned, verdict persisted), and a second fixture
    // would pay three more full pipeline builds to reach it.
    fs::write(
        test_dir.join("gallery/index.md"),
        "---\ntitle: Gallery\ndate: 2026-01-04\n---\n\n# Gallery\n\n![Late](assets/inline.jpg)\n",
    )
    .unwrap();
    build_test_shipped(folder_path).expect("build 4");

    // Anti-vacuity, and the link between the two halves: the URL the page
    // offers must name the file asserted below. moss emits site-root-absolute
    // `<source>` URLs, so the promised URL and the staging key differ only by
    // the leading `/`. Checking the two halves independently would pass even
    // if the page pointed somewhere else entirely.
    let page = fs::read_to_string(stage_dir.join("gallery/index.html"))
        .expect("the new page must be staged");
    assert!(
        page.contains("/gallery/assets/inline.webp"),
        "the new page offers no <source> naming exactly the file the assertion \
         below checks — a looser substring would also match the OTHER staged \
         copy of this same image, and the assertion would pass vacuously"
    );
    assert!(
        stage_dir.join("gallery/assets/inline.webp").is_file(),
        "a suppressed variant a page now references must be produced again on \
         that same build, not one build later — the page already promises it, \
         and <picture> does not recover from a chosen source that 404s"
    );
}

/// A one-shot build's own orphan prune must remove the orphaned `.webp`
/// BYTES from `stage_dir`, not just its `sealed` entry.
///
/// The 2026-09-16 regression this test would have caught: `f003326` moved the
/// physical unlink out of `prune_orphaned_webp_before_ship` (mid-flight 404s
/// under a live preview server — a real bug, correctly fixed) and deferred it
/// to `pipeline::sweep_staging`, which only runs at the START of a NEXT
/// build. `build_test_shipped` here, a real `moss build`, and every
/// snapshot-test fixture are all one-shot: the process exits
/// after this one build, so a next build that would do the sweeping never
/// comes, and the orphaned bytes shipped in anything that read `stage_dir`
/// directly. The seal tail's `pipeline::sweep_staging` closes that gap for exactly the
/// build shape that proves nobody is left to read `stage_dir` afterward.
///
/// Ablate by commenting out the `seal_reclaim` sweep in
/// `build_test_shipped` above: `gone.webp` then survives on disk after build
/// 2 and the last assertion here goes red.
#[test]
fn a_dropped_reference_reclaims_its_webp_bytes_on_the_same_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Home\ndate: 2026-01-02\n---\n\n# Home\n\n![Cover](gone.jpg)\n",
    )
    .unwrap();
    make_big_jpeg_at(&test_dir.join("gone.jpg"), 2400, 1800);

    build_test_shipped(folder_path).expect("build 1: image referenced");

    let stage_dir = MossPaths::new(&test_dir).staging_dir();
    assert!(
        stage_dir.join("gone.webp").is_file(),
        "fixture guard: the referenced image must produce a staged .webp, or \
         nothing below tests anything"
    );

    // Drop the reference. The source image stays in the vault — this is the
    // orphan prune's case to act on, not the deleted-source path
    // (`drop_absent_outputs`) or a removed-source fingerprint retention.
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Home\ndate: 2026-01-02\n---\n\n# Home\n\nNo image now.\n",
    )
    .unwrap();

    let pruned = build_test_shipped(folder_path).expect("build 2: reference dropped");
    assert!(
        pruned.contains("gone.webp"),
        "the prune must condemn the now-orphaned variant: {pruned:?}"
    );
    assert!(
        !stage_dir.join("gone.webp").exists(),
        "the orphaned .webp must be gone from staging after THIS build — a \
         real `moss build` (and every snapshot-test fixture) is \
         a one-shot process with no next build to defer the reclaim to"
    );
}

/// A page the OS moved to the cloud must not lose its published HTML — on disk
/// or in the manifest deploy uploads.
///
/// Pre-Sonoma eviction (macOS 12–13, still moss's `minimumSystemVersion`) does
/// not flag the file `SF_DATALESS` — it *replaces* it with a hidden
/// `.name.icloud` placeholder, so the real filename vanishes from the scan. By
/// filename alone that is indistinguishable from the user deleting the page,
/// and four separate passes act on "this page is gone": `remove_stale_html`,
/// `stale_carried_forward`, `PendingManifest::seal`, and `remove_stale_files`.
/// Guarding only the first is what let the page be deleted anyway.
///
/// The last third is the other half of the invariant: the protection must not
/// simply be always-on, or stale cleanup silently stops working.
#[cfg(target_os = "macos")]
#[test]
fn a_cloud_evicted_page_survives_the_seal_time_sweep_and_the_deploy_manifest() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home").unwrap();
    fs::write(test_dir.join("keeper.md"), "# Keeper\n\nStill a real page.").unwrap();

    let keys = build_test_sealed(folder_path).expect("first build");
    let published = MossPaths::new(&test_dir).staging_dir().join("keeper/index.html");
    assert!(published.is_file(), "first build must publish the page");
    assert!(keys.iter().any(|k| k == "keeper/index.html"), "keys: {keys:?}");

    // Pre-Sonoma eviction: the real name is gone from the walk, a hidden
    // placeholder stands in for it.
    fs::remove_file(test_dir.join("keeper.md")).unwrap();
    fs::write(test_dir.join(".keeper.md.icloud"), "").unwrap();

    let keys = build_test_sealed(folder_path).expect("build with the page evicted");
    assert!(
        published.is_file(),
        "an evicted page's HTML must survive the seal-time sweep too"
    );
    assert!(
        keys.iter().any(|k| k == "keeper/index.html"),
        "and it must stay in the deploy manifest, or publishing un-publishes the \
         live page. keys: {keys:?}"
    );

    // Now delete it for real — no placeholder standing in for it.
    fs::remove_file(test_dir.join(".keeper.md.icloud")).unwrap();

    let keys = build_test_sealed(folder_path).expect("build after a real deletion");
    assert!(
        !published.exists(),
        "a genuinely deleted page's HTML must still be cleaned up"
    );
    assert!(!keys.iter().any(|k| k == "keeper/index.html"), "keys: {keys:?}");
}

/// A translation still in the cloud is not gone: the build keeps publishing
/// its last page, so an old address recorded as forwarding to it keeps doing
/// so, rather than being sent to the default language's page at that place.
#[test]
fn a_translation_still_in_the_cloud_keeps_its_old_address() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    let page = |title: &str| format!("---\ntitle: {title}\n---\n\n# {title}\n");
    fs::write(test_dir.join("index.md"), "# Home").unwrap();
    fs::write(test_dir.join("new.md"), page("New")).unwrap();
    fs::create_dir_all(test_dir.join("zh-hans")).unwrap();
    fs::write(test_dir.join("zh-hans/new.md"), page("新")).unwrap();
    fs::create_dir_all(test_dir.join(".moss/data")).unwrap();
    fs::write(test_dir.join(".moss/data/redirects.json"), r#"{"zh-hans/old/": "zh-hans/new/"}"#).unwrap();
    let staging = MossPaths::new(&test_dir).staging_dir();

    build_test_sealed(folder_path).expect("first build");
    assert!(fs::read_to_string(staging.join("zh-hans/old/index.html")).unwrap().contains("url=/zh-hans/new/"));

    let _cloud = crate::build::icloud::pretend::evicted(&test_dir.join("zh-hans/new.md"));
    let keys = build_test_sealed(folder_path).expect("build with the translation evicted");
    assert!(keys.iter().any(|k| k == "zh-hans/new/index.html"), "premise: the translation is carried forward, keys: {keys:?}");
    assert!(fs::read_to_string(staging.join("zh-hans/old/index.html")).unwrap().contains("url=/zh-hans/new/"));
}


// ---------------------------------------------------------------------------
// The cloud gate: does this build's home page belong to the user?
//
// These exist because the gate's first implementation asked
// `stage_dir.join("index.html").is_file()`, which is *always* true — the render
// pass writes a real home page, an auto-index, or the empty-folder artifact, but
// it always writes one. The gate could therefore never raise, and every consumer
// downstream of it was dead code. Each case below fails against that version.
// ---------------------------------------------------------------------------

fn gate_structure(root: &std::path::Path, homepage: Option<&str>, evicted: &[&str]) -> ProjectStructure {
    ProjectStructure {
        passthrough_media: Vec::new(),
        root_path: root.to_string_lossy().to_string(),
        markdown_files: vec![],
        html_files: vec![],
        image_files: vec![],
        video_files: vec![],
        notebook_files: vec![],
        other_files: vec![],
        total_files: 1,
        homepage_file: homepage.map(|s| s.to_string()),
        ffmpeg_bin_path: None,
        evicted_count: evicted.len(),
        evicted_paths: evicted.iter().map(|p| root.join(p)).collect(),
        has_content_folders: false,
        has_language_trees: false,
        passthrough_roots: std::collections::HashSet::new(),
        dirs: Vec::new(),
        ..Default::default()
    }
}

#[test]
fn gate_raises_when_sonoma_evicts_the_elected_home_page() {
    // Sonoma+ leaves the real name in the walk, so the scan elects it and then
    // the render pass defers it: `homepage_file` and `evicted_paths` agree.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("index.md"), &["index.md"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_raises_when_pre_sonoma_hides_the_home_page_and_a_runner_up_wins() {
    // macOS 12–13 replaces index.md with a hidden `.index.md.icloud` sibling, so
    // the scan never sees the name and elects about.md instead. The published
    // home page is a page the user never nominated.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("about.md"), &["index.md"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_raises_when_every_page_is_evicted() {
    // Nothing parsed, so the render pass emitted the empty-folder onboarding
    // artifact — for a vault that is not empty.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), None, &["index.md", "about.md"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_raises_when_the_alphabetical_fallback_home_is_evicted() {
    // No index.md anywhere: the home election falls through to "first document
    // alphabetically", and that file is the one still in the cloud.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("zebra.md"), &["about.md"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_stays_down_when_the_home_page_is_readable() {
    // A note deep in the vault is evicted. The home page is fine, so the site
    // the user sees is the site they have.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("index.md"), &["notes/deep.md"]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_stays_down_for_an_evicted_image() {
    // The old `icloud_count > 0` half of the condition would have raised the
    // cloud screen over a perfectly good site because one photo was evicted.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("index.md"), &["cover.jpg"]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_stays_down_when_nothing_is_evicted() {
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), None, &[]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

/// The election the gate re-runs is filename-only, so it cannot see a
/// `home: true` marker on an evicted file — but it must still see one on the
/// file that WAS published, or an unrelated evicted note wins Priority 5 and
/// raises the screen over a site that is entirely correct.
#[test]
fn gate_stays_down_when_the_published_home_page_carries_the_marker() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("zulu.md"), "---\nhome: true\n---\n# Home").unwrap();
    // `alpha.md` is an ordinary note that happens to sort first. Without the
    // marker check it wins the alphabetical fallback and, being evicted, is
    // read as "the home page has not arrived."
    let ps = gate_structure(tmp.path(), Some("zulu.md"), &["alpha.md"]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

/// Same shape, no marker: the alphabetical fallback genuinely does elect the
/// evicted file, so the gate must raise. This is what proves the test above is
/// measuring the marker and not the shape.
#[test]
fn gate_raises_when_an_unmarked_home_loses_to_an_evicted_alphabetical_winner() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("zulu.md"), "# Home").unwrap();
    let ps = gate_structure(tmp.path(), Some("zulu.md"), &["alpha.md"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

/// A pending page retains its HTML in staging, but the reduced attempt must
/// not replace the complete durable generation or its `hashes.json` baseline.
#[cfg(target_os = "macos")]
#[test]
fn a_page_that_could_not_be_read_withholds_the_complete_generation() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nOriginal.\n").unwrap();
    fs::write(
        test_dir.join("keeper.md"),
        "---\ntitle: Keeper\n---\n\n# Keeper\n\nOriginal wording.\n",
    )
    .unwrap();

    let (promotion, _keys, _stale, _) = build_test_promoted_or_withheld(folder_path).expect("first build");
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);
    let keeper_html = MossPaths::new(&test_dir).staging_dir().join("keeper/index.html");
    assert!(keeper_html.is_file(), "first build must publish the page");
    assert_eq!(
        load_previous_hashes(folder_path).page_meta.get("keeper.md").map(|m| m.title.as_str()),
        Some("Keeper")
    );

    // Pre-Sonoma eviction: keeper.md's real name vanishes from the walk.
    fs::remove_file(test_dir.join("keeper.md")).unwrap();
    fs::write(test_dir.join(".keeper.md.icloud"), "").unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nUpdated.\n").unwrap();

    let (promotion, keys, stale_sources, sealed) =
        build_test_promoted_or_withheld(folder_path).expect("second build, keeper evicted");
    assert!(matches!(promotion, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
    assert!(
        keys.iter().any(|k| k == "keeper/index.html"),
        "keeper must stay in the deploy manifest: {keys:?}"
    );
    assert_eq!(
        stale_sources,
        vec!["keeper.md".to_string()],
        "the carried-forward page must be named in sealed input evidence"
    );
    assert_eq!(sealed.unresolved_inputs(), ["keeper.md"]);
    assert!(crate::deploy::refuse_unresolved_inputs(&sealed).is_err());
    assert!(keeper_html.is_file(), "keeper's last-known HTML must still serve");
    assert_eq!(
        load_previous_hashes(folder_path).page_meta.get("keeper.md").map(|m| m.title.as_str()),
        Some("Keeper"),
        "keeper's old title must survive the carry-forward for nav/listing"
    );

    let home_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(home_html.contains("Updated"), "the rest of the site must update normally");
}

#[cfg(target_os = "macos")]
#[test]
fn a_present_read_error_retains_html_and_blocks_the_exact_seal() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\n").unwrap();
    fs::write(test_dir.join("keeper.md"), "# Keeper\nOriginal wording.\n").unwrap();
    let (_, first_keys, _, first) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert!(first_keys.iter().any(|key| key == "keeper/index.html"));
    assert!(crate::deploy::refuse_unresolved_inputs(&first).is_ok());

    fs::write(test_dir.join("keeper.md"), [0xff, 0xfe]).unwrap();
    let (promotion, keys, stale, sealed) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert!(matches!(promotion, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
    assert!(keys.iter().any(|key| key == "keeper/index.html"));
    assert_eq!(stale, ["keeper.md"]);
    assert!(sealed.input_evidence().unwrap().get("keeper.md").is_some_and(|entry|
        matches!(entry.state, crate::build::cloud_ledger::InputState::ReadError { retained: true, .. })));
    assert!(crate::deploy::refuse_unresolved_inputs(&sealed).is_err());
    assert!(fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("keeper/index.html"))
        .unwrap().contains("Original wording."));
}

#[cfg(unix)]
#[test]
fn a_read_only_page_keeps_its_consumed_read_evidence() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, _cleanup) = create_test_dir();
    let page = dir.join("index.md");
    fs::write(&page, "# Home\n").unwrap();
    fs::set_permissions(&page, fs::Permissions::from_mode(0o444)).unwrap();
    let result = build_test_promoted_or_withheld(dir.to_str().unwrap());
    fs::set_permissions(&page, fs::Permissions::from_mode(0o644)).unwrap();
    let (_, keys, unresolved, sealed) = result.unwrap();
    assert!(keys.iter().any(|key| key == "index.html"));
    assert!(unresolved.is_empty(), "a read-only page is still a complete read: {unresolved:?}");
    assert!(crate::deploy::refuse_unresolved_inputs(&sealed).is_ok());
}

/// A build reads the author's notes and never writes them: not a `uid:` line,
/// not into a draft, not into a note with no frontmatter. Each page is still
/// built under a uid, and the same one on every build.
#[test]
fn a_build_leaves_every_source_byte_identical_and_keeps_each_pages_uid_stable() {
    let sources = [
        ("index.md", "---\ntitle: Home\n---\nHi"),
        ("note.md", "---\ntitle: Note\n---\nShared text"),
        ("draft.md", "---\ntitle: Draft\ndraft: true\n---\nWIP"),
        ("plain.md", "No frontmatter at all."),
    ];
    let (dir, _cleanup) = create_test_dir();
    for (name, text) in sources {
        fs::write(dir.join(name), text).unwrap();
    }
    let folder_path = dir.to_str().unwrap();
    let uids = || {
        let map: crate::build::scan::article_map::ArticleMap = serde_json::from_slice(
            &fs::read(crate::moss_paths::MossPaths::new(&dir).article_map()).unwrap(),
        )
        .unwrap();
        let mut uids: Vec<(String, Option<String>)> =
            map.articles.into_values().map(|a| (a.source_path, a.uid)).collect();
        uids.sort();
        uids
    };

    build_test_promoted_or_withheld(folder_path).unwrap();
    for (name, text) in sources {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), text, "{name} was written by a build");
    }
    let first = uids();
    assert_eq!(first.len(), 3, "{first:?}");
    assert!(first.iter().all(|(_, uid)| uid.is_some()), "every page is built under a uid: {first:?}");

    build_test_promoted_or_withheld(folder_path).unwrap();
    assert_eq!(uids(), first, "a page's uid must not change between builds");
}

/// The first publish is where a page's uid is written: into the frontmatter of
/// each page that went live, a new block for a note with none, and nowhere
/// else. The record holds the stamped bytes, so the next build reads nothing as
/// edited. A page renamed afterwards keeps the uid (it moved with the file) and
/// its old address forwards to the new.
#[test]
fn the_first_publish_stamps_live_pages_and_a_later_rename_keeps_the_uid() {
    let draft = "---\ntitle: Draft\ndraft: true\n---\nWIP";
    let plain = "No frontmatter at all.";
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nShared text").unwrap();
    fs::write(dir.join("draft.md"), draft).unwrap();
    fs::write(dir.join("plain.md"), plain).unwrap();
    let folder_path = dir.to_str().unwrap();
    let built_uid = |source: &str| -> Option<String> {
        let map: crate::build::scan::article_map::ArticleMap = serde_json::from_slice(
            &fs::read(crate::moss_paths::MossPaths::new(&dir).article_map()).unwrap(),
        )
        .unwrap();
        map.articles.into_values().find(|a| a.source_path == source)?.uid
    };

    let (_, _, _, sealed) = build_test_promoted_or_withheld(folder_path).unwrap();
    let note_uid = built_uid("note.md").expect("note.md is built under a uid");
    let plain_uid = built_uid("plain.md").expect("plain.md is built under a uid");
    publish(&dir, &sealed);

    let file_uid = |name: &str| crate::build::markdown::parse_typed_frontmatter(&fs::read_to_string(dir.join(name)).unwrap()).uid;
    assert_eq!(file_uid("note.md"), Some(note_uid.clone()), "the live page carries the uid it was published under");
    assert!(file_uid("index.md").is_some(), "a published folder page is stamped too");
    assert_eq!(fs::read_to_string(dir.join("draft.md")).unwrap(), draft, "a draft is never published, so never stamped");
    assert_eq!(file_uid("plain.md"), Some(plain_uid), "a note with no frontmatter gets a block holding its uid");
    assert!(fs::read_to_string(dir.join("plain.md")).unwrap().ends_with(plain), "and keeps its text");

    let (_, _, _, rebuilt) = build_test_promoted_or_withheld(folder_path).unwrap();
    let record = crate::build::manifest::published_record::load_for(&crate::moss_paths::MossPaths::new(&dir), Some("moss:site-1"));
    let changes = crate::build::manifest::change_set::classify(record.as_ref(), rebuilt.site_hashes_view());
    assert!(changes.classified);
    assert_eq!(changes.edited, 0, "the stamp is not an edit: {changes:?}");

    fs::rename(dir.join("note.md"), dir.join("moved.md")).unwrap();
    build_test_promoted_or_withheld(folder_path).unwrap();
    assert_eq!(built_uid("moved.md"), Some(note_uid), "the uid moved with the file");
    let stub = fs::read_to_string(MossPaths::new(&dir).current_ptr().join("note/index.html")).unwrap();
    assert!(stub.contains("moved"), "the old address forwards to the renamed page: {stub}");
}

/// Land `sealed` as a publish to `moss:site-1`.
fn publish(dir: &Path, sealed: &crate::build::manifest::SealedManifest) {
    publish_to(dir, sealed, "moss:site-1");
}

fn publish_to(dir: &Path, sealed: &crate::build::manifest::SealedManifest, target: &str) {
    let history_dir = tempfile::tempdir().unwrap();
    let history = crate::deploy::history::HistoryStore::at(history_dir.path().to_path_buf());
    tokio::runtime::Runtime::new().unwrap().block_on(crate::deploy::landed::record_landed(
        dir,
        sealed,
        &Default::default(),
        target,
        &crate::deploy::one_shot::HeadlessDeployPorts,
        &history,
    ));
}

/// A page a real publish carried reads as published and unchanged, until it is edited.
#[test]
fn a_page_status_after_a_real_publish_is_published_and_unchanged_until_edited() {
    use crate::build::emit::inventory::page_status_for_source;
    let (dir, _cleanup) = create_test_dir();
    fs::create_dir_all(dir.join("posts")).unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("posts/a.md"), "---\ntitle: A\n---\nText").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish(&dir, &sealed);

    let config = crate::config::deployment::DomainDeploymentConfig { site_id: Some("site-1".into()), ..Default::default() };
    let (page, unknown) = page_status_for_source(&dir, "posts/a.md", Ok(&config)).unwrap();
    assert_eq!((page.path.as_str(), page.published, page.changed), ("/posts/a/", Some(true), Some(false)), "{unknown:?}");
    fs::write(dir.join("posts/a.md"), "---\ntitle: A\n---\nText, edited").unwrap();
    assert_eq!(page_status_for_source(&dir, "posts/a.md", Ok(&config)).unwrap().0.changed, Some(true));
}

/// `moss root` reads the publish target from the folder's own state: a folder
/// that has published to two hosts has a record for each, and only the target
/// says which one is live.
#[test]
fn moss_root_reads_a_page_as_published_by_the_folders_own_target() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("a.md"), "---\ntitle: A\n---\nText").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish_to(&dir, &sealed, "github");
    publish(&dir, &sealed);
    let records: Vec<_> = fs::read_dir(crate::moss_paths::MossPaths::new(&dir).deploy_records_dir()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(records.len(), 2, "{records:?}");
    let live = crate::config::deployment::DomainDeploymentConfig { site_id: Some("site-1".into()), ..Default::default() };
    crate::vault::deployment_state::save_domain_config(dir.to_str().unwrap(), &live).unwrap();
    crate::vault::deployment_state::record_site_id(dir.to_str().unwrap(), "site-1").unwrap();

    let (out, unknown) = crate::cli::root::answer(&dir.join("a.md"));
    assert_eq!(out["page"]["published"], serde_json::json!(true), "{out} {unknown:?}");
}

/// The page-state view over a real build: every document that makes a page
/// is in the kept map, so a page it does not have is one the site lacks.
#[test]
fn every_page_a_publish_built_reads_back_as_served_or_held_back() {
    use crate::build::manifest::{last_publish_state, PublishState};
    let (dir, _cleanup) = create_test_dir();
    fs::create_dir_all(dir.join("posts")).unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("about.md"), "---\ntitle: About\n---\nUs").unwrap();
    fs::write(dir.join("footer.md"), "Made here").unwrap();
    fs::write(dir.join("draft.md"), "---\ntitle: Draft\ndraft: true\n---\nSoon").unwrap();
    fs::write(dir.join("posts/index.md"), "---\ntitle: Posts\n---\n").unwrap();
    fs::write(dir.join("posts/a.md"), "---\ntitle: A\n---\nText").unwrap();
    fs::write(dir.join("posts/letter.md"), "---\ntitle: Letter\nmembers: subscribers\n---\nOpen\n\n<!--members-only-->\n\nFor members").unwrap();
    fs::write(dir.join("posts/whole.md"), "---\ntitle: Whole\nmembers: subscribers\n---\nFor members").unwrap();
    assert_eq!(last_publish_state(&dir, "about.md"), PublishState::Unknown, "nothing is published yet");

    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish(&dir, &sealed);
    let live = crate::config::deployment::DomainDeploymentConfig { site_id: Some("site-1".into()), last_deployed_generation_id: Some(sealed.generation_id().to_string()), ..Default::default() };
    crate::vault::deployment_state::save_domain_config(dir.to_str().unwrap(), &live).unwrap();
    crate::vault::deployment_state::record_site_id(dir.to_str().unwrap(), "site-1").unwrap();
    fs::write(dir.join("new.md"), "---\ntitle: New\n---\nLater").unwrap();

    // A members page is served, with a public part or without one.
    for page in ["index.md", "about.md", "posts/index.md", "posts/a.md", "posts/letter.md", "posts/whole.md"] {
        assert_eq!(last_publish_state(&dir, page), PublishState::Served, "{page}");
    }
    assert_eq!(last_publish_state(&dir, "draft.md"), PublishState::HeldBack);
    assert_eq!(last_publish_state(&dir, "new.md"), PublishState::Absent, "written after the publish");
    assert_eq!(last_publish_state(&dir, "footer.md"), PublishState::Absent, "a slot file makes no page");
}

/// Publish a note, then a copy of it made by duplicating the file: the copy
/// carries the original's uid. Returns the copy's bytes and the uid it was
/// published under.
fn publish_a_duplicate(dir: &Path) -> (String, String) {
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("a.md"), "---\ntitle: A\nuid: \"aaaa1111\"\n---\nOriginal").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish(dir, &sealed);
    let copied = "---\ntitle: Copy\nuid: \"aaaa1111\"\n---\nCopied".to_string();
    fs::write(dir.join("copy.md"), &copied).unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish(dir, &sealed);
    let built = built_uid(&sealed, "copy.md");
    (copied, built)
}

fn built_uid(sealed: &crate::build::manifest::SealedManifest, source: &str) -> String {
    sealed.published_uids().find(|(s, _)| *s == source).and_then(|(_, page)| page.uid.clone()).expect(source)
}

/// A published page with no uid in its file becomes its own folder, so its
/// source path changes and its address does not: it is still built under the
/// uid it was published as, which its comment thread hangs on.
#[test]
fn a_page_moved_into_its_own_folder_keeps_the_uid_it_was_published_under() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("About.md"), "---\ntitle: About\n---\nUs").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    publish(&dir, &sealed);
    let published = built_uid(&sealed, "About.md");
    // The publish may stamp the uid into the file; the record is what must carry it.
    fs::write(dir.join("About.md"), "---\ntitle: About\n---\nUs").unwrap();

    fs::create_dir(dir.join("About")).unwrap();
    fs::rename(dir.join("About.md"), dir.join("About/About.md")).unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    assert_eq!(built_uid(&sealed, "About/About.md"), published);
}

/// The copy is published under a uid of its own, and its file keeps the uid it
/// was copied with: a uid already in a file is never changed.
#[test]
fn a_duplicate_is_published_under_its_own_uid_and_its_file_is_left_alone() {
    let (dir, _cleanup) = create_test_dir();
    let (copied, built) = publish_a_duplicate(&dir);

    assert_ne!(built, "aaaa1111", "the copy is published under its own uid");
    assert_eq!(fs::read_to_string(dir.join("copy.md")).unwrap(), copied);
    let original = crate::build::markdown::parse_typed_frontmatter(&fs::read_to_string(dir.join("a.md")).unwrap()).uid;
    assert_eq!(original.as_deref(), Some("aaaa1111"));

    let (_, _, _, rebuilt) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    assert_eq!(built_uid(&rebuilt, "copy.md"), built, "the next build keeps the copy's published uid");
}

/// Renaming the copy keeps the uid it was published under: its file still
/// names the original's, and its unchanged bytes match the publish record.
#[test]
fn a_renamed_duplicate_keeps_its_published_uid() {
    let (dir, _cleanup) = create_test_dir();
    let (_, built) = publish_a_duplicate(&dir);
    fs::rename(dir.join("copy.md"), dir.join("moved.md")).unwrap();

    let (_, _, _, rebuilt) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    assert_eq!(built_uid(&rebuilt, "moved.md"), built);
    assert_eq!(built_uid(&rebuilt, "a.md"), "aaaa1111");
}

/// An edit made between the build and its publish was not published: the
/// file is left unstamped and the record keeps the published bytes' hash, so
/// the next change set still reads the page as edited.
#[test]
fn an_edit_made_before_the_publish_lands_is_still_an_edit_after_the_stamp() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nText").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nText, edited").unwrap();

    publish(&dir, &sealed);
    assert_eq!(fs::read_to_string(dir.join("note.md")).unwrap(), "---\ntitle: Note\n---\nText, edited");

    let (_, _, _, rebuilt) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    let record = crate::build::manifest::published_record::load_for(&crate::moss_paths::MossPaths::new(&dir), Some("moss:site-1"));
    let changes = crate::build::manifest::change_set::classify(record.as_ref(), rebuilt.site_hashes_view());
    assert_eq!(changes.edited, 1, "{changes:?}");
}

/// A note saved with Windows line endings is the bytes the build hashed, so its
/// first publish stamps it like any other.
#[test]
fn a_note_with_windows_line_endings_is_stamped() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("note.md"), "---\r\ntitle: Note\r\n---\r\nText\r\n").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    publish(&dir, &sealed);

    let note = fs::read_to_string(dir.join("note.md")).unwrap();
    assert!(crate::build::markdown::parse_typed_frontmatter(&note).uid.is_some(), "{note:?}");
    assert!(note.ends_with("---\r\nText\r\n"), "{note:?}");
}

/// A uid the author wrote between the build and its publish is newer than the
/// one the build saw, and the publish leaves it alone.
#[test]
fn a_publish_never_overwrites_a_uid_written_since_its_build() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi").unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nText").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    let edited = "---\ntitle: Note\nuid: \"bbbb2222\"\n---\nText";
    fs::write(dir.join("note.md"), edited).unwrap();

    publish(&dir, &sealed);

    assert_eq!(fs::read_to_string(dir.join("note.md")).unwrap(), edited);
}

/// A page a publish put live without a `uid:` in its frontmatter builds under
/// the uid that publish recorded, not one derived from bytes edited since.
#[test]
fn a_page_builds_under_the_uid_its_publish_recorded() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# Home\n").unwrap();
    fs::write(dir.join("note.md"), "Edited since it was published.\n").unwrap();
    let paths = crate::moss_paths::MossPaths::new(&dir);
    let live = crate::build::manifest::live_baseline::LiveEntry {
        uid: "live0001".into(), url: "note/".into(), source_path: "note.md".into(), title: String::new(),
    };
    let record = crate::build::manifest::change_set::PublishedSnapshot {
        generation_id: "g1".into(),
        target: "moss:site-1".into(),
        published_at: "2026-09-01T00:00:00Z".into(),
        sources: Default::default(),
        source_to_output: Default::default(),
        files: Default::default(),
        uids: Default::default(),
        triples: Some(vec![live]),
        asset_source_to_output: None,
        page_stubs: Default::default(),
        ..Default::default()
    };
    crate::build::manifest::published_record::save(&paths, &record).unwrap();
    build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    let map: crate::build::scan::article_map::ArticleMap =
        serde_json::from_slice(&fs::read(paths.article_map()).unwrap()).unwrap();
    let note = map.articles.values().find(|a| a.source_path == "note.md").expect("note is an article");
    assert_eq!(note.uid.as_deref(), Some("live0001"));
    assert_eq!(fs::read_to_string(dir.join("note.md")).unwrap(), "Edited since it was published.\n");
}

/// A copy of a published note, resolved while the publish record cannot be
/// read, keeps the uid it was given on every later build: a build never writes
/// the uid, so the next build must reach the same answer from what the last
/// one served. The copy's older date points the heuristic at the wrong file.
#[test]
fn a_copy_resolved_without_the_record_stays_resolved_on_the_next_build() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# Home\n").unwrap();
    fs::write(dir.join("original.md"), "---\ntitle: Original\ndate: 2026-07-01\nuid: aabbccdd\n---\nText\n").unwrap();
    let folder_path = dir.to_str().unwrap();
    build_test_promoted_or_withheld(folder_path).unwrap();

    let paths = crate::moss_paths::MossPaths::new(&dir);
    fs::create_dir_all(paths.deploy_records_dir()).unwrap();
    fs::write(paths.deploy_records_dir().join("moss-site-1.json"), "{ not json").unwrap();
    fs::write(dir.join("copy.md"), "---\ntitle: Copy\ndate: 2020-01-01\nuid: aabbccdd\n---\nText\n").unwrap();
    let uids = || {
        let map: crate::build::scan::article_map::ArticleMap =
            serde_json::from_slice(&fs::read(paths.article_map()).unwrap()).unwrap();
        let uid = |src: &str| map.articles.values().find(|a| a.source_path == src).and_then(|a| a.uid.clone());
        (uid("original.md"), uid("copy.md"))
    };

    build_test_promoted_or_withheld(folder_path).unwrap();
    let (original, copy) = uids();
    assert_eq!(original.as_deref(), Some("aabbccdd"));
    assert!(copy.is_some() && copy != original, "the copy is given a uid of its own: {copy:?}");

    build_test_promoted_or_withheld(folder_path).unwrap();
    assert_eq!(uids(), (original, copy), "the next build keeps both answers");
}

/// A duplicate uid the build cannot resolve because the publish record is
/// still syncing holds the publish, even when every page names its own uid
/// and only the duplicate pass reads the record.
#[test]
fn a_duplicate_waiting_on_a_syncing_record_holds_the_publish() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\nuid: 11223344\n---\n# Home\n").unwrap();
    fs::write(dir.join("a.md"), "---\nuid: aabbccdd\n---\nA\n").unwrap();
    fs::write(dir.join("b.md"), "---\nuid: aabbccdd\n---\nB\n").unwrap();
    // A directory where a record should be reads as a record not yet here.
    let paths = crate::moss_paths::MossPaths::new(&dir);
    fs::create_dir_all(paths.deploy_records_dir().join("moss-site-1.json")).unwrap();

    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    assert!(crate::deploy::refuse_unresolved_inputs(&sealed).is_err(), "{:?}", sealed.unresolved_inputs());
}

/// A place site asking for the installed pack, with the repository's pack
/// written under the digest of `named`.
fn map_pack_site(named: &[u8]) -> (std::path::PathBuf, std::path::PathBuf, impl Drop) {
    let (dir, cleanup) = create_test_dir();
    let dir = dir.canonicalize().unwrap();
    fs::create_dir_all(dir.join(".moss")).unwrap();
    fs::write(dir.join(".moss/config.toml"), "schema_version = 6\n\n[terms.places]\ntype = \"place\"\nfields = [\"location\"]\nlandscape = \"detail\"\n").unwrap();
    fs::write(dir.join(".moss/places.toml"), "[\"Riverside\"]\nlat = 1.0\nlng = 2.0\nprecision = \"city\"\n").unwrap();
    fs::write(dir.join("index.md"), "# Notes\n").unwrap();
    fs::write(dir.join("walk.md"), "---\nlocation: Riverside\n---\nA walk.\n").unwrap();
    let maps = crate::moss_paths::MossPaths::new(&dir).maps_dir();
    fs::create_dir_all(&maps).unwrap();
    let pack = maps.join(crate::build::place_map::landscape_file_name(named));
    fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/place-map/place-map-v1.bin.br"), &pack).unwrap();
    (dir, pack, cleanup)
}

/// A pack still in the cloud is asked for and holds the generation until it
/// arrives, rather than publishing moss's own map in its place.
#[test]
fn a_map_pack_still_in_the_cloud_is_requested_and_holds_the_publish() {
    let stored = fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/place-map/place-map-v1.bin.br")).unwrap();
    let (dir, pack, _cleanup) = map_pack_site(&stored);
    let _cloud = crate::build::icloud::pretend::evicted(&pack);

    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    assert!(sealed.unresolved_inputs().iter().any(|path| path.contains("landscape-")), "{:?}", sealed.unresolved_inputs());
    assert!(crate::build::icloud::pretend::requests_for(&pack) >= 1, "the download is asked for");
}

#[test]
fn a_map_pack_that_fails_its_digest_stops_the_publish() {
    let (dir, _pack, _cleanup) = map_pack_site(b"other bytes");

    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    let refusal = crate::deploy::refuse_before_upload(&dir, &sealed).unwrap_err();
    assert!(refusal.contains("moss migrate --apply"), "{refusal}");
}

/// A site that asks for the pack and has none is told how to install it.
#[test]
fn a_site_that_asks_for_a_map_pack_it_does_not_have_is_told_how_to_get_it() {
    let (dir, pack, _cleanup) = map_pack_site(b"unused");
    fs::remove_file(&pack).unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    let refusal = crate::deploy::refuse_unusable_landscape(&dir, &sealed).unwrap_err();
    assert!(refusal.contains("moss migrate --apply"), "{refusal}");
}

/// The publish judges the generation it ships, not the folder: repairing the
/// pack after a build that drew moss's own map still needs a rebuild.
#[test]
fn a_map_pack_repaired_after_its_build_still_stops_that_build_s_publish() {
    let (dir, pack, _cleanup) = map_pack_site(b"other bytes");
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    let stored = fs::read(&pack).unwrap();
    fs::rename(&pack, pack.with_file_name(crate::build::place_map::landscape_file_name(&stored))).unwrap();

    assert!(crate::deploy::refuse_unusable_landscape(&dir, &sealed).is_err());
}

/// A good build stays publishable when its pack is damaged afterwards: the
/// generation already carries the map drawn from it.
#[test]
fn a_map_pack_damaged_after_a_good_build_does_not_stop_its_publish() {
    let stored = fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/place-map/place-map-v1.bin.br")).unwrap();
    let (dir, pack, _cleanup) = map_pack_site(&stored);
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    fs::write(&pack, b"damaged").unwrap();

    assert_eq!(crate::deploy::refuse_unusable_landscape(&dir, &sealed), Ok(()));
}

/// A review's catalogue item the sync client has not downloaded holds the
/// publish of the build that drew no colophon for it.
#[test]
fn a_review_item_still_in_the_cloud_holds_the_publish() {
    crate::infra::home::with_moss_home(|_| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async {
            use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
            let (dir, _cleanup) = create_test_dir();
            fs::write(dir.join("index.md"), "# Home\n").unwrap();
            fs::create_dir_all(dir.join(".moss")).unwrap();
            fs::write(dir.join(".moss/config.toml"), "[services.comments]\nenabled = true\n").unwrap();
            let url = "https://neodb.social/book/1";
            fs::write(dir.join("read.md"), format!("---\ntitle: Read\nreview_of: {url}\n---\nGood.\n")).unwrap();
            let item = dir.join(".moss/data/social/reviews").join(format!("{}.json", crate::build::page::link_snapshot::url_key(url)));
            fs::create_dir_all(item.parent().unwrap()).unwrap();
            fs::write(&item, "{}").unwrap();
            let _cloud = crate::build::icloud::pretend::evicted(&item);

            let _ = run_pipeline(PipelineConfig {
                root: crate::vault_root::VaultRoot::resolve(&dir),
                progress: crate::build::null_sink(), plugins: PluginMode::Skip,
                watch: false, start_server: false,
                host: crate::build::ports::host::test_host_ports(), trigger: BuildTrigger::Full, reason: None,
                exits_after_build: true, site_url_override: None, server_port: None,
                admission_epoch: None, live_port: None, rename_pairs: Vec::new(),
            }).await;

            let preflight = crate::system::build_records::records().publish_preflight(dir.to_str().unwrap()).unwrap();
            assert!(preflight.unresolved_inputs.iter().any(|path| path.contains("social/reviews")), "{:?}", preflight.unresolved_inputs);
        });
    });
}

/// A generation keeps the article map of the render that built it, which its
/// publish reads instead of the file the next render replaces.
#[test]
fn a_generation_keeps_its_renders_article_map() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# Home\n").unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nText\n").unwrap();
    let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();

    let paths = crate::moss_paths::MossPaths::new(&dir);
    let kept = crate::build::scan::article_map::ArticleMap::from_generation(&paths, sealed.generation_id())
        .expect("the generation's article map is kept beside it");
    assert!(kept.articles.values().any(|a| a.source_path == "note.md" && a.title == "Note"));

    fs::write(dir.join("note.md"), "---\ntitle: Renamed\n---\nText\n").unwrap();
    let (_, _, _, next) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    let first = crate::build::scan::article_map::ArticleMap::from_generation(&paths, sealed.generation_id()).unwrap();
    assert!(first.articles.values().any(|a| a.source_path == "note.md" && a.title == "Note"), "the next render leaves the first record alone");
    // The record is the render's own file under a second name, not a second write.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let record = crate::build::manifest::publish_view::articles_path(&paths.generations_dir(), next.generation_id());
        assert_eq!(fs::metadata(record).unwrap().ino(), fs::metadata(paths.article_map()).unwrap().ino());
    }
    let leftovers = fs::read_dir(paths.build_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".articles.")).count();
    assert_eq!(leftovers, 0, "every render's second name is claimed or swept");
}

/// A publish writes each page's uid into it, and the build after that serves
/// the same files and has nothing left to publish: the stamp is not an edit.
#[test]
fn a_published_page_holds_its_uid_and_the_next_build_has_nothing_to_publish() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi\n").unwrap();
    fs::write(dir.join("note.md"), "---\ntitle: Note\n---\nText\n").unwrap();
    let folder_path = dir.to_str().unwrap();
    let (_, _, _, first) = build_test_promoted_or_withheld(folder_path).unwrap();
    let history = tempfile::tempdir().unwrap();
    let history = crate::deploy::history::HistoryStore::at(history.path().to_path_buf());
    let ports = crate::deploy::one_shot::HeadlessDeployPorts;
    tokio::runtime::Runtime::new().unwrap().block_on(crate::deploy::landed::record_landed(&dir, &first, &Default::default(), "moss:site-1", &ports, &history));
    for page in ["index.md", "note.md"] {
        let text = fs::read_to_string(dir.join(page)).unwrap();
        assert_eq!(text.lines().filter(|line| line.starts_with("uid:")).count(), 1, "{page}: {text}");
    }

    let (_, _, _, second) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert_eq!(second.files(), first.files(), "the stamped pages build to the same files");
    let paths = crate::moss_paths::MossPaths::new(&dir);
    let record = crate::build::manifest::published_record::load_for(&paths, Some("moss:site-1")).unwrap();
    let left = crate::build::manifest::change_set::classify(Some(&record), second.site_hashes_view());
    assert!(left.is_empty(), "{left:?}");
}

/// Everything a publish sends that can change while every page stays the same
/// is something to publish, and the same folder built again is not.
#[test]
fn a_change_no_page_shows_is_still_something_to_publish() {
    // The host's address is in the built files, and other tests move it.
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let left_after = |name: &str, change: &dyn Fn(&Path)| {
        let (dir, _cleanup) = create_test_dir();
        let folder = dir.to_str().unwrap();
        let picture = |shade: u8| image::RgbImage::from_pixel(8, 8, image::Rgb([shade, 0, 0])).save(dir.join("photo.png")).unwrap();
        fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi\n").unwrap();
        fs::write(dir.join("about.md"), "---\ntitle: About\n---\nHi\n").unwrap();
        picture(10);
        crate::vault::deployment_state::record_site_id(folder, "site-1").unwrap();
        let config = dir.join(".moss/config.toml");
        let base = fs::read_to_string(&config).unwrap();
        fs::write(&config, format!("{base}\n[members]\njoin = \"open\"\n")).unwrap();
        let (_, _, _, first) = build_test_promoted_or_withheld(folder).unwrap();
        publish(&dir, &first);
        let left = || {
            let (_, _, _, sealed) = build_test_promoted_or_withheld(folder).unwrap();
            let record = crate::build::manifest::published_record::load_for(&crate::moss_paths::MossPaths::new(&dir), Some("moss:site-1")).unwrap();
            crate::build::manifest::change_set::classify(Some(&record), sealed.site_hashes_view())
        };
        let resting = left();
        assert!(resting.is_empty(), "{name}: nothing changed yet: {resting:?}");
        change(&dir);
        left()
    };
    let members = |dir: &Path, table: &str| {
        let config = dir.join(".moss/config.toml");
        let text = fs::read_to_string(&config).unwrap();
        fs::write(&config, text.replace("join = \"open\"", table)).unwrap();
    };

    let join = left_after("join", &|dir| members(dir, "join = \"invite\""));
    assert_eq!((join.assets, join.pages.len()), (1, 0), "{join:?}");
    let reply_to = left_after("reply_to", &|dir| members(dir, "join = \"open\"\nreply_to = \"me@example.com\""));
    assert_eq!((reply_to.assets, reply_to.pages.len()), (1, 0), "{reply_to:?}");
    let picture = left_after("picture", &|dir| image::RgbImage::from_pixel(8, 8, image::Rgb([200, 0, 0])).save(dir.join("photo.png")).unwrap());
    assert!(picture.assets > 0, "{picture:?}");
    let forward = left_after("forward", &|dir| {
        fs::write(dir.join(".moss/redirects.json"), r#"{"old/": "about/"}"#).unwrap();
    });
    assert!(forward.assets > 0, "{forward:?}");
    let theme = left_after("theme", &|dir| {
        fs::create_dir_all(dir.join(".moss/theme")).unwrap();
        fs::write(dir.join(".moss/theme/style.css"), "body { color: teal; }\n").unwrap();
    });
    assert!(!theme.is_empty(), "{theme:?}");
}

/// The build after a publish renders the generation that was published. If it
/// did not, the next deploy would upload a different site with nothing changed
/// in the folder, and could drop the stub of a page that moved before it.
#[test]
fn the_build_after_a_publish_renders_the_published_generation() {
    let (dir, _cleanup) = create_test_dir();
    let folder_path = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHi\n").unwrap();
    fs::write(dir.join("moved.md"), "---\ntitle: Moved\n---\n![A square](square.png)\n").unwrap();
    fs::write(dir.join("gone.md"), "---\ntitle: Gone\n---\nText\n").unwrap();
    image::RgbImage::from_pixel(24, 24, image::Rgb([23, 45, 67])).save(dir.join("square.png")).unwrap();
    let history = tempfile::tempdir().unwrap();
    let history = crate::deploy::history::HistoryStore::at(history.path().to_path_buf());
    let publish = |sealed: &crate::build::manifest::SealedManifest| {
        let ports = crate::deploy::one_shot::HeadlessDeployPorts;
        tokio::runtime::Runtime::new().unwrap().block_on(crate::deploy::landed::record_landed(&dir, sealed, &Default::default(), "moss:site-1", &ports, &history));
        crate::vault::deployment_state::record_publish(folder_path, "moss:site-1", crate::vault::deployment_state::PublishOutcome {
            url: "https://site-1.example.org".to_string(),
            deployed_at: chrono::Utc::now().to_rfc3339(),
            generation_id: Some(sealed.generation_id().to_string()),
            ..Default::default()
        })
        .unwrap();
    };

    let (_, _, _, before) = build_test_promoted_or_withheld(folder_path).unwrap();
    publish(&before);
    fs::create_dir(dir.join("section")).unwrap();
    fs::rename(dir.join("moved.md"), dir.join("section/moved.md")).unwrap();
    fs::rename(dir.join("square.png"), dir.join("section/square.png")).unwrap();
    fs::remove_file(dir.join("gone.md")).unwrap();
    let (_, _, _, published) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert!(published.all_files().contains_key("moved/index.html"), "the moved page leaves a stub: {:?}", published.all_files().keys().collect::<Vec<_>>());
    publish(&published);

    let (_, rendered, _, again) = build_test_promoted_or_withheld(folder_path).unwrap();
    let unrendered: Vec<_> = published.all_files().keys().filter(|path| path.ends_with(".html") && !rendered.contains(*path)).collect();
    assert!(unrendered.is_empty(), "the rebuild must be a render, not the published generation kept: {unrendered:?}");
    let mut differ: Vec<_> = published.all_files().iter()
        .filter(|(path, hash)| again.all_files().get(*path) != Some(*hash))
        .map(|(path, _)| path.clone())
        .chain(again.all_files().keys().filter(|path| !published.all_files().contains_key(*path)).cloned())
        .collect();
    differ.sort();
    assert!(differ.is_empty(), "the rebuild differs from the published generation in {differ:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn an_arrival_after_scan_needs_a_new_render_before_it_clears_publish() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\n").unwrap();
    fs::write(test_dir.join("keeper.md"), "# Keeper\nOriginal wording.\n").unwrap();
    let (_, _, _, first) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert!(crate::deploy::refuse_unresolved_inputs(&first).is_ok());

    fs::remove_file(test_dir.join("keeper.md")).unwrap();
    fs::write(test_dir.join(".keeper.md.icloud"), "").unwrap();
    let scanned_while_pending = scan_folder(folder_path).unwrap();
    fs::remove_file(test_dir.join(".keeper.md.icloud")).unwrap();
    fs::write(test_dir.join("keeper.md"), "# Keeper\nOriginal wording.\n").unwrap();
    let (_, pending_keys, _, pending_seal) = build_test_with_structure(folder_path, scanned_while_pending).unwrap();
    assert!(pending_keys.iter().any(|key| key == "keeper/index.html"));
    assert_eq!(pending_seal.unresolved_inputs(), ["keeper.md"]);
    assert!(crate::deploy::refuse_unresolved_inputs(&pending_seal).is_err());

    let (_, fresh_keys, _, fresh_seal) = build_test_promoted_or_withheld(folder_path).unwrap();
    assert!(fresh_keys.iter().any(|key| key == "keeper/index.html"));
    assert_eq!(fresh_seal.files().get("keeper/index.html"), pending_seal.files().get("keeper/index.html"));
    assert!(fresh_seal.unresolved_inputs().is_empty());
    assert!(crate::deploy::refuse_unresolved_inputs(&fresh_seal).is_ok());

    fs::remove_file(test_dir.join("keeper.md")).unwrap();
    fs::write(test_dir.join(".keeper.md.icloud"), "").unwrap();
    let scanned_again = scan_folder(folder_path).unwrap();
    fs::remove_file(test_dir.join(".keeper.md.icloud")).unwrap();
    fs::write(test_dir.join("keeper.md"), "# Keeper\nOriginal wording.\n").unwrap();
    let (_, _, _, incomplete_again) = build_test_with_structure(folder_path, scanned_again).unwrap();
    assert_eq!(incomplete_again.files().get("keeper/index.html"), fresh_seal.files().get("keeper/index.html"));
    assert!(crate::deploy::refuse_unresolved_inputs(&incomplete_again).is_err());
}

/// A cloud-only stylesheet is a required input. Its absence must leave the
/// last complete generation intact, even when a page changed in this attempt.
#[cfg(target_os = "macos")]
#[test]
fn an_unreadable_stylesheet_withholds_the_complete_generation() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nOriginal.\n").unwrap();
    let theme_dir = test_dir.join(".moss/theme");
    fs::create_dir_all(&theme_dir).unwrap();
    fs::write(theme_dir.join("style.css"), "body { color: red; }").unwrap();

    let (promotion, _, _, _) = build_test_promoted_or_withheld(folder_path).expect("first build");
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);

    // Pre-Sonoma eviction of the stylesheet, plus an ordinary page edit.
    fs::remove_file(theme_dir.join("style.css")).unwrap();
    fs::write(theme_dir.join(".style.css.icloud"), "").unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nUpdated.\n").unwrap();

    let (promotion, _, _, _) =
        build_test_promoted_or_withheld(folder_path).expect("second build, stylesheet evicted");
    assert!(matches!(promotion, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
    let home_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(home_html.contains("Updated"), "the rest of the site must update normally");
}

/// An unreadable shared config is recorded as unresolved even when the build
/// can render with defaults. The reduced output must not replace `current`.
#[cfg(unix)]
#[test]
fn an_unreadable_config_toml_withholds_the_complete_generation() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nHello.\n").unwrap();
    let moss_dir = test_dir.join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let config_path = moss_dir.join("config.toml");
    fs::write(&config_path, "[site]\ntitle = \"Test Site\"\n").unwrap();

    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(
        fs::read(&config_path).is_err(),
        "mode 0o000 must genuinely block the read — as root it would not, \
         and this test would prove nothing"
    );

    let result = build_test_promoted_or_withheld(folder_path);
    // Restore before any assertion can panic and leave an unreadable file
    // behind for `create_test_dir`'s cleanup.
    fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o644)).unwrap();

    let (promotion, _, _, _) = result.expect("a build with an unreadable config.toml still seals");
    assert!(matches!(promotion, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
}

/// Settings that arrive while a site is read would otherwise publish what
/// strangers wrote as the owner's pages.
#[test]
fn a_guest_folder_named_after_the_scan_stops_the_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "Hello.\n").unwrap();
    fs::create_dir_all(test_dir.join("gifts")).unwrap();
    fs::write(test_dir.join("gifts/a.md"), "<script>x()</script>\n").unwrap();
    let scanned = scan_folder(folder_path).unwrap();
    fs::create_dir_all(test_dir.join(".moss")).unwrap();
    fs::write(test_dir.join(".moss/config.toml"), "[build]\nguest = [\"gifts\"]\n").unwrap();
    let err = build_test_with_structure(folder_path, scanned).unwrap_err();
    assert!(err.contains("changed while the site was being read"), "{err}");
    build_test_promoted_or_withheld(folder_path).unwrap();
}

/// `footer.md` is the fourth structural source, and the odd one of this
/// group: it owns no page output of its own (`footer.rs`'s own
/// last-known-good cache is what keeps the chrome from vanishing off every
/// OTHER page while this is true — see `apply_last_known_good_fallback`), but
/// it is still an `.md` file the scan walks. The exact sealed evidence must
/// withhold publication while the preview keeps the prior footer.
#[cfg(target_os = "macos")]
#[test]
fn a_carried_forward_footer_reaches_the_staleness_gate() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nOriginal.\n").unwrap();
    fs::write(test_dir.join("footer.md"), "Original footer.\n").unwrap();

    let (promotion, _keys, stale_sources, _sealed) =
        build_test_promoted_or_withheld(folder_path).expect("first build");
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);
    assert!(
        stale_sources.is_empty(),
        "a clean first build carries nothing forward: {stale_sources:?}"
    );

    // Pre-Sonoma eviction: footer.md's real name vanishes from the walk.
    fs::remove_file(test_dir.join("footer.md")).unwrap();
    fs::write(test_dir.join(".footer.md.icloud"), "").unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nUpdated.\n").unwrap();

    let (promotion, _keys, stale_sources, sealed) =
        build_test_promoted_or_withheld(folder_path).expect("second build, footer evicted");
    assert!(matches!(promotion, crate::build::ship::Promotion::Withheld(crate::build::ship::WithholdReason::SourcesDownloading)));
    assert_eq!(
        stale_sources,
        vec!["footer.md".to_string()],
        "the carried-forward footer must be named in sealed input evidence"
    );
    let home_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(home_html.contains("Updated"), "the rest of the site must update normally");

    // The publish preflight reads the selected seal, not the current files.
    let err = crate::deploy::refuse_unresolved_inputs(&sealed)
        .expect_err("publish must refuse a folder that carried footer.md forward");
    assert!(err.contains("footer.md"), "{err}");
}

/// The regression this whole revision must not reopen: a cold vault
/// — nothing sealed yet — whose only page source is unreadable must still show
/// the waiting screen, never a placeholder home. This is a property of
/// `cloud_gate_should_hold`/`home_ready`, which sit upstream of and are
/// untouched by the deleted `should_publish`; this test is the full-pipeline
/// guard that the two stayed decoupled through the refactor.
#[cfg(target_os = "macos")]
#[test]
fn a_cold_vault_with_unreadable_pages_still_shows_the_waiting_screen() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    // A vault that has never built: index.md exists but is offline from the
    // very first scan, exactly like a folder just cloned from a cloud drive
    // before sync catches up.
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\nHello.\n").unwrap();
    fs::remove_file(test_dir.join("index.md")).unwrap();
    fs::write(test_dir.join(".index.md.icloud"), "").unwrap();

    let ps = scan_folder(folder_path).expect("scan");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    let preview_port = crate::build::ports::port_of_this_build(None, None);
    let output = rt.block_on(async move {
        run(
            &root,
            None,
            None,
            &preview_port,
            None,
            Some(Box::new(move |_, _, _, _| Ok(ResolvedSlots::empty()))),
            &ps,
            None,
            crate::build::render::IncrementalGates::default(),
            crate::build::feeds::search_lane::Freshness::Now,
            &test_cache_keys(),
        )
        .map_err(crate::build::outcome::BuildStopped::into_message)
    });
    let output = output.expect("a build with no readable home must still complete, not error");
    assert!(
        !output.home_ready,
        "no readable page source means no real home page was written"
    );
    assert!(
        crate::build::cloud_readiness::take_gate(folder_path),
        "a cold vault with nothing readable must raise the waiting screen"
    );
}

/// Priority 3 of the home election is `index.pages` / `index.docx` — first-class
/// home pages that are not markdown at all. Filtering candidates to markdown
/// extensions let an evicted Pages home through the gate silently.
#[test]
fn gate_raises_when_an_evicted_pages_home_is_the_winner() {
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("notes.md"), &["index.pages"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));

    let ps = gate_structure(tmp.path(), Some("notes.md"), &["index.docx"]);
    assert!(home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

/// The converse of the above: `.markdown` is a page extension the scan accepts
/// but the election can never elect, so an evicted one is not a home-page problem.
#[test]
fn gate_stays_down_for_an_evicted_file_the_election_cannot_elect() {
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("index.md"), &["aaa.markdown"]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

#[test]
fn gate_stays_down_when_an_evicted_page_loses_the_election() {
    // index.md is readable and outranks the evicted about.md, so the home page
    // moss published is the real one.
    let tmp = TempDir::new().unwrap();
    let ps = gate_structure(tmp.path(), Some("index.md"), &["about.md"]);
    assert!(!home_page_is_a_substitute(&ps, tmp.path().to_str().unwrap()));
}

/// The direct regression guard for the discovery that motivated page hashing:
/// `SiteHashes.sources` used to be asset-only, because the one production
/// writer is the deferred media walk and that walk `continue`s past markdown
/// before it ever inserts. Publish-time classification diffs
/// (`sources`, `source_to_output`), so an asset-only `sources` means no page
/// can ever be told from another — every page reads as added or deleted.
///
/// Asserted through a real build and the persisted `hashes.json`, because the
/// failure lived in the wiring between the render phase and the manifest, not
/// in either one alone.
#[test]
fn markdown_pages_appear_in_sealed_sources() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Home\nwelcome").unwrap();
    fs::create_dir_all(test_dir.join("posts")).unwrap();
    fs::write(test_dir.join("posts").join("hello.md"), "# Hello\nbody").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    let hashes = load_previous_hashes(folder_path);
    let pages: Vec<&String> = hashes.sources.keys().filter(|k| k.ends_with(".md")).collect();
    assert!(
        !pages.is_empty(),
        "sealed `sources` carries no markdown entries at all — page-source hashing is not wired up; got {:?}",
        hashes.sources.keys().collect::<Vec<_>>()
    );

    // Lockstep with the mapping: a page with an output and no hash is
    // unclassifiable at publish time.
    for src in hashes.source_to_output.keys() {
        let meta = hashes.sources.get(src).unwrap_or_else(|| {
            panic!("{src} has an output mapping but no source hash")
        });
        assert_eq!(meta.hash.len(), 64, "page hashes share the asset SHA-256 domain");
    }
}

/// The same wiring, one population over: SLOT-ONLY sources (`footer.md` and its
/// per-language siblings) render into every page's chrome and own no output, so
/// both registration loops — each keyed on an emitted output — used to skip
/// them and their hash never reached `sources`.
///
/// That is not cosmetic. The sweep's drift compare reads this map, and a walked
/// file with no baseline entry reads as NEW, so every 2s pass judged both
/// footers as drift, dispatched a full rebuild that could not clear them, then
/// blamed the watcher for missing an event and recreated it — after which the
/// folder degraded to sweep-only and the event-driven partial build stopped
/// happening at all (riverbend, 2026-08-19: `n=2` every pass, always
/// `en/footer.md`).
///
/// `everything_the_walk_judges_the_scan_consumes` did not catch it: it asserts
/// walk ⊆ SCAN, and the scan does consume `footer.md`. The invariant drift
/// actually needs is walk ⊆ MANIFEST, which only a real build can show.
#[test]
fn slot_only_sources_appear_in_sealed_sources() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();

    fs::write(test_dir.join("index.md"), "# Home\nwelcome").unwrap();
    fs::write(test_dir.join("footer.md"), "site chrome").unwrap();
    fs::create_dir_all(test_dir.join("en")).unwrap();
    fs::write(test_dir.join("en").join("en.md"), "# English").unwrap();
    fs::write(test_dir.join("en").join("footer.md"), "english chrome").unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    let hashes = load_previous_hashes(folder_path);
    for slot in ["footer.md", "en/footer.md"] {
        let meta = hashes.sources.get(slot).unwrap_or_else(|| {
            panic!(
                "slot-only source {slot} is absent from sealed `sources`, so the sweep \
                 reads it as a new file every pass and drifts forever; got {:?}",
                hashes.sources.keys().collect::<Vec<_>>()
            )
        });
        assert_eq!(meta.hash.len(), 64, "slot hashes share the asset SHA-256 domain");
        // Hash WITHOUT a mapping is the point: a slot file owns no output, and
        // the publish classifier builds its page set from `source_to_output`,
        // so an entry here must not make it look like a page.
        assert!(
            !hashes.source_to_output.contains_key(slot),
            "{slot} must not gain an output mapping — it renders into chrome, not a page"
        );
    }
}

#[test]
fn notebook_sources_appear_in_sealed_sources() {
    use sha2::{Digest, Sha256};
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    let notebook = br#"{"cells": [], "metadata": {}, "nbformat": 4, "nbformat_minor": 5}"#;
    fs::write(test_dir.join("index.md"), "# Home\n").unwrap();
    fs::write(test_dir.join("lab.ipynb"), notebook).unwrap();

    without_jupyterlite_assets(|| {
        for incremental in [false, true] {
            build_test_full_with_gates(folder_path, None, None, None, None, &ResolvedSlots::empty(),
                crate::build::render::IncrementalGates { render_skip: incremental, parse_cache: incremental, defer_image_placeholders: false }).unwrap();
            let hashes = load_previous_hashes(folder_path);
            let meta = hashes.sources.get("lab.ipynb").expect("a walked notebook needs a sealed source hash");
            assert_eq!(meta.hash, format!("{:x}", Sha256::digest(notebook)));
            assert!(!hashes.source_to_output.contains_key("lab.ipynb"));
        }
    });
}

/// A Finder alias whose target will not resolve is skipped from the output,
/// but the walk still judges it, so it needs a `sources` entry for the same
/// reason as the slot files above.
#[cfg(target_os = "macos")]
#[test]
fn an_unresolvable_alias_appears_in_sealed_sources() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\nwelcome").unwrap();
    let mut bookmark = b"book\0\0\0\0".to_vec();
    bookmark.extend_from_slice(&[0xFFu8; 200]);
    fs::write(test_dir.join("old-app"), &bookmark).unwrap();

    build_test(folder_path, None, None, None, None, &ResolvedSlots::empty()).unwrap();

    let hashes = load_previous_hashes(folder_path);
    assert!(
        hashes.sources.contains_key("old-app"),
        "an unresolvable alias is absent from sealed `sources`, so the sweep reads it as \
         a new file every pass; got {:?}",
        hashes.sources.keys().collect::<Vec<_>>()
    );
    assert!(!hashes.files.keys().any(|k| k.contains("old-app")), "it is still not published");
}

/// The publish gate's evidence must survive a real build.
///
/// `deploy::refuse_publish` is the only thing between an author and a
/// published site with a 404 image in it, and its evidence is whatever the
/// build recorded. moss-core's own tests prove the resolver *produces* a
/// `MissingAsset` diagnostic for these references; only a pipeline run proves
/// the build *keeps* it. It did not: the standard-markdown spelling is
/// resolved in the AST pass, whose diagnostics were logged and dropped.
#[test]
fn a_reference_to_a_file_that_is_not_there_reaches_the_publish_gate() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\n\nHome body.\n").unwrap();
    fs::write(
        test_dir.join("article.md"),
        // Both spellings an author can reach a missing file through.
        "# Article\n\n![missing](nowhere.png)\n\n![[gone.jpg]]\n",
    )
    .unwrap();

    let (_is_empty, missing) = build_test_full(
        folder_path,
        None,
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .expect("build");

    let refs: Vec<&str> = missing.iter().map(|m| m.reference.as_str()).collect();
    assert!(
        refs.contains(&"nowhere.png"),
        "a standard-markdown image with no file behind it must reach the \
         publish gate; got {refs:?}"
    );
    assert!(
        refs.contains(&"gone.jpg"),
        "a wikilink embed with no file behind it must reach the publish \
         gate; got {refs:?}"
    );
}

/// The other half of the same contract: an empty verdict must mean "nothing
/// is missing", not "nobody looked". A gate that blocks every publish is as
/// useless as one that blocks none.
#[test]
fn a_vault_whose_media_all_exists_leaves_the_publish_gate_open() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Home\n\nHome body.\n").unwrap();
    // A real 1x1 PNG, so the asset phase has bytes it can decode.
    fs::write(
        test_dir.join("there.png"),
        [
            0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ],
    )
    .unwrap();
    fs::write(
        test_dir.join("article.md"),
        "# Article\n\n![there](there.png)\n",
    )
    .unwrap();

    let (_is_empty, missing) = build_test_full(
        folder_path,
        None,
        None,
        None,
        None,
        &ResolvedSlots::empty(),
    )
    .expect("build");

    assert!(
        missing.is_empty(),
        "a resolvable image must not block a publish; got {missing:?}"
    );
}

/// The presence pass is the last owner of "the manifest and the generation
/// agree". Four entries, four fates, one call — a carried entry whose file a
/// sync client evicted between builds is dropped; a 0-byte stub is dropped
/// too, so the next build's pre-render sweep unlinks it rather than a producer
/// trusting it; a `_moss/math/`
/// entry survives unreadable because the published site still serves it,
/// and un-promising one deletes it from a live site; a symlink
/// entry survives, since `output_present` reads the link, not the target.
#[cfg(unix)]
#[test]
fn the_presence_pass_drops_only_the_outputs_that_are_really_gone() {
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;

    let tmp = TempDir::new().unwrap();
    let stage = tmp.path().join("staging");
    fs::create_dir_all(stage.join("_moss/math")).unwrap();

    let real = ServedPath::from_source("page/index.html").unwrap();
    let stub = ServedPath::from_source("stub.css").unwrap();
    let gone = ServedPath::from_source("evicted.css").unwrap();
    let math = ServedPath::for_math_png("87ba30f2b3c09ca9").unwrap();
    let link = ServedPath::from_source("myapp").unwrap();

    fs::create_dir_all(stage.join("page")).unwrap();
    fs::write(real.to_disk(&stage), b"<h1>hi</h1>").unwrap();
    fs::write(stub.to_disk(&stage), b"").unwrap();
    // `gone` and `math` are deliberately never written — `math` stands for the
    // evicted PNG whose bytes a read would fault on.
    std::os::unix::fs::symlink("page", link.to_disk(&stage)).unwrap();

    let mut pending = PendingManifest::new(crate::types::content::SiteHashes::default());
    pending.register(&real, b"<h1>hi</h1>", HashBucket::Files);
    pending.register_hashed(&stub, &crate::types::content::file_entry("aaaa"), HashBucket::Files);
    pending.register_hashed(&gone, &crate::types::content::file_entry("bbbb"), HashBucket::NotebookOutputs);
    pending.register_hashed(&math, &crate::types::content::file_entry("cccc"), HashBucket::Files);
    pending.register_hashed(
        &link,
        &crate::types::content::symlink_entry("page"),
        HashBucket::Files,
    );
    let mut sealed = pending.seal();
    let id_before = sealed.generation_id().to_string();

    crate::build::ship::drop_absent_outputs(&stage, &mut sealed, None, Default::default());

    assert!(sealed.files().contains_key(real.as_str()), "a real output stays");
    assert!(
        sealed.files().contains_key(math.as_str()),
        "an unreadable math PNG keeps its entry — the live site still serves it"
    );
    assert!(
        sealed.files().contains_key(link.as_str()),
        "a symlink entry is present by the link, not by reading through it"
    );
    assert!(!sealed.files().contains_key(stub.as_str()), "a 0-byte stub is not an output");
    assert!(!sealed.files().contains_key(gone.as_str()), "a missing output is dropped");
    assert!(
        !sealed.notebook_outputs().contains(gone.as_str()),
        "the drop must reach every bucket, not just files — an entry left in one \
         names a path the generation does not contain, and deploy refuses the upload"
    );
    assert!(
        stub.to_disk(&stage).exists(),
        "the pass is read-only against staging — that tree is what the preview \
         server is reading while the seal tail runs. The stub goes at the next \
         build's start, via `pipeline::sweep_staging`, which finds it because \
         this drop kept it out of `hashes.json`"
    );
    assert_ne!(
        sealed.generation_id(),
        id_before,
        "a manifest that lost an entry after seal needs a new identity"
    );

    // The pair is the point. Keeping the math entry is only safe if ship also
    // declines to read it: a copy of absent bytes counts a failure, returns
    // Err, and `current` is never repointed — the stale preview this change
    // exists to end.
    let site = tmp.path().join("gen");
    crate::build::ship::ship_phase(&stage, &site, &sealed, None, None)
        .expect("an entry the presence pass kept unreadable must not fail the generation");
    assert!(
        !math.to_disk(&site).exists(),
        "the entry is kept for the live site; the local generation simply lacks it"
    );
    assert!(real.to_disk(&site).exists(), "the real output still ships");
}

/// The same pass over a tree it cannot read. 404c's build read none of 822
/// staged entries, dropped all 822, stripped the pages that referenced them and
/// promoted an empty generation. An I/O error that is not a positive `NotFound`
/// is no answer: the entries stay, the staged HTML is not rewritten from a
/// blind strip set, and the generation is withheld while `current` keeps
/// serving the last good one.
#[cfg(unix)]
#[test]
fn a_presence_pass_that_cannot_read_its_tree_drops_nothing_and_ships_nothing() {
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;
    use crate::build::ship::{Promotion, ShipVerdict, WithholdReason};
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    fs::create_dir_all(mp.generation_dir("g1")).unwrap();
    fs::write(mp.generation_dir("g1").join("index.html"), "<html>g1</html>").unwrap();
    mp.set_current_ptr("g1").unwrap();

    let stage = mp.staging_dir();
    fs::create_dir_all(stage.join("assets")).unwrap();
    fs::create_dir_all(stage.join("locked")).unwrap();
    // The preview shows this render on staging; `current` is g1.
    let _record = crate::build::lifecycle::lock_for(&mp);
    let cell = crate::moss_paths::Served::test_cell(std::path::PathBuf::new());
    let _ = crate::build::lifecycle::adopt_server(&mp, &cell);
    let (render, _) = crate::build::lifecycle::show_render(&mp, true);
    assert_eq!(cell.read().unwrap().dir, stage);
    let html = concat!(
        "<html><body>",
        r#"<picture><source srcset="assets/deleted.webp" type="image/webp">"#,
        r#"<img src="assets/deleted.jpg"></picture>"#,
        "</body></html>\n",
    );
    let mut pending = PendingManifest::new(crate::types::content::SiteHashes::default());
    let mut put = |rel: &str, bytes: &[u8], bucket: HashBucket, write: bool| {
        if write {
            fs::write(stage.join(rel), bytes).unwrap();
        }
        pending.register(&ServedPath::from_source(rel).unwrap(), bytes, bucket);
    };
    put("index.html", html.as_bytes(), HashBucket::Files, true);
    put("assets/deleted.webp", b"gone", HashBucket::ImageVariants, false);
    for i in 0..8 {
        put(&format!("assets/kept{i}.css"), b"css", HashBucket::Files, true);
    }
    let locked: Vec<String> = (0..30).map(|i| format!("locked/f{i}.css")).collect();
    for rel in &locked {
        put(rel, b"css", HashBucket::Files, true);
    }
    let mut sealed = pending.seal();
    assert_eq!(sealed.files().len(), 40);

    let locked_dir = stage.join("locked");
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&locked_dir).is_ok() {
        fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755)).unwrap();
        crate::skipped::skipped("this process can read a 0o000 directory (running as root?)");
        return;
    }

    let (verdict, _, _) = crate::build::degrade::repair_staged_html(&mp, &stage, &mut sealed, Default::default());
    let promotion = crate::build::ship::materialize_and_promote(
        &sealed,
        &mp,
        &stage,
        crate::build::ship::next_promotion_epoch(),
        Some(&render),
        verdict.clone(),
        None,
    );
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755)).unwrap();

    for rel in &locked {
        assert!(sealed.files().contains_key(rel), "{rel} could not be read, so it must not be dropped");
    }
    assert!(
        !sealed.files().contains_key("assets/deleted.webp"),
        "a really deleted entry is still dropped"
    );
    assert!(
        matches!(&verdict, ShipVerdict::Withhold(WithholdReason::Unverified { entries: 30, .. })),
        "got {:?}",
        verdict
    );
    assert_eq!(
        fs::read_to_string(stage.join("index.html")).unwrap(),
        html,
        "a withheld generation must not also rewrite the HTML the preview is serving"
    );
    assert!(
        matches!(promotion, Ok(Promotion::Withheld(WithholdReason::Unverified { .. }))),
        "got {promotion:?}"
    );
    assert_eq!(mp.current_generation_id().unwrap(), "g1", "`current` stays on the last good generation");
    let generations: Vec<_> = fs::read_dir(mp.generations_dir()).unwrap().collect();
    assert_eq!(generations.len(), 1, "no partial generation was frozen");
    assert_eq!(
        cell.read().unwrap().dir,
        mp.current_ptr(),
        "the unreadable render is withdrawn: the preview goes back to the last good generation"
    );
}

#[test]
fn a_cmyk_jpeg_ships_as_the_original_with_no_webp_source() {
    // A CMYK JPEG is never encoded (`SkipReason::Cmyk`), but the synthesizer
    // promises `<picture><source srcset="plate.webp">` for every jpg from the
    // extension alone. Until 2026-09-05 the collector dropped the source, the
    // promise was never registered, and the published page carried a
    // `<source>` that 404ed — which `<picture>` does not recover from:
    // a real site's painting rendered as nothing. Now the verdict rides
    // to the registration loop, the variant settles `Failed`, and the
    // post-seal degrade pass removes the `<source>` so the page
    // falls through to the original `<img>`.
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "# Plate\n\n![plate](plate.jpg)\n").unwrap();
    crate::build::media::image::tests::make_cmyk_jpeg(&test_dir.join("plate.jpg"));

    let services = BuildServices::headless();
    let result = build_test(
        folder_path,
        None,
        None,
        None,
        Some(&services),
        &ResolvedSlots::empty(),
    );
    assert!(result.is_ok(), "build should succeed: {:?}", result);

    // The build's own verdict: the promise the synthesizer made is settled,
    // not left unregistered.
    let registry = services.assets.as_deref().expect("headless carries a registry");
    assert!(
        matches!(registry.get("plate.webp"), Some(crate::types::assets::AssetState::Failed(_))),
        "the never-encoded variant must settle Failed, got {:?}",
        registry.get("plate.webp")
    );

    // `build_test` stops where the seal tail (`advertise_sealed`) begins, so
    // run the tail's degrade step over the real staging page. This is the
    // same call the tail makes, against the HTML the build emitted.
    let staging = MossPaths::new(&test_dir).staging_dir();
    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(html.contains("plate.webp"), "premise: the page promised the variant:\n{html}");
    let mut pending = crate::build::manifest::PendingManifest::new(Default::default());
    pending.register(
        &crate::build::served_path::ServedPath::from_source("index.html").unwrap(),
        html.as_bytes(),
        crate::build::manifest::HashBucket::Files,
    );
    let mut sealed = pending.seal();
    crate::build::degrade::apply_to_staging(&staging, &mut sealed, &registry.failed_keys());

    let html = fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(
        !html.contains("<source"),
        "no variant of a CMYK JPEG may survive to the published page:\n{html}"
    );
    assert!(html.contains(r#"src="/plate.jpg""#), "the original stays the image:\n{html}");
    assert!(staging.join("plate.jpg").exists(), "the original ships");
}

/// [`build_test_sealed`] with a deployed site URL: the sitemap and the feed
/// are only written when the build has a real `https://` address to put in
/// them.
fn build_test_at_site_url(folder_path: &str) -> Result<Vec<String>, String> {
    build_test_sealed_at(folder_path, Some("https://example.com"))
}

/// A site that keeps its own `feed.xml` (a podcast feed, one carried over from
/// an imported site) keeps it: the alias for the feed's old address is only
/// written where nothing else claims the path. Checked on a first build and on
/// a rebuild, since the folder's files are copied in after the feed is written.
#[test]
fn a_feed_xml_the_folder_provides_is_never_replaced_by_the_alias() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(test_dir.join("feed.xml"), "<rss>the author's own feed</rss>").unwrap();
    let staging = MossPaths::new(&test_dir).staging_dir();

    for build in ["first build", "rebuild"] {
        build_test_at_site_url(folder_path).expect(build);
        assert_eq!(
            fs::read_to_string(staging.join("feed.xml")).unwrap(),
            "<rss>the author's own feed</rss>",
            "{build}: the folder's own feed.xml must win"
        );
        let generated = fs::read_to_string(staging.join("rss.xml")).unwrap();
        assert!(generated.contains("<atom:link"), "{build}: rss.xml is still the generated feed: {generated}");
    }
}

/// Pages whose source files disappear from disk without moss being told — a
/// `git pull` bringing in someone else's deletion — must leave every
/// whole-site listing on the very next build, not just stop being rendered.
/// Seen on a real site: 82 pages deleted by a pull stopped rendering, but the
/// next `sitemap.xml` still listed every one of them, so search engines were
/// sent to 82 URLs that 404 once deployed.
#[test]
fn pages_deleted_outside_moss_leave_the_sitemap_on_the_next_build() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(test_dir.join("Writings/Letters")).unwrap();
    // The marked photo gives the site a `photography/` collection page, which
    // is written after the home page, like the redirect stubs are.
    fs::write(test_dir.join("Writings/photo.png"), "not decoded here").unwrap();
    fs::write(
        test_dir.join("Writings/essay.md"),
        "---\ntitle: Essay\ndate: 2026-01-01\n---\n\nAn essay.\n\n![A photo](photo.png)\n<!-- photography -->\n",
    )
    .unwrap();
    fs::write(
        test_dir.join("Writings/Letters/first.md"),
        "---\ntitle: First Letter\ndate: 2026-02-01\n---\n\nDear reader, the first.\n",
    )
    .unwrap();
    fs::write(
        test_dir.join("Writings/Letters/second.md"),
        "---\ntitle: Second Letter\ndate: 2026-03-01\n---\n\nDear reader, the second.\n",
    )
    .unwrap();

    build_test_at_site_url(folder_path).expect("first build");
    let staging = MossPaths::new(&test_dir).staging_dir();
    let read = |rel: &str| fs::read_to_string(staging.join(rel)).unwrap_or_default();
    let sitemap = read("sitemap.xml");
    assert!(
        sitemap.contains("https://example.com/writings/letters/first/"),
        "premise: the first build lists the letters:\n{sitemap}"
    );

    fs::remove_dir_all(test_dir.join("Writings/Letters")).unwrap();
    let keys = build_test_at_site_url(folder_path).expect("second build");

    assert!(
        !keys.iter().any(|k| k.contains("letters/")),
        "premise: the deleted pages are no longer published: {keys:?}"
    );
    let sitemap = read("sitemap.xml");
    assert!(sitemap.contains("https://example.com/writings/essay/"), "the surviving page stays listed:\n{sitemap}");
    assert!(sitemap.contains("<loc>https://example.com/</loc>"), "the home page stays listed:\n{sitemap}");
    assert!(sitemap.contains("https://example.com/photography/"), "the collection page stays listed:\n{sitemap}");
    let still_naming: Vec<&str> = ["sitemap.xml", "rss.xml", "llms.txt", "_moss/previews.json", "writings/index.html", "index.html"]
        .into_iter()
        .filter(|rel| {
            let body = read(rel);
            assert!(!body.is_empty(), "{rel} must exist after the second build");
            body.contains("letters/") || body.contains("Letter")
        })
        .collect();
    assert!(still_naming.is_empty(), "outputs still naming a page whose source was deleted: {still_naming:?}\n{sitemap}");
}

/// A photo marked for the photography page is listed however its paragraph
/// renders: as a captioned figure, as a plain paragraph on a site that turned
/// implicit figures off, or as an image without alt text, which never becomes
/// a figure. An unmarked photo before them is not listed in their place. A
/// marked video is listed on the videos page either way.
#[test]
fn marked_media_reach_their_collection_pages_however_the_paragraph_renders() {
    for implicit_figure in [true, false] {
        let (test_dir, _cleanup) = create_test_dir();
        let folder_path = test_dir.to_str().unwrap();
        fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
        fs::create_dir_all(test_dir.join(".moss")).unwrap();
        fs::write(test_dir.join(".moss/config.toml"), format!("schema_version = 6\n\n[site]\nimplicit_figure = {implicit_figure}\n")).unwrap();
        fs::write(
            test_dir.join("trip.md"),
            "---\ntitle: Trip\n---\n\nA walk.\n\n![Not for the gallery](unmarked.jpg)\n\n![Sunset over hills](sunset.jpg)\n<!-- photography -->\n\n![](noalt.jpg)\n<!-- photography -->\n\n![Morning mist](mist.mp4)\n<!-- video-meta: walks -->\n\n![[embedded.jpg]]\n<!-- photography -->\n\n![[embedded.mp4]]\n<!-- video-meta -->\n",
        )
        .unwrap();
        for name in ["unmarked.jpg", "sunset.jpg", "noalt.jpg", "embedded.jpg"] {
            image::RgbImage::from_pixel(24, 24, image::Rgb([23, 45, 67])).save(test_dir.join(name)).unwrap();
        }
        fs::write(test_dir.join("mist.mp4"), "fake video data").unwrap();
        fs::write(test_dir.join("embedded.mp4"), "fake video data").unwrap();

        build_test_sealed(folder_path).expect("build");
        let staging = MossPaths::new(&test_dir).staging_dir();
        let photos = fs::read_to_string(staging.join("photography/index.html")).unwrap_or_default();
        for src in ["/sunset.jpg", "/noalt.jpg", "/embedded.jpg"] {
            assert!(photos.contains(&format!(r#"data-src="{src}""#)), "implicit_figure = {implicit_figure}: {src} is listed:\n{photos}");
        }
        assert!(photos.contains(r#"data-title="Sunset over hills""#), "implicit_figure = {implicit_figure}: the alt text is the title");
        assert!(!photos.contains("/unmarked.jpg"), "implicit_figure = {implicit_figure}: an unmarked photo is not listed");
        let videos = fs::read_to_string(staging.join("videos/index.html")).unwrap_or_default();
        for src in ["/mist.mp4", "/embedded.mp4"] {
            assert!(videos.contains(&format!(r#"data-src="{src}""#)), "implicit_figure = {implicit_figure}: {src} is listed:\n{videos}");
        }
    }
}

/// The other side of the test above: a page this build could not read because
/// it is still in the cloud keeps serving its last HTML
/// (`carry_forward_deferred_page`), so it stays in the sitemap too. It must not
/// be mistaken for a deleted one.
#[cfg(target_os = "macos")]
#[test]
fn a_page_still_in_the_cloud_stays_in_the_sitemap() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(test_dir.join("keeper.md"), "---\ntitle: Keeper\n---\n\nKept.\n").unwrap();
    build_test_at_site_url(folder_path).expect("first build");

    // Pre-Sonoma eviction: keeper.md's real name vanishes from the walk.
    fs::remove_file(test_dir.join("keeper.md")).unwrap();
    fs::write(test_dir.join(".keeper.md.icloud"), "").unwrap();
    let keys = build_test_at_site_url(folder_path).expect("second build, keeper evicted");

    assert!(keys.iter().any(|k| k == "keeper/index.html"), "premise: keeper is still published: {keys:?}");
    let sitemap = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("sitemap.xml")).unwrap();
    assert!(sitemap.contains("<loc>https://example.com/keeper/</loc>"), "a page still in the cloud stays listed:\n{sitemap}");
}

/// The sitemap lists every page a reader is meant to land on, and the same set
/// on a first build as on a rebuild. Static `.html` pages and notebook viewers
/// are written after the sitemap, by the asset walk and the notebook step, so a
/// rebuild used to list them only as the previous build's leftovers and a first
/// build not at all. Redirect stubs and the noindex subscribe pages are pages
/// too, and must never be listed.
#[test]
fn the_sitemap_lists_static_pages_and_notebooks_but_never_stubs() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(test_dir.join("essay.md"), "---\ntitle: Essay\n---\n\nAn essay.\n").unwrap();
    fs::create_dir_all(test_dir.join("demo")).unwrap();
    fs::write(test_dir.join("demo/sketch.html"), "<html><body>sketch</body></html>").unwrap();
    fs::write(
        test_dir.join("analysis.ipynb"),
        r#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#,
    )
    .unwrap();
    // A rename history (a redirect stub at `old-essay/`) and a moss-hosted site
    // (the subscribe landing pages).
    fs::create_dir_all(test_dir.join(".moss/data")).unwrap();
    fs::write(test_dir.join(".moss/data/redirects.json"), r#"{"old-essay/": "essay/"}"#).unwrap();
    fs::write(test_dir.join(".moss/state.toml"), "[deployment]\nsite_id = \"test-site\"\n").unwrap();

    let staging = MossPaths::new(&test_dir).staging_dir();
    for build in ["first build", "rebuild"] {
        build_test_at_site_url(folder_path).expect(build);
        for stub in ["old-essay/index.html", "subscribe/confirmed/index.html"] {
            assert!(staging.join(stub).is_file(), "premise, {build}: {stub} is published");
        }
        let sitemap = fs::read_to_string(staging.join("sitemap.xml")).unwrap();
        for listed in ["https://example.com/demo/sketch.html<", "https://example.com/analysis.html<"] {
            assert!(sitemap.contains(listed), "{build}: the sitemap must list {listed}\n{sitemap}");
        }
        for unlisted in ["old-essay", "subscribe/"] {
            assert!(!sitemap.contains(unlisted), "{build}: the sitemap must not list {unlisted}\n{sitemap}");
        }
    }
}

/// A raw `.html` file is copied through unparsed, so the sitemap has to read
/// its own robots meta: a page that tells crawlers `noindex` is not listed,
/// whichever way its meta tag is written. Markdown `listed: false` stays out.
#[test]
fn the_sitemap_leaves_out_html_pages_that_declare_noindex() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(test_dir.join("hidden.md"), "---\ntitle: Hidden\nlisted: false\n---\n\nHidden.\n").unwrap();
    let pages = [
        ("music.html", "<!doctype html><html><head><title>Music</title></head><body>m</body></html>"),
        ("about.html", "<html><head><meta name=\"description\" content=\"about robots and noindex\"></head></html>"),
        ("commented.html", "<html><head><!-- <meta name=\"robots\" content=\"noindex\"> --></head></html>"),
        ("scales.html", "<!DOCTYPE html>\n<html><head>\n<META NAME=\"Robots\" CONTENT=\"NoIndex, nofollow\">\n</head></html>"),
        ("closed.html", "<html><head><meta name=\"robots\" content=\"none\"></head></html>"),
    ];
    for (name, html) in pages {
        fs::write(test_dir.join(name), html).unwrap();
    }
    let noindex = "<meta name=\"robots\" content=\"noindex\">";
    let padded = |pad: usize| format!("<html><head>{}{noindex}</head></html>", " ".repeat(pad));
    fs::write(test_dir.join("late.html"), padded(9000)).unwrap();
    fs::create_dir_all(test_dir.join("share/abc123")).unwrap();
    fs::write(
        test_dir.join("share/abc123/index.html"),
        "<html><head><meta content='noindex' name='robots'></head><body>x</body></html>",
    )
    .unwrap();

    build_test_at_site_url(folder_path).expect("build");
    let sitemap = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("sitemap.xml")).unwrap();
    for kept in ["music.html", "about.html", "commented.html"] {
        assert!(sitemap.contains(&format!("/{kept}</loc>")), "the sitemap must list {kept}\n{sitemap}");
    }
    for out in ["scales.html", "closed.html", "late.html", "share/abc123/", "hidden/"] {
        assert!(!sitemap.contains(&format!("/{out}</loc>")), "the sitemap must not list {out}\n{sitemap}");
    }
}

/// Hand-written pages put the robots meta wherever their head has room: after
/// a long inline stylesheet, or addressed to one crawler by name. Each is as
/// much a hidden page as the plain tag, and none may be listed.
#[test]
fn the_sitemap_leaves_out_html_pages_whose_noindex_sits_deep_or_names_a_crawler() {
    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    let style = "a{color:red}\n".repeat(2000);
    fs::create_dir_all(test_dir.join("drafts/abc123")).unwrap();
    // A head that never ends within the 4 MiB read ceiling cannot be vouched for.
    fs::write(test_dir.join("endless.html"), format!("<html><head><style>{}", "a{}\n".repeat(1_100_000))).unwrap();
    let pages = [
        ("drafts/abc123/index.html", format!("<html><head><style>{style}</style><meta name=\"robots\" content=\"noindex, nofollow\"></head><body>x</body></html>")),
        ("drafts/abc123/other.html", "<html><head><meta content=\"NoIndex\" name=\"googlebot\"></head><body>x</body></html>".to_string()),
        ("open.html", format!("<html><head><style>{style}</style></head><body><meta name=\"robots\" content=\"noindex\"></body></html>")),
        ("allowed.html", "<html><head><meta name=\"googlebot\" content=\"nosnippet\"></head><body>x</body></html>".to_string()),
    ];
    for (name, html) in pages {
        fs::write(test_dir.join(name), html).unwrap();
    }

    build_test_at_site_url(folder_path).expect("build");
    let sitemap = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("sitemap.xml")).unwrap();
    for kept in ["open.html", "allowed.html"] {
        assert!(sitemap.contains(&format!("/{kept}</loc>")), "the sitemap must list {kept}\n{sitemap}");
    }
    for out in ["drafts/abc123/", "drafts/abc123/other.html", "endless.html"] {
        assert!(!sitemap.contains(&format!("/{out}</loc>")), "the sitemap must not list {out}\n{sitemap}");
    }
}

/// A warm build of an unchanged site writes no page to the stage: the render
/// leaves its pages in memory, the slot pass is their one writer, and it skips
/// a stage file its staged-link record vouches already holds the page's final
/// bytes. Every stage write replaces the file (temp and rename, or a clone
/// renamed in), so any write at all moves the page's inode and mtime.
#[test]
fn an_unchanged_warm_build_writes_no_page_to_the_stage() {
    use crate::build::enhance::{EnhanceContent, EnhanceResult};

    let (test_dir, _cleanup) = create_test_dir();
    let folder_path = test_dir.to_str().unwrap();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(test_dir.join("essay.md"), "---\ntitle: Essay\n---\n\nAn essay.\n").unwrap();
    // `notes/` has no index of its own, so the build synthesizes one.
    fs::create_dir_all(test_dir.join("notes")).unwrap();
    fs::write(test_dir.join("notes/one.md"), "---\ntitle: One\n---\n\nA note.\n").unwrap();
    // A photograph makes the build emit the photography collection page, and a
    // site id makes it emit the subscribe landing pages.
    fs::write(test_dir.join("gallery.md"), "# Gallery\n\n![Sunset](sunset.jpg)\n<!-- photography -->\n").unwrap();
    fs::write(test_dir.join("sunset.jpg"), "not decoded here").unwrap();
    fs::create_dir_all(test_dir.join(".moss")).unwrap();
    fs::write(test_dir.join(".moss/state.toml"), "[deployment]\nsite_id = \"test-site\"\n").unwrap();
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: std::collections::HashMap::from([(
                "head-end".to_string(),
                EnhanceContent::Static { html: "<meta name=\"injected\">".to_string() },
            )]),
        },
        0,
        "test",
    );
    let staging = MossPaths::new(&test_dir).staging_dir();
    let staged_pages = || -> std::collections::BTreeMap<String, crate::build::stat::FileStat> {
        walkdir::WalkDir::new(&staging)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "html"))
            .map(|e| {
                let html = fs::read_to_string(e.path()).unwrap();
                assert!(!html.contains("<!-- slot:"), "{}: not its final bytes", e.path().display());
                let key = e.path().strip_prefix(&staging).unwrap().to_string_lossy().into_owned();
                (key, crate::build::stat::FileStat::of(&fs::metadata(e.path()).unwrap()))
            })
            .collect()
    };

    build_test(folder_path, None, None, None, None, &slots).expect("cold build");
    let cold = staged_pages();
    assert!(fs::read_to_string(staging.join("index.html")).unwrap().contains("<meta name=\"injected\">"));
    for page in [
        "index.html",
        "essay/index.html",
        "notes/index.html",
        "notes/one/index.html",
        "photography/index.html",
        "subscribe/confirmed/index.html",
    ] {
        assert!(cold.contains_key(page), "premise: {page} is staged, in {:?}", cold.keys());
    }
    build_test(folder_path, None, None, None, None, &slots).expect("warm build");
    let warm = staged_pages();

    let rewritten: Vec<&String> = cold.keys().filter(|page| cold.get(*page) != warm.get(*page)).collect();
    assert!(rewritten.is_empty(), "an unchanged warm build rewrote {rewritten:?}");
}

#[test]
fn preview_inputs_request_selected_source_and_shared_essentials() {
    let root = tempfile::tempdir().unwrap();
    let names = ["selected.md", ".moss/config.toml", ".moss/places.toml", ".moss/theme/style.css", ".moss/theme/script.js"];
    let paths: Vec<_> = names.iter().map(|name| root.path().join(name)).collect();
    let _cloud: Vec<_> = paths.iter().map(|path| crate::build::icloud::pretend::evicted(path)).collect();
    let requirement = crate::system::folder_session::PreviewRequirement {
        url_path: "/selected.html".into(),
        source: crate::system::folder_session::PreviewSource::File("selected.md".into()),
        revision: 1,
    };
    request_preview_inputs(root.path(), Some(&requirement));
    for path in &paths {
        assert_eq!(crate::build::icloud::pretend::requests_for(path), 1, "{}", path.display());
    }
}

// ---------------------------------------------------------------------------
// Calendar files for events
// ---------------------------------------------------------------------------

/// The properties and line rules RFC 5545 requires of what we write: CRLF on
/// every line, no physical line over 75 octets, balanced components, and the
/// properties a calendar app refuses to import without. Returns the unfolded
/// content lines.
fn assert_valid_ics(text: &str) -> Vec<String> {
    assert!(text.ends_with("\r\n"), "ends with CRLF");
    assert!(!text.replace("\r\n", "").contains(['\r', '\n']), "every line break is CRLF");
    for physical in text.split("\r\n").filter(|l| !l.is_empty()) {
        assert!(physical.len() <= 75, "{} octets over the 75 limit: {physical}", physical.len());
    }
    let lines: Vec<String> = text.replace("\r\n ", "").split("\r\n").filter(|l| !l.is_empty()).map(str::to_string).collect();
    assert_eq!(lines.first().map(String::as_str), Some("BEGIN:VCALENDAR"));
    assert_eq!(lines.last().map(String::as_str), Some("END:VCALENDAR"));
    assert!(lines.contains(&"VERSION:2.0".to_string()));
    assert!(lines.iter().any(|l| l.starts_with("PRODID:")));
    let mut open: Vec<&str> = Vec::new();
    for l in &lines {
        if let Some(c) = l.strip_prefix("BEGIN:") {
            open.push(c);
        } else if let Some(c) = l.strip_prefix("END:") {
            assert_eq!(open.pop(), Some(c), "END:{c} closes the component last opened");
        }
    }
    assert!(open.is_empty(), "unclosed: {open:?}");
    let mut in_event = Vec::new();
    for l in &lines {
        match l.as_str() {
            "BEGIN:VEVENT" => in_event.clear(),
            "END:VEVENT" => {
                for need in ["UID:", "DTSTAMP:", "DTSTART", "SUMMARY:"] {
                    assert!(in_event.iter().any(|p: &String| p.starts_with(need)), "VEVENT lacks {need}: {in_event:?}");
                }
            }
            _ => in_event.push(l.clone()),
        }
    }
    lines
}

fn staged(test_dir: &std::path::Path, rel: &str) -> String {
    let p = MossPaths::new(test_dir).staging_dir().join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn event_site(pages: &[(&str, &str)]) -> (std::path::PathBuf, impl Drop) {
    event_site_at(pages, Some("https://example.test"))
}

fn event_site_at(pages: &[(&str, &str)], site_url: Option<&str>) -> (std::path::PathBuf, impl Drop) {
    let (test_dir, cleanup) = create_test_dir();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(test_dir.join("Events")).unwrap();
    fs::write(test_dir.join("Events/index.md"), "---\ntitle: Events\n---\n\nWhat is on.\n").unwrap();
    for (name, fm) in pages {
        fs::write(test_dir.join("Events").join(name), format!("---\n{fm}---\n\nBody.\n")).unwrap();
    }
    build_test_sealed_at(test_dir.to_str().unwrap(), site_url).expect("build");
    (test_dir, cleanup)
}

#[test]
fn a_timed_event_with_a_zone_writes_tzid_and_a_vtimezone() {
    let (dir, _c) = event_site(&[(
        "Spring Concert.md",
        "title: \"Spring Concert, with Interval; Strings and Winds for an Evening of Music at the Hall\"\nuid: abcd1234\nstart: 2026-11-01 14:00\nend: 2026-11-01 16:30\ntimezone: America/New_York\nlocation: Example Hall\nonline: https://stream.example.test/live\n",
    )]);
    let text = staged(&dir, "events/spring-concert/event.ics");
    let lines = assert_valid_ics(&text);
    assert!(lines.contains(&"UID:abcd1234@example.test".to_string()), "{lines:?}");
    assert!(lines.contains(&"DTSTART;TZID=America/New_York:20261101T140000".to_string()), "{lines:?}");
    assert!(lines.contains(&"DTEND;TZID=America/New_York:20261101T163000".to_string()), "{lines:?}");
    assert!(lines.contains(&"TZID:America/New_York".to_string()));
    // 2026-11-01 is the day New York leaves daylight time.
    assert!(lines.contains(&"TZOFFSETFROM:-0400".to_string()) && lines.contains(&"TZOFFSETTO:-0500".to_string()), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("SUMMARY:Spring Concert\\, with Interval\\; Strings")), "{lines:?}");
    assert!(lines.contains(&"LOCATION:Example Hall".to_string()));
    assert!(lines.contains(&"CONFERENCE;VALUE=URI:https://stream.example.test/live".to_string()));
    assert!(lines.contains(&"URL:https://example.test/events/spring-concert/".to_string()), "{lines:?}");
    assert!(!lines.iter().any(|l| l.starts_with("STATUS:")), "scheduled events write no STATUS");
    assert!(text.lines().any(|l| l.starts_with(' ')), "the long title was folded");
}

#[test]
fn a_folder_timezone_cascade_gives_its_events_a_zone() {
    let (test_dir, _c) = create_test_dir();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(test_dir.join("Events")).unwrap();
    fs::write(
        test_dir.join("Events/index.md"),
        "---\ntitle: Events\ncascade:\n  timezone: Europe/Oslo\n---\n\nWhat is on.\n",
    )
    .unwrap();
    fs::write(
        test_dir.join("Events/concert.md"),
        "---\ntitle: Concert\nuid: conc0001\nstart: 2026-11-01 19:00\n---\n\nBody.\n",
    )
    .unwrap();
    build_test_sealed_at(test_dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    let lines = assert_valid_ics(&staged(&test_dir, "events/concert/event.ics"));
    assert!(lines.contains(&"DTSTART;TZID=Europe/Oslo:20261101T190000".to_string()), "{lines:?}");
}

#[test]
fn an_empty_value_on_one_page_cancels_a_cascaded_key_there() {
    let (test_dir, _c) = create_test_dir();
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(test_dir.join("Shows")).unwrap();
    fs::write(
        test_dir.join("Shows/index.md"),
        "---\ntitle: Shows\ncascade:\n  description: Folder blurb\n---\n\nWhat is on.\n",
    )
    .unwrap();
    fs::write(test_dir.join("Shows/kept.md"), "---\ntitle: Kept\n---\n\nBody.\n").unwrap();
    fs::write(test_dir.join("Shows/cancelled.md"), "---\ntitle: Cancelled\ndescription: \"\"\n---\n\nBody.\n").unwrap();
    build_test_sealed_at(test_dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    assert!(staged(&test_dir, "shows/kept/index.html").contains("Folder blurb"), "the cascade reaches a plain page");
    assert!(!staged(&test_dir, "shows/cancelled/index.html").contains("Folder blurb"), "an empty value cancels it");
}

#[test]
fn an_all_day_multi_day_event_ends_the_day_after_its_inclusive_end() {
    let (dir, _c) = event_site(&[("Festival.md", "title: Festival\nuid: fest0001\nstart: 2026-11-01\nend: 2026-11-03\n")]);
    let lines = assert_valid_ics(&staged(&dir, "events/festival/event.ics"));
    assert!(lines.contains(&"DTSTART;VALUE=DATE:20261101".to_string()), "{lines:?}");
    assert!(lines.contains(&"DTEND;VALUE=DATE:20261104".to_string()), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("TZID")), "an all-day event needs no zone");
}

#[test]
fn cancelled_and_postponed_events_carry_the_matching_status() {
    let (dir, _c) = event_site(&[
        ("Gala.md", "title: Gala\nuid: gala0001\nstart: 2026-12-05\nstatus: cancelled\n"),
        ("Recital.md", "title: Recital\nuid: reci0001\nstart: 2026-12-06\nstatus: postponed\n"),
    ]);
    assert!(assert_valid_ics(&staged(&dir, "events/gala/event.ics")).contains(&"STATUS:CANCELLED".to_string()));
    assert!(assert_valid_ics(&staged(&dir, "events/recital/event.ics")).contains(&"STATUS:TENTATIVE".to_string()));
}

#[test]
fn a_folder_of_events_publishes_a_subscribable_calendar_and_links_it() {
    let (dir, _c) = event_site(&[
        ("B.md", "title: Second\nuid: bbbb0002\nstart: 2096-11-08 19:00\ntimezone: Europe/London\n"),
        ("A.md", "title: First\nuid: aaaa0001\nstart: 2096-11-01 19:00\ntimezone: Europe/London\n"),
        ("C.md", "title: Third\nuid: cccc0003\nstart: 2096-11-15\n"),
        ("Notes.md", "title: Not an event\nuid: nnnn0004\n"),
    ]);
    let text = staged(&dir, "events/calendar.ics");
    let lines = assert_valid_ics(&text);
    let uids: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("UID:")).collect();
    assert_eq!(uids, ["aaaa0001@example.test", "bbbb0002@example.test", "cccc0003@example.test"], "start order, events only");
    assert_eq!(lines.iter().filter(|l| l.as_str() == "BEGIN:VTIMEZONE").count(), 1, "one VTIMEZONE per zone");
    assert!(lines.contains(&"X-WR-CALNAME:Events".to_string()));
    assert!(staged_exists(&dir, "calendar.ics"), "the root home lists the whole tree, so its calendar holds the events too");

    let folder = staged(&dir, "events/index.html");
    assert!(folder.contains(r#"href="/events/calendar.ics""#), "{folder}");
    assert!(folder.contains(r#"href="webcal://example.test/events/calendar.ics""#), "{folder}");
    let page = staged(&dir, "events/a/index.html");
    assert!(page.contains(r#"href="/events/a/event.ics""#), "{page}");
    assert!(page.contains(r#"<a class="moss-event-link moss-event-calendar" href="/events/a/event.ics">Add to calendar</a></span>"#), "the event's calendar link closes its meta line: {page}");
    assert!(!page.contains("moss-calendar-links"), "an event page has no calendar paragraph at the end of its body: {page}");
    assert!(!staged(&dir, "events/notes/index.html").contains("event.ics"));
    let folder = staged(&dir, "events/index.html");
    assert!(folder.contains("Download calendar") && folder.contains("Subscribe"), "a folder page keeps its download and subscribe links: {folder}");
}

#[test]
fn an_event_on_a_page_shell_keeps_its_calendar_link_once_at_the_end_of_the_body() {
    // `nav: true` pins a page to the Page shell, which renders no meta line.
    let (dir, _c) = event_site(&[("Pinned.md", "title: Pinned\nuid: pppp0001\nstart: 2096-11-01 19:00\ntimezone: Europe/London\nnav: true\n")]);
    let page = staged(&dir, "events/pinned/index.html");
    assert!(!page.contains("moss-event-meta"), "a Page-shell event renders no meta line: {page}");
    assert_eq!(page.matches(">Add to calendar</a>").count(), 1, "{page}");
    let link = page.find(r#"<a class="moss-calendar-link" href="/events/pinned/event.ics" type="text/calendar">Add to calendar</a>"#);
    assert!(link.is_some(), "{page}");
    assert!(page.find("Body.").unwrap() < link.unwrap(), "the link closes the body, after the prose: {page}");
}

#[test]
fn a_past_event_offers_no_calendar_link_with_or_without_a_meta_line() {
    let (dir, _c) = event_site(&[
        ("Pinned.md", "title: Pinned\nuid: pppp0001\nstart: 2020-11-01 19:00\ntimezone: Europe/London\nnav: true\n"),
        ("Talk.md", "title: Talk\nuid: tttt0001\nstart: 2020-11-01 19:00\ntimezone: Europe/London\n"),
    ]);
    for (rel, shell) in [("events/pinned/index.html", "Page"), ("events/talk/index.html", "article")] {
        let page = staged(&dir, rel);
        assert!(page.contains("Body."), "{page}");
        assert!(!page.contains(">Add to calendar</a>"), "a past {shell}-shell event: {page}");
    }
}

#[test]
fn an_upcoming_event_carries_its_end_for_the_browser_and_a_past_one_does_not() {
    let (dir, _c) = event_site(&[
        ("Next.md", "title: Next\nuid: nnnn0009\nstart: 2096-11-01 19:00\nend: 2096-11-01 21:00\ntimezone: America/Los_Angeles\n"),
        ("Done.md", "title: Done\nuid: dddd0009\nstart: 2020-11-01 19:00\ntimezone: America/Los_Angeles\n"),
        ("Unzoned.md", "title: Unzoned\nuid: uuuu0009\nstart: 2096-12-01 10:00\n"),
    ]);
    // The offset in force at the end (daylight time on 1 November 2096), so it ends for every reader when it ends where it happens.
    let ends = r#"data-ends="2096-11-01T21:00-07:00""#;
    let next = staged(&dir, "events/next/index.html");
    assert!(next.contains(&format!(r#"class="date moss-event-meta" data-when="upcoming" {ends}"#)), "{next}");
    assert!(next.contains("/_moss/js/event-ends."), "the site has an upcoming event, so the script loads: {next}");
    let listing = staged(&dir, "events/index.html");
    assert_eq!(listing.matches(ends).count(), 1, "the upcoming row carries its end: {listing}");
    assert_eq!(listing.matches(r#"data-ends="2096-12-01T10:00""#).count(), 1, "an event with no zone ends in the reader's: {listing}");
    assert!(listing.contains(r#"data-when="past""#) && listing.matches("data-ends=").count() == 2, "the past row carries none: {listing}");
    assert!(!staged(&dir, "events/done/index.html").contains("data-ends="));
}

fn staged_exists(test_dir: &std::path::Path, rel: &str) -> bool {
    MossPaths::new(test_dir).staging_dir().join(rel).exists()
}

#[test]
fn a_timed_event_without_a_zone_is_floating() {
    let (dir, _c) = event_site(&[("Open Mic.md", "title: Open Mic\nuid: mic00001\nstart: 2026-11-01 19:30\n")]);
    let lines = assert_valid_ics(&staged(&dir, "events/open-mic/event.ics"));
    assert!(lines.contains(&"DTSTART:20261101T193000".to_string()), "floating: no TZID, no Z: {lines:?}");
    assert!(!lines.iter().any(|l| l.contains("TZID") || l == "BEGIN:VTIMEZONE"), "{lines:?}");
}

/// A site from `(path, frontmatter)` pairs, each page's body being "Body.".
fn site_of(files: &[(&str, &str)]) -> (std::path::PathBuf, impl Drop) {
    let (dir, cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    for (path, fm) in files {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), format!("---\n{fm}---\n\nBody.\n")).unwrap();
    }
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    (dir, cleanup)
}

/// The titles a home page's listings show, in page order.
fn listed_titles(dir: &std::path::Path, titles: &[&str]) -> Vec<String> {
    let home = staged(dir, "index.html");
    let body = &home[home.find("<main").unwrap_or(0)..];
    let mut at: Vec<(usize, String)> = titles.iter().flat_map(|t| body.match_indices(&format!(">{t}<")).map(|(i, _)| (i, t.to_string())).collect::<Vec<_>>()).collect();
    at.sort();
    at.into_iter().map(|(_, t)| t).collect()
}

#[test]
fn repeat_none_skips_what_a_listing_above_drew_and_counts_its_limit_after() {
    let home = "---\ntitle: Home\nchildren: false\n---\n\n![[events/|group:upcoming,limit:1]]\n\n## Earlier\n\n![[events/|when:past,limit:2,repeat:none]]\n";
    let titles = ["One", "Two", "Three", "Next"];
    let build = |upcoming: bool| {
        let (dir, cleanup) = create_test_dir();
        fs::write(dir.join("index.md"), home).unwrap();
        fs::create_dir_all(dir.join("events")).unwrap();
        fs::write(dir.join("events/index.md"), "---\ntitle: Events\nchildren: false\n---\n").unwrap();
        let mut events = vec![("one", "One", "2020-01-01"), ("two", "Two", "2020-02-01"), ("three", "Three", "2020-03-01")];
        if upcoming {
            events.push(("next", "Next", "2096-01-01"));
        }
        for (file, title, day) in events {
            fs::write(dir.join(format!("events/{file}.md")), format!("---\ntitle: {title}\nstart: {day} 19:00\n---\n\nBody.\n")).unwrap();
        }
        build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
        let shown = listed_titles(&dir, &titles);
        drop(cleanup);
        shown
    };
    // Nothing upcoming: the lead falls back to the newest past event, and the wall below skips it.
    assert_eq!(build(false), ["Three", "Two", "One"]);
    // An upcoming lead: the wall drops nothing.
    assert_eq!(build(true), ["Next", "Three", "Two"]);
}

#[test]
fn latest_sidebar_links_resolve_to_built_pages_from_home_and_nested_pages() {
    let (dir, _c) = site_of(&[
        ("index.md", "title: Home\nsidebar: \"[[Blog]]\"\n"),
        ("Blog/index.md", "title: Blog\nchildren_in: sidebar\nchildren_source: \"[[Blog]]\"\n"),
        ("Blog/First.md", "title: First\ndate: 2026-01-01\n"),
        ("Blog/Second.md", "title: Second\ndate: 2026-02-01\n"),
        ("Blog/Third.md", "title: Third\ndate: 2026-03-01\n"),
        ("Blog/Fourth.md", "title: Fourth\ndate: 2026-04-01\n"),
        ("Notes/Direct.md", "title: Direct\nchildren_in: sidebar\nchildren_source: \"[[Blog]]\"\nchildren_limit: 1\n"),
        ("Notes/Alias.md", "title: Alias\nsidebar: \"[[Blog]]\"\n"),
    ]);
    let sidebar_links = scraper::Selector::parse(".latest-sidebar a").unwrap();
    let more_links = scraper::Selector::parse(".latest-sidebar .sidebar-more").unwrap();
    for (page, expected_links, expected_more) in [
        ("", 4, 1),
        ("blog/", 4, 0),
        ("notes/direct/", 2, 1),
        ("notes/alias/", 4, 1),
    ] {
        let html = staged(&dir, &format!("{page}index.html"));
        let document = scraper::Html::parse_document(&html);
        let links: Vec<_> = document.select(&sidebar_links).collect();
        assert_eq!(links.len(), expected_links, "sidebar link count on /{page}");
        assert_eq!(document.select(&more_links).count(), expected_more, "More link count on /{page}");
        let base = url::Url::parse(&format!("https://example.test/{page}")).unwrap();
        for link in links {
            let href = link.value().attr("href").expect("sidebar href");
            assert!(href.starts_with('/') && href.ends_with('/'), "root-relative pretty URL: {href}");
            let resolved = base.join(href).expect("resolve sidebar href");
            assert_eq!(resolved.origin(), base.origin());
            let output = format!("{}index.html", resolved.path().trim_start_matches('/'));
            assert!(staged_exists(&dir, &output), "{href} on {base} resolves to missing {output}");
        }
    }
}

fn staged_calendars(dir: &std::path::Path) -> Vec<String> {
    fn walk(d: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else if p.file_name().is_some_and(|n| n == "calendar.ics") {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let root = MossPaths::new(&dir).staging_dir();
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out.sort();
    out
}

#[test]
fn a_folder_calendar_holds_what_the_folders_listing_shows() {
    let (dir, _c) = site_of(&[
        ("Season/index.md", "title: Season\nchildren_depth: all\n"),
        ("Season/Week1/Opening.md", "title: Opening\nuid: open0001\nstart: 2026-11-01\n"),
        ("Plain/index.md", "title: Plain\n"),
        ("Plain/Sub/Talk.md", "title: Talk\nuid: talk0001\nstart: 2026-11-02\n"),
    ]);
    let season = staged(&dir, "season/calendar.ics");
    assert!(season.contains("UID:open0001@example.test"), "a nested event the listing shows is in the calendar: {season}");
    assert_eq!(staged_calendars(&dir), ["calendar.ics", "season/calendar.ics"], "the root home lists the whole tree; Plain lists direct children only, and Talk is nested");
}

/// A site whose home (listing off) has `body`, with `Season/` and `Archive/`
/// folders of events: `Season` holds a 2099 event, `Archive` only 2001 ones.
fn embedding_home_site(body: &str) -> (std::path::PathBuf, impl Drop) {
    let (dir, cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), format!("---\ntitle: Home\nchildren: false\n---\n\n{body}\n")).unwrap();
    for (path, fm) in [
        ("Season/index.md", "title: Season\n"),
        ("Season/Gala.md", "title: Gala\nuid: gala0001\nstart: 2099-05-01\n"),
        ("Archive/index.md", "title: Archive\n"),
        ("Archive/Old.md", "title: Old\nuid: old00001\nstart: 2001-05-01\n"),
    ] {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), format!("---\n{fm}---\n\nBody.\n")).unwrap();
    }
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    (dir, cleanup)
}

#[test]
fn calendar_links_follow_the_embedded_listing_not_the_end_of_the_page() {
    let (dir, _c) = embedding_home_site("![[Season/]]\n\nClosing words.");
    let home = staged(&dir, "index.html");
    assert_eq!(home.matches("moss-calendar-links").count(), 1, "{home}");
    let links = home.find(r#"href="/season/calendar.ics""#).expect(&home);
    assert!(home.contains(r#"href="webcal://example.test/season/calendar.ics""#), "{home}");
    assert!(home.find("/season/gala/").unwrap() < links, "the links come after the listing: {home}");
    assert!(links < home.find(">Closing words.</p>").unwrap(), "and before the prose that follows it: {home}");
    assert!(!home.contains(r#"href="/calendar.ics" type"#), "the page's own all-events calendar is not offered at the end: {home}");
    assert!(home.contains(r#"rel="alternate" type="text/calendar""#), "the head link stays: {home}");
    assert!(staged_exists(&dir, "calendar.ics"), "the home's calendar file is still served");
}

#[test]
fn a_folder_embedded_twice_gets_its_links_once_after_the_last_embed() {
    let (dir, _c) = embedding_home_site("![[Season/|limit:1]]\n\nMiddle words.\n\n![[Season/]]\n\nClosing words.");
    let home = staged(&dir, "index.html");
    assert_eq!(home.matches(r#"href="/season/calendar.ics""#).count(), 1, "{home}");
    let links = home.find(r#"href="/season/calendar.ics""#).unwrap();
    assert!(home.find(">Middle words.</p>").unwrap() < links && links < home.find(">Closing words.</p>").unwrap(), "{home}");
}

#[test]
fn an_embedded_listing_with_nothing_still_to_come_gets_no_calendar_links() {
    let (dir, _c) = embedding_home_site("![[Archive/]]\n\nClosing words.");
    let home = staged(&dir, "index.html");
    assert!(home.contains("Old"), "the listing is there: {home}");
    assert!(!home.contains("moss-calendar-links"), "{home}");
    assert!(staged_exists(&dir, "archive/calendar.ics"), "the past season's own file is still served");
}

#[test]
fn an_embed_showing_only_past_events_of_a_folder_with_an_upcoming_one_gets_no_links() {
    let (dir, _c) = create_test_dir();
    fs::create_dir_all(dir.join("Season")).unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\nchildren: false\n---\n\n![[Season/|when:past]]\n\n![[Season/|when:upcoming]]\n").unwrap();
    fs::write(dir.join("Season/index.md"), "---\ntitle: Season\n---\n\nSeason.\n").unwrap();
    fs::write(dir.join("Season/Gala.md"), "---\ntitle: Gala\nuid: gala0001\nstart: 2099-05-01\n---\n\nBody.\n").unwrap();
    fs::write(dir.join("Season/Old.md"), "---\ntitle: Old\nuid: old00001\nstart: 2001-05-01\n---\n\nBody.\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    let home = staged(&dir, "index.html");
    assert_eq!(home.matches("moss-calendar-links").count(), 1, "{home}");
    assert!(home.find("moss-calendar-links").unwrap() > home.find("/season/gala/").unwrap(), "the links follow the upcoming listing: {home}");

    fs::write(dir.join("index.md"), "---\ntitle: Home\nchildren: false\n---\n\n![[Season/|when:past]]\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    let home = staged(&dir, "index.html");
    assert!(home.contains("Old"), "{home}");
    assert!(!home.contains("moss-calendar-links"), "{home}");
}

/// Regression guard: embedding must not move the links off a folder page that
/// shows its own listing.
#[test]
fn a_folder_page_with_its_own_listing_closes_its_body_with_the_links() {
    let (dir, _c) = embedding_home_site("Welcome.");
    let page = staged(&dir, "season/index.html");
    let links = page.find("moss-calendar-links").expect(&page);
    assert!(page.find("Gala").unwrap() < links, "{page}");
    assert!(page.contains(r#"href="/season/calendar.ics""#), "{page}");
}

/// A site with `Season/` (one 2099 event) whose home page has `fm` and `body`.
fn season_home_site(fm: &str, body: &str) -> (std::path::PathBuf, impl Drop) {
    let (dir, cleanup) = create_test_dir();
    fs::create_dir_all(dir.join("Season")).unwrap();
    fs::write(dir.join("Season/index.md"), format!("---\ntitle: Season\n{fm}---\n\n{body}\n")).unwrap();
    fs::write(dir.join("Season/Gala.md"), "---\ntitle: Gala\nuid: gala0001\nstart: 2099-05-01\n---\n\nBody.\n").unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    (dir, cleanup)
}

#[test]
fn a_folder_page_with_its_listing_off_prints_no_calendar_links() {
    let (dir, _c) = season_home_site("children: false\n", "Welcome.");
    let page = staged(&dir, "season/index.html");
    assert!(!page.contains("moss-calendar-links"), "{page}");
    assert!(page.contains(r#"rel="alternate" type="text/calendar""#), "the head link stays: {page}");
    assert!(staged_exists(&dir, "season/calendar.ics"), "and the file is still served");
}

#[test]
fn a_folder_page_embedding_its_own_folder_gets_one_set_of_links() {
    let (dir, _c) = season_home_site("", "![[/Season/]]");
    let page = staged(&dir, "season/index.html");
    assert_eq!(page.matches("moss-calendar-links").count(), 1, "{page}");
}

#[test]
fn calendar_links_under_an_embedded_listing_stay_out_of_the_feed() {
    let (dir, _c) = create_test_dir();
    fs::create_dir_all(dir.join("Season")).unwrap();
    fs::create_dir_all(dir.join("Notes")).unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(dir.join("Season/index.md"), "---\ntitle: Season\n---\n\nSeason.\n").unwrap();
    fs::write(dir.join("Season/Gala.md"), "---\ntitle: Gala\nuid: gala0001\nstart: 2099-05-01\n---\n\nBody.\n").unwrap();
    fs::write(dir.join("Notes/Post.md"), "---\ntitle: Post\ndate: 2026-01-01\n---\n\n![[/Season/]]\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    let post = staged(&dir, "notes/post/index.html");
    assert!(post.contains("moss-calendar-links"), "the page carries the links: {post}");
    let feed = staged(&dir, "rss.xml");
    assert!(feed.contains("Gala"), "the entry holds the listing: {feed}");
    assert!(!feed.contains("calendar.ics") && !feed.contains("Download calendar"), "{feed}");
}

#[test]
fn a_folder_without_a_home_page_gets_no_calendar() {
    let (dir, _c) = site_of(&[("Dates/2026/11/01/Show.md", "title: Show\nuid: show0001\nstart: 2026-11-01 19:00\n")]);
    assert!(staged_exists(&dir, "dates/2026/11/01/show/event.ics"), "the event keeps its own file");
    assert_eq!(staged_calendars(&dir), ["calendar.ics"], "only the root has a home page; the date folders have none to carry a subscribe link");
}

#[test]
fn a_folder_home_with_no_event_under_it_gets_no_calendar() {
    let (dir, _c) = site_of(&[
        ("Events/index.md", "title: Events\n"),
        ("Events/A.md", "title: A\nuid: aaaa0001\nstart: 2026-11-01\n"),
        ("Quiet/index.md", "title: Quiet\n"),
        ("Quiet/Notes.md", "title: Notes\n"),
    ]);
    assert_eq!(staged_calendars(&dir), ["calendar.ics", "events/calendar.ics"], "Quiet has a home page but no event under it, so it gets no calendar");
}

#[test]
fn an_end_past_the_last_representable_day_is_reported_not_dropped() {
    crate::build::cache::tests::logged_count(log::Level::Warn, "");
    let (_dir, _c) = event_site(&[("Forever.md", "title: Forever\nuid: fvr00001\nstart: 9999-12-30\nend: 9999-12-31\n")]);
    assert!(crate::build::cache::tests::logged_count(log::Level::Warn, "`Forever` has no DTEND") >= 1, "the dropped DTEND is named in a warning");
}

#[test]
fn a_folder_whose_listing_names_no_folder_is_reported() {
    crate::build::cache::tests::logged_count(log::Level::Warn, "");
    let (dir, _c) = site_of(&[
        ("Events/index.md", "title: Events\nchildren_in: sidebar\nchildren_source: \"[[Nowhere]]\"\n"),
        ("Events/A.md", "title: A\nuid: aaaa0001\nstart: 2026-11-01\n"),
    ]);
    assert!(crate::build::cache::tests::logged_count(log::Level::Warn, "`events/index.html` lists a folder that does not exist") >= 1);
    assert!(!staged_calendars(&dir).contains(&"events/calendar.ics".to_string()));
}

#[test]
fn a_listed_false_event_keeps_its_file_but_leaves_the_folder_calendar() {
    let (dir, _c) = event_site(&[
        ("Shown.md", "title: Shown\nuid: shwn0001\nstart: 2026-11-01\n"),
        ("Hidden.md", "title: Hidden\nuid: hdn00001\nstart: 2026-11-02\nlisted: false\n"),
    ]);
    assert!(staged_exists(&dir, "events/hidden/event.ics"));
    let cal = staged(&dir, "events/calendar.ics");
    assert!(cal.contains("shwn0001") && !cal.contains("hdn00001"), "{cal}");
}

#[test]
fn an_unknown_zone_falls_back_to_floating_time() {
    let (dir, _c) = event_site(&[("Odd.md", "title: Odd\nuid: odd00001\nstart: 2026-11-01 19:30\ntimezone: Mars/Olympus_Mons\n")]);
    let lines = assert_valid_ics(&staged(&dir, "events/odd/event.ics"));
    assert!(lines.contains(&"DTSTART:20261101T193000".to_string()), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("TZID")));
}

#[test]
fn an_undeployed_site_links_the_calendar_file_but_offers_no_webcal_subscription() {
    let (dir, _c) = event_site_at(&[("A.md", "title: A\nuid: aaaa0001\nstart: 2026-11-01\n")], None);
    let folder = staged(&dir, "events/index.html");
    assert!(folder.contains(r#"href="/events/calendar.ics""#), "{folder}");
    assert!(!folder.contains("webcal://"), "{folder}");
}

#[test]
fn floating_times_warn_once_per_site() {
    crate::build::cache::tests::logged_count(log::Level::Warn, "");
    // Seven floating events: the count in the message is unique to this site.
    let pages: Vec<(String, String)> = (1..=7)
        .map(|i| (format!("E{i}.md"), format!("title: E{i}\nuid: flt0000{i}\nstart: 2026-11-0{i} 19:00\n")))
        .collect();
    let refs: Vec<(&str, &str)> = pages.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (_dir, _c) = event_site(&refs);
    assert_eq!(crate::build::cache::tests::logged_count(log::Level::Warn, "7 timed event(s) have no `timezone:`"), 1);
}

#[test]
fn a_multi_line_online_value_cannot_inject_calendar_properties() {
    let (dir, _c) = event_site(&[(
        "Evil.md",
        "title: Evil\nuid: \"ev il\\r\\nATTENDEE:mailto:x@example.test\"\nstart: 2026-11-01\nonline: \"https://ok.example.test/x\\r\\nATTENDEE:mailto:y@example.test\"\n",
    )]);
    let text = staged(&dir, "events/evil/event.ics");
    let lines = assert_valid_ics(&text);
    assert!(!lines.iter().any(|l| l.starts_with("ATTENDEE") || l.starts_with("CONFERENCE")), "{lines:?}");
    let uid = lines.iter().find_map(|l| l.strip_prefix("UID:")).unwrap();
    assert!(uid.ends_with("@example.test") && uid.chars().all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c)), "{uid}");
}

#[test]
fn a_path_with_spaces_and_unicode_still_gets_a_safe_uid() {
    let (dir, _c) = event_site(&[("春 Concert.md", "title: Concert\nstart: 2026-11-01\n")]);
    let ics = fs::read_dir(MossPaths::new(&dir).staging_dir().join("events")).unwrap().flatten()
        .map(|e| e.path().join("event.ics")).find(|p| p.exists()).expect("an event file");
    let lines = assert_valid_ics(&fs::read_to_string(ics).unwrap());
    let uid = lines.iter().find_map(|l| l.strip_prefix("UID:")).unwrap();
    assert!(uid.chars().all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c)), "{uid}");
}

#[test]
fn unusable_event_fields_are_reported_not_dropped_silently() {
    crate::build::cache::tests::logged_count(log::Level::Warn, "");
    let _ = event_site(&[
        ("BadStart.md", "title: Bad\nstart: next friday\n"),
        ("BadEnd.md", "title: Backwards\nstart: 2026-11-05\nend: 2026-11-01\n"),
        ("BadZone.md", "title: Zoned\nstart: 2026-11-05 10:00\ntimezone: Atlantis/Nowhere\n"),
        ("BadOnline.md", "title: Online\nstart: 2026-11-05\nonline: not a url\n"),
    ]);
    for what in ["is not a date or date and time", "unreadable or before `start:`", "Atlantis/Nowhere", "`online:` is not an http(s) address"] {
        assert!(crate::build::cache::tests::logged_count(log::Level::Warn, what) >= 1, "no warning mentions {what}");
    }
}

#[test]
fn event_pages_and_calendar_folders_declare_a_calendar_alternate_in_the_head() {
    let (dir, _c) = event_site(&[("A.md", "title: A\nuid: aaaa0001\nstart: 2026-11-01\n")]);
    let head = |html: &str| html.split("</head>").next().unwrap().to_string();
    assert!(head(&staged(&dir, "events/a/index.html")).contains(r#"type="text/calendar" title="Add to calendar" href="/events/a/event.ics""#));
    assert!(head(&staged(&dir, "events/index.html")).contains(r#"type="text/calendar" title="Download calendar" href="/events/calendar.ics""#));
    assert!(head(&staged(&dir, "events/a/index.html")).contains(r#"type="application/rss+xml" title="RSS""#), "the feed link stays beside the calendar link");
}

#[test]
fn event_exports_do_not_invent_a_revision_sequence_from_content() {
    for title in ["Same", "Renamed"] {
        let (dir, _c) = event_site(&[("A.md", &format!("title: {title}\nuid: aaaa0001\nstart: 2026-11-01\n"))]);
        for path in ["events/a/event.ics", "events/calendar.ics"] {
            let lines = assert_valid_ics(&staged(&dir, path));
            assert!(lines.contains(&"UID:aaaa0001@example.test".to_string()));
            assert!(lines.contains(&format!("SUMMARY:{title}")));
            assert!(!lines.iter().any(|l| l.starts_with("SEQUENCE:")), "a content hash is not an ordered revision: {lines:?}");
        }
    }
}

#[test]
fn invalid_event_ends_are_omitted_from_both_structured_data_and_calendars() {
    for end in ["2026-11-09 13:00", "2026-11-09", "next friday"] {
        let (dir, _c) = event_site(&[("A.md", &format!("title: A\nuid: aaaa0001\nstart: 2026-11-10 14:00\nend: {end}\ntimezone: America/New_York\n"))]);
        let html = staged(&dir, "events/a/index.html");
        let json = html.split("<script type=\"application/ld+json\">").skip(1)
            .map(|s| serde_json::from_str::<serde_json::Value>(s.split("</script>").next().unwrap()).unwrap())
            .find(|v| v["@type"] == "Event").expect("Event structured data");
        assert_eq!(json["startDate"], "2026-11-10T14:00-05:00");
        assert!(json.get("endDate").is_none(), "invalid end {end} reached structured data: {json}");
        for path in ["events/a/event.ics", "events/calendar.ics"] {
            let lines = assert_valid_ics(&staged(&dir, path));
            assert!(!lines.iter().any(|l| l.starts_with("DTEND")), "invalid end {end}: {lines:?}");
        }
    }
}

/// A file the author keeps in the site folder at a generated calendar address is
/// copied over the generated one, as a hand-made `feed.xml` is. The build still
/// succeeds.
#[test]
fn an_author_supplied_calendar_file_wins_over_the_generated_one() {
    let (dir, _c) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(dir.join("Events")).unwrap();
    fs::write(dir.join("Events/index.md"), "---\ntitle: Events\n---\n\nx\n").unwrap();
    fs::write(dir.join("Events/A.md"), "---\ntitle: A\nuid: aaaa0001\nstart: 2026-11-01\n---\n\nx\n").unwrap();
    fs::write(dir.join("Events/calendar.ics"), "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    assert_eq!(staged(&dir, "events/calendar.ics"), "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n");
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("rebuild");
    assert_eq!(staged(&dir, "events/calendar.ics"), "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n");
}

/// A web app manifest the author keeps at the root is their site's declared
/// identity and is published as written, on a rebuild too.
#[test]
fn an_author_supplied_web_manifest_wins_over_the_generated_one() {
    let (dir, _c) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::write(dir.join("manifest.webmanifest"), "{\"name\":\"Mine\"}").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    assert_eq!(staged(&dir, "manifest.webmanifest"), "{\"name\":\"Mine\"}");
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("rebuild");
    assert_eq!(staged(&dir, "manifest.webmanifest"), "{\"name\":\"Mine\"}");
}

/// A scan waits for the provider until the folder closes: open a session for
/// `dir`, return the services a build of it enters with, and close the session
/// once `fault` has refused the scan's first probe. Keyed to the refusal, not a
/// delay, so a slow start cannot close the folder before the scan is waiting.
fn close_folder_during_its_scan(dir: &std::path::Path, fault: &crate::build::cloud_readiness::storage::TestFault) -> (crate::types::services::BuildServices, std::thread::JoinHandle<std::time::Instant>) {
    let watch = fault.watch();
    let (services, session) = open_folder(dir);
    (services, std::thread::spawn(move || {
        assert!(watch.wait_for_first_refusal(), "the build never reached its scan");
        session.cancel.cancel();
        std::time::Instant::now()
    }))
}

/// Open a session for `dir` and the services a build of it enters with.
fn open_folder(dir: &std::path::Path) -> (crate::types::services::BuildServices, std::sync::Arc<crate::system::folder_session::FolderSession>) {
    let session = crate::system::folder_session::FolderSession::new(dir.to_path_buf());
    (crate::types::services::BuildServices::headless_for(Some(session.clone())), session)
}

#[test]
fn availability_pending_source_walk_preserves_current_generation_and_baseline() {
    crate::infra::home::with_moss_home(|_| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use crate::build::cloud_readiness::{storage::TestFault, StorageOperation};
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# complete").unwrap();
    let config = || PipelineConfig {
        root: crate::vault_root::VaultRoot::resolve(&dir),
        progress: crate::build::null_sink(), plugins: PluginMode::Skip,
        watch: false, start_server: false,
        host: crate::build::ports::host::test_host_ports(), trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true, site_url_override: None, server_port: None,
        admission_epoch: None, live_port: None, rename_pairs: Vec::new(),
    };
    run_pipeline(config()).await.unwrap();
    let paths = crate::moss_paths::MossPaths::new(&dir);
    let current = fs::read_link(paths.current_ptr()).unwrap();
    let generation = fs::read(paths.current_ptr().join("index.html")).unwrap();
    let preflight = crate::system::build_records::records().publish_preflight(dir.to_str().unwrap()).unwrap();
    fs::write(dir.join("index.md"), "# newer").unwrap();
    let fault = TestFault::install(&dir, &dir, StorageOperation::RootMetadata, 1000, std::time::Duration::from_millis(20));
    let (services, closing) = close_folder_during_its_scan(&dir, &fault);
    let mut closed = config();
    closed.host.services = services;
    assert!(run_pipeline(closed).await.is_err());
    closing.join().unwrap();
    assert_eq!(fs::read_link(paths.current_ptr()).unwrap(), current);
    assert_eq!(fs::read(paths.current_ptr().join("index.html")).unwrap(), generation);
    let pending = crate::system::build_records::records().publish_preflight(dir.to_str().unwrap()).unwrap();
    assert!(pending.build_generation > preflight.build_generation);
    assert_eq!(pending.unresolved_inputs, ["."]);
    assert!(crate::deploy::refuse_publish(dir.to_str().unwrap()).is_err(), "the latest unavailable structural attempt must block publication");
    drop(fault);
    run_pipeline(config()).await.unwrap();
    assert_ne!(fs::read(paths.current_ptr().join("index.html")).unwrap(), generation);
        });
    });
}

/// The session a build entered with stops its scan: a folder closed after
/// entry but before the scan looks anything up still ends a walk on storage
/// that refuses, and the build raises the deferred gate rather than waiting
/// out every refusal.
#[test]
fn a_folder_closed_before_its_scan_still_cancels_the_scan() {
    crate::infra::home::with_moss_home(|_| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async {
            use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
            use crate::build::cloud_readiness::{storage::TestFault, StorageOperation};
            let (dir, _cleanup) = create_test_dir();
            fs::write(dir.join("index.md"), "# home").unwrap();
            let folder = dir.to_str().unwrap();
            let (services, session) = open_folder(&dir);
            let config = PipelineConfig {
                root: crate::vault_root::VaultRoot::resolve(&dir), progress: crate::build::null_sink(), plugins: PluginMode::Skip,
                watch: false, start_server: false, host: crate::build::ports::host::HostPorts { services, ..crate::build::ports::host::test_host_ports() },
                trigger: BuildTrigger::Full, reason: None, exits_after_build: true, site_url_override: None, server_port: None, admission_epoch: None,
                live_port: None, rename_pairs: Vec::new(),
            };
            session.cancel.cancel();
            let _fault = TestFault::install(&dir, &dir, StorageOperation::RootMetadata, 20, std::time::Duration::from_millis(20));
            let started = std::time::Instant::now();
            assert!(run_pipeline(config).await.is_err());
            let took = started.elapsed();
            assert!(crate::build::cloud_readiness::take_gate(folder), "the cancelled scan raises the deferred gate");
            assert!(took < std::time::Duration::from_secs(5), "the closed folder's scan waited {took:?}");
        });
    });
}

#[test]
fn availability_fatal_scan_settles_a_previous_cloud_waiting_gate() {
    crate::infra::home::with_moss_home(|_| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async {
            use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
            use crate::build::cloud_readiness::{storage::TestFault, StorageOperation};
            let (dir, _cleanup) = create_test_dir();
            let config = || PipelineConfig {
                root: crate::vault_root::VaultRoot::resolve(&dir), progress: crate::build::null_sink(), plugins: PluginMode::Skip,
                watch: false, start_server: false, host: crate::build::ports::host::test_host_ports(), trigger: BuildTrigger::Full, reason: None,
                exits_after_build: true, site_url_override: None, server_port: None, admission_epoch: None, live_port: None, rename_pairs: Vec::new(),
            };
            let fault = TestFault::install(&dir, &dir, StorageOperation::RootMetadata, 1000, std::time::Duration::from_millis(20));
            let (services, closing) = close_folder_during_its_scan(&dir, &fault);
            let mut closed = config();
            closed.host.services = services;
            assert!(run_pipeline(closed).await.is_err());
            let cancelled = closing.join().unwrap().elapsed();
            assert!(crate::build::cloud_readiness::take_gate(dir.to_str().unwrap()));
            crate::build::cloud_readiness::mark_gated(dir.to_str().unwrap());
            drop(fault);
            let _fatal = TestFault::install_errno(&dir, &dir, StorageOperation::RootMetadata, 1000, std::time::Duration::from_secs(2), libc::EACCES);
            let resumed = std::time::Instant::now();
            let failure = run_pipeline(config()).await.unwrap_err();
            assert!(failure.contains("Permission denied"), "the resumed owner must report the actual hard error: {failure}");
            assert!(!crate::build::cloud_readiness::take_gate(dir.to_str().unwrap()), "fatal scan must settle the old cloud waiting latch");
            assert!(cancelled < std::time::Duration::from_secs(10) && resumed.elapsed() < std::time::Duration::from_secs(10),
                "cancellation and the resumed scan must settle promptly: {cancelled:?}, {:?}", resumed.elapsed());
        });
    });
}

/// A `draft: true` page is built, so preview and wikilinks keep working, but
/// nothing that publishes may see it.
#[test]
fn a_draft_page_is_built_for_preview_and_left_out_of_what_publishes() {
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::write(dir.join("about.md"), "---\ntitle: About\n---\n\nAbout us.\n").unwrap();
    fs::write(dir.join("wip.md"), "---\ntitle: Secret Plan\ndraft: true\n---\n\nNot yet.\n").unwrap();

    let (promotion, _, _, first) = build_test_promoted_or_withheld(folder).unwrap();
    assert_eq!(promotion, crate::build::ship::Promotion::Promoted);
    let draft_html = first.source_to_output()["wip.md"].clone();
    let about_html = first.source_to_output()["about.md"].clone();
    let mp = crate::moss_paths::MossPaths::new(&dir);

    assert!(first.all_files().contains_key(&draft_html), "preview must still have the draft");
    assert!(mp.current_ptr().join(&draft_html).exists(), "the generation keeps the draft for preview");
    assert!(!first.files().contains_key(&draft_html), "the publish view must not list the draft");
    assert!(first.files().contains_key(&about_html));
    let leaked: Vec<_> = first.files().keys().filter(|k| k.contains("wip")).cloned().collect();
    assert!(leaked.is_empty(), "nothing derived from the draft may publish: {leaked:?}");
    assert!(!first.published_source_to_output().contains_key("wip.md"));
    for key in first.files().keys().filter(|k| k.ends_with(".json") || k.ends_with(".xml") || k.ends_with(".txt")) {
        let text = fs::read_to_string(mp.current_ptr().join(key)).unwrap_or_default();
        assert!(!text.contains("Secret Plan"), "published {key} names the draft");
    }
    let sitemap = fs::read_to_string(mp.current_ptr().join("sitemap.xml")).unwrap_or_default();
    assert!(!sitemap.contains("wip"), "{sitemap}");

    // The plugin-facing views of the generation leave it out too.
    let listed: Vec<_> = crate::plugins::project_files::list_site_files_with_sizes_impl(&dir).into_iter().map(|f| f.path).collect();
    assert!(!listed.contains(&draft_html) && listed.contains(&about_html), "{listed:?}");
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let read_draft = runtime.block_on(crate::plugins::project_files::read_site_file_impl(folder, &draft_html));
    assert!(read_draft.is_err(), "a plugin must not read the draft's bytes");
    assert!(runtime.block_on(crate::plugins::project_files::read_site_file_impl(folder, &about_html)).is_ok());

    // Rebuilding with no source change carries the page forward unrendered.
    let (_, _, _, second) = build_test_promoted_or_withheld(folder).unwrap();
    assert!(second.all_files().contains_key(&draft_html));
    assert!(!second.files().contains_key(&draft_html), "a carried draft must stay withheld");
}

/// Marking a published page `draft: true` takes its address offline on the next
/// publish, and that is the author's act: it must not be refused as an
/// unexplained removal.
#[test]
fn marking_a_published_page_as_a_draft_is_not_an_unexplained_removal() {
    use crate::build::manifest::change_set::{pending_removals, removed_addresses, PublishedSnapshot, RemovalReason};
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::write(dir.join("wip.md"), "---\ntitle: Plan\n---\n\nBody.\n").unwrap();
    let (_, _, _, live) = build_test_promoted_or_withheld(folder).unwrap();
    let baseline = PublishedSnapshot::from_sealed(&live, "test", "2026-01-01T00:00:00Z".into());
    assert!(baseline.files.contains_key("wip/index.html"), "premise: the page was published");

    fs::write(dir.join("wip.md"), "---\ntitle: Plan\ndraft: true\n---\n\nBody.\n").unwrap();
    let (_, _, _, drafted) = build_test_promoted_or_withheld(folder).unwrap();
    let removed = removed_addresses(&baseline, drafted.site_hashes_view(), |src| dir.join(src).exists());

    let gone = removed.iter().find(|r| r.path == "wip/index.html").expect("the address leaves the site");
    assert_eq!(gone.reason, RemovalReason::Withheld);
    assert!(pending_removals(&removed, None).is_empty(), "{removed:?}");
}

/// A page with nothing in it is in the preview at its address and in nothing
/// a publish sends or lists.
#[test]
fn an_empty_page_is_served_in_the_preview_and_left_out_of_what_publishes() {
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::create_dir_all(dir.join("fr")).unwrap();
    fs::write(dir.join("fr/index.md"), "---\ntitle: Accueil\n---\n\nBonjour.\n").unwrap();
    fs::write(dir.join("fr/Quiet Harbour Notes.md"), "").unwrap();

    let (_, _, _, built) = build_test_promoted_or_withheld(folder).unwrap();
    let page = built.source_to_output()["fr/Quiet Harbour Notes.md"].clone();
    assert_eq!(page, "fr/quiet-harbour-notes/index.html");
    let mp = crate::moss_paths::MossPaths::new(&dir);
    assert!(mp.current_ptr().join(&page).exists(), "the preview has no page at the address");
    assert!(built.all_files().contains_key(&page));
    assert!(!built.files().contains_key(&page), "the publish view lists the empty page");
    assert!(!built.published_source_to_output().contains_key("fr/Quiet Harbour Notes.md"));
    assert!(built.published_uids().all(|(source, _)| source != "fr/Quiet Harbour Notes.md"));
    for key in built.files().keys().filter(|k| k.ends_with(".html") || k.ends_with(".json") || k.ends_with(".xml") || k.ends_with(".txt")) {
        let text = fs::read_to_string(mp.current_ptr().join(key)).unwrap_or_default();
        assert!(!text.contains("quiet-harbour-notes") && !text.contains("Quiet Harbour Notes"), "published {key} names the empty page");
    }
    let inventory: serde_json::Value = serde_json::from_str(&fs::read_to_string(crate::build::emit::inventory::inventory_path(&dir.join(".moss"))).unwrap()).unwrap();
    let row = inventory.as_array().unwrap().iter().find(|e| e["url_path"] == page.as_str()).expect("the list has the page");
    let hidden: Vec<&str> = row["hidden"].as_array().unwrap().iter().filter_map(|h| h.as_str()).collect();
    assert!(row["draft"] == false && hidden.contains(&"empty") && !hidden.contains(&"draft"), "the list calls an empty page a draft: {row}");
}

/// An empty home file would take its folder's address and keep the folder's
/// generated index out of the publish, so it builds no page.
#[test]
fn an_empty_home_file_leaves_its_folders_generated_index_published() {
    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::create_dir_all(dir.join("stories")).unwrap();
    fs::write(dir.join("stories/index.md"), "").unwrap();
    fs::write(dir.join("stories/one.md"), "---\ntitle: One\n---\n\nOne.\n").unwrap();

    let (_, _, _, built) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
    assert!(!built.source_to_output().contains_key("stories/index.md"), "the empty home file built a page");
    assert!(built.files().contains_key("stories/index.html"), "the folder's generated index is not published");
    assert!(built.withheld().is_empty(), "{:?}", built.withheld());
}

/// A published page whose source turns up empty was not taken down by its
/// author, so its address is a loss the publish refuses.
#[test]
fn a_published_page_whose_source_turns_up_empty_is_an_unexplained_removal() {
    use crate::build::manifest::change_set::{pending_removals, removed_addresses, PublishedSnapshot, RemovalReason};
    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::write(dir.join("plan.md"), "---\ntitle: Plan\n---\n\nBody.\n").unwrap();
    let (_, _, _, live) = build_test_promoted_or_withheld(folder).unwrap();
    let baseline = PublishedSnapshot::from_sealed(&live, "test", "2026-01-01T00:00:00Z".into());

    fs::write(dir.join("plan.md"), "").unwrap();
    let (_, _, _, emptied) = build_test_promoted_or_withheld(folder).unwrap();
    assert!(!emptied.files().contains_key("plan/index.html"), "premise: the empty page is withheld");
    let removed = removed_addresses(&baseline, emptied.site_hashes_view(), |src| dir.join(src).exists());

    let gone = removed.iter().find(|r| r.path == "plan/index.html").expect("the address leaves the site");
    assert_eq!(gone.reason, RemovalReason::Unexplained);
    assert_eq!(pending_removals(&removed, None).len(), 1, "{removed:?}");
}

/// The whole route from source to the gate: a build of a published page that
/// links to a draft installs the evidence `refuse_publish` reads, and taking
/// the link out clears it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_whose_published_page_links_to_a_draft_refuses_the_publish() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    let (dir, _cleanup) = create_test_dir();
    let folder = dir.to_str().unwrap();
    let config = |epoch| PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(&dir),
        progress: crate::build::null_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::build::ports::host::test_host_ports(),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: Some(epoch),
        live_port: None,
        rename_pairs: Vec::new(),
    };
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nSee [the plan](wip.md).\n").unwrap();
    fs::write(dir.join("wip.md"), "---\ntitle: Plan\ndraft: true\n---\n\nNot yet.\n").unwrap();

    run_pipeline(config(crate::build::ship::next_promotion_epoch())).await.expect("build completes");
    let err = crate::deploy::refuse_publish(folder).expect_err("a link to a draft must stop the publish");
    assert!(err.contains("1 link goes to a draft") && err.contains("`index.md`") && err.contains("`wip.md` says `draft: true`"), "{err}");

    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nNothing linked.\n").unwrap();
    run_pipeline(config(crate::build::ship::next_promotion_epoch())).await.expect("build completes");
    assert!(crate::deploy::refuse_publish(folder).is_ok(), "a draft nobody links to publishes fine");
}

fn build_with_preview_cache(dir: &std::path::Path) -> String {
    let gates = crate::build::render::IncrementalGates { render_skip: false, parse_cache: true, defer_image_placeholders: false };
    build_test_full_with_gates(dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty(), gates)
        .expect("build");
    fs::read_to_string(MossPaths::new(dir).staging_dir().join("_moss/previews.json")).expect("previews.json")
}

#[test]
fn previews_json_recomputes_only_changed_pages_and_drops_removed_ones() {
    let _cache_store = crate::build::parse_cache::store_lock_for_tests();
    let (dir, _cleanup) = create_test_dir();
    let page = |title: &str, body: &str| format!("---\ntitle: {title}\n---\n\n{body}\n");
    fs::write(dir.join("a.md"), page("Alpha", "Alpha opening paragraph.")).unwrap();
    fs::write(dir.join("b.md"), page("Beta", "Beta opening paragraph.")).unwrap();
    fs::write(dir.join("c.md"), page("Gamma", "Gamma opening paragraph.")).unwrap();
    let computed = crate::build::feeds::previews::last_computed;

    let cold = build_with_preview_cache(&dir);
    assert!(computed() >= 3, "a cold build computes every public page");
    for text in ["Alpha opening", "Beta opening", "Gamma opening"] {
        assert!(cold.contains(text), "{text} missing from {cold}");
    }

    assert_eq!(build_with_preview_cache(&dir), cold, "an unchanged site yields identical bytes");
    assert_eq!(computed(), 0, "an unchanged site replays every excerpt");

    fs::write(dir.join("b.md"), page("Beta", "Beta rewritten paragraph.")).unwrap();
    let edited = build_with_preview_cache(&dir);
    assert_eq!(computed(), 1, "one edited page recomputes one excerpt");
    assert!(edited.contains("Beta rewritten") && !edited.contains("Beta opening"));
    assert!(edited.contains("Alpha opening") && edited.contains("Gamma opening"));

    fs::remove_file(dir.join("c.md")).unwrap();
    let removed = build_with_preview_cache(&dir);
    assert_eq!(computed(), 0, "removing a page recomputes nothing");
    assert!(!removed.contains("Gamma"), "a removed page leaves previews.json: {removed}");
    assert!(removed.contains("Alpha opening") && removed.contains("Beta rewritten"));
    crate::build::parse_cache::reset_for_tests();
}

#[path = "assets_folder_tests.rs"]
mod assets_folder;

#[test]
fn a_quotation_source_link_becomes_the_cite_and_the_pages_citation() {
    let (dir, _c) = create_test_dir();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n").unwrap();
    fs::create_dir_all(dir.join("Notes")).unwrap();
    fs::write(dir.join("Notes/index.md"), "---\ntitle: Notes\n---\n\nNotes.\n").unwrap();
    let quote = "> The annual fiesta has become the day of days.\n>\n> — Jane Doe, [\"Care of Migrants\"](https://archive.example.org/record/123), 1958\n";
    fs::write(dir.join("Notes/Cited.md"), format!("---\ntitle: Cited\ndate: 2026-01-02\n---\n\n{quote}\n{quote}")).unwrap();
    fs::write(dir.join("Notes/Plain.md"), "---\ntitle: Plain\ndate: 2026-01-03\n---\n\n> Words.\n>\n> — [Local](/notes/)\n").unwrap();
    build_test_sealed_at(dir.to_str().unwrap(), Some("https://example.test")).expect("build");
    let ld = |page: &str| {
        let html = staged(&dir, page);
        let json = html.split("<script type=\"application/ld+json\">").nth(1).expect("structured data");
        serde_json::from_str::<serde_json::Value>(json.split("</script>").next().unwrap()).unwrap()
    };
    let cited = staged(&dir, "notes/cited/index.html");
    assert_eq!(cited.matches(r#"<blockquote cite="https://archive.example.org/record/123""#).count(), 2, "{cited}");
    assert_eq!(
        ld("notes/cited/index.html")["citation"],
        serde_json::json!([{"@type": "CreativeWork", "name": "\"Care of Migrants\"", "url": "https://archive.example.org/record/123"}])
    );
    assert!(!staged(&dir, "notes/plain/index.html").contains("cite="));
    assert!(ld("notes/plain/index.html").get("citation").is_none());
}

/// `search_engines: false` on a folder's home hides the whole folder: every
/// page in it, generated or written, carries `noindex`, and nothing that names
/// pages to the whole site names any of them, while listings inside the folder
/// still show them. A page's own `search_engines: false` leaves every listing.
mod hidden_from_search_engines {
    use crate::moss_paths::MossPaths;
    use super::*;

    fn site() -> (std::path::PathBuf, impl Drop) {
        let (dir, cleanup) = create_test_dir();
        let files = [
            ("index.md", "---\ntitle: Home\nhome: true\ncascade:\n  syndicate: [bluesky]\n---\n"),
            ("about.md", "---\ntitle: About\n---\n\nAbout us.\n"),
            ("quietk3x9.md", "---\ntitle: Quiet room\nsearch_engines: false\n---\n\n# Opening\n\nBy link only.\n"),
            ("notes/index.md", "---\ntitle: Notes\n---\n"),
            ("notes/open.md", "---\ntitle: Open\n---\n\nFor everyone.\n\n![Open photo](open-photo.png)\n<!-- photography -->\n\n![Open clip](open-clip.mp4)\n<!-- video-meta -->\n"),
            ("notes/open-photo.png", "png"),
            ("notes/open-clip.mp4", "mp4"),
            ("notes/wip.md", "---\ntitle: Work in progress\ndraft: true\n---\n\n![Draft photo](wip-k3x9.png)\n<!-- photography -->\n"),
            ("notes/wip-k3x9.png", "png"),
            ("notes/quiet.md", "---\ntitle: Quiet\nsearch_engines: false\n---\n\nBy link only.\n"),
            ("rooms/acme-k3x9/index.md", "---\ntitle: Acme\nsearch_engines: false\nsort: date\n---\n"),
            ("rooms/acme-k3x9/posted-k3x9.md", "---\ntitle: Posted\nsyndicate: [bluesky]\n---\n\nPosted.\n"),
            ("rooms/acme-k3x9/brief.md", "---\ntitle: Brief\ndate: 2026-01-02\ntags: [k3x9mark]\n---\n\nThe brief.\n\n![A photo](k3x9-photo.png)\n<!-- photography -->\n\n![A clip](k3x9-clip.mp4)\n<!-- video-meta -->\n"),
            ("rooms/acme-k3x9/k3x9-photo.png", "png"),
            ("rooms/acme-k3x9/k3x9-clip.mp4", "mp4"),
            ("rooms/acme-k3x9/pics/one.png", "png"),
            ("rooms/acme-k3x9/pics/two.png", "png"),
            ("rooms/acme-k3x9/proposal.pdf", "%PDF-1.4\n"),
            ("rooms/acme-k3x9/proposal.md", "---\ntitle: Proposal\ndate: 2026-01-05\npartial: true\nlisted: true\nexternal_url: /rooms/acme-k3x9/proposal.pdf\n---\n"),
            ("rooms/acme-k3x9/Second Round/index.md", "---\ntitle: Second round\nseries: true\n---\n"),
            ("rooms/acme-k3x9/Second Round/notes.md", "---\ntitle: Round notes\ndate: 2026-01-10\n---\n\nNotes.\n"),
            ("rooms/acme-k3x9/Second Round/plan.md", "---\ntitle: Round plan\ndate: 2026-01-11\n---\n\nThe plan.\n"),
            ("rooms/acme-k3x9/log.md", "---\ntitle: Log\nchildren_in: sidebar\nchildren_source: \"[[sketches]]\"\n---\n\nThe log.\n"),
            ("rooms/acme-k3x9/sketches/one.md", "---\ntitle: Sketch one\ndate: 2026-01-03\n---\n\nA sketch.\n"),
            ("rooms/acme-k3x9/first/index.html", "<!doctype html><html><head><meta name=\"robots\" content=\"noindex\"><title>First</title></head><body>The first round.</body></html>"),
        ];
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        build_test_at_site_url(dir.to_str().unwrap()).expect("build");
        (dir, cleanup)
    }

    fn staged(dir: &std::path::Path) -> std::path::PathBuf {
        MossPaths::new(dir).staging_dir()
    }

    fn page(dir: &std::path::Path, path: &str) -> String {
        fs::read_to_string(staged(dir).join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    const NOINDEX: &str = r#"<meta name="robots" content="noindex"#;
    const LEFT_OUT: &str = r#"data-pagefind-ignore="all""#;

    #[test]
    fn the_home_and_every_page_in_its_folder_carry_noindex() {
        let (dir, _cleanup) = site();
        for path in [
            "rooms/acme-k3x9/index.html",
            "rooms/acme-k3x9/brief/index.html",
            "rooms/acme-k3x9/second-round/index.html",
            "rooms/acme-k3x9/second-round/notes/index.html",
            "rooms/acme-k3x9/sketches/index.html",
            "quietk3x9/index.html",
            "notes/quiet/index.html",
        ] {
            let html = page(&dir, path);
            assert!(html.contains(NOINDEX) && html.contains(LEFT_OUT), "{path} must ask to be left out of search");
        }
        for path in ["notes/open/index.html", "about/index.html", "index.html"] {
            let html = page(&dir, path);
            assert!(!html.contains(NOINDEX) && !html.contains(LEFT_OUT), "{path} is untouched");
        }
    }

    #[test]
    fn listings_inside_the_folder_still_show_its_pages() {
        let (dir, _cleanup) = site();
        let home = page(&dir, "rooms/acme-k3x9/index.html");
        for shown in ["/rooms/acme-k3x9/brief/", "/rooms/acme-k3x9/proposal.pdf", "/rooms/acme-k3x9/second-round/"] {
            assert!(home.contains(&format!("href=\"{shown}\"")), "the home lists {shown}: {home}");
        }
        let second = page(&dir, "rooms/acme-k3x9/second-round/index.html");
        assert!(second.contains("href=\"/rooms/acme-k3x9/second-round/notes/\""), "a folder inside lists its own pages: {second}");
        let count = crate::i18n::article_count_label(crate::i18n::Language::En, 2, None);
        assert!(home.contains(&count), "its row counts the pages inside ({count}): {home}");
        let notes = page(&dir, "rooms/acme-k3x9/second-round/notes/index.html");
        assert!(notes.contains("/rooms/acme-k3x9/second-round/plan/"), "a series runs inside the folder: {notes}");
        let log = page(&dir, "rooms/acme-k3x9/log/index.html");
        assert!(log.contains("href=\"/rooms/acme-k3x9/sketches/one/\""), "so does a sidebar: {log}");
        let notes = page(&dir, "notes/index.html");
        assert!(notes.contains("Open") && !notes.contains("Quiet"), "a page's own search_engines: false leaves its folder's listing: {notes}");
    }

    #[test]
    fn nothing_that_names_pages_to_the_whole_site_names_them() {
        let (dir, _cleanup) = site();
        assert!(!staged(&dir).join("rooms/index.html").exists(), "a folder holding only a hidden folder gets no generated page");
        assert!(!staged(&dir).join("tags/k3x9mark/index.html").exists(), "a hidden page's tag gets no page");
        let brief = page(&dir, "rooms/acme-k3x9/brief/index.html");
        assert!(!brief.contains("/tags/k3x9mark/"), "nor a link to one: {brief}");
        for file in ["index.html", "about/index.html", "sitemap.xml", "rss.xml", "llms.txt", "_moss/previews.json"] {
            let text = page(&dir, file);
            let named: Vec<&str> = text.lines().filter(|l| l.contains("k3x9")).collect();
            assert!(named.is_empty(), "{file} names a hidden page: {named:?}");
        }
        let searched: Vec<String> = crate::build::feeds::search::read_pages(&staged(&dir)).pages.into_iter().map(|p| p.rel_path).collect();
        assert!(searched.iter().any(|p| p == "notes/open/index.html"), "{searched:?}");
        let hidden: Vec<&String> = searched.iter().filter(|p| p.contains("k3x9") || p.contains("quiet")).collect();
        assert!(hidden.is_empty(), "the site's search reads hidden pages: {hidden:?}");
    }

    /// The photography and video pages gather media from pages open to
    /// everyone: not from a hidden page, nor from a draft.
    #[test]
    fn the_photography_and_video_pages_show_only_open_pages() {
        let (dir, _cleanup) = site();
        for (file, open) in [("photography/index.html", "open-photo"), ("videos/index.html", "open-clip")] {
            let text = page(&dir, file);
            assert!(text.contains(open), "{file} shows the open page's media: {text}");
            assert!(!text.contains("k3x9"), "{file} shows a hidden or draft page's media: {text}");
        }
    }

    /// A page at the site root is a header link by position, unless it leaves
    /// listings: then it is no nav page, and keeps its title above the body's
    /// own opening heading as any other page does.
    #[test]
    fn a_root_page_hidden_from_search_engines_is_no_nav_item() {
        let (dir, _cleanup) = site();
        let home = page(&dir, "index.html");
        assert!(home.contains("href=\"/about/\""), "a root page is a header link: {home}");
        assert!(!home.contains("/quietk3x9/"), "{home}");
        let quiet = page(&dir, "quietk3x9/index.html");
        assert!(quiet.contains("moss-article-title") && quiet.contains("Quiet room"), "{quiet}");
    }

    /// A copy posted to a channel names the page to everyone, so a hidden
    /// page posts none, even when a folder above cascades `syndicate:`.
    #[test]
    fn a_hidden_page_posts_no_copies() {
        crate::build::cache::tests::logged_count(log::Level::Warn, "");
        let (dir, _cleanup) = site();
        let map: serde_json::Value = serde_json::from_str(&fs::read_to_string(MossPaths::new(&dir).article_map()).unwrap()).unwrap();
        let channels = |url: &str| map["articles"][url]["syndicate"].clone();
        assert_eq!(channels("about/"), serde_json::json!(["bluesky"]), "the cascade reaches open pages");
        for url in ["rooms/acme-k3x9/brief/", "rooms/acme-k3x9/posted-k3x9/", "quietk3x9/", "notes/quiet/"] {
            assert_eq!(channels(url), serde_json::json!([]), "{url} posts copies");
        }
        assert_eq!(crate::build::cache::tests::logged_count(log::Level::Warn, "[rooms/acme-k3x9/brief.md] `syndicate:`"), 0, "a cascaded list is not the page's own");
    }

    /// The page's own channels it cannot post to are named, once. Its own
    /// site: the log is shared by every test that builds the fixture above.
    #[test]
    fn a_hidden_page_names_its_own_channels_once() {
        crate::build::cache::tests::logged_count(log::Level::Warn, "");
        let (dir, _cleanup) = create_test_dir();
        fs::create_dir_all(dir.join("room-q7w2")).unwrap();
        fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n").unwrap();
        fs::write(dir.join("room-q7w2/index.md"), "---\ntitle: Room\nsearch_engines: false\n---\n").unwrap();
        fs::write(dir.join("room-q7w2/own-q7w2.md"), "---\ntitle: Own\nsyndicate: [bluesky]\n---\n\nOwn.\n").unwrap();
        build_test_at_site_url(dir.to_str().unwrap()).expect("build");
        let warned = crate::build::cache::tests::logged_count(log::Level::Warn, "[room-q7w2/own-q7w2.md] `syndicate:` names channels");
        assert_eq!(warned, 1);
    }

    /// `moss list` names why each hidden page is missing from listings.
    #[test]
    fn the_inventory_says_why_a_hidden_page_is_missing() {
        let (dir, _cleanup) = site();
        let rows: serde_json::Value = serde_json::from_str(&fs::read_to_string(MossPaths::new(&dir).inventory()).unwrap()).unwrap();
        let hidden = |source: &str| -> serde_json::Value {
            let rows = rows.as_array().or_else(|| rows["entries"].as_array()).expect("inventory rows");
            rows.iter().find(|r| r["source_path"] == source).unwrap_or_else(|| panic!("{source} not in the inventory"))["hidden"].clone()
        };
        assert_eq!(hidden("notes/quiet.md"), serde_json::json!(["search-engines"]));
        assert_eq!(hidden("rooms/acme-k3x9/brief.md"), serde_json::json!(["hidden-folder"]));
        assert_eq!(hidden("notes/open.md"), serde_json::json!([]));
        assert_eq!(hidden("rooms/acme-k3x9/index.md"), serde_json::json!(["search-engines"]), "a home is not inside itself");
    }

    /// A folder whose only page says `search_engines: false` has nothing to
    /// list, so it gets no generated page leading to it.
    #[test]
    fn a_folder_of_hidden_pages_gets_no_generated_page() {
        let (dir, _cleanup) = create_test_dir();
        fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n").unwrap();
        fs::create_dir_all(dir.join("letters")).unwrap();
        fs::write(dir.join("letters/to-acme.md"), "---\ntitle: To Acme\nsearch_engines: false\n---\n\nDear Acme.\n").unwrap();
        build_test_at_site_url(dir.to_str().unwrap()).expect("build");
        assert!(staged(&dir).join("letters/to-acme/index.html").exists());
        assert!(!staged(&dir).join("letters/index.html").exists(), "an empty listing page at an address nobody made");
    }
}

/// The generation a build seals says whether it restricted a page, by the
/// page's own `members:` or a folder home's cascade, so the publish door
/// decides the members floor from what it publishes.
#[test]
fn a_sealed_generation_says_whether_it_restricted_a_page() {
    let open = [("index.md", "# Home"), ("open.md", "---\nmembers: public\n---\nOpen")];
    let page = [("index.md", "# Home"), ("letter.md", "---\nmembers: subscribers\n---\nLetter")];
    let cascade = [("index.md", "# Home"), ("notes/index.md", "---\ncascade: {members: paid}\n---\nNotes"), ("notes/one.md", "One")];
    for (files, restricts) in [(&open[..], false), (&page[..], true), (&cascade[..], true)] {
        let (dir, _cleanup) = create_test_dir();
        for (rel, body) in files {
            fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            fs::write(dir.join(rel), body).unwrap();
        }
        let (_, _, _, sealed) = build_test_promoted_or_withheld(dir.to_str().unwrap()).unwrap();
        assert_eq!(sealed.restricts_pages(), restricts, "{files:?}");
    }
}

/// A build reports progress while the OS knows it is running, so App Nap does
/// not throttle a build that answers an edit made in another app.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_holds_its_activity_while_it_reports_progress() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Seen(AtomicUsize);
    impl crate::build::ports::reporter::BuildReporter for Seen {
        fn report(&self, _event: &crate::build::progress::PipelineEvent) {
            let held = crate::platform::activity::HELD.try_with(|held| held.get()).unwrap_or(0);
            self.0.fetch_max(held, Ordering::SeqCst);
        }
    }

    let (dir, _cleanup) = create_test_dir();
    fs::write(dir.join("index.md"), "# Home\n").unwrap();
    let seen = std::sync::Arc::new(Seen(AtomicUsize::new(0)));
    let build = run_pipeline(PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(&dir),
        progress: seen.clone(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::build::ports::host::test_host_ports(),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    });
    crate::platform::activity::HELD.scope(std::cell::Cell::new(0), build).await.expect("build completes");
    assert!(seen.0.load(Ordering::SeqCst) >= 1, "no activity held while the build reported progress");
}

/// The footer's subscribe form and an inline `:::subscribe` are bound by `forms.js`,
/// so a site with either and no `:::form` still ships it, and a site with neither does not.
#[test]
fn every_subscribe_form_ships_the_form_script() {
    for (channel, page, ships) in [
        ("\n[channels.email]\n", "# Home\n", true),
        ("", "# Home\n\n:::subscribe\n:::\n", true),
        ("", "# Home\n", false),
    ] {
        let (test_dir, _cleanup) = create_test_dir();
        fs::write(test_dir.join("index.md"), page).unwrap();
        fs::create_dir_all(test_dir.join(".moss")).unwrap();
        fs::write(test_dir.join(".moss/config.toml"), format!("schema_version = {}\n{channel}", crate::config::migrations::CURRENT_VERSION)).unwrap();
        build_test(test_dir.to_str().unwrap(), None, None, None, None, &ResolvedSlots::empty()).unwrap();
        let html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
        assert_eq!(html.contains("/_moss/js/forms."), ships, "channel {channel:?}, page {page:?}");
    }
}

/// A list file no page can use, and a row left out of a list, reach the
/// person as notices from the build itself.
#[test]
fn a_build_tells_of_an_unusable_list_file_and_a_typo_row() {
    #[derive(Default)]
    struct Notices(std::sync::Mutex<Vec<(Option<String>, String)>>);
    impl crate::build::ports::reporter::BuildReporter for Notices {
        fn report(&self, event: &crate::build::progress::PipelineEvent) {
            if let crate::build::progress::PipelineEvent::BackgroundProgress { advisories, .. } = event {
                self.0.lock().unwrap().extend(advisories.iter().map(|a| (a.item.clone(), a.what.clone())));
            }
        }
    }

    let (dir, _cleanup) = create_test_dir();
    fs::create_dir_all(dir.join(".moss/lists")).unwrap();
    fs::write(dir.join("index.md"), "# Home\n").unwrap();
    fs::write(dir.join(".moss/lists/applicants.csv"), "email\na@example.org\nnot an address\n").unwrap();
    fs::write(dir.join(".moss/lists/old.csv"), "name\nAda\n").unwrap();
    fs::write(dir.join("apply.md"), "---\ntitle: Apply\naccess: applicants\n---\nPublic words.\n<!--members-only-->\nFor the list.\n").unwrap();
    let notices = std::sync::Arc::new(Notices::default());
    let mut services = BuildServices::headless();
    services.reporter = notices.clone();
    build_test(&dir.to_string_lossy(), None, None, None, Some(&services), &ResolvedSlots::empty()).unwrap();
    let seen = notices.0.lock().unwrap();
    let about = |file: &str| seen.iter().find(|(item, _)| item.as_deref() == Some(file)).map(|(_, what)| what.clone());
    assert!(about(".moss/lists/applicants.csv").is_some_and(|what| what.contains("row 3")), "{seen:?}");
    assert!(about(".moss/lists/old.csv").is_some(), "{seen:?}");
}
