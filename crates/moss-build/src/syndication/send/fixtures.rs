//! A send in flight over a channel panel desk, for tests that read what the
//! author's press does to a draft moss filled: this crate's own, and the
//! desktop's, which reach it through the `test-fixtures` feature.

use super::*;
use crate::syndication::signals::Seen;

pub(super) const UID: &str = "aaaa0001";

/// One post naming `channels` in that order, each with a due copy.
pub(super) fn site(root: &Path, channels: &[&str]) -> ArticleMap {
    std::fs::write(root.join("a.md"), "---\ntitle: A\n---\nBody.\n").unwrap(); // allow:raw_write test fixture site
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
    for channel in channels {
        records.save(&CopyRecord::due(UID, channel, "a.md", "a/")).unwrap();
    }
    let post = crate::syndication::record::PublishedPost::fixture(serde_json::json!({
        "source_path": "a.md", "title": "A", "content": "Body.\n", "url_path": "a/", "date": null, "uid": UID, "syndicate": channels
    }));
    let mut articles = ArticleMap::default();
    post.put_in(root, &mut articles);
    articles
}

/// A desk with the app's panel turn, logging each page shown and each close
/// that reaches it. Its `return_to_editor` waits for a page to show, so a copy
/// can ask for the panel only once another holds it. Every folder at one desk
/// shares its hook state, as the app's folders do.
#[derive(Default)]
pub(super) struct PanelDesk {
    turn: crate::engine::app_host::PanelTurn,
    pub(super) log: std::sync::Mutex<Vec<String>>,
    shown: tokio::sync::Notify,
    pub(super) hooks: crate::plugins::hook_state::PluginHookState,
}

#[async_trait::async_trait]
impl crate::engine::app_host::AppHost for PanelDesk {
    async fn get_plugin_cookies(&self, _: &str, _: &str) -> Result<String, String> { unreachable!() }
    async fn set_plugin_cookies(&self, _: &str, _: &str, _: serde_json::Value) -> Result<(), String> { unreachable!() }
    async fn clear_plugin_cookies(&self, _: &str, _: &str) -> Result<(), String> { unreachable!() }
    async fn open_action_panel(&self, _: Option<String>, _: Option<String>, _: crate::engine::app_host::PanelReveal, _: Option<String>) -> Result<(), String> { unreachable!() }
    async fn set_action_panel_html(&self, _: String, _: Option<String>, plugin: Option<String>) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("page {}", plugin.unwrap_or_default()));
        self.shown.notify_one();
        Ok(())
    }
    async fn close_action_panel(&self, plugin: Option<String>) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("close {}", plugin.unwrap_or_default()));
        Ok(())
    }
    async fn open_system_browser(&self, _: String) -> Result<(), String> { unreachable!() }
    async fn return_to_editor(&self) -> Result<(), String> {
        self.shown.notified().await;
        Ok(())
    }
    /// Answers with the fill's own `answer`, or fails as its `fails` says; `loaded` is what
    /// the editor page got as it loaded: keys only these tests send.
    async fn fill_browser_panel(&self, plugin: &str, folder: &str, fill: serde_json::Value) -> Result<serde_json::Value, crate::engine::app_host::FillError> {
        self.log.lock().unwrap().push(format!("fill {plugin}"));
        // The editor's answers said the draft is gone, as `Standing::Gone` reads them.
        if fill["loaded"] == "gone" {
            let me = crate::engine::app_host::Holder { folder: folder.to_string(), plugin: plugin.to_string() };
            self.hooks.copies.waiting_draft(&me).expect("a draft waits here");
            return Err(crate::engine::app_host::FillError::Found(crate::syndication::signals::Standing::Gone));
        }
        if !fill["loaded"].is_null() {
            let seen: Vec<crate::syndication::signals::Seen> = serde_json::from_value(fill["loaded"].clone()).unwrap();
            let me = crate::engine::app_host::Holder { folder: folder.to_string(), plugin: plugin.to_string() };
            match self.hooks.copies.waiting_draft(&me).map(|d| d.standing(&seen)) {
                None | Some(crate::syndication::signals::Standing::Draft) => {}
                Some(found) => return Err(crate::engine::app_host::FillError::Found(found)),
            }
            self.log.lock().unwrap().push(format!("filled {plugin}"));
        }
        match fill["fails"].as_str() {
            Some("not-run") => Err(crate::engine::app_host::FillError::NotRun("no fill here".into())),
            Some(_) => Err(crate::engine::app_host::FillError::CutOff("the panel closed".into())),
            None => Ok(fill["answer"].clone()),
        }
    }
    async fn prompt_credential(&self, _: &str, _: &str, _: &str, _: Option<String>) -> Result<Option<String>, String> { unreachable!() }
    fn listen(&self, _: String, _: Box<dyn Fn(&str) + Send + Sync + 'static>) -> crate::engine::app_host::ListenerId { 0 }
    fn unlisten(&self, _: crate::engine::app_host::ListenerId) {}
    fn emit_plugin_event(&self, _: &str, _: Option<String>) {}
    fn panel_turn(&self) -> &crate::engine::app_host::PanelTurn {
        &self.turn
    }
}

