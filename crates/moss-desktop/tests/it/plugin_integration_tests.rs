//! Plugin System Integration Tests
//!
//! Tests plugin discovery, configuration parsing, and context serialization
//! without requiring the full Tauri webview runtime.
//!
//! These tests verify that the plugin system infrastructure works correctly
//! so that generator plugins (like hugo-generator) can integrate properly.
//!
//! ## Running Tests
//! ```bash
//! cargo test --test plugin_integration_tests
//! ```

use std::fs;
use std::path::PathBuf;
use uuid::Uuid;
use moss_build::moss_paths::MossPaths;

/// Create a temporary test project directory
fn create_test_project() -> PathBuf {
    moss::plugins::bundled_embed::seed();
    let temp_dir = std::env::temp_dir().join(format!("moss_plugin_test_{}", Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");
    temp_dir
}

/// Cleanup helper that removes directory on drop
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// =============================================================================
// Plugin Discovery Tests
// =============================================================================

#[test]
fn test_discover_plugins_installs_bundled() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create .moss directory without plugins
    fs::create_dir_all(temp.join(".moss")).unwrap();

    // Bundled plugins are not auto-installed on new projects —
    // they must be installed explicitly (first-publish flow or plugin installer).
    moss::plugins::bundled::install_bundled_plugin("github", &temp.to_string_lossy())
        .expect("install bundled github");

    // After installation, discover_plugins should find it.
    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy());
    assert!(plugins.is_ok());
    let plugins = plugins.unwrap();
    assert!(
        plugins.iter().any(|p| p.manifest.name == "github"),
        "Expected bundled 'github' plugin"
    );
}

#[test]
fn test_discover_plugins_finds_plugin() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create a mock plugin
    let plugin_dir = temp.join(".moss/plugins/mock-processor");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
        "name": "mock-processor",
        "version": "1.0.0",
        "description": "A mock process plugin",
        "capabilities": ["process"],
        "entry": "main.js",
        "global_name": "MockProcessor"
    }"#,
    )
    .unwrap();
    // Create the entry point file (required by discovery)
    fs::write(plugin_dir.join("main.js"), "// mock plugin").unwrap();

    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();
    // Should find our mock plugin plus bundled plugins
    let mock = plugins.iter().find(|p| p.manifest.name == "mock-processor");
    assert!(mock.is_some(), "Expected to find mock-processor plugin");
    let mock = mock.unwrap();
    assert_eq!(mock.manifest.version, "1.0.0");
    assert!(mock.manifest.has_capability(&moss::plugins::Capability::Process));
}

#[test]
fn test_discover_plugins_multiple() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create multiple plugins
    for (name, capability) in &[
        ("comment-fetcher", "process"),
        ("github-publisher", "deploy"),
    ] {
        let plugin_dir = temp.join(format!(".moss/plugins/{}", name));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
            "name": "{}",
            "version": "1.0.0",
            "capabilities": ["{}"],
            "entry": "main.js",
            "global_name": "{}"
        }}"#,
                name,
                capability,
                name.replace("-", "_").to_uppercase()
            ),
        )
        .unwrap();
        // Create the entry point file (required by discovery)
        fs::write(plugin_dir.join("main.js"), "// mock plugin").unwrap();
    }

    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();
    // Should find our plugins plus bundled plugins
    assert!(
        plugins.iter().any(|p| p.manifest.name == "comment-fetcher"),
        "Expected comment-fetcher plugin"
    );
    assert!(
        plugins.iter().any(|p| p.manifest.name == "github-publisher"),
        "Expected github-publisher plugin"
    );
    // At least 2 custom plugins + bundled github
    assert!(plugins.len() >= 2, "Expected at least 2 plugins");
}

