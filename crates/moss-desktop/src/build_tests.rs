
/// The keystore lives under `.moss/keys/` and MUST be gitignored — that is
/// the entire reason moss holds plugin key bytes instead of the plugin (a
/// key in a committed, pushed repo is a leaked permanent site identity).
/// Couples the storage location to the gitignore so neither drifts.
#[test]
fn keystore_dir_is_gitignored() {
    let needle = format!("{}/", crate::identity::keystore::KEYS_DIRNAME);
    assert!(
        moss_build::moss_paths::moss_gitignore()
            .lines()
            .any(|l| l == needle),
        "moss_gitignore() must contain {needle:?}; keystore secrets would otherwise be committed"
    );
}
use super::*;
use crate::types::content::FileInfo;
use crate::types::content::SiteHashes;
use crate::types::events::FileChangeEvent;
use scan::scan::detect_homepage_file;
// Inherited from the parent module's private imports before the move into
// moss-build; explicit now that `super` is the cross-crate shim.
use crate::plugins::{ProcessContext, ProjectInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Cache keys for a test build.
///
/// A fixed builder fingerprint and no plugins: tests assert on what a build
/// emits, and a real fingerprint (a stat of the test binary) would differ
/// between runs for reasons no assertion is about.
fn test_cache_keys() -> crate::build::ports::CacheKeyInputs {
    crate::build::ports::CacheKeyInputs {
        builder: "test-builder-fingerprint".to_string(),
    }
}


// ── Post-seal asset diff ────────────────────────────────
// diff_settled_assets drives the AssetsSettled sweep: which image/video
// variants are new-or-changed vs the previous manifest, so the preview
// swaps LQIP → real variant.
fn hashes_with(files: &[(&str, &str)], image_outputs: &[&str]) -> crate::types::content::SiteHashes {
    let mut h = crate::types::content::SiteHashes::default();
    for (p, hash) in files {
        h.files
            .insert(p.to_string(), crate::types::content::file_entry(hash));
    }
    for p in image_outputs {
        h.image_outputs.insert(p.to_string());
    }
    h
}

#[test]
fn diff_settled_assets_reports_newly_materialized_webp() {
    // Previous build had no webp; the seal now has assets/pic.webp in both
    // image_outputs AND files (manifest mirrors variants into files).
    use crate::build::progress::SettledAsset;
    let prev = hashes_with(&[("index.html", "aaa")], &[]);
    let sealed = hashes_with(
        &[("index.html", "aaa"), ("assets/pic.webp", "w1")],
        &["assets/pic.webp"],
    );
    assert_eq!(
        diff_settled_assets(&prev, &sealed),
        vec![SettledAsset {
            path: "assets/pic.webp".to_string(),
            asset_type: "image".to_string()
        }]
    );
}

#[test]
fn diff_settled_assets_empty_when_variant_unchanged() {
    // Same webp, same hash in both → nothing to swap (identical re-encode /
    // pure text edit elsewhere). Preserves the no-op-when-nothing-changed
    // contract so AssetsSettled is not emitted.
    let prev = hashes_with(&[("assets/pic.webp", "w1")], &["assets/pic.webp"]);
    let sealed = hashes_with(&[("assets/pic.webp", "w1")], &["assets/pic.webp"]);
    assert!(diff_settled_assets(&prev, &sealed).is_empty());
}

#[test]
fn diff_settled_assets_reports_reencoded_variant_by_hash() {
    // Same variant path, DIFFERENT bytes (source edited in place) → detected
    // via the content hash in files, not just add/remove of the set entry.
    use crate::build::progress::SettledAsset;
    let prev = hashes_with(&[("assets/pic.webp", "w1")], &["assets/pic.webp"]);
    let sealed = hashes_with(&[("assets/pic.webp", "w2")], &["assets/pic.webp"]);
    assert_eq!(
        diff_settled_assets(&prev, &sealed),
        vec![SettledAsset {
            path: "assets/pic.webp".to_string(),
            asset_type: "image".to_string()
        }]
    );
}

#[test]
fn diff_settled_assets_tags_type_from_bucket() {
    // Types come from the manifest bucket, not a frontend extension guess:
    // image_outputs → "image"; video_outputs → "video", except the poster
    // frame (.thumb.jpg) → "thumbnail".
    use crate::build::progress::SettledAsset;
    let prev = crate::types::content::SiteHashes::default();
    let mut sealed = crate::types::content::SiteHashes::default();
    for (p, h) in [
        ("assets/pic.webp", "w1"),
        ("videos/clip.mp4", "v1"),
        ("videos/clip.thumb.jpg", "t1"),
    ] {
        sealed
            .files
            .insert(p.to_string(), crate::types::content::file_entry(h));
    }
    sealed.image_outputs.insert("assets/pic.webp".to_string());
    sealed.video_outputs.insert("videos/clip.mp4".to_string());
    sealed
        .video_outputs
        .insert("videos/clip.thumb.jpg".to_string());
    assert_eq!(
        diff_settled_assets(&prev, &sealed),
        vec![
            SettledAsset {
                path: "assets/pic.webp".to_string(),
                asset_type: "image".to_string()
            },
            SettledAsset {
                path: "videos/clip.mp4".to_string(),
                asset_type: "video".to_string()
            },
            SettledAsset {
                path: "videos/clip.thumb.jpg".to_string(),
                asset_type: "thumbnail".to_string()
            },
        ]
    );
}

/// Feature 1: Content Analysis - Homepage Detection
/// Tests the core logic for identifying the main page of a website
#[test]
fn test_content_analysis_homepage_detection() {
    // Test priority order: index.md > index.pages > index.docx > README.md
    let files = vec![
        FileInfo {
            path: "about.md".to_string(),
            file_type: "md".to_string(),
            size: 100,
            modified: None,
        },
        FileInfo {
            path: "README.md".to_string(),
            file_type: "md".to_string(),
            size: 200,
            modified: None,
        },
        FileInfo {
            path: "index.md".to_string(),
            file_type: "md".to_string(),
            size: 150,
            modified: None,
        },
    ];

    let result = detect_homepage_file(&files);
    assert_eq!(
        result,
        Some("index.md".to_string()),
        "Should prioritize index.md over README.md"
    );

    // Test fallback to README.md when no index files exist
    let files_no_index = vec![
        FileInfo {
            path: "about.md".to_string(),
            file_type: "md".to_string(),
            size: 100,
            modified: None,
        },
        FileInfo {
            path: "README.md".to_string(),
            file_type: "md".to_string(),
            size: 200,
            modified: None,
        },
    ];

    let result = detect_homepage_file(&files_no_index);
    assert_eq!(
        result,
        Some("README.md".to_string()),
        "Should fallback to README.md"
    );
}

/// Feature 5: FileChangeEvent Creation and Processing
/// Tests the FileChangeEvent struct
#[test]
fn test_file_change_event_creation() {
    // Test empty FileChangeEvent
    let empty_event = FileChangeEvent::new();
    assert!(
        empty_event.deleted_paths.is_none(),
        "Should have no deleted paths"
    );
    assert!(
        empty_event.moved_output_paths.is_none(),
        "Should have no renamed paths"
    );
}

// ===========================================================================
// Unified CLI/GUI Code Path Tests
// These tests verify that CLI and GUI use the same build logic
// ===========================================================================

/// Test: CLI uses same staging pattern as GUI
/// Verifies that build_sync uses build with staging
#[test]
fn test_cli_uses_staging_pattern() {
    // Create temp dir with a non-hidden name to avoid is_excluded_folder filtering
    // (folders starting with . are excluded from scanning)
    let system_temp = std::env::temp_dir();
    let test_dir = system_temp.join(format!("moss_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&test_dir).unwrap();

    // Clean up on drop
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(test_dir.clone());

    std::fs::write(test_dir.join("index.md"), "# Hello\nThis is a test.").unwrap();

    let result = build_sync(
        &test_dir.to_string_lossy(),
        false, // Don't auto-serve - just build
    );

    assert!(result.is_ok(), "Build failed: {:?}", result);

    // Verify site was generated (staging/ is the sole build output)
    assert!(
        moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be generated in staging/"
    );

    // Staging directory persists for mtime/size cache optimization
    assert!(
        moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().exists(),
        "Staging directory should persist after build"
    );
}

/// Helper to create a test directory with a non-hidden name
/// (folders starting with . are excluded from scanning)
fn create_test_dir() -> (std::path::PathBuf, impl Drop) {
    let system_temp = std::env::temp_dir();
    let test_dir = system_temp.join(format!("moss_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&test_dir).unwrap();

    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    (test_dir.clone(), Cleanup(test_dir))
}

/// Test: Build succeeds independently of server
/// Verifies that build runs and succeeds even when server is not started
#[test]
fn test_build_independent_of_server() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Test\nContent here.").unwrap();

    // Build without server (auto_serve = false)
    let result = build_sync(&test_dir.to_string_lossy(), false);

    assert!(result.is_ok(), "Build should succeed without server");
    assert!(
        moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "Site should be generated in staging/"
    );
}

/// Test: Empty folder path returns error
#[test]
fn test_empty_path_error() {
    let result = build_sync("", false);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Empty"));
}

/// Test: Folder with no content succeeds (allows file watcher to start)
///
/// Empty folders should NOT return an error because:
/// 1. process plugins may download content in the background
/// 2. File watcher needs to start to detect when content arrives
/// 3. Frontend shows placeholder based on is_empty in progress update
#[test]
fn test_empty_folder_succeeds_for_file_watching() {
    let (test_dir, _cleanup) = create_test_dir();

    // Create empty folder (no markdown files)
    let result = build_sync(&test_dir.to_string_lossy(), false);

    // Should succeed so file watcher can start
    assert!(result.is_ok(), "Empty folder should succeed: {:?}", result);

    // The .moss directory should exist (created by the build)
    assert!(
        test_dir.join(".moss").exists(),
        ".moss directory should be created by the build"
    );
}

/// Test: Empty folder allows file watcher to detect new content
///
/// This is the critical use case: plugins download content after build starts,
/// and file watcher detects the new files and triggers rebuild.
#[test]
fn test_empty_folder_then_content_added() {
    let (test_dir, _cleanup) = create_test_dir();

    // Step 1: Build with empty folder - should succeed
    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Empty folder build should succeed");

    // Step 2: Simulate plugin adding content
    std::fs::write(test_dir.join("index.md"), "# Downloaded Content").unwrap();

    // Clear previous build output to force full rebuild (staging/ is the output)
    let _ = std::fs::remove_dir_all(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir());

    // Step 3: Rebuild - should now generate content
    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Rebuild with content should succeed");

    // Verify content was generated (in staging/)
    assert!(
        moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be generated after content added"
    );
}

/// Test: build works with standalone SiteDirectoryState
/// Verifies the core build function can operate without Tauri.
///
/// Runs as `#[test]` because `pipeline::run` (via
/// `build_inner`) had a no-tokio-runtime fallback that ran background
/// work synchronously. That fallback is gone — the function now requires
/// a tokio runtime. Migrated to `#[tokio::test]`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_build_standalone() {
    use crate::types::runtime::SiteDirectoryState;

    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Standalone Test").unwrap();

    // Use the staging dir as the initial serve target (post-generations: site/ is empty)
    let staging_path = moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir();
    std::fs::create_dir_all(&staging_path).unwrap();
    let site_dir_state = SiteDirectoryState::new(moss_build::moss_paths::Served::of(
        &moss_build::moss_paths::MossPaths::new(&test_dir),
        staging_path.clone(),
    ));

    // Call build directly (same as CLI does)
    let ps = scan::scan::scan_folder(&test_dir.to_string_lossy()).unwrap();
    let result = pipeline::run(
        &VaultRoot::resolve(&test_dir),
        Some(&site_dir_state),
        None,
        &crate::build::ports::port_of_this_build(None, None),
        None,
        Some(Box::new(|_, _, _, _| {
            Ok(crate::build::enhance::ResolvedSlots::empty())
        })),
        &ps,
        None,
        crate::build::render::IncrementalGates::default(),
        crate::build::feeds::search_lane::Freshness::Now,
        &test_cache_keys(),
    );

    assert!(
        result.is_ok(),
        "build failed: {}",
        result.as_ref().err().map_or("", |e| e.message())
    );
    let pipeline::PipelineRunOutput {
        is_empty,
        bg_handle: _handle,
        home_ready,
        unresolved_inputs,
        ..
    } = result.unwrap();
    assert!(!is_empty, "Site should not be empty");
    assert!(unresolved_inputs.is_empty(), "Local fixture inputs must all be ready");
    // The build-driven cloud gate: a build that emitted index.html reports the
    // home page as viewable, so the frontend never shows the waiting screen.
    assert!(home_ready, "A build that emitted index.html must report home_ready");
    assert!(
        moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should be generated by build (in staging/)"
    );
}

// ===========================================================================
// Before Build Hook Tests
// ===========================================================================

/// Test: ProcessContext can be correctly constructed from ProjectStructure
#[test]
fn test_process_context_creation() {
    let context = ProcessContext {
        project_path: "/test/path".to_string(),
        moss_dir: "/test/path/.moss".to_string(),
        project_info: ProjectInfo {
            total_files: 5,
            homepage_file: Some("index.md".to_string()),
            folder_name: None,
            site_name: Some("Test Site".to_string()),
            lang: "en".into(),
        },
        config: HashMap::new(),
        site_config: Default::default(),
        trigger: crate::plugins::TriggerContext::Background,
    };

    assert_eq!(context.project_path, "/test/path");
    assert_eq!(context.moss_dir, "/test/path/.moss");
    assert_eq!(context.project_info.total_files, 5);
    assert_eq!(
        context.project_info.homepage_file,
        Some("index.md".to_string())
    );
}

// ===========================================================================
// resolve_site_name Tests
// ===========================================================================

/// Test: resolve_site_name extracts title from frontmatter
#[test]
fn test_resolve_site_name_from_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(
        &index_path,
        "---\ntitle: My Blog\n---\n# Heading\n\nContent",
    )
    .unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    assert_eq!(result, Some("My Blog".to_string()));
}

/// Test: resolve_site_name extracts quoted title from frontmatter
#[test]
fn test_resolve_site_name_quoted_title() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(&index_path, "---\ntitle: \"Quoted Title\"\n---\n\nContent").unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    assert_eq!(result, Some("Quoted Title".to_string()));
}

/// Test: resolve_site_name extracts single-quoted title from frontmatter
#[test]
fn test_resolve_site_name_single_quoted_title() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(&index_path, "---\ntitle: 'Single Quoted'\n---\n\nContent").unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    assert_eq!(result, Some("Single Quoted".to_string()));
}

