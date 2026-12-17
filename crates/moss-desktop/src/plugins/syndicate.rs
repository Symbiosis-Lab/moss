//! Sending a post's due copies to the networks it names, once its publish is
//! live. moss plans the copies when the publish lands and sends
//! them here.

use crate::log_report::perf;
use moss_build::syndication::choose::{self, ChannelChoice};
use moss_build::syndication::send::{self, Sent};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

/// One send per folder at a time. A send reads the folder's records once and
/// can wait minutes in the Matters editor; a second send meanwhile would post
/// the copies still due in the first one's snapshot, and the first would post
/// them again when it resumes. A send that finds the folder busy sends
/// nothing: its copies stay due for the next run, and its publish never waits.
fn folder_turn(folder_path: &str) -> Arc<tokio::sync::Mutex<()>> {
    static TURNS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
    TURNS.lock().unwrap_or_else(|e| e.into_inner()).entry(folder_path.to_string()).or_default().clone()
}

/// The address a copy links back to when its record has none of its own: the
/// custom domain once its DNS is live (the rule the deploy success surfaces
/// use), else the address the publish reported.
fn copy_site_url(folder_path: &str, reported: &str) -> String {
    crate::domain::config::get_domain_config(folder_path)
        .ok()
        .and_then(|config| crate::domain::config::live_custom_domain_url(&config))
        .unwrap_or_else(|| reported.to_string())
}

/// Which copies a send covers. The ship names the post on screen; a row's fix
/// names one copy, and may post an uncertain copy anyway. One post has one
/// copy per channel, so the engine's per-run limit never holds one back.
#[derive(Debug, Clone, Default, serde::Deserialize, specta::Type)]
pub struct SendRequest {
    /// The post, relative to the folder with `/`. A publish sends only the
    /// post on screen: other posts' due copies wait for their own publish.
    pub only_source: String,
    pub only_channel: Option<String>,
    /// Channels the author pressed Try again or Post anyway for: each is sent
    /// even where it may already stand.
    #[serde(default)]
    pub retry: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum SendAnswer {
    Sent { copies: Vec<Sent> },
    /// Another send holds the folder; nothing was sent and every copy stays due.
    Busy,
}

/// How long a publish waits for the send before it, which was stopped, to end.
const STOPPED_SEND_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The folder's turn: now, or when the send holding it was stopped, once that
/// has ended, so Publish right after a stop is not refused.
async fn turn_for(turn: &tokio::sync::Mutex<()>, stopping: bool) -> Option<tokio::sync::MutexGuard<'_, ()>> {
    match turn.try_lock() {
        Ok(held) => Some(held),
        Err(_) if stopping => tokio::time::timeout(STOPPED_SEND_WAIT, turn.lock()).await.ok(),
        Err(_) => None,
    }
}

/// Send the post's due copies, unless a send is already running in the folder.
/// `check_pages` fetches each page before posting its copy, for a publish that
/// returned before its host serves the pages; after a Live verdict the app
/// passes false. A config newer than this app is refused before any channel
/// loads: its channel settings would read as defaults, and moss would guess
/// wrong about which networks are installed.
async fn send_in_turn(
    folder_path: &str,
    reported_url: &str,
    check_pages: bool,
    request: &SendRequest,
    emit: &(dyn Fn(&Sent) + Sync),
    stopping: bool,
    look: Option<moss_build::syndication::hint::Look<'_>>,
    manager: impl FnOnce() -> Result<Arc<super::PluginManager>, String>,
) -> Result<SendAnswer, String> {
    crate::build::site_config::ensure_config_current(folder_path)?;
    let turn = folder_turn(folder_path);
    let Some(_turn) = turn_for(&turn, stopping).await else { return Ok(SendAnswer::Busy) };
    let site_url = copy_site_url(folder_path, reported_url);
    let sign_ins = moss_build::syndication::sign_ins::SignIns::app_default();
    let opts = send::SendOptions {
        site_url: &site_url,
        retry: &request.retry,
        emit,
        only_source: Some(&request.only_source),
        only_channel: request.only_channel.as_deref(),
        cap: send::PER_RUN,
        check_pages,
        sign_ins: sign_ins.as_ref(),
        look,
    };
    Ok(SendAnswer::Sent { copies: send::after_live(Path::new(folder_path), &opts, manager).await })
}

