use super::*;
use crate::identity::Identity;

const KEY: &str = "mk_123456789";

/// A folder whose `[channels.email]` holds a reply-to and `line`, with a
/// newsletter provider plugin named `mailer` installed.
fn folder(line: &str) -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    std::fs::write(tmp.path().join(".moss/config.toml"), format!("[channels.email]\nreply_to = \"me@example.com\"\n{line}")).unwrap();
    let plugin = crate::plugins::plugin_dir(tmp.path().to_str().unwrap(), "mailer");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = serde_json::json!({"name":"mailer","version":"1.0.0","contributes":{
        "account":{"kind":"key","env":"MAILER_KEY","url":"https://mailer.example/keys","prefix":"mk_","length":12},
        "provider":[{"part":"newsletter","needs":"Admin","newsletter":{"steps":["Paste it here"]}}]}});
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
    tmp
}

fn path(tmp: &tempfile::TempDir) -> String {
    tmp.path().to_string_lossy().into_owned()
}

fn config(tmp: &tempfile::TempDir) -> String {
    std::fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap()
}

/// A seta answering `method route` once with `status` and `body`, and the
/// mock to assert it was or was not reached.
async fn seta(method: &str, route: &str, status: usize, body: &str) -> (mockito::ServerGuard, mockito::Mock, MossSetaClient) {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock(method, format!("/api/sites/site-1/newsletter{route}").as_str())
        .with_status(status)
        .with_header("content-type", "application/json")
        .with_body(body)
        .create_async()
        .await;
    let client = MossSetaClient::with_identity_and_url(&Identity::generate().unwrap(), &server.url());
    (server, mock, client)
}

const CONNECTED: &str = r#"{"account":"news@example.com","list":{"id":"l1","name":"Readers","count":2},"keyLeft":null,"replacedKeyLeft":null,"senders":[],"sender":null}"#;

fn connect(provider: Option<&str>, list: Option<ListPick>) -> Connect {
    Connect { provider: provider.map(str::to_string), list }
}

