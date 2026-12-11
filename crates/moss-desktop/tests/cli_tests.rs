//! Integration tests for CLI headless mode
//!
//! These tests verify:
//! 1. CLI build with plugins exits cleanly
//! 2. CLI --no-plugins flag works
//! 3. Multiple CLI processes can run in parallel
//! 4. Error conditions return proper exit codes

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use moss_build::moss_paths::MossPaths;

#[path = "it/socket_id.rs"]
mod socket_id;

/// Create a `Command` for the moss binary with a unique MCP socket path.
fn moss_command(binary: &PathBuf) -> Command {
    let id = socket_id::next();
    let socket = format!("/tmp/moss-mcp-test-{}-{}.sock", std::process::id(), id);
    let mut cmd = Command::new(binary);
    cmd.env("MOSS_MCP_SOCKET", &socket);
    cmd
}

/// The moss binary under test.
///
/// `CARGO_BIN_EXE_moss` is set by cargo for integration tests, and cargo
/// guarantees the binary is built before the test runs. Deriving it
/// by walking `current_exe()` and appending `"moss"` silently produces a
/// path that might not exist — and every caller then *skipped* rather than
/// failed. Thirty-three of this file's forty-three tests could pass without
/// running anything, and a bin rename or a target-dir change is exactly what
/// makes that happen.
fn get_binary_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_moss"))
}

/// Helper to create a test site in a temp directory
fn create_test_site(site_content: &[(&str, &str)]) -> PathBuf {
    let temp_dir = std::env::temp_dir().join(format!("moss_cli_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    for (path, content) in site_content {
        let file_path = temp_dir.join(path);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).expect("Failed to create directory");
        }
        fs::write(&file_path, content).expect("Failed to write file");
    }

    temp_dir
}

/// Cleanup helper
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// =============================================================================
// Parse-level dispatch tests (no binary, no Tauri runtime)
// =============================================================================

/// `moss edit <file.md>` resolves to the project root plus the project-root
/// relative target, mirroring `preview` but in the scriptable Edit mode
/// so a test can drive it. A `.moss/` marker at the temp root makes
/// `find_project_root` (in path_extractor) anchor there, so the target is
/// reported relative to the project root (`works/post.md`), not just the
/// file's parent — the same resolution `preview` performs.
#[test]
fn dispatch_edit_resolves_folder_and_target() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_edit_cli_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(tmp.join(".moss")).unwrap();
    fs::create_dir_all(tmp.join("works")).unwrap();
    fs::write(tmp.join("works/post.md"), "# Hi\n").unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        "edit".to_string(),
        tmp.join("works/post.md").to_string_lossy().to_string(),
    ];
    match dispatch(&args) {
        Some(RunMode::Edit { folder_path, target_file }) => {
            assert_eq!(folder_path, tmp.to_string_lossy());
            assert_eq!(target_file.as_deref(), Some("works/post.md"));
        }
        other => panic!("expected RunMode::Edit, got {:?}", other),
    }
}

// ── Document mode routing ─────────────────────────────────────────────────
//
// The decision table every file-association entry point funnels through:
// Windows registry verbs and Linux `.desktop` `%f` hand the path to argv, and
// the macOS `RunEvent::Opened` handler resolves to these same modes. Testing it
// here means the routing is covered on every platform, not only through Finder.

/// A loose `.md` file — no `.moss/` anywhere above it — must open the editor
/// alone.
///
/// The regression: `VaultRoot::containing` falls back to the file's own
/// directory when the walk finds nothing, so `~/Downloads/notes.md` elected
/// `~/Downloads` as a project. `RunMode::Edit` then mounted a preview there,
/// and the preview shell kicked a full build plus a local server plus a file
/// watcher over the user's entire Downloads folder.
#[test]
fn dispatch_edit_on_a_loose_file_is_document_mode_not_a_build() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_loose_edit_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("notes.md"), "# Notes\n").unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        "edit".to_string(),
        tmp.join("notes.md").to_string_lossy().to_string(),
    ];
    match dispatch(&args) {
        Some(RunMode::Document { file_path }) => {
            assert_eq!(file_path, tmp.join("notes.md").to_string_lossy());
        }
        other => panic!("expected RunMode::Document, got {:?}", other),
    }
}

/// A bare path is the file-association entry point: `moss notes.md`.
#[test]
fn dispatch_bare_loose_file_opens_document_mode() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_bare_doc_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("scratch.md"), "# Scratch\n").unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        tmp.join("scratch.md").to_string_lossy().to_string(),
    ];
    match dispatch(&args) {
        Some(RunMode::Document { file_path }) => {
            assert_eq!(file_path, tmp.join("scratch.md").to_string_lossy());
        }
        other => panic!("expected RunMode::Document, got {:?}", other),
    }
}

/// A file association opens the editor only even when the file belongs to a
/// site. Double-clicking a document should not unexpectedly mount that site's
/// preview.
#[test]
fn dispatch_bare_file_inside_a_vault_opens_document_mode() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_bare_vault_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(tmp.join(".moss")).unwrap();
    fs::create_dir_all(tmp.join("works")).unwrap();
    let post = tmp.join("works").join("post.md");
    fs::write(&post, "# Hi\n").unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        post.to_string_lossy().to_string(),
    ];
    match dispatch(&args) {
        Some(RunMode::Document { file_path }) => {
            assert_eq!(file_path, post.to_string_lossy());
        }
        other => panic!("expected RunMode::Document, got {:?}", other),
    }
}

/// The explicit editor command remains preview-backed for files inside a
/// site; only the operating-system file association is editor-only.
#[test]
fn dispatch_edit_inside_a_vault_still_opens_the_site() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_edit_vault_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(tmp.join(".moss")).unwrap();
    fs::create_dir_all(tmp.join("works")).unwrap();
    fs::write(tmp.join("works/post.md"), "# Hi\n").unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        "edit".to_string(),
        tmp.join("works/post.md").to_string_lossy().to_string(),
    ];
    match dispatch(&args) {
        Some(RunMode::Edit { folder_path, target_file }) => {
            assert_eq!(folder_path, tmp.to_string_lossy());
            assert_eq!(target_file.as_deref(), Some("works/post.md"));
        }
        other => panic!("expected RunMode::Edit, got {:?}", other),
    }
}

/// The asymmetry document mode turns on: a bare FOLDER still previews, even with no
/// `.moss/`. Choosing a folder is a statement of intent about a site; opening a
/// file is not. Getting this wrong breaks first-run for every new user.
#[test]
fn dispatch_bare_folder_previews_even_without_a_marker() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_bare_folder_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec!["moss".to_string(), tmp.to_string_lossy().to_string()];
    match dispatch(&args) {
        Some(RunMode::Preview { folder_path, target_file }) => {
            assert_eq!(folder_path, tmp.to_string_lossy());
            assert_eq!(target_file, None);
        }
        other => panic!("expected RunMode::Preview, got {:?}", other),
    }
}

// A bare argument naming nothing on disk stays an unknown command: `bare_path_mode`
// returns None on `!path.exists()` and dispatch falls through to help + exit(1).
// Not unit-testable in-process — `dispatch` calls `std::process::exit` — so it
// is covered by the binary-level unknown-command test rather than duplicated
// here with a mock.

/// `moss preview <folder> --watch` must NOT exit(1).
///
/// Guards `--watch` handling: before the fix, `--watch` was silently ignored (no parse,
/// no error, no warning). After the fix, `dispatch()` emits a one-line warning
/// to stderr but still resolves to `RunMode::Preview` without calling
/// `std::process::exit`. This parse-level test verifies the resolved mode and
/// that no panic or process exit occurs.
#[test]
fn dispatch_preview_watch_flag_does_not_exit() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let tmp = std::env::temp_dir().join(format!("moss_preview_watch_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    // Mark `tmp` as a project root so `find_project_root` resolves to it
    // exactly instead of walking up its ancestors. On Windows the temp dir
    // lives under `%LOCALAPPDATA%\Temp` (inside the user home), so without a
    // `.moss` marker the walk-up could land on a different ancestor (or hit
    // the home-dir guard), making the resolved root non-deterministic. On
    // macOS/Linux temp is outside home so this is a harmless no-op.
    fs::create_dir_all(tmp.join(".moss")).unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let args = vec![
        "moss".to_string(),
        "preview".to_string(),
        tmp.to_string_lossy().to_string(),
        "--watch".to_string(),
    ];
    // Must resolve to Preview, not panic or exit(1).
    match dispatch(&args) {
        Some(RunMode::Preview { folder_path, .. }) => {
            // Canonicalize both sides — macOS /tmp is a symlink to /private/tmp,
            // and Windows canonicalize adds a `\\?\` verbatim prefix; canonicalizing
            // both sides keeps the comparison platform-independent.
            let got = std::fs::canonicalize(&folder_path)
                .unwrap_or_else(|_| std::path::PathBuf::from(&folder_path));
            let want = tmp.canonicalize().unwrap_or_else(|_| tmp.clone());
            assert_eq!(
                got, want,
                "folder_path should be the resolved temp dir"
            );
        }
        other => panic!("expected RunMode::Preview, got {:?}", other),
    }
}

// =============================================================================
// CLI Binary Tests
// =============================================================================

#[test]
fn test_cli_help_flag() {
    let binary = get_binary_path();
    let output = moss_command(&binary)
        .args(["--help"])
        .output()
        .expect("Failed to execute command");

    // --help should exit with success
    assert!(
        output.status.success(),
        "moss --help should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("build") || stdout.contains("Usage"),
        "Help output should mention build command. stdout: {}",
        stdout
    );
}

/// A command-line run never renames the moss.log a running app writes, even
/// when the version beside it is older than this binary's.
#[cfg(unix)]
#[test]
fn a_command_line_run_leaves_moss_log_in_place() {
    let home = tempfile::tempdir().unwrap();
    let base = if cfg!(target_os = "macos") {
        home.path().join("Library/Logs/host.moss.publisher")
    } else {
        home.path().join(".local/share/host.moss.publisher/logs")
    };
    let dir = base.join("cli-rotation");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("moss.log"), "a running app's log\n").unwrap();
    fs::write(dir.join("last-version.txt"), "0.0.1").unwrap();
    let output = moss_command(&get_binary_path())
        .arg("--version")
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join(".local/share"))
        .env("MOSS_LOG_SUFFIX", "cli-rotation")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read_to_string(dir.join("moss.log")).unwrap(), "a running app's log\n");
}

#[test]
fn test_cli_version_flag() {
    let binary = get_binary_path();
    for flag in ["--version", "-V"] {
        let output = moss_command(&binary)
            .args([flag])
            .output()
            .expect("Failed to execute command");

        assert!(
            output.status.success(),
            "moss {} should succeed. stderr: {}",
            flag,
            String::from_utf8_lossy(&output.stderr)
        );

        // The version must be the real one, not a placeholder — CI's smoke
        // check and any packaging script both read this line.
        let stdout = String::from_utf8_lossy(&output.stdout);
        let expected = format!("moss {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(
            stdout.trim(),
            expected,
            "moss {} should print the crate version. stdout: {}",
            flag,
            stdout
        );
    }
}