/// [`send_in_turn`], recording its start, each copy and how it ended.
async fn send_due(
    folder_path: &str,
    reported_url: &str,
    check_pages: bool,
    request: &SendRequest,
    emit: &(dyn Fn(&Sent) + Sync),
    record: &(dyn Fn(perf::Line) + Sync),
    stopping: bool,
    look: Option<moss_build::syndication::hint::Look<'_>>,
    manager: impl FnOnce() -> Result<Arc<super::PluginManager>, String>,
) -> Result<SendAnswer, String> {
    let started = std::time::Instant::now();
    record(perf::format_send_start(request.only_channel.as_deref(), check_pages));
    let emit = |s: &Sent| {
        record(perf::format_copy(s));
        emit(s);
    };
    let answer = send_in_turn(folder_path, reported_url, check_pages, request, &emit, stopping, look, manager).await;
    let (outcome, copies) = match &answer {
        Err(_) => ("refused", 0),
        Ok(SendAnswer::Busy) => ("busy", 0),
        Ok(SendAnswer::Sent { copies }) => ("sent", copies.len()),
    };
    record(perf::format_send_end(outcome, copies, started.elapsed()));
    answer
}

/// The opener whose copy ends when its page leaves the panel: every change
/// but the opener's own. A copy waiting on a page that is gone would hold the
/// folder's turn until the plugin gave up; a plugin navigating or closing its
/// own page keeps a copy that finishes.
pub(crate) fn ends_copy<'a>(opener: Option<&'a str>, by: Option<&str>) -> Option<&'a str> {
    opener.filter(|o| Some(*o) != by)
}

/// Stop `plugin`'s send and shut its copy to writes, its page still in the panel.
/// True when there was a copy to end: [`copy_page_closed`] finishes it.
pub(crate) fn shut_copy(app: &tauri::AppHandle, plugin: &str) -> bool {
    open_manager(app).is_some_and(|manager| manager.shut_copy(plugin))
}

/// Finish [`shut_copy`] once the page is gone.
pub(crate) fn copy_page_closed(app: &tauri::AppHandle, plugin: &str) {
    if let Some(manager) = open_manager(app) {
        manager.page_closed(plugin);
    }
}

/// The open folder's manager, if it has loaded.
pub(crate) fn open_manager(app: &tauri::AppHandle) -> Option<Arc<super::PluginManager>> {
    use tauri::Manager;
    let project = app.try_state::<crate::state::AppState>()?.require_project_path().ok()?;
    super::tauri_app_host::managers(app).get_existing(&project.to_string_lossy())
}

/// The panel bar's Skip: the channel is off for this post, its copy ends, and
/// the send goes on. The page closes as its opener's own change, since a close
/// by anyone else stops the send.
#[tauri::command]
#[specta::specta]
pub async fn skip_copy(app: tauri::AppHandle, folder_path: String, source: String, channel: String) -> Result<Vec<ChannelChoice>, String> {
    let choices = set_post_channel(folder_path, source, channel.clone(), false).await?;
    if let Some(manager) = open_manager(&app) {
        manager.skip_copy(&channel);
    }
    super::runtime::browser::close_panel_of(&app, &channel);
    Ok(choices)
}

/// The panel bar's Published: the author says the draft open there is out. Its copy
/// is recorded as posted with no address, nothing is sent again, and the send goes on.
#[tauri::command]
#[specta::specta]
pub async fn confirm_copy(app: tauri::AppHandle, channel: String) -> Result<(), String> {
    let manager = open_manager(&app).ok_or("no folder is open")?;
    if !manager.confirm_copy(&channel) {
        return Err("no draft of this send is waiting there".into());
    }
    super::runtime::browser::close_panel_of(&app, &channel);
    Ok(())
}

/// Stop the send, as shutting its panel does.
#[tauri::command]
#[specta::specta]
pub async fn stop_copies(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(manager) = open_manager(&app) {
        manager.stop_send();
    }
    super::runtime::browser::close_browser_panel(&app, None);
    Ok(())
}

