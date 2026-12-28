//! A retry overwrites: one copy per post per channel, rewritten in place.

use super::*;
use crate::syndication::record::{RemoteRef, Rest, Stays};

pub(super) const SOURCE: &str = "a.md";
pub(super) const UID: &str = "aaaa0001";
pub(super) const URL: &str = "https://social.example.net/1";
pub(super) const DRAFT: &str = "{ success: true, copy: { handoff: { text: '', open_url: 'https://social.example.net/draft', id: 'd-2' } } }";
pub(super) const NEVER: &str = "async function () { throw new Error('must not be called'); }";

pub(super) fn channel(root: &Path, ops: &str) {
    let js = format!("{{ {ops} }}");
    if root.join(".moss/plugins/social").exists() {
        std::fs::write(root.join(".moss/plugins/social/main.bundle.js"), format!("window.SOCIALPlugin = {js};")).unwrap();
    } else {
        super::super::test_channel(root, "social", &js);
    }
}

/// Set one key of `name`'s `syndication` block.
pub(super) fn declare(root: &Path, name: &str, key: &str, value: serde_json::Value) {
    let path = root.join(".moss/plugins").join(name).join("manifest.json");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["contributes"]["channel"]["syndication"][key] = value;
    std::fs::write(path, manifest.to_string()).unwrap();
}

/// A site with one post and a record of it in `state`, shaped by `tweak`.
pub(super) fn site(root: &Path, state: State, tweak: impl FnOnce(&mut CopyRecord)) -> (Records, ArticleMap) {
    std::fs::write(root.join(SOURCE), "---\ntitle: A\n---\nBody.\n").unwrap();
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    let mut r = CopyRecord::due(UID, "social", SOURCE, "a/");
    r.state = state;
    r.form = Some(super::super::channel::Form::Short);
    tweak(&mut r);
    records.save(&r).unwrap();
    let post = crate::syndication::record::PublishedPost::fixture(serde_json::json!({
        "source_path": SOURCE, "title": "A", "content": "Body.\n", "url_path": "a/", "date": null, "uid": UID, "syndicate": ["social"]
    }));
    let mut articles = ArticleMap::default();
    post.put_in(root, &mut articles);
    (records, articles)
}

pub(super) fn posted(r: &mut CopyRecord) {
    r.remote = Some(RemoteRef { id: "1".into(), url: URL.into() });
    r.update_due = true;
}

/// A run; `press` is the retry of this one post's copy on the channel.
pub(super) async fn run(root: &Path, articles: &ArticleMap, retry: bool, only_source: Option<&str>) -> Vec<Outcome> {
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |_: &Sent| {};
    let channels = ["social".to_string()];
    let opts = SendOptions { retry: if retry { &channels } else { &[] }, only_source, ..SendOptions::test("https://example.org", &emit) };
    send_due(root, &manager, articles, &opts).await.unwrap().into_iter().map(|s| s.outcome).filter(|o| *o != Outcome::Sending).collect()
}

pub(super) fn refusal(cause: &str) -> String {
    format!("update_copy: async function () {{ return {{ success: false, copy: {{ refused: {{ cause: '{cause}' }} }} }}; }}")
}

pub(super) fn publishes(id: &str) -> String {
    format!("publish_copy: async function () {{ return {{ success: true, copy: {{ id: '{id}', url: 'https://social.example.net/{id}' }} }}; }}")
}

#[tokio::test]
async fn a_locked_refusal_keeps_the_copy_and_is_said_once_per_page_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, posted);
    channel(root, &refusal("locked"));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::AlreadyPosted { url: URL.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.stays == Some(Stays::Locked) && !r.update_due && r.remote.as_ref().unwrap().url == URL && r.state == State::Posted);
    assert!(run(root, &articles, false, None).await.is_empty(), "no page change, nothing said");

    channel(root, &format!("update_copy: {NEVER}"));
    let mut again = records.get(UID, "social").unwrap();
    again.update_due = true;
    records.save(&again).unwrap();
    assert_eq!(run(root, &articles, false, None).await, [Outcome::AlreadyPosted { url: URL.into() }], "a new page change meets the locked copy");
    assert!(!records.get(UID, "social").unwrap().update_due);
}

#[tokio::test]
async fn a_channel_without_update_copy_says_so_once_and_updates_after_it_gains_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, posted);
    channel(root, &publishes("p"));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::AlreadyPosted { url: URL.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.update_due && r.stays.is_none(), "the change is kept; only a refusal locks");
    for edited in [false, true] {
        assert!(matches!(r.rest(&Default::default(), edited), Rest::Out { .. }), "nothing goes to it, {edited}");
    }
    assert!(run(root, &articles, false, None).await.is_empty(), "said on the run that met the change");

    channel(root, "update_copy: async function () { return { success: true, copy: { id: '1', url: 'https://social.example.net/1' } }; }");
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Updated { url: URL.into() }]);
    assert!(!records.get(UID, "social").unwrap().update_due);
}