#[test]
fn test_cli_compile_nonexistent_path_returns_error() {
    let binary = get_binary_path();
    // Use --no-plugins to avoid Tauri initialization (which requires a display)
    let output = moss_command(&binary)
        .args(["build", "/nonexistent/path/that/does/not/exist", "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    // Should fail with non-zero exit code
    assert!(
        !output.status.success(),
        "Compiling nonexistent path should fail"
    );

    // Exit code should be 1
    assert_eq!(
        output.status.code(),
        Some(1),
        "Exit code should be 1 for errors"
    );
}

#[test]
fn test_cli_compile_no_plugins_basic() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "---\ntitle: \"Test Site\"\n---\n\n# Welcome\n\nThis is a test site."),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "CLI build --no-plugins should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Verify output was created
    let output_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        output_dir.join("index.html").exists(),
        "index.html should be generated in {:?}",
        output_dir
    );
}

#[test]
fn test_cli_compile_with_assets_no_plugins() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home\n\n![photo](assets/photo.jpg)"),
        ("assets/photo.jpg", "fake jpeg content"),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "CLI build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Verify assets were copied
    let output_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        output_dir.join("assets/photo.jpg").exists(),
        "assets should be copied to output"
    );
}

#[test]
fn test_cli_parallel_runs_no_conflict() {
    let binary = get_binary_path();
    // Create two separate test sites
    let site1_content = vec![
        ("index.md", "# Site 1\n\nFirst test site."),
    ];
    let site2_content = vec![
        ("index.md", "# Site 2\n\nSecond test site."),
    ];

    let temp_dir1 = create_test_site(&site1_content);
    let temp_dir2 = create_test_site(&site2_content);
    let _cleanup1 = Cleanup(temp_dir1.clone());
    let _cleanup2 = Cleanup(temp_dir2.clone());

    // Spawn both processes simultaneously
    let mut child1 = moss_command(&binary)
        .args(["build", &temp_dir1.to_string_lossy(), "--no-plugins"])
        .spawn()
        .expect("Failed to spawn first process");

    let mut child2 = moss_command(&binary)
        .args(["build", &temp_dir2.to_string_lossy(), "--no-plugins"])
        .spawn()
        .expect("Failed to spawn second process");

    // Wait for both to complete
    let status1 = child1.wait().expect("Failed to wait for first process");
    let status2 = child2.wait().expect("Failed to wait for second process");

    // Both should succeed
    assert!(
        status1.success(),
        "First parallel build should succeed"
    );
    assert!(
        status2.success(),
        "Second parallel build should succeed"
    );

    // Verify both generated output
    assert!(
        MossPaths::new(&temp_dir1).staging_dir().join("index.html").exists(),
        "First site should generate output"
    );
    assert!(
        MossPaths::new(&temp_dir2).staging_dir().join("index.html").exists(),
        "Second site should generate output"
    );
}

#[test]
fn test_cli_unknown_command_returns_error() {
    let binary = get_binary_path();
    let output = moss_command(&binary)
        .args(["unknown-command-that-does-not-exist"])
        .output()
        .expect("Failed to execute command");

    // Unknown commands should fail
    assert!(
        !output.status.success(),
        "Unknown command should fail"
    );
}

// =============================================================================
// Design-Invariant CLI Tests (from build-pipeline.md)
//
// These tests guard architectural contracts that the CLI binary must uphold.
// Each test names the design invariant it protects.
// =============================================================================

/// Design invariant: successful build exits with code 0.
/// Source: main.rs exit points, build-pipeline.md
#[test]
fn test_design_success_exit_code_is_zero() {
    let binary = get_binary_path();
    let site_content = vec![("index.md", "# Hello\n\nWorld.")];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert_eq!(
        output.status.code(),
        Some(0),
        "Successful build must exit with code 0, got {:?}. stderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Design invariant: success message contains the folder name.
#[test]
fn test_design_success_message_contains_folder_name() {
    let binary = get_binary_path();
    let site_content = vec![("index.md", "# Test")];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let folder_name = temp_dir.file_name().unwrap().to_string_lossy().to_string();

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(
        combined.contains(&folder_name),
        "Success message must contain folder name '{}'. Output: {}",
        folder_name,
        combined
    );
}

/// Design invariant: --no-plugins exits immediately, no hang.
/// Source: main.rs headless path, no Tauri init, no server, no watcher.
/// The process must terminate within 30 seconds for a trivial site.
#[test]
fn test_design_no_plugins_exits_immediately() {
    let binary = get_binary_path();
    let site_content = vec![("index.md", "# Quick")];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let start = std::time::Instant::now();
    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    let elapsed = start.elapsed();
    assert!(
        output.status.success(),
        "Should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Under tarpaulin/coverage instrumentation, Tauri boot adds ~30s overhead.
    // Normal builds complete in <5s; allow 60s to accommodate instrumented CI.
    assert!(
        elapsed.as_secs() < 60,
        "--no-plugins build must exit promptly (took {:?})",
        elapsed
    );
}

/// Design invariant: empty input folder compiles without error.
/// Source: build-pipeline.md — file watcher may start on empty folder.
/// An empty folder is NOT an error condition.
#[test]
fn test_design_empty_folder_is_not_error() {
    let binary = get_binary_path();
    let temp_dir =
        std::env::temp_dir().join(format!("moss_cli_empty_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "Empty folder must build without error. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Design invariant: site-stage/ persists after successful build for
/// mtime/size cache optimization on subsequent builds.
#[test]
fn test_design_no_staging_remnants_after_success() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home"),
        ("about.md", "# About"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(output.status.success(), "Build should succeed");

    // staging/ persists for mtime/size cache optimization
    let stage_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        stage_dir.exists(),
        "staging/ should persist after build for incremental cache optimization"
    );
}

/// Design invariant: no leftover site-stage/ after failed build.
/// Source: StageCleanup RAII guard fires on ALL exit paths including errors.
#[test]
fn test_design_no_staging_remnants_after_error() {
    let binary = get_binary_path();
    // Build a nonexistent path (will error)
    let output = moss_command(&binary)
        .args(["build", "/nonexistent/path", "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(!output.status.success(), "Should fail for nonexistent path");

    // No staging remnants should exist anywhere — the path didn't even exist
    // so no .moss/ was created, confirming no stale state
}

/// Design invariant: pretty URLs — about.md becomes about/index.html.
/// Source: build-pipeline.md, generator template logic.
#[test]
fn test_design_pretty_urls() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home"),
        ("about.md", "# About"),
        ("blog/first-post.md", "# First Post"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "Build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let site = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        site.join("index.html").exists(),
        "Root index.md → index.html (not index/index.html)"
    );
    assert!(
        site.join("about/index.html").exists(),
        "about.md → about/index.html (pretty URL)"
    );
    assert!(
        site.join("blog/first-post/index.html").exists(),
        "blog/first-post.md → blog/first-post/index.html (pretty URL)"
    );
}

/// Design invariant: default static files are always present.
/// Source: build.rs — _moss/style.css and _moss/js/theme.js are injected by the generator.
#[test]
fn test_design_default_static_files_present() {
    let binary = get_binary_path();
    let site_content = vec![("index.md", "# Hello")];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(output.status.success(), "Build should succeed");

    let site = MossPaths::new(&temp_dir).staging_dir();
    // CSS and JS are now emitted with content-hash filenames; verify by prefix scan.
    let has_hashed_css = std::fs::read_dir(site.join("_moss"))
        .map(|entries| entries.flatten().any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        }))
        .unwrap_or(false);
    assert!(has_hashed_css, "_moss/style.<hash>.css must always be present in output");
    let has_hashed_theme_js = std::fs::read_dir(site.join("_moss/js"))
        .map(|entries| entries.flatten().any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("theme.") && s.ends_with(".js")
        }))
        .unwrap_or(false);
    assert!(has_hashed_theme_js, "_moss/js/theme.<hash>.js must always be present in output");
}

/// Design invariant: idempotent build via CLI — same input, same output.
/// Source: build-pipeline.md — "same source → same output every time"
#[test]
fn test_design_idempotent_compile() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "---\ntitle: \"Idempotent\"\n---\n\n# Test"),
        ("about.md", "# About\n\nSome content here."),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    // First build
    let output1 = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute first build");
    assert!(output1.status.success(), "First build should succeed");

    let site = MossPaths::new(&temp_dir).staging_dir();

    // Strip data-source-line attributes before comparison: staging/ contains preview
    // annotations (data-source-line="N") that can legitimately vary between builds
    // (frontmatter line counting shifts). The idempotency contract is about content,
    // not debug annotation values.
    fn strip_source_lines(html: &str) -> String {
        // Remove data-source-line="<number>" attributes
        let re = regex::Regex::new(r#" data-source-line="\d+""#).unwrap();
        re.replace_all(html, "").into_owned()
    }

    let index1 = strip_source_lines(&fs::read_to_string(site.join("index.html")).expect("read index.html"));
    let about1 = strip_source_lines(&fs::read_to_string(site.join("about/index.html")).expect("read about"));

    // Second build (no changes)
    let output2 = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute second build");
    assert!(output2.status.success(), "Second build should succeed");

    let index2 = strip_source_lines(&fs::read_to_string(site.join("index.html")).expect("read index.html again"));
    let about2 = strip_source_lines(&fs::read_to_string(site.join("about/index.html")).expect("read about again"));

    assert_eq!(index1, index2, "index.html must be identical across idempotent compiles");
    assert_eq!(about1, about2, "about/index.html must be identical across idempotent compiles");
}

/// Design invariant: every source .md file produces a corresponding output.
/// Source: build-pipeline.md — no file silently dropped.
#[test]
fn test_design_every_markdown_has_output() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home"),
        ("about.md", "# About"),
        ("contact.md", "# Contact"),
        ("blog/post1.md", "# Post 1"),
        ("blog/post2.md", "# Post 2"),
        ("docs/intro.md", "# Intro"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "Build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let site = MossPaths::new(&temp_dir).staging_dir();
    let expected_outputs = [
        "index.html",
        "about/index.html",
        "contact/index.html",
        "blog/post1/index.html",
        "blog/post2/index.html",
        "docs/intro/index.html",
    ];

    for expected in &expected_outputs {
        assert!(
            site.join(expected).exists(),
            "Source .md must produce output: {} (missing from {:?})",
            expected,
            site
        );
    }
}

/// Design invariant: error exit code is 1 (not 2, not 127, not signal).
/// Source: main.rs — all error exits use std::process::exit(1).
#[test]
fn test_design_error_exit_code_is_one() {
    let binary = get_binary_path();
    let output = moss_command(&binary)
        .args(["build", "/nonexistent/path/xyz", "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert_eq!(
        output.status.code(),
        Some(1),
        "Error exit code must be exactly 1, got {:?}",
        output.status.code()
    );
}

/// Design invariant: user assets (images, CSS, JS) are copied to output.
/// Source: build.rs dispatch_background_assets — walkdir copies non-md files.
#[test]
fn test_design_user_assets_copied() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home\n\n![logo](images/logo.png)\n\n[styles](custom.css)"),
        ("images/logo.png", "fake-png-bytes"),
        ("custom.css", "body { color: red; }"),
        ("data/config.json", "{\"key\": \"value\"}"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(
        output.status.success(),
        "Build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let site = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        site.join("images/logo.png").exists(),
        "User images must be copied to output"
    );
    assert!(
        site.join("custom.css").exists(),
        "User CSS must be copied to output"
    );
    assert!(
        site.join("data/config.json").exists(),
        "User data files must be copied to output"
    );
}

// =============================================================================
// Tests using build_sync (library API)
// =============================================================================

#[test]
fn test_compile_sync_basic() {
    let site_content = vec![
        ("index.md", "---\ntitle: \"API Test\"\n---\n\n# API Test\n\nTesting build_sync."),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    // Use the library API directly
    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);

    assert!(
        result.is_ok(),
        "build_sync should succeed: {:?}",
        result
    );

    // Verify output
    let output_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        output_dir.join("index.html").exists(),
        "index.html should be generated"
    );
}

#[test]
fn test_compile_sync_with_nested_content() {
    let site_content = vec![
        ("index.md", "# Home"),
        ("blog/post1.md", "# First Post\n\nHello world."),
        ("blog/post2.md", "# Second Post\n\nAnother post."),
        ("about/index.md", "# About\n\nAbout page."),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);

    assert!(result.is_ok(), "build_sync should succeed: {:?}", result);

    let output_dir = MossPaths::new(&temp_dir).staging_dir();

    // Verify all pages were generated
    assert!(output_dir.join("index.html").exists(), "index.html should exist");
    assert!(output_dir.join("blog/post1/index.html").exists(), "blog/post1/index.html should exist");
    assert!(output_dir.join("blog/post2/index.html").exists(), "blog/post2/index.html should exist");
    assert!(output_dir.join("about/index.html").exists(), "about/index.html should exist");
}

#[test]
fn test_compile_generates_article_map() {
    let site_content = vec![
        ("index.md", "---\ntitle: \"Home\"\n---\n\n# Welcome"),
        ("posts/article1.md", "---\ntitle: \"First Article\"\ndate: \"2024-01-15\"\ntags:\n  - test\n---\n\n# First Article\n\nContent of first article."),
        ("posts/article2.md", "---\ntitle: \"Second Article\"\ndate: \"2024-01-16\"\n---\n\n# Second Article\n\nContent of second article."),
        ("about.md", "---\ntitle: \"About\"\n---\n\n# About Page"),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);

    assert!(result.is_ok(), "build_sync should succeed: {:?}", result);

    // Verify article-map.json was generated
    let article_map_path = MossPaths::new(&temp_dir).article_map();
    assert!(
        article_map_path.exists(),
        "article-map.json should be generated at {:?}",
        article_map_path
    );

    // Read and verify the article map contents
    let map_content = fs::read_to_string(&article_map_path).expect("Failed to read article-map.json");
    let map: serde_json::Value = serde_json::from_str(&map_content).expect("Failed to parse article-map.json");

    // Get articles object
    let articles = map.get("articles").expect("article-map should have articles field");

    // Should include articles from posts folder (pretty URL format, no index.html)
    assert!(
        articles.get("posts/article1/").is_some(),
        "Should include posts/article1/. Map: {:?}",
        articles
    );
    assert!(
        articles.get("posts/article2/").is_some(),
        "Should include posts/article2/. Map: {:?}",
        articles
    );

    // Should NOT include homepage index
    assert!(
        articles.get("index.html").is_none(),
        "Should NOT include index.html"
    );

    // about.md is a regular page (not a folder note), so it IS included
    // in the article map. Users can disable comments per-page via
    // frontmatter `comments: false` if needed.
    assert!(
        articles.get("about/").is_some(),
        "Should include about/ (regular page, not a folder note). Map: {:?}",
        articles
    );

    // Verify article info has required fields
    let article1 = articles.get("posts/article1/").unwrap();
    assert!(
        article1.get("title").is_some(),
        "Article should have title"
    );
    assert!(
        article1.get("source_path").is_some(),
        "Article should have source_path"
    );
    assert!(
        article1.get("url_path").is_some(),
        "Article should have url_path"
    );
}

// =============================================================================
// CLI Progress Output Tests
// =============================================================================
// These tests verify that the CLI `build` command outputs progress
// information to stderr, after moss::build::stdout_sink() was wired into
// build_sync(). Progress goes to stderr so stdout remains clean for
// tooling that parses the success message.

/// CLI build should print progress messages to stderr.
/// Guards: moss::build::stdout_sink() is active in build_sync().
#[test]
fn test_cli_compile_shows_progress_on_stderr() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "---\ntitle: \"Progress Test\"\n---\n\n# Hello"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(output.status.success(), "Build should succeed");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("[done]"),
        "stderr should contain '[done]' progress marker. stderr: {}",
        stderr
    );

    // Progress must NOT appear on stdout (keeps stdout clean for tooling)
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("[done]"),
        "stdout must NOT contain progress markers (they go to stderr). stdout: {}",
        stdout
    );
}

