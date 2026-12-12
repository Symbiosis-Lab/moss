//! A waiting draft is opened again: what its network's answers to the editor
//! say of it decides whether it is filled.

use super::turn_tests::*;
use super::*;
use crate::syndication::signals::tests::{declared, recorded};

pub(super) const DRAFT: &str = "https://ada.social.example/edit/77";

/// One waiting draft on `social`, then a due copy on `quiet`. `update_copy`
/// fills the draft while the editor gets `loaded`, runs `then`, and answers.
pub(super) struct Site {
    pub(super) dir: tempfile::TempDir,
    pub(super) desk: std::sync::Arc<PanelDesk>,
    pub(super) articles: ArticleMap,
    before: CopyRecord,
}

impl Site {
    pub(super) fn new(loaded: serde_json::Value, recordings: Option<serde_json::Value>) -> Self {
        Self::that(loaded, recordings, "")
    }

    fn that(loaded: serde_json::Value, recordings: Option<serde_json::Value>, then: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let js = format!("({{ update_copy: async function () {{ const invoke = globalThis.__TAURI__.core.invoke; \
            await invoke('set_action_panel_html', {{ html: '<p>editor</p>' }}); \
            let filled; try {{ filled = await invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], answer: {{ result: 'filled' }}, loaded: {loaded} }} }}); }} catch (e) {{ return {{ success: false, message: String(e) }}; }} {then} \
            return {{ success: true, copy: {{ handoff: {{ text: '', open_url: filled.url || 'refilled', id: '77' }} }} }}; }}, \
            publish_copy: async function () {{ return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://ada.social.example/edit/99', id: '99' }} }} }}; }} }})");
        super::super::test_channel(root, "social", &js);
        let plugin = root.join(".moss/plugins/social");
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
        manifest["domains"] = serde_json::json!(["social.example"]);
        let syndication = &mut manifest["contributes"]["channel"]["syndication"];
        syndication["editor"] = serde_json::json!(["short", "teaser"]);
        syndication["host_setting"] = "host".into();
        syndication["signals"] = declared();
        std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
        std::fs::write(plugin.join("config.json"), r#"{"host": "ada.social.example"}"#).unwrap();
        if let Some(recordings) = recordings {
            std::fs::write(plugin.join("recordings.json"), recordings.to_string()).unwrap();
        }
        posting_after(root, "quiet", 0);
        let articles = site(root, &["social", "quiet"]);
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let mut record = records.get(UID, "social").unwrap();
        record.state = State::HandedOff;
        record.update_due = true;
        (record.form, record.hash) = (Some(crate::syndication::channel::Form::Short), Some("the post before its last edit".into()));
        record.handoff = Some(super::super::record::Handoff { id: Some("77".into()), open_url: Some(DRAFT.into()), ..Default::default() });
        records.save(&record).unwrap();
        Self { desk: Default::default(), articles, before: records.get(UID, "social").unwrap(), dir }
    }

    /// Its draft was filled and shut before its page showed.
    fn unseen(mut self) -> Self {
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(self.dir.path()));
        self.before.handoff.as_mut().unwrap().unseen = true;
        records.save(&self.before).unwrap();
        self
    }

    async fn send(&self, retry: &[String]) -> Vec<Sent> {
        let (manager, emit) = (manager_at(self.dir.path(), &self.desk), |_: &Sent| {});
        let opts = SendOptions { only_source: Some("a.md"), retry, ..SendOptions::test("https://example.org", &emit) };
        let send = send_due(self.dir.path(), &manager, &self.articles, &opts);
        tokio::time::timeout(std::time::Duration::from_secs(20), send).await.expect("the send ends")
    }

    async fn publish(&self) -> Vec<Sent> {
        let sent = self.send(&[]).await;
        assert!(posted(&sent).contains(&("quiet", "https://quiet.example.net/1")), "the send goes on: {sent:?}");
        sent
    }

    /// Publish once more: `social` says the same, and no page opens.
    pub(super) async fn publish_again(&self) -> Vec<Sent> {
        let pages = self.desk.log.lock().unwrap().len();
        let sent = self.send(&[]).await;
        assert_eq!(self.desk.log.lock().unwrap().len(), pages, "no page opens");
        sent
    }