/// A copy the author listed by hand: its id is its address. X's plugin answers a
/// waiting draft for one, which would lose the posted copy.
#[tokio::test]
async fn a_copy_known_only_by_its_address_is_said_to_stay_and_posted_again_only_by_a_press() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, |r| { posted(r); r.remote.as_mut().unwrap().id = URL.into(); });
    channel(root, &format!("update_copy: async function () {{ return {DRAFT}; }}, {}", publishes("2")));
    assert_eq!(run(root, &articles, false, Some(SOURCE)).await, [Outcome::AlreadyPosted { url: URL.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote.as_ref().unwrap().url.as_str(), r.handoff.is_none(), r.update_due), (State::Posted, URL, true, false));
    assert_eq!(run(root, &articles, false, Some(SOURCE)).await, []);
    assert_eq!(run(root, &articles, true, Some(SOURCE)).await, [Outcome::Posted { url: "https://social.example.net/2".into() }]);
}

#[tokio::test]
async fn a_bulk_retry_leaves_a_scheduled_copy_and_a_locked_copy_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Scheduled, |_| {});
    channel(root, &format!("publish_copy: {NEVER}, find_copy: {NEVER}, update_copy: {NEVER}"));
    let before = records.get(UID, "social").unwrap();
    assert!(run(root, &articles, true, None).await.is_empty());
    assert_eq!(records.get(UID, "social").unwrap(), before);

    let (records, articles) = site(root, State::Posted, |r| { posted(r); r.stays = Some(Stays::Locked); r.update_due = false; });
    let before = records.get(UID, "social").unwrap();
    assert!(run(root, &articles, true, None).await.is_empty());
    assert_eq!(records.get(UID, "social").unwrap(), before);
}

/// The link and the channel go as in `found::forget`, whose tests cover what follows.
#[tokio::test]
async fn a_copy_whose_update_finds_it_deleted_is_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, posted);
    channel(root, &format!("update_copy: async function () {{ return {{ success: true, copy: {{ absent: true }} }}; }}, publish_copy: {NEVER}"));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Deleted { url: URL.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote), (State::Due, None));
}

#[tokio::test]
async fn the_press_posts_a_locked_copy_again_once() {
    for locked_before in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, State::Posted, |r| {
            posted(r);
            if locked_before { r.stays = Some(Stays::Locked); r.update_due = false; }
        });
        channel(root, &format!("{}, {}", publishes("p"), refusal("locked")));
        let out = run(root, &articles, true, Some(SOURCE)).await;
        assert_eq!(out, [Outcome::Posted { url: "https://social.example.net/p".into() }], "locked before: {locked_before}");
        let r = records.get(UID, "social").unwrap();
        assert!(r.stays.is_none() && r.remote.unwrap().id == "p");
        assert!(run(root, &articles, false, None).await.is_empty());
    }
}

/// Publish of one post with a channel on: every copy it will not send says why.
#[tokio::test]
async fn a_one_post_publish_says_why_it_sends_nothing() {
    let unknown = "find_copy: async function () { throw new Error('lookup down'); }";
    for (case, state, lookup) in [("unconfirmed", State::Unconfirmed, unknown)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (_, articles) = site(root, state, |_| {});
        channel(root, &format!("publish_copy: {NEVER}, update_copy: {NEVER}, {lookup}"));
        let out = run(root, &articles, false, Some(SOURCE)).await;
        assert!(matches!(&out[..], [Outcome::Unconfirmed { .. }]), "{case}: {out:?}");
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, mut articles) = site(root, State::Due, |_| {});
    articles.articles.get_mut("a/").unwrap().syndicate = Some(vec![]);
    channel(root, &format!("publish_copy: {NEVER}"));
    let before = records.get(UID, "social").unwrap();
    assert!(matches!(&run(root, &articles, false, Some(SOURCE)).await[..], [Outcome::Held { why: HeldWhy::NotNamed, .. }]));
    assert!(run(root, &articles, false, None).await.is_empty(), "a deploy says nothing of a channel the page dropped");
    assert_eq!(records.get(UID, "social").unwrap(), before);
}

pub(super) fn ops(publish: &str, update: &str, find: &str) -> String {
    format!("publish_copy: async function () {{ {publish} }}, update_copy: async function () {{ {update} }}, find_copy: async function () {{ {find} }}")
}

pub(super) const THROWS: &str = "throw new Error('lost or not expected');";
