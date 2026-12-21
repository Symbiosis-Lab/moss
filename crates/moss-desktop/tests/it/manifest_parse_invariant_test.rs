//! Sync test: production code reads a plugin manifest via
//! `PluginManifest::parse`, never a raw `serde_json::from_str`.
//!
//! ## Why this exists
//!
//! A manifest does not list the hooks a plugin
//! exports (`"capabilities": ["deploy"]`); it says what the user gains by
//! installing it (`"contributes": {"deploy_target": {…}}`). moss still asks
//! `has_capability` in a dozen places, so `PluginManifest::parse` translates
//! the new vocabulary into the old one at the door.
//!
//! A raw `serde_json::from_str::<PluginManifest>` skips that translation. It
//! succeeds — every field is `#[serde(default)]` — and hands back a manifest
//! whose `capabilities` list is empty. The plugin then loads, appears
//! installed, and is silently absent from the deploy menu. There is no error
//! to trace back. That failure is invisible enough to be worth a test.
//!
//! ## The marker convention
//!
//! Raw deserialization is not banned outright — tests construct manifests to
//! exercise the folding itself, and round-trip assertions need the underived
//! shape. Every legitimate raw parse in `src/` must carry an
//! `// allow:raw_manifest_parse <reason>` comment on the same line or the one
//! before it.

use std::fs;
use std::path::{Path, PathBuf};

fn is_deserialization(line: &str) -> bool {
    line.contains("serde_json::from_str")
        || line.contains("serde_json::from_slice")
        || line.contains("serde_json::from_value")
}

/// True when this deserialization produces a `PluginManifest`.
///
/// The type can be written on the line itself (`let m: PluginManifest = …`) or
/// **inferred from the enclosing function's return type**, which is how the two
/// sites in `bundled.rs` were written:
///
/// ```ignore
/// fn read_bundled_manifest(name: &str) -> Option<PluginManifest> {
///     …
///     serde_json::from_str(content).ok()   // nothing on this line says what it parses
/// }
/// ```
///
/// Looking only at the line passes while both of those sites skip the fold, so
/// this walks back to the signature.
fn produces_a_manifest(lines: &[&str], i: usize) -> bool {
    if lines[i].contains("PluginManifest") {
        return true;
    }
    // Walk back to the enclosing `fn`, which is the nearest preceding line
    // whose indentation is shallower than this one and that declares a fn.
    for line in lines[..i].iter().rev() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub(crate) fn ")
            || trimmed.starts_with("async fn ")
            || trimmed.starts_with("pub async fn ")
        {
            return line.contains("PluginManifest");
        }
    }
    false
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn manifest_reads_go_through_parse() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);

    assert!(
        files.len() > 100,
        "scanner found only {} files under src/ — it is not walking the tree, \
         so a green result means nothing",
        files.len()
    );

    let mut violations = Vec::new();
    for file in &files {
        // Inline test modules live in `*_tests.rs` siblings; they are allowed
        // to build manifests any way they like.
        if file
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().ends_with("_tests"))
        {
            continue;
        }
        let Ok(content) = fs::read_to_string(file) else {
            continue;
        };
        let lines: Vec<&str> = content.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !is_deserialization(line) || !produces_a_manifest(&lines, i) {
                continue;
            }
            let allowed = line.contains("allow:raw_manifest_parse")
                || (i > 0 && lines[i - 1].contains("allow:raw_manifest_parse"));
            if !allowed {
                violations.push(format!(
                    "{}:{}: {}",
                    file.strip_prefix(&src).unwrap_or(file).display(),
                    i + 1,
                    line.trim()
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Manifest parsed without folding `contributes` into `capabilities`.\n\
         A plugin declaring only `contributes.deploy_target` would load with an\n\
         empty capability list and vanish from the deploy menu, with no error.\n\
         Use `PluginManifest::parse(&content)`, or add\n\
         `// allow:raw_manifest_parse <reason>` if this really is not a\n\
         production read.\n\n{}",
        violations.join("\n")
    );
}
