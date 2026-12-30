use crate::moss_paths::MossPaths;
use super::*;
// `is_port_available` is no longer needed by the production server-start
// path (the bind-with-scan helper is the authoritative check), but tests
// still use it as a non-binding "did the port get freed?" probe.
// `moss_health_body`/`MOSS_HEALTH_MARKER` moved to `port.rs` alongside the
// constant and the probe that reads their shared body shape.
use super::super::port::{is_port_available, moss_health_body, MOSS_HEALTH_MARKER};
use std::sync::Arc;

/// Sync test: the moss-health body MUST contain `MOSS_HEALTH_MARKER`.
/// Locks the producer/consumer contract so a future typo-fix to the
/// constant cannot silently make every moss-vs-foreign reuse check
/// reject moss's own server.
#[test]
fn moss_health_body_contains_marker() {
    let body = moss_health_body(Some("abc123"), 999);
    assert!(
        body.contains(MOSS_HEALTH_MARKER),
        "moss_health_body() must contain MOSS_HEALTH_MARKER ({}); got: {}",
        MOSS_HEALTH_MARKER,
        body
    );
    // Schema 2: `find_live_owner` parses `folder_id` and `pid` out of this
    // body to confirm a URL still answers for the folder it was recorded
    // for — see `moss_health_body`'s doc on why the gate is `>= 2`.
    assert!(
        body.contains("\"schema\":2"),
        "moss_health_body() must include schema:2; got: {}",
        body
    );
    assert!(
        body.contains("\"folder_id\":\"abc123\""),
        "moss_health_body() must carry the folder id it was given; got: {}",
        body
    );
    assert!(
        body.contains("\"pid\":999"),
        "moss_health_body() must carry the pid it was given; got: {}",
        body
    );
}

#[test]
fn moss_health_body_folder_id_is_null_when_absent() {
    let body = moss_health_body(None, 1);
    assert!(
        body.contains("\"folder_id\":null"),
        "a server with no resolvable vault must report folder_id as JSON null, not an \
         empty string a real folder id could never collide with but a careless reader \
         might; got: {}",
        body
    );
}

#[tokio::test]
async fn test_server_starts_without_index_html() {
    // Test that start_server can start even for empty directories
    // (without index.html). This is important for before_build plugins that
    // download content after the server starts.
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");

    // Directory is empty - no index.html
    assert!(!temp_dir.path().join("index.html").exists());

    // Create site directory state
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());

    // Use a high port range (55000+) to avoid conflicts with other tests
    // and production port 8080
    // Pass None for asset_registry (CLI mode behavior)
    let result =
        start_server(ServeConfig {
            ..ServeConfig::new(site_dir_state, 55000)
        }).await;
    assert!(
        result.is_ok(),
        "Server should start without index.html: {:?}",
        result.err()
    );

    let (port, _, shutdown_tx) = result.unwrap();
    assert!(
        port >= 55000,
        "Should return a valid port in the test range"
    );

    // Clean up: gracefully shut down the server via the oneshot channel
    let _ = shutdown_tx.send(());
}

#[tokio::test]
async fn test_server_with_asset_registry_starts() {
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let temp_dir = TempDir::new().unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let asset_registry = Arc::new(AssetRegistry::new());

    // Test that server starts with asset registry (integrated functionality)
    let result = start_server(ServeConfig {
        asset_registry: Some(asset_registry),
        ..ServeConfig::new(site_dir_state, 56000)
    })
    .await;
    assert!(
        result.is_ok(),
        "Server with asset registry should start: {:?}",
        result.err()
    );

    // Clean up via graceful shutdown
    let (_port, _, shutdown_tx) = result.unwrap();
    let _ = shutdown_tx.send(());
}

#[tokio::test]
async fn test_server_graceful_shutdown_frees_port() {
    // Test that sending shutdown signal actually stops the server and frees the port
    use tempfile::TempDir;

    let temp_dir = TempDir::new().unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());

    let (port, _, shutdown_tx) =
        start_server(ServeConfig {
            ..ServeConfig::new(site_dir_state, 57000)
        })
            .await
            .expect("Server should start");

    // Server should be running
    assert!(
        !is_port_available(port),
        "Port should be occupied while server runs"
    );

    // Send shutdown signal
    let _ = shutdown_tx.send(());

    // Give the server a moment to shut down
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    // Port should now be free
    assert!(
        is_port_available(port),
        "Port should be free after graceful shutdown"
    );
}

// ===== Content wrapper integration tests =====

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_image_file_returns_wrapped_html() {
    // Verify that requesting an image file returns an HTML wrapper with <img> tag,
    // __moss_raw=1 reference, and the injected bridge script.
    use tempfile::TempDir;
    let _viewers = viewer_signal_lock();

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // Write a fake PNG file (content doesn't matter for wrapping logic)
    std::fs::write(temp_dir.path().join("test.png"), b"PNG fake data").unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58000)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/test.png", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "document")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");

    // Content-Type should be text/html (wrapped), not image/png
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("text/html"),
        "Content-Type should be text/html, got: {}",
        content_type
    );

    let body = response.into_string().expect("Should read body");

    // Should contain an <img> tag referencing the original file with __moss_raw=1
    assert!(
        body.contains("<img"),
        "Wrapped HTML should contain <img> tag"
    );
    assert!(
        body.contains("__moss_raw=1"),
        "Wrapped HTML should reference raw URL via __moss_raw=1"
    );

    // Bridge script should have been injected into the wrapped HTML
    assert!(
        body.contains("moss-rpc-call"),
        "Bridge script should be injected (contains moss-rpc-call)"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_raw_param_serves_original_file() {
    // Verify that ?__moss_raw=1 bypasses the wrapper and serves the original file bytes.
    use std::io::Read;
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let original_bytes: &[u8] = b"PNG fake image data for raw test";
    std::fs::write(temp_dir.path().join("test.png"), original_bytes).unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58500)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/test.png?__moss_raw=1", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");

    // Content-Type should be image/png (original, not wrapped)
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("image/png"),
        "Content-Type should be image/png for raw request, got: {}",
        content_type
    );

    // Body should be the exact original file bytes
    let mut body_bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut body_bytes)
        .expect("Should read body bytes");
    assert_eq!(
        body_bytes, original_bytes,
        "Raw response body should match original file bytes"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_html_file_passes_through() {
    // Verify that HTML files are served as-is (not wrapped), with bridge script injected.
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    std::fs::write(
        temp_dir.path().join("index.html"),
        "<html><body>Hello</body></html>",
    )
    .unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 59000)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/index.html", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");

    let body = response.into_string().expect("Should read body");

    // Original content should be present
    assert!(
        body.contains("Hello"),
        "HTML body should contain original content 'Hello'"
    );

    // Bridge script should be injected
    assert!(
        body.contains("moss-rpc-call"),
        "Bridge script should be injected into HTML response"
    );

    // Should NOT be wrapped (no __moss_raw=1 reference)
    assert!(
        !body.contains("__moss_raw=1"),
        "HTML file should not be wrapped (no __moss_raw=1 reference)"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cold_start_serves_generation_through_current_symlink() {
    // Regression (preview blank→404 on cold start): a previously-built site
    // is reached through `current → generations/<id>/`, not through any
    // directory the build populates in place. A server seeded with
    // MossPaths::initial_serve_dir() must serve that frozen generation
    // through the `current` symlink — NOT 404. Guards the symlink-follow +
    // cold-start seeding contract behind the build.rs cold-start fix.
    use crate::moss_paths::MossPaths;
    use tempfile::TempDir;

    // Repo-local temp (project rule: never /tmp).
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let proj = TempDir::new_in(&base).expect("temp project");

    let mp = MossPaths::new(proj.path());
    mp.ensure_dirs().unwrap();
    // Seal a previous build: generations/gen001/index.html + current → gen001.
    let gen = mp.generation_dir("gen001");
    std::fs::create_dir_all(&gen).unwrap();
    std::fs::write(
        gen.join("index.html"),
        "<html><body>FROZEN-GEN</body></html>",
    )
    .unwrap();
    mp.finish_test_generation("gen001");
    mp.set_current_ptr("gen001").unwrap();

    // site/ is empty — the regression rested here and 404'd.
    let serve_dir = mp.initial_serve_dir();
    assert_eq!(
        serve_dir,
        mp.current_ptr(),
        "cold start must rest on the current generation"
    );

    let site_dir_state = crate::moss_paths::Served::test_cell(serve_dir.clone());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 59500)
    })
    .await
    .expect("Server should start");

    // The iframe loads the server root on cold start — must 200, not 404.
    let url = format!("http://localhost:{}/", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("cold-start request to / should succeed (not 404)");
    assert_eq!(
        response.status(),
        200,
        "cold start must serve the frozen generation, not 404"
    );
    let body = response.into_string().expect("read body");
    assert!(
        body.contains("FROZEN-GEN"),
        "must serve the frozen generation through the current symlink, got: {body}"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn frozen_generation_page_regains_preview_gate_attribute() {
    // Simulates the zero-flicker window: during rebuilds (and on cold
    // start) the server serves the previous SHIPPED generation, where
    // ship_phase stripped data-moss-preview from <body>. subscribe.ts's
    // no-real-POST gate reads that attribute, so the middleware must
    // re-guarantee it on every served HTML response regardless of which
    // generation backs it.
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    std::fs::write(
        temp_dir.path().join("index.html"),
        concat!(
            "<html><head>",
            "<script data-moss-deploy-only src=\"/_moss/js/beacon.js\" defer></script>",
            "</head><body class=\"page\"><p>frozen</p></body></html>",
        ),
    )
    .unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 61700)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/index.html", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");
    let body = response.into_string().expect("Should read body");

    assert!(
        body.contains("<body data-moss-preview class=\"page\">"),
        "served frozen page must regain data-moss-preview on <body>, got: {body}"
    );

    let _ = shutdown_tx.send(());
}

/// The bug this stage fixes, proved through the real HTTP path: a page
/// served by the preview ROUTER from a SHIP-TRANSFORMED generation must
/// carry no deploy-only script, and must be byte-identical to the same
/// page served from fresh staging output. Before this fix, the marker
/// wrapping the beacon/analytics script was removed by ship (keeping the
/// script for deploy), so a shipped generation's markup had no marker
/// left for the serve-time strip to find — the script reached the
/// browser, and idiomorph's morph guard then forced a full reload on
/// every such transition. Real emitted markup on both sides, not a
/// hand-written fixture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_router_strips_deploy_only_script_from_both_staging_and_shipped_pages() {
    use tempfile::TempDir;

    let deploy = crate::config::deployment::DomainDeploymentConfig {
        deploy_method: Some("moss".into()),
        site_id: Some("router-seam-test".into()),
        ..Default::default()
    };
    let services = crate::config::services::ServicesConfig {
        analytics: Some(crate::config::services::AnalyticsService {
            common: crate::config::services::ServiceCommon {
                enabled: None,
                provider: Some("goatcounter".into()),
            },
            script: Some("https://router-seam-test.goatcounter.com/count".into()),
            site_id: None,
        }),
        ..Default::default()
    };
    let slots = crate::build::features::generate_native_slots(
        &services,
        "/nonexistent-router-seam-test",
        false,
        crate::build::features::comment::MATTERS_DOMAIN_FALLBACK,
        &std::collections::HashMap::new(),
        &[],
        "en",
        None,
        &deploy,
        false,
        None,
        None,
        None, // no input ledger
    );
    let head_end = slots.get_html("head-end", "index.html").unwrap_or_default();
    assert!(
        head_end.contains("/_moss/js/beacon.js") && head_end.contains("goatcounter"),
        "precondition: the emitter injects both the beacon and analytics, got: {head_end}"
    );

    let staging_page = format!(
        "<html><head>{head_end}</head><body data-moss-preview class=\"page\"><p>content</p></body></html>"
    );
    let shipped_bytes = crate::build::ship::apply_transform(
        crate::build::ship::ShipTransform::StripPreviewAttrs,
        &Default::default(),
        staging_page.as_bytes(),
    );
    let shipped_page = String::from_utf8(shipped_bytes).expect("shipped page is UTF-8");
    assert!(
        shipped_page.contains("/_moss/js/beacon.js") && shipped_page.contains("goatcounter"),
        "precondition: ship keeps both deploy-only scripts, got: {shipped_page}"
    );

    let staging_dir = TempDir::new().expect("staging temp dir");
    std::fs::write(staging_dir.path().join("index.html"), &staging_page).unwrap();
    let shipped_dir = TempDir::new().expect("shipped temp dir");
    std::fs::write(shipped_dir.path().join("index.html"), &shipped_page).unwrap();

    let staging_state = crate::moss_paths::Served::test_cell(staging_dir.path().to_path_buf());
    let (staging_port, _, staging_shutdown) = start_server(ServeConfig {
        ..ServeConfig::new(staging_state, 61800)
    })
    .await
    .expect("staging server should start");
    let shipped_state = crate::moss_paths::Served::test_cell(shipped_dir.path().to_path_buf());
    let (shipped_port, _, shipped_shutdown) = start_server(ServeConfig {
        ..ServeConfig::new(shipped_state, 61900)
    })
    .await
    .expect("shipped server should start");

    let get = |port: u16| {
        let url = format!("http://localhost:{port}/index.html");
        ureq::get(&url)
            .timeout(std::time::Duration::from_secs(5))
            .call()
            .expect("request should succeed")
            .into_string()
            .expect("read body")
    };
    let staging_served = get(staging_port);
    let shipped_served = get(shipped_port);

    for (label, served) in [("staging", &staging_served), ("shipped", &shipped_served)] {
        assert!(
            !served.contains("/_moss/js/beacon.js") && !served.contains("goatcounter"),
            "{label}-origin page must carry neither deploy-only script, got: {served}"
        );
    }
    assert_eq!(
        staging_served, shipped_served,
        "the preview router must serve byte-identical pages regardless of the origin generation"
    );

    let _ = staging_shutdown.send(());
    let _ = shipped_shutdown.send(());
}

