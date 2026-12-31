//! What a send does with a copy in each state, whatever its channel answers.

use super::retry_tests::{channel, declare, ops, posted, publishes, run, site, NEVER, SOURCE, THROWS, UID, URL};
use super::*;
use crate::syndication::record::{Rest, Stays};

const FOUND: &str = "https://social.example.net/found";

fn finds(answer: &str) -> String {
    format!("find_copy: async function () {{ return {answer}; }}")
}

fn finds_a_copy() -> String {
    finds(&format!("{{ success: true, copy: {{ id: 'f', url: '{FOUND}' }} }}"))
}

/// A channel that numbers its posts, so a second publish shows as `/2`.
fn counting_publisher() -> String {
    "publish_copy: (() => { let n = 0; return async function () { n += 1; return { success: true, copy: { id: String(n), url: 'https://social.example.net/' + n } }; }; })()".into()
}

#[tokio::test]
async fn an_interrupted_send_on_a_channel_without_a_key_is_adopted_when_the_network_holds_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Sending, |_| {});
    channel(root, &format!("{}, {}", publishes("p"), finds_a_copy()));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::posted(FOUND)]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote.map(|c| c.url)), (State::Posted, Some(FOUND.into())));
    assert!(std::fs::read_to_string(root.join(SOURCE)).unwrap().contains(FOUND), "syndicated: names the adopted copy");
}

#[tokio::test]
async fn an_unconfirmed_copy_is_adopted_when_the_network_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Unconfirmed, |r| r.reason = Some("lost answer".into()));
    channel(root, &format!("{}, {}", publishes("p"), finds_a_copy()));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::posted(FOUND)]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.reason, r.remote.map(|c| c.url)), (State::Posted, None, Some(FOUND.into())));
}

#[tokio::test]
async fn an_interrupted_send_the_network_has_no_copy_of_is_published_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Sending, |_| {});
    channel(root, &format!("{}, {}", counting_publisher(), finds("{ success: true, copy: { absent: true } }")));
    let first = Outcome::posted("https://social.example.net/1");
    assert_eq!(run(root, &articles, false, None).await, [first]);
    assert_eq!(records.get(UID, "social").unwrap().state, State::Posted);
    assert!(run(root, &articles, false, None).await.is_empty(), "nothing is sent a second time");
    assert_eq!(records.get(UID, "social").unwrap().remote.unwrap().id, "1");
}

#[tokio::test]
async fn an_interrupted_send_whose_lookup_fails_stays_unconfirmed_and_sends_nothing() {
    for lookup in [finds("{ success: false, message: 'down' }"), "find_copy: async function () { throw new Error('offline'); }".into(), "find_copy: undefined".to_string()] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, State::Sending, |_| {});
        // A publish that succeeded would show as Posted, so a held copy proves it was never called.
        channel(root, &format!("{}, {lookup}", publishes("p")));
        let out = run(root, &articles, false, None).await;
        assert!(matches!(&out[..], [Outcome::Unconfirmed { .. }]), "{lookup}: {out:?}");
        let r = records.get(UID, "social").unwrap();
        assert!(r.state == State::Unconfirmed && r.remote.is_none(), "{lookup}: {r:?}");
    }
}

#[tokio::test]
async fn an_edit_that_leaves_the_copy_unchanged_sends_nothing_and_clears_the_pending_update() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |_| {});
    channel(root, &publishes("1"));
    run(root, &articles, false, None).await;
    let mut r = records.get(UID, "social").unwrap();
    assert_eq!(r.state, State::Posted);
    r.update_due = true;
    records.save(&r).unwrap();
    channel(root, &format!("update_copy: {NEVER}"));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Unchanged]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Posted && !r.update_due && r.remote.unwrap().url == URL);
}

