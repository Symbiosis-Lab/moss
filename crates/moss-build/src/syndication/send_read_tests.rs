//! A draft that waits in a network's editor is written into only where this
//! send's own lookup calls it a draft.

use super::retry_tests::*;
use super::*;

const REWRITES: &str = "return { success: true, copy: { handoff: { text: 'rewritten', open_url: 'https://social.example.net/draft', id: 'd-1' } } };";

fn waits(id: &str, says: &str, handoff: &str) -> String {
    format!("return {{ success: true, copy: {{ {says} handoff: {{ text: '', open_url: 'https://social.example.net/draft', id: '{id}', {handoff} }} }} }};")
}

/// A changed page whose copy waits as the draft `d-1` in `social`'s editor. A
/// rewrite is recorded as `rewritten`, a new draft as `d-2`.
fn waiting(root: &Path, find: &str, declared: bool) -> (Records, ArticleMap) {
    let (records, articles) = site(root, State::HandedOff, |r| { drafted(r); r.update_due = true; });
    channel(root, &ops(&format!("return {DRAFT};"), REWRITES, find));
    declare(root, "social", "editor", serde_json::json!(["short"]));
    declare(root, "social", "finds_drafts", declared.into());
    (records, articles)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Then { Rewritten, Unread, Scheduled, Posted, Fresh }

fn then(r: &CopyRecord) -> Then {
    match (r.state, &r.handoff) {
        (State::Posted, _) => Then::Posted,
        (_, Some(h)) if h.id.as_deref() == Some("d-2") => Then::Fresh,
        (_, Some(h)) if h.text == "rewritten" => Then::Rewritten,
        (_, Some(h)) if h.scheduled => Then::Scheduled,
        (_, Some(h)) if h.unread => Then::Unread,
        _ => panic!("{r:?}"),
    }
}

#[tokio::test]
async fn only_a_lookup_that_calls_this_draft_one_lets_a_send_write_into_it() {
    let draft = waits("d-1", "draft: true,", "");
    let live = "return { success: true, copy: { id: 'f', url: 'https://social.example.net/f' } };".to_string();
    use Then::*;
    for (case, find, declared, published, pressed) in [
        ("a draft", draft.clone(), true, Rewritten, Rewritten),
        ("a draft, by a channel that does not say it can tell", draft, false, Unread, Fresh),
        ("waiting, and no more", waits("d-1", "", ""), true, Unread, Unread),
        ("waiting, by a channel that cannot tell", waits("d-1", "", ""), false, Unread, Fresh),
        ("another draft", waits("d-9", "draft: true,", ""), true, Unread, Unread),
        ("a draft and scheduled", waits("d-1", "draft: true,", "scheduled: true"), true, Scheduled, Scheduled),
        ("scheduled", waits("d-1", "", "scheduled: true"), true, Scheduled, Scheduled),
        ("published", live, true, Posted, Posted),
        ("gone", "return { success: true, copy: { absent: true } };".into(), true, Unread, Fresh),
        ("nothing", "return { success: true, copy: null };".into(), true, Unread, Unread),
        ("offline", THROWS.into(), true, Unread, Unread),
        ("offline, by a channel that cannot tell", THROWS.into(), false, Unread, Fresh),
    ] {
        for (only, press, expected) in [(None, false, published), (Some(SOURCE), false, published), (Some(SOURCE), true, pressed)] {
            let dir = tempfile::tempdir().unwrap();
            let (records, articles) = waiting(dir.path(), &find, declared);
            let out = run(dir.path(), &articles, press, only).await;
            let r = records.get(UID, "social").unwrap();
            assert_eq!((then(&r), r.update_due, out.len()), (expected, false, 1), "{case}, {only:?}, pressed: {press}: {out:?}");
            assert_eq!(matches!(out[0], Outcome::LeftAsItWas { .. }), expected == Unread, "{case}: {out:?}");
        }
    }
}

/// The network's own id for it would let a later edit reach the live article.
#[tokio::test]
async fn a_draft_found_published_by_a_lookup_is_not_written_into_when_its_page_changes() {
    let dir = tempfile::tempdir().unwrap();
    let live = "https://social.example.net/f";
    let (records, articles) = waiting(dir.path(), &format!("return {{ success: true, copy: {{ id: 'f', url: '{live}' }} }};"), true);
    for (only, update_due) in [(None, false), (None, true), (Some(SOURCE), true)] {
        let mut r = records.get(UID, "social").unwrap();
        r.update_due |= update_due;
        records.save(&r).unwrap();
        run(dir.path(), &articles, false, only).await;
        let r = records.get(UID, "social").unwrap();
        assert_eq!((r.state, r.update_due, r.handoff, r.remote.unwrap().url.as_str()), (State::Posted, false, None, live), "{only:?}");
    }
}

/// An old record may not say its form, and its draft may be an article in the editor.
#[tokio::test]
async fn a_draft_of_unknown_form_is_left_where_the_network_has_an_editor() {
    let dir = tempfile::tempdir().unwrap();
    let (records, articles) = waiting(dir.path(), &waits("d-1", "", ""), false);
    let mut r = records.get(UID, "social").unwrap();
    r.form = None;
    records.save(&r).unwrap();
    run(dir.path(), &articles, false, Some(SOURCE)).await;
    assert_eq!(then(&records.get(UID, "social").unwrap()), Then::Unread);
}

/// What an earlier send read says nothing about now, and a read that can tell clears the mark.
#[tokio::test]
async fn each_send_reads_the_draft_for_itself() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = waiting(root, &waits("d-1", "draft: true,", ""), true);
    run(root, &articles, false, Some(SOURCE)).await;
    let rewrites = |find: &str, text: &str| ops(THROWS, &REWRITES.replace("rewritten", text), find);
    channel(root, &rewrites(THROWS, "again"));
    run(root, &articles, false, Some(SOURCE)).await;
    let r = records.get(UID, "social").unwrap().handoff.unwrap();
    assert_eq!((r.text.as_str(), r.unread), ("rewritten", true));
    assert!(run(root, &articles, false, None).await.is_empty(), "a deploy that changed nothing says nothing of it");

    channel(root, &rewrites(&waits("d-1", "draft: true,", ""), "again"));
    run(root, &articles, false, None).await;
    let r = records.get(UID, "social").unwrap().handoff.unwrap();
    assert_eq!((r.text.as_str(), r.unread), ("", false), "read, with nothing to send");
    run(root, &articles, false, Some(SOURCE)).await;
    assert_eq!(records.get(UID, "social").unwrap().handoff.unwrap().text, "again");
}

