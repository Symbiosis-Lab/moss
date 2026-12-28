//! What moss records when the page of a filled draft is shut: one last ask of the
//! network by the run's own draft id, whatever the hints saw.

use super::hint_tests::{finding as asking, started, started_at, DRAFT_STANDS, PUBLISHED, UNANSWERED};
use super::press_tests::Site;
use super::*;
use crate::syndication::copy_run::{CopyRuns, Hinted};
use crate::syndication::signals::PressCheck;
use crate::engine::app_host::Holder;

/// As the hint tests' network, whose lookup shows no page: a closed page's panel refuses one.
pub(super) fn finding(then: &str) -> Site {
    let site = asking(then);
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("await globalThis.__TAURI__.core.invoke('set_action_panel_html', { html: '<p>asked</p>' });", "");
    std::fs::write(&bundle, js).unwrap(); // allow:raw_write test fixture site
    site
}

const LIVE: &str = "https://ada.social.example/p/900";

/// A network that says draft twice, then published.
fn publishing_late() -> String {
    format!("globalThis.__n = (globalThis.__n || 0) + 1; if (globalThis.__n < 3) {{ {DRAFT_STANDS} }} {PUBLISHED}")
}

/// What `social`'s copy ended as, after the author closed its page.
fn ended(sent: &[Sent]) -> &Outcome {
    &sent.iter().rev().find(|s| s.channel == "social" && !matches!(s.outcome, Outcome::Sending | Outcome::Open { .. })).expect("an end").outcome
}