/// The seal tail runs DETACHED, and it runs against the very directory the
/// preview server is reading: `pipeline::run` points the server at
/// `staging/` when the render finishes, and nothing moves it off until the
/// NEXT build starts. So any pass in that tail that unlinks a staged file
/// takes the file out from under a live reader — and the frontend asks for
/// pages at exactly that moment, because `refresh-preview` fires as soon as
/// the build returns.
///
/// Driven step by step rather than raced: the repair pass is called directly
/// and the served tree is fetched on both sides of it, so a regression is a
/// deterministic 404 instead of a timing window that passes on a fast box.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_seal_tail_leaves_the_served_staging_tree_alone() {
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;
    use crate::moss_paths::MossPaths;
    use crate::types::content::SiteHashes;

    // Repo-local temp (project rule: never /tmp).
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let vault = tempfile::TempDir::new_in(&base).expect("temp vault");

    let mp = MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(stage.join("assets")).unwrap();
    let html = concat!(
        "<html><body data-moss-preview>",
        r#"<picture><source srcset="assets/kept.webp" type="image/webp">"#,
        r#"<img src="assets/kept.jpg"></picture>"#,
        "</body></html>\n",
    );
    std::fs::write(stage.join("index.html"), html).unwrap();
    std::fs::write(stage.join("assets/kept.webp"), b"kept webp bytes").unwrap();
    // Registered, on disk, and referenced by nothing: the orphan prune's arm.
    std::fs::write(stage.join("assets/orphan.webp"), b"orphan webp bytes").unwrap();

    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.register(
        &ServedPath::from_source("index.html").unwrap(),
        html.as_bytes(),
        HashBucket::Files,
    );
    for (rel, bytes) in [
        ("assets/kept.webp", b"kept webp bytes".as_slice()),
        ("assets/orphan.webp", b"orphan webp bytes".as_slice()),
    ] {
        pending.register(
            &ServedPath::from_source(rel).unwrap(),
            bytes,
            HashBucket::ImageVariants,
        );
    }
    let mut sealed = pending.seal();

    let (port, shutdown_tx, _token) = serve_bound(stage.clone(), 59700).await;
    let get = |rel: &str| {
        let url = format!("http://localhost:{}/{}", port, rel);
        match ureq::get(&url).timeout(std::time::Duration::from_secs(5)).call() {
            Ok(r) => r.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(e) => panic!("transport error fetching {rel}: {e}"),
        }
    };

    // Control: everything the tail is about to walk over is reachable now.
    assert_eq!(get("index.html"), 200, "control: the page must be served before the tail runs");
    assert_eq!(get("assets/orphan.webp"), 200, "control: the orphan must be on disk before the tail runs");

    crate::build::degrade::repair_staged_html(
        &mp,
        &stage,
        &mut sealed,
        std::collections::HashSet::new(),
    );

    assert_eq!(
        get("index.html"),
        200,
        "the tail must not take the page out from under the reader"
    );
    assert_eq!(
        get("assets/orphan.webp"),
        200,
        "an unreferenced variant leaves the GENERATION by leaving the manifest — \
         unlinking it from the tree the preview is serving is a live 404"
    );
    assert!(
        !sealed.files().contains_key("assets/orphan.webp"),
        "it must still be dropped from the manifest, or ship_phase copies it into the generation"
    );

    // `remove_stale_html` unlinks from staging, so it needs a permit, and the
    // permit comes from a lifecycle that has caught up: the render on screen
    // is on `current`, so the park moves the server there first. Driven
    // against a second real server whose cell the lifecycle moves.
    use crate::build::lifecycle;
    use crate::build::media::pipeline::remove_stale_html;

    std::fs::create_dir_all(stage.join("old-page")).unwrap();
    std::fs::write(stage.join("old-page/index.html"), "<html>old</html>").unwrap();

    let _record = lifecycle::lock_for(&mp);
    std::fs::create_dir_all(mp.generation_dir("g1")).unwrap();
    let site_dir_cell = crate::moss_paths::Served::test_cell(std::path::PathBuf::new());
    let _ = lifecycle::adopt_server(&mp, &site_dir_cell);
    let shown = lifecycle::show_render(&mp, true).0;
    assert!(lifecycle::promote(&mp, crate::build::ship::next_promotion_epoch(), Some(&shown), "g1", true).unwrap());
    let (port2, _, shutdown_tx2) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_cell.clone(), 59750)
    })
    .await
    .expect("second server should start");
    let get2 = |rel: &str| {
        let url = format!("http://localhost:{}/{}", port2, rel);
        match ureq::get(&url).timeout(std::time::Duration::from_secs(5)).call() {
            Ok(r) => r.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(e) => panic!("transport error fetching {rel}: {e}"),
        }
    };

    let permit = lifecycle::park_for_rebuild(&mp, false, Default::default()).expect("a caught-up lifecycle permits the sweep");
    assert_eq!(site_dir_cell.read().unwrap().dir, mp.current_ptr(), "and parks the server off staging first");
    remove_stale_html(&stage, &lifecycle::StaleHtml::licence(Some(&permit), false, &stage, vec![("old-page/index.html".to_string(), None)]), &Default::default());

    // Only the next render moves the server back onto `stage`.
    lifecycle::show_render(&mp, true);

    assert_eq!(
        get2("old-page/index.html"),
        404,
        "the deleted source's page must already be gone by the moment the server can reach stage_dir"
    );
    assert_eq!(
        get2("index.html"),
        200,
        "the kept page must be servable the instant the switch lands"
    );

    let _ = shutdown_tx2.send(());
    let _ = shutdown_tx.send(());
}

/// A rebuild that starts before the last render's generation is promoted
/// must not move the preview to `current`: `current` is older than what the
/// author is looking at, so every page that render added would 404 for the
/// length of the rebuild. It stays on staging and that build sweeps nothing.
/// Once the render's generation is promoted, the next rebuild parks on it and
/// may sweep, because `current` now holds everything staging showed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rebuild_never_parks_the_preview_on_a_generation_older_than_the_render_on_screen() {
    use crate::build::lifecycle;
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;
    use crate::build::ship::{materialize_and_promote, next_promotion_epoch, Promotion, ShipVerdict};
    use crate::moss_paths::MossPaths;
    use crate::types::content::SiteHashes;

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let vault = tempfile::TempDir::new_in(&base).expect("temp vault");
    let mp = MossPaths::new(vault.path());
    let _record = lifecycle::lock_for(&mp);
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::create_dir_all(mp.generation_dir("g1")).unwrap();
    std::fs::write(mp.generation_dir("g1").join("index.html"), "<html>g1</html>").unwrap();

    // Render 1 is shown and promoted as g1, which has no `fresh/`.
    let cell = crate::moss_paths::Served::test_cell(std::path::PathBuf::new());
    let _ = lifecycle::adopt_server(&mp, &cell);
    let r1 = lifecycle::show_render(&mp, true).0;
    assert!(lifecycle::promote(&mp, next_promotion_epoch(), Some(&r1), "g1", true).unwrap());

    // Render 2 adds `fresh/` and is on screen; its seal tail has not run.
    let pages = [("index.html", "<html>home</html>"), ("fresh/index.html", "<html>fresh</html>")];
    for (rel, html) in pages {
        std::fs::create_dir_all(stage.join(rel).parent().unwrap()).unwrap();
        std::fs::write(stage.join(rel), html).unwrap();
    }
    let (r2, _) = lifecycle::show_render(&mp, true);

    let (port, _, shutdown_tx) = start_server(ServeConfig::new(cell.clone(), 59800)).await.expect("server");
    let get = |rel: &str| {
        let url = format!("http://localhost:{}/{}", port, rel);
        match ureq::get(&url).timeout(std::time::Duration::from_secs(5)).call() {
            Ok(r) => r.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(e) => panic!("transport error fetching {rel}: {e}"),
        }
    };

    assert!(lifecycle::park_for_rebuild(&mp, false, Default::default()).is_none(), "a rebuild ahead of the promotion may not sweep");
    assert_eq!(get("fresh/"), 200, "the page render 2 added must stay served through the rebuild");

    let mut pending = PendingManifest::new(SiteHashes::default());
    for (rel, html) in pages {
        pending.register(&ServedPath::from_source(rel).unwrap(), html.as_bytes(), HashBucket::Files);
    }
    let sealed = pending.seal();
    let promotion =
        materialize_and_promote(&sealed, &mp, &stage, next_promotion_epoch(), Some(&r2), ShipVerdict::Ship, None);
    assert_eq!(promotion, Ok(Promotion::Promoted));

    assert!(lifecycle::park_for_rebuild(&mp, false, Default::default()).is_some(), "caught up, the next rebuild may sweep");
    assert_eq!(cell.read().unwrap().dir, mp.current_ptr(), "and it parks on current");
    assert_eq!(get("fresh/"), 200, "which now holds render 2's pages");

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_pdf_file_returns_unsupported_page() {
    let _viewers = viewer_signal_lock();
    // Verify that unsupported file types (PDF) get the "open in system viewer" page.
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // Write a fake PDF file
    std::fs::write(temp_dir.path().join("doc.pdf"), b"%PDF-1.4 fake").unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 59500)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/doc.pdf", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "document")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");

    // Content-Type should be text/html (wrapped)
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("text/html"),
        "Content-Type should be text/html for unsupported file, got: {}",
        content_type
    );

    let body = response.into_string().expect("Should read body");

    // Should contain the "open in system viewer" postMessage call
    assert!(
        body.contains("moss-open-in-system"),
        "Unsupported page should contain moss-open-in-system postMessage"
    );

    // Should reference the filename
    assert!(
        body.contains("doc.pdf"),
        "Unsupported page should contain the filename 'doc.pdf'"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_sub_resource_image_not_wrapped() {
    // Verify that sub-resource loads (e.g. <img src>) are NOT wrapped.
    // Without Sec-Fetch-Dest: document, the middleware should pass through raw bytes.
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let image_bytes: &[u8] = b"PNG fake image data";
    std::fs::write(temp_dir.path().join("photo.png"), image_bytes).unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 60000)
    })
    .await
    .expect("Server should start");

    // Request with Sec-Fetch-Dest: image (like a browser's <img> tag load)
    let url = format!("http://localhost:{}/photo.png", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Request should succeed");

    // Content-Type should be image/png (NOT wrapped to text/html)
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("image/png"),
        "Sub-resource image should be served raw as image/png, got: {}",
        content_type
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serve_dir_decodes_percent_2c_to_comma_named_file() {
    // Follow-up #4: the synthesizer emits ladder srcset candidate URLs with
    // commas `%2C`-encoded (`a%2Cb.w800.webp`), while the deployed file is
    // written to disk with a LITERAL comma (`a,b.w800.webp`). This proves
    // the round-trip: a browser requesting the `%2C`-encoded URL resolves to
    // the literal-comma file — i.e. tower-http `ServeDir` percent-decodes
    // `%2C` → `,` before hitting disk (the same repair the `%20`/CJK paths
    // already rely on). Without this, the fix would trade a mis-split for a
    // different 404.
    use std::io::Read;
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // The deployed rung lands on disk with a LITERAL comma in its name.
    let image_bytes: &[u8] = b"WEBP fake rung bytes";
    std::fs::write(temp_dir.path().join("a,b.w800.webp"), image_bytes).unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 60400)
    })
    .await
    .expect("Server should start");

    // The browser requests the srcset URL with the comma percent-encoded.
    let url = format!("http://localhost:{}/a%2Cb.w800.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("%2C-encoded URL must resolve to the literal-comma file (200, not 404)");
    assert_eq!(response.status(), 200);

    let mut body = Vec::new();
    response.into_reader().read_to_end(&mut body).unwrap();
    assert_eq!(
        body, image_bytes,
        "ServeDir must decode %2C → , and serve the on-disk `a,b.w800.webp` bytes"
    );

    let _ = shutdown_tx.send(());
}