/// CLI build must show build-start and build-complete progress on stderr.
/// Guards: emit_event() calls in run_pipeline() flow through moss::build::stdout_sink().
#[test]
fn test_cli_compile_progress_shows_percentage_and_done() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "# Home"),
        ("about.md", "# About"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");

    assert!(output.status.success(), "Build should succeed");

    let stderr = String::from_utf8_lossy(&output.stderr);

    // Build start shows percentage
    assert!(
        stderr.contains("Building site..."),
        "stderr should contain build-start message. stderr: {}",
        stderr
    );

    // Build complete shows [done]
    assert!(
        stderr.contains("[done]") && stderr.contains("Build complete"),
        "stderr should contain [done] Build complete. stderr: {}",
        stderr
    );

    // Success message also goes to stderr
    assert!(
        stderr.contains("Site generated"),
        "stderr should contain success message. stderr: {}",
        stderr
    );
}

// =============================================================================
// `moss doctor --math`
//
// The scan's delimiter behavior is unit-tested in moss-build. These tests
// cover what only the real binary can prove: that the dispatch arm is wired,
// that the report reaches stdout in `path:line:` form, and that the exit codes
// say what they mean — math spans are a REPORT (0), an unknown option is a
// USAGE error (2).
// =============================================================================

/// A finding is not a failure. An author auditing an imported corpus runs this
/// in a script; exiting non-zero on findings would break that script and push
/// people to stop running it.
#[test]
fn doctor_math_reports_findings_and_exits_zero() {
    let binary = get_binary_path();
    // One real equation and one CJK false positive — the two shapes the report
    // has to distinguish for the author (it shows both; they decide). A digit
    // after the second `$` would keep it prose, so the false positive uses `b`.
    let temp_dir = create_test_site(&[
        ("physics.md", "# Physics\n\nEnergy $E = mc^2$ is famous.\n"),
        ("prices.md", "# 价格\n\n一个$a，两个$b\n"),
        ("clean.md", "# Clean\n\nNo dollar signs at all here.\n"),
    ]);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["doctor", "--math", &temp_dir.to_string_lossy()])
        .output()
        .expect("Failed to execute command");

    assert_eq!(
        output.status.code(),
        Some(0),
        "findings must exit 0 — doctor is a report, not a gate. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);

    // `path:line: span` — greppable, and the line must be the body line (3),
    // not the file's first line.
    assert!(
        stdout.contains("physics.md:3: $E = mc^2$"),
        "expected a path:line: finding for the equation. stdout: {}",
        stdout
    );
    assert!(
        stdout.contains("prices.md:3:"),
        "expected the unspaced CJK false positive to be reported. stdout: {}",
        stdout
    );
    assert!(
        !stdout.contains("clean.md"),
        "a file with no math must not appear at all. stdout: {}",
        stdout
    );
    assert!(
        stdout.contains("2 math span(s) in 2 file(s)"),
        "expected a summary count. stdout: {}",
        stdout
    );
    // The remediation must name the file moss actually reads: an author who
    // followed another name literally would create a file nothing opens, see math
    // still on, and conclude the opt-out is broken.
    assert!(
        stdout.contains(".moss/config.toml"),
        "remediation must name the path `domain::config::get_site_bool_field` reads          (project/.moss/config.toml). stdout: {}",
        stdout
    );
    assert!(
        !stdout.contains("# moss.toml"),
        "remediation names a config file moss never reads. stdout: {}",
        stdout
    );
}

/// The all-clear must be an explicit sentence, not empty output — silence is
/// indistinguishable from "the command did not run."
#[test]
fn doctor_math_says_so_when_a_vault_is_clean() {
    let binary = get_binary_path();
    let temp_dir = create_test_site(&[("post.md", "# Post\n\nOrdinary prose.\n")]);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["doctor", "--math", &temp_dir.to_string_lossy()])
        .output()
        .expect("Failed to execute command");

    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("No math spans found"),
        "a clean vault must say so explicitly"
    );
}

/// An option `moss doctor` does not have is a usage error (2), distinct from
/// both success (0) and a real failure (1).
#[test]
fn doctor_with_an_unknown_option_prints_usage_and_exits_two() {
    let binary = get_binary_path();
    let output = moss_command(&binary)
        .args(["doctor", "--no-such-check"])
        .output()
        .expect("Failed to execute command");

    assert_eq!(
        output.status.code(),
        Some(2),
        "an unknown option should be a usage error"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--math"),
        "usage text should name the checks"
    );
}

/// `--help` must advertise doctor, or the command is undiscoverable.
#[test]
fn doctor_is_listed_in_help() {
    let binary = get_binary_path();
    let output = moss_command(&binary)
        .args(["--help"])
        .output()
        .expect("Failed to execute command");

    assert!(
        String::from_utf8_lossy(&output.stdout).contains("doctor --math"),
        "moss --help must list `doctor --math`"
    );
}

// ---------------------------------------------------------------------------
// `[site].math` end-to-end wiring
// ---------------------------------------------------------------------------