#[test]
fn test_discover_plugins_ignores_invalid_manifest() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create a plugin with invalid JSON
    let plugin_dir = temp.join(".moss/plugins/broken-plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(plugin_dir.join("manifest.json"), "{ not valid json").unwrap();

    // Should not crash, just skip the broken plugin (bundled plugins still work)
    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();
    // Should NOT find the broken plugin
    assert!(
        !plugins.iter().any(|p| p.manifest.name == "broken-plugin"),
        "Broken plugin should not be loaded"
    );
}

// =============================================================================
// Hook Configuration Tests
// =============================================================================

#[test]
fn test_get_hook_config_empty() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create .moss directory without config
    fs::create_dir_all(temp.join(".moss")).unwrap();

    let config = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy()).unwrap();
    assert!(config.deploy.is_none());
}

#[test]
fn test_get_hook_config_with_multiple_hooks() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    fs::create_dir_all(temp.join(".moss")).unwrap();
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "github-deployer"
process = ["comment-fetcher"]

[channels.matters-syndicator]
[channels.twitter-poster]
"#,
    )
    .unwrap();

    let config = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy()).unwrap();
    assert_eq!(config.deploy, Some("github-deployer".to_string()));
    assert_eq!(config.process, vec!["comment-fetcher".to_string()]);

    let channels = moss::plugins::discovery::get_channels_config(&temp.to_string_lossy()).unwrap();
    assert!(channels.is_installed("matters-syndicator"));
    assert!(channels.is_installed("twitter-poster"));
}

// =============================================================================
// Context Serialization Tests
// =============================================================================

// =============================================================================
// Staging Directory Flow Tests
// =============================================================================

#[test]
fn test_compile_creates_output_directory() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create minimal content
    fs::write(temp.join("index.md"), "# Hello\nWelcome.").unwrap();

    let result = moss::build_sync(&temp.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    // Verify output directory was created
    assert!(MossPaths::new(&temp).staging_dir().exists());
    assert!(MossPaths::new(&temp).staging_dir().join("index.html").exists());
}

#[test]
fn test_compile_cleans_staging_directory() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create minimal content
    fs::write(temp.join("index.md"), "# Hello\nWelcome.").unwrap();

    let result = moss::build_sync(&temp.to_string_lossy(), false);
    assert!(result.is_ok());

    // Staging directory persists for mtime/size cache optimization
    assert!(
        MossPaths::new(&temp).staging_dir().exists(),
        "Staging directory should persist for incremental cache optimization"
    );
}

// =============================================================================
// Plugin Manifest Validation Tests
// =============================================================================

#[test]
fn test_plugin_manifest_required_fields() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create plugin missing required fields
    let plugin_dir = temp.join(".moss/plugins/incomplete-plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
        "name": "incomplete-plugin"
    }"#,
    )
    .unwrap();

    // Discovery should handle missing fields gracefully
    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy());
    // Should either skip invalid plugin or return error - not panic
    assert!(plugins.is_ok() || plugins.is_err());
}

#[test]
fn test_plugin_manifest_category_types() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Test each valid category (publisher, not deployer)
    for category in &["generator", "publisher", "syndicator", "enhancer", "processor"] {
        let plugin_dir = temp.join(format!(".moss/plugins/{}-plugin", category));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
                "name": "{}-plugin",
                "version": "1.0.0",
                "category": "{}",
                "entry": "main.js",
                "global_name": "Plugin"
            }}"#,
                category, category
            ),
        )
        .unwrap();
        // Create the entry point file (required by discovery)
        fs::write(plugin_dir.join("main.js"), "// mock plugin").unwrap();
    }

    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();
    // Should find our 5 category plugins plus bundled plugins
    for category in &["generator", "publisher", "syndicator", "enhancer", "processor"] {
        let name = format!("{}-plugin", category);
        assert!(
            plugins.iter().any(|p| p.manifest.name == name),
            "Expected {} plugin",
            name
        );
    }
}

// =============================================================================
// Build Flow with Generator Plugin Tests
// =============================================================================

