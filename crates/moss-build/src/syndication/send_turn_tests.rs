//! Each channel sends in its own turn.

use super::*;
pub(super) use super::fixtures::{manager_at, site, PanelDesk, UID};

/// A channel whose `publish_copy` answers after `ms`, numbering its posts.
pub(super) fn posting_after(root: &Path, name: &str, ms: u32) {
    let js = format!("(() => {{ let n = 0; return {{ publish_copy: async function () {{ n += 1; const id = String(n); \
        await new Promise(r => setTimeout(r, {ms})); \
        return {{ success: true, copy: {{ id, url: 'https://{name}.example.net/' + id }} }}; }} }}; }})()");
    super::super::test_channel(root, name, &js);
}

fn manager(root: &Path) -> std::sync::Arc<PluginManager> {
    crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap()
}

pub(super) fn posted(sent: &[Sent]) -> Vec<(&str, &str)> {
    sent.iter().filter_map(|s| match &s.outcome {
        Outcome::Posted { url, .. } => Some((s.channel.as_str(), url.as_str())),
        _ => None,
    }).collect()
}

/// A copy waiting on a person (here, a slow answer) holds back only its own
/// channel: the post's next channel posts meanwhile, and the result still
/// reads in the post's order.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_channel_holds_back_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Named so the slow channel also sorts first.
    let articles = site(root, &["early", "late"]);
    posting_after(root, "early", 1500);
    posting_after(root, "late", 0);
    let heard = std::sync::Mutex::new(Vec::new());
    let emit = |s: &Sent| if matches!(s.outcome, Outcome::Posted { .. }) { heard.lock().unwrap().push(s.channel.clone()) };
    let sent = send_due(root, &manager(root), &articles, &SendOptions::test("https://example.org", &emit)).await.unwrap();
    assert_eq!(*heard.lock().unwrap(), ["late", "early"], "the quick channel posts while the slow one waits");
    assert_eq!(posted(&sent), [("early", "https://early.example.net/1"), ("late", "https://late.example.net/1")]);
}

/// Two sends working on one channel at once post its copy once: the second
/// waits for the channel and finds the copy already posted. Without the
/// turn, the plugin's hooks would also run twice at once, which the engine
/// cannot do for one hook.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_sends_sharing_a_channel_post_it_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let articles = site(root, &["one"]);
    posting_after(root, "one", 300);
    let manager = manager(root);
    let emit = |_: &Sent| {};
    let opts = SendOptions::test("https://example.org", &emit);
    let config = crate::build::site_config::read_project_config(&root.to_string_lossy()).unwrap();
    let (a, b) = tokio::join!(send_in_turn(root, &manager, &articles, &config, &opts), send_in_turn(root, &manager, &articles, &config, &opts));
    let both: Vec<Sent> = a.into_iter().chain(b).collect();
    assert_eq!(posted(&both), [("one", "https://one.example.net/1")], "{:?}", both.iter().map(|s| &s.outcome).collect::<Vec<_>>());
    let record = Records::in_vault(&crate::moss_paths::MossPaths::new(root)).get(UID, "one").unwrap();
    assert_eq!(record.state, State::Posted);
}

/// A channel whose `publish_copy` runs `first`, shows a page, waits `ms`, then runs `then` and posts.
fn showing_a_page(root: &Path, name: &str, first: &str, ms: u32, then: &str) {
    let js = format!("({{ publish_copy: async function () {{ {first} \
        await globalThis.__TAURI__.core.invoke('set_action_panel_html', {{ html: '<p>{name}</p>' }}); \
        await new Promise(r => setTimeout(r, {ms})); {then} \
        return {{ success: true, copy: {{ id: '1', url: 'https://{name}.example.net/1' }} }}; }} }})");
    super::super::test_channel(root, name, &js);
}

/// `send_due` at `desk`, failing rather than hanging when a copy never gets the panel.
async fn within_ten_seconds(root: &Path, desk: &std::sync::Arc<PanelDesk>, articles: &ArticleMap, emit: &(dyn Fn(&Sent) + Sync)) -> Vec<Sent> {
    let (manager, opts) = (manager_at(root, desk), SendOptions::test("https://example.org", emit));
    tokio::time::timeout(std::time::Duration::from_secs(10), send_due(root, &manager, articles, &opts)).await.expect("each copy's turn passes to the next when its hook ends").unwrap()
}

