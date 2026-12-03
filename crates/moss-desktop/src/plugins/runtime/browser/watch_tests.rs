use super::super::loading::PanelLoad;
use super::super::{chrome, PanelRecord};
use super::*;

const DRAFT_PAGE: &str = "https://www.news.example/publish/post/123456789";

fn record() -> PanelRecord {
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: chrome::Identity::new(), watch: 0, filled: false };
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
fn a_watch_ends_when_the_panel_changes_hands_or_closes() {
    let ends: [fn(&mut PanelRecord); 3] = [
        |r| { r.hand_to(Some("linkedin".into()), None, |_| ()); },
        |r| { r.hand_to(Some("substack".into()), Some("substack"), |_| ()); },
        |r| { r.hand_to(None, None, PanelRecord::close); },
    ];
    for end in ends {
        let mut record = record();
        record.filled = true;
        let token = record.watch_token();
        assert_eq!(record.watched(token), Some((DRAFT_PAGE.to_string(), true)));
        end(&mut record);
        assert!(record.watched(token).is_none() && !record.filled);
    }
}

#[test]
fn a_page_that_commits_in_the_panel_keeps_the_watch() {
    let mut record = record();
    let token = record.watch_token();
    assert!(record.identity.commit(1, "https://www.news.example/p/123456789"));
    assert!(record.watched(token).is_some());
}

#[test]
fn only_a_last_fill_that_put_something_in_leaves_a_filled_page() {
    let article = fill(json!({ "parts": [{ "html": "<p>a</p>" }] }));
    assert!(put_in(&article, &filled()));
    let titled = fill(json!({ "title": "A title" }));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(put_in(&titled, &answer));
    answer["missing"] = json!(["title"]);
    assert!(!put_in(&titled, &answer));

    for (key, value) in [("result", json!("refused")), ("placed", json!(0))] {
        let mut answer = filled();
        answer[key] = value;
        assert!(!put_in(&article, &answer), "{key}");
    }
    assert!(!put_in(&fill(json!({ "more": true, "parts": [{ "html": "<p>a</p>" }] })), &filled()));
}

/// A plugin asks the panel's address with an empty fill, which answers "filled".
#[test]
fn an_empty_fill_leaves_no_filled_page() {
    let asks = fill(json!({}));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(!put_in(&asks, &answer));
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
fn the_address_is_followed_in_the_document_that_was_filled_only() {
    let mut draft = Draft::default();
    draft.new_document(false);
    assert!(!draft.follows(false, DRAFT_PAGE) && !draft.id, "before the fill it may be another draft");
    assert!(draft.follows(true, "https://www.news.example/write") && !draft.id);
    assert!(draft.follows(true, DRAFT_PAGE) && draft.id, "a new draft gets its id when it is first saved");
    draft.new_document(true);
    assert!(!draft.follows(true, "https://www.news.example/publish/post/987654321"));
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
    let said: Vec<String> = lines(&answer, &["news.example".into()], &mut Caps::default(), &mut Tally::default(), Instant::now()).iter().map(Write::to_string).collect();
    assert_eq!(said, [
        "PUT www.news.example/api/v1/drafts/* 200 json draft=path,request,response names=*,audience,draft_title,id,status fields=id:digits=address-id,status:state",
        "POST www.news.example/api/v1/drafts/*/publish 200 json draft=path,query,request,response names=*,body,id,is_published,post,slug,status,title is_published=true status=published fields=id:digits=address-id,is_published:state,status:state",
        "POST www.news.example/api/v1/*/activity 204 no-json",
    ]);
}
