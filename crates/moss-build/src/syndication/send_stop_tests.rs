//! What stopping a send leaves each copy as.

use super::turn_tests::*;
use super::*;

type Desk = std::sync::Arc<PanelDesk>;

const WAITS: &str = "await new Promise(() => {});";

fn page(name: &str) -> String {
    format!("await globalThis.__TAURI__.core.invoke('set_action_panel_html', {{ html: '<p>{name}</p>' }});")
}

/// A channel whose `publish_copy` runs `steps`, then posts; `editor` is its manifest's.
fn channel(root: &Path, name: &str, editor: bool, steps: &str) {
    channel_asked(root, name, editor, "return { success: true };", steps);
}

/// [`channel`], whose `copy_account` runs `account`.
fn channel_asked(root: &Path, name: &str, editor: bool, account: &str, steps: &str) {
    let js = format!("({{ copy_account: async function () {{ {account} }}, publish_copy: async function () {{ {steps} \
        return {{ success: true, copy: {{ id: '1', url: 'https://{name}.example.net/1' }} }}; }} }})");
    super::super::test_channel(root, name, &js);
    if editor {
        super::retry_tests::declare(root, name, "editor", serde_json::json!(["short", "teaser"]));
    }
}

fn publish(root: &Path, desk: &Desk, channels: &[&str], heard: &'static std::sync::Mutex<Vec<String>>) -> (std::sync::Arc<PluginManager>, tokio::task::JoinHandle<Vec<Sent>>) {
    let articles = site(root, channels);
    let map = crate::moss_paths::MossPaths::new(root).article_map();
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(map, serde_json::to_vec(&articles).unwrap()).unwrap();
    let manager = manager_at(root, desk);
    (manager.clone(), again(root, &manager, heard))
}

/// One more press of Publish.
fn again(root: &Path, manager: &std::sync::Arc<PluginManager>, heard: &'static std::sync::Mutex<Vec<String>>) -> tokio::task::JoinHandle<Vec<Sent>> {
    let (root, manager) = (root.to_path_buf(), manager.clone());
    tokio::spawn(async move {
        let emit = |s: &Sent| if s.outcome == Outcome::Open { heard.lock().unwrap().push(s.channel.clone()) };
        after_live(&root, &SendOptions::test("https://example.org", &emit), || Ok(manager)).await
    })
}

fn nobody() -> &'static std::sync::Mutex<Vec<String>> {
    Box::leak(Box::default())
}