/// Test: with no frontmatter title, an index home falls back to the FOLDER
/// name — NOT the body `# H1`. moss never sources a title from body content
/// (Obsidian-match); an `extract_h1_heading` fallback that
/// returned "My Site" here would be a duplicate title source.
#[test]
fn test_resolve_site_name_index_no_title_uses_folder_not_h1() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(&index_path, "# My Site\n\nSome content").unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(result, Some(expected));
}

/// Test: resolve_site_name falls back to folder name when no title found
#[test]
fn test_resolve_site_name_folder_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(&index_path, "Just some content without a title").unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    // Should fall back to the temp dir's folder name
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(result, Some(expected));
}

/// Test: resolve_site_name falls back to folder name when no homepage file
#[test]
fn test_resolve_site_name_no_homepage() {
    let dir = tempfile::tempdir().unwrap();
    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), None);
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(result, Some(expected));
}

/// Test: resolve_site_name falls back to folder name when homepage file doesn't exist
#[test]
fn test_resolve_site_name_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("nonexistent.md"));
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(result, Some(expected));
}

/// Test: an empty frontmatter title on an index home falls through to the
/// FOLDER name (not the body `# H1`) — see the no-body-title rule above.
#[test]
fn test_resolve_site_name_empty_frontmatter_title() {
    let dir = tempfile::tempdir().unwrap();
    let index_path = dir.path().join("index.md");
    std::fs::write(&index_path, "---\ntitle: \n---\n# Fallback Heading\n").unwrap();

    let result = resolve_site_name(&VaultRoot::resolve(dir.path()), Some("index.md"));
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(result, Some(expected));
}

