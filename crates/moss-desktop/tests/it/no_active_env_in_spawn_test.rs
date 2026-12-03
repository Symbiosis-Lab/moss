//! Regression guard: `active_environment()` must never appear inside a spawned closure or
//! `async move` block.
//!
//! ## Why this rule exists
//!
//! `active_environment()` reads the live `AppState` to find the *currently-open* folder's
//! environment (staging / local / production). Inside a spawned task that may outlive the
//! originating command, the "active" folder may have changed — the user could switch to a
//! different project while a background task is still running. Any seta-client call inside
//! that task would then hit the *wrong* backend.
//!
//! The correct pattern is to resolve the environment **before** spawning, from the
//! `folder_path` that was captured at call-site:
//!
//! ```rust,ignore
//! let env = crate::domain::config::resolve_environment(&folder_path);
//! let client = MossSetaClient::for_environment(&identity, &env);
//! tokio::spawn(async move {
//!     client.some_call().await;   // OK: env was resolved from captured folder_path
//! });
//! ```
//!
//! ## How this test works
//!
//! The test performs a brace-depth scan over every `src/**/*.rs` file.  A
//! "spawn frame" is opened when a line contains a spawn keyword followed by (or
//! combined with) `async move {`.  While inside a spawn frame, any occurrence
//! of `active_environment()` is a violation.
//!
//! The scanner is a heuristic (not a full Rust parser), but it correctly handles
//! the existing code including:
//!   - `tauri::async_runtime::spawn(async move { … })`
//!   - `tokio::spawn(async move { … })`
//!   - `join_set.spawn(async move { … })`
//!   - Standalone `async move { … }` blocks that are the argument to a spawn on
//!     the SAME line.
//!   - Nested braces inside spawn blocks.
//!
//! Files that contain `active_environment()` OUTSIDE spawn blocks (Tauri commands,
//! foreground async fns) pass cleanly — the scanner only flags occurrences that
//! are lexically inside a spawn/async-move brace span.

use std::fs;
use std::path::PathBuf;

/// Spawn-introducing patterns. A line must contain one of these AND also open a
/// brace on the same (or next) continuation to start a spawn frame.
const SPAWN_PATTERNS: &[&str] = &[
    "tauri::async_runtime::spawn(",
    "tokio::spawn(",
    "tokio::task::spawn(",
    "join_set.spawn(",
    ".spawn(async move",
    "spawn(async move",
];

/// A spawn frame is opened when a line contains BOTH a spawn pattern AND
/// `async move {`.  We track when that combination opens a new brace block.
fn line_opens_spawn_frame(line: &str) -> bool {
    let has_spawn = SPAWN_PATTERNS.iter().any(|p| line.contains(p));
    let has_async_move_open = line.contains("async move {") || line.contains("async move{");
    has_spawn && has_async_move_open
}

/// Count the net change in brace depth for a line, ignoring braces inside
/// string literals and line comments.
fn net_brace_delta(line: &str) -> i32 {
    let mut delta: i32 = 0;
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    let mut escape_next = false;

    while let Some(c) = chars.next() {
        if escape_next {
            escape_next = false;
            continue;
        }
        if in_string {
            if c == '\\' {
                escape_next = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '/' => {
                if chars.peek() == Some(&'/') {
                    // Line comment — stop counting for this line.
                    break;
                }
            }
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

/// Scan `source` (as if it were the contents of a `.rs` file) and return a list
/// of (line_number, line_text) pairs where `active_environment()` appears inside
/// a spawn/async-move block.
fn scan_for_violations(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut spawn_frame_stack: Vec<i32> = Vec::new();
    let mut brace_depth: i32 = 0;
    let mut violations = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        let line_num = idx + 1;

        let opens_frame = line_opens_spawn_frame(line);
        let delta = net_brace_delta(line);

        if opens_frame && line.contains('{') {
            spawn_frame_stack.push(brace_depth + delta - 1);
        }

        let trimmed = line.trim_start();
        let in_spawn = !spawn_frame_stack.is_empty();
        let is_comment = trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("*");

        if in_spawn && !is_comment && line.contains("active_environment()") {
            violations.push((line_num, line.trim().to_string()));
        }

        brace_depth += delta;

        while spawn_frame_stack
            .last()
            .map_or(false, |&frame_depth| brace_depth <= frame_depth)
        {
            spawn_frame_stack.pop();
        }
    }

    violations
}

/// Walk every `.rs` file under `dir`, calling `cb` for each.
fn walk_rust_files(dir: &PathBuf, cb: &mut impl FnMut(&PathBuf)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            walk_rust_files(&path, cb);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            cb(&path);
        }
    }
}

// ---------------------------------------------------------------------------
// Test 1: The codebase must contain no violations (no false positives).
// ---------------------------------------------------------------------------

#[test]
fn active_environment_not_in_spawn_block() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_root = crate_root.join("src");

    let mut violations: Vec<(PathBuf, usize, String)> = Vec::new();

    walk_rust_files(&src_root, &mut |path| {
        // Skip this test file itself.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .map_or(false, |n| n == "no_active_env_in_spawn_test.rs")
        {
            return;
        }

        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return,
        };

        for (line_num, line_text) in scan_for_violations(&content) {
            violations.push((path.to_path_buf(), line_num, line_text));
        }
    });

    if !violations.is_empty() {
        let mut msg = String::from(
            "Found `active_environment()` call(s) inside a spawned task or `async move` block.\n\n\
             `active_environment()` reads the LIVE active folder. Inside a background task that\n\
             may outlive the originating command, the user could switch folders, redirecting\n\
             the task's seta-client to the wrong backend.\n\n\
             Fix: capture the environment BEFORE spawning, from the `folder_path` the caller\n\
             holds:\n\n  \
             let env = crate::domain::config::resolve_environment(&folder_path);\n  \
             let client = MossSetaClient::for_environment(&identity, &env);\n  \
             tokio::spawn(async move { client.some_call().await; });\n\n\
             Violations found:\n",
        );
        for (path, line, text) in &violations {
            msg.push_str(&format!(
                "  {}:{}\n    {}\n",
                path.display(),
                line,
                text
            ));
        }
        panic!("{}", msg);
    }
}

