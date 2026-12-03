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
        let path = root.join(".moss/plugins").join(name).join("manifest.json");
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        manifest["contributes"]["channel"]["syndication"]["editor"] = serde_json::json!(["short", "teaser"]);
        std::fs::write(path, manifest.to_string()).unwrap();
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
async fn editors_open_in_the_posts_order() {
    let (dir, desk, opened) = (tempfile::tempdir().unwrap(), Desk::default(), nobody());
    channel(dir.path(), "zeta", true, &format!("await new Promise(r => setTimeout(r, 300)); {} {CLOSES}", page("zeta")));
    channel(dir.path(), "alpha", true, &format!("{} {CLOSES}", page("alpha")));
    let (_, send) = publish(dir.path(), &desk, &["zeta", "alpha"], opened);
    assert_eq!(posted(&ended(send).await).len(), 2);
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta", "close zeta", "page alpha", "close alpha"]);
    assert_eq!(*opened.lock().unwrap(), ["zeta", "alpha"], "the send says when each page shows");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutting_a_page_opens_no_other_and_leaves_the_rest_due() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    // Asked after the stop, it would read as signed out.
    channel_asked(root, "alpha", true, "return { success: true, copy: { signed_out: true } };", &page("alpha"));
    posting_after(root, "quiet", 0);
    let (manager, send) = publish(root, &desk, &["zeta", "quiet", "alpha"], nobody());
    until(&desk, &["page zeta"]).await;
    manager.cancel_copy("zeta");
    let sent = ended(send).await;
    assert!(held(&sent, "zeta") && held(&sent, "alpha"), "{sent:?}");
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta"]);
    assert_eq!((state(root, "zeta"), state(root, "quiet"), state(root, "alpha")), (State::Due, State::Posted, State::Due));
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
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    let behind = ["alpha", "beta", "gamma"];
    for (name, ms) in behind.iter().zip([200, 400, 600]) {
        names_a_draft(root, name, &after_ms(ms), &page(name));
    }
    // A draft made by a request is there whatever became of its page, and a
    // page that failed by itself says nothing about the plugin's answer.
    names_a_draft(root, "made", &format!("{} {}", POSTS.replace("zeta", "made"), after_ms(200)), &page("made"));
    names_a_draft(root, "broke", "", "throw new Error('no page');");
    let (manager, send) = publish(root, &desk, &["zeta", "alpha", "beta", "gamma", "made", "broke"], nobody());
    until(&desk, &["page zeta"]).await;
    // Let the others reach the line for the panel.
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    manager.cancel_copy("zeta");
    let sent = ended(send).await;
    for name in behind {
        assert!(held(&sent, name), "{name}: {sent:?}");
        assert_eq!(state(root, name), State::Due, "{name}");
    }
    assert_eq!((state(root, "made"), state(root, "broke")), (State::HandedOff, State::HandedOff));
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta"]);

    let next = again(root, &manager, nobody());
    until(&desk, &["page zeta", "page zeta"]).await;
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    manager.skip_copy("zeta");
    until(&desk, &["page zeta", "page zeta", "page alpha", "page beta", "page gamma"]).await;
    ended(next).await;
    assert!(behind.iter().all(|name| state(root, name) == State::HandedOff), "each was shown");
}