/// Test: spawn_process_hooks is synchronous (returns immediately)
/// This is a compile-time check - the function signature ensures non-blocking behavior
#[test]
fn test_spawn_process_hooks_is_sync() {
    // Verify the function signature is synchronous (no async, hands back a
    // handle the caller may await). Compile-time check: if it compiles, the
    // contract is satisfied.
    fn _assert_sync_fn<
        F: Fn(
            &str,
            std::sync::Arc<crate::plugins::manager::ManagerCache>,
            &dyn crate::build::ports::spawner::Spawner,
            ProjectInfo,
            crate::plugins::TriggerContext,
        ) -> crate::build::ports::spawner::Joining,
    >(
        _: F,
    ) {
    }
    // This would fail to build if spawn_process_hooks was async
    _assert_sync_fn(spawn_process_hooks);
}

// ===========================================================================
// Design Invariant Tests
// ===========================================================================

/// INVARIANT: build_sync() must work headlessly with crate::build::null_sink(),
/// PluginMode::Skip, app: None. If these were wrong, it would panic/hang.
/// Guards: Headless config construction correctness.
#[test]
fn test_build_sync_config_is_headless_skip_null() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Hello").unwrap();
    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(
        result.is_ok(),
        "build_sync must work headlessly: {:?}",
        result
    );
    let msg = result.unwrap();
    assert!(
        !msg.contains("Preview server"),
        "build_sync(auto_serve=false) must not start server"
    );
}

/// INVARIANT: PluginMode::Blocking with app=None must not panic or hang.
/// Guards: Pipeline gracefully handles Blocking mode without AppHandle.
#[test]
fn test_blocking_mode_no_app_graceful() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Test").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let result = rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&test_dir),
        progress: crate::build::null_sink(),
        plugins: PluginMode::Blocking,
        watch: false,
        start_server: false,
        host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
        trigger: crate::build::BuildTrigger::Full, reason: None,
        exits_after_build: false, // hermetic test, no link-meta network
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
    assert!(
        result.is_ok(),
        "Blocking with no app must not crash: {:?}",
        result
    );
    assert!(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
}

/// INVARIANT: PluginMode::NonBlocking with app=None must not hang or crash.
/// Guards: Pipeline gracefully handles NonBlocking mode without AppHandle.
#[test]
fn test_nonblocking_mode_no_app_graceful() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Test").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let result = rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&test_dir),
        progress: crate::build::null_sink(),
        plugins: PluginMode::NonBlocking,
        watch: false,
        start_server: false,
        host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
        trigger: crate::build::BuildTrigger::Full, reason: None,
        exits_after_build: false, // hermetic test, no link-meta network
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
    assert!(
        result.is_ok(),
        "NonBlocking with no app must not crash: {:?}",
        result
    );
    assert!(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html").exists());
}