async fn until(desk: &Desk, what: &[&str]) {
    let wait = async {
        while *desk.log.lock().unwrap() != what {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    if tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.is_err() {
        assert_eq!(*desk.log.lock().unwrap(), what);
    }
}

async fn runs(desk: &Desk, channel: &str, hook: &str) {
    let wait = async {
        while desk.hooks.executing_hook(channel).as_deref() != Some(hook) {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.expect("the hook runs");
}

async fn ended(send: tokio::task::JoinHandle<Vec<Sent>>) -> Vec<Sent> {
    tokio::time::timeout(std::time::Duration::from_secs(20), send).await.expect("the send ends").unwrap()
}

fn state(root: &Path, channel: &str) -> State {
    Records::in_vault(&crate::moss_paths::MossPaths::new(root)).get(UID, channel).unwrap().state
}

fn held(sent: &[Sent], channel: &str) -> bool {
    sent.iter().any(|s| s.channel == channel && matches!(s.outcome, Outcome::Held { why: HeldWhy::Stopped, .. }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editors_open_in_the_rails_order_whatever_order_the_post_names_them_in() {
    let (dir, desk, opened) = (tempfile::tempdir().unwrap(), Desk::default(), nobody());
    let named = ["linkedin", "substack", "xcom", "wechat"];
    for name in named {
        channel(dir.path(), name, true, &format!("{} {CLOSES}", page(name)));
    }
    let (_, send) = publish(dir.path(), &desk, &named, opened);
    assert_eq!(posted(&ended(send).await).len(), 4);
    let order = ["linkedin", "substack", "wechat", "xcom"];
    assert_eq!(*desk.log.lock().unwrap(), order.map(|c| [format!("page {c}"), format!("close {c}")]).concat());
    assert_eq!(*opened.lock().unwrap(), order, "the send says when each page shows");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutting_a_page_opens_no_other_and_leaves_the_rest_due() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    // Asked after the stop, it would read as signed out.
    channel_asked(root, "zeta", true, "return { success: true, copy: { signed_out: true } };", &page("zeta"));
    posting_after(root, "quiet", 0);
    let (manager, send) = publish(root, &desk, &["alpha", "quiet", "zeta"], nobody());
    until(&desk, &["page alpha"]).await;
    manager.cancel_copy("alpha", true);
    let sent = ended(send).await;
    assert!(held(&sent, "alpha") && held(&sent, "zeta"), "{sent:?}");
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha"]);
    assert_eq!((state(root, "alpha"), state(root, "quiet"), state(root, "zeta")), (State::Due, State::Posted, State::Due));
}

/// As our article plugins do: after `before` it asks for its page, catches a
/// refusal, and answers with the address of its editor as where a draft waits.
fn names_a_draft(root: &Path, name: &str, before: &str, page: &str) {
    channel(root, name, false, &format!("{before} try {{ {page} await new Promise(r => setTimeout(r, 1000)); }} catch (e) {{}} \
        return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://{name}.example.net/new' }} }} }};"));
}

fn after_ms(ms: u32) -> String {
    format!("await new Promise(r => setTimeout(r, {ms}));")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_place_refused_its_page_is_due_though_its_plugin_names_a_draft() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    let behind = ["zeta", "beta", "gamma"];
    for (name, ms) in behind.iter().zip([200, 400, 600]) {
        names_a_draft(root, name, &after_ms(ms), &page(name));
    }
    // A draft made by a request is there whatever became of its page, and a
    // page that failed by itself says nothing about the plugin's answer.
    names_a_draft(root, "made", &format!("{} {}", POSTS.replace("alpha", "made"), after_ms(200)), &page("made"));
    names_a_draft(root, "broke", "", "throw new Error('no page');");
    let (manager, send) = publish(root, &desk, &["alpha", "zeta", "beta", "gamma", "made", "broke"], nobody());
    until(&desk, &["page alpha"]).await;
    // Let the others reach the line for the panel.
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    manager.cancel_copy("alpha", true);
    let sent = ended(send).await;
    for name in behind {
        assert!(held(&sent, name), "{name}: {sent:?}");
        assert_eq!(state(root, name), State::Due, "{name}");
    }
    assert_eq!((state(root, "made"), state(root, "broke")), (State::HandedOff, State::HandedOff));
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha"]);

    let next = again(root, &manager, nobody());
    until(&desk, &["page alpha", "page alpha"]).await;
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    manager.skip_copy("alpha", true);
    until(&desk, &["page alpha", "page alpha", "page zeta", "page beta", "page gamma"]).await;
    ended(next).await;
    assert!(behind.iter().all(|name| state(root, name) == State::HandedOff), "each was shown");
}

/// The waiting draft still lacks the post's last edit, so it is offered again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_draft_refused_its_page_keeps_its_record() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    names_a_draft(root, "zeta", &after_ms(200), &page("zeta"));
    let bundle = root.join(".moss/plugins/zeta/main.bundle.js");
    std::fs::write(&bundle, std::fs::read_to_string(&bundle).unwrap().replace("publish_copy:",
        "find_copy: async function () { return { success: true, copy: { draft: true, handoff: { text: '', open_url: 'https://zeta.example.net/9', id: '9' } } }; }, update_copy:")).unwrap();
    super::retry_tests::declare(root, "zeta", "finds_drafts", true.into());
    let paths = crate::moss_paths::MossPaths::new(root);
    let articles = site(root, &["alpha", "zeta"]);
    std::fs::create_dir_all(paths.article_map().parent().unwrap()).unwrap();
    std::fs::write(paths.article_map(), serde_json::to_vec(&articles).unwrap()).unwrap();
    let records = Records::in_vault(&paths);
    let mut record = records.get(UID, "zeta").unwrap();
    record.state = State::HandedOff;
    record.update_due = true;
    (record.form, record.hash) = (Some(crate::syndication::channel::Form::Short), Some("the post before its last edit".into()));
    record.handoff = Some(super::super::record::Handoff { id: Some("9".into()), open_url: Some("https://zeta.example.net/9".into()), ..Default::default() });
    records.save(&record).unwrap();
    let before = records.get(UID, "zeta").unwrap();

    let manager = manager_at(root, &desk);
    let send = again(root, &manager, nobody());
    until(&desk, &["page alpha"]).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    manager.cancel_copy("alpha", true);
    assert!(held(&ended(send).await, "zeta"));
    let after = records.get(UID, "zeta").unwrap();
    assert_eq!((after.state, after.update_due, after.hash, after.handoff), (before.state, before.update_due, before.hash, before.handoff));

    let next = again(root, &manager, nobody());
    until(&desk, &["page alpha", "page alpha"]).await;
    manager.skip_copy("alpha", true);
    until(&desk, &["page alpha", "page alpha", "page zeta"]).await;
    ended(next).await;
}

/// The author copied it from the plugin's page, pasted it and shut the panel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_pasted_is_one() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {} return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://alpha.example.net/9' }} }} }};", page("alpha"), after_ms(300)));
    let (manager, send) = publish(root, &desk, &["alpha"], nobody());
    until(&desk, &["page alpha"]).await;
    manager.cancel_copy("alpha", true);
    ended(send).await;
    assert_eq!(state(root, "alpha"), State::HandedOff);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_after_a_stop_opens_the_first_place_not_done() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &page("alpha"));
    // Its plugin has only looked whether the editor is there.
    channel(root, "mid", true, &format!("{} {} {WAITS}", page("mid"), fills(LOOKS)));
    channel(root, "zeta", true, &page("zeta"));
    let (manager, send) = publish(root, &desk, &["alpha", "mid", "zeta"], nobody());
    until(&desk, &["page alpha", "page mid", "fill mid"]).await;
    manager.cancel_copy("mid", true);
    ended(send).await;
    let next = again(root, &manager, nobody());
    until(&desk, &["page alpha", "page mid", "fill mid", "page mid", "fill mid"]).await;
    manager.cancel_copy("mid", true);
    ended(next).await;
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha", "page mid", "fill mid", "page mid", "fill mid"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skipping_a_place_goes_on_to_the_next() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    channel(root, "zeta", true, &page("zeta"));
    let (manager, send) = publish(root, &desk, &["alpha", "zeta"], nobody());
    until(&desk, &["page alpha"]).await;
    manager.skip_copy("alpha", true);
    let sent = ended(send).await;
    assert!(sent.iter().any(|s| s.channel == "alpha" && matches!(s.outcome, Outcome::Held { why: HeldWhy::NotNamed, .. })), "{sent:?}");
    assert_eq!(posted(&sent), [("zeta", "https://zeta.example.net/1")]);
}

/// The article channels in one run: a closed editor stops the run, the next
/// Publish opens the first place not done, a skip goes on, and a posted copy stays shut.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_article_editors_stop_resume_and_skip_in_the_rails_order() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "linkedin", true, &format!("{} {CLOSES}", page("linkedin")));
    channel(root, "substack", true, &format!("{} {WAITS}", page("substack")));
    channel(root, "xcom", true, &format!("{} {CLOSES}", page("xcom")));
    let (manager, send) = publish(root, &desk, &["xcom", "substack", "linkedin"], nobody());
    until(&desk, &["page linkedin", "close linkedin", "page substack"]).await;
    manager.cancel_copy("substack", true);
    let sent = ended(send).await;
    assert!(held(&sent, "substack") && held(&sent, "xcom"), "{sent:?}");
    assert_eq!((state(root, "linkedin"), state(root, "substack"), state(root, "xcom")), (State::Posted, State::Due, State::Due));

    let next = again(root, &manager, nobody());
    until(&desk, &["page linkedin", "close linkedin", "page substack", "page substack"]).await;
    manager.skip_copy("substack", true);
    let sent = ended(next).await;
    assert_eq!(posted(&sent), [("xcom", "https://xcom.example.net/1")]);
    assert_eq!(*desk.log.lock().unwrap(), [
        "page linkedin", "close linkedin", "page substack",
        "page substack", "page xcom", "close xcom",
    ]);
    assert_eq!(state(root, "linkedin"), State::Posted, "a done channel is not opened again");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_reaches_no_other_folder() {
    let (one, two, desk) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), Desk::default());
    channel(one.path(), "alpha", true, &format!("{} {WAITS}", page("alpha")));
    channel(two.path(), "zeta", true, &page("zeta"));
    let (manager, first) = publish(one.path(), &desk, &["alpha"], nobody());
    until(&desk, &["page alpha"]).await;
    let (_, second) = publish(two.path(), &desk, &["zeta"], nobody());
    runs(&desk, "zeta", "publish_copy").await;
    manager.cancel_copy("alpha", true);
    ended(first).await;
    assert_eq!(posted(&ended(second).await), [("zeta", "https://zeta.example.net/1")]);
}

/// Another folder's editor holds the panel, so only the stop can end the wait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_the_wait_for_another_folders_panel() {
    let (one, two, desk) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), Desk::default());
    channel(one.path(), "alpha", true, &format!("{} {WAITS}", page("alpha")));
    channel(two.path(), "zeta", true, &page("zeta"));
    let (first_manager, first) = publish(one.path(), &desk, &["alpha"], nobody());
    until(&desk, &["page alpha"]).await;
    let (manager, second) = publish(two.path(), &desk, &["zeta"], nobody());
    runs(&desk, "zeta", "publish_copy").await;
    manager.stop_send();
    assert!(held(&ended(second).await, "zeta"));
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha"]);
    first_manager.cancel_copy("alpha", true);
    ended(first).await;
}

