//! A Publish or Try again on a copy that is not posted makes a new draft; a
//! posted copy is never posted twice by itself; nothing about a draft outlives its run.

use super::retry_tests::{channel as api_channel, declare, refusal, run, site as api_site, NEVER, SOURCE, URL};
use super::turn_tests::*;
use super::*;
use crate::syndication::channel::Form;
use crate::syndication::record::Handoff;

type Desk = std::sync::Arc<PanelDesk>;

const NETWORKS: [&str; 3] = ["linkedin", "substack", "xcom"];

/// An editor channel that shows what its hook was asked and leaves the page
/// open for the author: `publish` says whether it was handed an earlier copy.
fn editor(root: &Path, name: &str) {
    let say = |what: &str| format!("await globalThis.__TAURI__.core.invoke('set_action_panel_html', {{ html: {what} }});");
    let js = format!("({{ copy_account: async function () {{ return {{ success: true }}; }}, \
        publish_copy: async function (job) {{ {} await new Promise(() => {{}}); }}, \
        update_copy: async function () {{ {} return {{ success: false }}; }}, \
        find_copy: async function () {{ {} return {{ success: false }}; }} }})",
        say("job.previous ? 'publish with previous' : 'publish'"), say("'update'"), say("'find'"));
    super::super::test_channel(root, name, &js);
    declare(root, name, "editor", serde_json::json!(["short", "teaser"]));
}

/// A folder with `names` as editor channels, each with a due copy, and a manager over `desk`.
fn folder(root: &Path, desk: &Desk, names: &[&str]) -> std::sync::Arc<PluginManager> {
    for name in names {
        editor(root, name);
    }
    let articles = site(root, names);
    let map = crate::moss_paths::MossPaths::new(root).article_map();
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(map, serde_json::to_vec(&articles).unwrap()).unwrap();
    manager_at(root, desk)
}

