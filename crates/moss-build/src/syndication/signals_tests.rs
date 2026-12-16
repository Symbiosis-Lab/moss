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

pub(crate) fn press(status: u16, state: &str) -> serde_json::Value {
    serde_json::json!({ "method": "POST", "path": "/api/publish", "status": status, "id": "900", "draft": "77", "state": state, "url": "https://ada.social.example/p/900" })
}

pub(crate) fn recorded() -> serde_json::Value {
    serde_json::json!({
        "id": "77",
        "draft_load": [load("draft", None)],
        "published_load": [load("live", Some("https://ada.social.example/p/77"))],
        "publish": [press(200, "live")],
        "schedule": [press(200, "timed")],
        "refused": [press(422, "live")]
    })
}

fn in_force(recordings: &serde_json::Value, host: Option<&str>) -> Option<Signals> {
    in_force_of(&declared(), recordings, host)
}

fn in_force_of(declared: &serde_json::Value, recordings: &serde_json::Value, host: Option<&str>) -> Option<Signals> {
    let plugin = tempfile::tempdir().unwrap();
    std::fs::write(plugin.path().join(RECORDINGS), recordings.to_string()).unwrap();
    let signals: Signals = serde_json::from_value(declared.clone()).unwrap();
    signals.in_force(plugin.path(), host, &["social.example".into()])
}

fn kept(recordings: &serde_json::Value) -> Vec<On> {
    in_force(recordings, Some(HOST)).map(|s| s.answers.iter().map(|a| a.on).collect()).unwrap_or_default()
}

#[test]
fn only_what_the_recordings_prove_is_in_force() {
    assert_eq!(kept(&recorded()), [On::Load, On::Publish]);
    for (key, seen, left) in [
        ("draft_load", serde_json::Value::Null, None),
        ("published_load", serde_json::Value::Null, None),
        ("published_load", serde_json::json!([load("live", None)]), None),
        ("published_load", recorded()["draft_load"].clone(), None),
        ("schedule", serde_json::json!([press(200, "live")]), Some(On::Load)),
        ("refused", serde_json::json!([press(200, "live")]), Some(On::Load)),
        ("refused", serde_json::json!([]), Some(On::Load)),
        ("publish", serde_json::Value::Null, Some(On::Load)),
    ] {
        let mut recordings = recorded();
        recordings[key] = seen;
        assert_eq!(kept(&recordings), Vec::from_iter(left), "{key}");
    }
    let signals: Signals = serde_json::from_value(declared()).unwrap();
    let bare = signals.in_force(Path::new("/no/plugin"), Some(HOST), &["social.example".into()]).expect("the address stands alone");
    assert!(bare.answers.is_empty(), "no recordings, no answers");
}

fn sent(path: &str, status: u16, draft: &str) -> serde_json::Value {
    serde_json::json!({ "method": "POST", "path": path, "status": status, "draft": draft, "state": "live", "url": "https://ada.social.example/edit/77" })
}

/// A network whose publish call to `path` answers with no body to read, so the request,
/// with the draft's id in it and a 2xx status, is the whole answer; its editor saves
/// the draft to `save`. The declaration and its recordings.
fn by_request(path: &str, save: &str) -> (serde_json::Value, serde_json::Value) {
    let mut declared = declared();
    declared["answers"][1] = serde_json::json!({ "on": "publish", "method": "POST", "path": path, "request": true, "state": "live" });
    let mut recordings = recorded();
    recordings["publish"] = serde_json::json!([sent(path, 200, "77")]);
    recordings["schedule"] = serde_json::json!([sent("/api/schedule", 200, "77")]);
    recordings["refused"] = serde_json::json!([sent(path, 422, "77")]);
    recordings["save"] = serde_json::json!([sent(save, 200, "77")]);
    (declared, recordings)
}

fn reads_presses(declared: &serde_json::Value, recordings: &serde_json::Value) -> bool {
    in_force_of(declared, recordings, Some(HOST)).is_some_and(|s| s.reads(On::Publish))
}

