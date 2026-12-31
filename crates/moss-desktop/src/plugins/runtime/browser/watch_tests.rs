use super::super::loading::PanelLoad;
use super::super::{chrome, PanelRecord};
use super::*;

const DRAFT_PAGE: &str = "https://www.news.example/publish/post/123456789";

fn record() -> PanelRecord {
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: chrome::Identity::new(), watch: 0, filled: None };
    record.identity.instance = 1;
    let _ = record.hand_to(Some("substack".into()), None, |r| r.identity.reset(true));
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
        |r| { let _ = r.hand_to(Some("linkedin".into()), None, |_| ()); },
        |r| { let _ = r.hand_to(Some("substack".into()), Some("substack"), |_| ()); },
        |r| { let _ = r.hand_to(None, None, PanelRecord::close); },
    ];
    for end in ends {
        let mut record = record();
        record.filled = Some(1.5);
        let token = record.watch_token();
        assert_eq!(record.watched(token), Some((DRAFT_PAGE.to_string(), Some(1.5))));
        end(&mut record);
        assert!(record.watched(token).is_none() && record.filled.is_none());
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
fn only_a_last_fill_that_put_something_in_or_refused_leaves_a_filled_page() {
    let article = fill(json!({ "parts": [{ "html": "<p>a</p>" }] }));
    assert!(handed_over(&article, &filled()));
    let titled = fill(json!({ "title": "A title" }));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(handed_over(&titled, &answer));
    answer["missing"] = json!(["title"]);
    assert!(!handed_over(&titled, &answer));

    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(handed_over(&article, &answer), "the body's fill of a draft that holds the title places none of it");
    // A re-fill refused over a draft holding other text leaves that editor to the person.
    answer["result"] = json!("refused");
    assert!(handed_over(&article, &answer));
    assert!(!handed_over(&fill(json!({ "more": true, "parts": [{ "html": "<p>a</p>" }] })), &filled()));
}

/// A plugin asks the panel's address with an empty fill, which answers "filled".
#[test]
fn an_empty_fill_leaves_no_filled_page() {
    let asks = fill(json!({}));
    let mut answer = filled();
    answer["placed"] = json!(0);
    assert!(!handed_over(&asks, &answer));
}

#[test]
fn a_body_difference_is_logged_as_numbers_and_a_tag_and_never_as_text() {
    use super::super::park::Line;
    let diff = json!({ "result": "filled", "diff": { "half": "text", "want": 13424, "have": 13420, "at": 7, "node": "blockquote", "lost": 4 } });
    assert_eq!(Line::differs(&Ok(diff)).unwrap().to_string(), "fill-diff half=text want=13424 have=13420 at=7 node=blockquote lost=4");
    let own = json!({ "diff": { "half": "My private title", "want": 1, "have": 1, "at": 1, "node": "p" } });
    assert!(Line::differs(&Ok(own)).is_none());
    let node = json!({ "diff": { "half": "media", "want": 1, "have": 2, "at": -1, "node": "My private title" } });
    assert_eq!(Line::differs(&Ok(node)).unwrap().to_string(), "fill-diff half=media want=1 have=2 at=0 node= lost=0");
    assert!(Line::differs(&Ok(json!({ "result": "filled" }))).is_none());
}

#[test]
fn a_fills_end_is_a_word_and_two_counts() {
    use super::super::park::Line;
    let answer = json!({ "result": "refused", "placed": 2, "missing": ["https://mira.example/a.png"], "error": "My private title", "url": DRAFT_PAGE });
    assert_eq!(Line::fill_end(&Ok(answer), "yes").to_string(), "fill-end result=refused placed=2 missing=1 at=yes");
    let refused = json!({ "result": "refused", "why": "no-change", "error": "My private title" });
    assert_eq!(Line::fill_end(&Ok(refused), "yes").to_string(), "fill-end result=refused placed=0 missing=0 at=yes why=no-change");
    let kept = json!({ "result": "refused", "why": "not-cleared" });
    assert_eq!(Line::fill_end(&Ok(kept), "yes").to_string(), "fill-end result=refused placed=0 missing=0 at=yes why=not-cleared");
    let short = json!({ "result": "refused", "why": "differs" });
    assert_eq!(Line::fill_end(&Ok(short), "yes").to_string(), "fill-end result=refused placed=0 missing=0 at=yes why=differs");
    assert_eq!(Line::fill_end(&Ok(json!({ "result": "refused", "why": "My private title" })), "yes").to_string(), "fill-end result=refused placed=0 missing=0 at=yes");
    assert_eq!(Line::fill_end(&Ok(json!({ "result": "My private title" })), "no").to_string(), "fill-end result=other placed=0 missing=0 at=no");
    assert_eq!(Line::fill_end(&Err("My private title".into()), "unset").to_string(), "fill-end result=failed placed=0 missing=0 at=unset");
}

#[test]
fn a_fills_start_counts_the_pictures_that_were_read() {
    use super::super::park::Line;
    let picture = |base64: &str| json!({ "picture": { "url": "https://mira.example/a.png", "name": "a.png", "type": "image/png", "base64": base64 } });
    let fill = serde_json::from_value(json!({ "editor": { "body": ".e" }, "parts": [{ "html": "My private text" }, picture("AA=="), picture("")] })).unwrap();
    assert_eq!(Line::fill_start(&fill).to_string(), "fill-start parts=3 pictures=2 read=1 cover=false");
}

#[test]
fn the_hand_over_says_what_the_person_meets() {
    use super::super::park::Line;
    assert_eq!(Line::hand_over(&json!({ "on": false, "dialog": false, "editable": true })).to_string(), "hand-over guard=off dialog=no editable=yes");
    assert_eq!(Line::hand_over(&json!({ "on": false, "dialog": true })).to_string(), "hand-over guard=off dialog=yes editable=no");
}

#[test]
fn the_address_is_followed_in_the_document_that_was_filled_only() {
    let at = |page: f64| json!({ "url": DRAFT_PAGE, "page": page });
    assert_eq!(filled_at(&at(1.5), None), None, "before the fill it may be another draft");
    assert_eq!(filled_at(&at(1.5), Some(1.5)), Some(DRAFT_PAGE), "also when the fill ended before the watch took over");
    assert_eq!(filled_at(&at(2.5), Some(1.5)), None, "a later document");
    assert_eq!(filled_at(&json!({ "gone": true }), None), None);
}

#[test]
fn a_press_is_read_in_the_document_that_was_filled_after_the_fill_only() {
    let line = json!({ "method": "POST", "path": "/api/v1/drafts/123456789/publish", "status": 200, "id": "123456789", "state": "published" });
    let at = |page: f64| json!({ "seen": [line.to_string(), "{not a line"], "page": page });
    let read = seen_in(&at(1.5), Some(1.5));
    assert_eq!(read.len(), 1, "a line the page garbled is dropped");
    assert_eq!((read[0].status, read[0].id.as_deref(), read[0].state.as_deref()), (200, Some("123456789"), Some("published")));
    assert!(seen_in(&at(1.5), None).is_empty(), "before the fill ended");
    assert!(seen_in(&at(2.5), Some(1.5)).is_empty(), "a later document");
    assert!(seen_in(&json!({ "page": 1.5 }), Some(1.5)).is_empty());
}

#[test]
fn the_watch_stops_when_its_document_goes_or_asks_to_sign_in() {
    assert!(ends(&json!({ "gone": true })) && ends(&json!({ "signIn": true })));
    assert!(!ends(&json!({ "gone": false })), "a document still there leaves the watch on");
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

#[test]
fn a_press_is_logged_once_without_its_ids_address_or_text() {
    let line = |path: &str, state: &str| serde_json::from_value::<Seen>(json!({
        "method": "GET", "path": path, "status": 200, "id": "7401234567890123456", "state": state, "url": "https://www.linkedin.com/pulse/an-article-abcde/",
    })).unwrap();
    let mut press = Press::default();
    press.add(&[line("/voyager/api/graphql", "DRAFT")]);
    press.add(&[line("/voyager/api/drafts/7401234567890123456", "My title"), line("/voyager/api/graphql", "PUBLISHED")]);
    assert_eq!(press.to_string(), "press paths=GET /voyager/api/graphql,GET /voyager/api/drafts/* state=published");
    press.add(&[line("/voyager/api/graphql", "My title")]);
    assert!(press.to_string().ends_with(" state=*"), "a state that is not a fixed word is not logged");
}

/// What the watch told the copy, in order; `settles` is what the copy answers to a reply.
#[derive(Default)]
struct Told {
    calls: std::cell::RefCell<Vec<String>>,
    settles: bool,
}

impl Copies for Told {
    fn draft_at(&self, _: &str, url: &str) {
        self.calls.borrow_mut().push(format!("draft_at {url}"));
    }
    fn address_at(&self, _: &str, url: &str) {
        self.calls.borrow_mut().push(format!("address_at {url}"));
    }
    fn pressed(&self, _: &str, seen: &[Seen]) -> bool {
        self.calls.borrow_mut().push(format!("pressed {}", seen.len()));
        self.settles
    }
    fn hinted_by(&self, _: &str, seen: &[Seen]) {
        self.calls.borrow_mut().push(format!("hinted_by {}", seen.len()));
    }
    fn hinted(&self, _: &str, _: Hinted) {
        self.calls.borrow_mut().push("hinted".into());
    }
}

fn looked_at(copies: &Told, filled: Option<f64>, page: f64) -> Vec<String> {
    let reply = json!({ "method": "POST", "path": "/i/api/graphql/abc-12_x/ArticleEntityPublish", "status": 200, "draft": "1900000000000000001", "state": "Published", "url": "1900000000000000002" });
    let answer = json!({ "url": DRAFT_PAGE, "page": page, "seen": [reply.to_string()], "writes": [] });
    answered(copies, "xcom", &["x.com".into()], false, &answer, filled, &seen_in(&answer, filled));
    copies.calls.take()
}

/// The reply the page got in the document that was filled (a fill, or a draft the copy made and
/// opened) goes to the copy before anything is asked; a copy it settles hears nothing more; any other
/// document's reply does not reach it as a press.
#[test]
fn a_reply_to_publish_in_the_filled_document_is_handed_to_the_copy_before_a_hint() {
    let settled = Told { settles: true, ..Default::default() };
    assert_eq!(looked_at(&settled, Some(1.5), 1.5), [format!("draft_at {DRAFT_PAGE}"), "pressed 1".into()], "settled: no hint, no ask");
    let open = Told::default();
    assert_eq!(looked_at(&open, Some(1.5), 1.5), [format!("draft_at {DRAFT_PAGE}"), "pressed 1".into(), format!("address_at {DRAFT_PAGE}"), "hinted_by 1".into()], "not settled: it stays a hint");
    assert!(looked_at(&settled, Some(1.5), 2.5).is_empty(), "a later document");
    assert!(looked_at(&settled, None, 1.5).is_empty(), "before any fill");
}
