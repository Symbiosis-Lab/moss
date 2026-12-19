//! Sync test: the desktop app never moves the preview's served pointer.
//!
//! `moss_build::build::lifecycle` owns it (that crate's own tests pin it). The desktop must not write it from its
//! `initial-build-complete` listener, an async and unordered fourth writer: a
//! late event from build N could put the preview back on staging after build
//! N+1 had parked it on `current`. The event is still emitted and still read; nothing here may act on it by
//! moving the pointer.

use std::fs;
use std::path::{Path, PathBuf};

const WRITE_PATTERNS: &[&str] = &["switch_to(", "current_dir.write("];

fn walk(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            visit(&path);
        }
    }
}

#[test]
fn the_desktop_never_moves_the_served_pointer() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut scanned = 0usize;
    let mut hits = Vec::new();
    walk(&src, &mut |path| {
        scanned += 1;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with("_tests.rs") {
            return;
        }
        let Ok(content) = fs::read_to_string(path) else { return };
        // Skip each `#[cfg(test)]` item: to its closing brace, or to the `;` of
        // a brace-less `mod tests;`.
        let (mut depth, mut skipping, mut opened) = (0usize, false, false);
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim_start();
            if !skipping && trimmed.starts_with("#[cfg(test)]") {
                (skipping, opened, depth) = (true, false, 0);
            }
            if skipping {
                for ch in line.chars() {
                    match ch {
                        '{' => (depth, opened) = (depth + 1, true),
                        '}' => depth = depth.saturating_sub(1),
                        ';' if !opened => skipping = false,
                        _ => {}
                    }
                }
                if opened && depth == 0 {
                    skipping = false;
                }
                continue;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            if WRITE_PATTERNS.iter().any(|p| line.contains(p)) {
                let rel = path.strip_prefix(&src).unwrap_or(path).display().to_string();
                hits.push(format!("src/{rel}:{}: {}", idx + 1, trimmed));
            }
        }
    });
    assert!(scanned > 0, "{} resolved to zero .rs files", src.display());
    assert!(
        hits.is_empty(),
        "The preview's served pointer has one writer, `moss_build::build::lifecycle`; \
         the app may read `SiteDirectoryState`, never move it:\n{}",
        hits.join("\n")
    );
}