/// INVARIANT: All PluginMode variants with app=None produce identical output.
/// Guards: Config-driven behavior - mode affects hooks, not build output.
#[test]
fn test_all_plugin_modes_produce_identical_output_without_app() {
    let modes = vec![
        ("Skip", PluginMode::Skip),
        ("Blocking", PluginMode::Blocking),
        ("NonBlocking", PluginMode::NonBlocking),
        ("SlotsOnly", PluginMode::SlotsOnly),
    ];
    let mut outputs: Vec<(String, Vec<String>)> = Vec::new();

    for (name, mode) in modes {
        let (test_dir, _cleanup) = create_test_dir();
        // Stable `title:` so the homepage OG-card hash is deterministic
        // regardless of the per-iteration temp-dir name. Titles resolve
        // `title:` -> filename (folder name), never from body content, so
        // without an explicit title the OG hash would differ between
        // differently-named temp dirs and this invariant would falsely fail.
        std::fs::write(
            test_dir.join("index.md"),
            "---\ntitle: Plugin Mode Test\n---\n# Plugin Mode Test\nContent.",
        )
        .unwrap();
        std::fs::write(test_dir.join("about.md"), "# About\nMore content.").unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(run_pipeline(PipelineConfig {
            root: VaultRoot::resolve(&test_dir),
            progress: crate::build::null_sink(),
            plugins: mode,
            watch: false,
            start_server: false,
            host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
            trigger: crate::build::BuildTrigger::Full, reason: None,
            // Awaits the background media phase, so the OG card is written
            // before the snapshot (a long-lived runtime joins it at the seal,
            // after `run_pipeline` returns). No URLs, so no network.
            exits_after_build: true,
            site_url_override: None,
            admission_epoch: None,
            server_port: None,
            live_port: None,
            rename_pairs: Vec::new(),
        }));
        assert!(result.is_ok(), "{} mode failed: {:?}", name, result);

        let staging_dir = moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir();
        let mut files: Vec<String> = Vec::new();
        fn collect(dir: &std::path::Path, prefix: &str, out: &mut Vec<String>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let rel = format!("{}{}", prefix, entry.file_name().to_string_lossy());
                    if path.is_dir() {
                        collect(&path, &format!("{}/", rel), out);
                    } else {
                        out.push(rel);
                    }
                }
            }
        }
        collect(&staging_dir, "", &mut files);
        files.sort();
        assert!(
            !files.iter().any(|f| f.contains(".pending.")),
            "{name}: a write was still in flight when the build returned: {files:?}"
        );
        let og_refs: Vec<String> = files
            .iter()
            .filter(|f| f.ends_with(".html"))
            .flat_map(|f| {
                let html = std::fs::read_to_string(staging_dir.join(f)).unwrap();
                html.match_indices("/_moss/og/")
                    .map(|(at, _)| html[at + 1..].split(['"', '\'', ' ', '?']).next().unwrap().to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(!og_refs.is_empty(), "{name}: the titled homepage references a share card");
        for og in &og_refs {
            assert!(files.contains(og), "{name}: {og} is referenced but not in staging: {files:?}");
        }
        outputs.push((name.to_string(), files));
    }

    // All modes should produce the same file set
    let (first_name, first_files) = &outputs[0];
    for (name, files) in &outputs[1..] {
        assert_eq!(
            first_files, files,
            "INVARIANT: {} and {} must produce identical file sets (no plugins configured)",
            first_name, name
        );
    }
}

/// INVARIANT: build_with_options(wait_plugins=true) correctly maps to Blocking.
/// Guards: Config construction maps wait_plugins flag to PluginMode.
#[test]
fn test_wait_plugins_true_uses_blocking_mode() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Test").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let result = rt.block_on(build_with_options(
        &test_dir.to_string_lossy(),
        false,
        None,
        None,
        true,  // wait_plugins -> PluginMode::Blocking
        false, // no_plugins
        None,  // site_url_override
        false, // not the CLI
    ));
    assert!(
        result.is_ok(),
        "Blocking mode via build_with_options: {:?}",
        result
    );
}

/// INVARIANT: build_with_options(wait_plugins=false) correctly maps to NonBlocking.
/// Guards: Config construction maps wait_plugins flag to PluginMode.
#[test]
fn test_wait_plugins_false_uses_nonblocking_mode() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Test").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let result = rt.block_on(build_with_options(
        &test_dir.to_string_lossy(),
        false,
        None,
        None,
        false, // wait_plugins -> PluginMode::NonBlocking
        false, // no_plugins
        None,  // site_url_override
        false, // not the CLI
    ));
    assert!(
        result.is_ok(),
        "NonBlocking mode via build_with_options: {:?}",
        result
    );
}

/// INVARIANT: crate::build::null_sink() and crate::build::stdout_sink() produce identical build output.
/// Guards: Pipeline behavior is independent of progress sink.
#[test]
fn test_progress_sink_does_not_affect_output() {
    // Stable `title:` so the homepage OG-card hash is deterministic
    // across the two differently-named temp dirs. Titles resolve
    // `title:` -> filename (folder name), never from body content, so
    // without an explicit title the two builds would hash different
    // folder names into different OG png filenames and the file lists
    // would falsely diverge.
    let index_md = "---\ntitle: Sink Test\n---\n# Sink Test\nContent here.";

    // Build 1: Null sink (via build_sync)
    let (dir1, _c1) = create_test_dir();
    std::fs::write(dir1.join("index.md"), index_md).unwrap();
    let r1 = build_sync(&dir1.to_string_lossy(), false);
    assert!(r1.is_ok());

    // Build 2: Stdout sink (via run_pipeline directly)
    let (dir2, _c2) = create_test_dir();
    std::fs::write(dir2.join("index.md"), index_md).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r2 = rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&dir2),
        progress: crate::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::events::host_ports(None, &dir2.to_string_lossy()),
        trigger: crate::build::BuildTrigger::Full, reason: None,
        // exits_after_build: true so this build awaits the background
        // asset-copy phase synchronously before returning (the line ~1172
        // branch), matching build 1's `build_sync` path. Without it, the
        // background phase is fire-and-forget (line ~1168): on a fast host
        // it usually completes before `file_list` runs, but on a slower /
        // differently-scheduled host (e.g. Windows CI) it does not, and the
        // file lists diverge non-deterministically. Still hermetic: the page
        // links nowhere, so no link card is fetched.
        exits_after_build: true,
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
    assert!(r2.is_ok());

    // Both should produce identical file structures
    fn file_list(dir: &std::path::Path) -> Vec<String> {
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, prefix: &str, out: &mut Vec<String>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let rel = format!("{}{}", prefix, entry.file_name().to_string_lossy());
                    if path.is_dir() {
                        walk(&path, &format!("{}/", rel), out);
                    } else {
                        out.push(rel);
                    }
                }
            }
        }
        walk(dir, "", &mut files);
        files.sort();
        files
    }
    // staging/ is the sole build output
    let files1 = file_list(&moss_build::moss_paths::MossPaths::new(&dir1).staging_dir());
    let files2 = file_list(&moss_build::moss_paths::MossPaths::new(&dir2).staging_dir());
    assert_eq!(
        files1, files2,
        "INVARIANT: Null and Stdout sinks must produce identical output"
    );
}

