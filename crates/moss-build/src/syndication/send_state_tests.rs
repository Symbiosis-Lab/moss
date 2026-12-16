//! What a send does with a copy in each state, whatever its channel answers.

use super::retry_tests::{channel, declare, drafted, ops, posted, publishes, run, site, DRAFT, NEVER, SOURCE, THROWS, UID, URL};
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
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Posted { url: FOUND.into() }]);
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
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Posted { url: FOUND.into() }]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.reason, r.remote.map(|c| c.url)), (State::Posted, None, Some(FOUND.into())));
}

#[tokio::test]
async fn an_interrupted_send_the_network_has_no_copy_of_is_published_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Sending, |_| {});
    channel(root, &format!("{}, {}", counting_publisher(), finds("{ success: true, copy: { absent: true } }")));
    let first = Outcome::Posted { url: "https://social.example.net/1".into() };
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
async fn an_unconfirmed_copy_found_waiting_as_a_draft_is_handed_off_and_not_published() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Unconfirmed, |_| {});
    let draft = "{ success: true, copy: { handoff: { text: 'Body', open_url: 'https://social.example.net/draft', id: 'd-1' } } }";
    channel(root, &format!("{}, {}", publishes("p"), finds(draft)));
    let out = run(root, &articles, false, None).await;
    assert_eq!(out, [Outcome::HandedOff { text: "Body".into(), open_url: Some("https://social.example.net/draft".into()), missing: vec![], scheduled: false }]);
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote, r.handoff.unwrap().id), (State::HandedOff, None, Some("d-1".into())));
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
    assert!(matches!(&out[..], [Outcome::Refused { cause: Cause::Unknown, reason }] if reason.contains("offline")), "{out:?}");
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Posted && r.update_due && r.remote.unwrap().url == URL);
    channel(root, "update_copy: async function () { return { success: true, copy: { id: '1', url: 'https://social.example.net/1' } }; }");
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Updated { url: URL.into() }]);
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
    assert_eq!(run(root, &articles, false, None).await, [Outcome::Refused { cause: Cause::Auth, reason: "token expired".into() }]);
    let r = records.get(UID, "social").unwrap();
    assert!(r.state == State::Refused && r.remote.is_none(), "{r:?}");
    assert!(r.post.is_some(), "a retry sends the page as it was published");
    assert!(matches!(r.rest(&Default::default(), false), Rest::Needs { failed: true, cause: Some(Cause::Auth), .. }), "its mark can say why");
    assert!(matches!(r.rest(&Default::default(), true), Rest::Goes { second: false }), "an edit sends it");
    channel(root, &publishes("p"));
    for only in [None, Some(SOURCE)] {
        assert_eq!(run(root, &articles, false, only).await, [], "{only:?}");
    }
    assert_eq!(run(root, &articles, true, None).await, [Outcome::Posted { url: "https://social.example.net/p".into() }]);
    assert_eq!(records.get(UID, "social").unwrap().state, State::Posted);
}

/// A channel's mark and a plain Publish agree: what reads as going is sent, and
/// nothing else is.
#[tokio::test]
async fn what_reads_as_going_is_what_a_publish_sends() {
    const DRAFTS: &str = "return { success: true, copy: { draft: true, handoff: { text: '', open_url: 'https://social.example.net/draft', id: 'd-1' } } };";
    const REWRITES: &str = "return { success: true, copy: { handoff: { text: 'sent', open_url: 'https://social.example.net/draft', id: 'd-1' } } };";
    const EDITS: &str = "return { success: true, copy: { id: '1', url: 'https://social.example.net/sent' } };";
    type Tweak = fn(&mut CopyRecord);
    #[derive(Debug, PartialEq)]
    enum Reads { Goes, Out, Failed, Unsure }
    use Reads::*;
    let current: Tweak = |r| { posted(r); r.update_due = false; };
    let cases: &[(&str, State, Tweak, &str, &str, &[&str], Reads)] = &[
        ("due", State::Due, |r| r.form = None, THROWS, THROWS, &[], Goes),
        ("cut off, safe to send again", State::Sending, |_| {}, THROWS, THROWS, &["idempotent"], Goes),
        ("cut off", State::Sending, |_| {}, THROWS, THROWS, &[], Unsure),
        ("unconfirmed", State::Unconfirmed, |_| {}, THROWS, THROWS, &[], Unsure),
        ("refused", State::Refused, |r| r.form = None, THROWS, THROWS, &[], Failed),
        ("unavailable", State::Unavailable, |r| r.form = None, THROWS, THROWS, &[], Failed),
        ("posted", State::Posted, current, EDITS, THROWS, &[], Out),
        ("posted, its page edited", State::Posted, posted, EDITS, THROWS, &[], Goes),
        ("posted and locked, its page edited", State::Posted, |r| { posted(r); r.stays = Some(Stays::Locked); }, EDITS, THROWS, &[], Out),
        ("a draft", State::HandedOff, drafted, REWRITES, DRAFTS, &[], Goes),
        ("a draft in an editor moss reads", State::HandedOff, drafted, REWRITES, DRAFTS, &["editor", "finds_drafts"], Goes),
        ("a draft in an editor moss can't read", State::HandedOff, drafted, REWRITES, DRAFTS, &["editor"], Unsure),
        ("a draft moss could not read", State::HandedOff, |r| { drafted(r); r.handoff.as_mut().unwrap().unread = true; }, REWRITES, THROWS, &["editor", "finds_drafts"], Unsure),
        ("a scheduled draft", State::HandedOff, |r| { drafted(r); r.handoff.as_mut().unwrap().scheduled = true; }, REWRITES, THROWS, &["editor", "finds_drafts"], Out),
        ("handed off with no draft", State::HandedOff, |r| { drafted(r); r.handoff.as_mut().unwrap().id = None; }, REWRITES, THROWS, &[], Unsure),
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
    let out: Vec<Outcome> = send_due(root, &manager, &articles, &opts).await.into_iter().map(|s| s.outcome).collect();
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
    assert_eq!(sent.outcome, Outcome::Posted { url: URL.into() });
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
    let outcome = Outcome::Unconfirmed { reason: INTERRUPTED.into() };
    let sent = settle(&records, record, outcome.clone());
    assert_eq!(sent.outcome, outcome);
    assert!(sent.write_back.is_some());
}