#[tokio::test]
async fn an_update_the_network_never_answers_is_refused_and_tried_again_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, posted);
    channel(root, "update_copy: async function () { throw new Error('offline'); }");
    let out = run(root, &articles, false, None).await;
    assert!(matches!(&out[..], [Outcome::Refused { cause: Cause::Unknown, reason, .. }] if reason.contains("offline")), "{out:?}");
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Posted && r.update_due && r.remote.unwrap().url == URL);
    channel(root, "update_copy: async function () { return { success: true, copy: { id: '1', url: 'https://social.example.net/1' } }; }");
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Updated { url: URL.into() }]);
}

#[tokio::test]
async fn a_draft_cut_short_carries_how_much_is_missing_and_is_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |r| r.form = None);
    let mut due = records.get(UID, "social").unwrap();
    due.post = Some(Box::new(crate::syndication::record::PublishedPost::new(&articles.articles["a/"], &articles).unwrap()));
    records.save(&due).unwrap();
    channel(root, "publish_copy: async function () { return { success: false, copy: { refused: { cause: 'cut', message: 'left out', cut: 3314 } } }; }");
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Refused { cause: Cause::Cut, reason: "left out".into(), cut: Some(3314) }]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Refused && r.remote.is_none() && r.handoff.is_none(), "{r:?}");
}

#[tokio::test]
async fn a_refused_copy_is_sent_again_only_by_a_retry_of_its_channel() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |r| r.form = None);
    let mut due = records.get(UID, "social").unwrap();
    due.post = Some(Box::new(crate::syndication::record::PublishedPost::new(&articles.articles["a/"], &articles).unwrap()));
    records.save(&due).unwrap();
    let denied = "publish_copy: async function () { return { success: false, copy: { refused: { cause: 'auth', message: 'token expired' } } }; }";
    channel(root, denied);
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Refused { cause: Cause::Auth, reason: "token expired".into(), cut: None }]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Refused && r.remote.is_none(), "{r:?}");
    assert!(r.post.is_some(), "a retry sends the page as it was published");
    assert!(matches!(r.rest(&Default::default(), false), Rest::Needs { failed: true, cause: Some(Cause::Auth), .. }), "its mark can say why");
    assert!(matches!(r.rest(&Default::default(), true), Rest::Goes { second: false }), "an edit sends it");
    channel(root, &publishes("p"));
    for only in [None, Some(SOURCE)] {
        assert_eq!(run(root, &articles, false, only).await, [], "{only:?}");
    }
    assert_eq!(run(root, &articles, true, None).await, [Outcome::posted("https://social.example.net/p")]);
    assert_eq!(records.get(UID, "social").unwrap().state, State::Posted);
}