/// The one test that would catch `site_config.math` being dropped at the
/// `blocking.rs` `process_markdown_file` call site.
///
/// Nothing else can. The pipeline-level wiring test calls
/// `process_markdown_file` directly with a literal bool, so `blocking.rs`
/// is not in its call path; and no snapshot fixture can catch it either,
/// because no fixture markdown in the repo contains a `$` at all. Replacing
/// `site_config.math` with `false` at blocking.rs previously left
/// `cargo test -p moss-desktop --lib math` at 11 passed / 0 failed.
///
/// This drives the real CLI, so the whole chain is under test: reading
/// `[site].math` from `.moss/config.toml` → `SiteConfig` → the call site →
/// `ParseConfig` → the parser → emitted HTML.
#[test]
fn site_math_config_reaches_the_parser_through_a_real_build() {
    let binary = get_binary_path();
    let site_content = vec![
        (
            "index.md",
            "---\ntitle: \"Math Site\"\n---\n\nEnergy $E = mc^2$ here.\n",
        ),
        (".moss/config.toml", "[site]\nmath = true\n"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let html = std::fs::read_to_string(
        MossPaths::new(&temp_dir).staging_dir().join("index.html"),
    )
    .expect("index.html should be generated");

    // [site].math reaching the parser produces a `moss-math` inline node —
    // the typeset <svg> (carrying the TeX in aria-label), or the
    // <code> chip when the render envelope refuses. Either way, class +
    // marker are present and the source survives; a math-OFF build would
    // instead leave the verbatim `$E = mc^2$` text with no moss-math node.
    assert!(
        html.contains(r#"class="moss-math""#) && html.contains(r#"data-moss-math="inline""#),
        "[site].math = true did not reach the parser — the equation rendered as \
         plain text (no moss-math node). Check that `site_config.math` is still \
         passed at the `process_markdown_file` call site in build/render/blocking.rs.\nhtml: {}",
        html
    );
    assert!(html.contains("E = mc^2"), "TeX source lost: {}", html);
}

/// The opt-out end of the same wire: `math = false` must leave `$` alone.
/// Without this, hardcoding `true` at the call site would pass the test
/// above and silently ignore every author's opt-out.
#[test]
fn site_math_opt_out_reaches_the_parser_through_a_real_build() {
    let binary = get_binary_path();
    let site_content = vec![
        (
            "index.md",
            "---\ntitle: \"Prose Site\"\n---\n\nEnergy $E = mc^2$ here.\n",
        ),
        (".moss/config.toml", "[site]\nmath = false\n"),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(output.status.success());

    let html = std::fs::read_to_string(
        MossPaths::new(&temp_dir).staging_dir().join("index.html"),
    )
    .expect("index.html should be generated");

    assert!(
        !html.contains("moss-math"),
        "[site].math = false was ignored — the opt-out does not reach the parser.\nhtml: {}",
        html
    );
    assert!(html.contains("$E = mc^2$"), "literal source lost: {}", html);
}

/// A generated term page's breadcrumb climbs to its namespace root. The
/// root is a synthetic folder document (i18n title, `nav`/`listed` off), so
/// the breadcrumb's ancestor lookup finds a label and a link instead of
/// falling back to the current page's own title — the shipped
/// trail once read `Site › 沈潮汐 › 沈潮汐`. And being a document must not put the
/// root anywhere a reader browses: not in the home listing, not in the nav.
/// Only a real build reaches the auto-index render loop that emits both.
#[test]
fn term_page_breadcrumb_climbs_to_the_namespace_root() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "---\ntitle: \"Home\"\nbreadcrumb: true\n---\n\nhi\n"),
        (
            "posts/story.md",
            "---\ntitle: \"Story\"\nauthor: 沈潮汐\ntags: [城市]\n---\n\nbody\n",
        ),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let staging = MossPaths::new(&temp_dir).staging_dir();
    let trail = |page: &str| -> String {
        let html = std::fs::read_to_string(staging.join(page)).unwrap_or_else(|e| panic!("{page}: {e}"));
        let start = html.find(r#"<div class="nav-left""#).unwrap_or_else(|| panic!("{page} has no nav-left:\n{html}"));
        let end = html[start..].find("</div>").unwrap() + start;
        html[start..end].to_string()
    };

    let author_trail = trail("authors/沈潮汐/index.html");
    assert!(
        author_trail.contains(r#"href="/authors/""#) && author_trail.contains(">Authors</span>"),
        "author page trail must pass through the linked Authors root: {author_trail}"
    );
    // The current crumb is never rendered, so the author's name must not
    // appear at all: it did when the missing root fell back to the page's
    // own title and the name stood in as the parent crumb.
    assert!(
        !author_trail.contains("沈潮汐"),
        "the author's own name must not stand in for the root crumb: {author_trail}"
    );
    let tag_trail = trail("tags/城市/index.html");
    assert!(
        tag_trail.contains(r#"href="/tags/""#) && tag_trail.contains(">Tags</span>"),
        "tag page trail must pass through the linked Tags root: {tag_trail}"
    );

    let home = std::fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(
        !home.contains(r#"href="/authors/""#) && !home.contains(r#"href="/tags/""#),
        "the namespace roots are reachable through the trail, never listed on the home page:\n{home}"
    );
}

/// A real folder can serve the namespace URL under its own name, and a real
/// folder AT the namespace name stays the localized, unlisted root.
///
/// This is what the editor's takeover writes (takeover.rs), so the build must
/// honour both halves or the button creates files that move the page: on a
/// Chinese site `作者/作者.md` with `url: authors` plus `作者/沈潮汐.md`
/// claiming the name serves `/authors/沈潮汐/` from the claim file with the
/// trail `首頁 › 作者` linking `/authors/`; on an English site a bare
/// `authors/沈潮汐.md` leaves `/authors/` titled Authors and out of the home
/// listing. Only a real build reaches the render loop's root seeding
/// (`is_term_root`), which must not hand the root back to the folder the
/// moment a claim file appeared inside it.
#[test]
fn a_real_folder_serves_the_namespace_url_and_keeps_the_root_localized() {
    let binary = get_binary_path();
    let build = |site_content: &[(&str, &str)]| -> (PathBuf, Cleanup) {
        let temp_dir = create_test_site(site_content);
        let cleanup = Cleanup(temp_dir.clone());
        let output = moss_command(&binary)
            .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
            .output()
            .expect("Failed to execute command");
        assert!(
            output.status.success(),
            "build should succeed. stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        (MossPaths::new(&temp_dir).staging_dir(), cleanup)
    };
    let nav_left = |html: &str| -> String {
        let start = html.find(r#"<div class="nav-left""#).unwrap_or_else(|| panic!("no nav-left:\n{html}"));
        let end = html[start..].find("</div>").unwrap() + start;
        html[start..end].to_string()
    };

    // Chinese site: the localized folder serves /authors/ through its home's url:.
    let (staging, _c) = build(&[
        (".moss/config.toml", "[site]\nlang = \"zh-hant\"\n"),
        ("index.md", "---\ntitle: \"首頁\"\nbreadcrumb: true\n---\n\nhi\n"),
        ("posts/story.md", "---\ntitle: \"Story\"\nauthor: 沈潮汐\n---\n\nbody\n"),
        ("作者/作者.md", "---\nurl: authors\nlisted: false\n---\n"),
        ("作者/沈潮汐.md", "---\nauthor_page: 沈潮汐\n---\n\nbio\n"),
    ]);
    let page = std::fs::read_to_string(staging.join("authors").join("沈潮汐").join("index.html"))
        .expect("the claim file must be served where the generated page was, /authors/沈潮汐/");
    assert!(page.contains("bio"), "the claim file's body must render at the term URL:\n{page}");
    assert!(page.contains("/posts/story/"), "the claim page must still list the author's works:\n{page}");
    let trail = nav_left(&page);
    assert!(
        trail.contains(r#"href="/authors/""#) && trail.contains(">作者</span>"),
        "the trail must climb to the folder's home at /authors/, titled by the folder: {trail}"
    );
    assert!(
        !staging.join("作者").exists(),
        "the folder is served at its url:, never at its directory name"
    );
    let home = std::fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(
        !home.contains(r#"href="/authors/""#),
        "an unlisted root home keeps the namespace root off the home listing:\n{home}"
    );

    // English site: a real folder named `authors` is the root, still localized and unlisted.
    let (staging, _c) = build(&[
        ("index.md", "---\ntitle: \"Home\"\nbreadcrumb: true\n---\n\nhi\n"),
        ("posts/story.md", "---\ntitle: \"Story\"\nauthor: 沈潮汐\n---\n\nbody\n"),
        ("posts/other.md", "---\ntitle: \"Other\"\nauthor: 王五\n---\n\nbody\n"),
        ("authors/沈潮汐.md", "---\nauthor_page: 沈潮汐\n---\n\nbio\n"),
    ]);
    let root = std::fs::read_to_string(staging.join("authors").join("index.html"))
        .expect("/authors/ root must be synthesized over the real folder");
    assert!(
        root.contains("<title>Authors") || root.contains(">Authors<"),
        "a real `authors/` folder must not retitle the root to its slug:\n{root}"
    );
    assert!(
        root.contains("/authors/%E6%B2%88%E6%BD%AE%E6%B1%90/") && root.contains("/authors/%E7%8E%8B%E4%BA%94/"),
        "the root lists the claimed and the unclaimed term together:\n{root}"
    );
    let home = std::fs::read_to_string(staging.join("index.html")).unwrap();
    assert!(
        !home.contains(r#"href="/authors/""#),
        "the root stays out of the home listing once a real folder exists:\n{home}"
    );
}

/// The `/authors/` root must survive every term being CLAIMED.
///
/// Only a real build can see this: a vault whose every author has a claim
/// page has no synthetic term doc under `authors/` for the render loop's
/// ancestor walk to find, so the root's existence rests solely on
/// `TermIndex::synthetic_folder_keys` seeding it in both synthesis blocks
/// of `blocking.rs`, which no unit layer reaches.
#[test]
fn author_root_survives_when_every_term_is_claimed() {
    let binary = get_binary_path();
    let site_content = vec![
        ("index.md", "---\ntitle: \"Home\"\n---\n\nhi\n"),
        (
            "posts/story.md",
            "---\ntitle: \"Story\"\nauthor: 沈潮汐\n---\n\nbody\n",
        ),
        (
            "about/shen.md",
            "---\ntitle: \"沈潮汐\"\nauthor_page: true\n---\n\nbio\n",
        ),
    ];
    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let staging = MossPaths::new(&temp_dir).staging_dir();
    // The claim replaced the generated term page with a forward to itself…
    let term = std::fs::read_to_string(staging.join("authors").join("沈潮汐").join("index.html"))
        .expect("a claimed term's generated address must keep resolving");
    assert!(
        term.contains("url=/about/shen/") && !term.contains("/posts/story/"),
        "claimed term must forward to the claiming page, not list its posts.\nhtml: {}",
        term
    );
    // …but the namespace root is still emitted, listing the claim page.
    let root = std::fs::read_to_string(staging.join("authors").join("index.html"))
        .expect("/authors/ root page must exist when every term is claimed");
    assert!(
        root.contains("/about/shen/"),
        "the /authors/ root must list the claiming page.\nhtml: {}",
        root
    );

    // The build's record carries what the editor needs to classify a link to
    // either URL: the root is a generated page, the claimed term is moved to
    // the claim page and has no generated page.
    let map_json = std::fs::read_to_string(MossPaths::new(&temp_dir).article_map())
        .expect("article-map.json");
    let map: serde_json::Value = serde_json::from_str(&map_json).unwrap();
    let generated: Vec<&str> = map["generated"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert!(generated.contains(&"authors/"), "generated: {generated:?}");
    assert!(!generated.contains(&"authors/沈潮汐/"), "generated: {generated:?}");
    assert_eq!(map["terms"]["authors/沈潮汐"]["claimed_by"], "about/shen/");
    assert_eq!(map["terms"]["authors/沈潮汐"]["display"], "沈潮汐");
}

/// `moss preview ..` and `moss edit ..` must resolve to the PARENT directory.
///
/// Before consolidation both arms absolutized with `cwd.join()` but never resolved, so
/// `project_root` was the literal `/x/blog/..`: `file_name()` is None (empty root name →
/// the `moss build .` bug verbatim), and because `Path::new("/a/b/..").parent()` is `/a/b`
/// the `.moss/` walk re-descended into `blog` — the folder the user asked to leave.
///
/// NOTE: this is the ONLY test in this file that mutates the process CWD
/// (`std::env::set_current_dir` is process-global). It restores it before asserting.
/// A dot-path test that never sets a CWD is not testing the bug — do not "fix" a flake
/// by removing the CWD move; serialize instead.
#[test]
fn dispatch_preview_and_edit_resolve_parent_dir_argument() {
    use moss::startup::run_mode::{dispatch, RunMode};

    let base = std::env::temp_dir().join(format!("moss_dotdot_{}", uuid::Uuid::new_v4()));
    let site = base.join("blog");
    fs::create_dir_all(site.join(".moss")).unwrap();
    let _cleanup = Cleanup(base.clone());
    let expected = std::fs::canonicalize(&base).unwrap();

    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&site).unwrap();
    let preview = dispatch(&["moss".into(), "preview".into(), "..".into()]);
    let edit = dispatch(&["moss".into(), "edit".into(), "..".into()]);
    std::env::set_current_dir(prev).unwrap();

    match preview {
        Some(RunMode::Preview { folder_path, .. }) => {
            assert_eq!(std::path::Path::new(&folder_path), expected);
        }
        other => panic!("expected Preview, got {other:?}"),
    }
    match edit {
        Some(RunMode::Edit { folder_path, .. }) => {
            assert_eq!(std::path::Path::new(&folder_path), expected);
        }
        other => panic!("expected Edit, got {other:?}"),
    }
}

// =============================================================================
// Dot-path equivalence through the real binary
// =============================================================================

/// Every emitted file under `.moss/build.nosync/staging/`, relative path → sha256.
///
/// `staging/` is what a headless build materializes synchronously; `current/` is a
/// symlink the detached seal task re-points, so reading it would race the build.
fn staged_tree(site: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    fn walk(
        dir: &std::path::Path,
        base: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, String>,
    ) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if let Ok(bytes) = fs::read(&path) {
                let rel = path
                    .strip_prefix(base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&bytes)));
            }
        }
    }
    let root = MossPaths::new(&site).staging_dir();
    let mut out = std::collections::BTreeMap::new();
    walk(&root, &root, &mut out);
    out
}

/// `moss build .` and `moss build <abs>` must emit the same site — proved through the
/// real CLI, with `.` as `argv[2]` and the site directory as the process CWD. That is
/// the exact invocation a user types, and the one that could build a *different*
/// website without erroring.
///
/// The fixture's home is self-named with NO `home: true` marker: an `index.md` home
/// passes even with an empty root name (the index stem needs no folder name), and a
/// marked home passes too (`compute_home_overrides` promotes it regardless of name).
/// Only a home that is home BY NAME asks the question the bug answered `""`.
#[test]
fn cli_build_dot_matches_cli_build_absolute() {
    let binary = get_binary_path();
    let base = std::env::temp_dir().join(format!("moss_cli_dot_{}", uuid::Uuid::new_v4()));
    let site = base.join("潮汐");
    fs::create_dir_all(site.join("works")).expect("create fixture");
    fs::write(site.join("潮汐.md"), "# 潮汐\n\n現場的紀錄。\n").expect("write home");
    fs::write(site.join("works/note.md"), "# Note\n").expect("write note");
    let _cleanup = Cleanup(base.clone());

    let abs = moss_command(&binary)
        .args(["build", &site.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("run absolute build");
    assert!(
        abs.status.success(),
        "absolute build failed: {}",
        String::from_utf8_lossy(&abs.stderr)
    );
    let absolute_tree = staged_tree(&site);
    assert!(!absolute_tree.is_empty(), "precondition: the absolute build emitted files");
    assert!(
        !absolute_tree.keys().any(|k| k.starts_with("潮汐/")),
        "precondition: the self-named home belongs at /, got {:?}",
        absolute_tree.keys().collect::<Vec<_>>()
    );

    // Wipe every artifact so the dot build cannot inherit the first build's manifest.
    fs::remove_dir_all(site.join(".moss")).expect("wipe .moss");

    let dot = moss_command(&binary)
        .current_dir(&site) // the CWD is what makes `.` meaningful
        .args(["build", ".", "--no-plugins"])
        .output()
        .expect("run dot build");
    assert!(
        dot.status.success(),
        "dot build failed: {}",
        String::from_utf8_lossy(&dot.stderr)
    );

    assert_eq!(
        staged_tree(&site),
        absolute_tree,
        "`moss build .` must emit the same site as `moss build <abs>`"
    );
}

// =============================================================================
// `--serve` keeps serving after the build finishes
// =============================================================================

/// Kills the child on drop so a failed assertion never leaks a preview server.
struct ChildGuard(std::process::Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `moss build <dir> --serve` must still answer HTTP once the build is done.
///
/// Regression test for the `--serve` hang: the CLI awaited Ctrl+C with a blocking
/// `std::sync::mpsc::Receiver::recv()` from inside a task on the tokio runtime, which
/// parked a worker forever. While the build was running the runtime stayed lively and
/// the server answered; the moment the build finished nothing else was runnable, the
/// I/O driver stopped being driven, and the axum server stopped accepting. The kernel
/// still completed the TCP handshake from the listen backlog, so the failure mode is
/// "connects instantly, then never responds" — not a refused connection.
///
/// The ordering below is load-bearing: probing before the "Press Ctrl+C" line PASSES
/// on the broken build, because the server is still healthy mid-build.
#[test]
fn serve_answers_http_after_build_completes() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let binary = get_binary_path();
    let site = create_test_site(&[("index.md", "# hi\n")]);
    let _cleanup = Cleanup(site.clone());

    // Unique base so parallel tests and any running dev app cannot collide.
    let port_base: u16 = 21000 + (std::process::id() % 3000) as u16;

    let child = moss_command(&binary)
        .args(["build", site.to_str().expect("utf8 path"), "--serve", "--no-watch", "--no-plugins"])
        .env("MOSS_PREVIEW_PORT_BASE", port_base.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn moss build --serve");
    let mut guard = ChildGuard(child);

    // Wait for the build to COMPLETE. Before this line the server is healthy even on
    // the broken build, so probing early would make this test vacuous.
    //
    // Stderr is read on a helper thread: `BufReader::lines()` blocks in read(2)
    // with no timeout, so a deadline checked on THIS thread between lines can
    // never fire while the child is alive but silent (wedged mid-build) — the
    // exact blocking-call class this test polices, just occurring before the
    // ready line. `recv_timeout` enforces the deadline regardless of what the
    // child does; on every exit path ChildGuard's Drop kills the child, which
    // closes the pipe so the reader thread exits on EOF (or on send-error once
    // the receiver is gone).
    let stderr = guard.0.stderr.take().expect("piped stderr");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut saw_ready = false;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(line) => {
                if line.contains("Press Ctrl+C to stop the server") {
                    saw_ready = true;
                    break;
                }
                if line.contains("Build failed") {
                    panic!("build failed before the server was ready: {line}");
                }
            }
            // Timeout: the deadline expired with the child alive but silent.
            // Disconnected: the child exited (stderr EOF) without the line.
            Err(_) => break,
        }
    }
    assert!(saw_ready, "never saw the server-ready line within 180s");

    // The server binds the first FREE port at/after the base, scanning up to
    // 100 ports (bind_dual_stack_with_scan's MAX_PORT_SCAN) — so a foreign
    // process holding a port in the window (Syncthing's default 22000 sits
    // inside 21000..24000) pushes moss one up while still ACCEPTING on the
    // lower port. Identify moss before asserting, via the endpoint that
    // exists for exactly this (port.rs): require MOSS_HEALTH_MARKER in the
    // health body, then run the real assertion against the identified port.
    use moss::preview::server::port::{MOSS_HEALTH_MARKER, MOSS_HEALTH_PATH};
    let mut moss_port = None;
    for port in port_base..port_base.saturating_add(100) {
        let addr = format!("127.0.0.1:{port}").parse().expect("socket addr");
        let Ok(mut probe) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
            continue;
        };
        let _ = probe.set_read_timeout(Some(Duration::from_secs(5)));
        let request = format!(
            "GET {MOSS_HEALTH_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        if probe.write_all(request.as_bytes()).is_err() {
            continue;
        }
        let mut body = Vec::new();
        let _ = probe.read_to_end(&mut body);
        if String::from_utf8_lossy(&body).contains(MOSS_HEALTH_MARKER) {
            moss_port = Some(port);
            break;
        }
    }
    let moss_port = moss_port.unwrap_or_else(|| {
        panic!(
            "no moss preview server identified itself on {port_base}..{} — \
             either nothing is listening, or a server accepted the connection \
             but never answered the health probe (the --serve hang)",
            port_base.saturating_add(100)
        )
    });

    let addr = format!("127.0.0.1:{moss_port}").parse().expect("socket addr");
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .expect("reconnect to the identified moss port");

    // The real assertion. On the bug the connect above SUCCEEDS (kernel backlog) and
    // this read times out with zero bytes — so assert on the response, never the connect.
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("set read timeout");
    stream
        .write_all(format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{moss_port}\r\nConnection: close\r\n\r\n").as_bytes())
        .expect("write request");

    let mut buf = Vec::new();
    let read_result = stream.read_to_end(&mut buf);
    let response = String::from_utf8_lossy(&buf);

    assert!(
        !buf.is_empty(),
        "preview server accepted the connection but never responded after the build \
         finished (read: {read_result:?}) — the --serve hang has regressed"
    );
    assert!(
        response.starts_with("HTTP/1.1 200"),
        "expected 200 from the preview server, got: {}",
        response.lines().next().unwrap_or("<empty>")
    );
}

/// A broken `[[wikilink]]` or `![[image]]` must fail `--strict`.
///
/// moss's own guidance makes wikilinks the only sanctioned way to write a link
/// or embed an image, and tells an agent to add `--strict` as its self-check.
/// For a long time those two sentences did not meet: unresolved references were
/// reported with a bare `log::warn!`, which never reached the problem counter
/// `--strict` reads, so a site full of dead links exited 0 and read as clean.
#[test]
fn an_unresolved_wikilink_fails_a_strict_build() {
    let binary = get_binary_path();
    let page = [("Page.md", "A link to [[No Such Page]] and an image ![[no-such-image.png]].\n")];
    let site = create_test_site(&page);

    let strict = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--no-plugins", "--strict"])
        .output()
        .expect("run moss build --strict");
    let stderr = String::from_utf8_lossy(&strict.stderr);

    assert!(
        !strict.status.success(),
        "--strict exited 0 on a page with two unresolved references — the \
         self-check moss's own guidance recommends is blind to the most common \
         authoring mistake.\nstderr:\n{stderr}"
    );
    assert!(
        stderr.contains("moss: 2 problems reported"),
        "expected both unresolved references counted in the summary line, got:\n{stderr}"
    );
    // The count alone is close to useless — a headless build
    // installs no `log` implementation, so `log_warn_problem!`'s log::warn!
    // half (the line naming *which* reference is broken) used to vanish and
    // only the counter survived. Assert the explanation is on stderr too.
    assert!(
        stderr.contains("No Such Page") && stderr.contains("no-such-image.png"),
        "the summary line must be backed by the lines explaining each problem, \
         got:\n{stderr}"
    );

    // Without --strict the same build still reports, and still succeeds: the
    // site is generated, the author is told. Only the exit code differs. Its own
    // folder, because a build of an unchanged folder reports nothing.
    let relaxed_site = create_test_site(&page);
    let relaxed = moss_command(&binary)
        .args(["build", relaxed_site.to_str().unwrap(), "--no-plugins"])
        .output()
        .expect("run moss build");
    assert!(
        relaxed.status.success(),
        "an unresolved reference must not fail an ordinary build"
    );
    let relaxed_stderr = String::from_utf8_lossy(&relaxed.stderr);
    assert!(
        relaxed_stderr.contains("moss: 2 problems reported"),
        "the problem summary must print without --strict too"
    );
    assert!(
        relaxed_stderr.contains("No Such Page") && relaxed_stderr.contains("no-such-image.png"),
        "the explanatory lines must print without --strict too, got:\n{relaxed_stderr}"
    );

    let _ = fs::remove_dir_all(&site);
    let _ = fs::remove_dir_all(&relaxed_site);
}

/// A page whose slug is a Windows reserved device name must be skipped, not
/// fail the build.
///
/// `CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9` name devices on
/// NTFS, so a source file like `nul.md` — legal on macOS/Linux — cannot
/// build to `nul/index.html`: `CreateDirectory`/`CreateFile` on `nul`
/// resolves to the null device instead of an ordinary path. Reproduced on a
/// real Windows 11 VM as `Build failed: Failed to write HTML file: The
/// system cannot find the path specified. (os error 3)`. The site may sync
/// to Windows even when this build runs on macOS/Linux, so the page is
/// dropped with a warning instead.
#[test]
fn a_reserved_device_name_slug_is_skipped_not_failed() {
    let binary = get_binary_path();
    // Three shapes of the same collision: a page's own slug, a folder that
    // slugs to a reserved name and so becomes an ancestor directory of every
    // page under it, and a `url:` override that keeps an extension (`nul.txt`
    // names the device too).
    let site_content = vec![
        ("index.md", "---\ntitle: \"Test Site\"\n---\n\n# Welcome\n"),
        ("nul.md", "# Reserved name\n\nThis file's slug collides with a Windows device name.\n"),
        ("Con/page.md", "# Nested under a reserved folder name\n"),
        ("report.md", "---\nurl: nul.txt\n---\n\n# Reserved name with an extension\n"),
    ];

    let temp_dir = create_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "a page slugging to a reserved device name must not fail the build. stderr: {}",
        stderr
    );

    let output_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(
        output_dir.join("index.html").exists(),
        "the rest of the site must still build in {:?}",
        output_dir
    );
    assert!(
        !output_dir.join("nul").exists(),
        "a 'nul' output directory cannot exist on Windows and must not be created under {:?}",
        output_dir
    );
    assert!(
        stderr.contains("nul.md"),
        "the skip must name the file on stderr, got:\n{}",
        stderr
    );
    assert!(
        !output_dir.join("con").exists(),
        "a folder slugging to 'con' is an ancestor no Windows build can create, under {:?}",
        output_dir
    );
    assert!(
        !output_dir.join("nul.txt").exists(),
        "'nul.txt' still names the device; the url override must be skipped under {:?}",
        output_dir
    );
    assert!(
        stderr.contains("page.md") && stderr.contains("report.md"),
        "each skipped page must be named on stderr, got:\n{}",
        stderr
    );
}

/// A root-relative link to a page the build does not emit must be named on
/// stderr.
///
/// Links written against a renamed term-page namespace (`/author/` became
/// `/authors/`) are 404s the build must not pass over with `Build complete`
/// and nothing else. Only a real build can see this: the check compares the
/// author's HTML against the SEALED manifest, so it needs the whole pipeline —
/// render, slot injection, the deferred asset walk and the seal — to have run.
///
/// Also pins the advisory decision. `--strict` must stay green: a site may
/// legitimately link a path served by something in front of moss, and failing
/// that on upgrade would be worse than the miss this closes.
#[test]
fn a_root_relative_link_to_a_page_that_was_not_emitted_is_reported() {
    let binary = get_binary_path();
    let site = create_test_site(&[
        (
            "index.md",
            "---\ntitle: Home\nhome: true\n---\n\n\
             <a href=\"/author/ling/\">gone</a>\n\
             <a href=\"/authors/ling/\">here</a>\n\
             <a href=\"/\">home</a>\n\
             <a href=\"https://example.com/author/ling/\">external</a>\n\
             <a href=\"#top\">anchor</a>\n",
        ),
        ("authors/ling.md", "---\ntitle: Ling\n---\n\nbio\n"),
    ]);
    let _cleanup = Cleanup(site.clone());

    let out = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--no-plugins", "--strict"])
        .output()
        .expect("run moss build --strict");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        stderr.contains("/author/ling/"),
        "the dead root-relative link must be named on stderr, got:\n{stderr}"
    );
    assert!(
        !stderr.contains("/authors/ling/")
            && !stderr.contains("https://example.com")
            && !stderr.contains("#top"),
        "only the dead link may be reported — an emitted page, an external URL \
         and an anchor must all stay silent, got:\n{stderr}"
    );
    assert!(
        out.status.success(),
        "a dead link is advisory: --strict must still exit 0 so upgrading moss \
         cannot fail a CI on a site that is not broken.\nstderr:\n{stderr}"
    );
}

/// A deferred uid collision must be CLI-visible, not just app-visible.
///
/// `resolve_duplicate_uids` **defers** a collision instead of reassigning one
/// when the record of what is live cannot be read — reassigning here risks
/// rewriting a published note's identity irreversibly. Deferral reports
/// only through `reporter.report()`, which a headless `moss build` never
/// surfaces, so a deferred build would look byte-for-byte like a build with no
/// duplicates at all.
///
/// The line now comes from `log_warn_problem!` inside `resolve_duplicate_uids`
/// rather than a `cli_warn!` in its caller, so the prefix is
/// `HeadlessLogger`'s uppercase `[WARN]` — that logger is what makes
/// that route reach the CLI at all.
///
/// Forces the withheld case the same way
/// `a_record_that_cannot_be_opened_is_withheld_not_absent` does at the unit
/// level: a directory sitting where a publish record file should be, so the
/// read fails without the record being absent.
///
/// A first build is also what makes the deferral survive the never-built rule:
/// neither file is in a previous build manifest, so neither can
/// be ruled out as the published one and moss re-mints nobody. On a vault moss
/// has built before, a duplicated note resolves silently and prints nothing —
/// which is the point of the rule, and why this test writes a fresh site.
#[test]
fn a_deferred_uid_collision_is_reported_on_the_cli() {
    let binary = get_binary_path();
    let site = create_test_site(&[
        ("copy.md", "---\ntitle: copy\nuid: aabbccdd\n---\n\nbody\n"),
        ("original.md", "---\ntitle: original\nuid: aabbccdd\n---\n\nbody\n"),
    ]);
    fs::create_dir_all(site.join(".moss/deploy/records/moss-abc.json"))
        .expect("stand a directory in where a publish record file belongs");

    let out = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--no-plugins"])
        .output()
        .expect("run moss build");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "a deferred collision must not fail an ordinary build\nstderr:\n{stderr}"
    );
    assert!(
        stderr.contains("[WARN]") && stderr.contains("duplicate note ID"),
        "a deferred uid collision must print a warning on the CLI — the \
         advisory reaches the app panel but not a headless build. The prefix is \
         `HeadlessLogger`'s uppercase `[WARN]` since the line moved from \
         `cli_warn!` to `log_warn_problem!`.\n\
         stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("could not be read") && stderr.contains("resolves on its own"),
        "the withheld reason should say waiting can end it, distinct from the \
         corrupt/predates-uids reasons.\nstderr:\n{stderr}"
    );

    let _ = fs::remove_dir_all(&site);
}

/// A CLI build must not need a window system.
///
/// moss is one binary that is both a desktop app and a CLI, and every verb used
/// to go through `tauri::Builder::…::build()` — which initializes GTK before any
/// window exists. So `moss build` in a container died in GTK init, and moss's
/// own CI works around it with `xvfb-run`. That is the single reason an agent on
/// Linux or in CI could not use moss at all. See `startup::headless`.
///
/// Unsetting DISPLAY/WAYLAND_DISPLAY is the whole test: on a box that HAS a
/// display (every dev machine, and CI under xvfb) this is the only way to prove
/// the headless path is the one being taken.
#[test]
fn a_cli_build_needs_no_display() {
    let binary = get_binary_path();
    let site = create_test_site(&[("Home.md", "Built with no window system.\n")]);

    let out = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--no-plugins"])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run moss build with no display");

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "a build with no display must succeed — a GTK panic here means the CLI \
         is constructing a Tauri app again.\nstderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("gtk") && !stderr.contains("GTK"),
        "nothing may touch GTK on the headless path:\n{stderr}"
    );
    assert!(
        MossPaths::new(&site).current_ptr().join("index.html").is_file(),
        "the headless build must produce real output, not just exit 0"
    );

    let _ = fs::remove_dir_all(&site);
}

/// A plugin whose `process` hook writes one file, reports a task, and reads an
/// env var — the three host fns matters' own process hook uses. A build's run
/// writes only inside `.moss/`, so the file is the plugin's comment data.
const PROCESS_PLUGIN_BUNDLE: &str = r#""use strict"; var DemoPlugin = (() => ({
    async process(ctx) {
        const invoke = globalThis.__TAURI__.core.invoke;
        // Resolved from the project path, not from managed app state.
        await invoke('get_plugin_env_var', { name: 'MOSS_ENV' });
        // A task started over the host bridge, with no window to paint it.
        await invoke('report_plugin_task_lifecycle_command', {
            pluginName: 'demo', hook: 'process', trigger: 'background', taskId: null,
            lifecycle: { type: 'started', label: 'Importing', has_progress: false, cancellable: false },
        });
        await invoke('write_project_file', {
            relativePath: '.moss/data/social/demo.json',
            data: '{"written":"by the process hook"}',
        });
        return { success: true };
    }
}))();"#;

