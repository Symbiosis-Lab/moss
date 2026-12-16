use super::*;
use super::super::project_files::{plugin_file_exists_impl, read_plugin_file_impl, write_project_file_impl};
use tempfile::TempDir;

// ========================================================================
// Plugin sandbox boundaries — driven through the real `*_impl` bodies
// ========================================================================
//
// These call `*_impl` (the functions the engine's host functions and the
// remaining commands share) against a temp project on disk. The pure
// policy is unit-tested in `vault/fs_tests.rs`; what is proved here is
// that the doors a plugin can actually reach are wired to it.

/// The identity secret must not be reachable through project-file access.
/// `readFile(".moss/identity/secret-key")` must not return the raw hex
/// scalar to any plugin: moss holds the key, plugins never see it.
#[tokio::test]
async fn plugins_cannot_read_the_identity_secret() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();
    let secret = "d34db33fd34db33fd34db33fd34db33f";
    let secret_file = temp.path().join(".moss/identity/secret-key");
    fs::create_dir_all(secret_file.parent().unwrap()).unwrap();
    fs::write(&secret_file, secret).unwrap();

    for path in [
        ".moss/identity/secret-key",
        "./.moss/identity/secret-key",
        ".MOSS/identity/secret-key",
        ".moss\\identity\\secret-key",
        ".moss/plugins/other/config.json",
        ".moss/config.toml",
    ] {
        // A known, legitimate plugin identity — proving the fence holds
        // even for a caller that DOES have a shared social-data door,
        // just not to this path.
        let result = read_project_file_impl(&project, Some("matters"), path).await;
        assert!(result.is_err(), "must refuse project-file access to {path}");
        // Belt and braces: whatever the error path does, the scalar itself
        // must never appear in a value handed back to a plugin.
        if let Ok(data) = &result {
            assert!(!data.contains(secret), "leaked the secret via {path}");
        }
    }
}

/// Ordinary content stays readable — the fence must not swallow the
/// legitimate case it exists to protect.
#[tokio::test]
async fn plugins_can_still_read_ordinary_project_files() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();
    fs::create_dir_all(temp.path().join("posts")).unwrap();
    fs::write(temp.path().join("posts/hello.md"), "# Hello").unwrap();

    let got = read_project_file_impl(&project, Some("matters"), "posts/hello.md").await.unwrap();
    assert_eq!(got, "# Hello");
}

/// Writing into `.moss/` would let a plugin grant itself capabilities, so
/// the fence is two-way — and it must not create the file on the way out.
#[tokio::test]
async fn plugins_cannot_write_into_moss_internal_state() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    assert!(
        write_project_file_impl(&project, Some("matters"), ".moss/config.toml", "pwned = true")
            .await
            .is_err()
    );
    assert!(
        !temp.path().join(".moss/config.toml").exists(),
        "a refused write must not have created the file"
    );
}

/// A plugin's own storage is reachable, and round-trips through the
/// commands rather than through `std::fs`.
#[tokio::test]
async fn plugin_storage_round_trips_through_the_commands() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    write_plugin_file_impl(&project, "ipfs", "nested/state.json", "{\"a\":1}")
        .await
        .unwrap();
    assert!(plugin_file_exists_impl(&project, "ipfs", "nested/state.json").await.unwrap());
    assert_eq!(
        read_plugin_file_impl(&project, "ipfs", "nested/state.json").await.unwrap(),
        "{\"a\":1}"
    );
    // The bytes really landed under this plugin's own directory.
    assert!(temp.path().join(".moss/plugins/ipfs/nested/state.json").exists());
}

