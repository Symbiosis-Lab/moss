//! A copy stays with the account it was sent from.

use super::*;

const SOURCE: &str = "a.md";
const UID: &str = "aaaa0001";

/// The `acct` channel, signed in to `account` (none: `copy_account` fails),
/// with `ops` as its copy hooks.
fn channel(root: &Path, account: Option<&str>, ops: &str) {
    let answer = match account {
        Some(a) => format!("{{ success: true, copy: {{ account: '{a}' }} }}"),
        None => "{ success: false, message: 'offline' }".to_string(),
    };
    let js = format!("{{ copy_account: async function () {{ return {answer}; }}, {ops} }}");
    if root.join(".moss/plugins/acct").exists() {
        std::fs::write(root.join(".moss/plugins/acct/main.bundle.js"), format!("window.ACCTPlugin = {js};")).unwrap();
    } else {
        super::super::test_channel(root, "acct", &js);
    }
}

const REFUSE_ALL: &str = "publish_copy: async function () { throw new Error('must not publish'); }, \
    find_copy: async function () { throw new Error('must not look up'); }, \
    update_copy: async function () { throw new Error('must not update'); }";

fn site(root: &Path, state: State, account: Option<&str>) -> (Records, ArticleMap) {
    std::fs::write(root.join(SOURCE), "---\ntitle: A\n---\nBody.\n").unwrap();
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    let mut r = CopyRecord::due(UID, "acct", SOURCE, "a/");
    r.state = state;
    r.account = account.map(str::to_string);
    if state != State::Due {
        r.form = Some(super::super::channel::Form::Short);
    }
    if state == State::Posted {
        r.remote = Some(super::super::record::RemoteRef { id: "1".into(), url: "https://social.example.net/1".into() });
        r.update_due = true;
    }
    records.save(&r).unwrap();
    let post = crate::syndication::record::PublishedPost::fixture(serde_json::json!({
        "source_path": SOURCE, "title": "A", "content": "Body.\n", "url_path": "a/", "date": null, "uid": UID, "syndicate": ["acct"]
    }));
    let mut articles = ArticleMap::default();
    post.put_in(root, &mut articles);
    (records, articles)
}

/// A run with no `AppHost`, as from a terminal.
async fn run(root: &Path, articles: &ArticleMap) -> Vec<Outcome> {
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |_: &Sent| {};
    let opts = SendOptions::test("https://example.org", &emit);
    send_due(root, &manager, articles, &opts).await.unwrap().into_iter().map(|s| s.outcome).filter(|o| *o != Outcome::Sending).collect()
}

fn other_account() -> Outcome {
    Outcome::Held { why: HeldWhy::OtherAccount, reason: OTHER_ACCOUNT.into() }
}

/// A record from before accounts were kept takes the signed-in account with
/// the mark written before the network is called, so a send cut off there
/// is already tied to the account that made it. Signed in to another, it is
/// neither looked up nor sent again, and the run says so once; signed back
/// in, it is looked up and sent.
#[tokio::test]
async fn a_send_cut_off_under_one_account_waits_for_that_account() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    channel(root, Some("did:a"), "publish_copy: async function () { throw new Error('connection reset'); }");
    assert!(matches!(&run(root, &articles).await[..], [Outcome::Unconfirmed { .. }]));
    let cut_off = records.get(UID, "acct").unwrap();
    assert_eq!((cut_off.state, cut_off.account.as_deref()), (State::Unconfirmed, Some("did:a")));

    let switch_to_b = || async {
        channel(root, Some("did:b"), REFUSE_ALL);
        assert_eq!(run(root, &articles).await, [other_account()]);
        assert_eq!(run(root, &articles).await, [], "said once");
        let held = records.get(UID, "acct").unwrap();
        assert_eq!((held.state, held.reason.as_deref()), (State::Unconfirmed, cut_off.reason.as_deref()), "the copy keeps its own reason");
    };
    switch_to_b().await;
    // Back on the first account, the lookup still cannot tell; the copy is
    // said to be held again the next time the other account is signed in.
    channel(root, Some("did:a"), "find_copy: async function () { return { success: true, copy: null }; }");
    let back = run(root, &articles).await;
    assert!(matches!(&back[..], [Outcome::Unconfirmed { reason, .. }] if !reason.contains(OTHER_ACCOUNT)), "{back:?}");
    switch_to_b().await;

    channel(root, Some("did:a"), "find_copy: async function () { return { success: true, copy: { absent: true } }; }, \
        publish_copy: async function () { return { success: true, copy: { id: '2', url: 'https://social.example.net/2' } }; }");
    assert_eq!(run(root, &articles).await, [Outcome::Posted { url: "https://social.example.net/2".into() }]);
    assert_eq!(records.get(UID, "acct").unwrap().account.as_deref(), Some("did:a"));
}

