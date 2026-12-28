use std::time::{Duration, Instant};

use super::*;

fn domains() -> Vec<String> {
    vec!["news.example".into()]
}

fn report(path: &str, ids: [bool; 4], names: &[&str], state: serde_json::Value) -> String {
    serde_json::json!({ "m": "POST", "h": "www.news.example", "p": path, "s": 200, "j": true, "i": ids, "n": names, "v": state, "f": [] }).to_string()
}

fn line(path: &str, names: &[&str], state: serde_json::Value) -> String {
    Write::parse(&report(path, [true, false, true, false], names, state), &domains()).unwrap().to_string()
}

#[test]
fn a_publish_request_is_one_line_of_moss_words() {
    assert_eq!(
        line("/api/v1/drafts/123456789/publish", &["id", "is_published", "postId"], serde_json::json!([["is_published", true], ["status", "PUBLISHED"]])),
        "POST www.news.example/api/v1/drafts/*/publish 200 json draft=path,request names=id,is_published,postId is_published=true status=published",
    );
}

/// Every value a page could hand over, in every place a page has for one.
#[test]
fn no_planted_value_reaches_a_line() {
    for planted in [
        "My private title", "my-private-title", "A sentence of the body.", "mira@mail.example", "miravale", "@miravale", "session=abcd", "ajax:5555500000", "123456789",
        "https://mira.news.example/p/my-post", "urn:li:article:123456789", "a123456789", "é", "v9", "Mira Vale", "mira-vale", "+49 170 5550123", "01705550123", "first-story-page",
        "离开港口", "李明", "https://www.news.example/in/mira-vale/",
    ] {
        for kind in ["digits", "other", "address", "state"] {
            let mut r: serde_json::Value = serde_json::from_str(&report(&format!("/api/{planted}"), [false; 4], &[planted], serde_json::json!([]))).unwrap();
            r["f"] = serde_json::json!([[format!("data.{planted}[].id"), kind, true], [planted, kind, false]]);
            for method in ["GET", "POST"] {
                r["m"] = method.into();
                let said = Write::parse(&r.to_string(), &domains()).unwrap().to_string();
                assert_eq!(said.matches(planted).count(), 0, "{planted} in {said}");
            }
            r["f"] = serde_json::json!([["id", planted, false]]);
            assert_eq!(Write::parse(&r.to_string(), &domains()), None, "{planted} as a kind");
        }
        let said = line(&format!("/api/{planted}/publish"), &["id", planted], serde_json::json!([[planted, true], ["status", planted], [planted, planted]]));
        assert_eq!(said.matches(planted).count(), 0, "{planted} in {said}");
    }
    let planted = "mira";
    for host in [format!("{planted}.news.example"), format!("{planted}.www.news.example")] {
        let r = serde_json::json!({ "m": "POST", "h": host, "p": "/", "s": 200, "j": false, "i": [true, false, false, false], "n": [], "v": [], "f": [] });
        assert_eq!(Write::parse(&r.to_string(), &domains()).unwrap().to_string(), "POST news.example 200 no-json draft=path names=");
    }
}

/// What the word rule does not stop: a value made only of listed words, up to four.
#[test]
fn a_value_made_of_listed_words_passes_up_to_four() {
    assert_eq!(word("new_article_draft_page"), "new_article_draft_page");
    assert_eq!(word("new_article_draft_page_now"), "*");
    assert_eq!(word("new-article"), "*", "a slug is a title");
    assert_eq!(path("/cgi-bin/operate_appmsg"), "/cgi-bin/operate_appmsg");
    assert_eq!(path("/rexxar/api/v2/topic/post"), "/rexxar/api/v2/topic/post");
    assert_eq!(path("/voyager/api/voyagerPublishingDashFirstPartyArticles/7123456"), "/voyager/api/voyagerPublishingDashFirstPartyArticles/*");
    assert_eq!(word("ArticleEntityPublish"), "ArticleEntityPublish");
    assert_eq!(word("entityID"), "entityID");
    assert_eq!(word("URLPath"), "*");
    for nothing in ["", "-", "__"] {
        assert_eq!(word(nothing), "*");
    }
}

#[test]
fn a_write_without_the_drafts_id_keeps_no_names() {
    let said = Write::parse(&report("/api/v1/settings", [false, false, false, true], &["id"], serde_json::json!([["ok", true]])), &domains()).unwrap();
    assert_eq!(said.to_string(), "POST www.news.example/api/v1/settings 200 json ok=true");
}

