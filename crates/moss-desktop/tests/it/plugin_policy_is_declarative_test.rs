//! Sync test: catalog policy may not be keyed on plugin ids in moss's binary.
//!
//! ## Why this exists
//!
//! A const like `UNLISTED_PLUGINS: &[&str] = &["github"]` hides a
//! plugin from the catalog by id. An id list compiled into moss can only ever
//! describe plugins moss itself ships — for a plugin fetched from the
//! registry, the list is structurally inert, so the "same verdict from the
//! same code" property silently breaks when remote rows are merged.
//! Readiness is declared in the plugin's own manifest (`preview`) and travels
//! through the registry index; moss reads the declaration off the merged
//! catalog row.
//!
//! This test fails the build if a `const NAME: &[&str] = &[...]` under
//! `src/plugins/` names a bundled plugin — the shape the regression takes.
//!
//! ## What this test does NOT catch (same caveat as components_sync_test)
//!
//! It matches only the literal `&[&str]` const form. A `Vec` built at
//! runtime, a differently-typed const, or ids matched in a `match` arm all
//! evade it — PR review is the backstop for those.
//!
//! ## Escape hatch
//!
//! A const that legitimately names bundled plugins (not as catalog policy)
//! goes in `ALLOWLIST` below with a one-line reason, same as
//! SITE_JS_ALLOWLIST in components_sync_test.

use std::fs;
use std::path::{Path, PathBuf};

/// Consts that may name bundled plugins, with the reason they are not
/// id-keyed catalog policy. Keyed by const name.
const ALLOWLIST: &[(&str, &str)] = &[
    // (none yet)
];

/// The ids whose appearance in a const slice marks id-keyed plugin policy.
/// Mirrors build-config.toml's [bundled.plugins.*] set; kept literal so the
/// test needs no build-script plumbing — a new bundled plugin should be added
/// here in the same commit that bundles it.
const BUNDLED_IDS: &[&str] = &["github", "matters", "onionpress", "email-newsletter"];

fn walk_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_rust_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_catalog_policy_keyed_on_plugin_ids() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/plugins");
    let mut files = Vec::new();
    walk_rust_files(&root, &mut files);
    assert!(!files.is_empty(), "src/plugins not found — scanner is broken");

    let mut violations = Vec::new();

    for path in files {
        let Ok(content) = fs::read_to_string(&path) else { continue };
        // A const slice-of-str declaration can span lines; scan declaration
        // starts and take the statement through its terminating semicolon.
        let mut rest = content.as_str();
        while let Some(idx) = rest.find("const ") {
            let stmt_start = &rest[idx..];
            let Some(end) = stmt_start.find(';') else { break };
            let stmt = &stmt_start[..end];
            rest = &stmt_start[end..];

            if !stmt.contains(": &[&str]") {
                continue;
            }
            let name = stmt["const ".len()..]
                .split([':', ' '])
                .next()
                .unwrap_or("")
                .to_string();
            if ALLOWLIST.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let named: Vec<&&str> = BUNDLED_IDS
                .iter()
                .filter(|id| stmt.contains(&format!("\"{id}\"")))
                .collect();
            if !named.is_empty() {
                violations.push(format!(
                    "{}: const {} names bundled plugin(s) {:?}",
                    path.display(),
                    name,
                    named
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "catalog policy keyed on plugin id cannot describe a plugin from the \
         registry — declare it in the plugin's manifest, or add the \
         const to ALLOWLIST with a reason.\n{}",
        violations.join("\n")
    );
}