#[test]
fn a_press_the_network_answers_without_a_body_is_read_from_its_request() {
    let (declared, recordings) = by_request("/api/publish-article", "/api/drafts");
    let signals = in_force_of(&declared, &recordings, Some(HOST)).expect("a recorded press by request is in force");
    assert!(signals.reads(On::Publish));
    let standing = |seen: serde_json::Value| {
        let seen: Seen = serde_json::from_value(seen).unwrap();
        signals.standing(On::Publish, &[seen], "77", &["social.example".into()], true).is_out()
    };
    assert!(standing(sent("/api/publish-article", 200, "77")), "a 2xx on this draft is a press");
    assert!(!standing(sent("/api/publish-article", 500, "77")), "a failed request is not");
    assert!(!standing(sent("/api/publish-article", 200, "78")), "another draft's request is not");
}

#[test]
fn a_request_is_read_as_a_press_only_where_the_editors_other_requests_are_not() {
    let (declared, recordings) = by_request("/api/publish-article", "/api/drafts");
    assert!(reads_presses(&declared, &recordings), "a path only a press uses");
    for key in ["save", "schedule", "refused"] {
        for none in [serde_json::Value::Null, serde_json::json!([])] {
            let mut recordings = recordings.clone();
            recordings[key] = none;
            assert!(reads_presses(&declared, &recordings), "no {key} recording: a declared request stays, as a hint: {}", recordings[key]);
        }
    }
    let (declared, recordings) = by_request("/api/graphql", "/api/graphql");
    assert!(reads_presses(&declared, &recordings), "the same path as a save: still only a hint");
    let (declared, mut recordings) = by_request("/api/graphql", "/api/drafts");
    recordings["schedule"] = serde_json::json!([sent("/api/graphql", 200, "77")]);
    assert!(reads_presses(&declared, &recordings), "a schedule goes to the same path: still only a hint");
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
    in_force(&recorded(), Some(HOST)).unwrap().standing(On::Load, &seen, "77", &["social.example".into()], true).to_string()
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
    assert_eq!(signals.draft_at("https://ada.social.example/edit/77?from=list").as_deref(), Some("77"));
    for url in ["https://ada.social.example/edit/770", "https://ada.social.example/edit/77/more", "https://x.ada.social.example/edit/77", "http://ada.social.example/edit/77", "https://ada.social.example:8443/edit/77", "not a url"] {
        assert_ne!(signals.draft_at(url).as_deref(), Some("77"), "{url}");
    }
}

/// A network whose answer is a list of records, each naming itself by a longer
/// id, with only the last part of an article's address.
#[test]
fn an_answer_that_lists_records_is_read_by_the_drafts_own() {
    let record = |id: &str, state: &str, url: &str| serde_json::json!({ "method": "GET", "path": "/api/records", "status": 200, "id": id, "state": state, "url": url });
    let read = |id_as: &str, url_as: &str, seen: &[serde_json::Value]| {
        let plugin = tempfile::tempdir().unwrap();
        std::fs::write(plugin.path().join(RECORDINGS), serde_json::json!({
            "id": "77", "draft_load": [record("urn:article:77", "DRAFT", "")], "published_load": [record("urn:article:77", "LIVE", "a-title-x1")],
        }).to_string()).unwrap();
        let signals: Signals = serde_json::from_value(serde_json::json!({
            "address": "https://social.example/edit/{id}",
            "answers": [{ "on": "load", "method": "GET", "path": "/api/records", "id": "included.*.urn", "id_as": id_as, "state": "included.*.state", "url": "included.*.slug", "url_as": url_as }],
            "states": { "draft": ["DRAFT"], "published": ["LIVE"] }
        })).unwrap();
        let seen: Vec<Seen> = seen.iter().map(|s| serde_json::from_value(s.clone()).unwrap()).collect();
        signals.in_force(plugin.path(), None, &["social.example".into()]).map(|s| s.standing(On::Load, &seen, "77", &["social.example".into()], true))
    };
    const ID: &str = "urn:article:{id}";
    const URL: &str = "https://social.example/p/{url}/";
    let said = |seen: &[serde_json::Value]| read(ID, URL, seen).unwrap();
    let other = record("urn:article:78", "LIVE", "another-x2");
    assert_eq!(said(&[other.clone(), record("urn:article:77", "DRAFT", "")]), Standing::Draft);
    assert_eq!(said(&[record("urn:article:77", "LIVE", "a-title-x1"), other.clone()]), Standing::Published { url: "https://social.example/p/a-title-x1/".into() });
    for seen in [vec![other], vec![record("77", "DRAFT", "")], vec![record("urn:author:77", "DRAFT", "")]] {
        assert!(matches!(said(&seen), Standing::NotSeen { named: 0, .. }), "no answer names this draft: {seen:?}");
    }
    for seen in [
        vec![record("urn:article:77", "DRAFT", ""), record("urn:article:77", "LIVE", "a-title-x1")],
        vec![record("urn:article:77", "LIVE", "")],
        vec![record("urn:article:77", "LIVE", "../../elsewhere")],
        vec![record("urn:article:77", "LIVE", "a?b")],
    ] {
        assert!(matches!(said(&seen), Standing::NotSeen { .. }), "{seen:?}");
    }
    for (id_as, url_as) in [("urn:article:", URL), ("urn:article:{id}:{id}", URL), (ID, "https://social.example/p/"), (ID, "https://elsewhere.example/{url}"), (ID, "https://{url}/")] {
        assert!(matches!(read(id_as, url_as, &[]), None | Some(Standing::NotSeen { read: 0, .. })), "{id_as} {url_as}");
    }
}

