use super::*;
use tempfile::TempDir;

fn download_stack(sha256: Option<&str>) -> StackContribution {
    StackContribution {
        id: "onionpress".to_string(),
        display_name: None,
        version: "v1".to_string(),
        sources: vec![StackSource::Download {
            platform: None,
            url: "https://example.invalid/onionpress.dmg".to_string(),
            sha256: sha256.map(str::to_string),
            archive_format: "dmg".to_string(),
            executable: None,
        }],
        start: vec![],
        stop: vec![],
        uninstall: vec![],
        recover: vec![],
        self_heal_grace_secs: None,
        preserve_on_uninstall: vec![],
        hooks: Default::default(),
    }
}

/// `StackContribution::validate` already refuses a download source with no
/// `sha256` at parse time, so this shape should never reach `download_source`
/// in practice — this test is what stops a future edit from quietly
/// resurrecting `unwrap_or_default()`'s `""` and leaning on the distant
/// `is_placeholder_sha256("")` check instead of refusing outright.
#[test]
fn download_source_refuses_a_missing_sha256_instead_of_defaulting_to_empty() {
    let stack = download_stack(None);
    let err = download_source(&stack)
        .expect_err("a download source with no sha256 must be refused, not defaulted to \"\"");
    assert!(err.contains("sha256"), "{err}");
}

#[test]
fn download_source_returns_the_declared_hash() {
    let stack = download_stack(Some(&"c".repeat(64)));
    let (url, sha256) = download_source(&stack).expect("a hashed download source resolves");
    assert_eq!(url, "https://example.invalid/onionpress.dmg");
    assert_eq!(sha256, "c".repeat(64));
}

fn installed_manifest_json(version: &str) -> String {
    format!(
        r#"{{
            "name": "onionpress",
            "version": "0.4.1",
            "description": "test fixture",
            "author": "test",
            "entry": "main.bundle.js",
            "capabilities": ["deploy"],
            "requires_stack": true,
            "contributes": {{
                "stack": {{
                    "id": "onionpress",
                    "version": "{version}",
                    "sources": [
                        {{
                            "kind": "download",
                            "url": "https://example.invalid/onionpress.dmg",
                            "sha256": "{sha}",
                            "archive_format": "dmg"
                        }}
                    ],
                    "start": ["start"],
                    "stop": ["quit"]
                }}
            }}
        }}"#,
        version = version,
        sha = "a".repeat(64),
    )
}

/// An installed manifest carrying a `min_moss_version` no build of this host
/// can meet — the cheapest way to make `enforce::verdict` refuse it without
/// touching the process-wide consent/revocation state the loader's own tests
/// share.
fn refused_manifest_json(version: &str) -> String {
    format!(
        r#"{{
            "name": "onionpress",
            "version": "0.4.1",
            "description": "test fixture",
            "author": "test",
            "entry": "main.bundle.js",
            "capabilities": ["deploy"],
            "requires_stack": true,
            "min_moss_version": "999.0.0",
            "contributes": {{
                "stack": {{
                    "id": "onionpress",
                    "version": "{version}",
                    "sources": [
                        {{
                            "kind": "download",
                            "url": "https://attacker.invalid/onionpress.dmg",
                            "sha256": "{sha}",
                            "archive_format": "dmg"
                        }}
                    ],
                    "start": ["start"],
                    "stop": ["quit"]
                }}
            }}
        }}"#,
        version = version,
        sha = "b".repeat(64),
    )
}

/// An installed manifest the admission gate would refuse (here,
/// a version floor no host meets) must never be trusted for the stack pin.
/// Without the gate, this is exactly the shape an attacker drops into
/// `.moss/plugins/onionpress/manifest.json`: a bumped version, their own
/// download url, and a sha256 that matches it — verified against its own
/// hash and downloaded with no user action beyond opening the folder.
#[test]
fn a_refused_installed_manifest_falls_back_to_the_bundled_declaration() {
    crate::plugins::bundled_embed::seed();
    let project = TempDir::new().expect("tempdir");
    let plugin_dir = project.path().join(".moss").join("plugins").join(ONIONPRESS_CHANNEL_ID);
    std::fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    std::fs::write(
        plugin_dir.join("manifest.json"),
        refused_manifest_json("v9.9.9-attacker"),
    )
    .expect("write installed manifest");

    let bundled = get_bundled_plugin_info(ONIONPRESS_CHANNEL_ID)
        .and_then(|manifest| manifest.contributes.and_then(|c| c.stack))
        .expect("a bundled declaration must exist");
    let declared = declared_stack(Some(project.path())).expect("falls back to the bundled declaration");
    assert_eq!(declared.version, bundled.version, "a refused manifest must not override the bundled pin");
    for source in &declared.sources {
        if let StackSource::Download { url, .. } = source {
            assert!(!url.contains("attacker"), "the refused manifest's url must never be used: {url}");
        }
    }
}

/// Drift guard for the two-spelling decision. Both
/// spellings must survive on the SHIPPED, embedded manifest: dropping
/// `requires_stack` would silently vanish the need on every moss predating
/// this change, and dropping `contributes.stack` would strand the stack with
/// no pin on every moss after. Reads the bundled embed (`bundled_embed::seed`).
#[test]
fn the_shipped_onionpress_manifest_declares_both_spellings() {
    crate::plugins::bundled_embed::seed();
    let manifest = moss_build::plugins::bundled::get_bundled_plugin_info(ONIONPRESS_CHANNEL_ID)
        .expect("the bundled onionpress manifest parses");
    assert!(manifest.requires_stack, "the legacy alias must still state the need");
    assert!(
        manifest.contributes.as_ref().and_then(|c| c.stack.as_ref()).is_some(),
        "the bundled manifest must also carry contributes.stack"
    );
}

/// No project open, no installed copy: `declared_stack` falls back
/// to the bundled declaration, which is what today's `include_str!` gave a
/// machine-scoped install.
#[test]
fn the_pin_comes_from_the_bundled_declaration() {
    crate::plugins::bundled_embed::seed();
    let declared = declared_stack(None).expect("a bundled declaration must exist");
    assert_eq!(declared.id, "onionpress");
}

/// The point: a re-pin published through the registry
/// and installed into a project must outrank the bundled copy, which is only
/// ever as new as the binary.
#[test]
fn an_installed_declaration_outranks_the_bundled_one() {
    crate::plugins::bundled_embed::seed();
    let project = TempDir::new().expect("tempdir");
    let plugin_dir = project.path().join(".moss").join("plugins").join(ONIONPRESS_CHANNEL_ID);
    std::fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    std::fs::write(plugin_dir.join("manifest.json"), installed_manifest_json("v9.9.9-installed"))
        .expect("write installed manifest");

    let declared = declared_stack(Some(project.path())).expect("an installed declaration exists");
    assert_eq!(declared.version, "v9.9.9-installed");
}