// ---------------------------------------------------------------------------
// Test 2: The scanner DOES detect a real violation when one is present.
//
// This test directly exercises `scan_for_violations` against synthetic source
// strings — no library recompilation needed.  It verifies both detection and
// the absence of false positives on patterns that must NOT trigger.
// ---------------------------------------------------------------------------

#[test]
fn scanner_detects_violation_and_has_no_false_positives() {
    // ---- patterns that MUST be flagged ----

    let violation_tauri_spawn = r#"
async fn run(app: AppHandle, state: State) {
    let env = state.active_environment(); // OK: foreground call
    tauri::async_runtime::spawn(async move {
        let bad_env = state2.active_environment(); // VIOLATION
        do_work(bad_env).await;
    });
}
"#;
    let hits = scan_for_violations(violation_tauri_spawn);
    assert_eq!(
        hits.len(),
        1,
        "Expected 1 violation for tauri::async_runtime::spawn, got: {:?}",
        hits
    );
    assert!(
        hits[0].1.contains("active_environment()"),
        "Violation text mismatch: {:?}",
        hits[0]
    );

    let violation_tokio_spawn = r#"
fn schedule(state: State) {
    tokio::spawn(async move {
        let env = state.active_environment(); // VIOLATION
    });
}
"#;
    let hits = scan_for_violations(violation_tokio_spawn);
    assert_eq!(
        hits.len(),
        1,
        "Expected 1 violation for tokio::spawn, got: {:?}",
        hits
    );

    let violation_join_set = r#"
async fn upload_all(state: State) {
    let mut join_set = tokio::task::JoinSet::new();
    join_set.spawn(async move {
        let env = state.active_environment(); // VIOLATION inside join_set.spawn
    });
}
"#;
    let hits = scan_for_violations(violation_join_set);
    assert_eq!(
        hits.len(),
        1,
        "Expected 1 violation for join_set.spawn, got: {:?}",
        hits
    );

    // ---- patterns that must NOT be flagged (false-positive guard) ----

    // Foreground call in a plain async fn — never inside spawn.
    let ok_foreground = r#"
#[tauri::command]
async fn my_command(state: State) {
    let env = state.active_environment(); // fine: foreground Tauri command
    let client = MossSetaClient::for_environment(&identity, &env);
    client.call().await;
}
"#;
    let hits = scan_for_violations(ok_foreground);
    assert!(
        hits.is_empty(),
        "False positive on foreground command: {:?}",
        hits
    );

    // Spawn that does NOT contain active_environment — should not fire.
    let ok_spawn_no_active_env = r#"
async fn orchestrate(app: AppHandle, folder: String) {
    tauri::async_runtime::spawn(async move {
        do_background_work(&app, &folder).await;
    });
}
"#;
    let hits = scan_for_violations(ok_spawn_no_active_env);
    assert!(
        hits.is_empty(),
        "False positive on spawn without active_environment: {:?}",
        hits
    );

    // active_environment() referenced in a COMMENT inside a spawn — must NOT fire.
    let ok_comment_in_spawn = r#"
async fn run(app: AppHandle) {
    tokio::spawn(async move {
        // note: do not call active_environment() here
        do_work().await;
    });
}
"#;
    let hits = scan_for_violations(ok_comment_in_spawn);
    assert!(
        hits.is_empty(),
        "False positive on comment-only reference inside spawn: {:?}",
        hits
    );

    // active_environment() BEFORE the spawn, then spawn with no call — must NOT fire.
    let ok_capture_before_spawn = r#"
async fn run(state: State) {
    let env = state.active_environment(); // captured before spawn — correct pattern
    let client = MossSetaClient::for_environment(&identity, &env);
    tokio::spawn(async move {
        client.call().await;
    });
}
"#;
    let hits = scan_for_violations(ok_capture_before_spawn);
    assert!(
        hits.is_empty(),
        "False positive on correct capture-before-spawn pattern: {:?}",
        hits
    );

    // File with both active_environment() and spawn() but active_environment is
    // NOT inside the spawn — mirrors commands.rs / deploy.rs / identity/commands.rs.
    let ok_mixed_file = r#"
#[tauri::command]
async fn cmd_a(state: State) {
    let env = state.active_environment();
    let client = Client::for_environment(&id, &env);
    client.do_a().await;
}

#[tauri::command]
async fn cmd_b(state: State) {
    let env = state.active_environment();
    let app2 = app.clone();
    let folder2 = folder.clone();
    tauri::async_runtime::spawn(async move {
        ensure_domain_fully_ready(&app2, &folder2).await;
    });
}

#[tauri::command]
async fn cmd_c(state: State) {
    let env = state.active_environment();
    client.do_c().await;
}
"#;
    let hits = scan_for_violations(ok_mixed_file);
    assert!(
        hits.is_empty(),
        "False positive on mixed file (active_environment outside spawn): {:?}",
        hits
    );
}