/// A plugin must not reach a sibling plugin's stored credentials by
/// spelling its own name as a traversal, nor rewrite the manifest its
/// capability grants are read from.
#[tokio::test]
async fn plugin_storage_cannot_escape_or_rewrite_its_manifest() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    for (name, rel) in [
        ("ipfs", "../other/config.json"),
        ("../../etc", "config.json"),
        ("a/b", "config.json"),
        ("ipfs", "manifest.json"),
        ("ipfs", "MANIFEST.JSON"),
    ] {
        assert!(
            write_plugin_file_impl(&project, name, rel, "x").await.is_err(),
            "must refuse plugin={name} path={rel}"
        );
    }
}

/// The one documented exception to the `.moss/` fence: a comment-source
/// plugin's `writeFile`/`readFile` (`write_project_file`/`read_project_file`)
/// round-trips through `.moss/data/social/<its own name>.json`, the shared
/// social-data standard — and lands
/// on disk at the exact path the build reader expects.
/// matters writing matters.json is accepted.
#[tokio::test]
async fn matters_plugin_can_write_and_read_the_shared_social_data_file() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    write_project_file_impl(&project, Some("matters"), ".moss/data/social/matters.json", "{\"schemaVersion\":\"1.1.0\",\"articles\":{}}")
        .await
        .expect("matters writing its own matters.json must be accepted");
    assert_eq!(
        read_project_file_impl(&project, Some("matters"), ".moss/data/social/matters.json").await.unwrap(),
        "{\"schemaVersion\":\"1.1.0\",\"articles\":{}}"
    );
    assert!(
        temp.path().join(".moss/data/social/matters.json").exists(),
        "must land at the path the build reader (MossPaths::social_dir) scans"
    );

    // The older legacy path stays reachable too — the plugin's
    // one-time reconcile needs it to find and migrate a straggler file.
    write_project_file_impl(&project, Some("matters"), ".moss/social/matters.json", "{\"schemaVersion\":\"1.0.0\",\"articles\":{}}")
        .await
        .unwrap();
    assert!(temp.path().join(".moss/social/matters.json").exists());
}

/// The exception is narrow: everything else under `.moss/` stays refused,
/// including a nested path that merely starts with the shared prefix.
#[tokio::test]
async fn shared_social_data_exception_does_not_widen_the_moss_fence() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    for path in [
        ".moss/data/social/nested/matters.json",
        ".moss/identity/secret-key",
        ".moss/plugins/matters/manifest.json",
        ".moss/config.toml",
    ] {
        assert!(
            write_project_file_impl(&project, Some("matters"), path, "x").await.is_err(),
            "must still refuse {path}"
        );
    }
}

/// `review.json` is
/// first-party colophon data (`build/features/review.rs`), not any
/// plugin's file — even the Matters plugin, which does legitimately own
/// `.moss/data/social/matters.json` one directory-entry over, must not be
/// able to overwrite it.
#[tokio::test]
async fn plugin_cannot_write_first_party_review_json() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();
    let review_path = temp.path().join(".moss/data/social/review.json");
    fs::create_dir_all(review_path.parent().unwrap()).unwrap();
    fs::write(&review_path, "{\"colophon\":\"real\"}").unwrap();

    assert!(
        write_project_file_impl(&project, Some("matters"), ".moss/data/social/review.json", "{\"colophon\":\"pwned\"}")
            .await
            .is_err(),
        "a plugin must not be able to overwrite first-party review.json"
    );
    assert_eq!(
        fs::read_to_string(&review_path).unwrap(),
        "{\"colophon\":\"real\"}",
        "the refused write must not have touched the file"
    );
}

/// One plugin must
/// not be able to overwrite a sibling plugin's shared social-data file.
#[tokio::test]
async fn cross_plugin_write_to_anothers_social_data_file_is_refused() {
    let temp = TempDir::new().unwrap();
    let project = temp.path().to_string_lossy().to_string();

    write_project_file_impl(&project, Some("matters"), ".moss/data/social/matters.json", "{\"schemaVersion\":\"1.1.0\",\"articles\":{}}")
        .await
        .unwrap();

    assert!(
        write_project_file_impl(&project, Some("github"), ".moss/data/social/matters.json", "{\"pwned\":true}")
            .await
            .is_err(),
        "github must not be able to write matters's social-data file"
    );
    assert_eq!(
        read_project_file_impl(&project, Some("matters"), ".moss/data/social/matters.json").await.unwrap(),
        "{\"schemaVersion\":\"1.1.0\",\"articles\":{}}",
        "the refused cross-plugin write must not have touched matters's file"
    );
}

