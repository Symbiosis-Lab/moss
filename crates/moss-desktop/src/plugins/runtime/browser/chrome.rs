//! Shell identity comes from native navigation, never page-origin event payloads.
use tauri::Manager;

pub(super) struct Identity {
    pub instance: u64,
    revision: u64,
    active: bool,
    pub(super) requested: bool,
    committed: Option<String>,
    /// Written only by `PanelRecord::hand_to`, so no change of opener skips ending its copy.
    plugin: Option<String>,
}

impl Identity {
    pub const fn new() -> Self {
        Self { instance: 0, revision: 0, active: false, requested: false, committed: None, plugin: None }
    }

    /// The page now in the panel: a new panel changes the instance, a page
    /// opened in place the revision.
    pub fn page(&self) -> (u64, u64) {
        (self.instance, self.revision)
    }

    pub fn reset(&mut self, active: bool) {
        self.active = active;
        self.requested = false;
        self.revision += 1;
        self.committed = None;
        self.plugin = None;
    }

    /// Requests include subframes and provisional loads that may fail, so they
    /// change nothing shown; only a stale instance's request is refused.
    pub fn accepts_navigation(&self, instance: u64) -> bool {
        self.active && instance != 0 && instance == self.instance
    }

    // A native commit is authoritative, including server redirects that have
    // no separate navigation-action callback. Never compare it to the request URL.
    pub fn commit(&mut self, instance: u64, url: &str) -> bool {
        if !self.active || instance == 0 || instance != self.instance {
            return false;
        }
        self.revision += 1;
        self.committed = Some(url.into());
        true
    }

    pub fn address(&self) -> Option<&str> {
        self.committed.as_deref()
    }

    /// A page was opened and its document has not taken over yet: scripts sent now
    /// land in the page that was in the panel before.
    pub fn awaits_commit(&self) -> bool {
        self.active && self.committed.is_none()
    }

    pub fn has_commit(&self) -> bool {
        self.committed.is_some()
    }

    fn read_token(&self) -> Option<(u64, u64)> {
        (self.active && self.instance != 0 && self.committed.as_deref().and_then(address).is_some())
            .then_some((self.instance, self.revision))
    }

    fn refresh_same_document(&mut self, token: (u64, u64), native_url: Option<&str>) -> bool {
        if self.read_token() != Some(token) { return false; }
        let Some(next) = native_url.and_then(|value| url::Url::parse(value).ok()) else { return false; };
        let Some(current) = self.committed.as_deref().and_then(|value| url::Url::parse(value).ok()) else { return false; };
        // Polling cannot authorize a new origin. Only the native commit callback
        // can do that; no page-provided URL participates in this comparison.
        // A blob URL can share an HTTP origin but requires a document commit.
        if current.scheme() != next.scheme() || current.origin() != next.origin() || current == next { return false; }
        self.revision += 1;
        self.committed = Some(next.into());
        true
    }

    /// Whether `url` is the committed document. Fragments are left out: a page
    /// that routes by hash while loading reports its load under another one.
    pub fn is_current(&self, instance: u64, url: &str) -> bool {
        fn document(url: &str) -> &str { url.split('#').next().unwrap_or(url) }
        instance != 0 && self.instance == instance && self.committed.as_deref().map(document) == Some(document(url))
    }
}

#[derive(Clone, serde::Serialize, specta::Type)]
pub struct PanelAddress {
    host: String,
    secure: bool,
    display: String,
}

fn address(value: &str) -> Option<PanelAddress> {
    let mut url = url::Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") { return None; }
    let host = url.host_str()?.to_owned();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
    let host = match url.port() { Some(port) => format!("{host}:{port}"), None => host };
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(PanelAddress { host, secure: url.scheme() == "https", display: url.to_string() })
}

#[derive(Clone, serde::Serialize, specta::Type)]
pub struct PanelChrome {
    revision: u64,
    address: Option<PanelAddress>,
    name: String,
    plugin_icon: Option<String>,
    favicon: Option<String>,
}

fn snapshot(app: &tauri::AppHandle) -> PanelChrome {
    let record = super::PANEL.lock().unwrap_or_else(|e| e.into_inner());
    let plugin = record.identity.plugin.as_deref().or(match record.login {
        Some(moss_build::types::events::LoginKind::Matters) => Some("matters"),
        Some(moss_build::types::events::LoginKind::Ghost) => Some("ghost"),
        None => None,
    });
    let plugin = plugin.map(str::to_owned);
    let mut chrome = PanelChrome {
        revision: record.identity.revision,
        address: record.identity.committed.as_deref().and_then(address),
        name: record.title.clone().unwrap_or_default(),
        plugin_icon: None,
        favicon: None,
    };
    // Resolving an installed icon can read a cloud-backed file. Never hold the
    // navigation lock across it: native callbacks run on the UI thread.
    drop(record);
    let project = app.try_state::<crate::state::AppState>()
        .and_then(|state| state.require_project_path().ok().map(|p| p.to_string_lossy().into_owned()));
    if let Some(plugin) = plugin {
        chrome.name = crate::plugins::tauri_app_host::managers(app).plugin_human_name(&plugin)
            .unwrap_or(chrome.name);
        chrome.plugin_icon = crate::plugins::registry::resolve_channel_icon(project.as_deref(), &plugin);
    }
    chrome
}

// Only decorative image data crosses from the page. No URL, host, security or
// title from this evaluation is ever used as the panel's identity.
const FAVICON: &str = r#"(() => {
    const link = document.querySelector('link[rel~="icon"]');
    return link ? link.href : new URL('/favicon.ico', location.href).href;
})()"#;