/// The waiting draft still lacks the post's last edit, so it is offered again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_draft_refused_its_page_keeps_its_record() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    names_a_draft(root, "alpha", &after_ms(200), &page("alpha"));
    let bundle = root.join(".moss/plugins/alpha/main.bundle.js");
    std::fs::write(&bundle, std::fs::read_to_string(&bundle).unwrap().replace("publish_copy:", "update_copy:")).unwrap();
    let paths = crate::moss_paths::MossPaths::new(root);
    let articles = site(root, &["zeta", "alpha"]);
    std::fs::create_dir_all(paths.article_map().parent().unwrap()).unwrap();
    std::fs::write(paths.article_map(), serde_json::to_vec(&articles).unwrap()).unwrap();
    let records = Records::in_vault(&paths);
    let mut record = records.get(UID, "alpha").unwrap();
    record.state = State::HandedOff;
    record.update_due = true;
    (record.form, record.hash) = (Some(crate::syndication::channel::Form::Short), Some("the post before its last edit".into()));
    record.handoff = Some(super::super::record::Handoff { id: Some("9".into()), open_url: Some("https://alpha.example.net/9".into()), ..Default::default() });
    records.save(&record).unwrap();
    let before = records.get(UID, "alpha").unwrap();

    let manager = manager_at(root, &desk);
    let send = again(root, &manager, nobody());
    until(&desk, &["page zeta"]).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    manager.cancel_copy("zeta");
    assert!(held(&ended(send).await, "alpha"));
    let after = records.get(UID, "alpha").unwrap();
    assert_eq!((after.state, after.update_due, after.hash, after.handoff), (before.state, before.update_due, before.hash, before.handoff));

    let next = again(root, &manager, nobody());
    until(&desk, &["page zeta", "page zeta"]).await;
    manager.skip_copy("zeta");
    until(&desk, &["page zeta", "page zeta", "page alpha"]).await;
    ended(next).await;
}

/// The author copied it from the plugin's page, pasted it and shut the panel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_the_author_pasted_is_one() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {} return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://zeta.example.net/9' }} }} }};", page("zeta"), after_ms(300)));
    let (manager, send) = publish(root, &desk, &["zeta"], nobody());
    until(&desk, &["page zeta"]).await;
    manager.cancel_copy("zeta");
    ended(send).await;
    assert_eq!(state(root, "zeta"), State::HandedOff);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_after_a_stop_opens_the_first_place_not_done() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &page("zeta"));
    // Its plugin has only looked whether the editor is there.
    channel(root, "mid", true, &format!("{} {} {WAITS}", page("mid"), fills(LOOKS)));
    channel(root, "alpha", true, &page("alpha"));
    let (manager, send) = publish(root, &desk, &["zeta", "mid", "alpha"], nobody());
    until(&desk, &["page zeta", "page mid", "fill mid"]).await;
    manager.cancel_copy("mid");
    ended(send).await;
    let next = again(root, &manager, nobody());
    until(&desk, &["page zeta", "page mid", "fill mid", "page mid", "fill mid"]).await;
    manager.cancel_copy("mid");
    ended(next).await;
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta", "page mid", "fill mid", "page mid", "fill mid"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skipping_a_place_goes_on_to_the_next() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    channel(root, "alpha", true, &page("alpha"));
    let (manager, send) = publish(root, &desk, &["zeta", "alpha"], nobody());
    until(&desk, &["page zeta"]).await;
    manager.skip_copy("zeta");
    let sent = ended(send).await;
    assert!(sent.iter().any(|s| s.channel == "zeta" && matches!(s.outcome, Outcome::Held { why: HeldWhy::NotNamed, .. })), "{sent:?}");
    assert_eq!(posted(&sent), [("alpha", "https://alpha.example.net/1")]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_reaches_no_other_folder() {
    let (one, two, desk) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), Desk::default());
    channel(one.path(), "zeta", true, &format!("{} {WAITS}", page("zeta")));
    channel(two.path(), "alpha", true, &page("alpha"));
    let (manager, first) = publish(one.path(), &desk, &["zeta"], nobody());
    until(&desk, &["page zeta"]).await;
    let (_, second) = publish(two.path(), &desk, &["alpha"], nobody());
    runs(&desk, "alpha", "publish_copy").await;
    manager.cancel_copy("zeta");
    ended(first).await;
    assert_eq!(posted(&ended(second).await), [("alpha", "https://alpha.example.net/1")]);
}