/// Stopped while its account is asked for: its hook, which may write before it
/// shows a page, never runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_before_the_hook_runs_sends_nothing() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel_asked(root, "alpha", true, "await new Promise(r => setTimeout(r, 500)); return { success: true };", POSTS);
    let (manager, send) = publish(root, &desk, &["alpha"], nobody());
    runs(&desk, "alpha", "copy_account").await;
    manager.stop_send();
    assert!(held(&ended(send).await, "alpha"));
    assert_eq!(state(root, "alpha"), State::Due);
}

/// A channel that opens the panel without declaring an editor waits its turn
/// for it; a stop refuses it, and it is as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copy_in_line_for_the_panel_is_refused_by_a_stop() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    channel(root, "inline", false, &format!("await globalThis.__TAURI__.core.invoke('return_to_editor', {{}}); {}", page("inline")));
    let (manager, send) = publish(root, &desk, &["alpha", "inline"], nobody());
    until(&desk, &["page alpha"]).await;
    // Let the other copy reach the line.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    manager.cancel_copy("alpha", true);
    let sent = ended(send).await;
    assert!(held(&sent, "inline"), "{sent:?}");
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha"]);
    assert_eq!(state(root, "inline"), State::Due);
}

const POSTS: &str = "try { await globalThis.__TAURI__.core.invoke('http_post', { url: 'https://alpha.invalid/', body: '{}' }); } catch (e) {}";
const LOOKS: &str = "{ parts: [], answer: { result: 'filled' } }";
fn fills(fill: &str) -> String {
    format!("try {{ await globalThis.__TAURI__.core.invoke('fill_browser_panel', {{ fill: {fill} }}); }} catch (e) {{}}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_made_after_the_page_is_shut_is_refused_and_the_copy_is_due() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} await new Promise(r => setTimeout(r, 1000)); {POSTS} {WAITS}", page("alpha")));
    let (manager, send) = publish(root, &desk, &["alpha"], nobody());
    until(&desk, &["page alpha"]).await;
    manager.cancel_copy("alpha", true);
    assert!(held(&ended(send).await, "alpha"));
    assert_eq!(state(root, "alpha"), State::Due);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_made_before_the_page_is_shut_leaves_the_copy_uncertain() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {POSTS} {CLOSES} {WAITS}", page("alpha")));
    let (manager, send) = publish(root, &desk, &["alpha"], nobody());
    until(&desk, &["page alpha", "close alpha"]).await;
    manager.cancel_copy("alpha", true);
    ended(send).await;
    assert_eq!(state(root, "alpha"), State::Unconfirmed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_page_with_something_put_in_is_a_waiting_draft() {
    const TITLE: &str = "{ title: 'A', parts: [], answer: { result: 'filled' } }";
    const NO_EDITOR: &str = "{ parts: [{ html: '<p>a</p>' }], answer: { result: 'no-editor' } }";
    let cases: [(&str, &[&str], State); 10] = [
        ("a look", &[LOOKS], State::Due),
        ("no editor", &[NO_EDITOR], State::Due),
        ("a title", &[TITLE], State::HandedOff),
        ("a title, then no editor", &[TITLE, NO_EDITOR], State::HandedOff),
        ("a cover, then no editor", &["{ cover: {}, parts: [], answer: { result: 'no-editor', cover: 'placed' } }"], State::HandedOff),
        ("a cover it had, then no editor", &["{ cover: {}, parts: [], answer: { result: 'no-editor', cover: 'placed', cover_kept: true } }"], State::Due),
        ("an app that cannot fill", &["{ title: 'A', parts: [], fails: 'not-run' }"], State::Due),
        ("a title, then a fill that never ran", &[TITLE, "{ parts: [{ html: '<p>a</p>' }], fails: 'not-run' }"], State::HandedOff),
        ("a fill cut off", &["{ title: 'A', parts: [], fails: 'cut-off' }"], State::HandedOff),
        ("a refused body", &["{ parts: [{ html: '<p>a</p>' }], answer: { result: 'refused' } }"], State::HandedOff),
    ];
    for (what, steps, left) in cases {
        let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
        let root = dir.path();
        let steps: String = steps.iter().map(|f| fills(f)).collect();
        channel(root, "alpha", true, &format!("{steps} {} {WAITS}", page("alpha")));
        let (manager, send) = publish(root, &desk, &["alpha"], nobody());
        let wait = async { while !desk.log.lock().unwrap().iter().any(|l| l == "page alpha") { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
        tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.expect(what);
        manager.cancel_copy("alpha", true);
        ended(send).await;
        assert_eq!(state(root, "alpha"), left, "{what}");
    }
}

/// A draft shut before its page showed holds only what moss put in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_shut_before_its_page_showed_is_marked_unseen() {
    for seen in [false, true] {
        let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
        let root = dir.path();
        channel(root, "alpha", true, &format!("{} {} {WAITS}", fills("{ title: 'A', parts: [], answer: { result: 'filled' } }"), page("alpha")));
        let (manager, send) = publish(root, &desk, &["alpha"], nobody());
        let wait = async { while !desk.log.lock().unwrap().iter().any(|l| l == "page alpha") { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
        tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.unwrap();
        manager.cancel_copy("alpha", seen);
        ended(send).await;
        let record = Records::in_vault(&crate::moss_paths::MossPaths::new(root)).get(UID, "alpha").unwrap();
        assert_eq!((record.state, record.handoff.map(|h| h.unseen)), (State::HandedOff, Some(!seen)), "seen {seen}");
    }
}

/// A draft is looked at again only if its page showed with the article in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_look_is_left_only_at_a_known_draft_that_showed_the_article() {
    let (page, fill) = (page("alpha"), fills("{ title: 'A', parts: [], answer: { result: 'filled' } }"));
    for (what, steps, id, looked) in [
        ("filled", format!("{page} {fill}"), "id: '9'", true),
        ("made by a request", format!("{POSTS} {page}"), "id: '9'", true),
        ("nothing put in", page.clone(), "id: '9'", false),
        ("never shown", POSTS.to_string(), "id: '9'", false),
        ("scheduled", format!("{page} {fill}"), "id: '9', scheduled: true", false),
        ("no id", format!("{page} {fill}"), "", false),
    ] {
        let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
        channel(dir.path(), "alpha", true, &format!("{steps} return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://alpha.example.net/9', {id} }} }} }};"));
        let (_manager, send) = publish(dir.path(), &desk, &["alpha"], nobody());
        let sent = ended(send).await;
        assert_eq!((state(dir.path(), "alpha"), sent[0].left.is_some()), (State::HandedOff, looked), "{what}: {sent:?}");
    }
}

/// Quit while an editor is open: that copy is uncertain, the rest is due, and
/// the next Publish goes on with the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quit_opens_nothing_and_the_next_publish_sends_the_rest() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &format!("{} {WAITS}", page("alpha")));
    channel(root, "zeta", true, &page("zeta"));
    let (manager, send) = publish(root, &desk, &["alpha", "zeta"], nobody());
    until(&desk, &["page alpha"]).await;
    send.abort();
    assert!(send.await.unwrap_err().is_cancelled());
    drop(manager);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(*desk.log.lock().unwrap(), ["page alpha"]);
    assert_eq!(state(root, "zeta"), State::Due);

    let after = Desk::default();
    let sent = ended(again(root, &manager_at(root, &after), nobody())).await;
    assert_eq!(posted(&sent), [("zeta", "https://zeta.example.net/1")]);
    assert_eq!(state(root, "alpha"), State::Unconfirmed);
    assert_eq!(*after.log.lock().unwrap(), ["page zeta"]);
}

/// A copy cut off with no page shut is uncertain, whatever its channel declares.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_editor_that_fails_by_itself_is_uncertain() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    channel(dir.path(), "alpha", true, &format!("{} throw new Error('broke');", page("alpha")));
    let (_, send) = publish(dir.path(), &desk, &["alpha"], nobody());
    ended(send).await;
    assert_eq!(state(dir.path(), "alpha"), State::Unconfirmed);
}

/// The author published the draft since: the lookup says so, and neither its
/// editor nor a rewrite runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_found_live_is_not_opened_again() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "alpha", true, &page("alpha"));
    let bundle = root.join(".moss/plugins/alpha/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("publish_copy:", &format!(
        "update_copy: async function () {{ {} }}, find_copy: async function () {{ return {{ success: true, copy: {{ id: '9', url: 'https://alpha.example.net/9' }} }}; }}, publish_copy:", page("alpha")));
    std::fs::write(&bundle, js).unwrap();
    let articles = site(root, &["alpha"]);
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    let mut record = records.get(UID, "alpha").unwrap();
    record.state = State::HandedOff;
    record.update_due = true;
    record.handoff = Some(super::super::record::Handoff { id: Some("9".into()), ..Default::default() });
    record.touch();
    records.save(&record).unwrap();
    let emit = |_: &Sent| {};
    let sent = send_due(root, &manager_at(root, &desk), &articles, &SendOptions::test("https://example.org", &emit)).await;
    assert_eq!(posted(&sent), [("alpha", "https://alpha.example.net/9")]);
    assert!(desk.log.lock().unwrap().is_empty());
}

