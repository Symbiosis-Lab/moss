//! A copy deleted on its network, or removed by the author: the page's link
//! goes and the channel turns off; only a definite answer counts.

use super::retry_tests::{channel, posted, publishes, run, site, NEVER, SOURCE, THROWS, UID, URL};
use super::*;
use crate::syndication::choose::{read_post, remove_copy, set_post};
use crate::syndication::record::{Handoff, RemoteRef, Rest};

const ABSENT: &str = "find_copy: async function () { return { success: true, copy: { absent: true } }; }";
const DELETES: &str = "delete_copy: async function () { return { success: true }; }";

/// A built page with a posted copy on `social`, its address listed as `syndicated`.
fn page(root: &Path, syndicated: &[&str]) -> (Records, ArticleMap) {
    let (records, articles) = site(root, State::Posted, posted);
    let listed = syndicated.iter().map(|u| format!("\"{u}\"")).collect::<Vec<_>>().join(", ");
    std::fs::write(root.join(SOURCE), format!("---\ntitle: A\nsyndicate: [social]\nsyndicated: [{listed}]\n---\nBody.\n")).unwrap();
    std::fs::create_dir_all(crate::moss_paths::MossPaths::new(root).build_dir()).unwrap();
    articles.save_linked(&root.join(".moss")).unwrap();
    (records, articles)
}

fn front(root: &Path, key: &str) -> Vec<String> {
    let content = std::fs::read_to_string(root.join(SOURCE)).unwrap();
    match moss_core::frontmatter::parse(&content).frontmatter.get(key) {
        Some(serde_yaml::Value::Sequence(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// Whether the page's chip for `social` is on, as the author sees it.
fn named(root: &Path) -> bool {
    read_post(root, SOURCE).unwrap().iter().any(|c| c.channel == "social" && c.on)
}

/// The page as the next build sees it, after the channel was turned off.
fn unnamed(mut articles: ArticleMap) -> ArticleMap {
    articles.articles.get_mut("a/").unwrap().syndicate = Some(vec![]);
    articles
}

async fn check(root: &Path) -> Vec<Outcome> {
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    super::super::found::check_copies(root, &manager, SOURCE, "https://example.org").await.into_iter().map(|s| s.outcome).collect()
}

/// The owner's case: a copy deleted on its network, then the page is opened.
#[tokio::test]
async fn a_copy_deleted_on_its_network_leaves_the_page_and_turns_its_channel_off() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[URL]);
    channel(root, &format!("{ABSENT}, publish_copy: {NEVER}"));
    assert_eq!(check(root).await, [Outcome::Deleted { url: URL.into() }]);
    assert!(front(root, "syndicated").is_empty());
    assert!(!named(root), "the channel is off until the author turns it on");
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote), (State::Due, None));
    assert!(run(root, &unnamed(articles), false, None).await.is_empty(), "nothing is posted again by itself");
}

/// Signed in to another account, the network has no such post there, though the copy is still up.
#[tokio::test]
async fn a_copy_missing_from_another_account_keeps_its_link() {
    for (signed_in, forgotten) in [("account: 'account-b'", false), ("signed_out: true", false), ("account: 'account-a'", true)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, _) = page(root, &[URL]);
        let mut record = records.get(UID, "social").unwrap();
        record.account = Some("account-a".into());
        records.save(&record).unwrap();
        channel(root, &format!("{ABSENT}, copy_account: async function () {{ return {{ success: true, copy: {{ {signed_in} }} }}; }}, publish_copy: {NEVER}"));
        assert_eq!(!check(root).await.is_empty(), forgotten, "{signed_in}");
        assert_eq!(front(root, "syndicated").is_empty(), forgotten, "{signed_in}");
        assert_eq!(named(root), !forgotten, "{signed_in}");
    }
}

#[tokio::test]
async fn a_failed_lookup_leaves_the_copy_and_its_link() {
    let refused = "find_copy: async function () { return { success: false, message: 'Internal Server Error', copy: { refused: { cause: 'network' } } }; }";
    let throws = format!("find_copy: async function () {{ {THROWS} }}");
    let found = "find_copy: async function () { return { success: true, copy: { id: '1', url: 'https://social.example.net/1' } }; }";
    for (case, lookup) in [("network down", throws.as_str()), ("server error", refused), ("still there", found)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, _) = page(root, &[URL]);
        channel(root, &format!("{lookup}, publish_copy: {NEVER}"));
        assert!(check(root).await.is_empty(), "{case}");
        assert_eq!(front(root, "syndicated"), [URL], "{case}");
        assert!(named(root), "{case}");
        assert_eq!(records.get(UID, "social").unwrap().state, State::Posted, "{case}");
    }
}

/// A link the author deletes from `syndicated` by hand means the same, and
/// the old copy is never taken back by a later lookup, whichever state sends
/// that lookup.
async fn a_link_deleted_from_the_page_forgets_its_copy(state: State, handoff: Option<Handoff>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[]);
    channel(root, &format!("find_copy: {NEVER}, publish_copy: {NEVER}"));
    assert_eq!(check(root).await, [Outcome::Deleted { url: URL.into() }]);
    assert!(!named(root));
    let mut r = records.get(UID, "social").unwrap();
    assert_eq!(r.state, State::Due);
    (r.state, r.handoff) = (state, handoff);
    records.save(&r).unwrap();
    channel(root, &format!("find_copy: async function () {{ return {{ success: true, copy: {{ id: '1', url: '{URL}' }} }}; }}, publish_copy: {NEVER}"));
    set_post(root, SOURCE, "social", true).unwrap();
    let out = run(root, &articles, true, Some(SOURCE)).await;
    assert!(!out.contains(&Outcome::Posted { url: URL.into() }), "{out:?}");
    assert!(front(root, "syndicated").is_empty());
}

