use super::super::loading::PanelLoad;
use super::super::{chrome, PanelRecord};
use super::*;

const DRAFT_PAGE: &str = "https://www.news.example/publish/post/123456789";

fn record() -> PanelRecord {
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: chrome::Identity::new(), watch: 0, filled: None, seen: false };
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
    assert!(!handed_over(&article, &answer));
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
fn the_watch_stops_after_a_press_ends_the_copy() {
    assert!(ends(&json!({}), true));
    assert!(ends(&json!({ "gone": true }), false) && ends(&json!({ "signIn": true }), false));
    assert!(!ends(&json!({ "gone": false }), false), "a press that ended nothing leaves the watch on");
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
    press.ended = true;
    assert_eq!(press.to_string(), "press paths=GET /voyager/api/graphql,GET /voyager/api/drafts/* state=published ended=true");
    press.add(&[line("/voyager/api/graphql", "My title")]);
    assert!(press.to_string().contains(" state=* "), "a state that is not a fixed word is not logged");
}

/// The watch ends a copy when `look` says the author's press did: its answer is
/// what the loop breaks on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_look_that_reads_the_press_ends_the_copy_and_posts_it() {
    use moss_build::syndication::send::fixtures::LinkedinSend;
    let send = LinkedinSend::start().await;
    let answer = json!({});
    assert!(!look(&send.manager, send.channel, Some(send.draft), &[]), "a page with no press leaves the copy");
    assert!(!ends(&answer, look(&send.manager, send.channel, Some(send.draft), &[])));
    let pressed = look(&send.manager, send.channel, Some(send.draft), &send.publish);
    assert!(pressed, "the publish answers end the copy");
    assert!(ends(&answer, pressed));
    let live = send.live;
    let (record, source) = send.finish().await;
    assert_eq!((record.state, record.remote.unwrap().url), (moss_build::syndication::record::State::Posted, live.to_string()));
    assert!(source.contains(live));
}