/// A channel's mark and a plain Publish agree: what reads as going is sent, and
/// nothing else is.
#[tokio::test]
async fn what_reads_as_going_is_what_a_publish_sends() {
    const REWRITES: &str = "return { success: true, copy: { handoff: { text: 'sent', open_url: 'https://social.example.net/draft', id: 'd-1' } } };";
    const EDITS: &str = "return { success: true, copy: { id: '1', url: 'https://social.example.net/sent' } };";
    type Tweak = fn(&mut CopyRecord);
    #[derive(Debug, PartialEq)]
    enum Reads { Goes, Looks, Out, Failed, Unsure }
    use Reads::*;
    let current: Tweak = |r| { posted(r); r.update_due = false; };
    let cases: &[(&str, State, Tweak, &str, &str, &[&str], Reads)] = &[
        ("due", State::Due, |r| r.form = None, THROWS, THROWS, &[], Goes),
        ("cut off, safe to send again", State::Sending, |_| {}, THROWS, THROWS, &["idempotent"], Goes),
        ("cut off", State::Sending, |_| {}, THROWS, THROWS, &[], Looks),
        ("unconfirmed", State::Unconfirmed, |_| {}, THROWS, THROWS, &[], Looks),
        ("refused", State::Refused, |r| r.form = None, THROWS, THROWS, &[], Failed),
        ("unavailable", State::Unavailable, |r| r.form = None, THROWS, THROWS, &[], Failed),
        ("posted", State::Posted, current, EDITS, THROWS, &[], Out),
        ("posted, its page edited", State::Posted, posted, EDITS, THROWS, &[], Goes),
        ("posted and locked, its page edited", State::Posted, |r| { posted(r); r.stays = Some(Stays::Locked); }, EDITS, THROWS, &[], Out),
        ("cut off in an editor", State::Sending, |_| {}, THROWS, THROWS, &["editor"], Unsure),
        ("unconfirmed in an editor", State::Unconfirmed, |_| {}, THROWS, THROWS, &["editor"], Unsure),
        ("scheduled", State::Scheduled, |_| {}, REWRITES, THROWS, &["editor", "finds_drafts"], Out),
    ];
    for (case, state, tweak, update, find, declares, reads) in cases {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, *state, tweak);
        channel(root, &ops("return { success: true, copy: { id: 's', url: 'https://social.example.net/sent' } };", update, find));
        for key in *declares {
            declare(root, "social", key, if *key == "editor" { serde_json::json!(["short"]) } else { true.into() });
        }
        let spec = &crate::syndication::landing::channels(root)["social"].spec;
        let rest = match records.get(UID, "social").unwrap().rest(spec, false) {
            Rest::Goes { .. } => Goes,
            Rest::Looks => Looks,
            Rest::Out { .. } => Out,
            Rest::Needs { failed: true, .. } => Failed,
            Rest::Needs { failed: false, .. } => Unsure,
            Rest::Removing { .. } => unreachable!("no case asks for a removal"),
        };
        assert_eq!(rest, *reads, "{case}");
        let out = run(root, &articles, false, Some(SOURCE)).await;
        let r = records.get(UID, "social").unwrap();
        let sent = r.remote.is_some_and(|c| c.url.ends_with("/sent")) || r.handoff.is_some_and(|h| h.text == "sent");
        assert_eq!(sent, *reads == Goes, "{case}: {out:?}");
    }
}

/// An edit publishes a refused copy anew only where no attempt left anything behind.
#[test]
fn an_edited_page_sends_a_refused_copy_only_if_nothing_was_tried() {
    let cases: [(fn(&mut CopyRecord), bool); 2] = [(|r| r.form = None, true), (|r| r.hash = Some("tried".into()), false)];
    for state in [State::Refused, State::Unavailable] {
        for (tweak, goes) in cases {
            let dir = tempfile::tempdir().unwrap();
            let (records, _) = site(dir.path(), state, tweak);
            let rest = records.get(UID, "social").unwrap().rest(&Default::default(), true);
            assert_eq!(matches!(rest, Rest::Goes { .. }), goes, "{state:?}: {rest:?}");
        }
    }
}

/// A network that keeps keys would answer a second post's first key with the first post.
#[tokio::test]
async fn a_second_post_has_its_own_key_and_a_retry_of_it_the_same_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, |r| { posted(r); r.update_due = false; });
    let first = records.get(UID, "social").unwrap();
    let mut second = first.clone();
    second.start_over();
    assert!(matches!(second.rest(&Default::default(), false), Rest::Goes { second: true }));
    assert_eq!(second.clone().take_back(), first);
    let mut third = second.clone();
    third.start_over();
    assert_eq!(third.take_back(), first, "the first post, not the second that never went out");
    records.save(&second).unwrap();

    let key = |job: &str| format!("publish_copy: async function (job) {{ return {{ success: false, copy: {{ refused: {{ cause: 'network', message: {job} }} }} }}; }}");
    channel(root, &key("job.idempotency_key"));
    let said = |out: Vec<Outcome>| match &out[..] { [Outcome::Refused { reason, .. }] => reason.clone(), _ => panic!("{out:?}") };
    let sent = said(run(root, &articles, false, None).await);
    assert_ne!(sent, super::super::shape::idempotency_key(UID, "social", first.again));
    assert_eq!(said(run(root, &articles, true, None).await), sent);
    assert_eq!(records.get(UID, "social").unwrap().take_back(), first, "refused, it can still be taken back");
    channel(root, &publishes("2"));
    run(root, &articles, true, None).await;
    let r = records.get(UID, "social").unwrap();
    assert!(r.remote.as_ref().unwrap().id == "2" && r.before.is_none(), "{r:?}");
    assert_eq!(r.clone().take_back(), r, "out, it cannot");
}

