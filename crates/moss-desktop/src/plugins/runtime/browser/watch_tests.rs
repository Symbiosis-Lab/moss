use super::super::loading::PanelLoad;
use super::super::{chrome, PanelRecord};
use super::*;

const DRAFT_PAGE: &str = "https://www.news.example/publish/post/123456789";

fn record() -> PanelRecord {
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: chrome::Identity::new(), watch: 0 };
    record.identity.instance = 1;
    record.hand_to(Some("substack".into()), None, |r| r.identity.reset(true));
    assert!(record.identity.commit(1, DRAFT_PAGE));
    record
}

fn fill(json: Value) -> EditorFill {
    let mut whole = json!({ "editor": { "body": "#ed" }, "parts": [] });
    whole.as_object_mut().unwrap().extend(json.as_object().unwrap().clone());
    serde_json::from_value(whole).unwrap()
}

fn filled() -> Value {
    json!({ "result": "filled", "placed": 1, "missing": [], "url": DRAFT_PAGE })
}

#[test]
fn a_watch_ends_when_the_panel_changes_hands_closes_or_fills_again() {
    let ends: [fn(&mut PanelRecord); 4] = [
        |r| { r.hand_to(Some("linkedin".into()), None, |_| ()); },
        |r| { r.hand_to(Some("substack".into()), Some("substack"), |_| ()); },
        |r| { r.hand_to(None, None, PanelRecord::close); },
        |r| { r.begin_watch(); },
    ];
    for end in ends {
        let mut record = record();
        let token = record.begin_watch();
        assert_eq!(record.watched(token).as_deref(), Some(DRAFT_PAGE));
        end(&mut record);
        assert_eq!(record.watched(token), None);
    }
}

#[test]
fn a_page_that_commits_in_the_panel_keeps_the_watch() {
    let mut record = record();
    let token = record.begin_watch();
    assert!(record.identity.commit(1, "https://www.news.example/p/123456789"));
    assert!(record.watched(token).is_some());
}

#[test]
fn only_a_fill_that_put_something_into_a_named_draft_starts_a_watch() {
    let article = fill(json!({ "parts": [{ "html": "<p>a</p>" }] }));
    assert_eq!(draft_after(&article, &filled()).as_deref(), Some("123456789"));
    let titled = fill(json!({ "title": "A title" }));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(draft_after(&titled, &answer).is_some());
    answer["missing"] = json!(["title"]);
    assert_eq!(draft_after(&titled, &answer), None);

    for (key, value) in [("result", json!("refused")), ("placed", json!(0)), ("url", json!("https://www.news.example/write"))] {
        let mut answer = filled();
        answer[key] = value;
        assert_eq!(draft_after(&article, &answer), None, "{key}");
    }
    assert_eq!(draft_after(&fill(json!({ "more": true, "parts": [{ "html": "<p>a</p>" }] })), &filled()), None);
}

/// A plugin asks the panel's address with an empty fill, which answers "filled".
#[test]
fn an_empty_fill_starts_no_watch_and_ends_none() {
    let asks = fill(json!({}));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert_eq!(draft_after(&asks, &answer), None);
    assert_eq!(before(&asks), None);
}

#[test]
fn a_fills_end_is_a_word_and_two_counts() {
    use super::super::park::Line;
    let answer = json!({ "result": "refused", "placed": 2, "missing": ["https://mira.example/a.png"], "error": "My private title", "url": DRAFT_PAGE });
    assert_eq!(Line::fill_end(&Ok(answer)).to_string(), "fill-end result=refused placed=2 missing=1");
    assert_eq!(Line::fill_end(&Ok(json!({ "result": "My private title" }))).to_string(), "fill-end result=other placed=0 missing=0");
    assert_eq!(Line::fill_end(&Err("My private title".into())).to_string(), "fill-end result=failed placed=0 missing=0");
}

#[test]
fn linkedin_is_not_watched() {
    assert!(may_watch(&["news.example".into(), "notlinkedin.com".into()]));
    for domain in ["linkedin.com", "www.linkedin.com"] {
        assert!(!may_watch(&["news.example".into(), domain.into()]), "{domain}");
    }
}

#[test]
fn the_page_script_is_given_its_job_as_data() {
    let script = page_script(&json!({ "channel": "moss-1", "id": "123456789" }));
    assert!(script.ends_with("})({\"channel\":\"moss-1\",\"id\":\"123456789\"})"));
}

/// The recorded stand-in publish the render gate asserts the script still
/// produces: every token of every line is a fixed word.
#[test]
fn a_recorded_publish_gives_only_fixed_words() {
    let recorded: Value = serde_json::from_str(include_str!("recorded/watch.json")).unwrap();
    let answer = json!({ "writes": recorded.as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>() });
    let said: Vec<String> = lines(&answer, &["news.example".into()], &mut Caps::default(), Instant::now()).iter().map(Write::to_string).collect();
    assert_eq!(said, [
        "PUT www.news.example/api/v1/drafts/* 200 draft=path,request,response names=*,audience,draft_title,id,status",
        "POST www.news.example/api/v1/drafts/*/publish 200 draft=path,query,request,response names=*,body,id,is_published,post,slug,status,title is_published=true status=published",
        "POST www.news.example/api/v1/*/activity 204",
    ]);
}
