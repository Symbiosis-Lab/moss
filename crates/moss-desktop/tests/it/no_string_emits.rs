//! Regression guard: no new string-literal `app.emit("channel-name", ...)` calls
//! may appear outside the allowlist below.
//!
//! Background: moss migrated ad-hoc string-literal events to a typed `MossEvent`
//! bus earlier. Channels that legitimately remain on legacy strings are listed
//! in the routing table comment at the top of `crates/moss-desktop/src/events.rs`.
//!
//! # How the scan works
//!
//! Walk every `.rs` file under `crates/moss-desktop/src/`, concatenate each file's content
//! with line comments stripped (to avoid matching `// .emit("…")` examples), then
//! run the regex `\.emit\(\s*"([a-z][a-z0-9_-]*)"` over the full text. Allowing
//! `\s*` between `.emit(` and the channel literal catches production-typical
//! multi-line formatting where the channel name sits on its own indented line.
//! Any captured channel name that is not in ALLOWLIST is a failure.
//!
//! # Adding a new legacy channel
//!
//! Before adding a name to ALLOWLIST, make sure the channel is intentionally
//! off-bus per `typed-event-bus.md` §"Channels NOT on this bus". If it's a new
//! app-state announcement that the frontend subscribes to, it belongs on the
//! typed bus instead — add a `MossEvent` variant in `crates/moss-desktop/src/events.rs`.

use regex::Regex;
use std::path::PathBuf;

/// Channels that are intentionally NOT on the typed MossEvent bus.
///
/// Before adding anything here, read the comment block at the top of `events.rs`.
const ALLOWLIST: &[&str] = &[
    // The typed bus channel itself.
    "moss-event",
    // Rust→Rust cross-thread coordination signal. No JS subscriber.
    "initial-build-complete",
    // Has JS-side producers (`emit('refresh-preview', ())`). Cannot be Rust-only.
    "refresh-preview",
    // Domain-specific streams (one producer + one consumer; off-bus by design).
    "domain-dns-progress",
    "navigate-to-target",
    "build-config-changed",
    "config-ready",
    "download-progress",
    "icloud-sync",
    "deploy-progress",
    "scan-progress",
    "scan-complete",
    // email/commands.rs `rejected_emitter` / `partial_emitter` stream
    // per-row rejections and per-batch partials during email sends.
    // One producer per send op, one consumer (the email send-progress UI).
    "email_op_rejected",
    "email_op_partial",
    // plugins/runtime/download.rs streams stderr from the bundled binary
    // download subprocess; off-bus by design (one producer + one consumer).
    "binary-stderr",
    // JS-side producer: plugin hooks emit progress via
    // `__TAURI__.event.emit("plugin-message", ...)` from the runtime
    // webview / QuickJS shim; Rust only routes it (HookSignalSink). The
    // only occurrences in Rust source are JS plugin-bundle fixture strings
    // inside engine tests (plugin_engine.rs, engine/acceptance.rs) — there
    // is no Rust `app.emit("plugin-message")` call site.
    "plugin-message",
    // Emitted from URL_OBSERVER_SCRIPT injected into the browser-panel webview.
    // JS producer. The scanner matches
    // the literal inside the raw string const; no Rust app.emit call site exists.
    // Consumed by the matters plugin directly via listen('browser-url-changed').
    "browser-url-changed",
];

/// Returns the `crates/moss-desktop/src/` directory regardless of where `cargo test` is invoked.
fn src_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Find the start index of a `//` comment on the line, ignoring `//` inside string literals.
/// Returns None if no comment is present.
fn find_line_comment_start(line: &str) -> Option<usize> {
    let mut chars = line.char_indices().peekable();
    let mut in_string = false;
    let mut prev_was_backslash = false;
    while let Some((i, c)) = chars.next() {
        if in_string {
            if c == '\\' && !prev_was_backslash {
                prev_was_backslash = true;
                continue;
            }
            if c == '"' && !prev_was_backslash {
                in_string = false;
            }
            prev_was_backslash = false;
        } else {
            if c == '"' {
                in_string = true;
                prev_was_backslash = false;
            } else if c == '/' && line[i..].starts_with("//") {
                return Some(i);
            }
        }
    }
    None
}

#[test]
fn no_new_string_literal_emits() {
    // Pattern: `.emit(` then optional whitespace/newlines, then a lowercase kebab/snake
    // channel name in double quotes. Allows multi-line formatting (channel on own line).
    // Does NOT match BuildContext::emit("style.css".to_string(), …) because '.' is
    // not in the char class, making the closing '"' unreachable.
    let pattern = Regex::new(r#"\.emit\(\s*"([a-z][a-z0-9_-]*)""#).unwrap();
    let mut violations: Vec<String> = Vec::new();

    // moss-build scans itself: crates/moss-build/tests/it/no_string_emits.rs.
    for entry in walkdir::WalkDir::new(src_dir())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("rs"))
    {
        let path = entry.path();
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        // Strip line comments to avoid matching `// .emit("…")` documentation examples.
        let stripped: String = content
            .lines()
            .map(|line| {
                if let Some(idx) = find_line_comment_start(line) {
                    &line[..idx]
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        for cap in pattern.captures_iter(&stripped) {
            let channel = &cap[1];
            if !ALLOWLIST.contains(&channel) {
                let line_no = stripped[..cap.get(0).unwrap().start()]
                    .chars()
                    .filter(|&c| c == '\n')
                    .count()
                    + 1;
                violations.push(format!(
                    "{}:{}: .emit(\"{}\", ...) — not in allowlist",
                    path.display(),
                    line_no,
                    channel
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "New string-literal app.emit() call(s) detected outside the allowlist.\n\
         Use emit_moss_event(handle, MossEvent::Variant(...)) instead, or add\n\
         the channel to ALLOWLIST with a justification comment.\n\n\
         Violations:\n{}",
        violations.join("\n")
    );
}