/// The lookup goes by the post's link, which the first post carries too.
#[tokio::test]
async fn a_second_posts_lost_answer_is_not_settled_by_the_first_post() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Posted, |r| { posted(r); r.update_due = false; });
    let mut second = records.get(UID, "social").unwrap();
    second.start_over();
    records.save(&second).unwrap();
    channel(root, &ops(THROWS, THROWS, &format!("return {{ success: true, copy: {{ id: '1', url: '{URL}' }} }};")));
    run(root, &articles, false, None).await;
    assert!(matches!(&run(root, &articles, false, None).await[..], [Outcome::Unconfirmed { .. }]));
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Unconfirmed && r.remote.is_none(), "{r:?}");
    assert_eq!(r.clone().take_back(), r, "it may be out");
}

#[tokio::test]
async fn a_page_that_does_not_answer_holds_its_copy_and_nothing_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |_| {});
    channel(root, &publishes("p"));
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |_: &Sent| {};
    // Nothing listens on port 1, so the page cannot answer.
    let opts = SendOptions { check_pages: true, ..SendOptions::test("http://127.0.0.1:1", &emit) };
    let out: Vec<Outcome> = send_due(root, &manager, &articles, &opts).await.unwrap().into_iter().map(|s| s.outcome).collect();
    assert!(matches!(&out[..], [Outcome::Held { why: HeldWhy::PageNotAnswering, .. }]), "{out:?}");
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Due && r.remote.is_none(), "{r:?}");
}

#[tokio::test]
async fn a_post_missing_from_the_latest_build_is_held_when_due_and_unconfirmed_when_interrupted() {
    for (state, held) in [(State::Due, true), (State::Sending, false)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, _) = site(root, state, |_| {});
        channel(root, &format!("{}, {}", publishes("p"), finds_a_copy()));
        let out = run(root, &ArticleMap::default(), false, None).await;
        let r = records.get(UID, "social").unwrap();
        if held {
            assert!(matches!(&out[..], [Outcome::Held { why: HeldWhy::NotPublished, .. }]), "{out:?}");
            assert_eq!(r.state, State::Due);
        } else {
            assert!(matches!(&out[..], [Outcome::Unconfirmed { .. }]), "{out:?}");
            assert_eq!(r.state, State::Unconfirmed);
        }
        assert!(r.remote.is_none());
    }
}

#[test]
fn save_failure_after_adoption_keeps_the_address_and_reports_the_missing_record() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join(SOURCE), "Body.\n").unwrap();
    let records = Records::at(root.join(SOURCE));
    let record = CopyRecord::due(UID, "social", SOURCE, "a/");
    let sent = adopt(root, &records, &ChannelSpec::default(), record, CopyOutcome::listed(URL));
    assert_eq!(sent.outcome, Outcome::posted(URL));
    assert!(sent.write_back.is_some());
    assert!(std::fs::read_to_string(root.join(SOURCE)).unwrap().contains(URL));
    let line = render(&[sent]);
    assert!(!line.contains("nothing was sent"));
    assert!(!line.contains("not in the page"));
}

#[test]
fn save_failure_after_removal_keeps_the_deletion_and_clears_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join(SOURCE), format!("---\nsyndicated: [{URL}]\n---\nBody.\n")).unwrap();
    let records = Records::at(root.join(SOURCE));
    let mut record = CopyRecord::due(UID, "social", SOURCE, "a/");
    posted(&mut record);
    record.state = State::Removing;
    let sent = crate::syndication::found::forget(root, &records, record, false);
    assert_eq!(sent.outcome, Outcome::Deleted { url: URL.into() });
    assert!(sent.write_back.is_some());
    assert!(!std::fs::read_to_string(root.join(SOURCE)).unwrap().contains(URL));
}