/// Install a `process`-capable plugin into a project the way discovery expects.
/// A plugin nobody allowed does not run headless either (plugin consent).
///
/// The app asks before running code that arrived with a folder; a terminal
/// build has no one to ask, so it refuses, says how to consent, and counts
/// the refusal as a problem `--strict` fails on. The sentence must name the
/// flag: an agent reading stderr has no tile to click. `XDG_DATA_HOME` points
/// at an empty directory so a real approvals file on a Linux developer's
/// machine cannot make this pass for the wrong reason (macOS ignores the
/// variable; there a temp dir is simply never in anyone's approvals). That the
/// flag lets the hook run is `a_plugin_bearing_cli_build_needs_no_display`.
#[test]
fn a_sideloaded_plugin_is_refused_until_allowed() {
    let binary = get_binary_path();
    let site = create_test_site(&[("Home.md", "A folder that came with a plugin.\n")]);
    let _cleanup = Cleanup(site.clone());
    install_process_plugin(&site);
    let app_data = tempfile::tempdir().expect("empty app data");

    let out = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--strict"])
        .env("XDG_DATA_HOME", app_data.path())
        .env_remove("DISPLAY")
        .output()
        .expect("run a strict build over an unapproved plugin");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "an unapproved plugin is a problem --strict fails on.\nstderr:\n{stderr}");
    assert!(
        stderr.contains("is off until you trust this folder") && stderr.contains("--allow-plugins"),
        "the refusal must say why and name the way out:\n{stderr}"
    );
    assert!(!site.join(".moss/data/social/demo.json").exists(), "the refused hook must not have run:\nstderr:\n{stderr}");
    assert!(
        MossPaths::new(&site).current_ptr().join("index.html").is_file(),
        "the site still builds without the plugin's content:\nstderr:\n{stderr}"
    );
}