#[test]
fn what_does_not_parse_is_dropped() {
    let good = report("/api", [true; 4], &[], serde_json::json!([]));
    assert!(Write::parse(&good, &domains()).is_some());
    let mut extra: serde_json::Value = serde_json::from_str(&good).unwrap();
    extra["x"] = "free text".into();
    for bad in [String::new(), "{}".into(), extra.to_string(), good.replace("POST", "GET"), good.replace("POST", "HEAD"), good.replace("www.news.example", "evilnews.example"), good.replace("200", "70000")] {
        assert_eq!(Write::parse(&bad, &domains()), None, "{bad}");
    }
}

#[test]
fn a_draft_id_is_the_longest_run_of_five_digits_or_more() {
    assert_eq!(draft_id("https://news.example/publish/post/123456789?v=20251"), Some("123456789"));
    assert_eq!(draft_id("https://news.example/v2/2025/write?token=123456789"), None);
}

#[test]
fn other_writes_are_logged_once_each_up_to_thirty() {
    let (mut caps, now) = (Caps::default(), Instant::now());
    let other = |status: u16| Write {
        endpoint: Endpoint { method: "POST", host: "news.example".into(), path: "/api".into(), operation: None, status },
        json: true, state: vec![], sent: vec![], unread: false, file: false, fields: vec![], answer: None, hint: false,
    };
    assert!(caps.admits(&other(1), now));
    assert!(!caps.admits(&other(1), now));
    for n in 2..=30 {
        assert!(caps.admits(&other(n), now + Duration::from_secs(n.into())));
    }
    assert!(!caps.admits(&other(31), now + Duration::from_secs(40)));
}

#[test]
fn a_page_adds_ten_lines_a_second_and_two_hundred_a_document() {
    let (mut caps, now) = (Caps::default(), Instant::now());
    let write = |status: u64| {
        let mut r: serde_json::Value = serde_json::from_str(&report("/api", [true; 4], &[], serde_json::json!([]))).unwrap();
        r["s"] = status.into();
        Write::parse(&r.to_string(), &domains()).unwrap()
    };
    assert_eq!((0..50).filter(|n| caps.admits(&write(100 + n), now)).count(), 10);
    let later = |n: u64| now + Duration::from_secs(2 + n);
    assert_eq!((0..50u64).map(|s| (0..10).filter(|n| caps.admits(&write(200 + s * 10 + n), later(s))).count()).sum::<usize>(), 190);
    caps.new_document();
    assert!(caps.admits(&write(100), later(60)));
}

fn graphql(operation: &str, sent: serde_json::Value) -> Option<Write> {
    let mut r: serde_json::Value = serde_json::from_str(&report("/api/graphql", [false, false, true, false], &[], serde_json::json!([]))).unwrap();
    (r["o"], r["b"]) = (operation.into(), sent);
    Write::parse(&r.to_string(), &domains())
}

#[test]
fn an_hour_of_autosaves_leaves_a_press_its_line() {
    let (mut caps, now) = (Caps::default(), Instant::now());
    let save = graphql("voyagerArticlesSave", serde_json::json!([])).unwrap();
    assert_eq!((0..1000u64).filter(|s| caps.admits(&save, now + Duration::from_secs(*s))).count(), 10);
    let press = graphql("voyagerArticlesShare", serde_json::json!([])).unwrap();
    assert!(caps.admits(&press, now + Duration::from_secs(1000)));
}

#[test]
fn calls_to_one_address_are_told_apart_by_their_operation_and_the_state_they_send() {
    assert_eq!(
        graphql("voyagerContentcreationDashShares", serde_json::json!([["intendedShareLifeCycleState", "SCHEDULED"], ["title", "Mira"], ["state", "Mira Vale"]])).unwrap().to_string(),
        "POST www.news.example/api/graphql op=voyagerContentcreationDashShares 200 json draft=request names= sent.intendedsharelifecyclestate=scheduled",
    );
}

#[test]
fn only_a_name_in_the_form_of_one_is_kept_as_an_operation() {
    for planted in ["miravale", "Mira Vale", "mira-vale", "mira@mail.example", "My private title", "shareArticle123456789", "{\"text\":\"aB\"}", "(variables:aB)", "李明", &"aB".repeat(40)] {
        assert_eq!(graphql(planted, serde_json::json!([])).unwrap().endpoint.operation, None, "{planted}");
    }
}

#[test]
fn a_body_that_could_not_be_read_is_said() {
    let mut r: serde_json::Value = serde_json::from_str(&report("/api", [false; 4], &[], serde_json::json!([]))).unwrap();
    r["u"] = true.into();
    assert!(Write::parse(&r.to_string(), &domains()).unwrap().to_string().ends_with(" body=unread"));
}