#[test]
fn save_failure_before_a_send_holds_it_but_a_lost_answer_stays_uncertain() {
    let dir = tempfile::tempdir().unwrap();
    let records = Records::at(dir.path().join("blocked"));
    std::fs::write(dir.path().join("blocked"), "").unwrap();
    let mut record = CopyRecord::due(UID, "social", SOURCE, "a/");
    assert!(matches!(save_before_send(&records, &record), Err(Outcome::Held { why: HeldWhy::NotRecorded, .. })));
    record.state = State::Unconfirmed;
    let outcome = Outcome::Unconfirmed { reason: INTERRUPTED.into(), author_looks: false };
    let sent = settle(&records, record, outcome.clone());
    assert_eq!(sent.outcome, outcome);
    assert!(sent.write_back.is_some());
}

/// A send as a host runs it, once a publish is live.
async fn live(root: &Path, retry: bool, only_source: Option<&str>) -> Result<Vec<Outcome>, HeldWhy> {
    let emit = |_: &Sent| {};
    let channels = ["social".to_string()];
    let opts = SendOptions { retry: if retry { &channels } else { &[] }, only_source, ..SendOptions::test("https://example.org", &emit) };
    let manager = || crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy());
    let sent = after_live(root, &opts, manager).await.map_err(|unsent| unsent.why)?;
    Ok(sent.into_iter().map(|s| s.outcome).filter(|o| *o != Outcome::Sending).collect())
}

fn save_map(root: &Path, articles: &ArticleMap) {
    let map = crate::moss_paths::MossPaths::new(root).article_map();
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(map, serde_json::to_vec(articles).unwrap()).unwrap();
}

/// A config with one channel's table written twice, which no parser takes.
fn break_config(root: &Path) {
    std::fs::write(root.join(".moss/config.toml"), "[channels.social]\n[channels.linkedin]\n[channels.linkedin]\n").unwrap();
}

fn copies_dir(root: &Path) -> std::path::PathBuf {
    crate::moss_paths::MossPaths::new(root).deploy_dir().join("copies")
}

#[tokio::test]
async fn an_unreadable_config_ends_the_send_as_a_failure() {
    for recorded in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, _) = site(root, State::Due, |_| {});
        channel(root, &publishes("p"));
        break_config(root);
        if !recorded {
            std::fs::remove_dir_all(copies_dir(root)).unwrap();
        }
        let before = records.get(UID, "social");
        assert_eq!(before.is_some(), recorded);
        assert_eq!(live(root, false, Some(SOURCE)).await, Err(HeldWhy::Settings), "recorded: {recorded}");
        assert_eq!(records.get(UID, "social"), before, "the copy stays as it was");
        assert_eq!(live(root, false, None).await, if recorded { Err(HeldWhy::Settings) } else { Ok(vec![]) }, "recorded: {recorded}");
    }
}

#[tokio::test]
async fn a_send_that_cannot_load_its_channels_or_lock_the_folder_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |_| {});
    channel(root, &publishes("p"));
    save_map(root, &articles);
    let emit = |_: &Sent| {};
    let opts = SendOptions::test("https://example.org", &emit);
    let refused = after_live(root, &opts, || Err("no engine".into())).await.unwrap_err();
    assert_eq!(refused.why, HeldWhy::NotLoaded);
    let held = records.turn().unwrap();
    assert_eq!(live(root, false, None).await, Err(HeldWhy::Busy));
    drop(held);
    let lock = copies_dir(root).with_extension("lock");
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    assert_eq!(live(root, false, None).await, Err(HeldWhy::NotRecorded));
}