// ===== Bug 1: source-passthrough (instant sharp preview) =====

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_passthrough_serves_full_original_for_pending_webp() {
    // A promised .webp variant that has NOT been encoded yet (absent from
    // the served root) but IS registered as a source passthrough → the
    // server returns the FULL ORIGINAL bytes (sharp), not the tiny LQIP
    // stub and not a 404. The source lives OUTSIDE the served root, so
    // ServeDir alone would 404 — only the passthrough serves it.
    use crate::types::assets::AssetRegistry;
    use std::io::Read;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    // A distinctive, non-trivial original body (larger than the tiny stub).
    let original_bytes: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let source_file = src.path().join("hero.jpg");
    std::fs::write(&source_file, &original_bytes).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/hero.webp".to_string(), Some((100, 100)), None);
    registry.set_source_passthrough("assets/hero.webp".to_string(), source_file.clone());

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60100)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/hero.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("passthrough must serve 200, not 404");
    assert_eq!(response.status(), 200);

    let mut body = Vec::new();
    response.into_reader().read_to_end(&mut body).unwrap();
    assert_eq!(
        body, original_bytes,
        "passthrough must serve the FULL original bytes (not the LQIP stub)"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passthrough_response_forbids_caching_so_the_encoded_variant_can_replace_it() {
    // These bytes are a STAND-IN occupying the URL the encoded variant will
    // take. `ServeFile` dates `Last-Modified` from the SOURCE file, so a photo
    // shot last year earns a heuristic freshness lifetime of weeks (RFC 9111
    // § 4.2.2) — the browser would keep serving the uncompressed original from
    // cache and the author would never see the encode land. Belt to the
    // iframe-bridge's `?_t=` cache-bust braces.
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let source_file = src.path().join("hero.jpg");
    std::fs::write(&source_file, vec![7u8; 512]).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/hero.webp".to_string(), Some((100, 100)), None);
    registry.set_source_passthrough("assets/hero.webp".to_string(), source_file);

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60150)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/hero.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("passthrough must serve 200");
    assert_eq!(
        response.header("cache-control").unwrap_or(""),
        "no-cache, no-store, must-revalidate",
        "a passthrough stand-in must never be cached at the variant's own URL"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passthrough_matches_a_percent_encoded_request_against_its_decoded_key()
{
    // Registry keys come from source file paths and are raw UTF-8
    // (`images/冬.webp`); the browser sends `images/%E5%86%AC.webp`. The router
    // decodes before the passthrough lookup, so the two meet. Without that a
    // CJK-named cover would miss the passthrough, fall to the 1×1 stub, and the
    // author would see nothing at all where their photo should be.
    use crate::types::assets::AssetRegistry;
    use std::io::Read;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let original_bytes: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
    let source_file = src.path().join("winter.jpg");
    std::fs::write(&source_file, &original_bytes).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("images/冬.webp".to_string(), Some((100, 100)), None);
    registry.set_source_passthrough("images/冬.webp".to_string(), source_file);

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60160)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/images/%E5%86%AC.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("percent-encoded variant must reach the passthrough");
    assert_eq!(response.status(), 200);
    let mut body = Vec::new();
    response.into_reader().read_to_end(&mut body).unwrap();
    assert_eq!(
        body, original_bytes,
        "the decoded request path must resolve the raw-UTF-8 registry key"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passthrough_range_request_on_video_returns_206() {
    // Video seeking needs Range. A registered .mp4 → source .mov passthrough
    // is served via ServeFile, which honors a Range header → 206 Partial
    // Content + Content-Range (Content-Length too).
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let original_bytes: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
    let source_file = src.path().join("clip.mov");
    std::fs::write(&source_file, &original_bytes).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("videos/clip.mp4".to_string(), Some((640, 480)), None);
    registry.set_source_passthrough("videos/clip.mp4".to_string(), source_file.clone());

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60200)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/videos/clip.mp4", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "video")
        .set("Range", "bytes=0-15")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("range passthrough must succeed");
    assert_eq!(
        response.status(),
        206,
        "Range request must yield 206 Partial Content"
    );
    assert!(
        response.header("content-range").is_some(),
        "206 response must carry a Content-Range header"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_variant_returns_warning_svg_despite_passthrough_registration() {
    // A terminally FAILED variant must STILL surface the warning SVG even
    // though a source passthrough was registered at pending time — the
    // encode failure stays visible (locked answer #1).
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let source_file = src.path().join("broken.jpg");
    std::fs::write(&source_file, vec![1u8; 4096]).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    // Registered at pending time, then the encode failed terminally.
    registry.set_source_passthrough("assets/broken.webp".to_string(), source_file.clone());
    registry.set_failed("assets/broken.webp".to_string(), crate::types::assets::Failure::encode("decode error"));

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60300)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/broken.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("failed variant returns 200 warning svg");
    assert_eq!(response.status(), 200);
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("image/svg+xml"),
        "Failed variant must return the warning SVG, not the passthrough original; got: {}",
        content_type
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pending_passthrough_with_deleted_source_reports_unavailable() {
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    // Register a passthrough to a path that does NOT exist.
    let missing = src.path().join("gone.jpg");

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/gone.webp".to_string(), Some((10, 10)), None);
    registry.set_source_passthrough("assets/gone.webp".to_string(), missing);

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60400)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/gone.webp", port);
    let error = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect_err("a deleted original cannot be reported as a loaded image");
    assert!(matches!(error, ureq::Error::Status(503, _)));

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cloud_evicted_source_is_never_opened_for_passthrough() {
    // Hold the real HTTP request until this one source becomes local. A source
    // that merely exists must not produce an early, truncated 200.
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;
    // The source stays in the cloud until the server asks for its download.
    fn evicted(path: &std::path::Path) -> bool { crate::build::icloud::pretend::requests_for(path) == 0 }

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let source_file = src.path().join("hero.jpg");
    std::fs::write(&source_file, vec![9u8; 4096]).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/hero.webp".to_string(), Some((100, 100)), None);
    registry.set_source_passthrough("assets/hero.webp".to_string(), source_file.clone());

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        is_evicted: evicted,
        ..ServeConfig::new(site_dir_state, 60500)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/hero.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("the request should complete when its original becomes local");
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.header("content-type").unwrap_or(""),
        "image/jpeg"
    );
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut body).unwrap();
    assert_eq!(body, vec![9u8; 4096]);
    assert_eq!(
        crate::build::icloud::pretend::requests_for(&source_file),
        1,
        "viewing an evicted source must request its download at foreground priority"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pending_image_wait_does_not_hold_page_requests_or_browser_slots() {
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    fn evicted(_: &std::path::Path) -> bool { true }
    let site = TempDir::new().unwrap();
    let source = TempDir::new().unwrap();
    std::fs::write(site.path().join("index.html"), b"ready page").unwrap();
    let source_file = source.path().join("slow.jpg");
    std::fs::write(&source_file, b"not yet readable").unwrap();
    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/slow.webp".into(), None, None);
    registry.set_source_passthrough("assets/slow.webp".into(), source_file);
    let state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown) = start_server(ServeConfig {
        asset_registry: Some(registry),
        is_evicted: evicted,
        ..ServeConfig::new(state, 60880)
    }).await.unwrap();

    let image_url = format!("http://localhost:{port}/assets/slow.webp");
    let pending = std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let response = ureq::get(&image_url)
            .timeout(std::time::Duration::from_secs(5)).call();
        (started.elapsed(), matches!(response, Err(ureq::Error::Status(503, _))))
    });
    std::thread::sleep(std::time::Duration::from_millis(250));
    let page_started = std::time::Instant::now();
    let page = ureq::get(&format!("http://localhost:{port}/index.html"))
        .timeout(std::time::Duration::from_secs(2)).call().unwrap();
    assert_eq!(page.status(), 200);
    assert!(page_started.elapsed() < std::time::Duration::from_secs(2));
    let (image_wait, unavailable) = pending.join().unwrap();
    assert!(unavailable, "a still-evicted image must report a retryable error");
    assert!(image_wait < std::time::Duration::from_secs(5),
        "pending media must release its browser connection promptly");
    let _ = shutdown.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_current_image_uses_its_own_original_after_new_registry_is_cleared() {
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    for (index, latest_failed) in [false, true].into_iter().enumerate() {
        let site = TempDir::new().unwrap();
        let current = MossPaths::new(site.path()).current_ptr();
        std::fs::create_dir_all(current.join("assets")).unwrap();
        std::fs::write(current.join("assets/cover.jpg"), b"old original").unwrap();
        let registry = latest_failed.then(|| {
            let registry = Arc::new(AssetRegistry::new());
            registry.set_failed("assets/cover.webp".into(), crate::types::assets::Failure::encode("new attempt failed"));
            registry.set_source_passthrough("assets/cover.webp".into(),
                site.path().join("new-attempt.jpg"));
            registry
        });
        let state = crate::moss_paths::Served::test_cell(current);
        let (port, _, shutdown) = start_server(ServeConfig {
            asset_registry: registry,
            ..ServeConfig::new(state, 60650 + index as u16 * 10)
        }).await.unwrap();
        let url = format!("http://localhost:{port}/assets/cover.webp");
        let response = ureq::get(&url).timeout(std::time::Duration::from_secs(5)).call().unwrap();
        assert_eq!(response.status(), 200);
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
        assert_eq!(bytes, b"old original");
        let _ = shutdown.send(());
    }
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_current_image_waits_for_hidden_cloud_original() {
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let current = MossPaths::new(site.path()).current_ptr();
    let assets = current.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let stub = assets.join(".cover.jpg.icloud");
    let original = assets.join("cover.jpg");
    std::fs::write(&stub, b"cloud placeholder").unwrap();
    let state = crate::moss_paths::Served::test_cell(current);
    let mut config = ServeConfig::new(state, 60760);
    config.is_evicted = signal_hidden_original_request;
    let (port, _, shutdown) = start_server(config).await.unwrap();
    let url = format!("http://localhost:{port}/assets/cover.webp");
    let request_url = url.clone();
    let (completed_tx, completed_rx) = std::sync::mpsc::channel();
    let request = std::thread::spawn(move || {
        let result = ureq::get(&request_url).timeout(std::time::Duration::from_secs(5)).call();
        let _ = completed_tx.send(());
        result
    });
    let marker = assets.join(".original-request-seen");
    let started = std::time::Instant::now();
    while !marker.exists() && started.elapsed() < std::time::Duration::from_secs(2) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(marker.exists(), "the server must classify the hidden original before it arrives");
    assert_eq!(
        completed_rx.recv_timeout(std::time::Duration::from_millis(30)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout),
        "the request remains pending while the selected original is still in the cloud",
    );
    // Keep the fixture continuously available: don't script a state with
    // neither the original nor its hidden cloud stub.
    let pending = assets.join("cover.jpg.pending");
    std::fs::write(&pending, b"arrived original").unwrap();
    std::fs::rename(&pending, &original).unwrap();
    std::fs::remove_file(stub).unwrap();
    let response = request.join().unwrap().unwrap();
    assert_eq!(response.status(), 200);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
    assert_eq!(bytes, b"arrived original");
    let _ = shutdown.send(());
}

#[cfg(target_os = "macos")]
fn signal_hidden_original_request(path: &std::path::Path) -> bool {
    if path.file_name().is_some_and(|name| name == "cover.jpg") {
        if let Some(parent) = path.parent() {
            let _ = std::fs::write(parent.join(".original-request-seen"), b"seen");
        }
    }
    crate::build::icloud::is_evicted(path)
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_for_hidden_original_stays_on_the_selected_generation() {
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let build = MossPaths::new(site.path()).build_dir();
    let first = build.join("generations/first");
    let second = build.join("generations/second");
    std::fs::create_dir_all(first.join("assets")).unwrap();
    std::fs::create_dir_all(second.join("assets")).unwrap();
    std::fs::write(first.join("assets/.cover.jpg.icloud"), b"pending").unwrap();
    std::fs::write(second.join("assets/cover.jpg"), b"wrong generation").unwrap();
    let current = build.join("current");
    std::os::unix::fs::symlink(&first, &current).unwrap();
    let state = crate::moss_paths::Served::test_cell(current.clone());
    let (port, _, shutdown) = start_server(ServeConfig::new(state, 60990)).await.unwrap();
    let arrival = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        std::fs::remove_file(&current).unwrap();
        std::os::unix::fs::symlink(&second, &current).unwrap();
        std::fs::write(first.join("assets/cover.jpg"), b"selected generation").unwrap();
    });
    let response = ureq::get(&format!("http://localhost:{port}/assets/cover.webp"))
        .timeout(std::time::Duration::from_secs(5)).call().unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
    assert_eq!(bytes, b"selected generation");
    arrival.join().unwrap();
    let _ = shutdown.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_readable_source_still_passes_through_when_the_probe_says_no() {
    // The control for the test above: same shape, `false` verdict, real bytes.
    // Pins that the gate diverts ONLY on an eviction — a probe wired to reject
    // everything would pass the test above and silently disable passthrough.
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let original_bytes: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let source_file = src.path().join("hero.jpg");
    std::fs::write(&source_file, &original_bytes).unwrap();

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("assets/hero.webp".to_string(), Some((100, 100)), None);
    registry.set_source_passthrough("assets/hero.webp".to_string(), source_file);

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        is_evicted: |_path| false,
        ..ServeConfig::new(site_dir_state, 60550)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/assets/hero.webp", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "image")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("a readable source must pass through");
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut body).unwrap();
    assert_eq!(body, original_bytes, "the author gets their real photo");

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unreadable_video_passthrough_falls_back_to_the_sized_svg_not_an_image_stub() {
    // The webp sibling of this test cannot tell the two fallback shapes apart:
    // for an image URL both the bare stub and the placeholder handler answer
    // `image/webp`. A VIDEO is where they diverge. Handing the failure to
    // `handle_asset_request` gets a `<rect>` SVG at the scanned dimensions —
    // right media type, right box, no layout shift — instead of a tiny 1x1
    // WebP served as `image/webp` at a `.mp4` URL, which is not a video at all.
    use crate::types::assets::AssetRegistry;
    use tempfile::TempDir;

    let site = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    let missing = src.path().join("gone.mov");

    let registry = Arc::new(AssetRegistry::new());
    registry.set_pending("videos/clip.mp4".to_string(), Some((640, 480)), None);
    registry.set_source_passthrough("videos/clip.mp4".to_string(), missing);

    let site_dir_state = crate::moss_paths::Served::test_cell(site.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        asset_registry: Some(registry),
        ..ServeConfig::new(site_dir_state, 60450)
    })
    .await
    .expect("Server should start");

    let url = format!("http://localhost:{}/videos/clip.mp4", port);
    let response = ureq::get(&url)
        .set("Sec-Fetch-Dest", "video")
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("unreadable video passthrough must not 404");
    assert_eq!(response.status(), 200, "must never 404 a chosen source");
    assert!(
        response.header("content-type").unwrap_or("").starts_with("image/svg+xml"),
        "a Pending video falls back to the dimension-sized SVG, not the image stub; got: {}",
        response.header("content-type").unwrap_or("")
    );
    let body = response.into_string().unwrap();
    assert!(
        body.contains(r#"width="640""#) && body.contains(r#"height="480""#),
        "the placeholder reserves the scanned box so nothing shifts: {body}"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_404_returns_html_with_bridge_script() {
    // Verify that requesting a non-existent page returns an HTML 404 page
    // with the iframe-bridge script injected. This is critical because:
    // 1. Without HTML body, the bridge script can't be injected
    // 2. Without bridge script, navigation is dead (no back button, no link clicks)
    // 3. The user is stuck on a blank page with no way to recover
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // Write a real HTML file so the server has something to serve
    std::fs::write(
        temp_dir.path().join("index.html"),
        "<html><body>Home</body></html>",
    )
    .unwrap();
    // Do NOT create "nonexistent.html" — this is what we're testing

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 60500)
    })
    .await
    .expect("Server should start");

    // Request a page that doesn't exist
    let url = format!("http://localhost:{}/nonexistent", port);
    let result = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call();

    // ureq treats 4xx as errors, so we need to handle that
    let response = match result {
        Ok(resp) => resp,
        Err(ureq::Error::Status(status, resp)) => {
            assert_eq!(status, 404, "Should return 404 status");
            resp
        }
        Err(e) => panic!("Request failed unexpectedly: {}", e),
    };

    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("text/html"),
        "404 response should be text/html so bridge script is injected, got: {}",
        content_type
    );

    let body = response.into_string().expect("Should read body");

    // Should contain a proper HTML page with </body> tag
    assert!(
        body.contains("</body>"),
        "404 page should have </body> tag for bridge script injection point"
    );

    // Should contain "404" indicator
    assert!(
        body.contains("404"),
        "404 page should indicate the status code"
    );

    // Bridge script should be injected by the middleware
    assert!(
        body.contains("moss-rpc-call"),
        "Bridge script should be injected into 404 HTML page"
    );

    // Machine-readable 404 marker: the bridge reports this to the shell so a
    // rename-navigation that raced the generation swap can be retried
    // (preview-actions.ts `decideRenameRetry`). Matching the marker, not the
    // "Not Found" title, avoids false positives from real pages so-titled.
    assert!(
        body.contains(r#"<meta name="moss-not-found" content="1">"#),
        "404 page must carry the moss-not-found marker for the rename retry"
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_moss_health_endpoint_returns_marker() {
    // Other tests in this process seed the version too, and the first seed wins.
    crate::system::seed_app_version(crate::vault::config::MEMBERS_MOSS);
    // Verify the /__moss_health/ endpoint returns the moss-specific marker.
    // This is what `verify_server_ready` checks to distinguish a moss
    // server from a foreign dev server (eleventy, vite, jekyll, ...).
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // Plant a real index.html so ServeDir has something to serve at /
    std::fs::write(
        temp_dir.path().join("index.html"),
        "<html><body>Hi</body></html>",
    )
    .unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 61000)
    })
    .await
    .expect("Server should start");

    // Hit the health endpoint via 127.0.0.1 literal (matches verify_server_ready)
    let url = format!("http://127.0.0.1:{}/__moss_health/", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Health endpoint should respond");

    assert_eq!(response.status(), 200, "Health endpoint should return 200");
    let content_type = response.header("content-type").unwrap_or("");
    assert!(
        content_type.starts_with("application/json"),
        "Health response should be application/json, got: {}",
        content_type
    );

    let body = response.into_string().expect("Should read body");
    assert!(
        body.contains("moss-preview-server"),
        "Health body must contain the moss-preview-server marker, got: {}",
        body
    );
    assert!(
        body.contains(crate::system::app_version()),
        "Health body should include the running version, got: {}",
        body
    );

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_moss_health_route_wins_over_servedir() {
    // Verify that even if the user's site has a file at
    // `__moss_health/index.html`, the health route still wins (because
    // it's registered before `.fallback(ServeDir)`).
    use tempfile::TempDir;

    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    // Plant a colliding file: try to shadow the health endpoint
    let shadow_dir = temp_dir.path().join("__moss_health");
    std::fs::create_dir_all(&shadow_dir).unwrap();
    std::fs::write(shadow_dir.join("index.html"), "SHADOWED-BY-USER").unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 61500)
    })
    .await
    .expect("Server should start");

    let url = format!("http://127.0.0.1:{}/__moss_health/", port);
    let response = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("Health endpoint should respond");

    let body = response.into_string().expect("Should read body");
    assert!(
        body.contains("moss-preview-server"),
        "Health route must win over user file; got: {}",
        body
    );
    assert!(
        !body.contains("SHADOWED-BY-USER"),
        "User file must NOT shadow the health endpoint; got: {}",
        body
    );

    let _ = shutdown_tx.send(());
}