#[test]
fn a_press_is_read_for_the_one_draft_the_filled_document_showed() {
    let at = |path: &str| format!("https://{HOST}/{path}");
    let published: Seen = serde_json::from_value(press(200, "live")).unwrap();
    for (filled, then, draft) in [
        ("new", &[][..], None),
        ("new", &["new", "edit/77"], Some("77")),
        ("new", &["edit/77", "p/77"], Some("77")),
        ("edit/77", &["edit/77"], Some("77")),
        ("edit/77", &["edit/78"], None),
        ("edit/77", &["edit/78", "edit/77"], None),
        ("new", &["edit/78", "edit/77", "edit/77"], None),
    ] {
        let mut channel = CopyChannel::default();
        (channel.spec.signals, channel.domains) = (in_force(&recorded(), Some(HOST)), vec!["social.example".into()]);
        let mut check = PressCheck::of(&CopyRecord::due("page-a", "social", "post.md", "post/"), &channel).unwrap();
        check.seen_at(&at("edit/77"));
        assert!(check.pressed(&published).is_none(), "an answer before the fill");
        check.filled_at(&at(filled));
        then.iter().for_each(|path| check.seen_at(&at(path)));
        assert_eq!(check.draft().map(|(id, _)| id.as_str()), draft, "{filled} {then:?}");
        assert_eq!(check.pressed(&published).is_some(), draft.is_some(), "{filled} {then:?}");
        check.filled_at(&at("edit/77"));
        assert!(check.pressed(&published).is_some(), "filled again after {then:?}");
    }
}

/// A channel that declares only where its editor is: no recordings, no answers.
#[test]
fn an_address_alone_stands_and_tells_the_filled_draft() {
    let plugin = tempfile::tempdir().unwrap();
    let signals: Signals = serde_json::from_value(serde_json::json!({ "address": "https://{host}/edit/{id}" })).unwrap();
    let signals = signals.in_force(plugin.path(), Some(HOST), &["social.example".into()]).expect("the address stands without answers");
    assert!(signals.answers.is_empty());
    let mut channel = CopyChannel::default();
    (channel.spec.signals, channel.domains) = (Some(signals), vec!["social.example".into()]);
    let mut check = PressCheck::of(&CopyRecord::due("page-a", "social", "post.md", "post/"), &channel).unwrap();
    check.filled_at(&format!("https://{HOST}/edit/77"));
    assert_eq!(check.draft().map(|(id, _)| id.as_str()), Some("77"));
}

/// X reads no draft's load: its reply to the press names the draft and says "published", and the
/// address is its post's.
mod x_shape {
    use super::*;

    const DRAFT: &str = "1900000000000000001";
    pub const POST: &str = "1900000000000000002";