#[tokio::test]
async fn a_send_that_cannot_run_is_silent_when_no_copy_waits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, _) = site(root, State::Posted, |r| { posted(r); r.update_due = false; });
    channel(root, &publishes("p"));
    let held = records.turn().unwrap();
    assert_eq!(live(root, false, None).await, Ok(vec![]));
    drop(held);
    break_config(root);
    assert_eq!(live(root, false, None).await, Ok(vec![]));
}

#[tokio::test]
async fn a_channel_that_cannot_be_locked_or_loaded_holds_its_copy_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, |_| {});
    let before = records.get(UID, "social");
    assert!(matches!(&run(root, &articles, false, Some(SOURCE)).await[..], [Outcome::Held { why: HeldWhy::NotLoaded, .. }]));
    assert_eq!(run(root, &articles, false, None).await, [], "a whole publish only logs a plugin that is gone");
    channel(root, &publishes("p"));
    std::fs::create_dir(copies_dir(root).with_extension("social.lock")).unwrap();
    assert!(matches!(&run(root, &articles, false, None).await[..], [Outcome::Held { why: HeldWhy::NotRecorded, .. }]));
    assert_eq!(records.get(UID, "social"), before);
}

/// Copies no plain publish posts still reach the network: one only looked for, one pressed.
#[tokio::test]
async fn a_whole_publish_runs_for_a_handed_over_copy_and_for_a_retried_refusal() {
    let handed: fn(&mut CopyRecord) = |r| r.handoff = Some(Default::default());
    for (state, tweak, retry, url) in [(State::Unconfirmed, handed, false, FOUND), (State::Refused, |_| {}, true, "https://social.example.net/p")] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (_, articles) = site(root, state, tweak);
        channel(root, &format!("{}, {}", publishes("p"), finds_a_copy()));
        save_map(root, &articles);
        assert_eq!(live(root, retry, None).await, Ok(vec![Outcome::posted(url)]), "{state:?}");
    }
}

/// The publish call is made and its answer lost; then the author turns the channel on again.
async fn lost_then_turned_on_again(root: &Path, find: Option<&str>) -> (Records, ArticleMap) {
    let (records, articles) = site(root, State::Due, |_| {});
    save_map(root, &articles);
    channel(root, &format!("publish_copy: async function () {{ {THROWS} }}"));
    let out = run(root, &articles, false, Some(SOURCE)).await;
    assert!(matches!(&out[..], [Outcome::Unconfirmed { .. }]), "{out:?}");
    let unread = records.get(UID, "social").unwrap();
    let chips = crate::syndication::choose::post_again(root, SOURCE, "social", true).unwrap();
    let chip = chips.iter().find(|c| c.channel == "social").unwrap();
    assert!(chip.on && chip.rest == Rest::Looks, "{chip:?}");
    assert_eq!(records.get(UID, "social").unwrap(), unread, "it may be out, so its record stays");
    // From here a post that goes out answers, so it shows as `/second`.
    let find = find.map(|f| format!(", {f}")).unwrap_or_default();
    channel(root, &format!("{}{find}", publishes("second")));
    (records, articles)
}

/// LinkedIn's plugin has no `find_copy`: only the author can tell.
#[tokio::test]
async fn a_lost_answer_nobody_can_look_up_is_posted_again_only_by_a_press() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = lost_then_turned_on_again(root, None).await;
    for only in [Some(SOURCE), None] {
        let out = run(root, &articles, false, only).await;
        assert!(matches!(&out[..], [Outcome::Unconfirmed { author_looks: true, .. }]), "{out:?}");
        assert!(records.get(UID, "social").unwrap().remote.is_none());
    }
    assert_eq!(run(root, &articles, true, Some(SOURCE)).await, [Outcome::posted("https://social.example.net/second")]);
}

/// Mastodon can be asked, and still has the first post.
#[tokio::test]
async fn a_lost_answer_is_looked_up_before_a_channel_turned_on_again_posts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, articles) = lost_then_turned_on_again(root, Some(&finds_a_copy())).await;
    assert_eq!(run(root, &articles, false, Some(SOURCE)).await, [Outcome::posted(FOUND)]);
}