/// INVARIANT: run_pipeline() must not block async worker threads.
/// Guards: pipeline::run() does CPU-heavy SHA-256 hashing and
/// blocking file I/O. Without spawn_blocking, these operations starve the
/// Tokio async runtime (e.g. Axum preview server stops responding).
///
/// This test uses a single-threaded Tokio runtime to prove the point:
/// with only 1 async worker thread, if build() runs synchronously on it,
/// no other async task can make progress. With spawn_blocking, the build
/// moves to the blocking thread pool, freeing the async worker.
#[test]
fn test_run_pipeline_does_not_block_async_runtime() {
    let (test_dir, _cleanup) = create_test_dir();
    // Create enough files to make the build non-trivial
    for i in 0..20 {
        std::fs::write(
            test_dir.join(format!("page{}.md", i)),
            format!(
                "---\ntitle: \"Page {}\"\n---\n\n# Page {}\n\nContent for page {}.",
                i, i, i
            ),
        )
        .unwrap();
    }

    // Single async worker thread: if build() blocks it, no other async
    // task can run. spawn_blocking moves work to the blocking pool,
    // freeing the worker for the probe task.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        // Spawn a probe that sleeps asynchronously. If the single worker
        // is blocked by a synchronous build, the probe will never complete
        // within the timeout.
        let probe = tokio::spawn(async {
            for _ in 0..5 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            true
        });

        // Run the pipeline concurrently with the probe
        let build = run_pipeline(PipelineConfig {
            root: VaultRoot::resolve(&test_dir),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
            trigger: crate::build::BuildTrigger::Full, reason: None,
            exits_after_build: false, // hermetic test
            site_url_override: None,
            admission_epoch: None,
            server_port: None,
            live_port: None,
            rename_pairs: Vec::new(),
        });

        let (build_result, probe_result) = tokio::join!(build, probe);

        assert!(
            build_result.is_ok(),
            "Build should succeed: {:?}",
            build_result
        );
        assert!(probe_result.is_ok(), "Probe task should not panic");
        assert!(
            probe_result.unwrap(),
            "INVARIANT: async runtime must stay responsive during build"
        );
    });
}

// --- Article map loading (deduplicated) ---

#[test]
fn test_load_article_map_extracts_review_articles() {
    let tmp = tempfile::TempDir::new().unwrap();
    let map_path = tmp.path().join("article-map.json");
    std::fs::write(
        &map_path,
        r#"{"articles":{"/posts/review/":{
                "uid":"abc123",
                "title":"Book Review",
                "frontmatter":{"review_of":"https://neodb.social/book/xyz","rating":4}
            },"/posts/other/":{
                "uid":"def456",
                "title":"Other Post",
                "frontmatter":{}
            }}}"#,
    )
    .unwrap();
    let article_map = load_article_map_for_features(&map_path);
    let review_articles: Vec<_> = article_map
        .iter()
        .filter_map(|(uid, info)| {
            info.review_of
                .as_ref()
                .map(|r| (uid.clone(), r.clone(), info.rating))
        })
        .collect();
    assert_eq!(review_articles.len(), 1);
    assert_eq!(review_articles[0].0, "abc123");
    assert_eq!(review_articles[0].1, "https://neodb.social/book/xyz");
    assert_eq!(review_articles[0].2, Some(4));
}

#[test]
fn test_load_article_map_extracts_comment_articles() {
    let tmp = tempfile::TempDir::new().unwrap();
    let map_path = tmp.path().join("article-map.json");
    std::fs::write(
        &map_path,
        r#"{"articles":{"/posts/hello/":{
                "uid":"abc123",
                "title":"Hello"
            },"/posts/world/":{
                "uid":"def456",
                "title":"World"
            }}}"#,
    )
    .unwrap();
    let article_map = load_article_map_for_features(&map_path);
    let comment_articles: Vec<_> = article_map
        .iter()
        .map(|(uid, info)| (uid.clone(), info.url_path.clone()))
        .collect();
    assert_eq!(comment_articles.len(), 2);
}

#[test]
fn test_load_article_map_missing_file() {
    let result = load_article_map_for_features(Path::new("/nonexistent/article-map.json"));
    assert!(result.is_empty());
}

#[test]
fn test_quick_detect_homepage_with_index_md() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.md"), "# Hello").unwrap();
    std::fs::write(dir.path().join("about.md"), "# About").unwrap();
    let result = quick_detect_homepage(&VaultRoot::resolve(dir.path()));
    assert_eq!(result, Some("index.md".to_string()));
}

#[test]
fn test_quick_detect_homepage_empty_dir() {
    let dir = tempfile::tempdir().unwrap();
    let result = quick_detect_homepage(&VaultRoot::resolve(dir.path()));
    assert!(result.is_none());
}

#[test]
fn test_quick_detect_homepage_nonexistent_dir() {
    let result = quick_detect_homepage(&VaultRoot::resolve("/nonexistent/path/12345"));
    assert!(result.is_none());
}

/// INVARIANT: a build never writes `[site] lang`. The site's language is
/// derived state, so the build records it as the ROOT audience (scope `""`) of
/// `.moss/build.nosync/site-languages.json`; `.moss/config.toml` records only what the
/// author typed.
///
/// It replaces four tests that each asserted one branch of the write that no
/// longer exists. Non-tautological in both directions: restore the persistence
/// and the config gains `lang = "zh-hans"`; drop the root audience from the
/// artifact and the second assertion fails.
#[test]
fn test_build_derives_site_lang_without_writing_it_to_config() {
    let (test_dir, _cleanup) = create_test_dir();

    // A config the author wrote, with no `lang` in it — so "no lang key after
    // the build" is a real observation about a file that exists.
    std::fs::create_dir_all(test_dir.join(".moss")).unwrap();
    std::fs::write(test_dir.join(".moss/config.toml"), "[site]\nname = \"测试\"\n").unwrap();
    std::fs::write(
        test_dir.join("index.md"),
        "---\ntitle: 首页\nuid: h1\n---\n\
             这是一篇关于软件工程和网页开发的博客文章。我们探讨了构建现代应用程序的各种技术与最佳实践。",
    )
    .unwrap();

    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let config_after = std::fs::read_to_string(test_dir.join(".moss/config.toml"))
        .expect("the author's config.toml must still be there");
    assert!(
        !config_after.contains("lang"),
        "a build must not write [site] lang; config.toml is the author's file. Got: {}",
        config_after
    );

    let artifact = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&test_dir).site_languages())
        .expect("every build writes site-languages.json, services installed or not");
    let audiences: Vec<serde_json::Value> = serde_json::from_str(&artifact).unwrap();
    let root = audiences.first().expect("the root audience leads the list");
    assert_eq!(root["scope"].as_str(), Some(""), "root audience first, wire scope empty");
    assert_eq!(
        root["lang"].as_str(),
        Some("zh-hans"),
        "the root audience carries the language the build resolved. Got: {}",
        artifact
    );

    // The two answers must be ONE answer. `<html lang>` is resolved on the
    // render path and the artifact on the slot path, from separate calls to the
    // same resolver — which is how the original bug presented, as English email
    // chrome on a Chinese site. Only a test that reads both can see them
    // disagree; neither resolver unit test can.
    let html = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("the homepage must have rendered");
    // Case-insensitive: the render path emits the canonical BCP-47 tag
    // (`zh-Hans`) into the attribute, the artifact carries moss's own lowercase
    // code. Same language, two spellings — this asserts the language agrees,
    // not the casing.
    assert!(
        html.to_ascii_lowercase().contains("lang=\"zh-hans\""),
        "the rendered page must carry the same language the artifact claims. Got: {}",
        &html[..html.len().min(400)]
    );
}

