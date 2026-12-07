//! What a look at a draft whose page is shut records, and what it leaves alone.

use super::*;
use crate::syndication::record::{Handoff, RemoteRef};
use crate::syndication::signals::tests::{declared, recorded};
use crate::syndication::channel::Form;

const UID: &str = "aaaa0001";
const DRAFT: &str = "https://ada.social.example/edit/77";
const LIVE: &str = "https://ada.social.example/p/77";
/// `find_copy` finds it at [`LIVE`].
const FINDS: &str = "return { success: true, copy: { id: 'f', url: 'https://ada.social.example/p/77' } };";

struct Site { dir: tempfile::TempDir, manager: Arc<PluginManager> }

impl Site {
    /// The draft 77 waits on `social`, which is asked by a load, or by `find`.
    fn new(find: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.md"), "---\ntitle: A\n---\nBody.\n").unwrap();
        let find_copy = find.map(|js| format!("find_copy: async function (job) {{ if (job.previous.id !== '77') throw new Error('asked for another'); {js} }}")).unwrap_or_default();
        super::super::test_channel(root, "social", &format!("({{ {find_copy} }})"));
        let plugin = root.join(".moss/plugins/social");
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
        manifest["domains"] = serde_json::json!(["social.example"]);
        let syndication = &mut manifest["contributes"]["channel"]["syndication"];
        syndication["editor"] = serde_json::json!(["short"]);
        if find.is_some() {
            syndication["finds_drafts"] = true.into();
        } else {
            syndication["host_setting"] = "host".into();
            syndication["signals"] = declared();
            std::fs::write(plugin.join("config.json"), r#"{"host": "ada.social.example"}"#).unwrap();
            std::fs::write(plugin.join("recordings.json"), recorded().to_string()).unwrap();
        }
        std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let site = Self { dir, manager };
        let mut record = CopyRecord::due(UID, "social", "a.md", "a/");
        (record.state, record.form) = (State::HandedOff, Some(Form::Short));
        record.handoff = Some(Handoff { id: Some("77".into()), open_url: Some(DRAFT.into()), ..Default::default() });
        record.post = Some(Box::new(serde_json::from_value(serde_json::json!({ "article": {
            "source_path": "a.md", "title": "A", "content": "Body.\n", "url_path": "a/", "date": null, "uid": UID, "syndicate": ["social"]
        } })).unwrap()));
        site.records().save(&record).unwrap();
        site
    }

    fn records(&self) -> Records { Records::in_vault(&crate::moss_paths::MossPaths::new(self.dir.path())) }
    fn record(&self) -> CopyRecord { self.records().get(UID, "social").unwrap() }
    fn left(&self) -> Left { Left::of(&self.record()).unwrap() }

    /// Look; the draft's load gets `seen`, and `meanwhile` happens before the answer is read.
    async fn look(&self, seen: &serde_json::Value, meanwhile: impl FnOnce(&Self)) -> Option<Sent> {
        let left = self.left();
        look(self.dir.path(), &self.manager, &left, "https://example.org", |draft| async move {
            assert_eq!((draft.id.as_str(), draft.url.as_str()), ("77", DRAFT));
            meanwhile(self);
            serde_json::from_value(seen.clone()).unwrap()
        }).await
    }
}

fn loads(status: u16, state: &str) -> serde_json::Value {
    serde_json::json!([{ "method": "GET", "path": "/api/v1/articles/77", "status": status, "state": state, "url": LIVE }])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_that_is_out_is_recorded() {
    // A draft left unread (moss opened it but could not read its state) gets the same look.
    for (find, seen, unread) in [(None, loads(200, "live"), false), (Some(FINDS), serde_json::Value::Null, false), (None, loads(200, "live"), true)] {
        let site = Site::new(find);
        let mut record = site.record();
        record.handoff.as_mut().unwrap().unread = unread;
        site.records().save(&record).unwrap();
        let sent = site.look(&seen, |_| ()).await.expect("said");
        assert_eq!(sent.outcome, super::super::send::Outcome::Posted { url: LIVE.into() });
        assert_eq!((site.record().state, site.record().remote.map(|r| r.url)), (State::Posted, Some(LIVE.to_string())));
        assert!(std::fs::read_to_string(site.dir.path().join("a.md")).unwrap().contains(LIVE), "the page lists it");
    }
    let timed = "return { success: true, copy: { handoff: { text: '', open_url: 'x', id: '77', scheduled: true } } };";
    for (find, seen) in [(None, loads(200, "timed")), (Some(timed), serde_json::Value::Null)] {
        let site = Site::new(find);
        site.look(&seen, |_| ()).await.expect("said");
        assert!(site.record().state == State::HandedOff && site.record().handoff.unwrap().scheduled);
    }
}

/// Every answer but "it is out" leaves the record's bytes as they were. That it
/// was asked shows in what the next look gets: the hook finds it the second time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn any_other_answer_changes_no_byte() {
    let other = "return { success: true, copy: { handoff: { text: '', open_url: 'x', id: '78', scheduled: true } } };";
    let draft = "return { success: true, copy: { draft: true, handoff: { text: '', open_url: 'x', id: '77' } } };";
    for (what, find, seen) in [
        ("a draft", None, loads(200, "draft")),
        ("a word it does not know", None, loads(200, "odd")),
        ("a failure", None, loads(500, "live")),
        ("a sign-in page", None, serde_json::json!([])),
        ("looked up: a draft", Some(draft), serde_json::Value::Null),
        ("looked up: another draft", Some(other), serde_json::Value::Null),
        ("looked up: gone", Some("return { success: true, copy: { absent: true } };"), serde_json::Value::Null),
        ("looked up: refused", Some("return { success: false, message: 'signed out', copy: { refused: { cause: 'auth' } } };"), serde_json::Value::Null),
        ("looked up: lost", Some("throw new Error('lost');"), serde_json::Value::Null),
    ] {
        let then_live = find.map(|js| format!("if (globalThis.asked) {{ {FINDS} }} globalThis.asked = true; {js}"));
        let site = Site::new(then_live.as_deref());
        let file = crate::moss_paths::MossPaths::new(site.dir.path()).deploy_dir().join("copies/aaaa0001.social.json");
        let before = std::fs::read(&file).unwrap();
        let opened = std::cell::Cell::new(false);
        assert_eq!(site.look(&seen, |_| opened.set(true)).await, None, "{what}");
        assert_eq!(std::fs::read(&file).unwrap(), before, "{what}");
        assert_eq!(opened.get(), find.is_none(), "{what}");
        assert!(site.look(&loads(200, "live"), |_| ()).await.is_some(), "{what}: asked");
    }
}

/// Between the question and the answer the author published again, made a new
/// draft, or a press was heard: what is there now stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_that_moved_on_is_left_alone() {
    let moved: [fn(&mut CopyRecord); 3] = [
        |r| r.handoff.as_mut().unwrap().id = Some("78".into()),
        |r| r.state = State::Due,
        |r| { r.state = State::Posted; r.remote = Some(RemoteRef { id: "1".into(), url: "https://ada.social.example/p/1".into() }); r.handoff = None; },
    ];
    for change in moved {
        let site = Site::new(None);
        let now = std::cell::RefCell::new(None);
        let sent = site.look(&loads(200, "live"), |s| {
            let mut record = s.record();
            change(&mut record);
            s.records().save(&record).unwrap();
            *now.borrow_mut() = Some(s.record());
        }).await;
        assert_eq!((sent, Some(site.record())), (None, now.into_inner()));
    }
}
