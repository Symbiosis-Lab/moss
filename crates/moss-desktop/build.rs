use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

// Hardened ZIP extractor, shared verbatim with the runtime installer. `moss-build`
// is already a normal Cargo dependency of this crate (see Cargo.toml), so
// build.rs reaches it through the compiled API instead of re-including its
// source by path. See its own module header (crate moss-build,
// plugins::install::zip_extract) for the hardening.
use moss_build::plugins::install::zip_extract;

/// A bundled plugin's pin in build-config.toml: one registry release.
#[derive(Debug, Deserialize)]
struct PluginConfig {
    github: String,
    tag: String,
    artifact: String,
    sha256: String,
}

/// Bundled plugins configuration
#[derive(Debug, Deserialize, Default)]
struct BundledConfig {
    #[serde(default)]
    plugins: HashMap<String, PluginConfig>,
}

/// Default hook assignments
#[derive(Debug, Deserialize, Default)]
struct DefaultsConfig {
    #[serde(default)]
    deployer: String,
}

/// Root build configuration
#[derive(Debug, Deserialize, Default)]
struct BuildConfig {
    #[serde(default)]
    bundled: BundledConfig,
    #[serde(default)]
    defaults: DefaultsConfig,
}

/// Whether a directory entry can affect what a build emits: `__tests__` holds
/// colocated tests no bundle imports, and a dotfile such as `.DS_Store` would
/// make opening the folder in Finder a build input.
fn is_build_input(path: &Path) -> bool {
    match path.file_name().and_then(|n| n.to_str()) {
        Some(name) => name != "__tests__" && !name.starts_with('.'),
        None => false,
    }
}

