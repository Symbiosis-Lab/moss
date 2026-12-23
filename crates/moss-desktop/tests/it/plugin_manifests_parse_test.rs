//! Every first-party plugin's real manifest parses, and the two manifests
//! that carry a specific behavioral contract still fold the way that
//! contract requires.
//!
//! These run against the live manifests, the repo's own and the pinned
//! releases', not copies: `PluginManifest` has no `deny_unknown_fields` and every field but
//! `name`/`version`/`entry` defaults, so "parses" alone proves almost nothing.
//! The behavioral assertions (matters' channel folding to
//! `Capability::Syndicate` plus a syndicate job descriptor; github's
//! `deploy_target` wanting a setup probe) are the actual contract. Generic
//! parser-shape coverage lives with inline JSON in
//! `crates/moss-build/src/plugins/types_tests.rs` and `contributions.rs`.

use std::collections::HashMap;
use std::path::Path;

use moss_build::plugins::types::{Capability, PluginManifest};

/// Where a plugin's manifest is: the plugins kept in this repo, and the registry
/// releases build.rs extracts for the app to embed. Relative to `CARGO_MANIFEST_DIR`.
const MANIFEST_DIRS: &[(&str, &str)] =
    &[("../../plugins", "assets/manifest.json"), ("../../bundled-plugins", "manifest.json")];

/// Every manifest this test must find and parse. A plugin renamed or deleted
/// without updating this list fails here instead of the set silently shrinking.
const EXPECTED_PLUGINS: &[&str] = &["github", "map-layers", "matters", "onionpress", "terrarium"];

#[test]
fn every_first_party_manifest_parses() {
    let mut manifests: HashMap<String, PluginManifest> = HashMap::new();
    for (dir, manifest) in MANIFEST_DIRS {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display())) {
            let plugin_dir = entry.expect("readable entry").path();
            let manifest_path = plugin_dir.join(manifest);
            // A source tree with assets/ but no manifest is a moved manifest, not a non-plugin.
            if !manifest_path.is_file() && !plugin_dir.join("assets").is_dir() {
                continue;
            }
            let raw = std::fs::read_to_string(&manifest_path)
                .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
            let parsed = PluginManifest::parse(&raw)
                .unwrap_or_else(|e| panic!("{} failed to parse: {e}", manifest_path.display()));
            let name = plugin_dir.file_name().expect("an entry has a name").to_string_lossy().into_owned();
            manifests.insert(name, parsed);
        }
    }

    for name in EXPECTED_PLUGINS {
        assert!(
            manifests.contains_key(*name),
            "expected to find and parse {name}'s manifest, but it \
             was missing — renamed or deleted without updating EXPECTED_PLUGINS?"
        );
    }

    // The bundled matters manifest is the reference consumer of both
    // `contributes.channel` and `contributes.jobs` (ship the
    // manifest field WITH a consumer).
    // Going through `parse` — the only production read, and the live file —
    // proves the channel folds to `capabilities`, and that the job
    // descriptor parses end-to-end through the `#[serde(transparent)]`
    // `ContributedJobs` shape, so the syndicate hook's job meaning
    // ("Syndicated" · "posts") is declared as data, not hardcoded.
    let matters = &manifests["matters"];
    let channel = matters
        .contributes
        .as_ref()
        .expect("matters must declare a contributes block")
        .channel
        .as_ref()
        .expect("matters must declare contributes.channel");
    assert!(
        channel.login.is_some(),
        "a Matters account is connected before anything syndicates"
    );
    for expected in [Capability::Syndicate, Capability::Login] {
        assert!(
            matters.capabilities.contains(&expected),
            "the channel must fold to {expected:?}, got {:?}",
            matters.capabilities
        );
    }
    assert!(
        matters.capabilities.contains(&Capability::Process),
        "process is declared outright — folding must not drop it"
    );
    let jobs = matters
        .contributes
        .as_ref()
        .expect("matters must declare a contributes block")
        .jobs
        .as_ref()
        .expect("matters must declare contributes.jobs");
    let syndicate = jobs
        .descriptors
        .get("syndicate")
        .expect("matters must declare a 'syndicate' job descriptor");
    assert_eq!(syndicate.verb, "Syndicated");
    assert_eq!(syndicate.noun, "posts");

    // The other half of the same migration: github's account check moved
    // out of the middle of a deploy and into `check_setup`, which the
    // manifest is what announces. A missing `check` flag here means moss
    // never asks, and the sign-in silently returns to being a mid-publish
    // surprise.
    let github = &manifests["github"];
    let target = github
        .contributes
        .as_ref()
        .expect("github must declare a contributes block")
        .deploy_target
        .as_ref()
        .expect("github must declare contributes.deploy_target");
    assert_eq!(target.display_name.as_deref(), Some("GitHub Pages"));
    assert!(
        target.readiness.setup.as_ref().is_some_and(|s| s.check),
        "github implements check_setup, so the manifest must say so"
    );
    assert!(
        github.capabilities.contains(&Capability::Deploy),
        "the deploy target must fold to the deploy capability"
    );
}
