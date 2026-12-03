use super::*;

/// A channel on the author's own host, as a manifest declares it.
pub(crate) fn declared() -> serde_json::Value {
    serde_json::json!({
        "address": "https://{host}/edit/{id}",
        "answers": [
            { "on": "load", "method": "GET", "path": "/api/*/articles/{id}", "state": "article.state", "url": "article.url" },
            { "on": "publish", "method": "POST", "path": "/api/publish", "id": "article.id", "draft": "article.from", "state": "article.state", "url": "article.url" }
        ],
        "states": { "draft": ["draft"], "published": ["live"], "scheduled": ["timed"] }
    })
}

const HOST: &str = "ada.social.example";

fn load(state: &str, url: Option<&str>) -> serde_json::Value {
    serde_json::json!({ "method": "GET", "path": "/api/v1/articles/77", "status": 200, "state": state, "url": url })
}

fn press(status: u16, state: &str) -> serde_json::Value {
    serde_json::json!({ "method": "POST", "path": "/api/publish", "status": status, "id": "900", "draft": "77", "state": state, "url": "https://ada.social.example/p/900" })
}

pub(crate) fn recorded() -> serde_json::Value {
    serde_json::json!({
        "id": "77",
        "draft_load": [load("draft", None)],
        "published_load": [load("live", Some("https://ada.social.example/p/77"))],
        "publish": [press(200, "live")],
        "schedule": [press(200, "timed")],
        "refused": [press(422, "live")],
        "edit": [{ "method": "PUT", "path": "/api/articles/900", "status": 200, "state": "live" }]
    })
}

fn in_force(recordings: &serde_json::Value, host: Option<&str>) -> Option<Signals> {
    let plugin = tempfile::tempdir().unwrap();
    std::fs::write(plugin.path().join(RECORDINGS), recordings.to_string()).unwrap();
    let signals: Signals = serde_json::from_value(declared()).unwrap();
    signals.in_force(plugin.path(), host, &["social.example".into()])
}

fn kept(recordings: &serde_json::Value) -> Vec<On> {
    in_force(recordings, Some(HOST)).map(|s| s.answers.iter().map(|a| a.on).collect()).unwrap_or_default()
}

#[test]
fn only_what_the_recordings_prove_is_in_force() {
    assert_eq!(kept(&recorded()), [On::Load, On::Publish]);
    for (key, seen, left) in [
        ("draft_load", serde_json::Value::Null, On::Publish),
        ("published_load", serde_json::Value::Null, On::Publish),
        ("published_load", serde_json::json!([load("live", None)]), On::Publish),
        ("published_load", recorded()["draft_load"].clone(), On::Publish),
        ("schedule", serde_json::json!([press(200, "live")]), On::Load),
        ("refused", serde_json::json!([press(200, "live")]), On::Load),
        ("edit", serde_json::json!([press(200, "live")]), On::Load),
        ("publish", serde_json::Value::Null, On::Load),
    ] {
        let mut recordings = recorded();
        recordings[key] = seen;
        assert_eq!(kept(&recordings), [left], "{key}");
    }
    let signals: Signals = serde_json::from_value(declared()).unwrap();
    assert_eq!(signals.in_force(Path::new("/no/plugin"), Some(HOST), &["social.example".into()]), None, "no recordings");
}

#[test]
fn a_setting_is_put_in_the_editors_address_only_as_a_host() {
    assert_eq!(in_force(&recorded(), Some(HOST)).unwrap().editor(), Some((HOST, "/edit/{id}")));
    for host in [None, Some("ada.social.example/x"), Some("ada.social.example:8443"), Some("https://ada.social.example"), Some("*.social.example"), Some("a@social.example"), Some("social"), Some("ada.other.example")] {
        assert_eq!(in_force(&recorded(), host), None, "{host:?}");
    }
}

fn standing(seen: &[serde_json::Value]) -> String {
    let seen: Vec<Seen> = seen.iter().map(|s| serde_json::from_value(s.clone()).unwrap()).collect();
    in_force(&recorded(), Some(HOST)).unwrap().standing(On::Load, &seen, "77", &["social.example".into()]).to_string()
}

#[test]
fn a_load_is_read_from_one_answer_whole() {
    let live = load("live", Some("https://ada.social.example/p/77"));
    assert_eq!(standing(&[load("draft", None)]), "draft");
    assert_eq!(standing(&[load("timed", None)]), "scheduled");
    assert_eq!(standing(&[live.clone()]), "published");

    let with = |key: &str, value: serde_json::Value| {
        let mut seen = live.clone();
        seen[key] = value;
        standing(&[seen])
    };
    assert_eq!(standing(&[]), "not-seen read=0 named=0 missing=answer");
    assert_eq!(with("method", "POST".into()), "not-seen read=0 named=0 missing=answer");
    assert_eq!(with("path", "/api/v1/articles/770".into()), "not-seen read=1 named=0 missing=id");
    assert_eq!(with("status", 403.into()), "not-seen read=1 named=1 missing=success");
    assert_eq!(with("state", "in_review".into()), "not-seen read=1 named=1 missing=state");
    for url in [serde_json::Value::Null, "http://ada.social.example/p/77".into(), "https://elsewhere.example/p/77".into(), "/p/77".into()] {
        assert_eq!(with("url", url), "not-seen read=1 named=1 missing=url");
    }
    assert_eq!(standing(&[load("draft", None), live]), "not-seen read=2 named=2 missing=agreement");
}

#[test]
fn the_editor_is_known_by_its_host_and_the_drafts_id() {
    let signals = in_force(&recorded(), Some(HOST)).unwrap();
    assert!(signals.is_at("https://ada.social.example/edit/77?from=list", "77"));
    for url in ["https://ada.social.example/edit/770", "https://ada.social.example/edit/77/more", "https://x.ada.social.example/edit/77", "http://ada.social.example/edit/77", "https://ada.social.example:8443/edit/77", "not a url"] {
        assert!(!signals.is_at(url, "77"), "{url}");
    }
}