/// As `folder`, the three networks as they declare themselves: LinkedIn reads a press from the editor's own
/// request and cannot be asked; Substack and X can. Each page is filled, then left open for the author.
fn filled_folder(root: &Path, desk: &Desk) -> std::sync::Arc<PluginManager> {
    let linkedin: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plugins/linkedin-signals.json")).unwrap();
    for name in NETWORKS {
        let (host, draft) = if name == "linkedin" { ("www.linkedin.com", "https://www.linkedin.com/article/edit/7000000000000000001/") } else { ("ada.social.example", "https://ada.social.example/edit/77") };
        let say = "await globalThis.__TAURI__.core.invoke('set_action_panel_html', { html: 'publish' });";
        let fill = format!("await globalThis.__TAURI__.core.invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], answer: {{ result: 'filled', url: '{draft}' }} }} }});");
        let js = format!("({{ copy_account: async function () {{ return {{ success: true }}; }}, \
            publish_copy: async function () {{ {say} {fill} await new Promise(() => {{}}); }}, \
            find_copy: async function () {{ return {{ success: true, copy: {{ draft: true, handoff: {{ text: '', open_url: '{draft}', id: '{}' }} }} }}; }} }})",
            draft.rsplit('/').find(|s| !s.is_empty()).unwrap());
        super::super::test_channel(root, name, &js);
        declare(root, name, "editor", serde_json::json!(["short", "teaser"]));
        declare(root, name, "host_setting", "host".into());
        let plugin = root.join(".moss/plugins").join(name);
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
        manifest["domains"] = serde_json::json!(if name == "linkedin" { vec!["linkedin.com", "www.linkedin.com"] } else { vec!["social.example"] });
        let syndication = &mut manifest["contributes"]["channel"]["syndication"];
        if name == "linkedin" {
            syndication["signals"] = linkedin["signals"].clone();
            std::fs::write(plugin.join("recordings.json"), linkedin["recordings"].to_string()).unwrap(); // allow:raw_write test fixture site
        } else {
            syndication["finds_drafts"] = true.into();
            syndication["signals"] = serde_json::json!({ "address": "https://{host}/edit/{id}" });
        }
        std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
        std::fs::write(plugin.join("config.json"), format!(r#"{{"host": "{host}"}}"#)).unwrap(); // allow:raw_write test fixture site
    }
    let articles = site(root, &NETWORKS);
    let map = crate::moss_paths::MossPaths::new(root).article_map();
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(map, serde_json::to_vec(&articles).unwrap()).unwrap();
    manager_at(root, desk)
}

fn records(root: &Path) -> Records {
    Records::in_vault(&crate::moss_paths::MossPaths::new(root))
}

fn record(root: &Path, channel: &str) -> CopyRecord {
    records(root).get(UID, channel).unwrap()
}

fn change(root: &Path, channel: &str, edit: impl FnOnce(&mut CopyRecord)) {
    let mut r = record(root, channel);
    edit(&mut r);
    records(root).save(&r).unwrap();
}

/// A draft left on `channel`, with the address the network gave it.
fn draft(r: &mut CopyRecord) {
    r.form = Some(Form::Teaser);
    r.handoff = Some(Handoff { text: String::new(), open_url: Some("https://old.example.net/draft".into()), id: Some("old-draft".into()), ..Default::default() });
}

/// What an older moss wrote for a draft it handed off and did not schedule.
fn old_hand_off(root: &Path, channel: &str) {
    change(root, channel, |r| { draft(r); r.state = State::Scheduled; });
    drop_scheduled(root, channel);
}

fn drop_scheduled(root: &Path, channel: &str) {
    let path = crate::moss_paths::MossPaths::new(root).deploy_dir().join("copies").join(format!("{UID}.{channel}.json"));
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["handoff"].as_object_mut().unwrap().remove("scheduled");
    assert_eq!(file["state"], "handed_off");
    std::fs::write(path, file.to_string()).unwrap();
}

/// One press of Publish on the post; `retry` the channels Try again was pressed on;
/// `from_page` whether it names the post (the app always does).
fn publish(root: &Path, manager: &std::sync::Arc<PluginManager>, retry: &[&str], from_page: bool) -> tokio::task::JoinHandle<Vec<Sent>> {
    let (root, manager, retry) = (root.to_path_buf(), manager.clone(), retry.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    tokio::spawn(async move {
        let emit = |_: &Sent| {};
        // LinkedIn's load says the draft is still a draft; the others are asked by their hook.
        let linkedin: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plugins/linkedin-signals.json")).unwrap();
        let look = super::fixtures::looks(serde_json::from_value(linkedin["recordings"]["draft_load"].clone()).unwrap());
        let opts = SendOptions { retry: &retry, only_source: from_page.then_some(SOURCE), look: Some(&look), ..SendOptions::test("https://example.org", &emit) };
        after_live(&root, &opts, || Ok(manager)).await.unwrap()
    })
}

async fn until(desk: &Desk, what: &[String]) {
    let wait = async {
        while *desk.log.lock().unwrap() != what {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    if tokio::time::timeout(std::time::Duration::from_secs(10), wait).await.is_err() {
        assert_eq!(*desk.log.lock().unwrap(), what);
    }
}

async fn ended(send: tokio::task::JoinHandle<Vec<Sent>>) -> Vec<Sent> {
    tokio::time::timeout(std::time::Duration::from_secs(20), send).await.expect("the send ends").unwrap()
}

fn pages(desk: &Desk) -> Vec<String> {
    desk.pages.lock().unwrap().clone()
}

fn drafts(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("{n}: publish")).collect()
}

/// A Publish that opens `names` one at a time: each page shows only once the
/// one before it has ended (skipped; the last one is closed by its author).
async fn drafts_in_a_row(root: &Path, desk: &Desk, manager: &std::sync::Arc<PluginManager>, names: &[&str]) {
    let send = publish(root, manager, &[], true);
    let before = pages(desk).len();
    for (at, name) in names.iter().enumerate() {
        let shown = async { while pages(desk).len() < before + at + 1 { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
        tokio::time::timeout(std::time::Duration::from_secs(10), shown).await.unwrap_or_else(|_| panic!("{name} opens: {:?}", pages(desk)));
        if at + 1 < names.len() { manager.skip_copy(name); } else { manager.cancel_copy(name); }
    }
    ended(send).await;
}

/// The owner's article: three drafts an older moss handed off, none scheduled.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_hand_offs_get_three_new_drafts_in_a_row_and_again_with_no_edit() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = filled_folder(root, &desk);
    for name in NETWORKS {
        old_hand_off(root, name);
    }
    drafts_in_a_row(root, &desk, &manager, &NETWORKS).await;
    assert_eq!(pages(&desk), drafts(&NETWORKS), "each opens as a new draft: no earlier copy handed over, none looked up or updated");
    for name in NETWORKS {
        let r = record(root, name);
        assert_eq!((r.state, r.handoff.is_none(), r.remote.is_none()), (State::Due, true, true), "{name}: {r:?}");
    }

    drafts_in_a_row(root, &desk, &manager, &NETWORKS).await;
    assert_eq!(pages(&desk), [drafts(&NETWORKS), drafts(&NETWORKS)].concat(), "Publish again with no edit makes three more");
}

/// LinkedIn's request is seen and its load says published: the copy is posted and the next network opens.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_linkedin_press_confirmed_by_its_load_lets_the_next_network_open() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = filled_folder(root, &desk);
    let linkedin: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plugins/linkedin-signals.json")).unwrap();
    let (root_, manager_) = (root.to_path_buf(), manager.clone());
    let send = tokio::spawn(async move {
        let emit = |_: &Sent| {};
        let look = super::fixtures::looks(serde_json::from_value(linkedin["recordings"]["published_load"].clone()).unwrap());
        let opts = SendOptions { only_source: Some(SOURCE), look: Some(&look), ..SendOptions::test("https://example.org", &emit) };
        after_live(&root_, &opts, || Ok(manager_)).await.unwrap()
    });
    let shown = async { while pages(&desk).is_empty() { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), shown).await.expect("linkedin opens");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    manager.hinted("linkedin", crate::syndication::copy_run::Hinted::Request);
    let next = async { while pages(&desk).len() < 2 { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(20), next).await.unwrap_or_else(|_| panic!("the next network opens: {:?}", pages(&desk)));
    assert_eq!(pages(&desk), drafts(&["linkedin", "substack"]));
    assert_eq!(record(root, "linkedin").state, State::Posted);
    manager.cancel_copy("substack");
    manager.skip_copy("xcom");
    ended(send).await;
}

/// A skipped network is not opened again by the run that skipped it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skipped_network_is_not_opened_again_in_the_same_run() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = folder(root, &desk, &NETWORKS);
    for name in NETWORKS {
        old_hand_off(root, name);
    }
    let send = publish(root, &manager, &[], true);
    until(&desk, &["page linkedin".into()]).await;
    manager.skip_copy("linkedin");
    until(&desk, &["page linkedin".into(), "page substack".into()]).await;
    manager.skip_copy("substack");
    until(&desk, &["page linkedin".into(), "page substack".into(), "page xcom".into()]).await;
    manager.skip_copy("xcom");
    ended(send).await;
    assert_eq!(*desk.log.lock().unwrap(), ["page linkedin", "page substack", "page xcom"]);
}

/// A LinkedIn article whose earlier draft lacks its pictures and cover: Publish opens a new draft, and
/// however that ends the send answers for it. A copy already not confirmed is left alone and its mark asks for attention.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_update_never_leaves_silently() {
    let last = |sent: &[Sent]| sent.iter().rfind(|s| s.channel == "linkedin").map(|s| s.outcome.clone());
    let lacking = |root: &Path| {
        change(root, "linkedin", |r| {
            draft(r);
            r.state = State::Scheduled;
            r.handoff.as_mut().unwrap().missing = vec!["a.png".into(), "b.png".into(), "cover".into()];
        });
        drop_scheduled(root, "linkedin");
    };

    // The page is filled, then closed, and the draft's load names no draft.
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = filled_folder(root, &desk);
    lacking(root);
    let publish_linkedin = || {
        let (root, manager) = (root.to_path_buf(), manager.clone());
        tokio::spawn(async move {
            let emit = |_: &Sent| {};
            let look = super::fixtures::looks(Vec::new());
            let opts = SendOptions { only_source: Some(SOURCE), only_channel: Some("linkedin"), look: Some(&look), ..SendOptions::test("https://example.org", &emit) };
            after_live(&root, &opts, || Ok(manager)).await.unwrap()
        })
    };
    let send = publish_linkedin();
    until(&desk, &["page linkedin".into(), "fill linkedin".into()]).await;
    manager.cancel_copy("linkedin");
    let sent = ended(send).await;
    assert_eq!(pages(&desk), drafts(&["linkedin"]), "one new draft");
    assert!(matches!(last(&sent), Some(Outcome::Unconfirmed { author_looks: true, .. })), "{sent:?}");

    // Publish leaves the copy it could not confirm; what the person sees is its mark.
    let sent = ended(publish_linkedin()).await;
    assert_eq!(pages(&desk), drafts(&["linkedin"]), "nothing more opens: {sent:?}");
    let spec = &crate::syndication::landing::channels(root)["linkedin"].spec;
    let rest = record(root, "linkedin").rest(spec, false);
    assert!(matches!(rest, crate::syndication::record::Rest::Needs { failed: false, .. }), "{sent:?}");

    // Skipped while its hook runs and before any page opens.
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    folder(root, &desk, &["linkedin"]);
    std::fs::write(root.join(".moss/plugins/linkedin/main.bundle.js"), "window.LINKEDINPlugin = ({ copy_account: async function () { return { success: true }; }, \
        publish_copy: async function () { await new Promise(() => {}); } });").unwrap();
    let manager = manager_at(root, &desk);
    lacking(root);
    let send = publish(root, &manager, &[], true);
    let runs = async { while desk.hooks.executing_hook("linkedin").as_deref() != Some("publish_copy") { tokio::time::sleep(std::time::Duration::from_millis(10)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), runs).await.expect("the hook runs");
    manager.skip_copy("linkedin");
    let sent = ended(send).await;
    assert!(pages(&desk).is_empty(), "no page opened");
    assert!(matches!(last(&sent), Some(Outcome::Held { .. })), "{sent:?}");
}

/// A send whose answer was lost rests: Publish and an edit leave it, Try again makes one new draft.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_confirmation_waits_for_try_again_which_makes_one_new_draft() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = folder(root, &desk, &["linkedin"]);
    change(root, "linkedin", |r| { draft(r); r.state = State::Unconfirmed; r.reason = Some("no word came back".into()); });
    for edited in [false, true] {
        if edited {
            change(root, "linkedin", |r| r.hash = Some("an earlier page".into()));
        }
        ended(publish(root, &manager, &[], true)).await;
        assert!(pages(&desk).is_empty() && desk.log.lock().unwrap().is_empty(), "edited {edited}: nothing was opened, found or sent");
        assert_eq!(record(root, "linkedin").state, State::Unconfirmed);
    }

    let send = publish(root, &manager, &["linkedin"], true);
    until(&desk, &["page linkedin".into()]).await;
    manager.cancel_copy("linkedin");
    ended(send).await;
    assert_eq!(pages(&desk), drafts(&["linkedin"]), "one new draft, with no earlier copy handed over");
}

/// An editor copy cut off mid-send may have been pressed: it rests as unconfirmed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_left_over_sending_on_an_editor_copy_becomes_unconfirmed_and_sends_nothing() {
    let (dir, desk) = (tempfile::tempdir().unwrap(), Desk::default());
    let root = dir.path();
    let manager = folder(root, &desk, &["linkedin"]);
    change(root, "linkedin", |r| { draft(r); r.state = State::Sending; });
    for _ in 0..2 {
        ended(publish(root, &manager, &[], true)).await;
        assert!(pages(&desk).is_empty() && desk.log.lock().unwrap().is_empty());
        assert_eq!(record(root, "linkedin").state, State::Unconfirmed);
    }
}

/// An API copy that did not answer is looked up, since the network can say what became of it.
#[tokio::test]
async fn an_unconfirmed_api_copy_is_still_looked_up() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = api_site(root, State::Unconfirmed, |_| {});
    api_channel(root, &format!("publish_copy: {NEVER}, find_copy: async function () {{ return {{ success: true, copy: {{ id: '1', url: '{URL}' }} }}; }}"));
    run(root, &articles, false, None).await;
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote.map(|c| c.url)), (State::Posted, Some(URL.into())));
}

