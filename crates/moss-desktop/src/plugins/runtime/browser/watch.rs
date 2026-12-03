//! The log of a filled draft's page: from the fill's end until the panel
//! changes hands, the page's write requests go to the app's log as shapes
//! ([`super::write`]). `watch_page.js` sees them in the page's world, the
//! `watch` steps of the fill script decide when they may be taken, and this
//! asks for them. Nothing acts on a line: the page can fake one.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::Manager;

use crate::plugins::cookie_store::cookie_on_domain;

use super::fill::{step, EditorFill};
use super::write::{draft_id, Caps, Write, STATE_KEYS, STATE_VALUES};
use super::{on_plugin_domain, BROWSER_PANEL_LABEL, PANEL};

const PAGE_SCRIPT: &str = include_str!("watch_page.js");
const LOAD_MS: u64 = 20_000;
const TAKE_MS: u64 = 4_000;
const MARGIN_MS: u64 = 5_000;
/// How long after the draft's address is left its page still counts.
const DRAFT: Duration = Duration::from_secs(10);
/// Filled like the others, but moss reads nothing of what its page then does.
const NOT_WATCHED: &str = "linkedin.com";
/// Between looks at a page that may not be watched.
const PAUSE: Duration = Duration::from_secs(2);

/// Which watch a page belongs to: a new fill, page or opener ends the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token(u64);

impl super::PanelRecord {
    /// End the watch that runs, and take the next one's token.
    fn begin_watch(&mut self) -> Token {
        self.watch += 1;
        Token(self.watch)
    }

    /// The committed page's address, while `token`'s watch may go on.
    fn watched(&self, token: Token) -> Option<String> {
        (self.watch == token.0).then(|| self.identity.address().unwrap_or_default().to_owned())
    }
}

fn watched(token: Token) -> Option<String> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).watched(token)
}

/// What a fill that begins now may later be watched as. A fill that puts
/// nothing in asks only for the address, and leaves a running watch be.
pub(super) fn before(fill: &EditorFill) -> Option<Token> {
    fill.puts_in().then(|| PANEL.lock().unwrap_or_else(|e| e.into_inner()).begin_watch())
}

fn may_watch(domains: &[String]) -> bool {
    !domains.iter().any(|d| cookie_on_domain(Some(d), NOT_WATCHED))
}

/// The draft to watch once `answer` ended `fill`: one it put something into,
/// with no fill to follow, at an address that names it.
fn draft_after(fill: &EditorFill, answer: &Value) -> Option<String> {
    let missing = |what: &str| answer["missing"].as_array().is_some_and(|m| m.iter().any(|v| v == what));
    let placed = answer["placed"].as_u64().is_some_and(|n| n > 0) || (fill.title.is_some() && !missing("title"));
    if fill.more || answer["result"] != "filled" || !placed {
        return None;
    }
    draft_id(answer["url"].as_str()?).map(str::to_owned)
}

pub(super) fn after(app: &tauri::AppHandle, token: Option<Token>, plugin: &str, domains: Vec<String>, fill: &EditorFill, answer: &Value) {
    let (Some(token), Some(id)) = (token, draft_after(fill, answer)) else { return };
    if !may_watch(&domains) {
        return;
    }
    let (app, channel) = (app.clone(), moss_build::plugins::registry::listed_name(plugin).to_owned());
    tauri::async_runtime::spawn(async move { watch(&app, token, &channel, &domains, &id).await });
}

async fn watch(app: &tauri::AppHandle, token: Token, channel: &str, domains: &[String], id: &str) {
    let (mut caps, mut last_seen) = (Caps::default(), Instant::now());
    loop {
        let Some(address) = watched(token) else { return };
        if on_plugin_domain(&address, domains) {
            let grace = DRAFT.saturating_sub(last_seen.elapsed());
            if let Some(job) = begin_document(app, token, domains, id, grace).await {
                caps.new_document();
                take(app, token, channel, domains, &job, &mut caps, &mut last_seen).await;
                let _ = step(app, json!({ "step": "watch-stop", "channel": job["channel"] }), MARGIN_MS).await;
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
}

/// Listen in the page that is loaded, then put the page's script into it. The
/// channel is new each time, so the script does nothing in any other document.
async fn begin_document(app: &tauri::AppHandle, token: Token, domains: &[String], id: &str, grace: Duration) -> Option<Value> {
    let job = json!({
        "step": "watch-start", "panel": super::load::reader(), "channel": format!("moss-{}", uuid::Uuid::new_v4().simple()), "domains": domains, "id": id,
        "keys": STATE_KEYS, "values": STATE_VALUES, "grace": grace.as_millis() as u64, "ms": LOAD_MS,
    });
    let open = step(app, job.clone(), LOAD_MS + MARGIN_MS).await.is_ok_and(|a| a["open"] == true);
    if !open || watched(token).is_none_or(|address| !on_plugin_domain(&address, domains)) {
        return None;
    }
    let webview = app.get_webview(BROWSER_PANEL_LABEL)?;
    webview.eval(page_script(&job)).ok()?;
    Some(job)
}

pub(super) fn page_script(job: &Value) -> String {
    format!("{}({job})", PAGE_SCRIPT.trim_end())
}

/// Log what the document's page sends until it goes, asks to sign in, or the watch ends.
async fn take(app: &tauri::AppHandle, token: Token, channel: &str, domains: &[String], job: &Value, caps: &mut Caps, last_seen: &mut Instant) {
    let mut missed = 0;
    let mut job = job.clone();
    job["step"] = "watch".into();
    job["ms"] = TAKE_MS.into();
    while let Ok(answer) = step(app, job.clone(), TAKE_MS + MARGIN_MS).await {
        if watched(token).is_none() {
            break;
        }
        for write in lines(&answer, domains, caps, Instant::now()) {
            log::info!(target: "copy", "{channel} write {write}");
        }
        missed = answer["missed"].as_u64().unwrap_or(missed);
        let ago = Duration::from_millis(answer["seen"].as_u64().unwrap_or(u64::MAX));
        *last_seen = Instant::now().checked_sub(ago).unwrap_or(*last_seen);
        if answer["gone"] == true || answer["signIn"] == true {
            break;
        }
    }
    if missed > 0 {
        log::info!(target: "copy", "{channel} write missed={missed}");
    }
}

fn lines(answer: &Value, domains: &[String], caps: &mut Caps, now: Instant) -> Vec<Write> {
    let reports = answer["writes"].as_array().map(Vec::as_slice).unwrap_or_default();
    reports.iter().filter_map(|r| Write::parse(r.as_str()?, domains)).filter(|w| caps.admits(w, now)).collect()
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
