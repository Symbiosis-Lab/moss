//! A network whose reply to Publish is complete settles the copy from that reply, though its
//! own look-up fails after publishing: the copy is posted with the reply's address, its hook
//! ends and the next network opens. A bare request never does.

use super::hint_tests::{asked, asks, started_at, Run};
use super::press_tests::{opened, Site, DRAFT};
use super::turn_tests::*;
use super::*;

const LIVE: &str = "https://ada.social.example/i/status/900";

fn reply(status: u16, state: &str, draft: &str) -> crate::syndication::signals::Seen {
    serde_json::from_value(serde_json::json!({ "method": "POST", "path": "/i/api/graphql/abc-12_x/Publish", "status": status, "draft": draft, "state": state, "url": "900" })).unwrap()
}

/// `social` as X declares itself: it reads no load, its reply to Publish names the draft and
/// the post, and its look-up (`find_copy`) fails. `fills`: moss fills the draft, else the
/// plugin only shows the page of a draft it made.
fn failing_to_find(fills: bool) -> Site {
    let site = opened(Some(serde_json::json!({ "id": "77", "publish": [reply(200, "Published", "77")], "refused": [reply(403, "Published", "77")] })));
    let plugin = site.dir.path().join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["domains"] = serde_json::json!(["social.example"]);
    let syndication = &mut manifest["contributes"]["channel"]["syndication"];
    syndication["finds_drafts"] = true.into();
    syndication["signals"] = serde_json::json!({
        "address": "https://ada.social.example/edit/{id}",
        "answers": [{ "on": "publish", "method": "POST", "path": "/i/api/graphql/*/Publish", "draft": "draft", "state": "state", "url": "url", "url_as": "https://ada.social.example/i/status/{url}" }],
        "states": { "draft": ["Draft"], "published": ["Published"] }
    });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    let page = "await globalThis.__TAURI__.core.invoke('set_action_panel_html', { html: '<p>social</p>' });";
    let fill = format!("await globalThis.__TAURI__.core.invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], answer: {{ result: 'filled', url: '{DRAFT}' }} }} }});");
    let hand = format!("async function () {{ {page} {} await new Promise(() => {{}}); }}", if fills { &fill } else { "" });
    let bundle = format!("window.SOCIALPlugin = {{ publish_copy: {hand}, update_copy: {hand}, find_copy: async function () {{ {page} return {{ success: false, message: 'failed' }}; }} }};");
    std::fs::write(plugin.join("main.bundle.js"), bundle).unwrap(); // allow:raw_write test fixture site
    site
}

async fn started(site: &Site, fills: bool) -> Run {
    started_at(site, None, if fills { "fill social" } else { "page social" }).await
}

async fn settle(site: &Site, run: Run) {
    for no in [reply(200, "Draft", "77"), reply(403, "Published", "77"), reply(200, "Published", "78")] {
        assert!(!run.manager.pressed("social", &[no]), "a save, a refusal and another draft's reply settle nothing");
    }
    assert!(run.manager.pressed("social", &[reply(200, "Published", "77")]), "the reply to the press settles it");
    let sent = run.ends().await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert_eq!(site.desk.log.lock().unwrap().iter().filter(|l| *l == "page zeta").count(), 1, "the next network opens once");
    let record = site.record();
    assert_eq!((record.state, record.remote.unwrap().url, record.handoff), (State::Posted, LIVE.to_string(), None));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_reply_to_publish_settles_a_filled_copy_whose_look_up_fails() {
    let site = failing_to_find(true);
    settle(&site, started(&site, true).await).await;
    assert_eq!(asks(&site), 0, "no ask of the network");
}

// On one worker the opening hint cannot run until we yield after the reply.
#[tokio::test]
async fn the_reply_to_publish_settles_a_page_opened_without_a_fill() {
    let site = failing_to_find(false);
    let run = started(&site, false).await;
    assert!(run.manager.opened_draft("social", DRAFT));
    settle(&site, run).await;
    assert_eq!(asks(&site), 0, "no ask of the network");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_reply_also_settles_after_the_opening_lookup_starts() {
    let site = failing_to_find(false);
    let run = started(&site, false).await;
    assert!(run.manager.opened_draft("social", DRAFT));
    asked(&site, 1).await;
    settle(&site, run).await;
}