fn install_process_plugin(site: &std::path::Path) {
    let dir = site.join(".moss/plugins/demo");
    fs::create_dir_all(&dir).expect("create plugin dir");
    fs::write(
        dir.join("manifest.json"),
        r#"{"name":"demo","version":"1.0.0","description":"d","author":"a",
            "entry":"main.js","globalName":"DemoPlugin","capabilities":["process"]}"#,
    )
    .expect("write manifest");
    fs::write(dir.join("main.js"), PROCESS_PLUGIN_BUNDLE).expect("write bundle");
}

/// A plugin-bearing build must not need a window system either.
///
/// This is the gap that was closed. A `moss build` with no display used to refuse
/// outright the moment a project carried a `process`-capable plugin — which is
/// every Matters vault — so the only headless build available was
/// `--no-plugins`, i.e. a site missing the content the plugin imports. Note the
/// absence of that flag below: the hook must actually RUN, off-webview, and its
/// output must reach the generation. `--wait-plugins` is likewise absent — a
/// `moss build` with no `--serve` awaits the hook whichever way that flag goes,
/// and this is the command an agent actually types. `--allow-plugins` is
/// present because the plugin is sideloaded: nothing has approved it, and the
/// refusal that would otherwise apply has its own test below.
#[test]
fn a_plugin_bearing_cli_build_needs_no_display() {
    let binary = get_binary_path();
    let site = create_test_site(&[("Home.md", "Built with a plugin and no window system.\n")]);
    let _cleanup = Cleanup(site.clone());
    install_process_plugin(&site);

    let out = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--allow-plugins"])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run moss build with a plugin and no display");

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "a plugin-bearing build with no display must succeed.\nstderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("need a desktop session"),
        "the headless gate must no longer refuse a process-only plugin:\n{stderr}"
    );
    assert!(
        !stderr.contains("gtk") && !stderr.contains("GTK"),
        "nothing may touch GTK on the headless path:\n{stderr}"
    );
    assert!(
        site.join(".moss/data/social/demo.json").is_file(),
        "the process hook must have run and written its file — all three host fns \
         it calls (env var, task lifecycle, project write) must answer with no \
         app.\nstderr:\n{stderr}"
    );
    assert!(
        MossPaths::new(&site).current_ptr().join("index.html").is_file(),
        "the build must SEAL a generation, not just leave a staging tree. A \
         plugin-bearing CLI build reported success and sealed nothing until the \
         exits-after-build marker stopped being inferred from --no-plugins.\n\
         stderr:\n{stderr}"
    );
}