    /// The editor gets `now` from here on where it got `was`.
    fn answers(&self, was: &serde_json::Value, now: &serde_json::Value) {
        let bundle = self.dir.path().join(".moss/plugins/social/main.bundle.js");
        let js = std::fs::read_to_string(&bundle).unwrap();
        assert!(js.contains(&was.to_string()));
        std::fs::write(bundle, js.replace(&was.to_string(), &now.to_string())).unwrap();
    }

    /// The page goes live with `body`, its `syndicated:` naming `listed`.
    fn lands(&mut self, body: &str, listed: &str) {
        use crate::syndication::{landing, plan};
        let root = self.dir.path();
        let post = self.articles.articles.values_mut().next().unwrap();
        let url = post.url_path.clone();
        post.frontmatter.insert("syndicated".into(), serde_json::json!([listed]));
        crate::build::scan::article_bodies::give_bodies(root, &mut self.articles, &[(&url, body, None)]).unwrap();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let plans = plan::decide(&plan::PlanInputs {
            folder: root, articles: &self.articles, previously_live: None, edited_sources: &HashSet::from(["a.md".to_string()]),
            channels: &landing::channels(root), config: &crate::config::ConfigFile::parse("").unwrap(), site_url: Some("https://example.org"), choices: &Default::default(),
        }, &records);
        plan::apply(plans, &records, Some("https://example.org"), Some(&self.articles), &Default::default());
    }

    pub(super) fn record(&self) -> CopyRecord {
        Records::in_vault(&crate::moss_paths::MossPaths::new(self.dir.path())).get(UID, "social").unwrap()
    }

    fn filled(&self) -> bool {
        self.desk.log.lock().unwrap().iter().any(|l| l == "filled social")
    }

    fn closed(&self) -> bool {
        self.desk.log.lock().unwrap().iter().any(|l| l == "close social")
    }
}