/// The declared rung, end to end, for a language moss has no interface for.
///
/// Two things the zh-hans test above cannot see, because detection can only
/// ever produce a language moss ships strings for. `[site] lang = " fr "`
/// arrives padded — `Language::from_code` lowercases but does not trim, so an
/// untrimmed code would render English chrome on a declared site AND ride
/// into site-languages.json, where the Matters plugin's `startsWith("zh")`
/// test then failed on a live post. And `<html lang>` would fall back to
/// moss's three-variant UI language, so a French site's artifact said `fr`
/// while its pages said `en` — one fact, two answers, for exactly the language
/// the declared rung exists to serve.
#[test]
fn test_declared_site_lang_is_trimmed_and_reaches_both_answers() {
    let (test_dir, _cleanup) = create_test_dir();

    std::fs::create_dir_all(test_dir.join(".moss")).unwrap();
    std::fs::write(test_dir.join(".moss/config.toml"), "[site]\nlang = \" fr \"\n").unwrap();
    std::fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Accueil\nuid: h1\n---\n\
             Ceci est un article sur le genie logiciel et le developpement web.",
    )
    .unwrap();

    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let artifact = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&test_dir).site_languages())
        .expect("every build writes site-languages.json");
    let audiences: Vec<serde_json::Value> = serde_json::from_str(&artifact).unwrap();
    assert_eq!(
        audiences.first().expect("root audience")["lang"].as_str(),
        Some("fr"),
        "the declared code must reach the artifact trimmed. Got: {}",
        artifact
    );

    let html = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("the homepage must have rendered");
    assert!(
        html.to_ascii_lowercase().contains("lang=\"fr\""),
        "the page must say what the artifact says, even for a language moss has \
         no UI strings for. Got: {}",
        &html[..html.len().min(400)]
    );
}

/// `[site] lang` lands unescaped in `<html lang="...">` on every published
/// page, so it is a trust boundary and not just a preference. It is held by an
/// allowlist (`is_known_language_code`, the same one the per-page rungs use),
/// which closes the injection and `lang="english"` with one rule: a value that
/// is not a language code is not a declaration, so the ladder keeps going.
#[test]
fn test_a_site_lang_that_is_not_a_language_code_is_not_a_declaration() {
    let (test_dir, _cleanup) = create_test_dir();

    std::fs::create_dir_all(test_dir.join(".moss")).unwrap();
    std::fs::write(
        test_dir.join(".moss/config.toml"),
        // A TOML literal string (single quotes) so the fixture's own quotes
        // reach the reader intact rather than through two layers of escaping.
        "[site]\nlang = 'en\" onload=x><script>alert(1)</script><b '\n",
    )
    .unwrap();
    std::fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Home\nuid: h1\n---\n\
             This is an article about software engineering and web development.",
    )
    .unwrap();

    let result = build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let html = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("the homepage must have rendered");
    assert!(
        !html.contains("<script>alert(1)</script>"),
        "a config value must not be able to open a tag in the document head. Got: {}",
        &html[..html.len().min(600)]
    );
    assert!(
        html.contains("lang=\"en\""),
        "and the ladder must carry on to an answer that IS a language code. Got: {}",
        &html[..html.len().min(600)]
    );
}

/// Repo-local temp dir (moss convention: test artifacts live under the repo's
/// `target/test-tmp/`, never `$HOME`/`/tmp`). Falls back to the manifest dir's
/// `../../target/test-tmp` so it works regardless of `CARGO_TARGET_DIR`.
fn repo_temp_dir() -> tempfile::TempDir {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let test_tmp = manifest_dir
        .parent().and_then(std::path::Path::parent)
        .map(|repo| repo.join("target").join("test-tmp"))
        .unwrap_or_else(|| manifest_dir.join("target").join("test-tmp"));
    std::fs::create_dir_all(&test_tmp).unwrap();
    // Non-dot prefix: `TempDir::new_in` defaults to a `.tmpXXXX` name, and
    // moss's scanner excludes hidden (dot-prefixed) paths — a dot-prefixed
    // root makes the whole folder invisible to `scan_folder`.
    tempfile::Builder::new()
        .prefix("moss-test-")
        .tempdir_in(&test_tmp)
        .unwrap()
}

/// `ProjectInfo::from_structure` must report `folder_name` as the vault root's
/// name. This is what lets generator plugins (e.g. Matters) name a
/// generated home self-named (`<folder>.md` + `home: true`) instead of a bare
/// `index.md`. Unicode-safe (e.g. "潮汐").
#[test]
fn test_project_info_takes_folder_name_from_the_resolved_root() {
    let dir = repo_temp_dir();
    let folder = dir.path().join("潮汐");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.md"), "---\ntitle: 首页\n---\n内容").unwrap();

    let path = folder.to_string_lossy().to_string();
    let ps = scan::scan::scan_folder(&path).expect("scan should succeed");
    let pi = ProjectInfo::from_structure(&ps, &VaultRoot::resolve(&path));

    assert_eq!(
        pi.folder_name.as_deref(),
        Some("潮汐"),
        "from_structure must derive folder_name from the project folder basename"
    );
}

// =========================================================================
// Slot-injection manifest hash invariant (production code path)
// =========================================================================

/// INVARIANT: hashes.json must reflect final slot-injected site/ content.
///
/// Slot injection runs before ship_phase and manifest seal. The manifest
/// should therefore contain the same bytes that deploy uploads and preview
/// diffing compares, with raw markers removed even when no slot content is
/// configured.
#[test]
fn test_hashes_json_reflects_final_slot_injected_content() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap();
    let test_tmp = repo_root.join("target").join("test-tmp");
    std::fs::create_dir_all(&test_tmp).unwrap();
    let dir = tempfile::TempDir::new_in(&test_tmp).unwrap();
    let folder = dir.path();

    std::fs::write(
        folder.join("index.md"),
        "---\ntitle: \"Slot Hash Test\"\n---\n\n# Hello\n\nContent.\n",
    )
    .unwrap();

    build_sync(folder.to_str().unwrap(), false).expect("build_sync should succeed");

    // Read the manifest.
    let hashes_path = moss_build::moss_paths::MossPaths::new(&folder).hashes();
    assert!(
        hashes_path.exists(),
        "hashes.json must exist after build_sync"
    );

    let hashes_json = std::fs::read_to_string(&hashes_path).unwrap();
    let site_hashes: crate::types::content::SiteHashes =
        serde_json::from_str(&hashes_json).expect("hashes.json must be valid JSON");

    // staging/ is the sole build output.
    let staging_dir = moss_build::moss_paths::MossPaths::new(&folder).staging_dir();
    assert!(staging_dir.exists(), "staging/ must exist after build_sync");

    // For every HTML file recorded in the manifest, assert that the stored
    // hash matches the deploy-ready bytes (staging/ bytes with data-source-line
    // annotations stripped via apply_transform — same transformation as recorded
    // at slot-injection re-hash time in build_inner).
    let mut checked = 0usize;
    for (rel_path, manifest_entry) in &site_hashes.files {
        if !rel_path.ends_with(".html") {
            continue;
        }
        let abs = staging_dir.join(rel_path);
        if !abs.exists() {
            continue;
        }
        let raw_bytes = std::fs::read(&abs).unwrap();
        // Apply the same transform the build applies before recording the hash.
        // staging/ has data-source-line annotations; the manifest records the
        // stripped deploy-ready bytes, for a site at the root of its host.
        let deploy_bytes = crate::build::ship::apply_transform(
            crate::build::ship::transform_for(rel_path),
            &Default::default(),
            &raw_bytes,
        );
        let computed = format!(
            "100644:{}",
            crate::build::assets::paths::compute_binary_hash(&deploy_bytes)
        );
        assert_eq!(
                *manifest_entry, computed,
                "INVARIANT: hashes.json entry for '{}' must match deploy-ready (stripped) staging/ content.\n\
                 Manifest: {}\n\
                 Actual:   {}\n\
                 This means slot-injected bytes were not registered before manifest seal; \
                 deploy sync and preview diffing would compare stale content.",
                rel_path, manifest_entry, computed
            );
        // Also assert slot markers were removed (injection ran).
        let html = String::from_utf8_lossy(&raw_bytes);
        assert!(
            !html.contains("<!-- slot:body-end -->"),
            "staging/ HTML must not contain raw slot markers after injection: {}",
            rel_path
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "Expected at least one HTML file in the manifest to verify"
    );
}


