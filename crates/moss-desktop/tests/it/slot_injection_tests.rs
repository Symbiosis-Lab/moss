//! Slot Injection Tests
//!
//! These tests verify that `<!-- slot:NAME -->` markers are always cleaned up
//! in `.moss/build.nosync/staging/` after build, regardless of configuration.
//!
//! The key invariant: `.moss/build.nosync/staging/` must never contain raw slot markers.
//! This is the "production" directory that `push_site` uploads.
//!
//! ## Running
//! ```bash
//! cargo test --test slot_injection_tests
//! ```

use std::fs;
use moss_build::moss_paths::MossPaths;

/// Create a temp directory for a test with automatic cleanup.
fn create_test_dir(name: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(&format!("moss_slot_test_{}_", name))
        .tempdir()
        .expect("create test dir")
}

/// Match the complete emitted endpoint while leaving environment precedence to
/// its policy tests. These builds inherit the caller's staging/local override.
fn beacon_assignment(dir: &std::path::Path, site_id: &str) -> String {
    let environment = moss::domain::config::resolve_environment(&dir.to_string_lossy());
    format!("var endpoint = \"{}/api/sites/{site_id}/beacon\";", environment.seta_url())
}

/// The page loads the beacon as a file; the assignment lives in that file.
fn assert_beacon_loaded(staging: &std::path::Path, dir: &std::path::Path, site_id: &str, html: &str) {
    assert!(html.contains(r#"src="/_moss/js/beacon.js""#), "page must load /_moss/js/beacon.js");
    let js = fs::read_to_string(staging.join("_moss/js/beacon.js")).expect("read beacon.js");
    assert!(js.contains(&beacon_assignment(dir, site_id)), "beacon.js must assign the endpoint; got: {js}");
}

/// Assert that no known slot markers remain in any HTML file under the directory.
fn assert_no_slot_markers(site_dir: &std::path::Path) {
    for entry in walkdir::WalkDir::new(site_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().map_or(false, |ext| ext == "html"))
    {
        let html = fs::read_to_string(entry.path()).unwrap();
        let rel = entry.path().strip_prefix(site_dir).unwrap();
        if let Some(start) = html.find("<!-- slot:") {
            let end = (start + 40).min(html.len());
            panic!(
                "Raw slot marker found in {}: {}",
                moss_core::slug::normalize_separators(&rel.to_string_lossy()),
                &html[start..end]
            );
        }
    }
}

// =========================================================================
// Test 1: No config, no features → markers cleaned
// =========================================================================

#[test]
fn test_no_config_no_features_markers_cleaned() {
    let test_dir = create_test_dir("no-config");
    fs::write(test_dir.path().join("index.md"), "# Hello World").unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    assert!(site_dir.join("index.html").exists(), "index.html should exist");

    // The key invariant: no raw slot markers in production output
    assert_no_slot_markers(&site_dir);
}

// =========================================================================
// Test 2: moss + site_id → beacon injected, markers cleaned
// =========================================================================

#[test]
fn test_moss_host_beacon_injected() {
    let test_dir = create_test_dir("beacon");
    fs::write(test_dir.path().join("index.md"), "# Beacon Test").unwrap();

    // Write deployment config
    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "test-site"
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(MossPaths::new(test_dir.path()).staging_dir().join("index.html")).unwrap();

    // Beacon should be injected
    assert_beacon_loaded(&MossPaths::new(test_dir.path()).staging_dir(), test_dir.path(), "test-site", &html);

    // No raw markers
    assert_no_slot_markers(&MossPaths::new(test_dir.path()).staging_dir());
}

// =========================================================================
// Test 3: moss + comments enabled → beacon + comments injected
// =========================================================================

#[test]
fn test_moss_host_with_comments() {
    let test_dir = create_test_dir("comments");

    // Create an article (not just homepage) — comments are per-page
    fs::write(test_dir.path().join("index.md"), "# Home").unwrap();
    fs::create_dir_all(test_dir.path().join("blog")).unwrap();
    fs::write(
        test_dir.path().join("blog/post.md"),
        "---\ntitle: \"Test Post\"\n---\n\n# Test Post\n\nHello world.",
    )
    .unwrap();

    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "test-comments"
"#,
    )
    .unwrap();
    fs::write(
        test_dir.path().join(".moss/config.toml"),
        r#"[features]
comments = true
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    let index_html = fs::read_to_string(site_dir.join("index.html")).unwrap();

    // Beacon should be present on all pages
    assert_beacon_loaded(&site_dir, test_dir.path(), "test-comments", &index_html);

    // No raw markers anywhere
    assert_no_slot_markers(&site_dir);
}

// =========================================================================
// Test 4: moss + subscribe enabled → subscribe form in footer
// =========================================================================

#[test]
fn test_moss_host_subscribe_landing_user_override_wins() {
    // The deferred-write block in pipeline.rs (around the
    // `render_subscribe_landing_pages` call) skips paths that already exist
    // after the main pipeline ran — so an author who writes their own
    // `subscribe/confirmed.md` gets their version, not moss's stock landing.
    //
    // This is the only subtle branch in the deferred-write block; without a
    // test, a future refactor could clobber author content silently.
    let test_dir = create_test_dir("subscribe-landing-override");
    fs::write(test_dir.path().join("index.md"), "# Override Test").unwrap();
    // Author-supplied custom landing page — main pipeline builds it to
    // `subscribe/confirmed/index.html` before the deferred block runs.
    fs::create_dir_all(test_dir.path().join("subscribe")).unwrap();
    fs::write(
        test_dir.path().join("subscribe/confirmed.md"),
        "# Welcome to my custom confirmed page\n\nThis is the author's own copy.",
    )
    .unwrap();
    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "test-override"
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    let confirmed_html =
        fs::read_to_string(site_dir.join("subscribe/confirmed/index.html")).unwrap();

    // Author content wins — moss's stock copy must NOT have been written.
    assert!(
        confirmed_html.contains("This is the author's own copy."),
        "Author override must be preserved at /subscribe/confirmed; got: {}",
        &confirmed_html[..confirmed_html.len().min(400)]
    );
    assert!(
        !confirmed_html.contains("moss-subscribe-landing"),
        "Stock moss landing must NOT replace author content"
    );

    // Expired page has no author override → moss still emits its stock copy.
    let expired_html =
        fs::read_to_string(site_dir.join("subscribe/expired/index.html")).unwrap();
    assert!(
        expired_html.contains("moss-subscribe-landing"),
        "Stock expired page must still emit when author hasn't overridden it"
    );
}

#[test]
fn test_moss_host_subscribe_landing_pages_without_email_channel() {
    // Even without `[channels.email]`
    // in .moss/config.toml, the homepage subscribe form is still emitted
    // (see features.rs:50 — the inline shortcode counts), so seta's confirm
    // redirect needs the landing page to exist. Emission must be gated on
    // `deploy_method == "moss"` only, NOT on email channel config.
    let test_dir = create_test_dir("subscribe-landing-no-channel");
    fs::write(test_dir.path().join("index.md"), "# No Channel Test").unwrap();
    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "test-no-channel"
"#,
    )
    .unwrap();
    // No .moss/config.toml at all — no [channels.email], no [hooks.syndicate].
    // The state of a site that has never been configured.

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    assert!(
        site_dir.join("subscribe/confirmed/index.html").exists(),
        "Confirmed landing page must be emitted even without email channel"
    );
    assert!(
        site_dir.join("subscribe/expired/index.html").exists(),
        "Expired landing page must be emitted even without email channel"
    );

    let hashes_path = MossPaths::new(test_dir.path()).hashes();
    let hashes: serde_json::Value = serde_json::from_str(&fs::read_to_string(&hashes_path).unwrap()).unwrap();
    let files = hashes.get("files").and_then(|v| v.as_object()).expect("files object");
    assert!(
        files.contains_key("subscribe/confirmed/index.html"),
        "Manifest must include subscribe/confirmed/index.html even without email channel"
    );
    assert!(
        files.contains_key("subscribe/expired/index.html"),
        "Manifest must include subscribe/expired/index.html even without email channel"
    );
}

#[test]
fn test_non_moss_host_does_not_emit_subscribe_landing() {
    // Sites without a hosting `site_id` shouldn't get the moss-specific
    // subscribe landing pages — they have no seta backend to post to.
    // The gate is site_id, not deploy_method,
    // because a site_id is what makes a site seta-hosted, regardless of
    // the deploy_method strings (which can be stale or absent on old
    // moss versions).
    let test_dir = create_test_dir("non-moss-no-landing");
    fs::write(test_dir.path().join("index.md"), "# External Host").unwrap();
    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "github-pages"
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    assert!(
        !site_dir.join("subscribe/confirmed/index.html").exists(),
        "Confirmed landing page must NOT be emitted when no site_id (not seta-backed)"
    );
    assert!(
        !site_dir.join("subscribe/expired/index.html").exists(),
        "Expired landing page must NOT be emitted when no site_id (not seta-backed)"
    );
}

#[test]
fn test_moss_host_with_subscribe() {
    let test_dir = create_test_dir("subscribe");
    fs::write(test_dir.path().join("index.md"), "# Subscribe Test").unwrap();

    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "test-subscribe"
"#,
    )
    .unwrap();
    fs::write(
        test_dir.path().join(".moss/config.toml"),
        r#"[features]
subscribe = true
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let html = fs::read_to_string(MossPaths::new(test_dir.path()).staging_dir().join("index.html")).unwrap();

    // Subscribe form should be present
    assert!(
        html.contains("moss-subscribe") || html.contains("subscribe"),
        "Subscribe form should be injected"
    );

    // Beacon should also be present
    assert_beacon_loaded(&MossPaths::new(test_dir.path()).staging_dir(), test_dir.path(), "test-subscribe", &html);

    // No raw markers
    assert_no_slot_markers(&MossPaths::new(test_dir.path()).staging_dir());
}

// =========================================================================
// Test 5: The empty-slot case (regression test for the bug)
// =========================================================================

#[test]
fn test_empty_slots_still_clean_markers() {
    // This is the exact scenario that was broken: no deploy config, no features,
    // no plugins → both Phase B and Phase C produce empty slots → markers leaked.
    let test_dir = create_test_dir("empty-slots");
    fs::write(test_dir.path().join("index.md"), "# Empty Slots Test").unwrap();

    // Explicitly disable all features
    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/config.toml"),
        r#"[features]
comments = false
rss = false
subscribe = false
"#,
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    let site_dir = MossPaths::new(test_dir.path()).staging_dir();
    let html = fs::read_to_string(site_dir.join("index.html")).unwrap();

    // No beacon (no deploy config)
    assert!(
        !html.contains("beacon"),
        "No beacon should be present without moss deploy config"
    );

    // THE KEY ASSERTION: no raw markers even with all features disabled
    assert_no_slot_markers(&site_dir);
}

// =========================================================================
// Test 6: Multi-page site — markers cleaned on all pages
// =========================================================================

#[test]
fn test_multipage_markers_cleaned() {
    let test_dir = create_test_dir("multipage");
    fs::write(test_dir.path().join("index.md"), "# Home").unwrap();
    fs::create_dir_all(test_dir.path().join("about")).unwrap();
    fs::write(test_dir.path().join("about/index.md"), "# About").unwrap();
    fs::create_dir_all(test_dir.path().join("blog")).unwrap();
    fs::write(
        test_dir.path().join("blog/post.md"),
        "---\ntitle: \"Post\"\n---\n\n# Post",
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.path().to_string_lossy(), false);
    assert!(result.is_ok(), "Build should succeed: {:?}", result);

    // Check ALL pages, not just index
    assert_no_slot_markers(&MossPaths::new(test_dir.path()).staging_dir());
}