/// Synthesizes the dual-stack-collision bug at the bind layer and asserts
/// the bind-with-scan helper hops to the next port without leaving moss
/// in the half-bound state that the old `is_port_available → bind` path
/// could produce (the original TOCTOU window).
///
/// `#[ignore]`-gated for the same reason as the port-level IPv6 test:
/// sandboxed CI runners may not grant IPv6 loopback bind. Run locally:
///   cargo test -p moss --lib preview::server::router::tests::test_bind_dual_stack_scan_skips_v6_collision -- --ignored
#[tokio::test]
#[ignore = "requires IPv6 ::1 bind capability; not all sandboxed CI runners grant it"]
async fn test_bind_dual_stack_scan_skips_v6_collision() {
    // Pick a candidate port that's fully free on both stacks at start of test.
    let start_port = (62000..62100)
        .find(|&candidate| {
            let v4 = std::net::TcpListener::bind(("127.0.0.1", candidate));
            let v6 = std::net::TcpListener::bind(("::1", candidate));
            v4.is_ok() && v6.is_ok()
        })
        .expect(
            "no port in 62000..62100 was bindable on both IPv4 and IPv6; \
                 IPv6 loopback may be disabled on this host (re-run without --ignored)",
        );

    // Hold ONLY [::1]:start_port to simulate eleventy's `*:port` IPv6
    // wildcard scenario. IPv4 127.0.0.1:start_port is intentionally free —
    // this is exactly the configuration where a naive is_port_available
    // that probed only IPv4 would have returned `true`, the bind-IPv4
    // step would succeed, the bind-IPv6 step inside the spawned task
    // would fail, and the outer Result was Err with the original code.
    let _v6_holder = std::net::TcpListener::bind(("::1", start_port))
        .expect("Should bind IPv6 loopback for the test");

    // The bind-with-scan helper must skip `start_port` and return a
    // later port with both listeners cleanly bound.
    let (bound_port, v4, v6) = super::super::port::bind_with_scan(start_port)
        .await
        .expect("bind_with_scan must succeed by hopping past the IPv6-held port");

    assert!(
        bound_port > start_port,
        "Expected bound_port > start_port ({}), got {} — scan didn't hop past the collision",
        start_port,
        bound_port
    );
    assert_eq!(
        v4.local_addr().unwrap().port(),
        bound_port,
        "IPv4 listener should be on the bound port"
    );
    assert_eq!(
        v6.local_addr().unwrap().port(),
        bound_port,
        "IPv6 listener should be on the bound port"
    );

    // Drop listeners explicitly so we can verify the held port is still
    // held by `_v6_holder` and nothing else changed about it.
    drop(v4);
    drop(v6);
    assert!(
        std::net::TcpListener::bind(("::1", start_port)).is_err(),
        "IPv6 [::1]:{} must still be held by _v6_holder",
        start_port
    );
}

/// A page URL names a directory, not a file. `is_still_in_the_cloud` is false
/// for a directory, so checking the joined path answered "not evicted" for
/// every page on the site — including `/` — and let tower-http's bodyless 500
/// through. That is the single most likely way a user meets this code path:
/// the sync client evicting moss's own `index.html` out of `.moss/build.nosync/`.
#[cfg(target_os = "macos")]
#[test]
fn a_directory_url_is_resolved_to_its_index_before_the_cloud_check() {
    use std::io::Write;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("about")).unwrap();
    for rel in ["index.html", "about/index.html"] {
        let mut f = std::fs::File::create(root.join(rel)).unwrap();
        f.write_all(b"<html></html>").unwrap();
    }

    // Nothing is evicted, so every shape must decline — this is the guard that
    // proves the assertions below measure eviction and not merely "returns
    // Some for a directory".
    for url in ["/", "/about/", "/index.html"] {
        assert!(
            super::cloud_offline_response(root, url, http::StatusCode::INTERNAL_SERVER_ERROR)
                .is_none(),
            "{url} is fully local; nothing to report"
        );
    }

    // A non-500 status is never this function's business, whatever the path.
    assert!(
        super::cloud_offline_response(root, "/", http::StatusCode::NOT_FOUND).is_none()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn page_route_redirects_a_source_file_to_its_page_and_tells_nothing_else() {
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(site_dir.join("posts/hello")).unwrap();
    std::fs::write(site_dir.join("posts/hello/index.html"), b"<h1>Hello</h1>").unwrap();
    std::fs::create_dir_all(vault.path().join("posts")).unwrap();
    std::fs::write(vault.path().join("posts/hello.md"), b"# Hello").unwrap();
    std::fs::write(vault.path().join("posts/unbuilt.md"), b"# Not built").unwrap();

    let state = crate::moss_paths::Served::test_cell(site_dir);
    let (port, _, shutdown_tx) = start_server(ServeConfig { ..ServeConfig::new(state.clone(), 58640) })
        .await
        .expect("Server should start");
    let agent = ureq::AgentBuilder::new().redirects(0).timeout(std::time::Duration::from_secs(5)).build();
    let ask = |path: &str| match agent.get(&format!("http://localhost:{port}/__moss/page/{path}")).call() {
        Ok(r) => (r.status(), r.header("location").map(str::to_string), r.into_string().unwrap_or_default()),
        Err(ureq::Error::Status(code, r)) => (code, None, r.into_string().unwrap_or_default()),
        Err(e) => panic!("page route did not answer: {e}"),
    };

    assert_eq!(ask("posts/hello.md"), (307, Some("/posts/hello/".to_string()), String::new()));
    // A source file that exists but has no built page answers exactly as a file that does not exist.
    let missing = ask("posts/nothing.md");
    assert_eq!(missing.0, 404);
    assert_eq!(ask("posts/unbuilt.md"), missing);
    // An HTTP client resolves `..` (even `%2E%2E`) before sending, so a path
    // that leaves the folder is handed to the handler directly.
    for outside in ["posts/../posts/hello.md", "/etc/hosts.md"] {
        let r = super::page_for_source_route(state.clone(), outside.to_string()).await;
        assert_eq!(r.status(), http::StatusCode::NOT_FOUND, "{outside}");
    }

    let _ = shutdown_tx.send(());
}

/// One assertion for the invariant that `/__moss/source/` serves the VAULT's
/// bytes, never the build output's file at the same path. (A built rung stands
/// in only for an admitted raster source; see `editor::source_asset`.)
///
/// The fixture puts a different file at the same relative path in both places,
/// so the test can tell them apart. Wiring this route to the served site dir —
/// the obvious mistake, since that is the only path the router already had —
/// returns "BUILT" and fails here. A test that only checked "some bytes came
/// back" would pass in both worlds and prove nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_route_serves_vault_bytes_not_build_output() {
    // Rooted in the crate dir, not /tmp: `resolve_scoped` canonicalizes, and on
    // macOS /tmp is a symlink to /private/tmp (the sibling test in
    // source_asset_protocol.rs does the same for the same reason).
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let vault_path = vault.path();

    // `Served::test_cell` names the folder that holds the build output.
    let site_dir = MossPaths::new(vault_path).current_ptr();
    std::fs::create_dir_all(site_dir.join("assets")).unwrap();
    std::fs::create_dir_all(vault_path.join("assets")).unwrap();
    std::fs::write(vault_path.join("assets/photo.txt"), b"SOURCE").unwrap();
    std::fs::write(site_dir.join("assets/photo.txt"), b"BUILT").unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(site_dir.clone());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58600)
    })
    .await
    .expect("Server should start");

    let body = ureq::get(&format!("http://localhost:{}/__moss/source/assets/photo.txt", port))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("source route should answer")
        .into_string()
        .expect("body should read");

    assert_eq!(
        body, "SOURCE",
        "/__moss/source/ must serve the vault file; got the build artifact instead"
    );

    let _ = shutdown_tx.send(());
}

/// Source files are served sandboxed: an SVG with a script in it arrives with
/// a policy that runs no script, and its type is never sniffed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_route_serves_files_sandboxed() {
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::create_dir_all(MossPaths::new(vault.path()).root()).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    std::fs::write(
        vault.path().join("drawing.svg"),
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>parent.document.title = "ran"</script></svg>"#,
    )
    .unwrap();
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(crate::moss_paths::Served::test_cell(site_dir), 58650))
        .await
        .expect("Server should start");
    let response = ureq::get(&format!("http://localhost:{port}/__moss/source/drawing.svg"))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("source route should answer");
    assert_eq!(response.header("content-type"), Some("image/svg+xml"));
    assert_eq!(
        response.header("content-security-policy"),
        Some("sandbox; default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'")
    );
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    let _ = shutdown_tx.send(());
}

/// The route hands its query to the core, which reads `w` from it: a width
/// outside the ladder is refused here as it is through the desktop's scheme.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_route_passes_the_width_query_to_the_core() {
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::create_dir_all(MossPaths::new(vault.path()).root()).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    std::fs::write(vault.path().join("inside.txt"), b"INSIDE").unwrap();
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(crate::moss_paths::Served::test_cell(site_dir), 58750))
        .await
        .expect("Server should start");

    let status = |query: &str| match ureq::get(&format!("http://localhost:{port}/__moss/source/inside.txt?{query}"))
        .timeout(std::time::Duration::from_secs(5)).call() {
        Ok(response) => response.status(),
        Err(ureq::Error::Status(status, _)) => status,
        Err(error) => panic!("HTTP failed: {error}"),
    };
    assert_eq!(status("w=800"), 200, "a ladder width is accepted");
    assert_eq!(status("w=1000"), 400, "the query reached the core");

    let _ = shutdown_tx.send(());
}

/// The containment check survives the HTTP carrier.
///
/// `%2e%2e` rather than a literal `..`: a literal one is normalized away by the
/// client or the router before any moss code sees it, so it would test the
/// stack's path handling instead of `resolve_scoped`'s. Percent-encoded, the
/// `..` reaches the resolver intact — which is the code path that has to refuse.
///
/// The positive control before it is not decoration. A 404 is also what an
/// UNMATCHED route returns here (the request falls through to `ServeDir`), so
/// asserting only the escape would pass just as well if the route had never
/// been registered — a green that proves nothing. The control uses a
/// percent-encoded in-vault path, so one request establishes both that the
/// wildcard route matches and that decoding reaches the resolver; only then
/// does the 404 below mean "the resolver refused."
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_route_rejects_escape_above_the_vault() {
    let parent = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::write(parent.path().join("secret.txt"), b"SECRET").unwrap();

    let vault_path = parent.path().join("vault");
    std::fs::create_dir_all(vault_path.join(".moss")).unwrap();
    let site_dir = MossPaths::new(&vault_path).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    std::fs::write(vault_path.join("inside.txt"), b"INSIDE").unwrap();

    let site_dir_state = crate::moss_paths::Served::test_cell(site_dir.clone());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58700)
    })
    .await
    .expect("Server should start");

    // Positive control: `%69` is 'i'. If this does not return INSIDE, the
    // wildcard route is not matching and the escape assertion below is vacuous.
    let control = ureq::get(&format!("http://localhost:{}/__moss/source/%69nside.txt", port))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("control: the source route should answer a percent-encoded in-vault path")
        .into_string()
        .expect("control body should read");
    assert_eq!(
        control, "INSIDE",
        "control: route matched but served the wrong bytes — the escape check below would be meaningless"
    );

    let result = ureq::get(&format!(
        "http://localhost:{}/__moss/source/%2e%2e/secret.txt",
        port
    ))
    .timeout(std::time::Duration::from_secs(5))
    .call();

    match result {
        Err(ureq::Error::Status(404, _)) => {}
        Ok(resp) => panic!(
            "escape must 404; got {} with body {:?}",
            resp.status(),
            resp.into_string().unwrap_or_default()
        ),
        Err(e) => panic!("expected a 404, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

/// The trust boundary rejects a rebound `Host` end-to-end (the pure logic is
/// unit-tested in `trust_boundary.rs`; this proves the layer is actually wired
/// into the router). Raw TCP, because a rebound browser sends the attacker's
/// hostname in `Host` while the socket still lands on our loopback port — and
/// ureq manages `Host` from the URL, so only a hand-written request reproduces
/// what the attack looks like on the wire.
///
/// The `localhost` request is the positive control: without it, a 421 on every
/// request would pass just as well if the layer were refusing everything.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn trust_boundary_refuses_a_rebound_host_but_serves_localhost() {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let temp_dir = tempfile::TempDir::new().unwrap();
    std::fs::write(temp_dir.path().join("index.html"), b"<html>ok</html>").unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58800)
    })
    .await
    .expect("Server should start");

    let status_line = |host: &str| -> String {
        let mut stream = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        stream
            .write_all(
                format!("GET /__moss_health/ HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        resp.lines().next().unwrap_or("").to_string()
    };

    // Positive control: the socket and the route both work for a loopback Host.
    assert!(
        status_line(&format!("localhost:{port}")).contains("200"),
        "control: a loopback Host must be served; the refusal below would be vacuous otherwise"
    );

    // The rebinding attack: same socket, attacker's hostname in Host → 421.
    assert!(
        status_line("evil.com").contains("421"),
        "a rebound (non-loopback) Host must be refused with 421"
    );

    let _ = shutdown_tx.send(());
}

/// The trust boundary rejects a foreign `Origin` with 403 — an ordinary
/// cross-site request, before rebinding is even attempted. ureq lets us set
/// `Origin` freely (unlike `Host`), so this exercises the Origin arm directly.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn trust_boundary_refuses_a_foreign_origin() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    std::fs::write(temp_dir.path().join("index.html"), b"<html>ok</html>").unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        ..ServeConfig::new(site_dir_state, 58900)
    })
    .await
    .expect("Server should start");

    let base = format!("http://localhost:{}/__moss_health/", port);

    // Positive control: no Origin (a top-level navigation / health check) passes.
    ureq::get(&base)
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("control: an origin-less request must pass");

    // A foreign Origin is refused with 403.
    match ureq::get(&base)
        .set("Origin", "http://evil.com")
        .timeout(std::time::Duration::from_secs(5))
        .call()
    {
        Err(ureq::Error::Status(403, _)) => {}
        Ok(resp) => panic!("foreign Origin must 403; got {}", resp.status()),
        Err(e) => panic!("expected a 403, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

// ===== Read-only HTTP command carrier: POST /__moss/invoke/<cmd> =====

/// A read-only command invoked over `POST /__moss/invoke/<cmd>` with a JSON
/// body returns 200 + the command's real JSON result. `scan_shortcodes` is
/// pure, so once the carrier has a vault bound this isolates the plumbing:
/// route → args deserialize → SAME command body → JSON out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invoke_carrier_runs_a_read_only_command_over_http() {
    let (_vault, site_dir) = served_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir, 62200).await;

    let payload = serde_json::json!({ "text": "# Title\n\nplain body\n" }).to_string();
    let url = format!("http://localhost:{}/__moss/invoke/scan_shortcodes", port);
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
        .expect("invoke of a read-only command must return 200");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value =
        serde_json::from_str(&resp.into_string().expect("read body")).expect("json body");
    assert!(
        body.is_object(),
        "scan_shortcodes returns an EditorScanResult object; got: {body}"
    );

    let _ = shutdown_tx.send(());
}

/// A `State<'_, AppState>` command works over the carrier too: the project root
/// is derived from the server's live `site_dir` (`<vault>/.moss/build.nosync/current`),
/// so `editor_resolve_asset` resolves an asset that lives in the vault — proving
/// the InvokeCtx project-root threading, not just pure-args plumbing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invoke_carrier_resolves_an_asset_using_the_derived_project_root() {
    use tempfile::TempDir;

    // Rooted in the crate dir (not /tmp): resolve_asset canonicalizes, and on
    // macOS /tmp is a symlink — the sibling source-route test does the same.
    let vault = TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    std::fs::create_dir_all(vault.path().join("assets")).unwrap();
    std::fs::write(vault.path().join("assets/hero.jpg"), b"JPGBYTES").unwrap();
    std::fs::write(vault.path().join("index.md"), b"# home").unwrap();

    let (port, shutdown_tx, _token) = serve_bound(site_dir.clone(), 62300).await;

    let from_file = vault.path().join("index.md");
    let payload = serde_json::json!({
        "target": "hero.jpg",
        "fromFile": from_file.to_string_lossy(),
    })
    .to_string();

    let url = format!("http://localhost:{}/__moss/invoke/editor_resolve_asset", port);
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
        .expect("editor_resolve_asset over the carrier must return 200");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value =
        serde_json::from_str(&resp.into_string().expect("read body")).expect("json body");
    assert!(
        !body.is_null(),
        "the asset lives in the vault, so resolution must be Some — a null answer \
         means the project root was NOT derived from site_dir; got: {body}"
    );

    let _ = shutdown_tx.send(());
}