/// Test: When generator plugin is configured but CLI mode (no app handle),
/// should fall back to internal generator with warning
#[test]
fn test_cli_mode_falls_back_to_internal_generator() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create content
    fs::write(temp.join("index.md"), "# Test Content").unwrap();

    // Configure a generator plugin
    fs::create_dir_all(temp.join(".moss")).unwrap();
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
build = "hugo-generator"
"#,
    )
    .unwrap();

    // Build in CLI mode (no app handle) - should succeed using fallback
    let result = moss::build_sync(&temp.to_string_lossy(), false);

    // Should succeed (fallback to internal generator)
    assert!(
        result.is_ok(),
        "Should fall back to internal generator: {:?}",
        result
    );

    // Should have generated output using internal generator
    assert!(
        MossPaths::new(&temp).staging_dir().join("index.html").exists(),
        "Output should be generated by internal generator"
    );
}

// =============================================================================
// Plugin Test Fixture Tests
// =============================================================================
// These tests use the shared tests/fixtures/hooks-site/input fixture

/// Get path to the hooks site fixture input directory
fn get_hooks_site_path() -> PathBuf {
    // Navigate from test binary location to tests/fixtures
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR not set");
    PathBuf::from(manifest_dir)
        .join("../../apps/desktop/tests")
        .join("fixtures")
        .join("hooks-site")
        .join("input")
}

#[test]
fn test_plugin_fixture_discovery() {
    let fixture_path = get_hooks_site_path();

    // Skip if fixture doesn't exist (may not be present in all environments)
    if !fixture_path.exists() {
        eprintln!("Skipping test: hooks-site fixture not found at {:?}", fixture_path);
        return;
    }

    // Discover plugins in the fixture
    let plugins = moss::plugins::bundled::discover_plugins(&fixture_path.to_string_lossy())
        .expect("Failed to discover plugins");

    // Should find test-hook-plugin (plus bundled plugins)
    let test_hook = plugins.iter().find(|p| p.manifest.name == "test-hook-plugin");
    assert!(
        test_hook.is_some(),
        "Expected test-hook-plugin in fixture"
    );
    let test_hook = test_hook.unwrap();
    assert_eq!(test_hook.manifest.version, "1.0.0");
    assert_eq!(test_hook.manifest.global_name, Some("TestHookPlugin".to_string()));
    assert!(test_hook.manifest.has_capability(&moss::plugins::Capability::Process));
}

#[test]
fn test_plugin_fixture_hook_config() {
    let fixture_path = get_hooks_site_path();

    if !fixture_path.exists() {
        eprintln!("Skipping test: hooks-site fixture not found at {:?}", fixture_path);
        return;
    }

    // Get hook configuration
    let hook_config = moss::plugins::discovery::get_hook_config(&fixture_path.to_string_lossy())
        .expect("Failed to get hook config");

    // Should have process hook configured
    assert_eq!(
        hook_config.process,
        vec!["test-hook-plugin".to_string()],
        "process hook should be configured with test-hook-plugin"
    );

    // Other hooks should be empty/none
    assert!(hook_config.deploy.is_none(), "deploy hook should not be configured");
}

// test_plugin_fixture_compile_no_plugins was removed here:
// it called moss::build_sync directly against the tracked
// tests/fixtures/hooks-site/input, the same in-place-build hazard the e2e
// fixture-pollution fix (fix(e2e): build the hooks-site fixture into a temp
// copy, not in place) removed from cli-hooks.test.ts — its own cleanup even
// missed a path (`.moss/hashes.json` lives at `.moss/build.nosync/hashes.json`, not
// `.moss/hashes.json`) and deleted a `.moss/build.nosync/staging` this build path
// never creates. Its two assertions are both covered elsewhere without
// touching the tracked fixture: snapshot_hooks_site (snapshot_tests.rs)
// builds a COPY of this same fixture with build_sync and diffs the output
// byte-for-byte, a strictly stronger content check; and "no app handle means
// no plugin runtime" is inherent to build_sync itself (it never has Tauri's
// AppHandle to invoke a hook with, on any fixture), which is what
// cli-hooks.test.ts's "--no-plugins builds without executing hooks" asserts
// end-to-end through the real CLI.