pub(super) const CLOSES: &str = "await globalThis.__TAURI__.core.invoke('close_action_panel', {});";
const AFTER_A_PAGE: &str = "await globalThis.__TAURI__.core.invoke('return_to_editor', {});";
const SLOWLY: &str = "await new Promise(r => setTimeout(r, 300));";

/// Two copies that show pages take the panel one at a time: the second
/// copy's page shows only after the first copy's hook has ended, so it never
/// replaces a page the person is still using. The late copy asks for the
/// panel only once the early one, slow to start, holds it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_copies_show_their_pages_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let articles = site(root, &["early", "late"]);
    showing_a_page(root, "early", SLOWLY, 800, CLOSES);
    showing_a_page(root, "late", AFTER_A_PAGE, 0, CLOSES);
    let desk = std::sync::Arc::new(PanelDesk::default());
    let emit = |_: &Sent| {};
    let sent = within_ten_seconds(root, &desk, &articles, &emit).await;
    assert_eq!(posted(&sent).len(), 2, "{:?}", sent.iter().map(|s| &s.outcome).collect::<Vec<_>>());
    assert_eq!(*desk.log.lock().unwrap(), ["page early", "close early", "page late", "close late"]);
}

/// A copy whose hook has ended closes nothing: the page showing is the next
/// copy's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_close_after_the_turn_has_passed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let articles = site(root, &["early", "late"]);
    showing_a_page(root, "early", "", 0, &format!("setTimeout(async () => {{ {CLOSES} }}, 400);"));
    showing_a_page(root, "late", AFTER_A_PAGE, 1200, "");
    let desk = std::sync::Arc::new(PanelDesk::default());
    let emit = |_: &Sent| {};
    let sent = within_ten_seconds(root, &desk, &articles, &emit).await;
    assert_eq!(posted(&sent).len(), 2, "{:?}", sent.iter().map(|s| &s.outcome).collect::<Vec<_>>());
    assert_eq!(*desk.log.lock().unwrap(), ["page early", "page late"]);
}

/// A send leaves its steps in the app's log, in fixed words and counts, and no
/// log file in the folder. Nothing the network, the plugin's answer or the post
/// says is in a line.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sends_lines_are_fixed_words_and_counts() {
    use crate::build::cache::tests::{install_capture, logged_lines};
    install_capture();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut articles = site(root, &["miravale", "refuses"]);
    for post in articles.articles.values_mut() {
        post.title = "planted-7f3 title".into();
    }
    crate::build::scan::article_bodies::give_bodies(root, &mut articles, &[("a/", "planted-7f3 body\n", None)]).unwrap();
    let missing: Vec<String> = (0..37).map(|n| format!("https://planted-7f3.example/{n}.png")).collect();
    super::super::test_channel(root, "miravale", &format!("{{ publish_copy: async function () {{ return {{ success: true, copy: {{ handoff: \
        {{ text: 'planted-7f3 draft words', open_url: 'https://social.example.net/planted-7f3/123456789', missing: {} }} }} }}; }} }}", serde_json::json!(missing)));
    super::super::test_channel(root, "refuses", "{ publish_copy: async function () { return { success: false, message: 'planted-7f3 title' }; } }");
    let emit = |_: &Sent| {};
    send_due(root, &manager(root), &articles, &SendOptions::test("https://example.org", &emit)).await.unwrap();

    assert_eq!(logged_lines(log::Level::Info, "other outcome outcome=handed_off missing=37").len(), 1);
    assert!(!logged_lines(log::Level::Info, "other outcome outcome=refused cause=").is_empty());
    assert!(!logged_lines(log::Level::Info, "other job publish_copy").is_empty());
    for level in [log::Level::Error, log::Level::Warn, log::Level::Info, log::Level::Debug] {
        assert_eq!(logged_lines(level, "planted-7f3"), Vec::<String>::new());
        assert_eq!(logged_lines(level, "miravale outcome"), Vec::<String>::new());
    }
    assert!(!root.join(".moss/logs").exists());
}