/// A later post due to LinkedIn after the refused re-fill.
#[derive(Clone, Copy, PartialEq)]
enum Later {
    None,
    /// Shaped, so it reaches the wait for the panel.
    Waits,
    /// Its kept form no longer fits, so it settles before that wait.
    Settles,
}

/// LinkedIn with a waiting draft that its re-fill is refused on (the editor
/// already holds one), `after` run once the refusal is in, then Substack.
fn a_refused_refill(root: &Path, after: &str, later: Later) -> Records {
    let refused = "{ parts: [], answer: { result: 'refused', why: 'not-cleared' } }";
    let refuses = format!("{} {} {after} return {{ success: false, message: 'the editor already holds a draft' }};", page("linkedin"), fills(refused));
    channel(root, "linkedin", true, &refuses);
    let bundle = root.join(".moss/plugins/linkedin/main.bundle.js");
    let finds = "find_copy: async function () { return { success: true, copy: { draft: true, \
        handoff: { text: '', open_url: 'https://linkedin.example.net/9', id: '9' } } }; }, update_copy:";
    std::fs::write(&bundle, std::fs::read_to_string(&bundle).unwrap().replace("publish_copy:", finds)).unwrap();
    super::retry_tests::declare(root, "linkedin", "finds_drafts", true.into());
    channel(root, "substack", true, &format!("{} {CLOSES}", page("substack")));
    let paths = crate::moss_paths::MossPaths::new(root);
    let mut articles = site(root, &["linkedin", "substack"]);
    let records = Records::in_vault(&paths);
    if later != Later::None {
        std::fs::write(root.join("b.md"), "---\ntitle: B\n---\nLater.\n").unwrap(); // allow:raw_write test fixture site
        let mut due = CopyRecord::due("bbbb0002", "linkedin", "b.md", "b/");
        if later == Later::Settles {
            (due.form, due.part_count) = (Some(crate::syndication::channel::Form::Thread), Some(9));
        }
        records.save(&due).unwrap();
        // Stored with the first post: a second store of bodies replaces the first.
        let post = |path: &str, uid: &str, content: &str, channels: &[&str]| crate::syndication::record::PublishedPost::fixture(serde_json::json!({ "source_path": path,
            "title": "", "content": content, "url_path": path.replace(".md", "/"), "date": null, "uid": uid, "syndicate": channels }));
        let both = [post("a.md", UID, "Body.\n", &["linkedin", "substack"]), post("b.md", "bbbb0002", "Later.\n", &["linkedin"])];
        crate::syndication::record::PublishedPost::put_all(root, &mut articles, both);
    }
    std::fs::create_dir_all(paths.article_map().parent().unwrap()).unwrap();
    std::fs::write(paths.article_map(), serde_json::to_vec(&articles).unwrap()).unwrap();
    let mut record = records.get(UID, "linkedin").unwrap();
    record.state = State::HandedOff;
    record.update_due = true;
    (record.form, record.hash) = (Some(crate::syndication::channel::Form::Short), Some("the post before its last edit".into()));
    record.handoff = Some(super::super::record::Handoff { id: Some("9".into()), open_url: Some("https://linkedin.example.net/9".into()), ..Default::default() });
    records.save(&record).unwrap();
    records
}

