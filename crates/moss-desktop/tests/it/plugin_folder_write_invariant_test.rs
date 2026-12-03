//! A plugin writes the site folder only through the engine.
//!
//! A Tauri command that writes the folder for a plugin would bypass the
//! engine's write gate; these names stay listed so one cannot return.
//!
//! Two checks:
//! * no command by those names is in the command table (`registry.rs`);
//! * no production code in this crate calls the functions that perform those
//!   writes, so such a command cannot come back as a wrapper of them.
//!   Test code (a `*_tests.rs` file) may still call them to prove the
//!   engine's fence.

use std::fs;
use std::path::{Path, PathBuf};

/// Engine host functions that write the site folder.
const FOLDER_WRITE_COMMANDS: &[&str] = &["write_project_file", "write_project_file_binary", "download_asset"];

/// The functions those host functions call to write.
const FOLDER_WRITE_FNS: &[&str] = &[
    "write_project_file_impl",
    "write_project_file_binary_impl",
    "download_asset_impl",
    "write_file_with_dirs",
];

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

#[test]
fn no_command_that_writes_the_site_folder_is_registered() {
    let registry = fs::read_to_string(src_dir().join("registry.rs")).expect("read registry.rs");
    let found: Vec<String> = registry
        .lines()
        .filter(|line| !is_comment(line))
        .filter(|line| FOLDER_WRITE_COMMANDS.iter().any(|name| line.trim_end().ends_with(&format!("::{name},"))))
        .map(|line| line.trim().to_string())
        .collect();
    assert!(
        found.is_empty(),
        "registry.rs registers a command that writes the site folder outside the engine: {found:?}. \
         A plugin writes through the engine's host functions only."
    );
}

#[test]
fn no_production_code_calls_a_folder_write_outside_the_engine() {
    let mut files = Vec::new();
    collect_rs(&src_dir(), &mut files);
    assert!(files.len() > 50, "the scan found too few files to be trusted: {}", files.len());

    let mut found = Vec::new();
    for file in files {
        if file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_tests.rs")) {
            continue;
        }
        let text = fs::read_to_string(&file).expect("read source file");
        for (i, line) in text.lines().enumerate() {
            if is_comment(line) {
                continue;
            }
            if FOLDER_WRITE_FNS.iter().any(|f| line.contains(f)) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "production code calls a site-folder write that bypasses the engine:\n{}",
        found.join("\n")
    );
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}
