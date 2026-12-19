//! A workspace crate's directory and version, read from `cargo metadata`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

fn metadata() -> &'static serde_json::Value {
    static METADATA: OnceLock<serde_json::Value> = OnceLock::new();
    METADATA.get_or_init(|| {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let output = Command::new(cargo)
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run `cargo metadata`");
        assert!(
            output.status.success(),
            "cargo metadata failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("cargo metadata output is valid JSON")
    })
}

fn package_field(name: &str, field: &str) -> String {
    metadata()["packages"]
        .as_array()
        .expect("cargo metadata `packages` is an array")
        .iter()
        .find(|p| p["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("no workspace crate is named {name:?}"))[field]
        .as_str()
        .unwrap_or_else(|| panic!("package `{field}` is a string"))
        .to_string()
}

/// The directory containing `name`'s `Cargo.toml`.
pub fn open_crate_dir(name: &str) -> PathBuf {
    PathBuf::from(package_field(name, "manifest_path"))
        .parent()
        .expect("manifest_path has a parent directory")
        .to_path_buf()
}

/// `name`'s version, with workspace inheritance resolved.
#[allow(dead_code)]
pub fn open_crate_version(name: &str) -> String {
    package_field(name, "version")
}