/// A copy handed over outside an editor rests: the lookup finding nothing, or the channel retried
/// without a page named, hands nothing over again. Retried for its page it does; and in an editor
/// every Try again makes a new draft.
#[tokio::test]
async fn a_copy_handed_over_outside_an_editor_rests_and_one_in_an_editor_makes_a_new_draft() {
    let handed = |r: &mut CopyRecord| {
        r.form = Some(Form::Short);
        r.handoff = Some(Handoff { id: Some("d-1".into()), open_url: Some("https://social.example.net/draft".into()), ..Default::default() });
    };
    let posts = format!("publish_copy: async function () {{ return {{ success: true, copy: {{ id: '1', url: '{URL}' }} }}; }}, find_copy: async function () {{ return {{ success: true, copy: {{ absent: true }} }}; }}");
    for (editor, retry, only_source, posted) in [
        (false, false, None, false),
        (false, true, None, false),
        (false, true, Some(SOURCE), true),
        (true, true, None, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = api_site(root, State::Unconfirmed, handed);
        api_channel(root, &posts);
        if editor {
            declare(root, "social", "editor", serde_json::json!(["short", "teaser"]));
        }
        run(root, &articles, retry, only_source).await;
        let r = records.get(UID, "social").unwrap();
        let (state, kept) = (r.state, r.handoff.is_some());
        assert_eq!((state == State::Posted, kept), (posted, !posted), "editor {editor}, retry {retry}, page {only_source:?}: {state:?}");
    }
}

/// A resting hand-off is still looked up: the copy the author published is adopted, and a lookup
/// that cannot answer leaves it as it is.
#[tokio::test]
async fn a_copy_handed_over_outside_an_editor_is_adopted_once_found_and_otherwise_left_alone() {
    let handed = |r: &mut CopyRecord| {
        r.form = Some(Form::Short);
        r.handoff = Some(Handoff { open_url: Some("https://social.example.net/new".into()), text: "paste me".into(), ..Default::default() });
    };
    for (find, posted) in [("{ success: false }".to_string(), false), (format!("{{ success: true, copy: {{ id: '1', url: '{URL}' }} }}"), true)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = api_site(root, State::Unconfirmed, handed);
        api_channel(root, &format!("publish_copy: {NEVER}, find_copy: async function () {{ return {find}; }}"));
        run(root, &articles, true, None).await;
        let r = records.get(UID, "social").unwrap();
        assert_eq!((r.state == State::Posted, r.handoff.is_some() != posted), (posted, true), "{:?}", r.state);
        assert_eq!(r.remote.map(|c| c.url), posted.then(|| URL.to_string()));
    }
}

/// A hand-off answered to an update is not a loss: the posted copy stays posted, at its address.
#[tokio::test]
async fn an_update_answered_with_a_hand_off_keeps_a_posted_copy_posted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = api_site(root, State::Posted, super::retry_tests::posted);
    api_channel(root, &format!("update_copy: async function () {{ return {}; }}, publish_copy: {NEVER}", super::retry_tests::DRAFT));
    run(root, &articles, false, None).await;
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.remote.map(|c| c.url), r.update_due), (State::Posted, Some(URL.into()), false), "{:?}", records.get(UID, "social"));
}

