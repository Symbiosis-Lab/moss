//! The catalog reads the published index — the wiring, not the comparison.
//!
//! Its own test binary because [`enforce::publish`] replaces a process-wide
//! snapshot: a sibling test publishing a different one would decide what this
//! catalog sees. The comparison itself is unit-tested beside it in
//! `registry.rs`; what only a whole-catalog call can show is that
//! `get_available_plugins_with_status` asks the index at all, and asks it
//! about the version the folder actually has.

use std::fs;

use moss::plugins::install::registry_client::cache::CachedRegistry;
use moss::plugins::install::registry_client::enforce;
use moss::plugins::install::registry_client::index::accept_index;
use moss::plugins::registry;

/// A vault with `github` installed at 0.0.1, far below whatever this build
/// bundles. Written by hand rather than through `install_plugin` precisely so
/// the installed version differs from the bundled one — the case the
/// comparison basis has to get right.
fn vault_with_old_github(root: &std::path::Path) -> String {
    let dir = root.join(".moss").join("plugins").join("github");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.js"), "export default {};").unwrap();
    fs::write(
        dir.join("manifest.json"),
        r#"{"name":"github","version":"0.0.1","entry":"index.js","capabilities":["deploy"]}"#,
    )
    .unwrap();
    root.to_str().unwrap().to_string()
}

#[test]
fn the_catalog_offers_the_published_version_and_measures_it_against_the_installed_one() {
    moss::plugins::bundled_embed::seed();
    let tmp = tempfile::tempdir().unwrap();
    let vault = vault_with_old_github(tmp.path());

    // Before any index is published there is nothing to offer — otherwise the
    // assertion below would pass for a catalog that invents updates.
    let row = |vault: &str| {
        registry::get_available_plugins_with_status(vault)
            .into_iter()
            .find(|p| p.id == "github")
            .expect("github is bundled")
    };
    assert_eq!(row(&vault).update_available, None);

    let index = accept_index(
        r#"{"schema_version":1,"serial":1,"entries":[
             {"type":"plugin","id":"github","display_name":"GitHub","version":"0.0.2",
              "download_url":"https://example.invalid/github.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"}]}"#,
        0,
    )
    .unwrap();
    enforce::publish(CachedRegistry { index: Some(index), ..CachedRegistry::default() });

    // 0.0.2 is deliberately BELOW the bundled version and above the installed
    // one, so this assertion can only pass if the comparison ran against the
    // copy in the folder. Against the bundle it would be `None`.
    let github = row(&vault);
    assert_eq!(github.version, "0.0.1", "the row describes the copy this folder has");
    assert_eq!(
        github.update_available.as_deref(),
        Some("0.0.2"),
        "a published version newer than the INSTALLED one is the update"
    );
}