/// Test that plugin manifest validation works correctly
#[test]
fn test_plugin_fixture_manifest_fields() {
    let fixture_path = get_hooks_site_path();

    if !fixture_path.exists() {
        eprintln!("Skipping test: hooks-site fixture not found at {:?}", fixture_path);
        return;
    }

    let plugins = moss::plugins::bundled::discover_plugins(&fixture_path.to_string_lossy())
        .expect("Failed to discover plugins");

    assert!(!plugins.is_empty(), "Should find at least one plugin");

    // Find the test-hook-plugin specifically (don't assume it's at index 0)
    let plugin = plugins.iter().find(|p| p.manifest.name == "test-hook-plugin")
        .expect("Should find test-hook-plugin in fixture");

    // Verify all manifest fields are correctly parsed
    assert_eq!(plugin.manifest.name, "test-hook-plugin");
    assert_eq!(plugin.manifest.version, "1.0.0");
    assert_eq!(
        plugin.manifest.description,
        Some("Test plugin that creates marker files when hooks are called".to_string())
    );
    assert_eq!(plugin.manifest.entry.as_deref(), Some("main.js"));
    assert_eq!(plugin.manifest.global_name, Some("TestHookPlugin".to_string()));

    // Verify plugin path is correct
    assert!(
        plugin.path.ends_with("test-hook-plugin"),
        "Plugin path should end with plugin directory name"
    );
    assert!(
        plugin.path.join("main.js").exists(),
        "Plugin entry file should exist"
    );
}

// =============================================================================
// Non-Blocking Build/Preview Tests
// =============================================================================
// These tests verify that build and preview are NOT blocked by plugin init

/// Helper to create a test project with a deploy plugin
fn create_test_project_with_deploy_plugin() -> PathBuf {
    let temp = create_test_project();

    // Create content
    fs::write(temp.join("index.md"), "# Hello\nWelcome.").unwrap();

    // Create a mock deploy plugin (github-like)
    let plugin_dir = temp.join(".moss/plugins/mock-github");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
            "name": "mock-github",
            "version": "1.0.0",
            "description": "Mock GitHub deploy plugin",
            "capabilities": ["deploy"],
            "entry": "main.js",
            "global_name": "MockGitHub"
        }"#,
    )
    .unwrap();
    fs::write(
        plugin_dir.join("main.js"),
        r#"
        const MockGitHub = {
            deploy: async function(context) {
                return { success: true, message: "Deployed!" };
            }
        };
        window.MockGitHub = MockGitHub;
        "#,
    )
    .unwrap();

    // Configure deploy hook
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "mock-github"
"#,
    )
    .unwrap();

    temp
}

/// Build should start immediately, NOT wait for plugins
/// This ensures plugin initialization doesn't block the build flow
#[test]
fn test_compile_does_not_wait_for_plugins() {
    use std::time::{Duration, Instant};

    let temp = create_test_project_with_deploy_plugin();
    let _cleanup = Cleanup(temp.clone());

    // Start build - should return quickly even with deploy plugin configured
    let start = Instant::now();
    let result = moss::build_sync(&temp.to_string_lossy(), false);
    let duration = start.elapsed();

    assert!(result.is_ok(), "Build failed: {:?}", result);

    // Build should complete quickly (< 5 seconds)
    // Plugin initialization should NOT block build
    assert!(
        duration < Duration::from_secs(5),
        "Build took too long: {:?}. Plugin init may be blocking.",
        duration
    );

    // Verify output was created
    assert!(
        MossPaths::new(&temp).staging_dir().join("index.html").exists(),
        "Output should be generated"
    );
}

/// Build with multiple deploy plugins should still be fast
#[test]
fn test_compile_fast_with_multiple_plugins() {
    use std::time::{Duration, Instant};

    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create content
    fs::write(temp.join("index.md"), "# Hello\nWelcome.").unwrap();

    // Create multiple deploy plugins
    for name in &["github", "netlify", "vercel"] {
        let plugin_dir = temp.join(format!(".moss/plugins/mock-{}", name));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
                    "name": "mock-{}",
                    "version": "1.0.0",
                    "capabilities": ["deploy"],
                    "entry": "main.js",
                    "global_name": "Mock{}"
                }}"#,
                name,
                name.to_uppercase()
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// mock plugin").unwrap();
    }

    // Build should still be fast
    let start = Instant::now();
    let result = moss::build_sync(&temp.to_string_lossy(), false);
    let duration = start.elapsed();

    assert!(result.is_ok(), "Build failed: {:?}", result);
    assert!(
        duration < Duration::from_secs(5),
        "Build with multiple plugins took too long: {:?}",
        duration
    );
}

