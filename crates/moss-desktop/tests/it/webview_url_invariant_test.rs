//! Sync test: no production code may call `.url()` on a Tauri webview.
//!
//! ## Why this exists
//!
//! wry 0.54's `wkwebview::url_from_webview` does `webview.URL().unwrap()`. On
//! macOS a `WKWebView`'s `URL` is **nil** until its first navigation commits —
//! and also transiently while it is being torn down. So calling Tauri's
//! `Webview::url()` on a panel that was just created (a fresh prewarm), or that
//! is mid-`navigate()`, unwraps that nil and **panics on the event-loop thread,
//! crashing the whole app**. `.ok()` cannot save it: the panic unwinds from
//! *inside* `url()`, on a different thread than the caller.
//!
//! Two real cases: the ephemeral **browser-panel** closed mid-teardown before
//! its first navigation committed (`plugins/runtime/browser.rs::destroy_browser_panel`
//! now tracks the page id at open/navigate), and the persistent **action-panel**
//! on a *folder switch*, where a freshly prewarmed editor panel is still loading
//! (the panel is now classified from `DividerState.panel_is_composer` + webview
//! existence).
//!
//! The rule this test locks in: **never call `.url()` on a Tauri webview.**
//! Track whatever you need to know about the surface at open/navigate time and
//! read that instead.
//!
//! ## What this scans
//!
//! Every `.url()` call site in `src/` and `tests/` whose receiver is not a
//! known-safe HTTP/event object (`server` — mockito; `response`/`resp` —
//! reqwest/ureq; `payload` — a `PageLoadPayload`, which carries its own URL and
//! does NOT touch `WKWebView.URL`). Any other receiver is treated as a webview
//! and must either be removed or carry an `// allow:webview-url <reason>`
//! marker (same-line or immediately-preceding line) explaining why the receiver
//! is provably not a Tauri webview.
//!
//! ## What this does NOT catch
//!
//! - `.url()` reached through a rename/rebinding to one of the safe receiver
//!   names. Low probability; the safe list is small and HTTP-specific.
//! - Tauri's own *internal* `webview.url()` (e.g. `resolve_command_scope`).
//!   moss defines no command scopes, so that path is dormant; if scopes are
//!   ever added, the real fix is upstream in wry (guard the nil unwrap).

use std::fs;
use std::path::PathBuf;

/// Roots to scan. Tests live alongside source, so this covers test scaffolds too.
const SOURCE_ROOTS: &[&str] = &["src", "tests"];

/// Receiver identifiers whose `.url()` is provably NOT a Tauri webview call:
/// - `server` — `mockito::Server` (HTTP test double)
/// - `response`, `resp` — `reqwest`/`ureq` HTTP responses
/// - `payload` — a Tauri `PageLoadPayload`; `.url()` returns the event's own
///   URL and never reads `WKWebView.URL`.
const SAFE_RECEIVERS: &[&str] = &["server", "response", "resp", "payload"];

const ALLOW_MARKER: &str = "allow:webview-url";