    pub fn declared() -> serde_json::Value {
        serde_json::json!({
            "address": "https://x.com/compose/articles/edit/{id}",
            "answers": [{
                "on": "publish", "method": "POST", "path": "/i/api/graphql/*/ArticleEntityPublish",
                "draft": "data.*.article_entity_results.result.rest_id",
                "state": "data.*.article_entity_results.result.lifecycle_state.lifecycle",
                "url": "data.*.article_entity_results.result.metadata.tweet_results.result.rest_id",
                "url_as": "https://x.com/i/status/{url}"
            }],
            "states": { "draft": ["Draft"], "published": ["Published"] }
        })
    }

    pub fn answer(status: u16, state: &str) -> serde_json::Value {
        serde_json::json!({ "method": "POST", "path": "/i/api/graphql/abc-12_x/ArticleEntityPublish", "status": status, "draft": DRAFT, "state": state, "url": POST })
    }

    pub fn check(recordings: &serde_json::Value) -> Option<PressCheck> {
        let plugin = tempfile::tempdir().unwrap();
        std::fs::write(plugin.path().join(RECORDINGS), recordings.to_string()).unwrap();
        let signals: Signals = serde_json::from_value(declared()).unwrap();
        let mut channel = CopyChannel::default();
        (channel.spec.signals, channel.domains) = (signals.in_force(plugin.path(), None, &["x.com".into()]), vec!["x.com".into()]);
        let mut check = PressCheck::of(&CopyRecord::due("page-a", "xcom", "post.md", "post/"), &channel)?;
        check.filled_at(&format!("https://x.com/compose/articles/edit/{DRAFT}"));
        Some(check)
    }

    pub fn recorded() -> serde_json::Value {
        serde_json::json!({ "id": DRAFT, "publish": [answer(200, "Published")], "refused": [answer(403, "Published")] })
    }
}

#[test]
fn a_network_that_reads_no_load_counts_the_reply_to_its_press() {
    let seen = |status, state| serde_json::from_value::<Seen>(x_shape::answer(status, state)).unwrap();
    let check = x_shape::check(&x_shape::recorded()).unwrap();
    assert_eq!(check.pressed(&seen(200, "Published")), Some(Standing::Published { url: "https://x.com/i/status/1900000000000000002".into() }));
    assert_eq!(check.pressed(&seen(200, "PUBLISHED")), Some(Standing::Published { url: "https://x.com/i/status/1900000000000000002".into() }), "either case");
    assert_eq!(check.pressed(&seen(200, "Draft")), None, "a save says draft");
    assert_eq!(check.pressed(&seen(403, "Published")), None, "a refused press");
    let mut other = seen(200, "Published");
    other.draft = Some("1900000000000000009".into());
    assert_eq!(check.pressed(&other), None, "another draft");
    let mut bare = x_shape::recorded();
    bare["publish"] = serde_json::Value::Null;
    assert_eq!(x_shape::check(&bare).unwrap().pressed(&seen(200, "Published")), None, "a press its recordings do not show is not read");
}

/// X's reply names the draft by the article's id (the editor's address) and the post by another id: the
/// post's id is not the draft, so a reply bound to it is not read, though the press still hints.
#[test]
fn x_names_its_draft_by_the_article_and_a_reply_it_cannot_read_still_hints() {
    let check = x_shape::check(&x_shape::recorded()).unwrap();
    let mut reply = x_shape::answer(200, "Published");
    assert!(check.hints(&serde_json::from_value::<Seen>(reply.clone()).unwrap()), "a press answered 200");
    reply["draft"] = x_shape::POST.into();
    let by_post = serde_json::from_value::<Seen>(reply).unwrap();
    assert_eq!(check.pressed(&by_post), None, "the post's id is no draft");
    assert!(check.hints(&by_post), "an unreadable reply to a press is a hint, which the person is asked about");
    let mut refused = x_shape::answer(403, "Published");
    refused["draft"] = x_shape::POST.into();
    assert!(!check.hints(&serde_json::from_value::<Seen>(refused).unwrap()), "a refused press");
}