/// Close the page the way a drag does, a press hinted first if `press`.
async fn closed(site: &Site, how: &str, press: bool) -> Vec<Sent> {
    let run = started(site).await;
    if press {
        run.manager.hinted("social", Hinted::Word);
    }
    match how {
        "skip" => run.manager.skip_copy("social"),
        _ => run.manager.cancel_copy("social"),
    }
    run.ends().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_dragged_shut_right_after_a_press_is_posted_when_the_network_then_says_published() {
    let site = finding(&publishing_late());
    let sent = closed(&site, "close", true).await;
    assert!(matches!(ended(&sent), Outcome::Posted { url, .. } if url == LIVE), "{sent:?}");
    assert_eq!(site.record().state, State::Posted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_published_without_a_picture_is_posted_naming_it() {
    let site = finding(&publishing_late());
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap();
    let refused = js.replace("result: 'filled',", "result: 'filled', missing: ['https://example.org/a.png'],");
    assert_ne!(js, refused, "the editor's answer names the picture");
    std::fs::write(&bundle, refused).unwrap(); // allow:raw_write test fixture site
    let sent = closed(&site, "close", true).await;
    assert_eq!(ended(&sent), &Outcome::Posted { url: LIVE.into(), missing: vec!["https://example.org/a.png".into()] }, "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skip_right_after_a_press_is_posted_when_the_network_then_says_published() {
    let site = finding(&publishing_late());
    let sent = closed(&site, "skip", true).await;
    assert!(matches!(ended(&sent), Outcome::Posted { .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Posted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_shut_with_no_press_and_always_a_draft_is_refused_and_the_copy_is_due_again() {
    let site = finding(DRAFT_STANDS);
    let sent = closed(&site, "close", false).await;
    assert!(matches!(ended(&sent), Outcome::Held { why: HeldWhy::Stopped, reason } if reason.contains("not posted")), "{sent:?}");
    let record = site.record();
    assert_eq!((record.state, record.handoff), (State::Due, None));
}

/// A network whose lookup is a POST, as X's Relay queries are: the shut page must not refuse it as a write.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lookup_made_by_post_after_the_page_is_shut_is_asked_and_the_copy_is_due_again() {
    let read = "try { await fetch('https://ada.social.example/read', { method: 'POST', body: '{}', read: true }); } catch (e) { if (String(e).includes('closed')) throw e; }";
    for how in ["close", "skip"] {
        let site = finding(&format!("{read} {DRAFT_STANDS}"));
        let sent = closed(&site, how, false).await;
        assert!(matches!(ended(&sent), Outcome::Held { why: HeldWhy::Stopped, reason } if reason.contains("not posted")), "{how}: {sent:?}");
        let record = site.record();
        assert_eq!((record.state, record.handoff), (State::Due, None), "{how}");
    }
}

/// The word is the call's own: a POST that does not say it only asks is still a write, refused once the page is shut.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_post_not_called_a_read_is_still_refused_after_the_page_is_shut() {
    let site = finding(&format!("try {{ await globalThis.__TAURI__.core.invoke('fetch', {{ url: 'https://ada.social.example/read', method: 'POST', body: '{{}}' }}); }} catch (e) {{ if (String(e).includes('closed')) throw e; }} {DRAFT_STANDS}"));
    let sent = closed(&site, "close", false).await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { .. }), "{sent:?}");
}

/// The `publish_copy` hook wakes once its page is shut, while the grace of the close still keeps it: its unmarked POST must be refused and never reach the network.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_that_wakes_after_the_page_is_shut_is_refused_its_unmarked_post() {
    use crate::plugins::runtime::redirect_tests::{reply, Server};
    use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
    // The server holds the hook's first call until the test has shut the page: the shut, not a clock, wakes the hook.
    let shut = Arc::new(AtomicBool::new(false));
    let held = shut.clone();
    let server = Server::new(move |_, r| {
        while r.line.contains("/hold") && !held.load(Ordering::SeqCst) { std::thread::sleep(std::time::Duration::from_millis(2)); }
        reply(200, None, "{}")
    });
    let post = |path: &str, read: bool| format!("fetch('{}{path}', {{ method: 'POST', body: '{{}}', read: {read} }})", server.url);
    let woke = format!("await {}; {}.catch(() => {{}}); {}.catch(() => {{}}); await new Promise(() => {{}});", post("/hold", true), post("/old", false), post("/woke", true));
    let site = finding(&format!("await {};{DRAFT_STANDS}", post("/read", true)));
    let plugin = site.dir.path().join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["network"] = serde_json::json!({ "hosts": [server.url.trim_start_matches("http://")] });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    let bundle = plugin.join("main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("await new Promise(() => {}); }", &format!("{woke} }}"));
    std::fs::write(&bundle, js).unwrap(); // allow:raw_write test fixture site
    let run = started(&site).await;
    run.manager.cancel_copy("social");
    shut.store(true, Ordering::SeqCst);
    let sent = run.ends().await;
    let paths: Vec<String> = server.finish().iter().map(|r| r.line.split(' ').nth(1).unwrap_or_default().to_string()).collect();
    assert!(matches!(ended(&sent), Outcome::Held { why: HeldWhy::Stopped, .. }), "{paths:?} {sent:?}");
    assert!(paths.contains(&"/woke".to_string()), "the hook woke after the shut: {paths:?}");
    assert!(paths.contains(&"/read".to_string()), "{paths:?}");
    assert!(!paths.contains(&"/old".to_string()), "an unmarked POST of the shut copy reached the network: {paths:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_shut_after_a_press_and_always_a_draft_is_unconfirmed() {
    let site = finding(DRAFT_STANDS);
    let sent = closed(&site, "close", true).await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { author_looks: true, .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Unconfirmed);
}

/// As the real article hand-off: it answers, within the grace a close leaves it, that the draft is where the author left it.
fn answering_the_close(site: &Site) {
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let hand_off = "return { success: true, copy: { handoff: { text: '', open_url: 'https://ada.social.example/edit/77', id: '77' } } }; }";
    let js = std::fs::read_to_string(&bundle).unwrap().replace("await new Promise(() => {}); }", &format!("await new Promise(r => setTimeout(r, 400)); {hand_off}"));
    std::fs::write(&bundle, js).unwrap(); // allow:raw_write test fixture site
}

/// The hook's hand-off, answered at the close, does not say whether the draft was published.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_answering_the_close_with_a_hand_off_leaves_it_to_the_final_ask_and_the_press() {
    for how in ["close", "skip"] {
        let site = finding(DRAFT_STANDS);
        answering_the_close(&site);
        let sent = closed(&site, how, false).await;
        assert!(matches!(ended(&sent), Outcome::Held { why: HeldWhy::Stopped, reason } if reason.contains("not posted")), "{how}: {sent:?}");
        assert_eq!((site.record().state, site.record().handoff), (State::Due, None), "{how}");
    }
    let site = finding(DRAFT_STANDS);
    answering_the_close(&site);
    let sent = closed(&site, "close", true).await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { author_looks: true, .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Unconfirmed);
}

/// The person closes a pressed draft and the hook answers with its hand-off the moment it is let go: the copy, shut before that, ends unconfirmed and is never handed off.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_answering_at_once_after_the_shut_cannot_hand_off_a_pressed_draft() {
    use crate::plugins::runtime::redirect_tests::{reply, Server};
    use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
    let shut = Arc::new(AtomicBool::new(false));
    let held = shut.clone();
    let server = Server::new(move |_, r| {
        while r.line.contains("/hold") && !held.load(Ordering::SeqCst) { std::thread::sleep(std::time::Duration::from_millis(2)); }
        reply(200, None, "{}")
    });
    let site = finding(DRAFT_STANDS);
    let plugin = site.dir.path().join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["network"] = serde_json::json!({ "hosts": [server.url.trim_start_matches("http://")] });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    let bundle = plugin.join("main.bundle.js");
    let hand_off = format!("await fetch('{}/hold', {{ method: 'POST', body: '{{}}', read: true }}); return {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://ada.social.example/edit/77', id: '77' }} }} }}; }}", server.url);
    let js = std::fs::read_to_string(&bundle).unwrap().replace("await new Promise(() => {}); }", &hand_off);
    std::fs::write(&bundle, js).unwrap(); // allow:raw_write test fixture site
    let run = started(&site).await;
    run.manager.hinted("social", Hinted::Word);
    assert!(run.manager.shut_copy("social"));
    shut.store(true, Ordering::SeqCst);
    run.manager.page_closed("social");
    let sent = run.ends().await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { author_looks: true, .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Unconfirmed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_with_no_id_cannot_be_asked_and_is_unconfirmed() {
    let site = finding(DRAFT_STANDS);
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("ada.social.example/edit/77", "ada.social.example/home");
    std::fs::write(&bundle, js).unwrap(); // allow:raw_write test fixture site
    let sent = closed(&site, "close", false).await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { author_looks: true, .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Unconfirmed);
}

/// As LinkedIn declares itself: no lookup of a draft, a press read from the editor's own request.
pub(super) fn as_linkedin(site: &Site, fills_at: &str) {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plugins/linkedin-signals.json")).unwrap();
    let plugin = site.dir.path().join(".moss/plugins/social");
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
    manifest["domains"] = serde_json::json!(["linkedin.com", "www.linkedin.com"]);
    manifest["contributes"]["channel"]["syndication"]["finds_drafts"] = false.into();
    manifest["contributes"]["channel"]["syndication"]["signals"] = fixture["signals"].clone();
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
    std::fs::write(plugin.join("config.json"), r#"{"host": "www.linkedin.com"}"#).unwrap(); // allow:raw_write test fixture site
    std::fs::write(plugin.join("recordings.json"), fixture["recordings"].to_string()).unwrap(); // allow:raw_write test fixture site
    let bundle = plugin.join("main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap().replace("https://ada.social.example/edit/77", fills_at);
    std::fs::write(bundle, js).unwrap(); // allow:raw_write test fixture site
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_answer_in_time_is_unconfirmed() {
    let site = finding(UNANSWERED);
    let sent = closed(&site, "close", false).await;
    assert!(matches!(ended(&sent), Outcome::Unconfirmed { author_looks: true, .. }), "{sent:?}");
}

/// The close, answered by the hook at once, comes while a hint's ask is still under way:
/// the engine runs one `find_copy` at a time, so an overlapping call is answered as a draft here,
/// hiding the publish the final ask alone finds once the first has ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_close_during_an_ask_waits_for_it_and_never_asks_twice_at_once() {
    let site = finding(&format!(
        "const first = (globalThis.__asks = (globalThis.__asks || 0) + 1) === 1; globalThis.__busy = (globalThis.__busy || 0) + 1; \
         const overlapped = globalThis.__busy > 1; await new Promise(r => setTimeout(r, first ? 900 : 20)); globalThis.__busy -= 1; \
         if (first || overlapped) {{ {DRAFT_STANDS} }} {PUBLISHED}"
    ));
    answering_the_close(&site);
    let run = started(&site).await;
    run.manager.hinted("social", Hinted::Word);
    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    run.manager.cancel_copy("social");
    let sent = run.ends().await;
    assert!(matches!(ended(&sent), Outcome::Posted { .. }), "{sent:?}");
    assert_eq!(site.record().state, State::Posted);
}

/// A copy's own opening hint is moss's, not a press; a request, a word and a leaving are, and a new fill clears them.
#[test]
fn only_a_request_a_word_or_a_leaving_counts_as_a_press_and_a_new_fill_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let signals: crate::syndication::signals::Signals = serde_json::from_value(serde_json::json!({ "address": "https://ada.social.example/edit/{id}" })).unwrap();
    let mut channel = crate::plugins::manager::copies::CopyChannel::default();
    (channel.spec.signals, channel.domains) = (signals.in_force(dir.path(), None, &["social.example".into()]), vec!["social.example".into()]);
    let record = CopyRecord::due("page-a", "social", "post.md", "post/");
    let holder = Holder { folder: "/site".into(), plugin: "social".into() };
    let fresh = || {
        let runs = CopyRuns::default();
        let held = runs.begin_copy(holder.clone(), PressCheck::of(&record, &channel).map(|mut p| { p.reset(); p }));
        (runs, held)
    };
    let url = "https://ada.social.example/edit/88";
    let (runs, held) = fresh();
    assert!(runs.opened_draft(&holder, url));
    assert!(!held.facts().pressed, "an opening is no press");
    for how in [Hinted::Request, Hinted::Word, Hinted::Left] {
        let (runs, held) = fresh();
        runs.filled_at(&holder, Some(url), Vec::new(), true);
        runs.hinted(&holder, how);
        assert!(held.facts().pressed, "{how:?}");
        runs.filled_at(&holder, Some(url), Vec::new(), true);
        assert!(!held.facts().pressed, "{how:?}: a new fill starts again");
    }
}

/// A page closed with no press, the network saying draft: the copy is due, so the next Publish
/// of the same article, edited or not, opens a new draft.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_left_unpressed_is_due_and_the_next_publish_opens_a_new_one() {
    let site = finding(DRAFT_STANDS);
    let fills = || site.desk.log.lock().unwrap().iter().filter(|l| *l == "fill social").count();
    closed(&site, "close", false).await;
    assert_eq!((site.record().state, fills()), (State::Due, 1));
    let (root, articles, manager) = (site.dir.path().to_path_buf(), site.articles.clone(), super::fixtures::manager_at(site.dir.path(), &site.desk));
    let sending = manager.clone();
    let send = tokio::spawn(async move {
        let emit = |_: &Sent| {};
        let opts = SendOptions { only_source: Some("a.md"), ..SendOptions::test("https://example.org", &emit) };
        send_due(&root, &sending, &articles, &opts).await.unwrap()
    });
    let again = async { while fills() < 2 { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
    tokio::time::timeout(std::time::Duration::from_secs(10), again).await.expect("a new draft is filled");
    manager.cancel_copy("social");
    tokio::time::timeout(std::time::Duration::from_secs(20), send).await.expect("the send ends").unwrap();
}

/// As X's plugin runs: its page shows the draft the network saved itself, nothing of ours goes in,
/// and the hook answers the close with a plain hand-off.
fn keeping_its_own_draft(site: &Site) {
    answering_the_close(site);
    let bundle = site.dir.path().join(".moss/plugins/social/main.bundle.js");
    let js = std::fs::read_to_string(&bundle).unwrap();
    let start = js.find("await globalThis.__TAURI__.core.invoke('fill_browser_panel'").expect("a fill");
    let end = start + js[start..].find("); ").expect("its end") + 3;
    std::fs::write(&bundle, format!("{}{}", &js[..start], &js[end..])).unwrap(); // allow:raw_write test fixture site
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_that_kept_its_own_draft_is_asked_when_shut_and_posted_if_the_network_says_published() {
    let site = finding(PUBLISHED);
    keeping_its_own_draft(&site);
    let run = started_at(&site, None, "page social").await;
    run.manager.cancel_copy("social");
    let sent = run.ends().await;
    assert!(matches!(ended(&sent), Outcome::Posted { url, .. } if url == LIVE), "{sent:?}");
    assert_eq!(site.record().state, State::Posted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_that_kept_its_own_draft_is_due_again_when_shut_unpressed_and_still_a_draft() {
    let site = finding(DRAFT_STANDS);
    keeping_its_own_draft(&site);
    let run = started_at(&site, None, "page social").await;
    run.manager.cancel_copy("social");
    let sent = run.ends().await;
    assert!(matches!(ended(&sent), Outcome::Held { why: HeldWhy::Stopped, .. }), "{sent:?}");
    assert_eq!((site.record().state, site.record().handoff), (State::Due, None));
}

/// "I published it" is taken for a page the person sees, whether moss filled it or opened it by a
/// request alone, and for one whose fill was refused; never before the page is shown or after it shut.
#[test]
fn the_authors_word_is_taken_for_a_shown_page_filled_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let signals: crate::syndication::signals::Signals = serde_json::from_value(serde_json::json!({ "address": "https://ada.social.example/edit/{id}" })).unwrap();
    let mut channel = crate::plugins::manager::copies::CopyChannel::default();
    (channel.spec.signals, channel.domains) = (signals.in_force(dir.path(), None, &["social.example".into()]), vec!["social.example".into()]);
    let record = CopyRecord::due("page-a", "social", "post.md", "post/");
    let holder = Holder { folder: "/site".into(), plugin: "social".into() };
    let url = "https://ada.social.example/edit/88";
    let fresh = || {
        let runs = CopyRuns::default();
        let held = runs.begin_copy(holder.clone(), PressCheck::of(&record, &channel).map(|mut p| { p.reset(); p }));
        (runs, held)
    };
    let (runs, _held) = fresh();
    assert!(runs.opened_draft(&holder, url));
    assert!(!runs.told(&holder), "the page is not shown yet");
    runs.page_shown(&holder);
    assert!(runs.told(&holder), "an unfilled page, opened by a request, shown");
    let (runs, _held) = fresh();
    runs.page_shown(&holder);
    let before = runs.begin_fill(&holder).unwrap_or(false);
    runs.undo_fill(&holder, before);
    assert!(runs.told(&holder), "a refused fill leaves the shown page to the person");
}
