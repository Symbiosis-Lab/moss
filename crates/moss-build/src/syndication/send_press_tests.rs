//! The author presses Publish in the network's own editor: which of the page's
//! answers then says that the draft moss filled is out.

use super::turn_tests::*;
use super::*;
use crate::syndication::signals::tests::{declared, press, recorded};

pub(super) const DRAFT: &str = "https://ada.social.example/edit/77";
const LIVE: &str = "https://ada.social.example/p/900";

/// A site where `social` fills a draft and waits for the author, with `quiet`
/// and `zeta` after it; `zeta` opens an editor of its own.
pub(super) struct Site {
    pub(super) dir: tempfile::TempDir,
    pub(super) desk: std::sync::Arc<PanelDesk>,
    pub(super) articles: ArticleMap,
}

pub(super) fn opened(recordings: Option<serde_json::Value>) -> Site {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let page = |name: &str| format!("await globalThis.__TAURI__.core.invoke('set_action_panel_html', {{ html: '<p>{name}</p>' }});");
    let fills = format!("async function () {{ {} await globalThis.__TAURI__.core.invoke('fill_browser_panel', \
        {{ fill: {{ title: 'A', parts: [], answer: {{ result: 'filled', url: '{DRAFT}' }} }} }}); await new Promise(() => {{}}); }}", page("social"));
    super::super::test_channel(root, "social", &format!("({{ publish_copy: {fills}, update_copy: {fills} }})"));
    let plugin = root.join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["domains"] = serde_json::json!(["social.example"]);
    let syndication = &mut manifest["contributes"]["channel"]["syndication"];
    syndication["editor"] = serde_json::json!(["short", "teaser"]);
    syndication["host_setting"] = "host".into();
    syndication["signals"] = declared();
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    std::fs::write(plugin.join("config.json"), r#"{"host": "ada.social.example"}"#).unwrap(); // allow:raw_write test fixture site
    if let Some(recordings) = recordings {
        std::fs::write(plugin.join("recordings.json"), recordings.to_string()).unwrap(); // allow:raw_write test fixture site
    }
    std::fs::write(plugin.join("main.bundle.js"), format!("window.SOCIALPlugin = {{ publish_copy: {fills}, update_copy: {fills} }};")).unwrap(); // allow:raw_write test fixture site
    posting_after(root, "quiet", 0);
    super::super::test_channel(root, "zeta", &format!("({{ publish_copy: async function () {{ {} return {{ success: true, copy: {{ id: '1', url: 'https://zeta.example.net/1' }} }}; }} }})", page("zeta")));
    let manifest = root.join(".moss/plugins/zeta/manifest.json");
    let mut zeta: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    zeta["contributes"]["channel"]["syndication"]["editor"] = serde_json::json!(["short", "teaser"]);
    std::fs::write(manifest, zeta.to_string()).unwrap(); // allow:raw_write test fixture site
    let articles = site(root, &["social", "quiet", "zeta"]);
    Site { dir, desk: Default::default(), articles }
}

impl Site {
    pub(super) fn record(&self) -> CopyRecord {
        Records::in_vault(&crate::moss_paths::MossPaths::new(self.dir.path())).get(UID, "social").unwrap()
    }

    pub(super) async fn publish_again(&self) -> Vec<Sent> {
        let (manager, emit) = (manager_at(self.dir.path(), &self.desk), |_: &Sent| {});
        let opts = SendOptions { only_source: Some("a.md"), ..SendOptions::test("https://example.org", &emit) };
        send_due(self.dir.path(), &manager, &self.articles, &opts).await
    }
}

/// Publish; once `social`'s draft is filled, its page gets `answers`. `shut`: the
/// author closes the panel first. A draft nothing is said of is shut after them.
async fn pressing(site: &Site, answers: &[serde_json::Value], shut: bool) -> Vec<Sent> {
    let (root, articles, manager) = (site.dir.path().to_path_buf(), site.articles.clone(), manager_at(site.dir.path(), &site.desk));
    let sending = manager.clone();
    let send = tokio::spawn(async move {
        let emit = |_: &Sent| {};
        let opts = SendOptions { only_source: Some("a.md"), ..SendOptions::test("https://example.org", &emit) };
        send_due(&root, &sending, &articles, &opts).await
    });
    let filled = async { while !site.desk.log.lock().unwrap().iter().any(|l| l == "fill social") { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), filled).await.expect("the draft is filled");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    if shut {
        manager.cancel_copy("social");
    }
    let seen: Vec<_> = answers.iter().map(|a| serde_json::from_value(a.clone()).unwrap()).collect();
    if !manager.pressed("social", &seen) {
        manager.cancel_copy("social");
    }
    let sent = tokio::time::timeout(std::time::Duration::from_secs(20), send).await.expect("the send ends").unwrap();
    assert!(!manager.pressed("social", &seen), "the watch's next look at the same page reads nothing once the copy settled");
    sent
}

pub(super) fn went_on(site: &Site) -> bool {
    site.desk.log.lock().unwrap().iter().any(|l| l == "page zeta")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_publishes_is_posted_and_the_next_channel_opens() {
    let site = opened(Some(recorded()));
    let sent = pressing(&site, &[press(200, "draft"), press(200, "live")], false).await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert!(went_on(&site));
    let record = site.record();
    assert_eq!((record.state, record.remote.unwrap().url, record.handoff), (State::Posted, LIVE.to_string(), None));
    assert!(std::fs::read_to_string(site.dir.path().join("a.md")).unwrap().contains(LIVE), "written to syndicated:");
}

/// LinkedIn's own manifest signals and recordings, as its plugin ships them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_linkedin_article_published_in_its_editor_is_posted() {
    let send = super::fixtures::LinkedinSend::start().await;
    assert!(send.manager.pressed(send.channel, &send.publish), "the press ends the copy");
    let live = send.live;
    let (record, source) = send.finish().await;
    assert_eq!((record.state, record.remote.unwrap().url, record.handoff), (State::Posted, live.to_string(), None));
    assert!(source.contains(live), "written to syndicated:");
}

/// A fill refused because the LinkedIn draft held other text: the editor
/// stays with the author, and their press on Publish still records the copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_linkedin_article_published_after_a_refused_fill_is_posted() {
    let send = super::fixtures::LinkedinSend::refused().await;
    assert!(send.manager.pressed(send.channel, &send.publish), "the press ends the copy");
    let live = send.live;
    let (record, source) = send.finish().await;
    assert_eq!((record.state, record.remote.unwrap().url), (State::Posted, live.to_string()));
    assert!(source.contains(live), "written to syndicated:");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_schedules_keeps_its_address_and_is_not_opened_again() {
    let site = opened(Some(recorded()));
    let sent = pressing(&site, &[press(200, "timed")], false).await;
    assert!(sent.iter().any(|s| matches!(&s.outcome, Outcome::HandedOff { scheduled: true, open_url: Some(url), .. } if url == DRAFT)), "{sent:?}");
    assert!(went_on(&site));
    let (record, draft) = (site.record(), site.record().handoff.unwrap());
    assert_eq!((record.state, record.form, draft.id.as_deref()), (State::Scheduled, Some(crate::syndication::channel::Form::Short), Some("77")));
    let pages = site.desk.log.lock().unwrap().len();
    site.publish_again().await;
    assert_eq!(site.desk.log.lock().unwrap().len(), pages, "no page opens");
}

/// The answer to the press comes while the panel is closing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_press_answered_as_the_panel_closes_counts_and_the_send_stays_stopped() {
    let site = opened(Some(recorded()));
    let sent = pressing(&site, &[press(200, "live")], true).await;
    assert!(posted(&sent).contains(&("social", LIVE)), "{sent:?}");
    assert!(!went_on(&site));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_else_the_page_answers_is_a_press() {
    let with = |key: &str, value: &str| {
        let mut answer = press(200, "live");
        answer[key] = value.into();
        answer
    };
    let mut no_load = recorded();
    no_load["published_load"] = serde_json::Value::Null;
    let mut wrong = Vec::new();
    for (what, recordings, answer, state) in [
        ("a saved draft", Some(recorded()), press(200, "draft"), State::Unconfirmed),
        ("a refused click", Some(recorded()), press(422, "live"), State::Unconfirmed),
        ("another draft", Some(recorded()), with("draft", "78"), State::Unconfirmed),
        ("an address elsewhere", Some(recorded()), with("url", "https://elsewhere.example/p/900"), State::Unconfirmed),
        ("no recordings", None, press(200, "live"), State::Unconfirmed),
        // An article that was live before is never told from its draft, and its editor saves it as one that is.
        ("a press proven without a load", Some(no_load), press(200, "live"), State::Unconfirmed),
    ] {
        let site = opened(recordings);
        pressing(&site, &[answer], false).await;
        let record = site.record();
        // A page shut on a channel whose load nothing reads proves nothing: unconfirmed, never posted and never due.
        if (record.state, record.remote.is_some(), went_on(&site)) != (state, false, false) {
            wrong.push(format!("{what}: {:?}, went on {}", record.state, went_on(&site)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Its editor answers an edit as it does a first publish.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_of_a_posted_copy_is_not_a_press() {
    let site = opened(Some(recorded()));
    let mut record = site.record();
    (record.state, record.update_due, record.form) = (State::Posted, true, Some(crate::syndication::channel::Form::Short));
    record.remote = Some(super::super::record::RemoteRef { id: "77".into(), url: "https://ada.social.example/p/first".into() });
    Records::in_vault(&crate::moss_paths::MossPaths::new(site.dir.path())).save(&record).unwrap();
    pressing(&site, &[press(200, "live")], false).await;
    assert_eq!(site.record().remote.unwrap().url, "https://ada.social.example/p/first");
    assert!(!went_on(&site));
}