/// Extract the receiver identifier immediately preceding each `.url()` on a
/// line. Returns one entry per `.url()` occurrence. `None` receiver means the
/// call was not preceded by a plain identifier (e.g. `)?.url()`), which we
/// treat as unsafe (must be marked) to stay conservative.
fn url_call_receivers(line: &str) -> Vec<Option<String>> {
    let bytes = line.as_bytes();
    let needle = b".url()";
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            // Walk backwards over an identifier immediately before the dot.
            let j = i; // index of '.'
            let mut start = j;
            while start > 0 {
                let c = bytes[start - 1];
                if c.is_ascii_alphanumeric() || c == b'_' {
                    start -= 1;
                } else {
                    break;
                }
            }
            let receiver = if start < j {
                Some(line[start..j].to_string())
            } else {
                None
            };
            out.push(receiver);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

fn is_comment_line(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") || t.starts_with('*')
}

fn has_allow_marker(this_line: &str, prev_line: Option<&str>) -> bool {
    this_line.contains(ALLOW_MARKER) || prev_line.map_or(false, |p| p.contains(ALLOW_MARKER))
}

#[test]
fn no_webview_url_calls_in_production() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut violations: Vec<(PathBuf, usize, String)> = Vec::new();

    for root in SOURCE_ROOTS {
        let root_path = crate_root.join(root);
        if !root_path.exists() {
            continue;
        }
        walk_rust_files(&root_path, &mut |path| {
            // Don't scan this test file itself — it contains `.url()` and the
            // marker inside string constants for the scanner.
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map_or(false, |n| n == "webview_url_invariant_test.rs")
            {
                return;
            }
            let content = match fs::read_to_string(path) {
                Ok(c) => c,
                Err(_) => return,
            };
            let lines: Vec<&str> = content.lines().collect();
            for (idx, line) in lines.iter().enumerate() {
                if is_comment_line(line) {
                    continue;
                }
                for receiver in url_call_receivers(line) {
                    let safe = receiver
                        .as_deref()
                        .map_or(false, |r| SAFE_RECEIVERS.contains(&r));
                    if safe {
                        continue;
                    }
                    let prev = if idx > 0 { Some(lines[idx - 1]) } else { None };
                    if has_allow_marker(line, prev) {
                        continue;
                    }
                    violations.push((path.to_path_buf(), idx + 1, line.trim().to_string()));
                }
            }
        });
    }

    if !violations.is_empty() {
        let mut msg = String::from(
            "Found `.url()` call(s) that may run on a Tauri webview without an\n\
             `// allow:webview-url <reason>` marker.\n\n\
             wry `.unwrap()`s a nil `WKWebView.URL` (fresh/prewarming or tearing-down\n\
             panel) and CRASHES the app — `.ok()` cannot catch it (it unwinds from\n\
             inside `url()` on the event-loop thread).\n\n\
             Recovery:\n  \
             1. PRODUCTION code: do NOT read `webview.url()`. Classify the surface\n     \
                from tracked state instead — e.g. webview existence\n     \
                (`get_webview(LABEL).is_some()`) plus `DividerState.panel_is_composer`,\n     \
                or a tracked page id (see `runtime/browser.rs`).\n  \
             2. If the receiver is provably NOT a Tauri webview (an HTTP client, a\n     \
                `PageLoadPayload`, etc.) and the scanner mis-flagged it, add a same-line\n     \
                or preceding-line `// allow:webview-url <reason>` marker, or extend\n     \
                SAFE_RECEIVERS in this test.\n\nViolations:\n",
        );
        for (path, line_num, line) in &violations {
            let rel = path.strip_prefix(&crate_root).unwrap_or(path).display();
            msg.push_str(&format!("  - {}:{}: {}\n", rel, line_num, line));
        }
        panic!("{}", msg);
    }
}

/// Proves the scanner actually distinguishes a webview `.url()` from the
/// safe HTTP/event receivers — a green invariant test is only meaningful if it
/// would go red on a real regression.
#[test]
fn scanner_flags_webview_url_but_not_safe_receivers() {
    // Receiver extraction.
    assert_eq!(url_call_receivers("let u = webview.url();"), vec![Some("webview".to_string())]);
    assert_eq!(url_call_receivers("        .and_then(|w| w.url().ok())"), vec![Some("w".to_string())]);
    assert_eq!(url_call_receivers("server.url()"), vec![Some("server".to_string())]);
    assert_eq!(url_call_receivers("no url calls here"), Vec::<Option<String>>::new());

    // Safe receivers are allow-listed; webview-ish ones are not.
    let is_safe = |r: &str| SAFE_RECEIVERS.contains(&r);
    assert!(is_safe("server") && is_safe("response") && is_safe("payload"));
    assert!(!is_safe("webview") && !is_safe("w") && !is_safe("wv") && !is_safe("panel"));

    // A webview `.url()` with no marker would be a violation; the same line with
    // the marker is exempt.
    let line = "let u = panel.url();";
    let recv = url_call_receivers(line)[0].clone().unwrap();
    assert!(!SAFE_RECEIVERS.contains(&recv.as_str()));
    assert!(!has_allow_marker(line, None));
    assert!(has_allow_marker("panel.url() // allow:webview-url proven-not-a-webview", None));
}

fn walk_rust_files(dir: &std::path::Path, visit: &mut dyn FnMut(&std::path::Path)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "target" || name.starts_with('.') {
                continue;
            }
            walk_rust_files(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            visit(&path);
        }
    }
}