/// The cache key a real build runs on is the real fingerprint.
///
/// Every in-tree pipeline test injects a literal `CacheKeyInputs`, so nothing
/// else in the suite would notice if `sample_cache_keys` started returning an
/// empty builder string — and `build_parity_test` cannot see it either,
/// because it compares emitted bytes rather than what was reused. Stubbing it
/// silently disables incremental invalidation: "the moss binary changed" stops
/// forcing a re-render.
#[test]
fn sample_cache_keys_reads_the_real_fingerprint() {
    let keys = sample_cache_keys();
    assert!(!keys.builder.is_empty(), "builder fingerprint must not be a stub");
    assert_eq!(
        keys.builder,
        crate::plugins::fingerprint::builder_fingerprint(),
        "must be the process fingerprint, not a literal"
    );
}

/// The deploy plugin's manifest-declared `video_max_size_mb` default must
/// take effect on a fresh project where the user has persisted no config —
/// otherwise the pipeline falls back to the generic 100 MB default and
/// ignores the plugin author's smaller, platform-safe cap.
#[test]
fn deploy_video_max_size_uses_manifest_default_when_unset() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    // Pin the deploy plugin explicitly so discovery's "multiple deploy
    // plugins" guard can't trip on bundled plugins in the temp project.
    let moss_dir = temp_dir.path().join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    std::fs::write(moss_dir.join("config.toml"), "[hooks]\ndeploy = \"mydeploy\"\n").unwrap();

    // Plugin declares a 75 MB cap; nothing is persisted for it.
    let plugin_dir = moss_dir.join("plugins").join("mydeploy");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"mydeploy","version":"1.0.0","entry":"main.js","capabilities":["deploy"],"config":{"video_max_size_mb":75}}"#,
    )
    .unwrap();
    // load_plugin validates the entry file exists.
    std::fs::write(plugin_dir.join("main.js"), "").unwrap();

    assert_eq!(
        deploy_video_max_size_mb(project_path),
        Some(75),
        "unset video_max_size_mb must resolve to the manifest default, not None"
    );
}

/// Resolving the cap is a READ. It runs from the background video worker,
/// so it must not reach `discover_plugins`, whose first act is
/// `ensure_bundled_plugins_installed` — that would let a video conversion
/// silently overwrite the code and manifest of an installed bundled plugin.
#[test]
fn deploy_video_max_size_does_not_install_bundled_plugins() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let moss_dir = temp_dir.path().join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    std::fs::write(moss_dir.join("config.toml"), "[hooks]\ndeploy = \"github\"\n").unwrap();

    // An installed copy of the BUNDLED `github` plugin, older than the one
    // embedded in the binary: an ensure-install would update it in place.
    let plugin_dir = moss_dir.join("plugins").join("github");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"github","version":"0.0.1","entry":"main.bundle.js","capabilities":["deploy"],"config":{"video_max_size_mb":40}}"#,
    )
    .unwrap();
    std::fs::write(plugin_dir.join("main.bundle.js"), "// sentinel\n").unwrap();

    assert_eq!(
        deploy_video_max_size_mb(project_path),
        Some(40),
        "the cap must come from what is installed, not from the embedded bundle"
    );
    assert!(
        std::fs::read_to_string(plugin_dir.join("manifest.json"))
            .unwrap()
            .contains("0.0.1"),
        "reading the cap must not rewrite the installed manifest"
    );
    assert_eq!(
        std::fs::read_to_string(plugin_dir.join("main.bundle.js")).unwrap(),
        "// sentinel\n",
        "reading the cap must not overwrite installed plugin code"
    );
}

/// The cap follows the target the publish actually goes to, not whatever
/// deploy plugin happens to be installed. With no `[hooks].deploy` pinned the
/// site publishes through moss, so an installed plugin's cap must not reach the
/// encoder — the divergence that had a moss-hosted vault encoding every video
/// under GitHub's limit. Reading the cap must also not touch installed plugin
/// code, which the old auto-detect branch did by way of `discover_plugins`.
#[test]
fn an_unpinned_deploy_plugin_does_not_cap_a_moss_hosted_build() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let moss_dir = temp_dir.path().join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    // No [hooks] table at all — nobody chose this plugin.
    std::fs::write(moss_dir.join("config.toml"), "").unwrap();

    let plugin_dir = moss_dir.join("plugins").join("github");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"github","version":"0.0.1","entry":"main.bundle.js","capabilities":["deploy"],"config":{"video_max_size_mb":40}}"#,
    )
    .unwrap();
    std::fs::write(plugin_dir.join("main.bundle.js"), "// sentinel\n").unwrap();

    assert_eq!(
        deploy_video_max_size_mb(project_path),
        None,
        "an installed-but-unchosen plugin must not cap a build that publishes to moss"
    );
    assert_eq!(
        std::fs::read_to_string(plugin_dir.join("main.bundle.js")).unwrap(),
        "// sentinel\n",
        "reading the cap must not overwrite installed plugin code"
    );
}