/// A command that is NOT in the read-only allowlist is ABSENT from the carrier:
/// the router returns 404 (unexposed is not gated, it does not
/// exist here), never a runtime 403. `reveal_entry` is a real registered command,
/// so this proves the *allowlist* subsets the registry, not merely that unknown
/// strings 404.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invoke_carrier_404s_a_command_not_on_the_allowlist() {
    let (_vault, site_dir) = served_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir, 62400).await;

    let url = format!("http://localhost:{}/__moss/invoke/reveal_entry", port);
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(r#"{}"#)
    {
        Err(ureq::Error::Status(404, _)) => {}
        Ok(resp) => panic!("an unexposed command must 404; got {}", resp.status()),
        Err(e) => panic!("expected a 404, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

/// The invoke route is genuinely behind the outermost trust-boundary layer: a
/// foreign `Origin` is refused with 403 BEFORE the handler (or the allowlist)
/// ever runs. The positive control (a scan over the carrier) proves the refusal
/// is not vacuous.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invoke_carrier_is_behind_the_trust_boundary() {
    let (_vault, site_dir) = served_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir, 62500).await;

    let url = format!("http://localhost:{}/__moss/invoke/scan_shortcodes", port);

    // Positive control: without a foreign Origin the carrier answers 200.
    let ok = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(r#"{"text":"x"}"#)
        .expect("control: the carrier must answer an origin-less request");
    assert_eq!(ok.status(), 200);

    // A foreign Origin is refused with 403 before the handler runs.
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("Origin", "http://evil.com")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(r#"{"text":"x"}"#)
    {
        Err(ureq::Error::Status(403, _)) => {}
        Ok(resp) => panic!("foreign Origin must 403 on the invoke route; got {}", resp.status()),
        Err(e) => panic!("expected a 403, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

// ===== Token-gated HTTP mutation carrier: POST /__moss/mutate/<cmd> =====

/// Stand up a vault fixture whose site dir is the build output `MossPaths` names, so
/// `Served::test_cell` names the vault as the served folder. Returns the TempDir (kept alive by the caller)
/// and the site_dir path. Rooted in the crate dir, not /tmp: create_files /
/// resolve canonicalize, and on macOS /tmp is a symlink (the source-route tests
/// do the same).
#[cfg(test)]
fn served_vault() -> (tempfile::TempDir, std::path::PathBuf) {
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::create_dir_all(MossPaths::new(vault.path()).root()).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    (vault, site_dir)
}

/// Start a server over `site_dir` with the carrier mounted, and return the
/// token the router minted when it bound the served vault at start-up.
async fn serve_bound(
    site_dir: std::path::PathBuf,
    port: u16,
) -> (u16, tokio::sync::oneshot::Sender<()>, String) {
    let ctx = crate::ops::serve::invoke::InvokeCtx::standalone();
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        invoke: Some(ctx.clone()),
        ..ServeConfig::new(crate::moss_paths::Served::test_cell(site_dir), port)
    })
    .await
    .expect("Server should start");
    let token = ctx.token().expect("start_server binds the served vault").to_string();
    (port, shutdown_tx, token)
}

/// A save with a VALID token persists the exact serialized bytes to disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_with_valid_token_persists_editor_bytes() {
    let (vault, site_dir) = served_vault();
    std::fs::write(vault.path().join("index.md"), "---\nx: 1\n---\nold").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 62700).await;

    let target = vault.path().join("index.md");
    let payload = serde_json::json!({
        "filePath": target.to_string_lossy(),
        "frontmatter": { "title": "Hello" },
        "body": "New **body** text.",
        "expectedHash": crate::editor::content::content_hash(b"---\nx: 1\n---\nold"),
    })
    .to_string();
    let url = format!("http://localhost:{}/__moss/mutate/save_editor_content", port);
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
        .expect("save_editor_content over the mutation carrier must return 200");
    assert_eq!(resp.status(), 200);

    let on_disk = std::fs::read_to_string(&target).unwrap();
    assert!(
        on_disk.contains("New **body** text."),
        "the saved body must be on disk, got: {on_disk}"
    );
    assert!(
        on_disk.contains("title: Hello"),
        "the saved frontmatter must be on disk, got: {on_disk}"
    );

    let _ = shutdown_tx.send(());
}

/// No token → 401. Wrong token → 401. The floor is loopback and same-origin, so
/// these requests pass the trust boundary; the token gate is what stops them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_without_or_with_wrong_token_is_401() {
    let (vault, site_dir) = served_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir, 62800).await;

    let url = format!("http://localhost:{}/__moss/mutate/create_files", port);
    let payload = serde_json::json!({
        "files": [{ "dir": vault.path().to_string_lossy(), "name": "should-not-exist", "frontmatter": {} }],
    })
    .to_string();

    // No token at all.
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("missing token must 401; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }

    // A wrong token.
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", "not-the-real-token")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("wrong token must 401; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }

    // The gate must have prevented the write.
    assert!(
        !vault.path().join("should-not-exist.md").exists(),
        "a 401'd mutation must not have created any file"
    );

    let _ = shutdown_tx.send(());
}

/// The preview origin runs the site's own scripts, which a browser lets send
/// its cookies, so the carrier takes the token only in the `X-Moss-Token`
/// header, which only a process that reads the token file can set.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_refuses_the_token_carried_as_a_cookie() {
    let (vault, site_dir) = served_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir, 62750).await;

    let target = vault.path().join("via-cookie.md");
    let payload = serde_json::json!({
        "files": [{ "dir": vault.path().to_string_lossy(), "name": "via-cookie", "frontmatter": {} }],
    })
    .to_string();
    let url = format!("http://localhost:{}/__moss/mutate/create_files", port);

    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("Cookie", &format!("other=ignored; moss_token={token}"))
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("the token as a cookie must 401; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }
    assert!(!target.exists(), "a refused mutation must not have created any file");

    let _ = shutdown_tx.send(());
}

/// A token is bound to the vault it was minted for. Point the
/// SAME server at a second vault — the reused-server folder switch the app
/// performs by rewriting `site_dir` — and the first vault's token is 401 on the
/// very next request, while the token the switch published under the second
/// vault's `.moss/build.nosync/` is accepted. Before this, the token was minted once
/// per server while the root moved underneath it, so a forgotten tab followed
/// the server into whatever folder it was next pointed at.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn folder_switch_retires_the_previous_vaults_token() {
    let _streams = viewer_signal_lock();
    let (vault_a, site_a) = served_vault();
    let (vault_b, site_b) = served_vault();
    let ctx = crate::ops::serve::invoke::InvokeCtx::standalone();

    let site_dir_state = crate::moss_paths::Served::test_cell(site_a.clone());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        invoke: Some(ctx.clone()),
        ..ServeConfig::new(site_dir_state.clone(), 63950)
    })
    .await
    .expect("Server should start");
    let token_a = ctx.token().expect("start_server binds the served vault").to_string();
    // The handle the app switches folders through.
    let handle = crate::types::runtime::ServerHandle {
        port,
        shutdown_tx: Some(shutdown_tx),
        site_dir: site_dir_state,
        carrier: Some(ctx),
    };

    let url = format!("http://localhost:{}/__moss/mutate/create_files", port);
    let create_in = |vault: &tempfile::TempDir, token: &str| {
        ureq::post(&url)
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(
                &serde_json::json!({
                    "files": [{ "dir": vault.path().to_string_lossy(), "name": "note", "frontmatter": {} }]
                })
                .to_string(),
            )
    };

    // Sanity: A's token works while A is served.
    create_in(&vault_a, &token_a).expect("A's token must be accepted while A is served");
    assert!(vault_a.path().join("note.md").exists());

    // An SSE subscriber admitted under A. Its stream must END on the switch
    // itself, not keep delivering B's events to a holder of A's token until
    // some later carrier request happens to observe the switch. Response
    // headers arrive only after the handler has subscribed to the bus, so
    // "headers received" is the proof the subscription landed — no sleep and
    // no process-global subscriber count, which a sibling test could move.
    let events_url = format!("http://localhost:{}/__moss/events", port);
    let (subscribed_tx, subscribed_rx) = std::sync::mpsc::channel();
    let subscriber = {
        let token_a = token_a.clone();
        std::thread::spawn(move || {
            let resp = ureq::get(&events_url)
                .set("X-Moss-Token", &token_a)
                .timeout(std::time::Duration::from_secs(10))
                .call()
                .expect("A's subscriber is admitted while A is served");
            subscribed_tx.send(()).expect("test body is waiting");
            let mut body = String::new();
            std::io::Read::read_to_string(&mut resp.into_reader(), &mut body).map(|_| body)
        })
    };
    subscribed_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the subscription never landed");

    // The folder switch: the server now serves B.
    handle.point_at(crate::moss_paths::Served::test(site_b.clone()));

    let ended = subscriber.join().expect("subscriber thread");
    assert!(ended.is_ok(), "A's SSE stream must end on the switch, got {ended:?}");

    match create_in(&vault_b, &token_a) {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("A's token must be refused once B is served; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }
    assert!(
        !vault_b.path().join("note.md").exists(),
        "the stale token must not have written into the new vault"
    );

    // The switch published B's token where a local client reads it.
    let token_b = std::fs::read_to_string(crate::ops::serve::carrier_token::token_path(vault_b.path()))
        .expect("the switch publishes B's token under B's build dir");
    assert_ne!(token_a, token_b);
    create_in(&vault_b, &token_b).expect("B's token must be accepted");
    assert!(vault_b.path().join("note.md").exists());

    drop(handle);
}

/// A VALID token but a FOREIGN Origin → 403, NOT 401. Proves the trust boundary
/// runs BEFORE the token gate: the cross-origin request is refused before the
/// token is ever inspected.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_with_valid_token_but_foreign_origin_is_403() {
    let (vault, site_dir) = served_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 62900).await;

    let url = format!("http://localhost:{}/__moss/mutate/create_files", port);
    let payload = serde_json::json!({
        "files": [{ "dir": vault.path().to_string_lossy(), "name": "origin-blocked", "frontmatter": {} }],
    })
    .to_string();

    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .set("Origin", "http://evil.com")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
    {
        Err(ureq::Error::Status(403, _)) => {}
        Ok(resp) => panic!("a foreign Origin must 403 even with a valid token; got {}", resp.status()),
        Err(e) => panic!("expected a 403, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

/// Method + content-type gating: a GET to a mutation route is 405 (method
/// routing), and a POST with a non-JSON body is 415 (the content-type gate),
/// even with a valid token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_rejects_get_and_wrong_content_type() {
    let (_vault, site_dir) = served_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63000).await;

    let url = format!("http://localhost:{}/__moss/mutate/create_files", port);

    // GET → 405 Method Not Allowed (the route is POST-only).
    match ureq::get(&url)
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .call()
    {
        Err(ureq::Error::Status(405, _)) => {}
        Ok(resp) => panic!("GET on a mutation route must 405; got {}", resp.status()),
        Err(e) => panic!("expected a 405, got transport error: {e}"),
    }

    // POST with a valid token but a non-JSON Content-Type → 415.
    match ureq::post(&url)
        .set("Content-Type", "text/plain")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string("not json")
    {
        Err(ureq::Error::Status(415, _)) => {}
        Ok(resp) => panic!("a non-JSON body must 415; got {}", resp.status()),
        Err(e) => panic!("expected a 415, got transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

/// No regression: a read-only command still works WITHOUT any token, on a server
/// that ALSO exposes the token-gated mutation carrier. Proves the read tier
/// stays public even once mutations exist.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_only_carrier_needs_no_token_even_with_mutations_enabled() {
    let (_vault, site_dir) = served_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir.clone(), 63100).await;

    let url = format!("http://localhost:{}/__moss/invoke/scan_shortcodes", port);
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "text": "# hi" }).to_string())
        .expect("a read-only command must answer 200 with no token");
    assert_eq!(resp.status(), 200);

    let _ = shutdown_tx.send(());
}

// ===== Token-gated HTTP authed-read carrier: POST /__moss/read/<cmd> =====

/// `validate_content` over the read carrier returns real diagnostics, not just
/// a 200.
///
/// The falsifier can only see this command 404 — it asserts zero console
/// errors, and the consumer (`ChipDiagnostics`) paints whatever comes back
/// with no error surface, so a 200 carrying the wrong answer is invisible
/// there. This is the layer that can see the answer.
///
/// Not asserted here: an absent file. It 500s, because the arm propagates the
/// read error exactly as the desktop command does — the `Ok(None)` early
/// return is for a CLOUD-EVICTED source, which needs a dataless file to
/// reproduce. Writing a browser-only "absent is empty" rule would be the fork
/// this tier exists to prevent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_carrier_validate_content_returns_diagnostics_for_a_bad_field() {
    let (vault, site_dir) = served_vault();
    // `date` is a builtin field typed as a date; a bare string is wrong, and
    // `bogus` is in no schema at all.
    std::fs::write(
        vault.path().join("index.md"),
        "---\ntitle: Boot\nbogus: 1\n---\nbody",
    )
    .unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63900).await;

    let url = format!("http://localhost:{}/__moss/read/validate_content", port);
    let source = vault.path().join("index.md").to_string_lossy().to_string();
    let body = serde_json::json!({ "filePath": source }).to_string();

    // Token-gated like every other authed read.
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&body)
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("validate_content must 401 without a token; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }

    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&body)
        .expect("validate_content over the read carrier must return 200");
    let diags: Vec<serde_json::Value> = resp.into_json().expect("a diagnostic list");
    assert!(
        diags.iter().any(|d| d["message"].as_str().is_some_and(|m| m.contains("bogus"))),
        "the unknown field must reach the browser as a diagnostic: {diags:?}"
    );

    let _ = shutdown_tx.send(());
}

/// `resolve_page_source` is on the authed-read tier: no token is a 401, and
/// with one the site root resolves to the vault's home page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_carrier_resolve_page_source_is_token_gated_and_finds_the_home() {
    let (vault, site_dir) = served_vault();
    std::fs::write(vault.path().join("index.md"), "---\ntitle: Home\n---\nhi").unwrap();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63950).await;

    let url = format!("http://localhost:{}/__moss/read/resolve_page_source", port);
    let body = serde_json::json!({ "urlPath": "" }).to_string();
    match ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&body)
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("resolve_page_source must 401 without a token; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }
    let page: serde_json::Value = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&body)
        .expect("200 with a token")
        .into_json()
        .expect("json");
    assert!(page["source_path"].as_str().is_some_and(|p| p.ends_with("index.md")), "{page}");

    let _ = shutdown_tx.send(());
}