#[tokio::test]
async fn a_link_deleted_from_the_page_is_not_taken_back_by_an_unconfirmed_send() {
    a_link_deleted_from_the_page_forgets_its_copy(State::Unconfirmed, None).await;
}

#[tokio::test]
async fn a_link_deleted_from_the_page_is_not_taken_back_by_a_scheduled_send() {
    let handoff = Handoff { id: Some("77".into()), open_url: Some("https://social.example.net/draft/77".into()), scheduled: true, ..Default::default() };
    a_link_deleted_from_the_page_forgets_its_copy(State::Scheduled, Some(handoff)).await;
}

#[tokio::test]
async fn remove_copy_deletes_it_once_and_clears_its_link() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[URL]);
    channel(root, &format!("{DELETES}, publish_copy: {NEVER}"));
    let chips = remove_copy(root, SOURCE, "social", true).unwrap();
    assert!(chips.iter().any(|c| c.channel == "social" && matches!(&c.rest, Rest::Removing { url } if url == URL)), "{chips:?}");
    assert!(!named(root));
    assert_eq!(run(root, &unnamed(articles.clone()), false, None).await, [Outcome::Deleted { url: URL.into() }]);
    assert!(front(root, "syndicated").is_empty());
    assert_eq!(records.get(UID, "social").unwrap().state, State::Due);
    assert!(run(root, &unnamed(articles), false, None).await.is_empty());
}

/// Remove copy sends only its page, as the app does: the removal ends there,
/// without asking the author to turn the channel back on.
#[tokio::test]
async fn remove_copy_sent_for_its_page_says_only_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, articles) = page(root, &[URL]);
    channel(root, &format!("{DELETES}, publish_copy: {NEVER}"));
    remove_copy(root, SOURCE, "social", true).unwrap();
    assert_eq!(run(root, &unnamed(articles), true, Some(SOURCE)).await, [Outcome::Deleted { url: URL.into() }]);
}

/// Offline: the removal waits, and the author can keep the copy after all.
#[tokio::test]
async fn a_removal_that_cannot_reach_its_network_waits_and_can_be_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[URL]);
    channel(root, &format!("delete_copy: async function () {{ {THROWS} }}, publish_copy: {NEVER}"));
    remove_copy(root, SOURCE, "social", true).unwrap();
    assert!(run(root, &unnamed(articles), false, None).await.is_empty());
    assert_eq!(records.get(UID, "social").unwrap().state, State::Removing);
    assert_eq!(front(root, "syndicated"), [URL]);
    remove_copy(root, SOURCE, "social", false).unwrap();
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote.map(|c| c.url)), (State::Posted, Some(URL.into())));
    // Keeping cancels the deletion only; the page's choice stays as the author left it.
    assert!(!named(root));
    assert_eq!(front(root, "syndicated"), [URL]);
}

/// A removal and then a publish, both made offline: the old copy goes first,
/// and exactly one new copy follows.
#[tokio::test]
async fn a_removal_then_a_publish_sends_one_new_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[URL]);
    channel(root, &format!("{DELETES}, {}", publishes("p")));
    remove_copy(root, SOURCE, "social", true).unwrap();
    set_post(root, SOURCE, "social", true).unwrap();
    let new = "https://social.example.net/p".to_string();
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Deleted { url: URL.into() }, Outcome::Posted { url: new.clone() }]);
    assert!(run(root, &articles, false, None).await.is_empty());
    assert_eq!(front(root, "syndicated"), [new]);
    assert_eq!(records.get(UID, "social").unwrap().state, State::Posted);
}

/// A check looks its copies up without holding the records' turn, so a
/// Publish pressed while it waits on the network still sends; and it forgets
/// only a copy still as it was looked up.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_during_a_slow_check_still_sends_and_a_changed_copy_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let (records, _) = page(&root, &[URL]);
    channel(&root, &format!("find_copy: async function () {{ await new Promise(r => setTimeout(r, 3000)); return {{ success: true, copy: {{ absent: true }} }}; }}, publish_copy: {NEVER}"));
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let checking = tokio::spawn({
        let root = root.clone();
        async move { super::super::found::check_copies(&root, &manager, SOURCE, "https://example.org").await.len() }
    });
    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
    {
        let turn = records.turn();
        assert!(turn.is_some(), "a send is not turned away while a check waits on the network");
        let mut r = records.get(UID, "social").unwrap();
        r.remote = Some(RemoteRef { id: "2".into(), url: "https://social.example.net/2".into() });
        records.save(&r).unwrap();
    }
    assert_eq!(checking.await.unwrap(), 0, "a copy changed meanwhile is not forgotten");
    assert_eq!(front(&root, "syndicated"), [URL]);
}

/// Two computers on one synced folder may both delete the same copy. A
/// channel answers a delete of a copy already gone as done (each plugin's
/// contract, tested there), so the stub here always succeeds.
#[tokio::test]
async fn two_computers_removing_one_copy_post_nothing_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = page(root, &[URL]);
    channel(root, &format!("{DELETES}, publish_copy: {NEVER}"));
    remove_copy(root, SOURCE, "social", true).unwrap();
    let stale = records.get(UID, "social").unwrap();
    assert_eq!(run(root, &unnamed(articles.clone()), false, None).await, [Outcome::Deleted { url: URL.into() }]);
    records.save(&stale).unwrap();
    assert_eq!(run(root, &unnamed(articles), false, None).await, [Outcome::Deleted { url: URL.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.again), (State::Due, 1));
    assert!(front(root, "syndicated").is_empty());
}