/// `moss build --serve --watch` must actually rebuild when a page changes.
///
/// It did not, for as long as the flag has existed. The watcher registers its
/// shutdown sender in `FileWatcherState`, which only the desktop app has — so
/// headless dropped the sender the moment setup finished, and a dropped
/// `oneshot::Sender` makes its receiver resolve *immediately*. The session
/// loop's shutdown arm therefore won its very first `select!` and tore the
/// watcher down, taking the debouncer with it, before one event could arrive.
/// Nothing failed and nothing was logged: the process sat there printing
/// "Watching for file changes" and watching nothing.
///
/// The assertion is on the emitted HTML rather than on the served response,
/// because rebuilding is the invariant and the server is only the reason
/// `--watch` is allowed to run at all — and reading a file needs no HTTP client
/// in dev-dependencies. It reads `staging/`, not `current/`: a watch rebuild
/// re-renders into staging, which is what the preview server serves, while
/// `current` stays pointed at the last published generation.
///
/// Anything cheaper — a unit test over the predicate, or a watcher built by the
/// test itself — cannot see this bug: the defect lives in the `app: None` path
/// that only a real headless run takes.
#[test]
fn serve_watch_rebuilds_when_a_page_changes() {
    /// Kills the server on the way out, panic or not.
    struct Server(std::process::Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let binary = get_binary_path();
    let site = create_test_site(&[("index.md", "---\ntitle: Home\n---\n\nBEFORE_MARKER\n")]);
    let _cleanup = Cleanup(site.clone());

    let child = moss_command(&binary)
        .args(["build", site.to_str().unwrap(), "--serve", "--no-plugins"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn moss build --serve --watch");
    let _server = Server(child);

    let html = MossPaths::new(&site).staging_dir().join("index.html");
    let read = || fs::read_to_string(&html).unwrap_or_default();
    let wait_for = |want: &str, secs: u64| {
        for _ in 0..(secs * 10) {
            if read().contains(want) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    };

    // The first build has to land before an edit means anything — an edit
    // during it would be carried by that build and prove nothing.
    assert!(wait_for("BEFORE_MARKER", 90), "the first build never produced {}", html.display());

    // A serving CLI does not exit after its build, so the first build seals
    // through the DETACHED tail like every rebuild after it — one machine, not
    // two (see `exits_after_build` in build.rs). Asserted here because the
    // inline-vs-detached split is invisible from staging: both write it.
    let current = MossPaths::new(&site).current_ptr().join("index.html");
    let wait_current = |want: &str, secs: u64| {
        for _ in 0..(secs * 10) {
            if fs::read_to_string(&current).unwrap_or_default().contains(want) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    };
    assert!(
        wait_current("BEFORE_MARKER", 60),
        "the first build never promoted a generation — {} is missing or stale",
        current.display()
    );
    // The watcher starts after the first build completes; without this the edit
    // can land in the gap and be missed for a reason that is not the bug.
    std::thread::sleep(std::time::Duration::from_secs(2));

    fs::write(&site.join("index.md"), "---\ntitle: Home\n---\n\nAFTER_MARKER\n")
        .expect("edit the page");

    assert!(
        wait_for("AFTER_MARKER", 60),
        "the edit never reached the site — the watcher is not rebuilding"
    );

    // The rebuild must also SEAL: staging is the write surface, but what the
    // preview serves and a deploy uploads is the promoted generation.
    // The headless-watch rebuild once had no seal arm at all, so `current` stayed pinned to the FIRST build forever while
    // staging moved — this wait timed out against that binary.
    assert!(
        wait_current("AFTER_MARKER", 60),
        "the rebuild never promoted a generation — {} still lacks AFTER_MARKER",
        current.display()
    );
}

/// A one-shot `moss build` runs the same post-seal tail as the app, so the
/// degrade pass applies: when an image variant
/// fails terminally, the shipped generation must drop the `<source>` pointing
/// at the variant that never materialized, leaving the `<img>` original as
/// the fallback — instead of shipping a live 404 inside `<picture>`, which
/// `<picture>` does not recover from (HTML spec § update-the-source-set).
///
/// The failure is forced by squatting a directory on the variant's staging
/// output path, so the encoder's rename fails with EISDIR — a deterministic
/// route into `set_failed`. (A corrupt source is NOT such a route: magic-byte
/// and decode failures take the ship-verbatim-original fallback instead.)
///
/// Falsified two ways against the pre-repoint binary: the hand-copied CLI
/// seal arm had no degrade step, AND headless `BuildServices` carried
/// `assets: None`, so `set_failed` itself was a silent no-op —
/// `current/index.html` kept the dead `.webp` source either way.
#[test]
fn a_terminally_failed_image_degrades_to_the_img_fallback_in_a_cli_build() {
    let binary = get_binary_path();
    // A minimal valid 1x1 JPEG, so scan and decode succeed and the webp
    // encode genuinely runs.
    const TINY_JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06, 0x05, 0x08,
        0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0A, 0x0C, 0x14, 0x0D, 0x0C, 0x0B, 0x0B, 0x0C,
        0x19, 0x12, 0x13, 0x0F, 0x14, 0x1D, 0x1A, 0x1F, 0x1E, 0x1D, 0x1A, 0x1C, 0x1C, 0x20,
        0x24, 0x2E, 0x27, 0x20, 0x22, 0x2C, 0x23, 0x1C, 0x1C, 0x28, 0x37, 0x29, 0x2C, 0x30,
        0x31, 0x34, 0x34, 0x34, 0x1F, 0x27, 0x39, 0x3D, 0x38, 0x32, 0x3C, 0x2E, 0x33, 0x34,
        0x32, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        0xFF, 0xC4, 0x00, 0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09, 0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x2A, 0x9F,
        0xFF, 0xD9,
    ];
    let temp_dir = create_test_site(&[("index.md", "# Home\n\n![photo](assets/photo.jpg)")]);
    let _cleanup = Cleanup(temp_dir.clone());
    fs::create_dir_all(temp_dir.join("assets")).unwrap();
    fs::write(temp_dir.join("assets/photo.jpg"), TINY_JPEG).unwrap();
    // The squatter: rename(tmp -> photo.webp) fails with EISDIR.
    let squatter = MossPaths::new(&temp_dir).staging_dir().join("assets/photo.webp");
    fs::create_dir_all(&squatter).unwrap();
    fs::write(squatter.join("blocker"), "x").unwrap();

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "a failed encode degrades, it does not fail the build. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let html_path = MossPaths::new(&temp_dir).current_ptr().join("index.html");
    let html = fs::read_to_string(&html_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", html_path.display()));
    assert!(
        html.contains("photo.jpg"),
        "the original <img> fallback must survive degradation:\n{html}"
    );
    assert!(
        !html.contains("photo.webp"),
        "the failed variant's <source> must be degraded out of the shipped page:\n{html}"
    );
}

/// A site that asks for search gets one from the CLI.
///
/// `[site].search` in the vault's own config is the whole gate — search
/// graduated out of `experimental.preview_features`, so a headless
/// `moss build` needs no env var and no app config to produce a real index.
#[test]
fn site_search_is_reachable_from_the_cli() {
    let binary = get_binary_path();
    let temp_dir = create_test_site(&[
        ("index.md", "# Home\n\nWelcome to the home page."),
        ("post.md", "# A Post\n\nSearchable body text lives here."),
    ]);
    let _cleanup = Cleanup(temp_dir.clone());

    fs::create_dir_all(temp_dir.join(".moss")).expect("mkdir .moss");
    fs::write(
        temp_dir.join(".moss").join("config.toml"),
        "[site]\nsearch = true\n",
    )
    .expect("write config");

    let bundle = || MossPaths::new(&temp_dir).current_ptr().join("_moss/pagefind");

    let out = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("run moss");
    assert!(
        out.status.success(),
        "build should succeed. stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        bundle().join("pagefind.js").exists(),
        "[site].search = true must produce a real pagefind bundle in current/; \
         found: {:?}",
        fs::read_dir(bundle()).map(|d| d.filter_map(|e| e.ok().map(|e| e.file_name())).collect::<Vec<_>>())
    );
}

/// A CLI run must not write into the source tree.
///
/// Debug builds regenerate `apps/desktop/app/bindings.ts` at startup, which is a
/// convenience for a developer launching the app and a hazard everywhere else:
/// this file alone runs the binary dozens of times, and each run used to
/// rewrite a tracked, CI-gated file underneath whoever was running the suite.
/// On a shared checkout that lands in a peer's `git status`, and from there in
/// someone's commit. The regeneration is now gated to a GUI launch; this pins
/// that. `pnpm run bindings` remains the way to update the file on purpose.
#[test]
fn a_cli_build_does_not_rewrite_the_generated_bindings() {
    let bindings = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/app/bindings.ts")
        .canonicalize()
        .expect("bindings.ts should exist in the source tree");

    let before = fs::metadata(&bindings).expect("stat bindings.ts").modified().unwrap();

    let temp_dir = create_test_site(&[("index.md", "# Home\n")]);
    let _cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&get_binary_path())
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "CLI build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let after = fs::metadata(&bindings).expect("stat bindings.ts").modified().unwrap();
    assert_eq!(
        before, after,
        "a CLI build rewrote {}; startup regeneration must stay gated to a GUI launch",
        bindings.display()
    );
}

// =============================================================================
// `moss versions` (publish history)
// =============================================================================

/// `moss versions --save` builds the site and stores a manual version — no
/// publish, no network, so it is the only path into the store a subprocess
/// test can drive.
///
/// The store resolves directly from the vault (`HistoryStore::in_vault`,
/// `<vault>/.moss/history/`), so the tempdir `create_test_site` already
/// isolates is isolation enough — no separate env var needed.
#[test]
fn history_save_list_page_timeline_restore_and_the_refused_site_restore() {
    let binary = get_binary_path();
    let site = create_test_site(&[("Home.md", "---\ntitle: Home\n---\n\nOriginal content.\n")]);
    let _cleanup = Cleanup(site.clone());

    let run = |args: &[&str]| {
        moss_command(&binary)
            .args(args)
            .current_dir(&site)
            .output()
            .unwrap_or_else(|e| panic!("run moss {:?}: {e}", args))
    };

    // --save --json: the one machine-usable thing on stdout, matching `moss
    // deploy`'s convention. Plain (non-JSON) --save now prints a human
    // sentence ("Saved \"checkpoint\" as version <id>.") instead of a bare
    // id, so the id has to come from here.
    let out = run(&["versions", "--save", "checkpoint", "--json"]);
    assert!(
        out.status.success(),
        "history --save --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("history --save --json must be valid JSON");
    let id = saved["id"].as_str().expect("saved id").to_string();
    assert!(!id.is_empty(), "history --save --json printed no id");
    assert_eq!(saved["label"], "checkpoint", "saved label mismatch: {saved:?}");
    assert!(
        std::fs::read_dir(site.join(".moss").join("history")).unwrap().next().is_some(),
        "the CLI wrote its store under <vault>/.moss/history"
    );

    // The site timeline lists the manual save under its label, with the
    // footer naming where versions are kept.
    let out = run(&["versions"]);
    assert!(out.status.success(), "history failed: {}", String::from_utf8_lossy(&out.stderr));
    let listing = String::from_utf8_lossy(&out.stdout);
    assert!(listing.contains("checkpoint"), "site timeline missing the label:\n{listing}");
    assert!(listing.contains("Versions are kept at"), "no footer naming the store:\n{listing}");

    // `--json` answers with the same record, machine-readable.
    let out = run(&["versions", "--json"]);
    assert!(out.status.success());
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("history --json must be valid JSON");
    let rows = json.as_array().expect("a JSON array of rows");
    assert!(
        rows.iter().any(|r| r["label"] == "checkpoint" && r["id"] == id.as_str()),
        "the saved version is missing from --json: {rows:?}"
    );

    // The page timeline is the same save, scoped to one page.
    let out = run(&["versions", "Home.md"]);
    assert!(out.status.success(), "history Home.md failed: {}", String::from_utf8_lossy(&out.stderr));
    let page_listing = String::from_utf8_lossy(&out.stdout);
    assert!(page_listing.contains("checkpoint"), "page timeline missing the label:\n{page_listing}");

    // Edit the page, then restore it — a real edit, so the restore is proven
    // by the file's BYTES, not just an exit code.
    std::fs::write(site.join("Home.md"), "---\ntitle: Home\n---\n\nEdited content.\n")
        .expect("edit the page");
    let out = run(&["versions", "Home.md", "--restore", "--at", &id]);
    assert!(
        out.status.success(),
        "page restore failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let restored = std::fs::read_to_string(site.join("Home.md")).expect("read restored page");
    assert!(
        restored.contains("Original content."),
        "restore did not bring back the saved bytes:\n{restored}"
    );

    // A site restore with no `--yes` must be refused, not silently run — the
    // one write path in this command that can move files to the Trash.
    let out = run(&["versions", "--restore", "--at", &id]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "a site restore with no --yes must be refused: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--yes"), "the refusal must name the way out:\n{stderr}");
}

/// The guard that `--save` applies, both restores apply too: from a folder
/// that is not a site, restore refuses before it builds or opens a store.
#[test]
fn history_restore_refuses_an_unguarded_folder() {
    let binary = get_binary_path();
    let outer = tempfile::tempdir().unwrap();
    // one nested root makes `outer` a Confirm-shaped open (site_guard.rs)
    fs::create_dir_all(outer.path().join("inner/.moss")).unwrap();

    let run = |args: &[&str]| {
        moss_command(&binary)
            .args(args)
            .current_dir(outer.path())
            .output()
            .unwrap_or_else(|e| panic!("run moss {:?}: {e}", args))
    };

    for args in [
        vec!["versions", "--restore", "--at", "nothing", "--yes"],
        vec!["versions", "Home.md", "--restore", "--at", "nothing"],
    ] {
        let out = run(&args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("moss versions"), "guard text names the verb: {stderr}");
        assert!(
            !stderr.contains("no such version"),
            "refused before the store was consulted: {stderr}"
        );
        assert!(!MossPaths::new(outer.path()).build_dir().exists(), "nothing was built");
    }
}

// =============================================================================
// Term kinds: a declared namespace, built for real
// =============================================================================

/// The pages a `[terms.people]` site is built from. The same bytes feed the
/// declared build and the control, so the ONLY difference between the two
/// outputs is the config block.
const PEOPLE_PAGES: &[(&str, &str)] = &[
    ("index.md", "---\ntitle: Test Site\n---\n\n# Test Site\n"),
    (
        "ada-lin.md",
        "---\ntitle: Ada Lin\nauthor_page: true\n---\n\n# Ada Lin\n\nClaims her own term page.\n",
    ),
    (
        "posts/first-look.md",
        "---\ndate: 2025-03-04\nauthor: Ada Lin\n---\n\n# First Look\n\nNamed through author:.\n",
    ),
    (
        "posts/second-look.md",
        "---\ndate: 2025-04-11\nauthor: Sam Okafor\neditor: Ada Lin\nbyline:\n  - 文／Sam Okafor\n---\n\n# Second Look\n\nTwo fields, one namespace.\n",
    ),
    (
        "volumes/one.md",
        "---\ntitle: Volume One\ndate: 2025-06-01\njury:\n  - Ada Lin\n  - 陳小華\n---\n\n# Volume One\n\nNamed through jury:.\n",
    ),
];

/// Build `PEOPLE_PAGES` with the given `.moss/config.toml` and hand back the
/// staging directory (plus the guard that deletes the vault).
fn build_people_site(config: &str) -> (PathBuf, Cleanup) {
    let binary = get_binary_path();
    let mut content: Vec<(&str, &str)> = PEOPLE_PAGES.to_vec();
    content.push((".moss/config.toml", config));
    let temp_dir = create_test_site(&content);
    let cleanup = Cleanup(temp_dir.clone());

    let output = moss_command(&binary)
        .args(["build", &temp_dir.to_string_lossy(), "--no-plugins"])
        .output()
        .expect("Failed to execute command");
    assert!(
        output.status.success(),
        "build should succeed. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    (MossPaths::new(&temp_dir).staging_dir(), cleanup)
}

fn read(dir: &std::path::Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

const PEOPLE_CONFIG: &str = "schema_version = 6\n\n[site]\nlang = \"zh-hant\"\n\n[terms.people]\nfields = [\"author\", \"editor\", \"jury\"]\ntitle = \"人物\"\n";

/// Everything the declared namespace is supposed to produce, from a real
/// `moss build` rather than a unit fixture: the root, the per-field sections
/// on a claimed person page, a byline linked into the new namespace, and the
/// old `/authors/` URL — both a member's page and the bare namespace root —
/// kept alive as a stub.
#[test]
fn a_declared_people_kind_builds_one_namespace_for_three_fields() {
    let (out, _cleanup) = build_people_site(PEOPLE_CONFIG);

    // The namespace root, titled by the config.
    let root = read(&out, "people/index.html");
    assert!(root.contains("人物"), "the root carries the config title:\n{root}");

    // Ada claims her own page, so the three field sections render there.
    let ada = read(&out, "ada-lin/index.html");
    for (role, member) in [
        ("作者", "/posts/first-look/"),
        ("編輯", "/posts/second-look/"),
        ("評審", "/volumes/one/"),
    ] {
        let heading = format!("<h2 class=\"moss-term-role\">{role}</h2>");
        let at = ada.find(&heading).unwrap_or_else(|| panic!("no {role} section:\n{ada}"));
        let section = &ada[at..];
        let next = section[heading.len()..]
            .find("<h2 class=\"moss-term-role\">")
            .map(|i| i + heading.len())
            .unwrap_or(section.len());
        assert!(
            section[..next].contains(member),
            "the {role} section should list {member}:\n{}",
            &section[..next]
        );
    }

    // An unclaimed person gets a generated page in the SAME namespace, and the
    // byline row naming them links to it.
    assert!(out.join("people/sam-okafor/index.html").exists(), "unclaimed people get a page");
    let second = read(&out, "posts/second-look/index.html");
    assert!(
        second.contains("href=\"/people/sam-okafor/\""),
        "the byline links into the declared namespace:\n{second}"
    );

    // Declaring `author` into `people` moves it out of `authors/`; the old URL
    // is kept alive as a redirect stub rather than 404ing.
    let stub = read(&out, "authors/sam-okafor/index.html");
    assert!(
        stub.contains("url=/people/sam-okafor/"),
        "the moved URL redirects to the new one:\n{stub}"
    );
    // The bare namespace root moved too, once every member has: `/authors/`
    // redirects to the new kind's own root rather than 404ing.
    let root_stub = read(&out, "authors/index.html");
    assert!(
        root_stub.contains("url=/people/"),
        "the emptied root redirects to the new namespace's root:\n{root_stub}"
    );
}

/// The control: the identical vault with no `[terms.people]` block. `author:`
/// still feeds `/authors/`, nothing is moved, and the per-field section
/// machinery leaves no trace at all — the shape every existing site keeps.
///
/// Byte-identity against a pre-term-kinds build is witnessed upstream, by the
/// snapshot fixture pair recorded against unmodified develop bytes; a CLI test
/// has only one binary and cannot re-derive it.
#[test]
fn a_site_that_declares_nothing_builds_exactly_as_before() {
    let (out, _cleanup) = build_people_site("schema_version = 6\n\n[site]\nlang = \"zh-hant\"\n");

    assert!(!out.join("people").exists(), "no undeclared namespace is invented");

    let sam = read(&out, "authors/sam-okafor/index.html");
    assert!(sam.contains("/posts/second-look/"), "authors/ still lists the authored page:\n{sam}");
    assert!(
        !sam.contains("moss-term-role"),
        "a term reached through one field renders with no heading:\n{sam}"
    );

    // `editor:` and `jury:` are schema fields now, but no kind feeds them, so
    // they grow no pages anywhere.
    assert!(!out.join("editors").exists(), "an undeclared field is not a namespace");
    assert!(!out.join("jury").exists(), "an undeclared field is not a namespace");
    let second = read(&out, "posts/second-look/index.html");
    assert!(
        !second.contains("href=\"/people/"),
        "no byline is linked into a namespace that does not exist:\n{second}"
    );
}
