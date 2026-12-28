//! A page's hint that its filled draft may be out makes moss ask the network, and
//! only the network's yes ends the copy.

use super::press_tests::{opened, went_on, Site};
use super::turn_tests::*;
use super::*;
use crate::syndication::copy_run::Hinted;

const LIVE: &str = "https://ada.social.example/p/900";

/// `social` as Substack and X declare themselves: finds its drafts, and gives the
/// editor's address with no answers. Each lookup is a hint's, which `then` answers.
pub(super) fn finding(then: &str) -> Site {
    let site = opened(None);
    let plugin = site.dir.path().join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["domains"] = serde_json::json!(["social.example"]);
    let syndication = &mut manifest["contributes"]["channel"]["syndication"];
    syndication["host_setting"] = "host".into();
    syndication["finds_drafts"] = true.into();
    syndication["signals"] = serde_json::json!({ "address": "https://{host}/edit/{id}" });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    std::fs::write(plugin.join("config.json"), r#"{"host": "ada.social.example"}"#).unwrap(); // allow:raw_write test fixture site
    let find = format!("find_copy: async function () {{ \
        await globalThis.__TAURI__.core.invoke('set_action_panel_html', {{ html: '<p>asked</p>' }}); {then} }},");
    let bundle = plugin.join("main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replacen("window.SOCIALPlugin = {", &format!("window.SOCIALPlugin = {{ {find}"), 1);
    std::fs::write(bundle, js).unwrap(); // allow:raw_write test fixture site
    site
}

pub(super) const DRAFT_STANDS: &str = "return { success: true, copy: { draft: true, handoff: { text: '', open_url: 'https://ada.social.example/edit/77', id: '77' } } };";
pub(super) const PUBLISHED: &str = "return { success: true, copy: { id: '900', url: 'https://ada.social.example/p/900' } };";
pub(super) const UNANSWERED: &str = "await new Promise(() => {}); return { success: true };";

pub(super) struct Run {
    pub(super) manager: std::sync::Arc<PluginManager>,
    pub(super) send: tokio::task::JoinHandle<Vec<Sent>>,
}

/// Publish, and wait until the draft is filled and the author is in its editor.
pub(super) async fn started(site: &Site) -> Run {
    started_looking(site, None).await
}

/// As [`started`], a channel that is asked by a draft's load being told by `look` what the hidden page read.
pub(super) async fn started_looking(site: &Site, look: Option<Vec<crate::syndication::signals::Seen>>) -> Run {
    started_at(site, look.map(|seen| std::sync::Arc::new(super::fixtures::looks(seen)) as Looks), "fill social").await
}

pub(super) type Looks = std::sync::Arc<dyn Fn(String, crate::syndication::signals::DraftCheck) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<crate::syndication::signals::Seen>> + Send>> + Send + Sync>;

/// As [`started_looking`], once the desk's log says `reached`.
pub(super) async fn started_at(site: &Site, look: Option<Looks>, reached: &str) -> Run {
    let (root, articles, manager) = (site.dir.path().to_path_buf(), site.articles.clone(), manager_at(site.dir.path(), &site.desk));
    let sending = manager.clone();
    let send = tokio::spawn(async move {
        let emit = |_: &Sent| {};
                let opts = SendOptions { only_source: Some("a.md"), look: look.as_deref().map(|l| l as _), ..SendOptions::test("https://example.org", &emit) };
        send_due(&root, &sending, &articles, &opts).await.unwrap()
    });
    let filled = async { while !site.desk.log.lock().unwrap().iter().any(|l| l == reached) { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), filled).await.expect("the draft is filled");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    Run { manager, send }
}

impl Run {
    pub(super) async fn ends(self) -> Vec<Sent> {
        tokio::time::timeout(std::time::Duration::from_secs(20), self.send).await.expect("the send ends").unwrap()
    }
}

pub(super) fn asks(site: &Site) -> usize {
    // The send's own page is the first; each ask shows one more.
    site.desk.log.lock().unwrap().iter().filter(|l| *l == "page social").count().saturating_sub(1)
}

pub(super) async fn asked(site: &Site, times: usize) {
    let reached = async { while asks(site) < times { tokio::time::sleep(std::time::Duration::from_millis(10)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), reached).await.unwrap_or_else(|_| panic!("asked {} of {times}", asks(site)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hint_then_published_records_the_copy_with_its_address_and_opens_the_next() {
    let site = finding(PUBLISHED);
    let run = started(&site).await;
    run.manager.hinted("social", Hinted::Word);
    let sent = run.ends().await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert!(went_on(&site), "the next network opens by itself");
    let record = site.record();
    assert_eq!((record.state, record.remote.unwrap().url, record.handoff), (State::Posted, LIVE.to_string(), None));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_authors_word_that_it_is_published_records_the_copy_without_an_address_and_opens_the_next() {
    let site = finding(DRAFT_STANDS);
    let run = started(&site).await;
    assert!(run.manager.confirm_copy("social"), "an editor open after its fill takes the author's word");
    let sent = run.ends().await;
    assert!(sent.iter().any(|s| s.channel == "social" && matches!(&s.outcome, Outcome::Posted { url, .. } if url.is_empty())), "{sent:?}");
    assert!(went_on(&site), "the next network opens by itself");
    let record = site.record();
    assert_eq!((record.state, record.remote.unwrap().url, record.handoff), (State::Posted, String::new(), None));
    let page = std::fs::read_to_string(site.dir.path().join("a.md")).unwrap();
    assert_eq!(page.matches("\n  - ").count(), 2, "no address to list on the page for it: {page}");
    assert!(!asks_of_confirm_again(&site), "nothing is sent again");
}

fn asks_of_confirm_again(site: &Site) -> bool {
    site.desk.log.lock().unwrap().iter().filter(|l| *l == "fill social").count() > 1
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_word_with_no_editor_waiting_records_nothing() {
    let site = finding(DRAFT_STANDS);
    let run = started(&site).await;
    run.manager.skip_copy("social");
    assert!(!run.manager.confirm_copy("social"));
    run.ends().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn three_drafts_keep_the_page_and_a_later_hint_asks_again() {
    let site = finding(DRAFT_STANDS);
    let run = started(&site).await;
    let before = asks(&site);
    run.manager.hinted("social", Hinted::Word);
    asked(&site, before + 3).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(asks(&site), before + 3, "a hint asks three times and no more");
    assert!(!went_on(&site) && site.record().state != State::Posted, "the page stays with its author");
    run.manager.hinted("social", Hinted::Word);
    asked(&site, before + 6).await;
    run.manager.cancel_copy("social");
    run.ends().await;
}

/// Closing the page, skipping its copy and stopping the send, each while the network has not answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_skipping_or_stopping_during_an_unanswered_ask_ends_the_copy_once() {
    for end in ["close", "skip", "stop"] {
        let site = finding(UNANSWERED);
        let run = started(&site).await;
        let before = asks(&site);
        run.manager.hinted("social", Hinted::Word);
        asked(&site, before + 1).await;
        match end {
            "skip" => run.manager.skip_copy("social"),
            "stop" => run.manager.stop_send(),
            _ => run.manager.cancel_copy("social"),
        }
        if end == "stop" {
            run.manager.skip_copy("social");
        }
        let sent = run.ends().await;
        let ended = sent.iter().filter(|s| s.channel == "social" && !matches!(s.outcome, Outcome::Sending | Outcome::Open { .. })).count();
        assert_eq!(ended, 1, "{end}: {sent:?}");
        assert_ne!(site.record().state, State::Posted, "{end}: an unanswered ask records no copy");
        assert!(!went_on(&site) || end == "skip", "{end}");
    }
}

/// The page leaving the filled draft's editor asks at once, a redraw of the same editor and a change to
/// the same draft's address do not, and the leaving is asked once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn leaving_the_drafts_address_asks_once_and_staying_on_it_asks_nothing() {
    let site = finding(PUBLISHED);
    let run = started(&site).await;
    let before = asks(&site);
    for same in ["https://ada.social.example/edit/77", "https://ada.social.example/edit/77?again=1"] {
        run.manager.address_at("social", same);
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(asks(&site), before, "the same draft's editor is not leaving");
    run.manager.address_at("social", "https://ada.social.example/home");
    run.manager.address_at("social", "https://ada.social.example/home");
    let sent = run.ends().await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert_eq!(asks(&site), before + 1, "once");
}

/// A leaving that comes while the last look of an older hint is under way is asked about next, not dropped,
/// also when weaker hints follow it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_leaving_during_an_ask_is_kept_and_asked_after() {
    let site = finding(&format!("await new Promise(r => setTimeout(r, 250)); {DRAFT_STANDS}"));
    let run = started(&site).await;
    let before = asks(&site);
    run.manager.hinted("social", Hinted::Word);
    asked(&site, before + 3).await;
    run.manager.address_at("social", "https://ada.social.example/home");
    run.manager.hinted("social", Hinted::Word);
    asked(&site, before + 4).await;
    run.manager.cancel_copy("social");
    run.ends().await;
}

/// Hints that repeat while a round waits for its looks do not bring the looks forward.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_hints_keep_the_looks_to_their_own_times() {
    let site = finding(DRAFT_STANDS);
    let run = started(&site).await;
    let before = asks(&site);
    let began = std::time::Instant::now();
    run.manager.hinted("social", Hinted::Word);
    while asks(&site) < before + 3 {
        run.manager.hinted("social", Hinted::Word);
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    assert!(began.elapsed() >= std::time::Duration::from_millis(40), "the third look waits for its time: {:?}", began.elapsed());
    run.manager.cancel_copy("social");
    run.ends().await;
}

/// Once the send is stopped no hint asks the network again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stopped_send_asks_no_more() {
    let site = finding(DRAFT_STANDS);
    let run = started(&site).await;
    run.manager.stop_send();
    let before = asks(&site);
    run.manager.hinted("social", Hinted::Word);
    run.manager.address_at("social", "https://ada.social.example/home");
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(asks(&site), before);
    run.manager.skip_copy("social");
    run.ends().await;
}

/// A look asked because the watch took the page late may find the draft still standing; a later one finds it out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_opening_ask_that_first_finds_a_draft_posts_when_a_later_look_finds_it_out() {
    let site = finding(&format!("globalThis.__asked = (globalThis.__asked || 0) + 1; if (globalThis.__asked < 2) {{ {DRAFT_STANDS} }} {PUBLISHED}"));
    let run = started(&site).await;
    run.manager.hinted("social", Hinted::Opened);
    let sent = run.ends().await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert_eq!(site.record().state, State::Posted);
}

/// Looks that all find the draft record nothing, end, and a press after them is asked about and posted;
/// a press that comes while they run is kept and asked about once they end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_opening_ask_that_finds_only_a_draft_records_nothing_and_loses_no_press() {
    let site = finding(&format!("globalThis.__asked = (globalThis.__asked || 0) + 1; if (globalThis.__asked <= 7) {{ {DRAFT_STANDS} }} {PUBLISHED}"));
    let run = started(&site).await;
    let before = asks(&site);
    run.manager.hinted("social", Hinted::Opened);
    asked(&site, before + 1).await;
    run.manager.hinted("social", Hinted::Word);
    asked(&site, before + 6).await;
    assert_ne!(site.record().state, State::Posted, "drafts record nothing");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(asks(&site) <= before + 6, "each hint asks three times and no more");
    run.manager.hinted("social", Hinted::Word);
    let sent = run.ends().await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
}