fn loads(state: &str) -> serde_json::Value {
    serde_json::json!([{ "method": "GET", "path": "/api/v1/articles/77", "status": 200, "state": state, "url": "https://ada.social.example/p/77" }])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_published_draft_is_recorded_with_its_address_and_not_opened_again() {
    let site = Site::new(loads("live"), Some(recorded()));
    let sent = site.publish().await;
    assert!(posted(&sent).contains(&("social", "https://ada.social.example/p/77")), "{sent:?}");
    assert!(!site.filled() && site.closed());
    let record = site.record();
    assert_eq!((record.state, record.remote.unwrap().id, record.handoff, record.update_due), (State::Posted, "https://ada.social.example/p/77".to_string(), None, false));
    assert!(std::fs::read_to_string(site.dir.path().join("a.md")).unwrap().contains("https://ada.social.example/p/77"), "written to syndicated:");
    assert_eq!(site.publish_again().await.len(), 0, "nothing more to say of it");
}

/// The article is public, so a page that opened there would take the text into any
/// field like its editor's: a comment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_found_published_is_not_opened_when_its_page_changes() {
    let mut site = Site::new(loads("live"), Some(recorded()));
    site.publish().await;
    // Writing the address to `syndicated:` changes the page too.
    for body in ["Body.\n", "The author's next edit.\n"] {
        site.lands(body, "https://ada.social.example/p/77");
        assert!(site.record().update_due, "the publish saw the change: {body}");
        let sent = site.publish_again().await;
        assert!(sent.iter().any(|s| s.channel == "social" && matches!(&s.outcome, Outcome::AlreadyPosted { url } if url == "https://ada.social.example/p/77")), "{sent:?}");
        let record = site.record();
        assert_eq!((record.state, record.update_due, record.handoff), (State::Posted, false, None), "{body}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_scheduled_draft_is_not_filled_and_the_next_publish_does_not_open_it() {
    let site = Site::new(loads("timed"), Some(recorded()));
    let sent = site.publish().await;
    assert!(sent.iter().any(|s| matches!(&s.outcome, Outcome::HandedOff { scheduled: true, open_url: Some(url), .. } if url == DRAFT)), "{sent:?}");
    assert!(!site.filled() && site.closed());
    let record = site.record();
    assert_eq!((record.state, record.update_due), (State::HandedOff, false));
    let sent = site.publish_again().await;
    assert!(matches!(&sent[0].outcome, Outcome::HandedOff { scheduled: true, .. }), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_that_is_still_one_is_filled_again() {
    let site = Site::new(loads("draft"), Some(recorded()));
    site.publish().await;
    assert!(site.filled());
    assert_eq!(site.record().handoff.unwrap().open_url.as_deref(), Some("refilled"));
}

/// The page is left open on the draft as it was, and so is its record but for the mark.
/// A publish does not open it again; the author's press does, and reads it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_moss_cannot_place_is_left_as_it_was() {
    for loaded in [serde_json::json!([]), loads("in_review")] {
        let site = Site::new(loaded.clone(), Some(recorded()));
        let sent = site.publish().await;
        assert!(!site.filled() && !site.closed(), "{loaded}");
        assert!(sent.iter().any(|s| s.channel == "social" && s.left.is_some()), "looked at once its page is shut: {sent:?}");
        let record = site.record();
        let marked = site.before.handoff.clone().map(|h| super::super::record::Handoff { unread: true, ..h });
        assert_eq!((record.state, record.handoff, record.hash, record.update_due), (State::HandedOff, marked, site.before.hash.clone(), false), "{loaded}");
        let sent = site.publish_again().await;
        assert!(matches!(&sent[0].outcome, Outcome::LeftAsItWas { .. }), "{sent:?}");

        site.answers(&loaded, &loads("draft"));
        assert!(matches!(&site.send(&["social".into()]).await[0].outcome, Outcome::HandedOff { .. }), "{loaded}");
        assert!(site.filled(), "{loaded}");
    }
}

/// The network has no such draft any more: the run makes a new one, with no press to retry.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_network_no_longer_has_is_made_again_in_the_same_run() {
    let site = Site::new(serde_json::json!("gone"), Some(recorded()));
    let sent = site.publish().await;
    let social: Vec<_> = sent.iter().filter(|s| s.channel == "social").map(|s| &s.outcome).collect();
    assert!(matches!(social.last(), Some(Outcome::HandedOff { open_url: Some(url), .. }) if url.ends_with("/edit/99")), "{sent:?}");
    let draft = site.record().handoff.unwrap();
    assert_eq!(draft.id.as_deref(), Some("99"), "the stale id is replaced");
    assert!(!site.filled());
}

/// The editor opened the draft and heard no answer about it, so nothing went in: the
/// run says so, and not "saved" with what an earlier fill left out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_update_never_leaves_silently() {
    let site = Site::new(serde_json::json!([]), Some(recorded()));
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(site.dir.path()));
    let mut record = site.record();
    record.handoff.as_mut().unwrap().missing = vec!["a.png".into(), "b.png".into(), "cover".into()];
    records.save(&record).unwrap();
    let sent = site.publish().await;
    let social: Vec<_> = sent.iter().filter(|s| s.channel == "social").map(|s| &s.outcome).collect();
    assert_eq!(social.last(), Some(&&Outcome::LeftAsItWas { open_url: Some(DRAFT.into()) }), "{sent:?}");
    assert!(!site.filled());
}

/// A fill went in, then the next fill heard nothing of the draft: the sheet names what
/// this run's fill left out, not what an earlier run's did.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_filled_then_unread_names_only_this_fills_miss() {
    let unheard = "await invoke('fill_browser_panel', { fill: { title: 'A', parts: [], answer: { result: 'filled' }, loaded: [] } });";
    let site = Site::that(loads("draft"), Some(recorded()), unheard);
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap();
    let first = format!("answer: {{ result: 'filled' }}, loaded: {}", loads("draft"));
    assert!(js.contains(&first));
    std::fs::write(&bundle, js.replacen(&first, &format!("answer: {{ result: 'filled', url: '{DRAFT}', missing: ['title'] }}, loaded: {}", loads("draft")), 1)).unwrap();
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(site.dir.path()));
    let mut record = site.record();
    record.handoff.as_mut().unwrap().missing = vec!["a.png".into(), "b.png".into(), "cover".into()];
    records.save(&record).unwrap();
    let sent = site.publish().await;
    assert!(site.filled());
    let social = sent.iter().filter(|s| s.channel == "social").map(|s| &s.outcome).next_back();
    assert!(matches!(social, Some(Outcome::HandedOff { missing, .. }) if missing == &["title"]), "{sent:?}");
    assert_eq!(site.record().handoff.unwrap().missing, ["title"]);
}