/// A posted copy with its own id on a channel that cannot update stays as it is after an edit and a Publish.
#[tokio::test]
async fn a_posted_copy_on_a_channel_without_update_copy_is_not_sent_by_a_publish() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = api_site(root, State::Posted, super::retry_tests::posted);
    api_channel(root, &format!("publish_copy: {NEVER}, find_copy: {NEVER}"));
    for from_page in [None, Some(SOURCE)] {
        let out = run(root, &articles, false, from_page).await;
        assert!(out.iter().all(|o| matches!(o, Outcome::AlreadyPosted { .. })), "{out:?}");
        let r = records.get(UID, "social").unwrap();
        assert_eq!((r.state, r.remote.map(|c| c.id)), (State::Posted, Some("1".into())));
        change(root, "social", |r| r.update_due = true);
    }
}

/// An older moss kept a posted copy's address when an update was answered with a hand-off.
#[tokio::test]
async fn an_old_hand_off_over_a_posted_copy_is_that_copy_and_a_publish_posts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = api_site(root, State::Posted, super::retry_tests::posted);
    api_channel(root, "publish_copy: async function () { return { success: false, message: 'posted twice' }; }, find_copy: async function () { return { success: false }; }");
    change(root, "social", |r| { draft(r); r.state = State::Scheduled; });
    drop_scheduled(root, "social");
    let out = run(root, &articles, false, Some(SOURCE)).await;
    assert!(out.iter().all(|o| matches!(o, Outcome::AlreadyPosted { .. })), "{out:?}");
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.handoff.is_none(), r.remote.map(|c| c.url)), (State::Posted, true, Some(URL.into())));
}

