//! `[channels.email] provider` in `.moss/config.toml` reaches the host as
//! `subscribe.newsletter` of `_moss/commerce.json`.

use std::fs;
use std::path::Path;

use moss_build::build::{BuildTrigger, PipelineConfig, PluginMode};
use moss_build::moss_paths::MossPaths;

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A newsletter service plugin's manifest, as Settings › Newsletter services installs it.
const SERVICE: &str = r#"{"name":"sendgrid","version":"0.1.0","contributes":{
    "account":{"kind":"key","url":"https://mail.example/keys","prefix":"SG.","length":69},
    "provider":[{"part":"newsletter","needs":"Full Access",
    "newsletter":{"steps":["Open the keys page","Copy the key and paste it here"]}}]}}"#;

/// Builds a hosted site with a subscribe form, and `.moss/plugins/sendgrid/`
/// holding `plugin` when given, and returns its `commerce.json`.
fn commerce(email_channel: &str, plugin: Option<&str>) -> serde_json::Value {
    commerce_of("# 訂閱\n\n:::subscribe\n- 電郵 * {type=email}\n- 稱呼 *\n:::\n", email_channel, plugin)
}

fn commerce_of(subscribe_page: &str, email_channel: &str, plugin: Option<&str>) -> serde_json::Value {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    if let Some(manifest) = plugin {
        write(root, ".moss/plugins/sendgrid/manifest.json", manifest);
    }
    write(root, "subscribe.md", subscribe_page);
    build(root, email_channel)
}

fn build(root: &Path, email_channel: &str) -> serde_json::Value {
    write(root, ".moss/config.toml", &format!("schema_version = 7\n\n[site]\nlang = \"zh-Hant\"\n\n{email_channel}"));
    write(root, ".moss/state.toml", "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n");
    write(root, "index.md", "# 首頁\n");
    let turn = crate::site::turn();
    let result = tokio::runtime::Runtime::new().unwrap().block_on(crate::site::run(&turn, PipelineConfig {
        root: moss_build::vault_root::VaultRoot::resolve(root),
        progress: moss_build::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: moss_build::cli::host::cli_host_ports(&moss_build::system::folder_session::FolderSession::new(std::path::PathBuf::from(root.to_str().unwrap()))),
        trigger: BuildTrigger::Full,
        reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
    assert!(result.is_ok(), "build failed: {result:?}");
    let raw = fs::read_to_string(MossPaths::new(root).current_ptr().join("_moss/commerce.json")).expect("commerce.json is written");
    serde_json::from_str(&raw).unwrap()
}

/// A page with a subscribe form that asks questions and a request form: the
/// request form is the only entry in `forms`, and the subscribe's questions are
/// only in `subscribe.fields`.
#[test]
fn a_subscribe_form_beside_a_request_form_is_not_listed_as_one() {
    let page = "# Mitmachen\n\n:::subscribe\n- Name *\n- Email * {type=email}\n:::\n\n:::form {#meldung next=/danke/}\n- Hinweis * {type=textarea}\n:::\n";
    let v = commerce_of(page, "", None);
    let forms: Vec<&String> = v["forms"].as_object().unwrap().keys().collect();
    assert_eq!(forms, ["meldung"], "{v}");
    let asked: Vec<_> = v["subscribe"]["fields"][""].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(asked, ["name"], "{v}");
}

#[test]
fn the_service_is_published_beside_the_questions() {
    let v = commerce("[channels.email]\nprovider = \"sendgrid\"\n", Some(SERVICE));
    assert!(v["subscribe"].get("audience").is_none());
    assert_eq!(v["subscribe"]["newsletter"], serde_json::json!({"provider": "sendgrid"}));
    assert!(v["subscribe"]["fields"][""].is_array(), "{v}");
}

#[test]
fn a_service_that_is_not_a_name_is_left_out_and_the_build_goes_on() {
    let v = commerce("[channels.email]\nprovider = 3\n", Some(SERVICE));
    assert!(v["subscribe"].get("audience").is_none());
    assert!(v["subscribe"].get("newsletter").is_none(), "{v}");
    assert!(v["subscribe"]["fields"][""].is_array(), "the questions are still published: {v}");
}

#[test]
fn a_service_no_installed_plugin_provides_is_left_out() {
    let not_a_service = r#"{"name":"sendgrid","version":"0.1.0","entry":"index.js"}"#;
    for plugin in [None, Some(not_a_service)] {
        let v = commerce("[channels.email]\nprovider = \"sendgrid\"\n", plugin);
        assert!(v["subscribe"].get("newsletter").is_none(), "{plugin:?}: {v}");
        assert!(v["subscribe"]["fields"][""].is_array(), "{v}");
    }
}

#[test]
fn imported_channel_tracks_edition_provider_and_removal_without_a_signup_form() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let channel = "[channels.email]\ndefault_footer = false\n";
    let expected = serde_json::json!({"scope": "", "channel": "email"});
    let initial = build(root, channel);
    assert_eq!(initial["subscribe"]["audience"], expected);
    assert!(initial["subscribe"].get("fields").is_none());
    let home = || fs::read_to_string(MossPaths::new(root).current_ptr().join("index.html")).unwrap();
    assert!(!home().contains("class=\"moss-subscribe-form\""));
    assert!(build(root, "")["subscribe"].get("audience").is_none());
    assert_eq!(build(root, channel)["subscribe"]["audience"], expected);
    let blank = build(root, "[channels.email]\nprovider = \"  \"\n");
    assert_eq!(blank["subscribe"]["audience"], expected);
    for invalid in ["[channels]\nemail = false\n", "[channels.email]\n[services.email]\nprovider = \"other\"\n"] {
        assert!(build(root, invalid)["subscribe"].get("audience").is_none());
        assert_eq!(build(root, channel)["subscribe"]["audience"], expected);
    }
    write(root, "en/article.md", "# Snow\n");
    assert!(build(root, channel)["subscribe"].get("audience").is_none());
    fs::remove_file(root.join("en/article.md")).unwrap();
    write(root, ".moss/plugins/sendgrid/manifest.json", SERVICE);
    let external = build(root, "[channels.email]\nprovider = \"sendgrid\"\n");
    assert!(external["subscribe"].get("audience").is_none());
    assert!(external["subscribe"]["newsletter"].is_object());
    assert!(home().contains("class=\"moss-subscribe-form\""));
    write(root, "subscribe.md", "# Join\n\n:::subscribe\n- Email * {type=email}\n- Name *\n:::\n");
    let authored = build(root, channel);
    assert_eq!(authored["subscribe"]["audience"], expected);
    assert!(authored["subscribe"]["fields"][""].is_array());
    assert!(!home().contains("class=\"moss-subscribe-form\""));
}