fn with_fields(method: &str, path: &str, fields: serde_json::Value) -> Option<Write> {
    let mut r: serde_json::Value = serde_json::from_str(&report(path, [false; 4], &[], serde_json::json!([]))).unwrap();
    (r["m"], r["f"]) = (method.into(), fields);
    Write::parse(&r.to_string(), &domains())
}

#[test]
fn a_field_is_its_path_its_kind_and_whether_the_address_has_it() {
    let saved = with_fields("POST", "/cgi-bin/operate_appmsg", serde_json::json!([["appMsgId", "digits", true], ["data.items[].url", "address", false]])).unwrap();
    assert_eq!(saved.to_string(), "POST www.news.example/cgi-bin/operate_appmsg 200 json fields=appMsgId:digits=address-id,data.items[].url:address");
    let many = serde_json::json!(vec![serde_json::json!(["id", "digits", false]); 20]);
    assert_eq!(with_fields("GET", "/api", many).unwrap().fields.len(), 8);
}

#[test]
fn a_read_without_a_field_is_no_line_and_three_hundred_leave_a_publish_its_line() {
    assert_eq!(with_fields("GET", "/api", serde_json::json!([])), None);
    let (mut caps, now) = (Caps::default(), Instant::now());
    let read = |status: u16| {
        let mut read = with_fields("GET", "/api", serde_json::json!([["id", "digits", false]])).unwrap();
        read.endpoint.status = status;
        read
    };
    assert_eq!((0..300).filter(|n| caps.admits(&read(*n), now)).count(), 60);
    assert!(caps.admits(&with_fields("POST", "/api/publish", serde_json::json!([["id", "digits", false]])).unwrap(), now));
}

#[test]
fn the_line_at_the_close_is_the_nearest_reason() {
    let json = |fields| with_fields("POST", "/api", fields).unwrap();
    let why = |seen: &[Write], declared, id| {
        let mut tally = Tally::default();
        seen.iter().for_each(|w| tally.count(w));
        tally.why(declared, id).map(|w| w.to_string())
    };
    let (known, unknown) = (json(serde_json::json!([])), json(serde_json::json!([["status", "state", false]])));
    let text = Write { json: false, ..known.clone() };
    assert_eq!(why(&[known.clone()], false, false).as_deref(), Some("no-declaration"));
    assert_eq!(why(&[known.clone()], true, false).as_deref(), Some("no-id"));
    assert_eq!(why(&[], true, true).as_deref(), Some("no-answer"));
    assert_eq!(why(&[text], true, true).as_deref(), Some("not-json"));
    assert_eq!(why(&[known.clone(), unknown], true, true).as_deref(), Some("unknown-word"));
    assert_eq!(why(&[known], true, true), None);
}

/// A press is hinted by whole words, split at camel-case humps: an autosave whose
/// operation only contains the letters of one is not, and neither is a read.
#[test]
fn only_a_request_with_the_whole_word_publish_or_schedule_is_a_hint() {
    let hint = |method: &str, path: &str, op: &str, status: u16, sent: serde_json::Value| {
        let report = serde_json::json!({ "m": method, "h": "www.news.example", "p": path, "s": status, "j": true, "i": [false, false, false, false], "n": [], "v": [], "f": [], "o": op, "b": sent }).to_string();
        Write::parse(&report, &domains()).is_some_and(|w| w.hint)
    };
    let none = serde_json::json!([]);
    assert!(hint("POST", "/graphql", "PublishArticle", 200, none.clone()));
    assert!(hint("POST", "/api/drafts/123456789/publish", "", 200, none.clone()));
    assert!(hint("POST", "/graphql", "", 200, serde_json::json!([["status", "PUBLISHED"]])));
    assert!(hint("POST", "/graphql", "ArticleSchedule", 200, none.clone()));
    assert!(!hint("POST", "/voyager/api/voyagerPublishingDashFirstPartyArticles/123456789", "voyagerPublishingDashFirstPartyArticles", 200, none.clone()), "an autosave");
    assert!(!hint("POST", "/graphql", "PublishArticle", 500, none.clone()), "a refusal");
    assert!(!hint("GET", "/api/drafts/123456789/publish", "", 200, none), "a read");
}

#[test]
fn a_file_body_is_said_as_a_file() {
    let mut r: serde_json::Value = serde_json::from_str(&report("/api", [false; 4], &[], serde_json::json!([]))).unwrap();
    r["u"] = true.into();
    r["x"] = true.into();
    assert!(Write::parse(&r.to_string(), &domains()).unwrap().to_string().ends_with(" body=file"));
}