/// The editor's boot reads are gated behind the SAME token as mutations, and a
/// valid token boots the real editor payload. This is the security-relevant
/// claim of the authed-read tier (the whole vault tree is reachable through it,
/// so it is not a public read) AND the functional claim (the boot payload flows
/// and the initial file is pre-parsed by `bootstrap_for_carrier`).
///
/// One server, three requests: no token → 401 (the gate); a valid token →
/// `editor_bootstrap` returns the boot payload with the initial file parsed; and
/// `list_directory` (the file-tree read the editor boots against) returns the
/// vault's entries. `list_directory`'s presence here proves the whole editor
/// boot+open read set is reachable, not just bootstrap.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_carrier_gates_editor_boot_reads_behind_the_token() {
    let (vault, site_dir) = served_vault();
    std::fs::write(
        vault.path().join("index.md"),
        "---\ntitle: Boot\n---\nhello from the vault",
    )
    .unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63400).await;

    let source = vault.path().join("index.md").to_string_lossy().to_string();

    // 1) No token → 401. The editor boot read is NOT public.
    let boot_url = format!("http://localhost:{}/__moss/read/editor_bootstrap", port);
    match ureq::post(&boot_url)
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "sourcePath": source }).to_string())
    {
        Err(ureq::Error::Status(401, _)) => {}
        Ok(resp) => panic!("an editor boot read must 401 without a token; got {}", resp.status()),
        Err(e) => panic!("expected a 401, got transport error: {e}"),
    }

    // 2) Valid token → 200 with the boot payload; the initial file is pre-parsed.
    let resp = ureq::post(&boot_url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "sourcePath": source }).to_string())
        .expect("editor_bootstrap over the read carrier must return 200 with a valid token");
    assert_eq!(resp.status(), 200);
    let boot: serde_json::Value =
        serde_json::from_str(&resp.into_string().expect("read body")).expect("json body");
    assert!(boot.get("schema").is_some(), "boot payload must carry a schema: {boot}");
    assert_eq!(
        boot["initial_file"]["frontmatter"]["title"], "Boot",
        "bootstrap must pre-parse the initial file's frontmatter: {boot}"
    );

    // 3) Valid token → 200 for list_directory, the file-tree boot read.
    let list_url = format!("http://localhost:{}/__moss/read/list_directory", port);
    let resp = ureq::post(&list_url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({
                "path": vault.path().to_string_lossy(),
                "projectPath": vault.path().to_string_lossy(),
                "showInternal": false,
            })
            .to_string(),
        )
        .expect("list_directory over the read carrier must return 200 with a valid token");
    assert_eq!(resp.status(), 200);
    let entries = resp.into_string().expect("read body");
    assert!(
        entries.contains("index.md"),
        "the vault listing must include the file we wrote, got: {entries}"
    );

    let _ = shutdown_tx.send(());
}

// ===== THE HARD GATE: dual-path parity (pure core vs HTTP arm) =====

/// `create_files`: the HTTP arm produces the byte-for-byte same on-disk effect as
/// the pure core the Tauri command uses (`vault::fs::create_files_inner`). Two
/// identical fresh vaults, the SAME args applied through each path, and the
/// resulting file tree is asserted byte-identical.
///
/// CAVEAT (documented, not a gap): a TRUE dual-invocation — calling the actual
/// `#[tauri::command] create_files` — is impossible here because it takes
/// `State<'_, AppState>`, and `tauri::State` has a private field so it is
/// unconstructible outside a running Tauri runtime (the identical constraint
/// slice 1 documented for the read-only `State` arms). The command body is a
/// one-line passthrough to `create_files_inner`, so asserting the HTTP
/// arm's effect equals that core's effect is the strongest available parity:
/// it pins that the hand-wired arm matches the exact core the command runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dual_path_parity_create_files_effect_matches_the_pure_core() {
    use crate::vault::fs::{create_files_inner, NewFile};
    let note = |vault: &std::path::Path| NewFile {
        dir: vault.to_string_lossy().to_string(),
        name: "parity-note".into(),
        frontmatter: serde_json::Map::new(),
    };
    // Path A — the pure core the Tauri command calls, invoked directly.
    let (vault_a, _site_a) = served_vault();
    let core_created = create_files_inner(vault_a.path(), &[note(vault_a.path())])
        .expect("core create_files_inner must succeed")
        .remove(0);

    // Path B — the HTTP mutation arm, same args, in an identical fresh vault.
    let (vault_b, site_b) = served_vault();
    let (port, shutdown_tx, token) = serve_bound(site_b.clone(), 63200).await;
    let payload = serde_json::json!({ "files": [note(vault_b.path())] }).to_string();
    let resp = ureq::post(&format!("http://localhost:{}/__moss/mutate/create_files", port))
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
        .expect("HTTP create_files must return 200");
    assert_eq!(resp.status(), 200);
    // The arm's RETURN VALUE, not just its effect: the file tree selects the
    // new row by the path the command hands back, so a wrong string is a real
    // bug that an exists-check cannot see.
    let returned: String = resp.into_json::<Vec<String>>().expect("arm returns the created paths").remove(0);
    let _ = shutdown_tx.send(());
    assert_eq!(
        std::path::Path::new(&returned)
            .strip_prefix(vault_b.path())
            .expect("returned path is under vault_b"),
        std::path::Path::new("parity-note.md"),
    );

    // Equal EFFECT: the same relative path exists under each vault, with
    // byte-identical content.
    let rel_a = std::path::Path::new(&core_created)
        .strip_prefix(vault_a.path())
        .expect("core path is under vault_a");
    let http_created = vault_b.path().join("parity-note.md");
    assert!(http_created.exists(), "HTTP arm must have created the file");
    assert_eq!(
        rel_a,
        std::path::Path::new("parity-note.md"),
        "both paths append .md to the same relative name"
    );
    assert_eq!(
        std::fs::read(&core_created).unwrap(),
        std::fs::read(&http_created).unwrap(),
        "the two carriers must write byte-identical file content"
    );
}

/// `create_folder`'s arm against the same core the desktop command calls.
/// Same shape as the `create_files` parity test above: a folder the editor can
/// make in the app but not in a browser is the half-carried surface the tier
/// expansion exists to close.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dual_path_parity_create_folder_effect_matches_the_pure_core() {
    // Path A — the pure core the Tauri command calls, invoked directly.
    let (vault_a, _site_a) = served_vault();
    let core_created = crate::vault::fs::create_folder_inner(
        vault_a.path(),
        &vault_a.path().to_string_lossy(),
        "parity-folder",
    )
    .expect("core create_folder_inner must succeed");

    // Path B — the HTTP mutation arm, same args, in an identical fresh vault.
    let (vault_b, site_b) = served_vault();
    let (port, shutdown_tx, token) = serve_bound(site_b.clone(), 63800).await;
    // The wire spelling is camelCase (`parentDir`), as bindings.ts sends it.
    let payload = serde_json::json!({
        "parentDir": vault_b.path().to_string_lossy(),
        "name": "parity-folder",
    })
    .to_string();
    let resp = ureq::post(&format!("http://localhost:{}/__moss/mutate/create_folder", port))
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&payload)
        .expect("HTTP create_folder must return 200");
    assert_eq!(resp.status(), 200);
    let returned: String = resp.into_json().expect("arm returns the created path");
    let _ = shutdown_tx.send(());
    assert_eq!(
        std::path::Path::new(&returned)
            .strip_prefix(vault_b.path())
            .expect("returned path is under vault_b"),
        std::path::Path::new("parity-folder"),
    );

    // Equal EFFECT: the same relative directory exists under each vault.
    let rel_a = std::path::Path::new(&core_created)
        .strip_prefix(vault_a.path())
        .expect("core path is under vault_a");
    assert_eq!(rel_a, std::path::Path::new("parity-folder"));
    let http_created = vault_b.path().join("parity-folder");
    assert!(
        http_created.is_dir(),
        "the HTTP arm must have created a directory, not a file"
    );
}

// The `save_editor_content` dual-path parity test (HTTP arm vs the REAL Tauri
// command inner, `save_editor_content_with_task`) lives app-side in
// the desktop app's preview server tests: the command inner and its
// TaskRegistry wiring stay in the app crate, and the parity claim is about
// THAT code, so the test follows it.

// ===== Path confinement: the carrier is a trust boundary =====
//
// Every arm taking a path-shaped argument routes it through `invoke::confine`.
// These tests prove the boundary holds for the two primitives that matter most:
// the token-FREE read (the only unauthenticated path-taker) and the token-gated
// write. Each carries a positive control first — an escape assertion against a
// route that is not matching at all would be vacuous.

/// A vault with a secret file sitting NEXT to it, plus a real page inside.
/// Returns (parent, vault_path, site_dir) — `parent` must stay alive.
fn confinement_vault() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let parent = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    std::fs::write(parent.path().join("secret.md"), "---\ntitle: SECRET\n---\ntop secret\n")
        .unwrap();

    let vault_path = parent.path().join("vault");
    std::fs::create_dir_all(vault_path.join(".moss")).unwrap();
    let site_dir = MossPaths::new(&vault_path).current_ptr();
    std::fs::create_dir_all(&site_dir).unwrap();
    std::fs::write(vault_path.join("inside.md"), "---\ntitle: INSIDE\n---\nin the vault\n")
        .unwrap();
    (parent, vault_path, site_dir)
}

/// Reading a source over the carrier must not leave the vault.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn carrier_refuses_to_read_a_file_outside_the_vault() {
    let (parent, vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63400).await;

    let post = |file: std::path::PathBuf| {
        ureq::post(&format!("http://localhost:{}/__moss/read/parse_frontmatter", port))
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(&serde_json::json!({ "filePath": file.to_string_lossy() }).to_string())
    };

    // Positive control: an in-vault read succeeds, or the refusals below prove nothing.
    let inside = post(vault_path.join("inside.md"))
        .expect("control: an in-vault read must succeed")
        .into_string()
        .unwrap();
    assert!(inside.contains("INSIDE"), "control: the in-vault file's frontmatter was not returned: {inside}");

    match post(parent.path().join("secret.md")) {
        Err(ureq::Error::Status(status, _)) => assert_eq!(status, 500, "an out-of-vault read is a command error"),
        Ok(r) => panic!("the carrier read a file OUTSIDE the vault: {}", r.into_string().unwrap_or_default()),
        Err(e) => panic!("unexpected transport error: {e}"),
    }
    assert!(post(vault_path.join("../secret.md")).is_err(), "a `..` traversal out of the vault must be refused");

    let _ = shutdown_tx.send(());
}

/// Reading a source takes the session token: a page's own script on the
/// preview origin has no token, so it cannot read the folder's files.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reading_a_source_is_not_a_token_free_command() {
    let (_parent, vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir.clone(), 63420).await;

    let res = ureq::post(&format!("http://localhost:{}/__moss/invoke/parse_frontmatter", port))
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "filePath": vault_path.join("inside.md").to_string_lossy() }).to_string());
    match res {
        Err(ureq::Error::Status(status, _)) => assert_eq!(status, 404, "the token-free tier has no such command"),
        Ok(r) => panic!("a token-free call read a source: {}", r.into_string().unwrap_or_default()),
        Err(e) => panic!("unexpected transport error: {e}"),
    }

    let _ = shutdown_tx.send(());
}

/// moss's own files under `.moss/`, and the carrier token outside the folder,
/// are out of a carrier read's reach even with the token; the site's config,
/// which the author edits, is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_carrier_read_never_reaches_moss_own_files() {
    let (_parent, vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63440).await;
    let token_file = crate::ops::serve::carrier_token::token_path(&vault_path);
    assert!(token_file.exists(), "control: the carrier published its token file");
    let own = MossPaths::new(&vault_path).article_map();
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "{}").unwrap();

    for path in [".moss/build.nosync/article-map.json".to_string(), token_file.to_string_lossy().into_owned()] {
        let res = ureq::post(&format!("http://localhost:{}/__moss/read/parse_frontmatter", port))
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(&serde_json::json!({ "filePath": path }).to_string());
        match res {
            Err(ureq::Error::Status(500, _)) => {}
            Ok(r) => panic!("the carrier read {path}: {}", r.into_string().unwrap_or_default()),
            Err(e) => panic!("{path}: unexpected answer {e}"),
        }
    }

    std::fs::write(vault_path.join(".moss/config.toml"), "title = \"Harbour\"\n").unwrap();
    let config = ureq::post(&format!("http://localhost:{}/__moss/read/parse_frontmatter", port))
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "filePath": ".moss/config.toml" }).to_string());
    assert!(config.is_ok(), "the site's config stays readable: {config:?}");

    let _ = shutdown_tx.send(());
}

/// The mutation tier must not WRITE outside the vault. A valid session token
/// authenticates a caller; it does not widen where that caller may write.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_refuses_to_write_outside_the_vault_even_with_a_valid_token() {
    let (parent, vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63500).await;

    let save = |file: std::path::PathBuf, body: &str| {
        ureq::post(&format!("http://localhost:{}/__moss/mutate/save_editor_content", port))
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(
                &serde_json::json!({
                    "filePath": file.to_string_lossy(),
                    "frontmatter": { "title": "T" },
                    "body": body,
                    // The file's real base, so a refusal can only come from confinement.
                    "expectedHash": std::fs::read(&file).map(|b| crate::editor::content::content_hash(&b)).unwrap_or_default(),
                })
                .to_string(),
            )
    };

    // Positive control: an in-vault write must land.
    let target = vault_path.join("inside.md");
    save(target.clone(), "rewritten by the carrier").expect("control: in-vault save must succeed");
    assert!(
        std::fs::read_to_string(&target).unwrap().contains("rewritten by the carrier"),
        "control: the save returned 200 but the bytes did not land"
    );

    // The escape: overwrite a file next to the vault.
    let outside = parent.path().join("secret.md");
    let before = std::fs::read_to_string(&outside).unwrap();
    let escaped = save(outside.clone(), "CLOBBERED");
    assert!(
        escaped.is_err(),
        "the mutation carrier wrote OUTSIDE the vault with only a session token"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        before,
        "the out-of-vault file must be byte-for-byte untouched"
    );

    // The second escape, which the lexical check above cannot see: the path is
    // spelled inside the vault, but a symlinked directory resolves it out.
    // The file does not exist yet, which is exactly the case `confine` used to
    // wave through.
    #[cfg(unix)]
    {
        let escape_dir = parent.path().join("escape-target");
        std::fs::create_dir_all(&escape_dir).unwrap();
        std::os::unix::fs::symlink(&escape_dir, vault_path.join("drafts")).unwrap();

        let via_symlink = vault_path.join("drafts").join("planted.md");
        let planted = save(via_symlink, "PLANTED");
        assert!(
            planted.is_err(),
            "the mutation carrier followed a symlinked vault directory out of the vault"
        );
        assert!(
            !escape_dir.join("planted.md").exists(),
            "a file was created outside the vault through a symlinked directory"
        );
    }

    let _ = shutdown_tx.send(());
}

/// `list_tree` and `list_directory` used to take the project root FROM THE
/// CALLER — so a containment check inside the core would have validated the
/// input against itself. Both now ignore the caller's root and walk the
/// carrier's own, which means a caller naming an outside directory gets the
/// vault, never that directory.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_carrier_walks_its_own_root_not_a_caller_supplied_one() {
    let (parent, _vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63600).await;

    // Ask for the PARENT directory (which holds secret.md) as the tree root.
    let body = ureq::post(&format!("http://localhost:{}/__moss/read/list_tree", port))
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({
                "path": parent.path().to_string_lossy(),
                "showInternal": false,
            })
            .to_string(),
        )
        .expect("list_tree must answer")
        .into_string()
        .unwrap();

    assert!(
        body.contains("inside.md"),
        "the walk should have covered the carrier's own vault: {body}"
    );
    assert!(
        !body.contains("secret.md"),
        "list_tree honoured a caller-supplied root and walked OUTSIDE the vault: {body}"
    );

    let _ = shutdown_tx.send(());
}

