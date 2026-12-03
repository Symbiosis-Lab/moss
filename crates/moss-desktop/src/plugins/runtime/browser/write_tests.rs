use std::time::{Duration, Instant};

use super::*;

fn domains() -> Vec<String> {
    vec!["news.example".into()]
}

fn report(path: &str, ids: [bool; 4], names: &[&str], state: serde_json::Value) -> String {
    serde_json::json!({ "m": "POST", "h": "www.news.example", "p": path, "s": 200, "i": ids, "n": names, "v": state }).to_string()
}

fn line(path: &str, names: &[&str], state: serde_json::Value) -> String {
    Write::parse(&report(path, [true, false, true, false], names, state), &domains()).unwrap().to_string()
}

#[test]
fn a_publish_request_is_one_line_of_moss_words() {
    assert_eq!(
        line("/api/v1/drafts/123456789/publish", &["id", "is_published", "postId"], serde_json::json!([["is_published", true], ["status", "PUBLISHED"]])),
        "POST www.news.example/api/v1/drafts/*/publish 200 draft=path,request names=id,is_published,postId is_published=true status=published",
    );
}

/// Every value a page could hand over, in every place a page has for one.
#[test]
fn no_planted_value_reaches_a_line() {
    for planted in [
        "My private title", "my-private-title", "A sentence of the body.", "mira@mail.example", "miravale", "@miravale", "session=abcd", "ajax:5555500000", "123456789",
        "https://mira.news.example/p/my-post", "urn:li:article:123456789", "a123456789", "é", "v9",
    ] {
        let said = line(&format!("/api/{planted}/publish"), &["id", planted], serde_json::json!([[planted, true], ["status", planted], [planted, planted]]));
        assert_eq!(said.matches(planted).count(), 0, "{planted} in {said}");
    }
    let planted = "mira";
    for host in [format!("{planted}.news.example"), format!("{planted}.www.news.example")] {
        let r = serde_json::json!({ "m": "POST", "h": host, "p": "/", "s": 200, "i": [true, false, false, false], "n": [], "v": [] });
        assert_eq!(Write::parse(&r.to_string(), &domains()).unwrap().to_string(), "POST news.example 200 draft=path names=");
    }
}

/// What the word rule does not stop: a value made only of listed words, up to four.
#[test]
fn a_value_made_of_listed_words_passes_up_to_four() {
    assert_eq!(word("new-article-draft-page"), "new-article-draft-page");
    assert_eq!(word("new-article-draft-page-now"), "*");
    assert_eq!(word("ArticleEntityPublish"), "ArticleEntityPublish");
    assert_eq!(word("entityID"), "entityID");
    assert_eq!(word("URLPath"), "*");
    for nothing in ["", "-", "__"] {
        assert_eq!(word(nothing), "*");
    }
}

#[test]
fn a_write_without_the_drafts_id_keeps_no_names_and_no_state() {
    let said = Write::parse(&report("/api/v1/settings", [false, false, false, true], &["id"], serde_json::json!([["ok", true]])), &domains()).unwrap();
    assert_eq!(said.to_string(), "POST www.news.example/api/v1/settings 200");
}

#[test]
fn what_does_not_parse_is_dropped() {
    let good = report("/api", [true; 4], &[], serde_json::json!([]));
    assert!(Write::parse(&good, &domains()).is_some());
    let mut extra: serde_json::Value = serde_json::from_str(&good).unwrap();
    extra["x"] = "free text".into();
    for bad in [String::new(), "{}".into(), extra.to_string(), good.replace("POST", "GET"), good.replace("www.news.example", "evilnews.example"), good.replace("200", "70000")] {
        assert_eq!(Write::parse(&bad, &domains()), None, "{bad}");
    }
}

#[test]
fn a_draft_id_is_the_longest_run_of_five_digits_or_more() {
    assert_eq!(draft_id("https://news.example/publish/post/123456789?v=20251"), Some("123456789"));
    assert_eq!(draft_id("https://news.example/v2/2025/write"), None);
}

#[test]
fn other_writes_are_logged_once_each_up_to_thirty() {
    let (mut caps, now) = (Caps::default(), Instant::now());
    let other = |status: u16| Write {
        endpoint: Endpoint { method: "POST", host: "news.example".into(), path: "/api".into(), status },
        answer: None,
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
    let write = Write::parse(&report("/api", [true; 4], &[], serde_json::json!([])), &domains()).unwrap();
    assert_eq!((0..50).filter(|_| caps.admits(&write, now)).count(), 10);
    let later = |n: u64| now + Duration::from_secs(2 + n);
    assert_eq!((0..50u64).map(|s| (0..10).filter(|_| caps.admits(&write, later(s))).count()).sum::<usize>(), 190);
    caps.new_document();
    assert!(caps.admits(&write, later(60)));
}