/// A draft set to be published later, then taken back to a draft.
#[tokio::test]
async fn a_draft_no_longer_scheduled_is_written_into() {
    let dir = tempfile::tempdir().unwrap();
    let (records, articles) = waiting(dir.path(), &waits("d-1", "draft: true,", ""), true);
    let mut r = records.get(UID, "social").unwrap();
    r.handoff.as_mut().unwrap().scheduled = true;
    records.save(&r).unwrap();
    run(dir.path(), &articles, false, Some(SOURCE)).await;
    assert_eq!(then(&records.get(UID, "social").unwrap()), Then::Rewritten);
}

#[tokio::test]
async fn a_draft_gone_between_the_read_and_the_write_is_made_again_only_by_the_press() {
    for (press, expected) in [(false, Then::Unread), (true, Then::Fresh)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = waiting(root, THROWS, true);
        channel(root, &ops(&format!("return {DRAFT};"), "return { success: true, copy: { absent: true } };", &waits("d-1", "draft: true,", "")));
        run(root, &articles, press, Some(SOURCE)).await;
        assert_eq!(then(&records.get(UID, "social").unwrap()), expected);
    }
}

/// The lookup finds the draft by the post's link. moss had no id to ask for, so
/// it keeps this one and writes nothing until it has asked.
#[tokio::test]
async fn a_draft_found_without_a_recorded_id_is_kept_and_not_written_into() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = waiting(root, &waits("d-1", "draft: true,", ""), true);
    let mut r = records.get(UID, "social").unwrap();
    (r.state, r.handoff) = (State::Unconfirmed, None);
    records.save(&r).unwrap();
    run(root, &articles, false, Some(SOURCE)).await;
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.draft().unwrap().id.as_str(), r.handoff.unwrap().text.as_str()), (State::HandedOff, "d-1", ""));
    run(root, &articles, false, Some(SOURCE)).await;
    assert_eq!(then(&records.get(UID, "social").unwrap()), Then::Rewritten);
}

#[tokio::test]
async fn a_plugin_does_not_say_that_moss_could_not_read_or_show_a_draft() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = waiting(root, THROWS, true);
    channel(root, &ops(THROWS, &REWRITES.replace("id:", "unread: true, unseen: true, id:"), &waits("d-1", "draft: true,", "unread: true, unseen: true")));
    run(root, &articles, false, Some(SOURCE)).await;
    let r = records.get(UID, "social").unwrap();
    let handoff = r.handoff.clone().unwrap();
    assert!(then(&r) == Then::Rewritten && !handoff.unread && !handoff.unseen);
}
