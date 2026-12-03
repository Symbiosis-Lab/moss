use super::{https_url, not_own, resolve_action, save_in, NO_LIST, NOT_LISTED};
use moss_build::config::environment::HostingEnvironment;
use moss_build::plugins::contributions::public_data::FillContext;
use moss_build::plugins::types::PluginManifest;
use serde_json::json;
use std::fs;

const MANIFEST: &str = r#"{"name":"shop","version":"1.0.0","contributes":{
  "public_data":{"keys":["endpoint","price"]},
  "site_settings":{
    "settings":[{"key":"price","type":"number","scale":100},{"key":"open","type":"object","fields":[{"key":"mon","type":"array","items":{"type":"string"}}]}],
    "actions":[{"id":"connect","label":"Connect","service":"commerce","method":"POST","path":"/sites/{site}/stripe/onboarding"}]}}}"#;

fn folder() -> (tempfile::TempDir, String) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".moss/plugins/shop");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("manifest.json"), MANIFEST).unwrap();
    fs::write(tmp.path().join(".moss/config.toml"), "schema_version = 6\n").unwrap();
    let path = tmp.path().to_str().unwrap().to_string();
    (tmp, path)
}

fn keys(path: &[&str]) -> Vec<String> {
    path.iter().map(|k| k.to_string()).collect()
}

#[test]
fn the_form_writes_only_paths_the_manifest_draws() {
    let (_tmp, dir) = folder();
    save_in(&dir, "shop", &[(keys(&["price"]), Some(json!(1250))), (keys(&["open", "mon"]), Some(json!(["09:00-17:00"])))]).unwrap();
    let written = fs::read_to_string(std::path::Path::new(&dir).join(".moss/config.toml")).unwrap();
    assert!(written.contains("[services.shop]") && written.contains("price = 1250"), "{written}");
    for undrawn in [&["endpoint"][..], &["enabled"], &[], &["open", "funday"]] {
        assert!(save_in(&dir, "shop", &[(keys(undrawn), Some(json!("x")))]).is_err(), "{undrawn:?}");
    }
    // One undrawn path refuses the whole batch.
    assert!(save_in(&dir, "shop", &[(keys(&["price"]), Some(json!(1))), (keys(&["endpoint"]), Some(json!("x")))]).is_err());
    assert!(fs::read_to_string(std::path::Path::new(&dir).join(".moss/config.toml")).unwrap().contains("price = 1250"));
    assert!(save_in(&dir, "absent", &[(keys(&["price"]), Some(json!(1)))]).is_err());
    let private = json!({"mon": ["09:00-17:00"], "calendar": "https://cal.example/private.ics"});
    assert!(save_in(&dir, "shop", &[(keys(&["open"]), Some(private))]).is_err(), "a key inside a value is checked too");
    assert!(!fs::read_to_string(std::path::Path::new(&dir).join(".moss/config.toml")).unwrap().contains("calendar"));
}

#[test]
fn an_action_is_refused_for_a_plugin_moss_does_not_ship_or_list() {
    let (_tmp, dir) = folder();
    let manifest = PluginManifest::parse(MANIFEST).unwrap();
    let plugin_dir = std::path::Path::new(&dir).join(".moss/plugins/shop");
    let folder = FillContext { environment: HostingEnvironment::Staging, site_id: Some("her-blog".into()) };
    let refusal = |action: &str| resolve_action(&manifest, &plugin_dir, action, &folder).unwrap_err();
    assert!(refusal("delete").contains("no action"));
    assert_eq!(refusal("connect"), NO_LIST, "with no list on this computer, that is what is said");
    assert_eq!(not_own(true), NOT_LISTED);
}

#[test]
fn only_an_https_address_from_the_answer_is_handed_to_the_tab() {
    assert_eq!(https_url(&json!({"url": "https://connect.example/a"})).as_deref(), Some("https://connect.example/a"));
    for bad in [json!({"url": "javascript:alert(1)"}), json!({"url": "http://plain.example"}), json!({"url": 5}), json!({})] {
        assert_eq!(https_url(&bad), None, "{bad}");
    }
}
