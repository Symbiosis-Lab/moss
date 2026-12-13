//! Sync test: objc2/AppKit imports may appear ONLY under `src/platform/`.
//!
//! The platform boundary (see `src/platform.rs`) keeps per-OS native code behind one seam so the
//! Windows port doesn't scatter `#[cfg(target_os)]`/objc2 across the tree.
//! Mirrors `tools/tidy/src/pal.rs` in rustc.
//!
//! This polices objc2/AppKit IMPORTS specifically (the native-code smell), not
//! every `target_os="macos"` cfg — legit cross-platform branching (log paths,
//! UI gating, ffmpeg `.exe`) stays. Window-chrome (`system/utils.rs`) and any
//! other still-pending native sites are allowlisted with a marker until their
//! Windows twins land (tray/activation, chrome); shrink the allowlist as
//! migration proceeds. A NEW unmarked objc2 import outside `src/platform/`
//! fails this test.
//!
//! Marker convention: `// allow:platform-objc2 <reason>` on the same line or
//! the immediately preceding line.

use std::fs;
use std::path::{Path, PathBuf};

/// Import patterns that indicate macOS-native code.
const OBJC2_PATTERNS: &[&str] = &["objc2", "objc2_app_kit", "objc2_foundation", "use objc::"];

const ALLOW_MARKER: &str = "allow:platform-objc2";

fn is_import_line(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("//") || t.starts_with("///") || t.starts_with('*') {
        return false;
    }
    (t.starts_with("use ") || t.starts_with("pub use ") || t.starts_with("extern crate "))
        && OBJC2_PATTERNS.iter().any(|p| line.contains(p))
}

fn has_allow(this: &str, prev: Option<&str>) -> bool {
    this.contains(ALLOW_MARKER) || prev.map_or(false, |p| p.contains(ALLOW_MARKER))
}

#[test]
fn objc2_imports_only_under_platform() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src = crate_root.join("src");
    let platform_dir = src.join("platform");
    let mut violations: Vec<(PathBuf, usize, String)> = Vec::new();

    walk_rust_files(&src, &mut |path| {
        if path.starts_with(&platform_dir) {
            return;
        }
        let Ok(content) = fs::read_to_string(path) else { return };
        let lines: Vec<&str> = content.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !is_import_line(line) {
                continue;
            }
            let prev = if i > 0 { Some(lines[i - 1]) } else { None };
            if !has_allow(line, prev) {
                violations.push((path.to_path_buf(), i + 1, line.trim().to_string()));
            }
        }
    });

    if !violations.is_empty() {
        let mut msg = String::from(
            "objc2/AppKit import(s) outside src/platform/ without an `// allow:platform-objc2 <reason>` marker.\n\n\
             Native (objc2/AppKit) code belongs under src/platform/ (the per-OS boundary).\n\
             Recovery:\n  \
             1. Move the code into src/platform/macos/ and expose a `platform::` free fn; OR\n  \
             2. If it's a still-pending migration (chrome/activation awaiting its Windows twin),\n     \
                add `// allow:platform-objc2 <reason>`.\n\nViolations:\n",
        );
        for (p, n, l) in &violations {
            let rel = p.strip_prefix(&crate_root).unwrap_or(p).display();
            msg.push_str(&format!("  - {}:{}: {}\n", rel, n, l));
        }
        panic!("{}", msg);
    }
}

fn walk_rust_files(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_rust_files(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            visit(&path);
        }
    }
}

/// Every platform sibling must expose the SAME `pub fn` set.
///
/// `src/platform.rs` states the rule ("implement the same `pub fn` signature in
/// ALL THREE sibling files") but nothing enforced it, and no Windows CI compiles it, so a capability added to `macos.rs` and `other.rs`
/// while `windows.rs` is forgotten breaks that target with no signal at all.
/// This test is that signal. (It caught exactly that omission when added.)
#[test]
fn platform_siblings_expose_the_same_functions() {
    use std::collections::BTreeSet;

    fn public_fns(rel: &str) -> BTreeSet<String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
        let body = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        body.lines()
            .filter_map(|l| l.trim().strip_prefix("pub fn "))
            .filter_map(|rest| rest.split(['(', '<', ' ']).next())
            .map(str::to_string)
            .collect()
    }

    let macos = public_fns("src/platform/macos.rs");
    let stubs = public_fns("src/platform/stubs.rs");
    let windows = &public_fns("src/platform/windows.rs") | &stubs;
    let other = &public_fns("src/platform/other.rs") | &stubs;

    for (name, set) in [("windows.rs", &windows), ("other.rs", &other)] {
        let missing: Vec<_> = macos.difference(set).collect();
        assert!(
            missing.is_empty(),
            "src/platform/{name} is missing platform capabilities present in macos.rs: {missing:?}\n\
             Every sibling must implement the same `pub fn` set (see src/platform.rs)."
        );
        let extra: Vec<_> = set.difference(&macos).collect();
        assert!(
            extra.is_empty(),
            "src/platform/{name} exposes capabilities macos.rs does not: {extra:?}"
        );
    }
}

/// Geometry is planned in `platform::content_size`, never in `inner_size()` or
/// a `Resized` event's size: on Linux both include the client-side shadow.
#[test]
fn window_size_is_read_only_through_platform() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let platform_dir = src.join("platform");
    let mut violations = Vec::new();
    walk_rust_files(&src, &mut |path| {
        if path.starts_with(&platform_dir) || path == src.join("platform.rs") {
            return;
        }
        let Ok(content) = fs::read_to_string(path) else { return };
        for (i, line) in content.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let bound_resize = code.split("Resized(").skip(1).any(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()));
            if code.contains(".inner_size()") || bound_resize {
                violations.push(format!("{}:{}: {}", path.strip_prefix(&src).unwrap_or(path).display(), i + 1, line.trim()));
            }
        }
    });
    assert!(violations.is_empty(), "read the window's size with crate::platform::content_size:\n{}", violations.join("\n"));
}