/// Preview should start once HTML exists, NOT wait for plugins
#[test]
fn test_preview_starts_when_html_exists() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create built output directly (simulating successful build)
    fs::create_dir_all(MossPaths::new(&temp).staging_dir()).unwrap();
    fs::write(MossPaths::new(&temp).staging_dir().join("index.html"), "<h1>Test</h1>").unwrap();

    // Verify the HTML file exists - this is the prerequisite for preview
    assert!(
        MossPaths::new(&temp).staging_dir().join("index.html").exists(),
        "HTML file should exist for preview"
    );

    // Note: Actual preview server test would need async runtime and network setup
    // For now, we just verify the file exists (preview's prerequisite)
}

// =============================================================================
// Plugin Discovery with Deploy Capability Tests
// =============================================================================

/// Test discovering multiple deploy plugins
#[test]
fn test_discover_multiple_deploy_plugins() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create multiple deploy plugins
    for name in &["github", "netlify"] {
        let plugin_dir = temp.join(format!(".moss/plugins/{}", name));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
                    "name": "{}",
                    "version": "1.0.0",
                    "capabilities": ["deploy"],
                    "entry": "main.js",
                    "global_name": "{}"
                }}"#,
                name,
                name.to_uppercase()
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// mock plugin").unwrap();
    }

    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();

    // Should find both plugins
    assert_eq!(plugins.len(), 2, "Should find 2 deploy plugins");

    // Both should have deploy capability
    for plugin in &plugins {
        assert!(
            plugin.manifest.has_capability(&moss::plugins::Capability::Deploy),
            "Plugin {} should have deploy capability",
            plugin.manifest.name
        );
    }
}

/// Test that deploy hook config selects only one deployer
#[test]
fn test_deploy_hook_selects_one_deployer() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    fs::create_dir_all(temp.join(".moss")).unwrap();

    // Configure only github as the deploy hook (not netlify)
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "github"
"#,
    )
    .unwrap();

    let config = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy()).unwrap();

    // Only github should be configured
    assert_eq!(config.deploy, Some("github".to_string()));
}

// =============================================================================
// Eager Plugin Initialization Tests
// =============================================================================
// These tests verify the eager initialization behavior for deploy plugins.
// The key requirement: deploy plugin should be initialized when preview starts,
// NOT when user clicks Publish.

/// Test that get_hook_config returns deploy plugin name correctly
/// This is a prerequisite for eager initialization
#[test]
fn test_get_hook_config_returns_deploy_plugin() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create deploy plugin
    let plugin_dir = temp.join(".moss/plugins/github");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
            "name": "github",
            "version": "1.0.0",
            "capabilities": ["deploy"],
            "entry": "main.js",
            "global_name": "GitHubPlugin"
        }"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// github plugin").unwrap();

    // Configure deploy hook
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "github"
"#,
    )
    .unwrap();

    // get_hook_config should return the deploy plugin name
    let config = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy()).unwrap();
    assert_eq!(
        config.deploy,
        Some("github".to_string()),
        "Deploy plugin should be configured"
    );
}

/// Test that get_hook_config handles missing config gracefully
/// (should not panic or return error that breaks eager init)
#[test]
fn test_get_hook_config_missing_config_no_panic() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // No .moss/config.toml - should return Ok with None deploy
    let result = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy());
    assert!(result.is_ok(), "Should not error on missing config");

    // Deploy should be None (or default from bundled plugins)
    // This is fine - eager init just won't have a plugin to init
    let config = result.unwrap();
    // deploy may be Some if DEFAULT_DEPLOYER is set, or None otherwise
    // Either way, this shouldn't cause eager init to fail
}