/// The cap is an *injected* value, and an injected value has a failure mode no
/// unit test of the reader can see: nobody sets it. The video worker would then
/// encode at the generic default on every site whose deploy plugin declares a
/// smaller one, and no output byte would differ on any site without an
/// oversized video — so the suite would stay green and the regression would
/// ship.
///
/// This used to be a grep of `build.rs` for the wiring line, which broke the
/// moment the reader moved and proved nothing about behaviour either way. It
/// now exercises the function that decides the value, including the
/// `--no-plugins` guard that has no other coverage.
#[test]
fn video_cap_is_read_for_a_normal_build_and_skipped_without_plugins() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let moss_dir = temp_dir.path().join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    std::fs::write(moss_dir.join("config.toml"), "[hooks]\ndeploy = \"mydeploy\"\n").unwrap();
    let plugin_dir = moss_dir.join("plugins").join("mydeploy");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"mydeploy","version":"1.0.0","entry":"main.js","capabilities":["deploy"],"config":{"video_max_size_mb":75}}"#,
    )
    .unwrap();
    std::fs::write(plugin_dir.join("main.js"), "").unwrap();

    assert_eq!(
        video_cap_for_build(false, project_path),
        Some(75),
        "a normal build must be handed the deploy plugin's cap"
    );
    assert_eq!(
        video_cap_for_build(true, project_path),
        None,
        "--no-plugins must not consult the deploy plugin at all: resolving it goes through \
         discovery, and discovery writes bundled plugin code into the project"
    );
}

// ── The port every completion reports ────────────────────────────────────

/// A progress sink that records every event, and starts a preview server the
/// moment the build reports its first step.
///
/// The order it reproduces: the cloud supervisor dispatches an arrival
/// rebuild with nothing serving the folder; `start_preview_server` binds its
/// port while that build sits on the stage-write lock; the build's
/// completions go out afterwards.
///
/// The server comes up on the SECOND event, not the first, and that is load
/// bearing. `run_pipeline` emits its build-start event before entering the
/// pipeline, so a flip there would already be visible to a `build_inner` that
/// resolved the port once at its own entry — the exact regression this guards
/// against would pass. From the second event on, the flip is strictly inside
/// the build, which is where the server binds.
struct ServerComesUpMidPipeline {
    /// The port a preview server is serving from; 0 until one is up.
    live: std::sync::atomic::AtomicU16,
    /// `(step, completed, port)` for every progress event, in order.
    seen: std::sync::Mutex<Vec<(String, bool, Option<u16>)>>,
}

impl crate::build::ports::reporter::BuildReporter for ServerComesUpMidPipeline {
    fn report(&self, event: &crate::build::progress::PipelineEvent) {
        if let crate::build::progress::PipelineEvent::Progress {
            step, completed, port, ..
        } = event
        {
            let mut seen = self.seen.lock().unwrap();
            seen.push((step.clone(), *completed, *port));
            if seen.len() >= 2 {
                self.live.store(8080, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
    /// Tier-1 is where `build_inner`'s own `complete` goes; without this the
    /// pipeline emits only `build.rs`'s tail event and half the property is
    /// untested.
    fn wants_tier1(&self) -> bool {
        true
    }
}

/// EVERY completion `run_pipeline` emits reports the port that is serving the
/// folder now — not the one its caller resolved before dispatching it.
///
/// There are two of them: `build_inner`'s
/// `complete`, and the tail event `run_pipeline` sends after the pipeline
/// returns. The frontend acts on whichever lands first, so a fix to one alone
/// leaves `preview-state` painting "Preview server unavailable" over a live
/// server until the other arrives. Asserted over the whole list for that
/// reason — any completion this pipeline reaches is covered the day it is
/// written.
///
/// (A third completion used to sit behind the `generate` capability and was
/// out of reach here; that capability no longer exists, so the two asserted
/// here are now all of them.)
#[test]
fn every_completion_reports_the_port_that_came_up_during_the_build() {
    let (test_dir, _cleanup) = create_test_dir();
    std::fs::write(test_dir.join("index.md"), "# Port truth").unwrap();

    let sink = std::sync::Arc::new(ServerComesUpMidPipeline {
        live: std::sync::atomic::AtomicU16::new(0),
        seen: std::sync::Mutex::new(Vec::new()),
    });
    let live_port: crate::build::ports::LivePortResolver = {
        let s = sink.clone();
        std::sync::Arc::new(move || match s.live.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            p => Some(p),
        })
    };

    // Dispatch time: nothing is serving this folder. That answer is correct,
    // and it is the one that build would carry to the end.
    assert_eq!(live_port(), None, "precondition: no server at dispatch");

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&test_dir),
        progress: sink.clone(),
        plugins: PluginMode::Skip,
        watch: false,
        // The shape that carried the bug: this build starts no server, so
        // everything it can say about one it has to ask for.
        start_server: false,
        host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        live_port: Some(live_port),
        admission_epoch: None,
        rename_pairs: Vec::new(),
    }))
    .expect("build");

    let seen = sink.seen.lock().unwrap();
    let completions: Vec<&(String, bool, Option<u16>)> =
        seen.iter().filter(|(_, done, _)| *done).collect();
    assert!(
        completions.len() >= 2,
        "expected both completions — `build_inner`'s and `run_pipeline`'s tail; got {:?}",
        *seen
    );
    for (step, _, port) in &completions {
        assert_eq!(
            *port,
            Some(8080),
            "the `{step}` completion must report the server that came up DURING the \
             build, not the absence its caller resolved before dispatching it — got {:?}",
            *seen
        );
    }
}

/// INVARIANT: a WATCH rebuild defers image placeholders, and a build whose
/// HTML is shipped does not.
///
/// Guards the regression where `defer_placeholders` was wired to
/// `start_server`, which is true only for the folder-open build. Every watch
/// rebuild therefore took the deploy path and full-decoded every image that
/// had no content-hash cache entry, so the first edit after opening an
/// image-heavy folder paid for every decode. `start_server` is
/// orchestration; the question here is whether a live preview consumes the
/// output.
#[test]
fn image_placeholders_are_deferred_for_a_live_preview_only() {
    let (test_dir, _cleanup) = create_test_dir();
    let shaped = |start_server: bool, server_port: Option<u16>| PipelineConfig {
        root: VaultRoot::resolve(&test_dir),
        progress: crate::build::null_sink(),
        plugins: PluginMode::SlotsOnly,
        watch: false,
        start_server,
        host: crate::events::host_ports(None, &test_dir.to_string_lossy()),
        trigger: crate::build::BuildTrigger::Full, reason: None,
        exits_after_build: false,
        site_url_override: None,
        admission_epoch: None,
        server_port,
        live_port: None,
        rename_pairs: Vec::new(),
    };

    // Folder open with auto-serve, and the watch rebuilds that follow it.
    assert!(shaped(true, None).defers_image_placeholders(), "folder open");
    assert!(shaped(false, Some(4321)).defers_image_placeholders(), "watch rebuild");

    // Deploy and plugin-install ship their HTML: both leave `server_port`
    // None, and both must keep baking colour + LQIP.
    assert!(!shaped(false, None).defers_image_placeholders(), "deploy / CLI build");
}