/// Every piece of pending work on a copy sent from one account waits while
/// the channel is signed in to another: a resend of an interrupted send (the
/// same key would not stop a second copy on another account), a lookup, an
/// update. Work with nothing on the network goes ahead
/// under the new account.
#[tokio::test]
async fn pending_work_on_another_accounts_copy_waits() {
    for state in [State::Sending, State::Unconfirmed, State::Posted] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, state, Some("did:a"));
        let before = records.get(UID, "acct").unwrap();
        channel(root, Some("did:b"), REFUSE_ALL);
        assert_eq!(run(root, &articles).await, [other_account()], "{state:?}");
        let after = records.get(UID, "acct").unwrap();
        assert!(after.held_for_account, "{state:?}");
        assert_eq!(CopyRecord { held_for_account: false, ..after }, before, "{state:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, Some("did:a"));
    channel(root, Some("did:b"), "publish_copy: async function () { return { success: true, copy: { id: '3', url: 'https://social.example.net/3' } }; }");
    assert_eq!(run(root, &articles).await, [Outcome::Posted { url: "https://social.example.net/3".into() }]);
    assert_eq!(records.get(UID, "acct").unwrap().account.as_deref(), Some("did:b"));
}

/// Pressing Try again on a copy another account made waits for that account:
/// a new draft there would be a second copy on the wrong account.
#[tokio::test]
async fn a_press_on_another_accounts_copy_waits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Unconfirmed, Some("did:a"));
    let before = records.get(UID, "acct").unwrap();
    channel(root, Some("did:b"), REFUSE_ALL);
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |_: &Sent| {};
    let retry = ["acct".to_string()];
    let opts = SendOptions { retry: &retry, only_source: Some(SOURCE), ..SendOptions::test("https://example.org", &emit) };
    let outcomes: Vec<_> = send_due(root, &manager, &articles, &opts).await.unwrap().into_iter().map(|s| s.outcome).filter(|o| *o != Outcome::Sending).collect();
    assert_eq!(outcomes, [other_account()]);
    assert_eq!(CopyRecord { held_for_account: false, ..records.get(UID, "acct").unwrap() }, before);
}

/// A channel that answers with no account, as when the author posts by hand,
/// ties no copy to one.
#[tokio::test]
async fn a_channel_that_names_no_account_sends_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    super::super::test_channel(root, "acct", "{ copy_account: async function () { return { success: true }; }, \
        publish_copy: async function () { return { success: true, copy: { id: '4', url: 'https://social.example.net/4' } }; } }");
    assert_eq!(run(root, &articles).await, [Outcome::Posted { url: "https://social.example.net/4".into() }]);
    assert_eq!(records.get(UID, "acct").unwrap().account, None);
}

/// A live session that names no one may belong to another account, so a posted
/// copy tied to a known one waits until the channel says who is signed in. A
/// first copy goes, and so does one sent on a stored credential.
#[tokio::test]
async fn an_unnamed_session_leaves_a_known_accounts_copy_alone() {
    for (answer, state, held) in [
        ("{}", State::Posted, true),
        ("{ no_session: true }", State::Posted, false),
        ("{}", State::Due, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, state, Some("did:a"));
        let before = records.get(UID, "acct").unwrap();
        super::super::test_channel(root, "acct", &format!("{{ copy_account: async function () {{ return {{ success: true, copy: {answer} }}; }}, \
            publish_copy: async function () {{ return {{ success: true, copy: {{ id: '4', url: 'https://social.example.net/4' }} }}; }}, \
            update_copy: async function () {{ return {{ success: true, copy: {{ id: '1', url: 'https://social.example.net/1' }} }}; }} }}"));
        let sent = run(root, &articles).await;
        if held {
            assert!(matches!(&sent[..], [Outcome::Held { why: HeldWhy::UnnamedAccount, .. }]), "{answer} {state:?}: {sent:?}");
            assert_eq!(records.get(UID, "acct").unwrap(), before);
        } else {
            assert!(matches!(&sent[..], [Outcome::Posted { .. } | Outcome::Updated { .. }]), "{answer} {state:?}: {sent:?}");
        }
    }
}