/// Print rerun-if-changed for a path, recursing into directories.
fn track_path(path: &Path) {
    if path.is_dir() {
        track_dir_recursive(path);
    } else if path.is_file() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

/// Print rerun-if-changed for every build input in a directory, recursively
/// (see `is_build_input`).
fn track_dir_recursive(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !is_build_input(&path) {
                continue;
            }
            if path.is_dir() {
                track_dir_recursive(&path);
            } else if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

/// Download a plugin's pinned release and extract it into `target_dir`, refusing
/// bytes that are not the pinned ones.
fn download_and_extract_plugin(config: &PluginConfig, version: &str, target_dir: &Path) -> Result<(), String> {
    let url = format!(
        "https://github.com/{}/releases/download/{}/{}",
        config.github,
        config.tag,
        config.artifact.replace("{version}", version)
    );
    eprintln!("cargo:warning=Downloading plugin from: {url}");

    let response = ureq::get(&url).call().map_err(|e| format!("Failed to download {url}: {e}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read {url}: {e}"))?;

    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    if sha256 != config.sha256 {
        return Err(format!("{url} has sha256 {sha256}, build-config.toml pins {}", config.sha256));
    }
    zip_extract::extract_zip_safe(&bytes, target_dir).map_err(|e| format!("Failed to extract {url}: {e}"))
}

/// The version a bundled plugin's extracted manifest names, if it has one.
fn extracted_version(plugin_dir: &Path) -> Option<String> {
    let manifest = fs::read_to_string(plugin_dir.join("manifest.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
    Some(manifest.get("version")?.as_str()?.to_string())
}

/// Make `plugin_dir` hold the pinned release, downloading it only when the
/// version already extracted there is not the pinned one.
fn ensure_plugin_in_bundled_dir(config: &PluginConfig, plugin_dir: &Path) -> Result<(), String> {
    let (_, version) = config
        .tag
        .rsplit_once("-v")
        .ok_or_else(|| format!("tag '{}' is not <name>-v<version>", config.tag))?;
    if extracted_version(plugin_dir).as_deref() == Some(version) {
        return Ok(());
    }
    if plugin_dir.exists() {
        fs::remove_dir_all(plugin_dir).map_err(|e| format!("Failed to clear {}: {e}", plugin_dir.display()))?;
    }
    if let Err(e) = download_and_extract_plugin(config, version, plugin_dir) {
        // A partial extraction must not pass for the pinned version next time.
        let _ = fs::remove_dir_all(plugin_dir);
        return Err(e);
    }
    match extracted_version(plugin_dir) {
        Some(v) if v == version => Ok(()),
        found => Err(format!("release {} carries version {found:?}", config.tag)),
    }
}

/// Emit git/build provenance as compile-time env vars for the Send Logs payload.
///
/// Outputs:
///   GIT_SHA            — full HEAD sha, or "unknown"
///   BUILD_DATE_UNIX    — seconds since UNIX epoch at build time
///   MOSS_RELEASE_BUILD — "1" only when the release workflow set the same-named
///                        env var; every other build (dev, CI test jobs) gets "0".
///                        Gates crash reporting (see sentry_integration.rs) and,
///                        as of this writing, is also the sole input to the Send
///                        Logs payload's `is_official_build` (log_report.rs) — a
///                        `pnpm run dev` build never sets it, so that field reads
///                        false, matching reality.
///
/// MOSS_RELEASE_BUILD (set only by release.yml) is the one signal for "is this
/// a release": a remote-URL heuristic would be true on every clone, including
/// a debug `pnpm run dev` build, and log_report.rs reads the variable directly.
///
/// We avoid `vergen` (pulls in chrono/time) and use std + git CLI directly. If git
/// fails (no .git dir, no git binary), the metadata gracefully degrades to defaults.
fn emit_build_provenance() {
    let git_sha = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());

    // No dirty-tree flag is emitted. `release.yml` rewrites a tracked manifest
    // (`jq` on tauri.conf.json, for signing) BEFORE `tauri build`, so
    // any `git status` run here reports dirty on every official build. See the
    // note on MOSS_RELEASE_BUILD above.

    let build_date_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into());

    let release_build = std::env::var("MOSS_RELEASE_BUILD")
        .map(|v| v == "1")
        .unwrap_or(false);

    println!("cargo:rustc-env=GIT_SHA={}", git_sha);
    println!("cargo:rustc-env=BUILD_DATE_UNIX={}", build_date_unix);
    println!(
        "cargo:rustc-env=MOSS_RELEASE_BUILD={}",
        if release_build { "1" } else { "0" }
    );
    println!("cargo:rerun-if-env-changed=MOSS_RELEASE_BUILD");

    // Whether the Rust a support-stream call site points into differs from
    // GIT_SHA: this crate's source, the moss pin, or a link-mode override.
    // A non-release build then streams `<version>+<sha>.dirty`, which the
    // reader never resolves. Read only off the release path (release builds
    // are dirty by design, above); an unreadable status counts as dirty.
    let source_dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no", "--", "src", "../../Cargo.lock"])
        .output()
        .map(|o| !o.status.success() || !o.stdout.is_empty())
        .unwrap_or(true);
    println!("cargo:rustc-env=GIT_SOURCE_DIRTY={}", if source_dirty { "1" } else { "0" });
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../../Cargo.lock");

    // Re-run when HEAD moves, so GIT_SHA stays in sync across rebuilds without
    // forcing a full clean. `git rev-parse --git-path` resolves HEAD in a
    // linked worktree, where `.git` is a file. A path that does not exist is a
    // permanently-dirty input: cargo would recompile the crate on every build.
    // `.git/index` is deliberately NOT tracked: nothing emitted here depends on
    // the staging area, and watching it recompiled the crate on every `git add`.
    if let Some(head) = Command::new("git")
        .args(["rev-parse", "--git-path", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
    {
        println!("cargo:rerun-if-changed={}", head.trim());
    }
}

fn main() {
    emit_build_provenance();

    // Track asset file changes to trigger recompilation when assets change
    //
    // CRITICAL: Assets are embedded at compile time via include_str! in compile.rs.
    // While include_str! should automatically track dependencies, Cargo's behavior
    // is inconsistent across versions and platforms. Explicitly tracking these files
    // ensures reliable rebuilds when assets change, preventing stale embedded content
    // in preview windows.
    //
    // Reference: https://github.com/rust-lang/cargo/issues/1510
    // "Cargo rebuilds with include_str but not include_bytes"

    // Track build configuration
    println!("cargo:rerun-if-changed=../../build-config.toml");

    // =========================================================================
    // Build-time plugin configuration
    // =========================================================================

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let manifest_dir_path = Path::new(&manifest_dir);

    // Both asset trees whole, not a file list: a stale path is not a silent no-op.
    // Cargo treats a missing rerun-if-changed input as permanently dirty, so it
    // re-runs this script and recompiles the crate on EVERY build. Dirs cannot drift.
    for dir in [
        manifest_dir_path.join("src/assets"),
        manifest_dir_path.parent().and_then(std::path::Path::parent).unwrap_or(manifest_dir_path).join("apps/desktop/app/styles"),
    ] {
        track_path(&dir);
    }

    let repo_root = manifest_dir_path.join("../..");
    let config_path = repo_root.join("build-config.toml");
    let bundled_dir = repo_root.join("bundled-plugins");

    // Read and parse build configuration
    let config_content = fs::read_to_string(&config_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read build-config.toml at {}: {}",
            config_path.display(),
            e
        )
    });

    let config: BuildConfig = toml::from_str(&config_content).unwrap_or_else(|e| {
        panic!("Failed to parse build-config.toml: {}", e)
    });

    // Ensure bundled-plugins directory exists
    fs::create_dir_all(&bundled_dir).unwrap_or_else(|e| {
        panic!(
            "Failed to create bundled-plugins directory at {}: {}",
            bundled_dir.display(),
            e
        )
    });

    for (name, plugin_config) in &config.bundled.plugins {
        let plugin_dir = bundled_dir.join(name);
        ensure_plugin_in_bundled_dir(plugin_config, &plugin_dir)
            .unwrap_or_else(|e| panic!("Failed to prepare bundled plugin '{name}': {e}"));

        // Track plugin manifest for rebuild
        let plugin_manifest = plugin_dir.join("manifest.json");
        println!("cargo:rerun-if-changed={}", plugin_manifest.display());

        // Track all files in the bundled plugin directory for rebuild.
        // include_dir! embeds the entire directory, so any file change
        // (JS, CSS, SVG, etc.) must trigger recompilation.
        if plugin_dir.exists() {
            for entry in fs::read_dir(&plugin_dir).unwrap() {
                let entry = entry.unwrap();
                if entry.path().is_file() {
                    println!("cargo:rerun-if-changed={}", entry.path().display());
                }
            }
        }
    }

    // Collect bundled plugin names
    let plugin_names: Vec<&str> = config.bundled.plugins.keys().map(|s| s.as_str()).collect();

    // Generate Rust code with configuration constants
    let out_dir = env::var("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("build_config.rs");

    // Format plugin names as Rust array literal
    let plugin_names_literal: String = plugin_names
        .iter()
        .map(|name| format!("\"{}\"", name))
        .collect::<Vec<_>>()
        .join(", ");

    let generated_code = format!(
        r#"// Auto-generated by build.rs from build-config.toml
// DO NOT EDIT MANUALLY

/// List of plugin names bundled with this distribution
pub const BUNDLED_PLUGIN_NAMES: &[&str] = &[{plugin_names}];

/// Default deployer plugin ("" = no default)
pub const DEFAULT_DEPLOYER: &str = "{default_deployer}";
"#,
        plugin_names = plugin_names_literal,
        default_deployer = config.defaults.deployer,
    );

    fs::write(&dest_path, generated_code).unwrap_or_else(|e| {
        panic!(
            "Failed to write generated config to {}: {}",
            dest_path.display(),
            e
        )
    });

    // Conditionally create MCP capability file when --features mcp is enabled.
    // The mcp-bridge:default permission only exists when the plugin is compiled in.
    // Write only if content changed to avoid triggering Tauri's file watcher rebuild loop.
    #[cfg(feature = "mcp")]
    {
        let mcp_cap = r#"{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "mcp-capability",
  "description": "MCP bridge permissions (only included with --features mcp)",
  "windows": ["main", "preview", "action-panel"],
  "permissions": ["mcp-bridge:default"]
}"#;
        let path = std::path::Path::new("capabilities/mcp.json");
        let needs_write = match std::fs::read_to_string(path) {
            Ok(existing) => existing != mcp_cap,
            Err(_) => true,
        };
        if needs_write {
            std::fs::write(path, mcp_cap).expect("Failed to write MCP capability file");
        }
    }
    #[cfg(not(feature = "mcp"))]
    {
        let _ = std::fs::remove_file("capabilities/mcp.json");
    }

    // rfd (via tauri-plugin-dialog) imports comctl32!TaskDialogIndirect, a v6-only export the
    // loader resolves at process start; tauri-build's manifest gives moss.exe v6, but the
    // `cargo test` harness binaries have no manifest and died at load with
    // STATUS_ENTRYPOINT_NOT_FOUND on real Windows. Delay-loading defers the resolution to first
    // call, which tests never make, and the bin still resolves it lazily through its manifest.
    // Wine cannot see this class of failure: it exports the symbol from every comctl32.
    // delayimp.lib goes in as a link input, not `rustc-link-lib`: `-l` attaches to the lib
    // target only, and an integration test cross-linked with lld-link then lacks
    // __delayLoadHelper2 (MSVC link.exe resolves it either way).
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }

    // Nothing loads symbols from these executables, and at opt-level "z" every
    // crate's generics are exported: about 10 MB of export table.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-no_exported_symbols");
        println!("cargo:rerun-if-env-changed=MOSS_MAC_PACK_DIR");
        if let Some(dir) = env::var_os("MOSS_MAC_PACK_DIR") {
            let dir = Path::new(&dir);
            let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
            let map = dir.with_file_name(format!("{arch}.map"));
            println!("cargo:rustc-link-arg-bin=moss=-Wl,-map,{}", map.display());
            // Both slices read the same signed files. Only one build stages them.
            if arch == "aarch64" {
                for pack in moss_build::infra::packs::Pack::ALL {
                    let bytes = pack.embedded();
                    assert_eq!(format!("{:x}", Sha256::digest(bytes)), pack.sha256());
                    fs::write(dir.join(pack.file_name()), bytes).expect("stage Mac data pack");
                }
            }
        }
    }

    tauri_build::build()
}
