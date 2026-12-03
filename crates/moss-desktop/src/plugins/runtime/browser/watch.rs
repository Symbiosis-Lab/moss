//! The watch over the panel's page: from a channel's page opening until the
//! panel changes hands, the page's requests go to the app's log as shapes
//! ([`super::write`]). `watch_page.js` sees them in the page's world from
//! document start, the `watch` steps of the fill script decide when they may be
//! taken, and this asks for them. Of a filled page it also follows the address,
//! for the draft's id. Nothing acts on a line: the page can fake one.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::fill::{run, EditorFill};
use super::write::{draft_id, Caps, Tally, Write};
use super::{on_plugin_domain, PANEL};

const PAGE_SCRIPT: &str = include_str!("watch_page.js");
const LOAD_MS: u64 = 20_000;
/// How long a loaded document has to show that it asks for a password.
const SETTLE_MS: u64 = 1_500;
const TAKE_MS: u64 = 4_000;
const MARGIN_MS: u64 = 5_000;
/// Between looks at a page that may not be watched.
const PAUSE: Duration = Duration::from_secs(1);

/// Which watch a page belongs to: a new page or opener ends the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token(u64);

impl super::PanelRecord {
    fn watch_token(&self) -> Token {
        Token(self.watch)
    }

    /// The committed page's address and whether it was filled, while `token`'s watch may go on.
    fn watched(&self, token: Token) -> Option<(String, bool)> {
        (self.watch == token.0).then(|| (self.identity.address().unwrap_or_default().to_owned(), self.filled))
    }
}

fn watched(token: Token) -> Option<(String, bool)> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).watched(token)
}

/// `answer` ended a fill that put something in, with no fill to follow.
pub(super) fn filled(fill: &EditorFill, answer: &Value) {
    if put_in(fill, answer) {
        PANEL.lock().unwrap_or_else(|e| e.into_inner()).filled = true;
    }
}

fn put_in(fill: &EditorFill, answer: &Value) -> bool {
    let missing = |what: &str| answer["missing"].as_array().is_some_and(|m| m.iter().any(|v| v == what));
    let placed = answer["placed"].as_u64().is_some_and(|n| n > 0) || (fill.title.is_some() && !missing("title"));
    !fill.more && answer["result"] == "filled" && placed
}

/// `plugin` opened a page in the panel: watch it, if it is a channel.
pub(super) fn opened(app: &tauri::AppHandle, plugin: &str) {
    let Some(info) = super::load::channels(app).remove(plugin) else { return };
    let token = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        if record.opener().as_deref() != Some(plugin) { return }
        record.watch_token()
    };
    let watch = Watch { app: app.clone(), token, plugin: plugin.to_owned(), domains: info.domains, declared: info.spec.signals.is_some() };
    tauri::async_runtime::spawn(async move { watch.run().await });
}

struct Watch {
    app: tauri::AppHandle,
    token: Token,
    plugin: String,
    domains: Vec<String>,
    declared: bool,
}

impl Watch {
    fn log(&self, line: std::fmt::Arguments<'_>) {
        log::info!(target: "copy", "{} {line}", moss_build::plugins::registry::listed_name(&self.plugin));
    }

    async fn run(self) {
        let (mut caps, mut tally, mut draft) = (Caps::default(), Tally::default(), Draft::default());
        let mut ended_filled = false;
        while let Some((address, filled)) = watched(self.token) {
            ended_filled |= filled;
            if on_plugin_domain(&address, &self.domains) {
                if let Some(job) = self.begin_document().await {
                    caps.new_document();
                    draft.new_document(watched(self.token).is_some_and(|(_, filled)| filled));
                    ended_filled |= self.take(&job, &mut caps, &mut tally, &mut draft).await;
                    let _ = run(&self.app, json!({ "step": "watch-stop", "channel": job["channel"] }), MARGIN_MS).await;
                }
            }
            tokio::time::sleep(PAUSE).await;
        }
        if let Some(why) = tally.why(self.declared, draft.id).filter(|_| ended_filled) {
            self.log(format_args!("not-read why={why}"));
        }
    }

    /// Take the page's script over in the document that is loaded. The channel is
    /// new each time, so what one document says is never heard in another.
    async fn begin_document(&self) -> Option<Value> {
        let job = json!({
            "step": "watch-start", "panel": super::load::reader()?, "channel": format!("moss-{}", uuid::Uuid::new_v4().simple()),
            "domains": self.domains, "ms": LOAD_MS, "settle": SETTLE_MS,
        });
        let open = run(&self.app, job.clone(), LOAD_MS + SETTLE_MS + MARGIN_MS).await.is_ok_and(|a| a["open"] == true);
        open.then_some(job)
    }

    /// Log what the document's page does until it goes, asks to sign in, or the
    /// watch ends. Whether the page was filled.
    async fn take(&self, job: &Value, caps: &mut Caps, tally: &mut Tally, draft: &mut Draft) -> bool {
        let (mut missed, mut was_filled) = (0, false);
        let mut job = job.clone();
        job["step"] = "watch".into();
        job["ms"] = TAKE_MS.into();
        while let Ok(answer) = run(&self.app, job.clone(), TAKE_MS + MARGIN_MS).await {
            let Some((_, filled)) = watched(self.token) else { break };
            was_filled |= filled;
            for write in lines(&answer, &self.domains, caps, tally, Instant::now()) {
                self.log(format_args!("{} {write}", if write.is_read() { "read" } else { "write" }));
            }
            if let Some(url) = answer["url"].as_str().filter(|u| draft.follows(filled, u)) {
                if let Some(manager) = crate::plugins::syndicate::open_manager(&self.app) {
                    manager.draft_at(&self.plugin, url);
                }
            }
            missed = answer["missed"].as_u64().unwrap_or(missed);
            if answer["gone"] == true || answer["signIn"] == true {
                break;
            }
        }
        if missed > 0 {
            self.log(format_args!("write missed={missed}"));
        }
        was_filled
    }
}

/// Whose address may name the draft: the document the fill ended in, and no later one.
#[derive(Debug, Default)]
struct Draft {
    over: bool,
    /// Its address has had an id.
    id: bool,
}

impl Draft {
    fn new_document(&mut self, filled: bool) {
        self.over |= filled;
    }

    fn follows(&mut self, filled: bool, url: &str) -> bool {
        let follows = filled && !self.over;
        self.id |= follows && draft_id(url).is_some();
        follows
    }
}

pub(super) fn page_script(job: &Value) -> String {
    format!("{}({job})", PAGE_SCRIPT.trim_end())
}

fn lines(answer: &Value, domains: &[String], caps: &mut Caps, tally: &mut Tally, now: Instant) -> Vec<Write> {
    let reports = answer["writes"].as_array().map(Vec::as_slice).unwrap_or_default();
    reports.iter().filter_map(|r| Write::parse(r.as_str()?, domains)).inspect(|w| tally.count(w)).filter(|w| caps.admits(w, now)).collect()
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
