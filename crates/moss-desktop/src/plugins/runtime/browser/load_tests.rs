use moss_build::syndication::record::{CopyRecord, Handoff, State};

use super::*;

const DRAFT: &str = "https://www.news.example/publish/post/123456789";

/// What the render gate (`publish-load.spec.ts`) sees the stand-in pages report.
fn recorded() -> Value {
    serde_json::from_str(include_str!("recorded/load.json")).unwrap()
}

/// A folder with one channel, `news`, and a draft of it waiting. `host` is what
/// the author wrote as their own; `proven` is whether the plugin has its recordings.
fn channel(host: &str, proven: bool) -> (Vec<Value>, Option<DraftCheck>) {
    channel_of(&recorded(), host, proven)
}

/// As [`channel`], declaring `recorded`'s signals and recordings.
fn channel_of(recorded: &Value, host: &str, proven: bool) -> (Vec<Value>, Option<DraftCheck>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let plugin = root.join(".moss/plugins/news");
    std::fs::create_dir_all(&plugin).unwrap();
    let syndication = json!({ "forms": ["long"], "editor": ["long"], "host_setting": "host", "signals": recorded["signals"] });
    let manifest = json!({
        "name": "news", "version": "1.0.0", "entry": "main.js", "global_name": "News", "domains": ["news.example"],
        "contributes": { "channel": { "syndication": syndication } },
    });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("main.js"), "var News = {};").unwrap();
    std::fs::write(plugin.join("config.json"), json!({ "host": host }).to_string()).unwrap();
    std::fs::write(root.join(".moss/config.toml"), "[channels.news]\n").unwrap();
    if proven {
        std::fs::write(plugin.join("recordings.json"), recorded["recordings"].to_string()).unwrap();
    }
    let channels = landing::channels(root);
    let mut record = CopyRecord::due("uid", "news", "a.md", "a/");
    record.state = State::HandedOff;
    record.handoff = Some(Handoff { id: Some("123456789".into()), open_url: Some(DRAFT.into()), ..Default::default() });
    let draft = DraftCheck::of(&record, channels.get("news").expect("the channel is set up"));
    let job = page_job("moss-1", &channels.into_values().collect::<Vec<_>>());
    assert!(job["domains"].as_array().unwrap().contains(&json!("news.example")), "its pages are watched, declared or not");
    (job["editors"].as_array().unwrap().clone(), draft)
}

#[test]
fn each_stand_in_page_is_left_or_filled_as_its_network_answered() {
    let (_, draft) = channel("www.news.example", true);
    let (draft, cases) = (draft.unwrap(), recorded()["cases"].clone());
    let after = |case: &str, editor: bool| {
        let seen: Vec<Seen> = serde_json::from_value(cases[case]["seen"].clone()).unwrap();
        next(&json!({ "editor": editor, "url": DRAFT }), draft.standing(&seen))
    };
    let published = Standing::Published { url: "https://www.news.example/p/my-post".into() };
    assert_eq!(after("published", true), Next::Leave(published.clone()));
    assert_eq!(after("published", false), Next::Leave(published), "a live article may open no editor");
    assert_eq!(after("scheduled", true), Next::Leave(Standing::Scheduled));
    assert_eq!(after("draft", true), Next::Fill);
    let Next::Leave(unread) = after("unread", true) else { panic!("an answer that does not name the draft is not a draft") };
    assert_eq!(unread, Standing::Gone, "the editor opened this draft and no answer names it");
    assert_eq!(Line::Load(unread).to_string(), "load gone");
}

/// LinkedIn's declared load, a list of records: what the page reports of it
/// (`publish-load.spec.ts`) names the draft by its own record alone.
#[test]
fn a_listed_answer_as_the_page_reports_it_is_read_as_the_draft() {
    let listed = recorded()["listed"].clone();
    let (_, draft) = channel_of(&listed, "www.news.example", true);
    let seen: Vec<Seen> = serde_json::from_value(listed["seen"].clone()).unwrap();
    assert_eq!(draft.expect("proven by its recordings").standing(&seen), Standing::Draft);
}

#[test]
fn a_load_not_seen_names_the_other_gets_by_shape_only() {
    let answer = json!({ "others": [
        "GET www.linkedin.com/voyager/api/graphql",
        "GET www.linkedin.com/voyager/api/voyagerPublishingDashFirstPartyArticles/*",
        "POST www.linkedin.com/x",
        "GET www.linkedin.com/a b",
        "GET www.linkedin.com/voyager/api/graphql?token=abc",
        "GET www.linkedin.com/voyager/me@example.com",
        "GET www.linkedin.com/voyager/a=b",
        "GET www.linkedin.com/voyager/{id}#data.*elements[].id,?",
    ] });
    let line = Line::LoadOthers(others(&answer)).to_string();
    assert_eq!(line, "load others GET www.linkedin.com/voyager/api/graphql · GET www.linkedin.com/voyager/api/voyagerPublishingDashFirstPartyArticles/* · GET www.linkedin.com/voyager/{id}#data.*elements[].id,?");
    assert_eq!(Line::LoadOthers(others(&json!({}))).to_string(), "load others none");
}

#[test]
fn a_page_with_no_editor_and_no_word_of_the_article_is_the_plugins() {
    let standing = Standing::NotSeen { read: 0, named: 0, missing: "answer" };
    let Next::NoEditor(answer) = next(&json!({ "editor": false, "url": DRAFT }), standing) else { panic!() };
    assert_eq!((&answer["result"], &answer["url"]), (&json!("no-editor"), &json!(DRAFT)));
}

#[test]
fn the_script_is_given_the_declared_editors_and_only_proven_ones() {
    let (editors, draft) = channel("www.news.example", true);
    assert_eq!((editors[0]["host"].as_str(), editors[0]["path"].as_str()), (Some("www.news.example"), Some("/publish/post/{id}")));
    assert!(draft.unwrap().is_at(DRAFT));
    for (host, proven) in [("www.news.example", false), ("www.news.example/a", true), ("www.news.example:8443", true)] {
        let (editors, draft) = channel(host, proven);
        assert!(editors.is_empty() && draft.is_none(), "{host} {proven}: nothing is read, and the draft is filled as before");
    }
}