/// What this run put in a draft it then could not read is still there to publish.
#[test]
fn a_draft_this_run_filled_is_said_saved_though_left_unread() {
    let site = Site::new(serde_json::json!([]), Some(recorded()));
    let mut record = site.record();
    record.handoff.as_mut().unwrap().missing = vec!["a.png".into()];
    let saved = Outcome::HandedOff { text: String::new(), open_url: Some(DRAFT.into()), missing: vec!["a.png".into()], scheduled: false };
    assert_eq!(Outcome::left_unread(&mut record.clone(), true), saved);
    assert_eq!(Outcome::left_unread(&mut record, false), Outcome::LeftAsItWas { open_url: Some(DRAFT.into()) });
    assert!(record.handoff.unwrap().unread, "not opened again unasked");
}

/// What the page answers once its wait has ended starts no fill in that send.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_moss_could_not_place_is_not_filled_by_a_later_answer() {
    let late = format!("await invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], answer: {{ result: 'filled' }}, loaded: {} }} }}).catch(() => {{}});", loads("draft"));
    let site = Site::that(loads("in_review"), Some(recorded()), &late);
    site.publish().await;
    assert!(!site.filled() && site.record().handoff.unwrap().unread);
}

/// The author is at work in that page, so one the plugin shows next does not end its hook.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_moss_cannot_place_keeps_its_hook_past_a_second_page() {
    let grace = crate::plugins::manager::copies::CLOSED_PAGE_GRACE.as_millis() + 500;
    let page = "await invoke('set_action_panel_html', { html: '<p>next</p>' });";
    let site = Site::that(loads("in_review"), Some(recorded()), &format!("{page} await new Promise(r => setTimeout(r, {grace})); {page}"));
    site.publish().await;
    assert_eq!(site.desk.log.lock().unwrap().iter().filter(|l| *l == "page social").count(), 3);
}

/// The author may have published a draft they saw, and nothing here can tell.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_saw_is_left_where_no_recording_proves_the_signals() {
    let site = Site::new(loads("draft"), None);
    site.publish().await;
    assert!(site.desk.log.lock().unwrap().is_empty(), "its page is not opened");
    assert!(site.record().handoff.unwrap().unread);
}

/// One shut before it showed holds only what moss put there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_never_saw_is_filled_again_where_no_recording_proves_the_signals() {
    let site = Site::new(loads("draft"), None).unseen();
    site.publish().await;
    assert!(site.filled(), "its page is opened and filled");
    let handoff = site.record().handoff.unwrap();
    assert_eq!((handoff.unread, handoff.unseen, handoff.open_url.as_deref()), (false, false, Some("refilled")));
}