/// LinkedIn's own request is a hint only where it carries the filled draft's id; its editor's own saves are not.
#[test]
fn only_the_declared_press_request_for_the_filled_draft_is_a_hint() {
    let declared = serde_json::json!({
        "address": "https://{host}/edit/{id}",
        "answers": [{ "on": "publish", "method": "POST", "path": "/api/graphql", "request": true, "state": "PUBLISHED" }]
    });
    let signals: Signals = serde_json::from_value(declared).unwrap();
    let plugin = tempfile::tempdir().unwrap();
    let signals = signals.in_force(plugin.path(), Some(HOST), &["social.example".into()]).expect("a declared request stays as a hint without recordings");
    assert!(signals.hints_by_request());
    let mut channel = CopyChannel::default();
    (channel.spec.signals, channel.domains) = (Some(signals), vec!["social.example".into()]);
    let mut check = PressCheck::of(&CopyRecord::due("page-a", "social", "post.md", "post/"), &channel).unwrap();
    let seen = |path: &str, status: u16, draft: Option<&str>| Seen { method: "POST".into(), path: path.into(), status, id: None, draft: draft.map(str::to_string), state: None, url: None };
    check.filled_at(&format!("https://{HOST}/edit/77"));
    assert!(check.hints(&seen("/api/graphql", 200, Some("77"))));
    assert!(!check.hints(&seen("/api/graphql", 200, None)), "no draft id");
    assert!(!check.hints(&seen("/api/graphql", 200, Some("78"))), "another draft");
    assert!(!check.hints(&seen("/api/graphql", 500, Some("77"))), "refused");
    assert!(!check.hints(&seen("/api/publishingDashFirstPartyArticles/77", 200, Some("77"))), "the editor's own save");
}

/// A bare request says only that a press was sent, which the editor's saves and a refused click also
/// send: it hints, proven or not, and never settles a copy.
#[test]
fn a_bare_request_with_the_drafts_id_hints_and_never_settles_proven_or_not() {
    let (declared, recordings) = by_request("/api/publish-article", "/api/drafts");
    let none = tempfile::tempdir().unwrap();
    let sent_by_request = |plugin: &std::path::Path| {
        let signals: Signals = serde_json::from_value(declared.clone()).unwrap();
        let mut channel = CopyChannel::default();
        (channel.spec.signals, channel.domains) = (signals.in_force(plugin, Some(HOST), &["social.example".into()]), vec!["social.example".into()]);
        let mut check = PressCheck::of(&CopyRecord::due("page-a", "social", "post.md", "post/"), &channel).unwrap();
        check.filled_at(&format!("https://{HOST}/edit/77"));
        check
    };
    let proven = tempfile::tempdir().unwrap();
    std::fs::write(proven.path().join(RECORDINGS), recordings.to_string()).unwrap();
    let request: Seen = serde_json::from_value(sent("/api/publish-article", 200, "77")).unwrap();
    for (what, plugin) in [("proven", proven.path()), ("unproven", none.path())] {
        let check = sent_by_request(plugin);
        assert!(check.hints(&request), "{what}: a 2xx request for the draft hints");
        assert_eq!(check.pressed(&request), None, "{what}: and settles nothing");
    }
}

/// X's reply settles only where it is the press's own reply, naming the draft, 2xx, with an address on the network's domain.
#[test]
fn a_reply_settles_only_for_its_draft_with_an_address_on_the_networks_domain() {
    let check = x_shape::check(&x_shape::recorded()).unwrap();
    let reply = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut answer = x_shape::answer(200, "Published");
        edit(&mut answer);
        serde_json::from_value::<Seen>(answer).unwrap()
    };
    assert!(check.pressed(&reply(&|_| {})).is_some());
    assert_eq!(check.pressed(&reply(&|a| a["draft"] = "1900000000000000009".into())), None, "another draft's reply");
    assert_eq!(check.pressed(&reply(&|a| a["status"] = 500.into())), None, "not 2xx");
    assert_eq!(check.pressed(&reply(&|a| a["url"] = "abc/def".into())), None, "an address that is not one post's");
    assert_eq!(check.pressed(&reply(&|a| a["url"] = serde_json::Value::Null)), None, "no address");
}