#[tokio::test]
async fn the_provider_is_written_only_after_the_service_takes_the_key() {
    let tmp = folder("");
    let (_s, refused_mock, client) = seta("POST", "/connect", 422, r#"{"refused":"auth"}"#).await;
    let refused = connect_flow(&client, "site-1", &path(&tmp), connect(Some("mailer"), Some(ListPick::Id("l1".into()))), |_| Ok(KEY.into()), true).await;
    refused_mock.assert_async().await;
    assert_eq!(refused.code, 3, "{}", refused.out);
    assert_eq!(refused.out.trim(), r#"{"kind":"refused","refused":"auth"}"#);
    assert!(!config(&tmp).contains("provider"), "{}", config(&tmp));

    let (_s, ok_mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let done = connect_flow(&client, "site-1", &path(&tmp), connect(Some("mailer"), Some(ListPick::Id("l1".into()))), |_| Ok(KEY.into()), true).await;
    ok_mock.assert_async().await;
    assert_eq!(done.code, 0, "{}", done.out);
    let written = config(&tmp);
    assert!(written.contains("provider = \"mailer\"") && written.contains("reply_to"), "{written}");
}

/// `connect_flow` against a seta that connects and then answers the status with `status`.
async fn connect_with_status(status: &str) -> Outcome {
    let tmp = folder("");
    let (mut server, _mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let _status = server
        .mock("GET", "/api/sites/site-1/newsletter/status")
        .with_header("content-type", "application/json")
        .with_body(status)
        .create_async()
        .await;
    connect_flow(&client, "site-1", &path(&tmp), connect(Some("mailer"), Some(ListPick::Id("l1".into()))), |_| Ok(KEY.into()), false).await
}

#[tokio::test]
async fn connecting_the_newsletter_says_how_many_the_service_has() {
    let out = connect_with_status(r#"{"connection":null,"counts":{"waiting":0},"held":2,"going":400,"failed":10}"#).await;
    assert!(out.out.contains("mailer has 400 of 412 subscribers; 10 could not be added\n"), "{}", out.out);
}

#[tokio::test]
async fn a_status_without_the_counts_prints_no_carry_line() {
    let out = connect_with_status(r#"{"connection":null,"counts":{"waiting":0,"failed":3}}"#).await;
    assert_eq!(out.out, "connected: news@example.com sends to Readers\n");
}

#[tokio::test]
async fn the_json_connect_answer_carries_carried_and_kept() {
    let tmp = folder("");
    let (mut server, _mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let _status = server.mock("GET", "/api/sites/site-1/newsletter/status").with_body(r#"{"connection":null,"counts":{"waiting":0},"held":0,"going":3,"failed":0}"#).create_async().await;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(Some("mailer"), Some(ListPick::Id("l1".into()))), |_| Ok(KEY.into()), true).await;
    let json: serde_json::Value = serde_json::from_str(&out.out).unwrap();
    assert_eq!(json["carried"], "mailer has 3 of 3 subscribers");
    assert_eq!(json["kept"], serde_json::Value::Null);
}

#[tokio::test]
async fn a_key_of_the_wrong_shape_is_refused_before_any_request() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(None, None), |_| Ok("SG.notmailer".into()), false).await;
    assert_eq!(out.code, 1);
    assert!(out.err.contains("not a mailer key"), "{}", out.err);
    mock.expect(0).assert_async().await;
}

#[tokio::test]
async fn the_key_reader_is_asked_with_the_part_s_credential() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, _mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let mut asked = None;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(None, Some(ListPick::Id("l1".into()))), |c| {
        asked = c.env.clone();
        Err("no key".into())
    }, false).await;
    assert_eq!((out.code, asked.as_deref()), (1, Some("MAILER_KEY")));
}

#[tokio::test]
async fn a_second_provider_is_refused_naming_both() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, mock, client) = seta("POST", "/connect", 200, CONNECTED).await;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(Some("other"), None), |_| Ok(KEY.into()), false).await;
    assert_eq!(out.code, 1);
    assert!(out.err.contains("mailer") && out.err.contains("other"), "{}", out.err);
    mock.expect(0).assert_async().await;
}

#[tokio::test]
async fn without_a_list_the_lists_are_printed_and_nothing_is_written() {
    let tmp = folder("");
    let (_s, _mock, client) = seta("POST", "/connect", 200, r#"{"account":"news@example.com","lists":[{"id":"l1","name":"Readers","count":2}]}"#).await;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(Some("mailer"), None), |_| Ok(KEY.into()), true).await;
    assert_eq!(out.code, 2, "{}", out.out);
    let v: serde_json::Value = serde_json::from_str(&out.out).unwrap();
    assert_eq!((v["kind"].as_str(), v["lists"][0]["id"].as_str()), (Some("lists"), Some("l1")));
    assert!(!config(&tmp).contains("provider"));
}

#[tokio::test]
async fn status_is_one_object_keyed_by_part() {
    let tmp = folder("provider = \"mailer\"\n");
    let body = r#"{"connection":{"state":"connected","pausedFor":null,"fromMoss":null,"sender":null,"senders":[],
        "canSend":true,"account":"news@example.com","list":"Readers"},"counts":{"waiting":0}}"#;
    crate::vault::config::save_analytics_service(&path(&tmp), "mailer", "s1").unwrap();
    let (_s, _mock, client) = seta("GET", "/status", 200, body).await;
    let out = status_flow(&client, "site-1", &path(&tmp), true).await;
    assert_eq!(out.code, 0, "{}", out.out);
    let v: serde_json::Value = serde_json::from_str(&out.out).unwrap();
    assert_eq!(v["analytics"], serde_json::json!({ "provider": "mailer", "site_id": "s1" }));
    let n = &v["newsletter"];
    assert_eq!((n["provider"].as_str(), n["installed"].as_bool(), n["connected"].as_bool()), (Some("mailer"), Some(true), Some(true)));
    let a = &v["accounts"][0];
    assert_eq!((a["plugin"].as_str(), a["sign_in"].as_str(), a["parts"][0]["needs"].as_str()), (Some("mailer"), Some("key"), Some("Admin")));
}

#[test]
fn the_check_reports_each_account_s_parts_and_costs() {
    let tmp = folder("provider = \"mailer\"\n");
    let plugin = crate::plugins::plugin_dir(&path(&tmp), "cloud");
    std::fs::create_dir_all(&plugin).unwrap();
    let manifest = serde_json::json!({"name":"cloud","version":"1.0.0","entry":"main.js","contributes":{
        "account":{"kind":"key","url":"https://cloud.example/tokens","prefix":"ck_","length":40},
        "deploy_target":{},
        "provider":[{"part":"newsletter","needs":"Mail send","newsletter":{"steps":["s"]},
            "costs":[{"action":"send","amount":"0.25","unit":"USD","price_url":"https://cloud.example/pricing"}]}]}});
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("main.js"), "").unwrap();

    let accounts = accounts(&path(&tmp)).unwrap();
    let cloud = accounts.iter().find(|a| a.plugin == "cloud").unwrap();
    assert_eq!(cloud.row(), "cloud: one key sign-in for newsletter, host\n");
    let cloud = serde_json::to_value(cloud).unwrap();
    assert_eq!(cloud["sign_in"], "key");
    let parts: Vec<_> = cloud["parts"].as_array().unwrap().iter().map(|p| p["part"].as_str().unwrap()).collect();
    assert_eq!(parts, ["newsletter", "host"]);
    assert_eq!(cloud["parts"][0]["costs"][0]["amount"], "0.25");
}

