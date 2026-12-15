//! The count of production `require_project_path(` call sites only goes down.
//!
//! Each one reads the open folder from a path-keyed global instead of taking the
//! folder's session, so a command that outlives its folder cannot tell it is
//! stale. A command moves to the `Session` argument and lowers `BASELINE`; a new
//! call site fails here and should take the session instead.

use std::fs;
use std::path::{Path, PathBuf};

const BASELINE: usize = 66;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Call sites in `source` outside comments, the definition and its test module.
fn call_sites(source: &str) -> usize {
    let production = source.split("#[cfg(test)]").next().unwrap_or(source);
    production
        .lines()
        .filter(|line| !line.trim_start().starts_with("//") && !line.contains("fn require_project_path"))
        .map(|line| line.matches("require_project_path(").count())
        .sum()
}

#[test]
fn production_require_project_path_call_sites_do_not_grow() {
    let mut files = Vec::new();
    rust_files(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let count: usize = files
        .iter()
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            !name.contains("_tests") && name != "tests.rs"
        })
        .map(|p| call_sites(&fs::read_to_string(p).unwrap()))
        .sum();
    assert!(
        count <= BASELINE,
        "{count} production require_project_path( call sites, over the baseline of {BASELINE}: take the open folder's `Session` instead"
    );
}