/// A network that answers `locked` to an update is asked once: later edits are said to stay, never as an error.
#[tokio::test]
async fn an_update_answered_locked_twice_says_no_error_and_asks_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (records, articles) = api_site(root, State::Posted, super::retry_tests::posted);
    api_channel(root, &refusal("locked"));
    assert_eq!(run(root, &articles, false, None).await, [Outcome::AlreadyPosted { url: URL.into() }]);
    api_channel(root, &format!("update_copy: {NEVER}, publish_copy: {NEVER}"));
    change(root, "social", |r| r.update_due = true);
    let second = run(root, &articles, false, Some(SOURCE)).await;
    assert!(second.iter().all(|o| matches!(o, Outcome::AlreadyPosted { .. })), "{second:?}");
    let r = records.get(UID, "social").unwrap();
    assert_eq!((r.state, r.update_due), (State::Posted, false));
}

/// Only the app has a panel, and the app always names the post it publishes: a
/// command-line or whole-folder publish runs headless, where an editor cannot open.
#[tokio::test]
async fn a_run_with_no_panel_opens_no_editor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    editor(root, "linkedin");
    let articles = site(root, &["linkedin"]);
    let map = crate::moss_paths::MossPaths::new(root).article_map();
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(map, serde_json::to_vec(&articles).unwrap()).unwrap();
    let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
    let emit = |_: &Sent| {};
    let sent = after_live(root, &SendOptions::test("https://example.org", &emit), || Ok(manager)).await.unwrap();
    assert!(!sent.iter().any(|s| matches!(s.outcome, Outcome::Posted { .. } | Outcome::HandedOff { .. } | Outcome::Open { .. })), "{sent:?}");
    let r = record(root, "linkedin");
    assert!(r.state != State::Posted && r.handoff.is_none() && r.remote.is_none(), "{r:?}");
}