/// Send the copies a publish or a row's fix asks for, telling `on_copy` about
/// each one as it starts and as it ends.
#[tauri::command]
#[specta::specta]
pub async fn send_copies(
    app: tauri::AppHandle,
    folder_path: String,
    site_url: String,
    check_pages: bool,
    request: SendRequest,
    on_copy: tauri::ipc::Channel<Sent>,
) -> Result<SendAnswer, String> {
    let emit = |s: &Sent| {
        let _ = on_copy.send(s.clone());
    };
    let stopping = super::tauri_app_host::managers(&app).get_existing(&folder_path).is_some_and(|m| m.send_stopping());
    let look = |channel: String, draft| -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<moss_build::syndication::signals::Seen>> + Send>> {
        let app = app.clone();
        Box::pin(async move { super::runtime::browser::load::load_aside(&app, &channel, draft).await.unwrap_or_default() })
    };
    let answer = Box::pin(send_due(&folder_path, &site_url, check_pages, &request, &emit, &crate::log_report::stream::record, stopping, Some(&look), || super::tauri_app_host::managers(&app).get_or_create(&folder_path))).await;
    // A row reads a plain kind; the detail behind it is kept here. Only the
    // copies that did not go: a hand-off's line carries the post's whole text.
    if let Ok(SendAnswer::Sent { copies }) = &answer {
        if let Some(line) = stuck_log(copies) {
            log::info!(target: "syndication", "{line}");
        }
    }
    answer
}

/// The log's lines for the copies that did not go: what the desktop says, never a command to run.
fn stuck_log(copies: &[Sent]) -> Option<String> {
    let stuck: Vec<Sent> = copies.iter().filter(|s| matches!(s.outcome, send::Outcome::Held { .. } | send::Outcome::Refused { .. } | send::Outcome::Unconfirmed { .. })).cloned().collect();
    (!stuck.is_empty()).then(|| send::render_for_app(&stuck))
}

/// The channel buttons' reads and writes: these only cross the IPC seam, off the
/// main thread because a read scans the site's plugins and its records.
async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string())
}

/// What a post's channel buttons show, read from its files. `None` when the
/// post is not in the latest build or its file has not arrived.
#[tauri::command]
#[specta::specta]
pub async fn read_post_channels(folder_path: String, source: String) -> Result<Option<Vec<ChannelChoice>>, String> {
    off_thread(move || choose::read_post(&PathBuf::from(folder_path), &source)).await
}

/// Set one channel on a post. Returns what its buttons show after the write.
#[tauri::command]
#[specta::specta]
pub async fn set_post_channel(folder_path: String, source: String, channel: String, on: bool) -> Result<Vec<ChannelChoice>, String> {
    off_thread(move || choose::set_post(&PathBuf::from(folder_path), &source, &channel, on)).await?
}

/// Make a post's copy go out a second time with the next publish, or take that
/// back. Returns what its buttons show after.
#[tauri::command]
#[specta::specta]
pub async fn post_again(folder_path: String, source: String, channel: String, again: bool) -> Result<Vec<ChannelChoice>, String> {
    off_thread(move || choose::post_again(&PathBuf::from(folder_path), &source, &channel, again)).await?
}

/// Ask for a posted copy to be deleted from its network, or keep it while the
/// deletion still waits. The next send deletes it. Returns what the post's
/// buttons show after.
#[tauri::command]
#[specta::specta]
pub async fn remove_copy(folder_path: String, source: String, channel: String, remove: bool) -> Result<Vec<ChannelChoice>, String> {
    off_thread(move || choose::remove_copy(&PathBuf::from(folder_path), &source, &channel, remove)).await?
}

/// Whether the page's posted copies are still on their networks, asked when it
/// opens and before Publish. Returns the copies forgotten. A folder busy
/// sending is checked the next time. A copy is looked up by its id, so the
/// site's address matters only once it has a custom domain.
#[tauri::command]
#[specta::specta]
pub async fn check_copies(app: tauri::AppHandle, folder_path: String, source: String) -> Result<Vec<Sent>, String> {
    let turn = folder_turn(&folder_path);
    let Ok(_turn) = turn.try_lock() else { return Ok(Vec::new()) };
    let manager = super::tauri_app_host::managers(&app).get_or_create(&folder_path)?;
    let site_url = copy_site_url(&folder_path, "");
    Ok(moss_build::syndication::found::check_copies(Path::new(&folder_path), &manager, &source, &site_url).await)
}