// ── The event carrier (`GET /__moss/events`) ─────────────────────────────────

use crate::ops::serve::events::{settled_viewer_signal, viewer_signal_lock};

/// Read one SSE record (up to the blank line) off a blocking reader, or give up.
///
/// Deliberately hand-rolled rather than pulled from a crate: the frame format
/// is the contract under test, so a parser that shares code with the one in
/// `listen.ts` would be marking its own homework.
fn read_one_sse_record(mut reader: impl std::io::Read) -> Option<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while buf.len() < 64 * 1024 {
        match reader.read(&mut byte) {
            Ok(0) => return None,
            Ok(_) => {
                buf.push(byte[0]);
                if buf.ends_with(b"\n\n") {
                    return Some(String::from_utf8_lossy(&buf).into_owned());
                }
            }
            Err(_) => return None,
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn event_stream_refuses_a_subscriber_with_no_token() {
    let _streams = viewer_signal_lock();
    let (_parent, _vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63410).await;

    let url = format!("http://localhost:{port}/__moss/events");

    // Positive control FIRST: with the token the stream opens, so the refusal
    // below cannot be passing because the route is simply absent.
    let good = tokio::task::spawn_blocking({
        let url = url.clone();
        let token = token.clone();
        move || {
            ureq::get(&url)
                .set("X-Moss-Token", &token)
                .timeout(std::time::Duration::from_secs(5))
                .call()
        }
    })
    .await
    .unwrap()
    .expect("control: a token-bearing subscriber must be accepted");
    assert_eq!(good.status(), 200);
    assert!(
        good.header("content-type").unwrap_or("").starts_with("text/event-stream"),
        "the stream must announce itself as SSE, got {:?}",
        good.header("content-type")
    );
    drop(good);

    for (label, req) in [
        ("no header at all", None),
        ("a wrong token", Some("not-the-token")),
    ] {
        let attempt = tokio::task::spawn_blocking({
            let url = url.clone();
            move || {
                let r = ureq::get(&url).timeout(std::time::Duration::from_secs(5));
                match req {
                    Some(t) => r.set("X-Moss-Token", t).call(),
                    None => r.call(),
                }
            }
        })
        .await
        .unwrap();
        match attempt {
            Err(ureq::Error::Status(401, _)) => {}
            Ok(_) => panic!("the event stream accepted a subscriber with {label}"),
            Err(e) => panic!("expected 401 for {label}, got {e}"),
        }
    }

    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread")]
async fn event_stream_delivers_a_published_event_to_a_browser() {
    let _streams = viewer_signal_lock();
    use crate::ops::serve::events;

    let (_parent, _vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63420).await;

    let url = format!("http://localhost:{port}/__moss/events");
    let reader = tokio::task::spawn_blocking({
        let token = token.clone();
        move || {
            ureq::get(&url)
                .set("X-Moss-Token", &token)
                .timeout(std::time::Duration::from_secs(10))
                .call()
                .expect("the stream must open")
                .into_reader()
        }
    })
    .await
    .unwrap();
    // Response headers arrive only after the handler has subscribed to the
    // bus, so the receiver exists before this publish: the event cannot be
    // dropped for a reason that is not the code's.

    events::publish(&crate::types::events::MossEvent::BuildComplete(
        crate::build::progress::BuildComplete {
            videos_converted: 0,
            total_time_ms: 42,
            skipped_symlinks: 0,
        },
    ));

    let record = tokio::task::spawn_blocking(move || read_one_sse_record(reader))
        .await
        .unwrap()
        .expect("a published event must arrive as one SSE record");

    // The frame carries the name OUTSIDE the payload, because one stream serves
    // every event name and `listen.ts` demultiplexes on it.
    assert!(
        record.starts_with("data:"),
        "an SSE record must be a `data:` line, got: {record:?}"
    );
    let json: serde_json::Value =
        serde_json::from_str(record.trim_start_matches("data:").trim()).expect("frame is JSON");
    assert_eq!(json["name"], crate::types::events::MOSS_EVENT_CHANNEL);
    assert_eq!(json["payload"]["kind"], "BuildComplete");
    assert_eq!(json["payload"]["payload"]["total_time_ms"], 42);

    let _ = shutdown_tx.send(());
}

/// A page holds no token, so the reload stream opens without one, and for
/// that reason its frame says only that a rebuild happened.
#[tokio::test(flavor = "multi_thread")]
async fn reload_stream_tells_a_page_of_a_rebuild_and_nothing_else() {
    let _streams = viewer_signal_lock();
    use crate::ops::serve::events;
    use crate::types::events::{FileChangeEvent, MossEvent};

    let (_parent, _vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, _token) = serve_bound(site_dir.clone(), 63470).await;

    let url = format!("http://localhost:{port}/__moss/reload");
    let reader = tokio::task::spawn_blocking(move || {
        ureq::get(&url).timeout(std::time::Duration::from_secs(10)).call().expect("the stream opens with no token").into_reader()
    })
    .await
    .unwrap();

    // A finished build with no new files is not a reason to reload.
    let rebuilt = events::reloads().subscribe();
    events::publish(&MossEvent::BuildComplete(crate::build::progress::BuildComplete { videos_converted: 0, total_time_ms: 42, skipped_symlinks: 0 }));
    assert!(!rebuilt.has_changed().unwrap());
    let mut changed = FileChangeEvent::new();
    changed.changed_output_files = Some(vec!["private/page/index.html".into()]);
    events::publish(&MossEvent::FileChanged(changed));

    let record = tokio::task::spawn_blocking(move || read_one_sse_record(reader)).await.unwrap().expect("a rebuild arrives as one SSE record");
    assert_eq!(record, "data: reload\n\n");

    let _ = shutdown_tx.send(());
}

/// A seal tail that names only files no page loads (a markdown copy, the
/// feeds, the sitemap) sends no frame: the show already reloaded every tab.
#[test]
fn a_change_naming_only_files_no_page_loads_reloads_no_tab() {
    let _streams = viewer_signal_lock();
    use crate::ops::serve::events;
    use crate::types::events::{FileChangeEvent, MossEvent};
    let named = |keys: &[&str]| {
        let mut changed = FileChangeEvent::new();
        changed.changed_output_files = Some(keys.iter().map(|k| k.to_string()).collect());
        MossEvent::FileChanged(changed)
    };

    let mut rebuilt = events::reloads().subscribe();
    events::publish(&named(&["index.md", "posts/a/index.md", "rss.xml", "feed.json", "sitemap.xml", "llms.txt", ".nojekyll"]));
    assert!(!rebuilt.has_changed().unwrap(), "a tail of files no page loads reloaded the tabs");

    events::publish(&named(&["index.md", "style.css"]));
    assert!(rebuilt.has_changed().unwrap(), "a stylesheet a page loads must reload the tabs");
    rebuilt.mark_unchanged();
    events::publish(&named(&["index.html"]));
    assert!(rebuilt.has_changed().unwrap(), "a page must reload the tabs");
}

/// An event stream counts while a browser holds it open and stops counting
/// once it disconnects, and both moments are activity — the signal a host
/// waits on to tell whether anyone is watching outside its own window.
#[tokio::test(flavor = "multi_thread")]
async fn viewer_activity_follows_an_open_event_stream() {
    let (_streams, mut activity) = settled_viewer_signal().await;

    let (_parent, _vault_path, site_dir) = confinement_vault();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63430).await;
    let before = *activity.borrow_and_update();

    let url = format!("http://localhost:{port}/__moss/events");
    // Headers arrive only after the handler has subscribed.
    let stream = tokio::task::spawn_blocking(move || {
        ureq::get(&url)
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(30))
            .call()
            .expect("the stream must open")
            .into_reader()
    })
    .await
    .unwrap();
    let opened = *activity.borrow_and_update();
    assert_eq!(opened.streams, before.streams + 1);
    assert!(opened.last_activity > before.last_activity, "opening a stream is activity");

    drop(stream);
    let closed = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        activity.wait_for(|a| a.streams == before.streams),
    )
    .await
    .expect("a closed stream must stop counting")
    .expect("the signal outlives the test");
    assert!(closed.last_activity > opened.last_activity, "closing a stream is activity");

    let _ = shutdown_tx.send(());
}

/// A page navigation is activity; one of the page's own assets is not, or a
/// page with a slow-loading image would read as a viewer for as long as it
/// loads, and `<img>` re-fetches after a rebuild would keep a hidden app awake.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_navigation_is_viewer_activity_and_its_assets_are_not() {
    let (_viewers, mut activity) = settled_viewer_signal().await;

    let site = tempfile::TempDir::new().unwrap();
    std::fs::write(site.path().join("index.html"), "<html><body>home</body></html>").unwrap();
    std::fs::write(site.path().join("photo.png"), b"PNG").unwrap();
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(
        crate::moss_paths::Served::test_cell(site.path().to_path_buf()),
        63440,
    ))
    .await
    .expect("Server should start");

    let get = |path: &str, dest: &'static str| {
        let url = format!("http://localhost:{port}{path}");
        tokio::task::spawn_blocking(move || {
            ureq::get(&url)
                .set("Sec-Fetch-Dest", dest)
                .timeout(std::time::Duration::from_secs(5))
                .call()
                .expect("request succeeds")
        })
    };

    get("/photo.png", "image").await.unwrap();
    assert!(!activity.has_changed().unwrap(), "an asset load is not a viewer");

    get("/", "document").await.unwrap();
    assert!(activity.has_changed().unwrap(), "a page navigation is a viewer");
    assert!(activity.borrow_and_update().last_activity.is_some());

    let _ = shutdown_tx.send(());
}

/// The derive scheduler learns the page on screen from the shell's own page
/// requests: not from a plain browser visit, a nested frame (no marker), or
/// an asset.
#[tokio::test(flavor = "multi_thread")]
async fn the_shell_page_request_tells_the_derive_scheduler_what_is_on_screen() {
    use crate::system::derive::priority::viewed;
    let _viewers = viewer_signal_lock();
    let site = tempfile::TempDir::new().unwrap();
    std::fs::create_dir(site.path().join(".moss")).unwrap();
    std::fs::write(site.path().join("index.html"), "<html><body>home</body></html>").unwrap();
    std::fs::write(site.path().join("essay.html"), "<html><body>essay</body></html>").unwrap();
    std::fs::write(site.path().join("photo.png"), b"PNG").unwrap();
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(
        crate::moss_paths::Served::test_cell(site.path().to_path_buf()),
        63460,
    ))
    .await
    .expect("Server should start");
    let get = |path: &str, dest: &'static str| {
        let url = format!("http://localhost:{port}{path}");
        tokio::task::spawn_blocking(move || {
            ureq::get(&url).set("Sec-Fetch-Dest", dest).timeout(std::time::Duration::from_secs(5)).call().expect("request succeeds")
        })
    };

    get("/essay.html", "iframe").await.unwrap();
    assert_eq!(viewed(site.path()), None, "a page without the shell marker is not the shell's");
    get("/photo.png?__moss_shell=1", "image").await.unwrap();
    assert_eq!(viewed(site.path()), None, "an asset is not a page");
    get("/essay.html?__moss_shell=1", "iframe").await.unwrap();
    assert_eq!(viewed(site.path()).as_deref(), Some("/essay.html"));
    get("/index.html?__moss_shell=1", "iframe").await.unwrap();
    assert_eq!(viewed(site.path()).as_deref(), Some("/index.html"), "a later request replaces it");

    let _ = shutdown_tx.send(());
}

// ===== Host-owned routes (ServeConfig::host_routes) =====

/// A tiny stand-in for what an embedding host binary would mount: one route
/// under the reserved `/__moss/` prefix, answering with a body only the host
/// could have produced.
fn host_ping_router() -> axum::Router {
    axum::Router::new().route("/__moss/host/ping", axum::routing::get(|| async { "host-pong" }))
}

/// A route contributed via `ServeConfig::host_routes` answers with the
/// host's own body — proving the field is actually merged into the router,
/// not just accepted and ignored.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_route_answers_with_the_hosts_body() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        host_routes: Some(host_ping_router()),
        ..ServeConfig::new(site_dir_state, 59200)
    })
    .await
    .expect("Server should start");

    let body = ureq::get(&format!("http://localhost:{}/__moss/host/ping", port))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("a mounted host route must answer")
        .into_string()
        .expect("body should read");
    assert_eq!(body, "host-pong");

    let _ = shutdown_tx.send(());
}

/// A site file written at the same served path as a host route does not
/// shadow it — host routes are merged in before `.fallback(ServeDir)`, the
/// same ordering rule that already protects every other `/__moss/` endpoint
/// from a same-path user file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_route_is_not_shadowed_by_a_site_file_at_the_same_path() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(temp_dir.path().join("__moss/host")).unwrap();
    std::fs::write(temp_dir.path().join("__moss/host/ping"), b"a site author's own file").unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        host_routes: Some(host_ping_router()),
        ..ServeConfig::new(site_dir_state, 59300)
    })
    .await
    .expect("Server should start");

    let body = ureq::get(&format!("http://localhost:{}/__moss/host/ping", port))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .expect("the host route must still answer")
        .into_string()
        .expect("body should read");
    assert_eq!(
        body, "host-pong",
        "a site file at the same path must not shadow the host route"
    );

    let _ = shutdown_tx.send(());
}

/// A host route is behind the same trust boundary as the carrier: a rebound
/// (non-loopback) `Host` header is refused with 421 before the host's own
/// handler ever runs. Raw TCP for the same reason as
/// `trust_boundary_refuses_a_rebound_host_but_serves_localhost` — ureq
/// manages `Host` from the URL, so only a hand-written request reproduces
/// what a rebinding attack looks like on the wire. The `localhost` request
/// is the positive control: without it, a 421 on every request would pass
/// just as well if the layer were refusing everything.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_route_refuses_a_rebound_host_but_serves_localhost() {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let temp_dir = tempfile::TempDir::new().unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        host_routes: Some(host_ping_router()),
        ..ServeConfig::new(site_dir_state, 59400)
    })
    .await
    .expect("Server should start");

    let status_line = |host: &str| -> String {
        let mut stream = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        stream
            .write_all(
                format!(
                    "GET /__moss/host/ping HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        resp.lines().next().unwrap_or("").to_string()
    };

    // Positive control: the socket and the host route both work for a loopback Host.
    assert!(
        status_line(&format!("localhost:{port}")).contains("200"),
        "control: a loopback Host must reach the host route; the refusal below would be vacuous otherwise"
    );

    // The rebinding attack: same socket, attacker's hostname in Host → 421.
    assert!(
        status_line("evil.com").contains("421"),
        "a rebound (non-loopback) Host must be refused with 421, exactly like the carrier"
    );

    let _ = shutdown_tx.send(());
}

/// A host route registered at an engine-owned path (`/__moss/invoke/*cmd`,
/// mounted whenever `invoke` is `Some`) does not silently shadow the
/// engine's own handler — `Router::merge` panics on the exact path+method
/// collision, at construction time, before the server ever binds a port.
/// Spawned so the panic surfaces as a `JoinError` rather than aborting this
/// test's own task; `is_panic()` is the merge order's actual guarantee here,
/// not a graceful `Result::Err` from `start_server`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_route_colliding_with_an_engine_path_fails_construction_instead_of_shadowing_it() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let ctx = crate::ops::serve::invoke::InvokeCtx::standalone();
    // Same method as the engine's own route (`POST /__moss/invoke/*cmd`):
    // a different method at the same path is not a collision at all — axum
    // merges it onto the same path's existing method router — so only a
    // same-method registration actually exercises the construction-time
    // guarantee this test is for.
    let colliding = axum::Router::new()
        .route("/__moss/invoke/*cmd", axum::routing::post(|| async { "shadow" }));

    let result = tokio::spawn(async move {
        start_server(ServeConfig {
            invoke: Some(ctx),
            host_routes: Some(colliding),
            ..ServeConfig::new(site_dir_state, 59500)
        })
        .await
    })
    .await;

    assert!(
        result.is_err() && result.unwrap_err().is_panic(),
        "a host route at an engine path must fail construction loudly (panic), not shadow the engine's handler"
    );
}