// ============================================================================
// Installed Slot Plugin Configs Tests
// ============================================================================

#[test]
fn test_collect_plugin_configs_no_plugins_dir() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    assert!(result.unwrap().is_empty());
}

#[test]
fn test_collect_plugin_configs_empty_plugins_dir() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    fs::create_dir_all(temp_dir.path().join(".moss/plugins")).unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    assert!(result.unwrap().is_empty());
}

#[test]
fn test_collect_plugin_configs_includes_plugin_without_config_schema() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"],
        "config_schema": {
            "api_key": "string",
            "site_id": "string"
        }
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);
    assert_eq!(configs[0].plugin_id, "comment");
    assert_eq!(configs[0].plugin_name, "Comment");
    let keys: Vec<&str> = configs[0].settings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["api_key", "site_id"], "legacy config_schema folds into settings");
}

/// Capability decides what a plugin runs, not whether its settings are
/// reachable. Filtering here is what left every deploy plugin with no
/// settings page — the bug this test exists to keep fixed.
#[test]
fn every_installed_plugin_gets_its_settings_read_whatever_it_does() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    for (name, capability) in [
        ("comment", "process"),
        ("matters", "syndicate"),
        ("github", "deploy"),
    ] {
        let plugin_dir = temp_dir.path().join(".moss/plugins").join(name);
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{"name":"{name}","version":"1.0.0","entry":"main.js",
                     "capabilities":["{capability}"],
                     "config_schema":{{"api_key":"string"}}}}"#
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    }

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    let ids: Vec<&str> = configs.iter().map(|c| c.plugin_id.as_str()).collect();
    assert_eq!(ids, ["comment", "github", "matters"]);
}

/// The settings modal files each plugin by what it contributes, so the page's
/// data carries the manifest's contributions, not only its capabilities.
#[test]
fn a_plugins_contributions_reach_its_settings_data() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    let plugin_dir = temp_dir.path().join(".moss/plugins/booking");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"booking","version":"1.0.0","entry":"main.js",
             "contributes":{"site_settings":{"settings":[{"key":"timezone","type":"string"}]}}}"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    assert!(configs[0].contributions.contains(&"site_settings".to_string()), "{:?}", configs[0].contributions);
}

/// A setting moss's sign-in row asks for is drawn there, so the page's own
/// list leaves it out and the row gets it, with the value already written.
#[test]
fn a_setting_asked_at_sign_in_is_left_off_the_settings_page_and_given_to_the_row() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    let plugin_dir = temp_dir.path().join(".moss/plugins/social");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"social","version":"1.0.0","entry":"main.js",
            "contributes":{"channel":{"login":true,"setup":{"settings":[
                {"key":"server","type":"string","label":"Server","at_sign_in":true},
                {"key":"tag","type":"string","label":"Tag"}]}}}}"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    fs::write(plugin_dir.join("config.toml"), "server = \"example.social\"\n").unwrap();

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    let keys = |fields: &[moss_build::plugins::contributions::Field]| fields.iter().map(|f| f.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&configs[0].settings), ["tag"]);
    assert_eq!(keys(&configs[0].sign_in_asks), ["server"]);
    assert_eq!(configs[0].config_values["server"], "example.social");
}