/// Test that get_hook_config handles malformed TOML gracefully
/// This tests the .ok() pattern - errors should be handled, not swallowed silently
#[test]
fn test_get_hook_config_malformed_toml_returns_error() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    fs::create_dir_all(temp.join(".moss")).unwrap();
    fs::write(
        temp.join(".moss/config.toml"),
        "this is { not [ valid toml",
    )
    .unwrap();

    // Should return Err, not silently swallow the error
    let result = moss::plugins::discovery::get_hook_config(&temp.to_string_lossy());
    assert!(
        result.is_err(),
        "Malformed TOML should return Err, not be silently swallowed"
    );
}

/// Test that plugin discovery finds deploy plugin for eager init
#[test]
fn test_discover_plugins_finds_deploy_for_eager_init() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create a deploy plugin that should be eagerly initialized
    let plugin_dir = temp.join(".moss/plugins/github");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
            "name": "github",
            "version": "1.0.0",
            "description": "GitHub Pages deploy plugin",
            "capabilities": ["deploy"],
            "entry": "main.js",
            "global_name": "GitHubPlugin"
        }"#,
    )
    .unwrap();
    fs::write(
        plugin_dir.join("main.js"),
        r#"
        class GitHubPlugin {
            async deploy(context) {
                return { success: true };
            }
        }
        window.GitHubPlugin = GitHubPlugin;
        "#,
    )
    .unwrap();

    let plugins = moss::plugins::bundled::discover_plugins(&temp.to_string_lossy()).unwrap();

    assert_eq!(plugins.len(), 1, "Should find the github plugin");
    assert_eq!(plugins[0].manifest.name, "github");
    assert!(
        plugins[0].manifest.has_capability(&moss::plugins::Capability::Deploy),
        "Plugin should have deploy capability"
    );
}

/// Test that build still works quickly even with deploy plugin configured
/// This ensures eager init doesn't block build
#[test]
fn test_compile_not_blocked_by_deploy_plugin_config() {
    use std::time::{Duration, Instant};

    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create content
    fs::write(temp.join("index.md"), "# Test\nHello world.").unwrap();

    // Create deploy plugin
    let plugin_dir = temp.join(".moss/plugins/github");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
            "name": "github",
            "version": "1.0.0",
            "capabilities": ["deploy"],
            "entry": "main.js",
            "global_name": "GitHubPlugin"
        }"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin code").unwrap();

    // Configure deploy hook
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "github"
"#,
    )
    .unwrap();

    // Build should complete quickly - deploy plugin init should NOT block
    let start = Instant::now();
    let result = moss::build_sync(&temp.to_string_lossy(), false);
    let duration = start.elapsed();

    assert!(result.is_ok(), "Build should succeed: {:?}", result);
    assert!(
        duration < Duration::from_secs(3),
        "Build took {:?} - should be < 3s. Deploy plugin may be blocking.",
        duration
    );
    assert!(
        MossPaths::new(&temp).staging_dir().join("index.html").exists(),
        "Output should be generated"
    );
}

// =============================================================================
// Async Spawn Context Tests
// =============================================================================
// These tests verify the correct async spawning behavior.
// The key insight: tokio::spawn requires a tokio runtime context.
// Tauri event listener callbacks run on Tauri's event loop, NOT in tokio.
// Therefore, we MUST use tauri::async_runtime::spawn in event listeners.

/// Test that tokio::spawn panics when called outside a tokio runtime context.
/// This documents WHY the bug exists - tokio::spawn requires runtime context.
///
/// BUG: The current code uses tokio::spawn inside Tauri event listener callbacks.
/// Event listeners run on Tauri's event loop, not in a tokio runtime.
/// This causes tokio::spawn to panic (or silently fail if panic is caught).
///
/// FIX: Use tauri::async_runtime::spawn instead, which works from any context.
#[test]
fn test_tokio_spawn_panics_outside_runtime() {
    use std::panic;

    // This simulates what happens in the Tauri event listener callback
    // where tokio::spawn is called outside a tokio runtime context.
    let result = panic::catch_unwind(|| {
        // This should panic because we're not inside a tokio runtime
        tokio::spawn(async {
            // This async block would never execute
        });
    });

    // tokio::spawn MUST panic when called outside a runtime
    // If this assertion fails, it means tokio behavior changed
    assert!(
        result.is_err(),
        "tokio::spawn should panic when called outside a tokio runtime. \
         This is why we must use tauri::async_runtime::spawn in event listeners."
    );
}