pub(super) fn manager_at(root: &Path, desk: &std::sync::Arc<PanelDesk>) -> std::sync::Arc<PluginManager> {
    let desk = desk.clone();
    crate::plugins::manager::ManagerCache::new(move || {
        let mut host = crate::plugins::adapter_host::AdapterHost::headless(crate::build::ports::reporter::discard_owned());
        host.app = Some(desk.clone());
        host.state.hooks = desk.hooks.clone();
        host
    }).get_or_create(&root.to_string_lossy()).unwrap()
}

/// LinkedIn's own signals and recordings, as its plugin ships them.
const LINKEDIN: &str = include_str!("../../../tests/fixtures/plugins/linkedin-signals.json");

/// A LinkedIn article's send, stopped where the draft is filled and moss waits
/// for the author to press Publish.
pub struct LinkedinSend {
    _dir: tempfile::TempDir,
    pub manager: std::sync::Arc<PluginManager>,
    /// The channel the draft is on.
    pub channel: &'static str,
    /// The editor's address, as the page reports it.
    pub draft: &'static str,
    /// The page's answers that show the press ending in a published article.
    pub publish: Vec<Seen>,
    /// Where the article is once published.
    pub live: &'static str,
    root: std::path::PathBuf,
    send: tokio::task::JoinHandle<Vec<Sent>>,
}

impl LinkedinSend {
    /// Start the send and wait until the draft is filled.
    pub async fn start() -> Self {
        Self::begin("{ result: 'filled', url: '{draft}' }", "await new Promise(() => {});").await
    }

    /// Start the send and wait until the fill is refused, as moss refuses one
    /// into a draft that holds other text, and the plugin answers the refusal.
    pub async fn refused() -> Self {
        Self::begin("{ result: 'refused', why: 'not-cleared', placed: 0, missing: [], url: '{draft}' }",
            "return { success: false, message: 'the draft could not be filled again' };").await
    }

    /// `answer`: the fill's, `{draft}` standing for the editor's address; `then`: the plugin's last step.
    async fn begin(answer: &str, then: &str) -> Self {
        let fixture: serde_json::Value = serde_json::from_str(LINKEDIN).unwrap();
        let draft = "https://www.linkedin.com/article/edit/7000000000000000001/";
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let answer = answer.replace("{draft}", draft);
        let fills = format!("async function () {{ const invoke = globalThis.__TAURI__.core.invoke; \
            await invoke('set_action_panel_html', {{ html: '<p>social</p>' }}); \
            await invoke('fill_browser_panel', {{ fill: {{ title: 'A', parts: [], answer: {answer} }} }}); \
            {then} }}");
        super::super::test_channel(&root, "social", &format!("{{ publish_copy: {fills}, update_copy: {fills} }}"));
        let plugin = root.join(".moss/plugins/social");
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(plugin.join("manifest.json")).unwrap()).unwrap();
        manifest["domains"] = serde_json::json!(["linkedin.com", "www.linkedin.com"]);
        let syndication = &mut manifest["contributes"]["channel"]["syndication"];
        syndication["editor"] = serde_json::json!(["short", "teaser"]);
        syndication["host_setting"] = "host".into();
        syndication["signals"] = fixture["signals"].clone();
        std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap(); // allow:raw_write test fixture site
        std::fs::write(plugin.join("config.json"), r#"{"host": "www.linkedin.com"}"#).unwrap(); // allow:raw_write test fixture site
        std::fs::write(plugin.join("recordings.json"), fixture["recordings"].to_string()).unwrap(); // allow:raw_write test fixture site
        let articles = site(&root, &["social"]);
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(&root));
        let mut record = records.get(UID, "social").unwrap();
        record.state = State::HandedOff;
        record.update_due = true;
        (record.form, record.hash) = (Some(crate::syndication::channel::Form::Short), Some("the post before its last edit".into()));
        record.handoff = Some(super::super::record::Handoff { id: Some("77".into()), open_url: Some(draft.into()), ..Default::default() });
        records.save(&record).unwrap();

        let desk: std::sync::Arc<PanelDesk> = Default::default();
        let manager = manager_at(&root, &desk);
        let (sending, at) = (manager.clone(), root.clone());
        let send = tokio::spawn(async move {
            let emit = |_: &Sent| {};
            let opts = SendOptions { only_source: Some("a.md"), ..SendOptions::test("https://example.org", &emit) };
            send_due(&at, &sending, &articles, &opts).await
        });
        let filled = async { while !desk.log.lock().unwrap().iter().any(|l| l == "fill social") { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } };
        tokio::time::timeout(std::time::Duration::from_secs(10), filled).await.expect("the draft is filled");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let publish = fixture["recordings"]["publish"].as_array().unwrap().iter().map(|a| serde_json::from_value(a.clone()).unwrap()).collect();
        Self { _dir: dir, manager, channel: "social", draft, publish, live: "https://www.linkedin.com/pulse/an-article-abcde/", root, send }
    }

    /// Wait for the send to end, then the copy's record and its article's source.
    pub async fn finish(self) -> (CopyRecord, String) {
        tokio::time::timeout(std::time::Duration::from_secs(20), self.send).await.expect("the send ends").unwrap();
        let record = Records::in_vault(&crate::moss_paths::MossPaths::new(&self.root)).get(UID, self.channel).unwrap();
        (record, std::fs::read_to_string(self.root.join("a.md")).unwrap())
    }
}