/// The send, which notes each channel whose copy settled.
fn settling(root: &Path, manager: &std::sync::Arc<PluginManager>) -> (tokio::task::JoinHandle<Vec<Sent>>, &'static std::sync::Mutex<Vec<String>>) {
    let (root, manager, seen) = (root.to_path_buf(), manager.clone(), nobody());
    let send = tokio::spawn(async move {
        let emit = |s: &Sent| if !matches!(s.outcome, Outcome::Sending | Outcome::Open) { seen.lock().unwrap().push(s.channel.clone()) };
        after_live(&root, &SendOptions::test("https://example.org", &emit), || Ok(manager)).await
    });
    (send, seen)
}

/// The owner's case: the re-fill of LinkedIn's waiting draft is refused, its
/// editor still in the panel holding what the author left there. Substack's
/// editor opens only once the author skips LinkedIn, and so does a later
/// LinkedIn post's; one that settles first does not free the first editor.
async fn waits_for_the_skip(later: Later) {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let records = a_refused_refill(root, "", later);
    let manager = manager_at(root, &desk);
    let (send, settled) = settling(root, &manager);
    let wait = async { while !desk.log.lock().unwrap().iter().any(|l| l == "fill linkedin") { tokio::time::sleep(std::time::Duration::from_millis(20)).await } };
    tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.expect("LinkedIn's draft is filled");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    // The refused copy keeps its turn: it settles only once its page leaves the panel.
    assert!(settled.lock().unwrap().is_empty(), "nothing settles or is sent while LinkedIn's editor is in the author's hands: {:?}", settled.lock().unwrap());
    assert_eq!(*desk.log.lock().unwrap(), ["page linkedin", "fill linkedin"]);
    manager.skip_copy("linkedin", true);
    let sent = ended(send).await;
    assert_eq!(posted(&sent), [("substack", "https://substack.example.net/1")]);
    assert_eq!(*desk.log.lock().unwrap(), ["page linkedin", "fill linkedin", "page substack", "close substack"]);
    assert_eq!(records.get(UID, "linkedin").unwrap().state, State::HandedOff, "its draft still waits");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_refill_keeps_its_editor_until_the_author_skips_it() {
    waits_for_the_skip(Later::None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_refill_holds_the_next_post_on_its_own_channel_too() {
    waits_for_the_skip(Later::Waits).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_refill_is_still_waited_on_after_a_later_post_on_its_channel_settles() {
    waits_for_the_skip(Later::Settles).await;
}

/// A plugin that closes its own page after the refusal leaves nothing to wait on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_refill_whose_plugin_closes_its_page_lets_the_next_editor_open() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    a_refused_refill(root, CLOSES, Later::None);
    let manager = manager_at(root, &desk);
    let (send, _) = settling(root, &manager);
    let sent = ended(send).await;
    assert_eq!(posted(&sent), [("substack", "https://substack.example.net/1")]);
    assert_eq!(*desk.log.lock().unwrap(), ["page linkedin", "fill linkedin", "close linkedin", "page substack", "close substack"]);
}
