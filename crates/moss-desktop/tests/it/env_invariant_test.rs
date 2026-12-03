//! CI guard: no committed `.moss/config.toml` may pin a non-production environment.
//! A staging/local value shipped in a fixture or client site would route real
//! users' builds to the test backend. Mirrors tests/hardlink_invariant_test.rs.
use std::path::{Path, PathBuf};

#[test]
fn no_committed_config_pins_non_production_environment() {
    // CARGO_MANIFEST_DIR = <repo>/crates/moss-desktop; the repo root is two levels up.
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop has a parent")
        .to_path_buf();
    let mut violations: Vec<String> = Vec::new();
    walk_config_tomls(&repo_root, &mut |path| {
        if let Ok(content) = std::fs::read_to_string(path) {
            if let Ok(v) = content.parse::<toml::Value>() {
                if let Some(env) = v.get("environment").and_then(|e| e.as_str()) {
                    if env != "production" {
                        let rel = path.strip_prefix(&repo_root).unwrap_or(path);
                        violations.push(format!("{}: environment = \"{}\"", rel.display(), env));
                    }
                }
            }
        }
    });
    assert!(
        violations.is_empty(),
        "Committed config.toml files must not pin a non-production environment \
         (they would route real users to staging/local). Offenders:\n  {}",
        violations.join("\n  ")
    );
}

fn walk_config_tomls(dir: &Path, f: &mut dyn FnMut(&Path)) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if matches!(name, "target" | "node_modules" | ".git") { continue; }
            walk_config_tomls(&p, f);
        } else if name == "config.toml" {
            f(&p);
        }
    }
}