#[tokio::test]
async fn status_of_a_provider_not_connected_exits_3() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, _mock, client) = seta("GET", "/status", 200, r#"{"connection":null,"counts":{"waiting":4}}"#).await;
    let out = status_flow(&client, "site-1", &path(&tmp), false).await;
    assert_eq!(out.code, 3);
    assert!(out.out.contains("mailer (not connected)"), "{}", out.out);
}

#[tokio::test]
async fn disconnect_removes_the_line_only_after_the_service_forgets() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, _mock, client) = seta("DELETE", "/connection", 502, "<html></html>").await;
    assert_eq!(disconnect_flow(&client, "site-1", &path(&tmp), false).await.code, 3);
    assert!(config(&tmp).contains("provider = \"mailer\""));
    let (_s, _mock, client) = seta("DELETE", "/connection", 200, r#"{"removed":true}"#).await;
    assert_eq!(disconnect_flow(&client, "site-1", &path(&tmp), false).await.code, 0);
    let left = config(&tmp);
    assert!(!left.contains("provider") && left.contains("reply_to"), "{left}");
}

#[test]
fn a_part_that_is_not_one_names_the_parts() {
    assert!(part("comments").unwrap_err().contains("newsletter"));
    assert!(parse_connect(&["--list".into(), "a".into(), "--new-list".into(), "b".into()]).is_err());
}

#[tokio::test]
async fn a_refusal_in_text_says_what_to_do() {
    let tmp = folder("provider = \"mailer\"\n");
    let (_s, _mock, client) = seta("POST", "/connect", 422, r#"{"refused":"auth"}"#).await;
    let out = connect_flow(&client, "site-1", &path(&tmp), connect(None, Some(ListPick::Id("l1".into()))), |_| Ok(KEY.into()), false).await;
    assert_eq!(out.out.trim(), "mailer did not accept the key: make a new one at https://mailer.example/keys");
}

/// A folder at example.org with an analytics plugin, `counter`, installed: the
/// `visits-host` fixture under its own name, so its kept token is its own.
fn counted_folder() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    std::fs::write(tmp.path().join(".moss/config.toml"), "[site]\nurl = \"https://example.org/\"\n").unwrap();
    let plugin = crate::plugins::plugin_dir(tmp.path().to_str().unwrap(), "counter");
    std::fs::create_dir_all(&plugin).unwrap();
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/plugins/visits-host/");
    std::fs::copy(format!("{fixture}main.bundle.js"), plugin.join("main.bundle.js")).unwrap();
    let manifest = std::fs::read_to_string(format!("{fixture}manifest.json")).unwrap();
    std::fs::write(plugin.join("manifest.json"), manifest.replace("\"visits-host\"", "\"counter\"")).unwrap();
    tmp
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connecting_analytics_names_the_plugin_and_the_site_s_id() {
    let tmp = counted_folder();
    let key = "k".repeat(40);
    let short = connect_analytics_flow(&path(&tmp), Some("counter".into()), |_| Ok("short".into()), false).await;
    assert_eq!(short.code, 1, "{}", short.err);
    assert!(short.err.contains("not a counter key"), "{}", short.err);
    let done = connect_analytics_flow(&path(&tmp), Some("counter".into()), |_| Ok(key.clone()), true).await;
    assert_eq!(done.code, 0, "{} {}", done.out, done.err);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&done.out).unwrap()["site_id"], "tag-example.org");
    assert!(config(&tmp).contains("provider = \"counter\""), "{}", config(&tmp));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connecting_analytics_says_what_stays_in_the_folder() {
    let tmp = counted_folder();
    let events = tmp.path().join(".moss/data/events.jsonl");
    std::fs::create_dir_all(events.parent().unwrap()).unwrap();
    std::fs::write(&events, "{\"id\":1}\n{\"id\":2,\"kind\":\"engage\"}\n{\"id\":3}\n").unwrap();
    let key = "k".repeat(40);
    let done = connect_analytics_flow(&path(&tmp), Some("counter".into()), |_| Ok(key.clone()), false).await;
    assert!(done.out.contains("Your 2 past visits stay in your folder; Visits host counts from today.\n"), "{}", done.out);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_json_analytics_answer_carries_kept() {
    let tmp = counted_folder();
    let events = tmp.path().join(".moss/data/events.jsonl");
    std::fs::create_dir_all(events.parent().unwrap()).unwrap();
    std::fs::write(&events, "{\"id\":1}\n").unwrap();
    let key = "k".repeat(40);
    let done = connect_analytics_flow(&path(&tmp), Some("counter".into()), |_| Ok(key.clone()), true).await;
    let json: serde_json::Value = serde_json::from_str(&done.out).unwrap();
    assert_eq!(json["kept"], "Your 1 past visit stays in your folder; Visits host counts from today.");
    assert_eq!(json["carried"], serde_json::Value::Null);
}