/// The dropdown's choices ride along with the schema that declares the
/// field, so the settings page never has to ask the plugin a second time.
#[test]
fn an_enum_field_carries_the_values_the_plugin_declared() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/ipfs");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"ipfs","version":"1.0.0","entry":"main.js","capabilities":["deploy"],
            "config_schema":{"provider":"enum"},
            "config_options":{"provider":["pinata","web3storage"]},
            "config_labels":{"provider.web3storage":"web3.storage"}}"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    let provider = &configs[0].settings[0];
    assert_eq!(provider.key, "provider");
    let choices: Vec<(&str, &str)> = provider
        .options
        .iter()
        .map(|o| (o.value.as_str(), o.label.as_str()))
        .collect();
    assert_eq!(
        choices,
        [("pinata", "pinata"), ("web3storage", "web3.storage")],
        "a legacy enum folds into a string field with options, labels from the dotted keys"
    );
}

#[test]
fn test_collect_plugin_configs_reads_config_values() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"],
        "config_schema": {
            "api_key": "string"
        }
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let config_content = r#"api_key = "sk-test-123""#;
    fs::write(plugin_dir.join("config.toml"), config_content).unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);
    assert_eq!(
        configs[0].config_values.get("api_key").and_then(|v| v.as_str()),
        Some("sk-test-123")
    );
}

/// A boolean field the user has never touched must display the manifest's
/// declared `config` default (true), not fall back to false — the settings
/// UI has no separate "defaults" channel, so `config_values` is the only
/// place a declared default can reach the toggle's initial checked state.
#[test]
fn test_collect_plugin_configs_unset_field_uses_manifest_default() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"],
        "config": { "add_link": true },
        "config_schema": { "add_link": "boolean" }
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    // No config.toml / config.json at all — field is completely unset.

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    assert_eq!(
        configs[0].config_values.get("add_link").and_then(|v| v.as_bool()),
        Some(true),
        "unset field should surface the manifest's declared default"
    );
}

/// The detail view's only source for what a plugin may run is this scan,
/// so the manifest's `requires` has to survive the crossing. Both halves
/// are tested where they live (`granted_binaries` in moss-build, the row
/// in plugin-section.test.ts) and neither notices if the wiring between
/// them is dropped.
#[test]
fn test_collect_plugin_configs_carries_the_requires_grants() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    for (name, requires) in [
        ("deploy", r#"["execute_binary:git", "execute_binary:tar"]"#),
        ("legacy", r#"["execute_binary"]"#),
        ("quiet", "[]"),
    ] {
        let plugin_dir = temp_dir.path().join(".moss/plugins").join(name);
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("manifest.json"),
            format!(
                r#"{{"name":"{name}","version":"1.0.0","entry":"main.js","requires":{requires}}}"#
            ),
        )
        .unwrap();
        fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    }

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    let of = |id: &str| {
        configs
            .iter()
            .find(|c| c.plugin_id == id)
            .unwrap_or_else(|| panic!("no config for {id}"))
    };

    assert_eq!(of("deploy").runs_binaries, vec!["git", "tar"]);
    assert!(!of("deploy").runs_any_binary);

    assert!(of("legacy").runs_binaries.is_empty());
    assert!(of("legacy").runs_any_binary);

    assert!(of("quiet").runs_binaries.is_empty());
    assert!(!of("quiet").runs_any_binary);
}

/// An explicit persisted `false` must win over the manifest's declared
/// `true` default — a deliberate user choice is never silently overridden.
#[test]
fn test_collect_plugin_configs_explicit_false_overrides_manifest_default() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"],
        "config": { "add_link": true },
        "config_schema": { "add_link": "boolean" }
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();
    fs::write(plugin_dir.join("config.toml"), "add_link = false").unwrap();

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    assert_eq!(
        configs[0].config_values.get("add_link").and_then(|v| v.as_bool()),
        Some(false),
        "explicit persisted false must override the manifest default"
    );
}

#[test]
fn test_collect_plugin_configs_skips_invalid_manifest() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let bad_dir = temp_dir.path().join(".moss/plugins/bad-plugin");
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join("manifest.json"), "not valid json").unwrap();

    let good_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&good_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"]
    }"#;
    fs::write(good_dir.join("manifest.json"), manifest).unwrap();
    fs::write(good_dir.join("main.js"), "// plugin").unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);
    assert_eq!(configs[0].plugin_id, "comment");
}