/// The page names its icon. A secure page's icon must be secure, and another
/// origin's icon may not be written as a loopback, private or link-local
/// address or a `.local` name. Icons on a CDN stay allowed (Matters serves its
/// own from one), so a public name that resolves to a private address is not
/// caught; the page could request it itself anyway.
fn favicon(value: &str, page: &str) -> Option<String> {
    let value: String = serde_json::from_str(value).ok()?;
    if value.len() > 4096 { return None; }
    let url = url::Url::parse(&value).ok()?;
    let page = url::Url::parse(page).ok()?;
    let usable = matches!(url.scheme(), "https" | "http") && url.username().is_empty() && url.password().is_none()
        && (page.scheme() != "https" || url.scheme() == "https")
        && (url.origin() == page.origin() || !is_local_host(url.host()?));
    usable.then(|| url.to_string())
}

fn is_local_host(host: url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost") || name.ends_with(".local")
        }
        url::Host::Ipv4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified()
            || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64),
        url::Host::Ipv6(ip) => {
            let first = ip.segments()[0];
            ip.is_loopback() || ip.is_unspecified() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
                || ip.to_ipv4_mapped().is_some_and(|v4| is_local_host(url::Host::Ipv4(v4)))
        }
    }
}

async fn refresh_same_document(app: &tauri::AppHandle) {
    let token = super::PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.read_token();
    let Some(token) = token else { return; };
    let Some(panel) = app.get_webview(super::BROWSER_PANEL_LABEL) else { return; };
    let (send, receive) = tokio::sync::oneshot::channel();
    // Native access runs on the UI thread. Never hold PANEL across dispatch.
    if panel.with_webview(move |native| {
        let _ = send.send(crate::platform::idle_webview_url(&native));
    }).is_err() { return; }
    if let Ok(Ok(url)) = tokio::time::timeout(std::time::Duration::from_millis(500), receive).await {
        super::PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity
            .refresh_same_document(token, url.as_deref());
    }
}

#[tauri::command]
#[specta::specta]
pub async fn browser_panel_chrome(
    app: tauri::AppHandle, webview: tauri::Webview,
) -> Result<PanelChrome, String> {
    crate::system::window_controller::require_app_shell(webview.label(), "reading panel identity")?;
    refresh_same_document(&app).await;
    let mut chrome = snapshot(&app);
    if chrome.address.is_none() { return Ok(chrome); }
    let Some(panel) = app.get_webview(super::BROWSER_PANEL_LABEL) else { return Ok(chrome) };
    let (send, receive) = tokio::sync::oneshot::channel();
    let send = std::sync::Mutex::new(Some(send));
    panel.eval_with_callback(FAVICON, move |result| {
        if let Some(send) = send.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = send.send(result);
        }
    }).map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(std::time::Duration::from_millis(500), receive).await;
    let revision = super::PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.revision;
    if revision != chrome.revision { return Ok(snapshot(&app)); }
    if let (Ok(Ok(value)), Some(page)) = (result, chrome.address.as_ref()) {
        chrome.favicon = favicon(&value, &page.display);
    }
    Ok(chrome)
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;

/// The plugin a page change took the panel from, and the plugin (or `None`:
/// the person or moss) that changed it.
#[must_use]
#[derive(Debug)]
pub(super) struct Leaving {
    opener: Option<String>,
    by: Option<String>,
}
impl Leaving {
    /// The opener whose copy ends: it waits on a page that is gone, unless it
    /// changed its own page.
    pub(super) fn ends(&self) -> Option<&str> {
        crate::plugins::syndicate::ends_copy(self.opener.as_deref(), self.by.as_deref())
    }
    /// End the copy at once, for a change that closes no webview.
    pub(super) fn end(self, app: &tauri::AppHandle) {
        use crate::plugins::syndicate::{copy_page_closed, shut_copy};
        if let Some(plugin) = self.ends().filter(|p| shut_copy(app, p)) {
            copy_page_closed(app, plugin);
        }
    }
}

impl super::PanelRecord {
    /// Every change of the panel's page and opener goes through here: `change`
    /// runs on the record, then the panel belongs to `next`.
    pub(super) fn hand_to(&mut self, next: Option<String>, by: Option<&str>, change: impl FnOnce(&mut Self)) -> Leaving {
        let opener = self.identity.plugin.take();
        change(self);
        self.watch += 1;
        self.filled = None;
        self.identity.plugin = next;
        Leaving { opener, by: by.map(String::from) }
    }

    /// Open `url` over the page in the panel. A change of fragment alone keeps the
    /// document and commits nothing, so the page that is there stays committed.
    pub(super) fn open_in_place(&mut self, url: String, title: Option<String>, login: Option<super::LoginKind>) {
        let instance = self.identity.instance;
        let same_document = url.contains('#') && self.identity.is_current(instance, &url);
        self.open(Some(url.clone()), title, login);
        if same_document { self.identity.commit(instance, &url); }
    }

    /// Close `opener`'s page as its own change, unless another page is up by now.
    pub(super) fn close_of(&mut self, opener: &str) -> Option<Leaving> {
        (self.identity.plugin.as_deref() == Some(opener)).then(|| self.hand_to(None, Some(opener), Self::close))
    }

    /// The plugin that opened the panel now.
    pub(super) fn opener(&self) -> Option<String> {
        self.identity.plugin.clone()
    }

    /// The opener of `instance` while it is still the open panel.
    pub(super) fn opener_at(&self, instance: u64) -> Option<Option<String>> {
        (instance != 0 && self.identity.instance == instance).then(|| self.identity.plugin.clone())
    }
}