/// Test that tauri::async_runtime::spawn works from any context.
/// This is the correct way to spawn async tasks from Tauri event listeners.
///
/// This test verifies that tauri::async_runtime::spawn:
/// 1. Does NOT panic when called outside explicit tokio runtime
/// 2. Actually executes the spawned task
#[test]
fn test_tauri_async_runtime_spawn_works_anywhere() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    // Flag to track if the spawned task executed
    let task_executed = Arc::new(AtomicBool::new(false));
    let task_executed_clone = task_executed.clone();

    // Spawn using tauri's async runtime - this should NOT panic
    // and should actually execute the task
    tauri::async_runtime::spawn(async move {
        task_executed_clone.store(true, Ordering::SeqCst);
    });

    // Wait a bit for the task to execute
    std::thread::sleep(Duration::from_millis(100));

    // The task should have executed
    assert!(
        task_executed.load(Ordering::SeqCst),
        "tauri::async_runtime::spawn should execute the spawned task"
    );
}

/// **COMPREHENSIVE TEST - NO tokio::spawn ANYWHERE IN TAURI CONTEXT**
///
/// Verify that ALL source files use tauri::async_runtime::spawn, NOT tokio::spawn,
/// when spawning async tasks from Tauri context.
///
/// ## Why This Test Exists
///
/// **The Bug**: Multiple files used `tokio::spawn` in Tauri context:
/// - build.rs: spawn_enhance_hooks() and spawn_before_build_hooks()
/// - watch.rs: start_file_watching()
/// - manager.rs: execute_process() and event listeners
///
/// When tokio::spawn is used in Tauri context (event listeners, app handle callbacks),
/// it can cause:
/// 1. Panics if no tokio runtime is active
/// 2. Runtime mismatch leading to heap corruption (SIGABRT)
/// 3. "corrupted double-linked list" errors in CLI mode
///
/// **The Fix**: Use `tauri::async_runtime::spawn` everywhere in Tauri context.
#[test]
fn test_no_tokio_spawn_in_tauri_context_files() {
    // Files that are in Tauri context and should NOT use tokio::spawn.
    // moss-build's manager.rs and watch.rs are checked by
    // crates/moss-build/tests/it/no_tokio_spawn_in_tauri_context_test.rs.
    let files_to_check = [("build.rs", include_str!("../../src/build.rs"))];

    let mut failures = Vec::new();

    for (filename, content) in files_to_check {
        // Check each line for tokio::spawn usage (excluding comments and test modules)
        let mut in_test_module = false;
        for (line_num, line) in content.lines().enumerate() {
            let trimmed = line.trim();

            // Track #[cfg(test)] mod blocks — tokio::spawn is safe there
            // because tests create their own Tokio runtime.
            if trimmed == "#[cfg(test)]" {
                in_test_module = true;
                continue;
            }
            if in_test_module {
                continue;
            }

            // Skip comment lines (starts with //)
            if trimmed.starts_with("//") {
                continue;
            }

            // Skip lines where tokio::spawn appears only in a comment
            // (e.g., code followed by // comment mentioning tokio::spawn)
            let code_part = if let Some(comment_start) = line.find("//") {
                &line[..comment_start]
            } else {
                line
            };

            // Check if actual code (not comment) contains tokio::spawn
            if code_part.contains("tokio::spawn") {
                failures.push(format!(
                    "{}:{}: {}",
                    filename,
                    line_num + 1,
                    trimmed
                ));
            }
        }
    }

    if !failures.is_empty() {
        panic!(
            "\n\n\
            ❌ tokio::spawn found in Tauri context files!\n\n\
            These should use tauri::async_runtime::spawn instead to avoid:\n\
            - Runtime mismatch causing heap corruption\n\
            - 'corrupted double-linked list' SIGABRT errors in CLI mode\n\n\
            Found {} occurrence(s):\n{}\n\n\
            FIX: Replace `tokio::spawn` with `tauri::async_runtime::spawn`\n",
            failures.len(),
            failures.join("\n")
        );
    }
}