/// An ordinary publish explicitly selects a recorded article after a previous
/// unread lookup. Both hooks leave evidence, including an accidental new post.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_draft_updates_only_the_selected_copy_on_its_original_account() {
    use crate::syndication::channel::Form;
    use crate::syndication::record::Handoff;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let articles = site(root, &["linkedin"]);
    let js = format!(r#"({{
        copy_account: async () => ({{ success: true, copy: {{ account: "owner" }} }}),
        publish_copy: async () => ({{ success: true, copy: {{ id: "new", url: "https://example.org/new" }} }}),
        update_copy: async job => {{
            if (job.form !== "long" || job.previous.id !== "77" || job.previous.url !== "{DRAFT}") throw Error("wrong article");
            const invoke = globalThis.__TAURI__.core.invoke;
            await invoke('set_action_panel_html', {{ html: '<p>editor</p>' }});
            await invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], loaded: {}, answer: {{ result: 'filled' }} }} }});
            return {{ success: true, copy: {{ handoff: {{ text: '', id: "77", open_url: "{DRAFT}" }} }} }};
        }}
    }})"#, loads("draft"));
    super::super::test_channel(root, "linkedin", &js);
    let plugin = root.join(".moss/plugins/linkedin");
    let manifest_file = plugin.join("manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest_file).unwrap()).unwrap();
    manifest["domains"] = serde_json::json!(["social.example"]);
    let spec = &mut manifest["contributes"]["channel"]["syndication"];
    spec["forms"] = serde_json::json!(["long"]);
    spec["editor"] = serde_json::json!(["long"]);
    spec["signals"] = declared();
    spec["signals"]["address"] = "https://ada.social.example/edit/{id}".into();
    std::fs::write(manifest_file, manifest.to_string()).unwrap();
    std::fs::write(plugin.join("recordings.json"), recorded().to_string()).unwrap();
    let desk = Default::default();
    let manager = manager_at(root, &desk);
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    let mut record = records.get(UID, "linkedin").unwrap();
    record.state = State::HandedOff;
    record.form = Some(Form::Long);
    record.account = Some("owner".into());
    record.handoff = Some(Handoff { id: Some("77".into()), open_url: Some(DRAFT.into()), unread: true, ..Default::default() });
    let selected = ResumeDraft::of(&record, &manager.copy_channels()["linkedin"]).unwrap();
    let emit = |_: &Sent| {};
    let mut opts = SendOptions { only_source: Some("a.md"), ..SendOptions::test("https://example.org", &emit) };
    records.save(&record).unwrap();
    send_due(root, &manager, &articles, &opts).await;
    assert!(desk.log.lock().unwrap().is_empty(), "normal publish leaves the unread editor alone");

    opts.resume_draft = Some(&selected);
    opts.only_source = None;
    send_due(root, &manager, &articles, &opts).await;
    assert!(desk.log.lock().unwrap().is_empty(), "background publish never takes the selection");

    opts.only_source = Some("a.md");
    let mut changed = record.clone();
    changed.state = State::Due;
    records.save(&changed).unwrap();
    let sent = send_due(root, &manager, &articles, &opts).await;
    assert!(matches!(sent.as_slice(), [Sent { outcome: Outcome::Held { .. }, .. }]), "{sent:?}");
    assert_eq!(records.get(UID, "linkedin").unwrap().state, State::Due, "no new post if the record changed");

    let other = ResumeDraft { account: "other".into(), ..selected.clone() };
    changed = record.clone();
    changed.account = Some("other".into());
    changed.held_for_account = true; // A new explicit selection must explain even a previously reported mismatch.
    records.save(&changed).unwrap();
    opts.resume_draft = Some(&other);
    let sent = send_due(root, &manager, &articles, &opts).await;
    assert!(matches!(sent.as_slice(), [Sent { outcome: Outcome::Held { why: HeldWhy::OtherAccount, .. }, .. }]), "{sent:?}");
    assert!(desk.log.lock().unwrap().is_empty(), "a different current account never opens the editor");

    records.save(&record).unwrap();
    opts.resume_draft = Some(&selected);
    let sent = send_due(root, &manager, &articles, &opts).await;
    assert!(desk.log.lock().unwrap().iter().any(|line| line == "filled linkedin"), "{sent:?}");
    let saved = records.get(UID, "linkedin").unwrap();
    assert_eq!((saved.state, saved.draft()), (State::HandedOff, record.draft()));

    let bundle = plugin.join("main.bundle.js");
    let previous = std::fs::read_to_string(&bundle).unwrap();
    let mut other_draft = loads("draft");
    other_draft[0]["path"] = "/api/v1/articles/78".into();
    for seen in [loads("live"), loads("timed"), loads("unrecognized"), other_draft] {
        records.save(&record).unwrap();
        let desk = Default::default();
        std::fs::write(&bundle, previous.replace(&loads("draft").to_string(), &seen.to_string())).unwrap();
        let sent = send_due(root, &manager_at(root, &desk), &articles, &opts).await;
        let log = desk.log.lock().unwrap();
        assert!(log.iter().any(|event| event == "fill linkedin"), "the editor was checked: {sent:?}");
        assert!(!log.iter().any(|event| event == "filled linkedin"), "left untouched: {seen}");
        assert!(!sent.iter().any(|s| matches!(&s.outcome, Outcome::Posted { url } if url.ends_with("/new"))));
    }

}