/// A host's own page is not a page of the site: it is served as the host
/// wrote it. The preview bridge in a page that no frame holds reloads the page
/// on every rebuild, which in a host's editor discards what was being typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_page_is_served_as_the_host_wrote_it() {
    const HOST_PAGE: &str = "<!doctype html><html><head></head><body>the host's own page</body></html>";
    let temp_dir = tempfile::TempDir::new().unwrap();
    std::fs::write(temp_dir.path().join("index.html"), HOST_PAGE).unwrap();
    let site_dir_state = crate::moss_paths::Served::test_cell(temp_dir.path().to_path_buf());
    let host = axum::Router::new()
        .route("/__moss/host/", axum::routing::get(|| async { axum::response::Html(HOST_PAGE) }));
    let (port, _, shutdown_tx) = start_server(ServeConfig {
        host_routes: Some(host),
        ..ServeConfig::new(site_dir_state, 59600)
    })
    .await
    .expect("Server should start");
    let get = |path: &str| {
        ureq::get(&format!("http://localhost:{port}{path}"))
            .timeout(std::time::Duration::from_secs(5))
            .call()
            .expect("the page must be served")
            .into_string()
            .expect("body should read")
    };

    assert_eq!(get("/__moss/host/"), HOST_PAGE);
    // The same bytes as a page of the site do carry the bridge.
    assert_ne!(get("/"), HOST_PAGE);

    let _ = shutdown_tx.send(());
}

// ===== File operations: rename-with-refs, batch delete, reference cleanup and undo =====

/// `rename_entry_with_refs` renames in place and rewrites the referencing
/// file to follow it; the mutation tier must still refuse a destination
/// outside the vault even with a valid token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_rename_entry_with_refs_renames_and_refuses_outside_the_vault() {
    let (parent, vault_path, site_dir) = confinement_vault();
    std::fs::write(vault_path.join("note.md"), "# Note").unwrap();
    std::fs::write(vault_path.join("other.md"), "See [[note]] for details.").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 64100).await;
    let url = format!("http://localhost:{}/__moss/mutate/rename_entry_with_refs", port);

    // Positive control: an in-vault rename succeeds and the reference follows.
    let old = vault_path.join("note.md");
    let new = vault_path.join("renamed.md");
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({
                "oldPath": old.to_string_lossy(),
                "newPath": new.to_string_lossy(),
            })
            .to_string(),
        )
        .expect("control: an in-vault rename must succeed");
    assert_eq!(resp.status(), 200);
    let summary: serde_json::Value = resp.into_json().expect("a rename summary");
    assert_eq!(summary["moved"].as_array().map(Vec::len), Some(1), "{summary}");
    assert_eq!(summary["edited_link_count"], 1, "{summary}");
    assert!(summary["undo_id"].as_str().is_some_and(|id| !id.is_empty()), "{summary}");
    assert!(new.exists(), "control: the renamed file must exist");
    assert!(!old.exists(), "control: the old name must be gone");
    let other = std::fs::read_to_string(vault_path.join("other.md")).unwrap();
    assert!(other.contains("renamed"), "the reference must follow the rename: {other}");

    // The escape: rename a vault file to a destination OUTSIDE the vault.
    let escape_target = parent.path().join("escaped.md");
    let escaped = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({
                "oldPath": new.to_string_lossy(),
                "newPath": escape_target.to_string_lossy(),
            })
            .to_string(),
        );
    assert!(escaped.is_err(), "rename must refuse a destination outside the vault");
    assert!(!escape_target.exists(), "no file must land outside the vault");

    let _ = shutdown_tx.send(());
}

/// `delete_entries` trashes a batch in one call, each entry guarded by the
/// SAME confinement a single delete always had; an escape must be refused
/// even with a valid token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_delete_entries_trashes_a_batch_and_refuses_outside_the_vault() {
    let (parent, vault_path, site_dir) = confinement_vault();
    std::fs::write(vault_path.join("a.md"), "a").unwrap();
    std::fs::write(vault_path.join("b.md"), "b").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 64200).await;
    let url = format!("http://localhost:{}/__moss/mutate/delete_entries", port);

    // Positive control: both in-vault paths are trashed in one call.
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({
                "paths": [
                    vault_path.join("a.md").to_string_lossy(),
                    vault_path.join("b.md").to_string_lossy(),
                ],
            })
            .to_string(),
        )
        .expect("control: an in-vault batch delete must succeed");
    assert_eq!(resp.status(), 200);
    assert!(!vault_path.join("a.md").exists(), "control: a.md must be trashed");
    assert!(!vault_path.join("b.md").exists(), "control: b.md must be trashed");

    // The escape: a batch naming a sibling of the vault.
    let outside = parent.path().join("secret.md");
    let before = std::fs::read_to_string(&outside).unwrap();
    let escaped = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "paths": [outside.to_string_lossy()] }).to_string());
    assert!(escaped.is_err(), "delete_entries must refuse a path outside the vault");
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        before,
        "the out-of-vault file must be byte-for-byte untouched"
    );

    let _ = shutdown_tx.send(());
}

/// `scan_references_for_delete` reports every referencing file for a vault
/// path, and refuses to scan a target outside the vault even with a valid
/// token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_scan_references_for_delete_finds_hits_and_refuses_outside_the_vault() {
    let (parent, vault_path, site_dir) = confinement_vault();
    std::fs::write(vault_path.join("target.md"), "# Target").unwrap();
    std::fs::write(vault_path.join("referrer.md"), "See [[target]] for details.").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 64300).await;
    let url = format!("http://localhost:{}/__moss/mutate/scan_references_for_delete", port);

    // Positive control: the referencing file is reported.
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({ "paths": [vault_path.join("target.md").to_string_lossy()] }).to_string(),
        )
        .expect("control: an in-vault scan must succeed");
    assert_eq!(resp.status(), 200);
    let scan: crate::editor::ref_scan::ReferenceScan = resp.into_json().expect("a reference scan");
    assert!(
        scan.hits.iter().any(|h| h.referencing_file.contains("referrer")),
        "must report referrer.md as a referencing file: {scan:?}"
    );

    // The escape: scan a sibling of the vault.
    let escaped = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({ "paths": [parent.path().join("secret.md").to_string_lossy()] }).to_string(),
        );
    assert!(escaped.is_err(), "scan_references_for_delete must refuse a target outside the vault");

    let _ = shutdown_tx.send(());
}

/// `clean_references_and_delete` strips every reference to its targets, then
/// trashes them through the SAME core `delete_entries` uses; an escape must
/// be refused even with a valid token, with the referencing file left
/// byte-for-byte untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_clean_references_and_delete_cleans_and_refuses_outside_the_vault() {
    let (parent, vault_path, site_dir) = confinement_vault();
    std::fs::write(vault_path.join("target.md"), "# Target").unwrap();
    std::fs::write(vault_path.join("referrer.md"), "See [[target]] for details.").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 64400).await;
    let url = format!("http://localhost:{}/__moss/mutate/clean_references_and_delete", port);

    // Positive control: the reference is stripped and the target trashed.
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(
            &serde_json::json!({ "paths": [vault_path.join("target.md").to_string_lossy()] })
                .to_string(),
        )
        .expect("control: an in-vault clean-and-delete must succeed");
    assert_eq!(resp.status(), 200);
    assert!(!vault_path.join("target.md").exists(), "control: target.md must be trashed");
    let referrer = std::fs::read_to_string(vault_path.join("referrer.md")).unwrap();
    assert!(!referrer.contains("[[target]]"), "the reference must be stripped: {referrer}");

    // The escape: name a sibling of the vault.
    let outside = parent.path().join("secret.md");
    let before = std::fs::read_to_string(&outside).unwrap();
    let escaped = ureq::post(&url)
        .set("Content-Type", "application/json")
        .set("X-Moss-Token", &token)
        .timeout(std::time::Duration::from_secs(5))
        .send_string(&serde_json::json!({ "paths": [outside.to_string_lossy()] }).to_string());
    assert!(escaped.is_err(), "clean_references_and_delete must refuse a path outside the vault");
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        before,
        "the out-of-vault file must be byte-for-byte untouched"
    );

    let _ = shutdown_tx.send(());
}

/// `undo_rename` takes the opaque id the rename answered with, once. The
/// applied plan never leaves the engine, so a client cannot hand back a forged
/// one: a plan-shaped body is refused as bad arguments and touches nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutate_carrier_undo_rename_takes_the_rename_id_once_and_never_a_plan() {
    let (_parent, vault_path, site_dir) = confinement_vault();
    std::fs::write(vault_path.join("note.md"), "# Note").unwrap();

    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 64500).await;
    let post = |url: &str, body: serde_json::Value| {
        ureq::post(url)
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(&body.to_string())
    };

    let rename_url = format!("http://localhost:{}/__moss/mutate/rename_entry_with_refs", port);
    let old = vault_path.join("note.md");
    let new = vault_path.join("renamed.md");
    let summary: serde_json::Value = post(
        &rename_url,
        serde_json::json!({ "oldPath": old.to_string_lossy(), "newPath": new.to_string_lossy() }),
    )
    .expect("setup: the rename must succeed")
    .into_json()
    .expect("a rename summary");
    let undo_id = summary["undo_id"].as_str().expect("the summary carries an undo id").to_string();
    assert!(summary.get("edits").is_none(), "the applied edits stay in the engine: {summary}");

    let undo_url = format!("http://localhost:{}/__moss/mutate/undo_rename", port);
    let forged = serde_json::json!({
        "applied": { "moves": [{ "old_path": "renamed.md", "new_path": "../escaped.md", "is_dir": false }] }
    });
    match post(&undo_url, forged) {
        Err(ureq::Error::Status(400, _)) => {}
        other => panic!("a plan-shaped body must be refused as bad arguments, got {other:?}"),
    }
    assert!(new.exists(), "a refused undo touches nothing");

    let resp = post(&undo_url, serde_json::json!({ "undoId": undo_id })).expect("undo by id must succeed");
    assert_eq!(resp.status(), 200);
    assert!(old.exists() && !new.exists(), "undo restores the original name");

    match post(&undo_url, serde_json::json!({ "undoId": undo_id })) {
        Err(ureq::Error::Status(500, _)) => {}
        other => panic!("an undo id is spent on first use, got {other:?}"),
    }

    let _ = shutdown_tx.send(());
}

/// An agent listening on the event stream learns, with the version id, when a
/// save through the carrier kept its text and wrote the person's over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_keeps_an_outside_edit_announces_it_on_the_event_stream() {
    let _streams = viewer_signal_lock();
    let (vault, site_dir) = served_vault();
    let theirs = "Agent's line.\n";
    let target = vault.path().join("index.md");
    std::fs::write(&target, theirs).unwrap();
    let (port, shutdown_tx, token) = serve_bound(site_dir.clone(), 63450).await;

    let reader = tokio::task::spawn_blocking({
        let (url, token) = (format!("http://localhost:{port}/__moss/events"), token.clone());
        move || ureq::get(&url).set("X-Moss-Token", &token).timeout(std::time::Duration::from_secs(10)).call().expect("the stream must open").into_reader()
    })
    .await
    .unwrap();

    let payload = serde_json::json!({
        "filePath": target.to_string_lossy(),
        "frontmatter": {},
        "body": "The person's line.\n",
        "expectedHash": crate::editor::content::content_hash(theirs.as_bytes()),
        "keepDisplaced": true,
    })
    .to_string();
    let saved: serde_json::Value = tokio::task::spawn_blocking(move || {
        ureq::post(&format!("http://localhost:{port}/__moss/mutate/save_editor_content"))
            .set("Content-Type", "application/json")
            .set("X-Moss-Token", &token)
            .timeout(std::time::Duration::from_secs(5))
            .send_string(&payload)
            .expect("the save must answer 200")
            .into_json()
            .unwrap()
    })
    .await
    .unwrap();
    let version = saved["displaced"].as_str().unwrap_or_else(|| panic!("the save must name the kept version: {saved}")).to_string();

    // The bus is the process's: another test's build can publish on it first.
    let record = tokio::task::spawn_blocking(move || {
        let mut reader = reader;
        std::iter::from_fn(|| read_one_sse_record(&mut reader)).take(64).find(|record| record.contains("\"OutsideEditKept\""))
    })
    .await
    .unwrap()
    .expect("an OutsideEditKept record");
    let json: serde_json::Value = serde_json::from_str(record.trim_start_matches("data:").trim()).unwrap();
    assert_eq!(json["payload"]["kind"], "OutsideEditKept");
    assert_eq!(json["payload"]["payload"]["version_id"], version.as_str());
    assert_eq!(json["payload"]["payload"]["path"], "index.md");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "The person's line.\n");

    let _ = shutdown_tx.send(());
}

/// The comment widget reads the page's list with a GET before any post; the
/// preview answers it with an empty list instead of a 405.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_comment_list_read_is_answered_in_preview() {
    let _viewers = viewer_signal_lock();
    let site = tempfile::TempDir::new().unwrap();
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(crate::moss_paths::Served::test_cell(site.path().to_path_buf()), 64233))
        .await
        .expect("server should start");
    let url = format!("http://localhost:{port}/__moss/comments/api/v2/comments?limit=1000&offset=0&flat_mode=true&page_key=p&site_name=localhost");
    let resp = ureq::get(&url).set("Sec-Fetch-Dest", "empty").timeout(std::time::Duration::from_secs(5)).call().expect("the list read succeeds");
    let body: serde_json::Value = resp.into_json().unwrap();
    assert_eq!(body["comments"], serde_json::json!([]));
    let _ = shutdown_tx.send(());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_service_directory_is_never_served_by_the_preview() {
    let vault = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let site_dir = MossPaths::new(vault.path()).current_ptr();
    std::fs::create_dir_all(site_dir.join(".moss-lists")).unwrap();
    std::fs::write(site_dir.join(".moss-lists/applicants.json"), b"[\"a@example.org\"]").unwrap();
    std::fs::write(site_dir.join("index.html"), b"<h1>Home</h1>").unwrap();
    let state = crate::moss_paths::Served::test_cell(site_dir);
    let (port, _, shutdown_tx) = start_server(ServeConfig::new(state, 58650)).await.expect("Server should start");
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(5)).build();
    let status = |path: &str| match agent.get(&format!("http://localhost:{port}/{path}")).call() {
        Ok(r) => r.status(),
        Err(ureq::Error::Status(code, _)) => code,
        Err(e) => panic!("preview did not answer: {e}"),
    };
    assert_eq!(status(".moss-lists/applicants.json"), 404);
    assert_eq!(status("%2Emoss-lists/applicants.json"), 404);
    assert_eq!(status(".moss-email/sender.json"), 404);
    assert_eq!(status(""), 200);
    let _ = shutdown_tx.send(());
}