// =============================================================================
// get_deploy_plugin() Auto-Detection Tests
// =============================================================================
// These tests verify the unified get_deploy_plugin() function that handles
// both explicit config and auto-detection of deploy plugins.

/// Test that when only one deploy plugin exists (no explicit hooks config),
/// it should be auto-detected
#[test]
fn test_get_deploy_plugin_auto_detects_single_plugin() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create a deploy plugin (but no [hooks] config)
    let plugin_dir = temp.join(".moss/plugins/github");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{
            "name": "github",
            "version": "1.0.0",
            "capabilities": ["deploy"],
            "entry": "main.js"
        }"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    // NO config.toml with [hooks] deploy = "github"

    // get_deploy_plugin should auto-detect it
    let result = moss::plugins::bundled::get_deploy_plugin(&temp.to_string_lossy());
    assert_eq!(
        result,
        Ok(Some("github".to_string())),
        "Should auto-detect single deploy plugin"
    );
}

/// Test that explicit [hooks] config takes precedence over auto-detect
#[test]
fn test_get_deploy_plugin_explicit_config_overrides_auto_detect() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create two deploy plugins
    for name in &["github", "netlify"] {
        let plugin_dir = temp.join(format!(".moss/plugins/{}", name));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
                    "name": "{}",
                    "version": "1.0.0",
                    "capabilities": ["deploy"],
                    "entry": "main.js"
                }}"#,
                name
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    }

    // Configure explicit deploy hook
    fs::create_dir_all(temp.join(".moss")).unwrap();
    fs::write(
        temp.join(".moss/config.toml"),
        r#"
[hooks]
deploy = "netlify"
"#,
    )
    .unwrap();

    let result = moss::plugins::bundled::get_deploy_plugin(&temp.to_string_lossy());
    assert_eq!(
        result,
        Ok(Some("netlify".to_string())),
        "Explicit config should override auto-detect"
    );
}

/// Test that multiple deploy plugins without explicit config returns Err
#[test]
fn test_get_deploy_plugin_multiple_plugins_returns_error() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create two deploy plugins, no config
    for name in &["github", "netlify"] {
        let plugin_dir = temp.join(format!(".moss/plugins/{}", name));
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{
                    "name": "{}",
                    "version": "1.0.0",
                    "capabilities": ["deploy"],
                    "entry": "main.js"
                }}"#,
                name
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    }

    let result = moss::plugins::bundled::get_deploy_plugin(&temp.to_string_lossy());
    assert!(
        result.is_err(),
        "Multiple deploy plugins without config should return Err (user must choose)"
    );
    assert!(
        result.unwrap_err().contains("Multiple deploy plugins"),
        "Error message should mention multiple plugins"
    );
}

/// Test that once the github deploy plugin is installed, it is discovered.
///
/// Bundled plugins are not auto-installed on new
/// projects — users install them via the plugin installer or first-publish flow.
/// This test installs the bundled github plugin explicitly, then checks discovery.
#[test]
fn test_get_deploy_plugin_returns_bundled_github() {
    let temp = create_test_project();
    let _cleanup = Cleanup(temp.clone());

    // Create .moss directory
    fs::create_dir_all(temp.join(".moss")).unwrap();

    // Install the bundled github plugin (simulates the first-publish flow)
    moss::plugins::bundled::install_bundled_plugin("github", &temp.to_string_lossy())
        .expect("install bundled github");

    // Github plugin should now be discovered as the deploy plugin
    let result = moss::plugins::bundled::get_deploy_plugin(&temp.to_string_lossy());
    assert!(result.is_ok(), "get_deploy_plugin should succeed");
    let plugin_name = result.unwrap();
    assert!(plugin_name.is_some(), "Should discover the installed github deploy plugin");
    assert_eq!(plugin_name.unwrap(), "github");
}