#[test]
fn test_collect_plugin_configs_no_config_schema() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/simple-slot");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "simple-slot",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"]
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);
    assert_eq!(configs[0].plugin_id, "simple-slot");
    assert_eq!(configs[0].plugin_name, "Simple Slot");
    assert!(configs[0].settings.is_empty());
    assert!(configs[0].config_values.is_empty());
}

/// The settings page can render a declared credential, so a token typed
/// wrong once can be typed again.
///
/// Before this, `setup.credentials` rendered nowhere: the only secret UI
/// was a `config_schema` field of `type: "secret"`, a separate declaration
/// the publish gate never reads. A user who mistyped a Pinata token was
/// stuck — the gate saw a stored secret and stopped asking.
#[test]
fn a_declared_setup_credential_reaches_the_settings_page() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project_path = tmp.path().to_str().unwrap();
    let plugin_dir = tmp.path().join(".moss/plugins/ipfs");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("manifest.json"),
        r#"{"name":"ipfs","version":"1.0.0","entry":"main.js",
            "config":{"provider":"pinata"},
            "contributes":{"deploy_target":{"setup":{"credentials":[
                {"key":"pinata_jwt","label":"Pinata API token",
                 "help_url":"https://example.test/keys","when":{"provider":"pinata"}},
                {"key":"w3_token","label":"web3.storage token",
                 "when":{"provider":"web3storage"}}]}}}}"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let configs = collect_installed_plugin_configs(project_path).unwrap();
    assert_eq!(configs.len(), 1);
    let declared = &configs[0].declared_credentials;
    // Filtered by the plugin's own resolved settings, exactly as the
    // publish gate filters them — a page offering both providers' tokens
    // would ask for one the user has no use for.
    assert_eq!(declared.len(), 1);
    assert_eq!(declared[0].key, "pinata_jwt");
    assert_eq!(declared[0].label, "Pinata API token");
    assert_eq!(declared[0].help_url.as_deref(), Some("https://example.test/keys"));
}

#[test]
fn test_collect_plugin_configs_populates_ui_metadata() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/comment");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "comment",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"],
        "config_schema": {
            "enabled": "boolean"
        },
        "display_name": "Comments",
        "config_labels": {
            "enabled": "Enable Comments"
        },
        "config_descriptions": {
            "enabled": "Show a comment section on every article page"
        },
        "config_placeholders": {
            "api_key": "Enter your API key here"
        }
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);

    let config = &configs[0];
    assert_eq!(config.plugin_name, "Comments");
    let enabled = config.settings.iter().find(|f| f.key == "enabled").unwrap();
    assert_eq!(enabled.label, "Enable Comments");
    assert_eq!(
        enabled.description.as_deref(),
        Some("Show a comment section on every article page")
    );
    // A placeholder for a key `config_schema` never declared folds nowhere.
    assert!(!config.settings.iter().any(|f| f.key == "api_key"));
}

#[test]
fn test_collect_plugin_configs_display_name_fallback() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let plugin_dir = temp_dir.path().join(".moss/plugins/my-plain-plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = r#"{
        "name": "my-plain-plugin",
        "version": "1.0.0",
        "entry": "main.js",
        "capabilities": ["process"]
    }"#;
    fs::write(plugin_dir.join("manifest.json"), manifest).unwrap();
    fs::write(plugin_dir.join("main.js"), "// plugin").unwrap();

    let result = collect_installed_plugin_configs(project_path);
    assert!(result.is_ok());
    let configs = result.unwrap();
    assert_eq!(configs.len(), 1);

    assert_eq!(configs[0].plugin_name, "My Plain Plugin");
    assert!(configs[0].settings.is_empty());
}