/// Another folder's editor holds the panel, so only the stop can end the wait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_the_wait_for_another_folders_panel() {
    let (one, two, desk) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), Desk::default());
    channel(one.path(), "zeta", true, &format!("{} {WAITS}", page("zeta")));
    channel(two.path(), "alpha", true, &page("alpha"));
    let (first_manager, first) = publish(one.path(), &desk, &["zeta"], nobody());
    until(&desk, &["page zeta"]).await;
    let (manager, second) = publish(two.path(), &desk, &["alpha"], nobody());
    runs(&desk, "alpha", "publish_copy").await;
    manager.stop_send();
    assert!(held(&ended(second).await, "alpha"));
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta"]);
    first_manager.cancel_copy("zeta");
    ended(first).await;
}

/// Stopped while its account is asked for: its hook, which may write before it
/// shows a page, never runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_before_the_hook_runs_sends_nothing() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel_asked(root, "zeta", true, "await new Promise(r => setTimeout(r, 500)); return { success: true };", POSTS);
    let (manager, send) = publish(root, &desk, &["zeta"], nobody());
    runs(&desk, "zeta", "copy_account").await;
    manager.stop_send();
    assert!(held(&ended(send).await, "zeta"));
    assert_eq!(state(root, "zeta"), State::Due);
}

/// A channel that opens the panel without declaring an editor waits its turn
/// for it; a stop refuses it, and it is as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copy_in_line_for_the_panel_is_refused_by_a_stop() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    channel(root, "inline", false, &format!("await globalThis.__TAURI__.core.invoke('return_to_editor', {{}}); {}", page("inline")));
    let (manager, send) = publish(root, &desk, &["zeta", "inline"], nobody());
    until(&desk, &["page zeta"]).await;
    // Let the other copy reach the line.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    manager.cancel_copy("zeta");
    let sent = ended(send).await;
    assert!(held(&sent, "inline"), "{sent:?}");
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta"]);
    assert_eq!(state(root, "inline"), State::Due);
}

