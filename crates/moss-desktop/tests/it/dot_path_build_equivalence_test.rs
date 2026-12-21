//! `moss build .` and `moss build /abs/path/site` must emit the SAME site.
//!
//! The bug: `Path::new(".").file_name()` is `None`, so the root folder name
//! was empty. The empty name broke `moss_core::home::is_home_file`, which demoted the
//! self-named root home (`潮汐/潮汐.md`) from `/` down to `/潮汐/`; `/` then fell back to
//! a generated listing, and `<title>` / `og:title` / llms.txt showed the i18n fallback
//! "site". Nothing errored — the same folder silently built a different website
//! depending on how the user spelled its path.
//!
//! The fix consolidated resolution into ONE owner (`vault::paths`), so the load-bearing
//! property is now an EQUALITY: `.` and the absolute path collapse to the same
//! `VaultRoot`. This test asserts that equality directly — an earlier version built
//! twice from two already-identical `VaultRoot::resolve` results and compared the trees,
//! which only proved the pipeline is deterministic and could never fail for the bug it
//! named — and then builds once to prove the resolved root serves the self-named home at
//! `/`. The argv-plus-CWD end-to-end leg (a real `moss build .` child process) lives in
//! `cli_tests.rs::cli_build_dot_matches_cli_build_absolute`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use moss::build::{PipelineConfig, PluginMode};
use moss::vault::paths::VaultRoot;
use moss_build::moss_paths::MossPaths;

/// Deletes the fixture tree on drop, including on panic.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A site whose home is SELF-NAMED (`潮汐/潮汐.md`) and carries NO `home: true` marker
/// — the shape the bug destroyed.
///
/// Both omissions are load-bearing. An `index.md` home would pass even with an empty
/// root name, because the index STEM is recognised without consulting the folder name.
/// A `home: true` marker would too, because `compute_home_overrides` promotes a marked
/// file regardless of its name. Only a self-named-by-name-alone home actually asks the
/// question "what is this folder called", which is the question the bug answered `""`.
fn fixture() -> (PathBuf, PathBuf, Cleanup) {
    let base = std::env::temp_dir().join(format!("moss_dot_equiv_{}", uuid::Uuid::new_v4()));
    let site = base.join("潮汐");
    std::fs::create_dir_all(site.join("works")).unwrap();
    std::fs::create_dir_all(site.join("en")).unwrap();
    std::fs::write(site.join("潮汐.md"), "# 潮汐\n\n海邊的日常。\n").unwrap();
    std::fs::write(site.join("works/note.md"), "# Note\n\nA note.\n").unwrap();
    std::fs::write(
        site.join("en/潮汐.md"),
        "---\ntranslationKey: home\nlang: en\n---\n# Tides\n",
    )
    .unwrap();
    let cleanup = Cleanup(base.clone());
    (base, site, cleanup)
}

/// Every emitted file under `.moss/build.nosync/staging/`, relative path → sha256.
///
/// `staging/` is what a headless build materializes synchronously — `current/` is a
/// symlink the detached seal task points at a frozen generation, so a test that read
/// it would be racing the build. This is the same directory `build_sync`'s own tests
/// assert against.
fn emitted_tree(site: &Path) -> BTreeMap<String, String> {
    let root = MossPaths::new(&site).staging_dir();
    let mut out = BTreeMap::new();
    walk(&root, &root, &mut out);
    out
}

fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, base, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel, format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&bytes)));
        }
    }
}

/// Drive the real pipeline the way a headless `moss build` does: same
/// `PipelineConfig` shape, plugins off, no server.
fn build_once(root: &VaultRoot) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let result = rt.block_on(moss::build::run_pipeline(PipelineConfig {
        root: root.clone(),
        progress: moss::build::null_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: moss::events::host_ports(None, &moss::system::folder_session::FolderSession::new(root.as_str().into())),
        trigger: moss::build::BuildTrigger::Full, reason: None,
        exits_after_build: false,
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
    assert!(result.is_ok(), "build failed: {:?}", result.err());
}

#[test]
fn dot_and_absolute_resolve_to_one_root_that_builds_the_self_named_home() {
    let (_base, site, _cleanup) = fixture();

    // THE property: one owner, one root. `.` resolved against the site and the
    // absolute path are the SAME `VaultRoot` — a byte-identical resolved path
    // AND name. This is what makes the two spellings build the same site; with
    // a single resolver there is exactly one root to build from. If a second
    // resolver ever re-appears and disagrees on `.`, `..` or a trailing slash,
    // THIS assertion is the one that fails.
    let absolute = VaultRoot::resolve(&site);
    let dotted = VaultRoot::resolve_in(Path::new("."), &site);
    assert_eq!(
        dotted, absolute,
        "the owner must collapse `.` and the absolute path to one root"
    );
    assert_eq!(dotted.name(), "潮汐", "the root name resolves for the dot spelling");

    // The resolved root builds the self-named home AT `/`, not demoted to
    // `/潮汐/`, with the folder name as the site name (not the i18n fallback).
    build_once(&dotted);
    let tree = emitted_tree(&site);
    let home = std::fs::read_to_string(MossPaths::new(&site).staging_dir().join("index.html")).unwrap();

    assert!(!tree.is_empty(), "precondition: the build emitted files");
    assert!(
        !tree.keys().any(|k| k.starts_with("潮汐/")),
        "self-named root home must not be demoted to a subdirectory: {:?}",
        tree.keys().collect::<Vec<_>>()
    );
    assert!(
        home.contains("<title>潮汐"),
        "site name must be the folder name, got title in: {}",
        home.lines().find(|l| l.contains("<title>")).unwrap_or("<no title>")
    );
    assert!(
        !home.contains("<title>site"),
        "an i18n fallback title means the root name was empty"
    );
}
