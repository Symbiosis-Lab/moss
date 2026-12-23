use super::{https_url, not_own, resolve_action, NO_LIST, NOT_LISTED};
use crate::config::environment::HostingEnvironment;
use crate::plugins::contributions::public_data::FillContext;
use crate::plugins::types::PluginManifest;
use serde_json::json;

const MANIFEST: &str = r#"{"name":"shop","version":"1.0.0","contributes":{
  "site_settings":{"actions":[{"id":"connect","label":"Connect","service":"commerce","method":"POST","path":"/sites/{site}/stripe/onboarding"}]}}}"#;

#[test]
fn an_action_is_refused_for_a_plugin_moss_does_not_ship_or_list() {
    // The registry snapshot is process-wide; action_cli seeds it under this lock.
    let _snapshot = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let plugin_dir = tmp.path().join(".moss/plugins/shop");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::write(plugin_dir.join("manifest.json"), MANIFEST).unwrap();
    let manifest = PluginManifest::parse(MANIFEST).unwrap();
    let folder = FillContext { environment: HostingEnvironment::Staging, site_id: Some("her-blog".into()) };
    let refusal = |action: &str| resolve_action(&manifest, &plugin_dir, action, &folder).unwrap_err();
    assert!(refusal("delete").contains("no action"));
    assert_eq!(refusal("connect"), NO_LIST, "with no list on this computer, that is what is said");
    assert_eq!(not_own(true), NOT_LISTED);
}

#[test]
fn only_an_https_address_from_the_answer_is_handed_on() {
    assert_eq!(https_url(&json!({"url": "https://connect.example/a"})).as_deref(), Some("https://connect.example/a"));
    for bad in [json!({"url": "javascript:alert(1)"}), json!({"url": "http://plain.example"}), json!({"url": 5}), json!({})] {
        assert_eq!(https_url(&bad), None, "{bad}");
    }
}

#[tokio::test]
async fn the_call_is_signed_with_the_identity_and_answers_what_the_service_said() {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("POST", "/sites/her-blog/stripe/onboarding")
        .match_header("authorization", mockito::Matcher::Any)
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"url":"https://connect.example/her-blog"}"#)
        .create_async()
        .await;
    let identity = crate::identity::Identity::generate().unwrap();
    let answer = super::send(&identity, &server.url(), "/sites/her-blog/stripe/onboarding", "POST").await.unwrap();
    mock.assert_async().await;
    assert_eq!(https_url(&answer).as_deref(), Some("https://connect.example/her-blog"));
}