const POSTS: &str = "try { await globalThis.__TAURI__.core.invoke('http_post', { url: 'https://zeta.invalid/', body: '{}' }); } catch (e) {}";
const LOOKS: &str = "{ parts: [], answer: { result: 'filled' } }";
fn fills(fill: &str) -> String {
    format!("try {{ await globalThis.__TAURI__.core.invoke('fill_browser_panel', {{ fill: {fill} }}); }} catch (e) {{}}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_made_after_the_page_is_shut_is_refused_and_the_copy_is_due() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} await new Promise(r => setTimeout(r, 1000)); {POSTS} {WAITS}", page("zeta")));
    let (manager, send) = publish(root, &desk, &["zeta"], nobody());
    until(&desk, &["page zeta"]).await;
    manager.cancel_copy("zeta");
    assert!(held(&ended(send).await, "zeta"));
    assert_eq!(state(root, "zeta"), State::Due);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_made_before_the_page_is_shut_leaves_the_copy_uncertain() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {POSTS} {CLOSES} {WAITS}", page("zeta")));
    let (manager, send) = publish(root, &desk, &["zeta"], nobody());
    until(&desk, &["page zeta", "close zeta"]).await;
    manager.cancel_copy("zeta");
    ended(send).await;
    assert_eq!(state(root, "zeta"), State::Unconfirmed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_page_with_something_put_in_is_a_waiting_draft() {
    const TITLE: &str = "{ title: 'A', parts: [], answer: { result: 'filled' } }";
    const NO_EDITOR: &str = "{ parts: [{ html: '<p>a</p>' }], answer: { result: 'no-editor' } }";
    let cases: [(&str, &[&str], State); 9] = [
        ("a look", &[LOOKS], State::Due),
        ("no editor", &[NO_EDITOR], State::Due),
        ("a title", &[TITLE], State::HandedOff),
        ("a title, then no editor", &[TITLE, NO_EDITOR], State::HandedOff),
        ("a cover, then no editor", &["{ cover: {}, parts: [], answer: { result: 'no-editor', cover: 'placed' } }"], State::HandedOff),
        ("an app that cannot fill", &["{ title: 'A', parts: [], fails: 'not-run' }"], State::Due),
        ("a title, then a fill that never ran", &[TITLE, "{ parts: [{ html: '<p>a</p>' }], fails: 'not-run' }"], State::HandedOff),
        ("a fill cut off", &["{ title: 'A', parts: [], fails: 'cut-off' }"], State::HandedOff),
        ("a refused body", &["{ parts: [{ html: '<p>a</p>' }], answer: { result: 'refused' } }"], State::HandedOff),
    ];
    for (what, steps, left) in cases {
        let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
        let root = dir.path();
        let steps: String = steps.iter().map(|f| fills(f)).collect();
        channel(root, "zeta", true, &format!("{steps} {} {WAITS}", page("zeta")));
        let (manager, send) = publish(root, &desk, &["zeta"], nobody());
        let wait = async { while !desk.log.lock().unwrap().iter().any(|l| l == "page zeta") { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
        tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.expect(what);
        manager.cancel_copy("zeta");
        ended(send).await;
        assert_eq!(state(root, "zeta"), left, "{what}");
    }
}

/// Quit while an editor is open: that copy is uncertain, the rest is due, and
/// the next Publish goes on with the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quit_opens_nothing_and_the_next_publish_sends_the_rest() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &format!("{} {WAITS}", page("zeta")));
    channel(root, "alpha", true, &page("alpha"));
    let (manager, send) = publish(root, &desk, &["zeta", "alpha"], nobody());
    until(&desk, &["page zeta"]).await;
    send.abort();
    assert!(send.await.unwrap_err().is_cancelled());
    drop(manager);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(*desk.log.lock().unwrap(), ["page zeta"]);
    assert_eq!(state(root, "alpha"), State::Due);

    let after = Desk::default();
    let sent = ended(again(root, &manager_at(root, &after), nobody())).await;
    assert_eq!(posted(&sent), [("alpha", "https://alpha.example.net/1")]);
    assert_eq!(state(root, "zeta"), State::Unconfirmed);
    assert_eq!(*after.log.lock().unwrap(), ["page alpha"]);
}

/// A copy cut off with no page shut is uncertain, whatever its channel declares.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_editor_that_fails_by_itself_is_uncertain() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    channel(dir.path(), "zeta", true, &format!("{} throw new Error('broke');", page("zeta")));
    let (_, send) = publish(dir.path(), &desk, &["zeta"], nobody());
    ended(send).await;
    assert_eq!(state(dir.path(), "zeta"), State::Unconfirmed);
}

/// The author published the draft since: the lookup says so, and neither its
/// editor nor a rewrite runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_found_live_is_not_opened_again() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    channel(root, "zeta", true, &page("zeta"));
    let bundle = root.join(".moss/plugins/zeta/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("publish_copy:", &format!(
        "update_copy: async function () {{ {} }}, find_copy: async function () {{ return {{ success: true, copy: {{ id: '9', url: 'https://zeta.example.net/9' }} }}; }}, publish_copy:", page("zeta")));
    std::fs::write(&bundle, js).unwrap();
    let articles = site(root, &["zeta"]);
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    let mut record = records.get(UID, "zeta").unwrap();
    record.state = State::HandedOff;
    record.update_due = true;
    record.handoff = Some(super::super::record::Handoff { id: Some("9".into()), ..Default::default() });
    record.touch();
    records.save(&record).unwrap();
    let emit = |_: &Sent| {};
    let sent = send_due(root, &manager_at(root, &desk), &articles, &SendOptions::test("https://example.org", &emit)).await;
    assert_eq!(posted(&sent), [("zeta", "https://zeta.example.net/9")]);
    assert!(desk.log.lock().unwrap().is_empty());
}