/// A channel that cannot say which account it is signed in to sends nothing.
#[tokio::test]
async fn nothing_is_sent_while_the_signed_in_account_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    channel(root, None, REFUSE_ALL);
    assert!(matches!(&run(root, &articles).await[..], [Outcome::Held { why: HeldWhy::Failed, .. }]));
    assert_eq!(records.get(UID, "acct").unwrap().state, State::Due);
}

/// A scheduled copy has nothing to send, so an account that cannot be asked
/// holds it without a word.
#[tokio::test]
async fn a_scheduled_copy_says_nothing_while_the_account_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Scheduled, Some("did:a"));
    let before = records.get(UID, "acct").unwrap();
    channel(root, None, REFUSE_ALL);
    assert_eq!(run(root, &articles).await, []);
    assert_eq!(records.get(UID, "acct").unwrap(), before);
}

/// Signed out, a channel's copies wait for someone to sign in.
#[tokio::test]
async fn signed_out_holds_the_copies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    super::super::test_channel(root, "acct", &format!("{{ copy_account: async function () {{ return {{ success: true, copy: {{ signed_out: true }} }}; }}, {REFUSE_ALL} }}"));
    let held = run(root, &articles).await;
    assert!(matches!(&held[..], [Outcome::Held { why: HeldWhy::SignedOut, .. }]), "{held:?}");
    assert_eq!(records.get(UID, "acct").unwrap().state, State::Due);
}

/// A channel that reads its session from the webview's cookies cannot read
/// them where there is no app (a terminal run): the read fails rather than
/// answering an empty jar, so the channel cannot say it is signed out.
#[tokio::test]
async fn a_run_with_no_app_does_not_read_as_signed_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    super::super::test_channel(root, "acct", &format!("{{ copy_account: async function () {{ \
        try {{ const jar = await globalThis.__TAURI__.core.invoke('get_plugin_cookie', {{ pluginName: 'acct', projectPath: '/p' }}); \
               const session = (jar || []).find(c => c.name === 'auth_token'); \
               return session ? {{ success: true, copy: {{ account: 'x:1' }} }} : {{ success: true, copy: {{ signed_out: true }} }}; }} \
        catch (e) {{ return {{ success: false, message: String(e) }}; }} }}, {REFUSE_ALL} }}"));
    let held = run(root, &articles).await;
    assert!(matches!(&held[..], [Outcome::Held { why: HeldWhy::Failed, .. }]), "{held:?}");
    assert_eq!(records.get(UID, "acct").unwrap().state, State::Due);
}

/// The channel loads its queue before reporting the missing page. Block the
/// second record's save then, without permissions, clocks or a racing task.
async fn expect_failed_save(root: &Path, records: &Records, articles: &ArticleMap) {
    records.save(&CopyRecord::due("first", "acct", "missing.md", "0/")).unwrap();
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |s: &Sent| {
        assert_ne!(s.outcome, Outcome::Sending, "no publication may start");
        if s.source_path == "missing.md" {
            assert!(matches!(s.outcome, Outcome::Held { why: HeldWhy::NotPublished, .. }));
            let copies = crate::moss_paths::MossPaths::new(root).deploy_dir().join("copies");
            std::fs::rename(&copies, root.join("saved")).unwrap();
            std::fs::write(copies, "").unwrap();
        }
    };
    let sent = send_due(root, &manager, articles, &SendOptions::test("https://example.org", &emit)).await.unwrap();
    assert!(matches!(&sent[..], [_, Sent { source_path, outcome: Outcome::Held { why: HeldWhy::NotRecorded, .. }, .. }] if source_path == SOURCE), "{sent:?}");
}

#[tokio::test]
async fn save_failure_running_an_account_switch_holds_the_update() {
    for (account, was_held) in [("did:b", false), ("did:a", true)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = site(root, State::Posted, Some("did:a"));
        let mut record = records.get(UID, "acct").unwrap();
        record.held_for_account = was_held;
        records.save(&record).unwrap();
        channel(root, Some(account), REFUSE_ALL);
        expect_failed_save(root, &records, &articles).await;
    }
}

#[tokio::test]
async fn save_failure_running_an_unchanged_update_holds_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = site(root, State::Due, None);
    channel(root, Some("did:a"), &super::retry_tests::publishes("1"));
    assert!(matches!(&run(root, &articles).await[..], [Outcome::Posted { .. }]));
    let mut record = records.get(UID, "acct").unwrap();
    record.update_due = true;
    records.save(&record).unwrap();
    channel(root, Some("did:a"), REFUSE_ALL);
    expect_failed_save(root, &records, &articles).await;
}