/// Record a copy the author says already exists on a channel, at this address.
#[tauri::command]
#[specta::specta]
pub async fn adopt_copy(folder_path: String, source: String, channel: String, url: String) -> Result<choose::Adopted, choose::AdoptRefusal> {
    tokio::task::spawn_blocking(move || choose::adopt(&PathBuf::from(folder_path), &source, &channel, &url))
        .await
        .unwrap_or(Err(choose::AdoptRefusal::Busy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_build::syndication::record::{CopyRecord, Records};
    use moss_build::syndication::send::Outcome;
    use std::fs;

    #[test]
    fn a_refused_copy_is_logged_without_a_command_to_run() {
        let refused = Sent {
            source_path: "posts/essay.md".into(),
            channel: "linkedin".into(),
            outcome: Outcome::Refused { cause: moss_build::syndication::record::Cause::Content, reason: "the draft could not be filled again".into() },
            write_back: None,
        };
        let line = stuck_log(&[refused]).unwrap();
        assert!(line.contains("the draft could not be filled again") && !line.contains("moss publish"), "{line}");
    }

    fn essay() -> SendRequest {
        SendRequest { only_source: "posts/essay.md".into(), ..Default::default() }
    }

    #[tokio::test]
    async fn a_config_newer_than_the_app_is_refused_before_any_channel_loads() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".moss")).unwrap();
        let future = moss_build::config::migrations::CURRENT_VERSION + 1;
        fs::write(dir.path().join(".moss/config.toml"), format!("schema_version = {future}\n")).unwrap();

        let err = send_due(dir.path().to_str().unwrap(), "https://example.org", false, &essay(), &|_| {}, &|_| {}, false, None, || panic!("no channel may load")).await.unwrap_err();
        assert!(err.contains("schema_version") && err.contains("newer"), "got: {err}");
    }

    /// A site with one long article due on a channel that takes long posts.
    fn due_long_copy(root: &Path) {
        let plugin = root.join(".moss/plugins/longform");
        fs::create_dir_all(&plugin).unwrap();
        let manifest = serde_json::json!({
            "name": "longform", "version": "0.0.1", "display_name": "longform", "description": "", "author": "",
            "entry": "main.bundle.js", "global_name": "LONGFORMPlugin",
            "contributes": {"channel": {"syndication": {"forms": ["long"]}}}
        });
        fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
        fs::write(
            plugin.join("main.bundle.js"),
            "window.LONGFORMPlugin = { publish_copy: async function (job) { return { success: true, copy: { id: 'a1', url: job.form + ' ' + job.post.url } }; } };",
        )
        .unwrap();
        fs::write(root.join(".moss/config.toml"), "[channels.longform]\n").unwrap();
        due_posts(root, &["essay"]);
    }

    /// Each named post, due on `longform`, as `posts/<name>.md` with note id `<name>0001`.
    fn due_posts(root: &Path, names: &[&str]) {
        fs::create_dir_all(root.join("posts")).unwrap();
        let mp = moss_build::moss_paths::MossPaths::new(root);
        let mut articles = serde_json::Map::new();
        for name in names {
            let (source, url, uid) = (format!("posts/{name}.md"), format!("posts/{name}/"), format!("{name}0001"));
            fs::write(root.join(&source), "---\ntitle: An essay\n---\nA long first paragraph.\n").unwrap();
            Records::in_vault(&mp).save(&CopyRecord::due(&uid, "longform", &source, &url)).unwrap();
            let post = serde_json::json!({
                "source_path": source, "title": "An essay", "content": "A long first paragraph.\n",
                "url_path": url, "date": null, "uid": uid, "syndicate": ["longform"]
            });
            articles.insert(url, post);
        }
        fs::create_dir_all(mp.article_map().parent().unwrap()).unwrap();
        fs::write(mp.article_map(), serde_json::json!({ "articles": articles }).to_string()).unwrap();
    }

    /// A send that finds the folder busy sends nothing and loads no channel.
    #[tokio::test]
    async fn a_send_while_another_runs_in_its_folder_leaves_the_copies_due() {
        let dir = tempfile::tempdir().unwrap();
        due_long_copy(dir.path());
        let folder = dir.path().to_str().unwrap();
        let running = folder_turn(folder);
        let _held = running.lock().await;

        let lines = Recorded::default();
        let answer = send_due(folder, "https://example.org", false, &essay(), &|_| {}, &|l| lines.add(l), false, None, || panic!("no channel may load")).await.unwrap();
        assert_eq!(answer, SendAnswer::Busy);
        assert_eq!(lines.untimed(), ["syndication.send start channel=all check_pages=false", "syndication.send end outcome=busy copies=0"]);
    }

    /// The stream records a test reads, without their timings.
    #[derive(Default)]
    struct Recorded(Mutex<Vec<String>>);

    impl Recorded {
        fn add(&self, line: perf::Line) {
            self.0.lock().unwrap().push(line.as_str().to_string());
        }

        fn untimed(&self) -> Vec<String> {
            self.0.lock().unwrap().iter().map(|l| l.split(" ms=").next().unwrap().to_string()).collect()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn publish_waits_out_a_stopped_send_and_no_other() {
        let turn = Arc::new(tokio::sync::Mutex::new(()));
        let held = turn.clone().lock_owned().await;
        let start = tokio::time::Instant::now();
        assert!(turn_for(&turn, false).await.is_none());
        assert!(turn_for(&turn, true).await.is_none());
        assert_eq!(start.elapsed(), STOPPED_SEND_WAIT);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            drop(held);
        });
        assert!(turn_for(&turn, true).await.is_some());
    }

    /// A publish of a post the engine has no page for sends nothing, rather
    /// than every copy due in the folder.
    #[tokio::test]
    async fn a_post_without_a_page_sends_nothing_and_loads_no_channel() {
        let dir = tempfile::tempdir().unwrap();
        due_long_copy(dir.path());
        let request = SendRequest { only_source: "posts/other.md".into(), ..Default::default() };

        let answer = send_due(dir.path().to_str().unwrap(), "https://example.org", false, &request, &|_| {}, &|_| {}, false, None, || panic!("no channel may load")).await.unwrap();
        assert_eq!(answer, SendAnswer::Sent { copies: vec![] });
    }

    fn copies(answer: SendAnswer) -> Vec<Sent> {
        match answer {
            SendAnswer::Sent { copies } => copies,
            SendAnswer::Busy => panic!("busy"),
        }
    }

    /// A long article due on a channel that takes long posts reaches that
    /// channel's `publish_copy`, linked to the address the publish reported.
    #[tokio::test]
    async fn a_due_long_copy_reaches_its_channels_publish_copy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let folder = root.to_str().unwrap();
        due_long_copy(root);

        let cache = moss_build::plugins::manager::ManagerCache::headless(moss_build::build::ports::reporter::discard_owned());
        let told = Mutex::new(Vec::new());
        let emit = |s: &Sent| told.lock().unwrap().push(s.outcome.clone());
        let lines = Recorded::default();
        let sent = copies(send_due(folder, "https://example.org", false, &essay(), &emit, &|l| lines.add(l), false, None, || cache.get_or_create(folder)).await.unwrap());

        assert_eq!(sent.len(), 1, "{sent:?}");
        let posted = Outcome::Posted { url: "long https://example.org/posts/essay/".into() };
        assert_eq!(sent[0].outcome, posted);
        assert_eq!(*told.lock().unwrap(), vec![Outcome::Sending, posted], "told as it starts and as it ends");
        assert_eq!(
            lines.untimed(),
            [
                "syndication.send start channel=all check_pages=false",
                "syndication.copy channel=other outcome=sending",
                "syndication.copy channel=other outcome=posted",
                "syndication.send end outcome=sent copies=1",
            ],
            "a sideloaded channel streams as other, and the copy's address not at all"
        );
    }

    /// Another post's due copy waits for its own publish.
    #[tokio::test]
    async fn a_publish_sends_only_the_post_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let folder = root.to_str().unwrap();
        due_long_copy(root);
        due_posts(root, &["essay", "older"]);

        let cache = moss_build::plugins::manager::ManagerCache::headless(moss_build::build::ports::reporter::discard_owned());
        let sent = copies(send_due(folder, "https://example.org", false, &essay(), &|_| {}, &|_| {}, false, None, || cache.get_or_create(folder)).await.unwrap());

        assert_eq!(sent.iter().map(|s| s.source_path.as_str()).collect::<Vec<_>>(), ["posts/essay.md"]);
    }

    /// The toolbar, the divider and moss's own closes end the opener's copy;
    /// the opener closing its own page keeps it.
    #[test]
    fn only_the_openers_own_change_keeps_its_copy() {
        assert_eq!(ends_copy(Some("substack"), None), Some("substack"), "the person or moss closed it");
        assert_eq!(ends_copy(Some("substack"), Some("linkedin")), Some("substack"), "another plugin opened over it");
        assert_eq!(ends_copy(Some("substack"), Some("substack")), None, "the opener changed its own page");
        assert_eq!(ends_copy(None, None), None, "no plugin opened the panel");
    }
}
