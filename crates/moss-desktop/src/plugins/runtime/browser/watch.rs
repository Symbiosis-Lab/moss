//! The watch over the panel's page: from a channel's page opening until the
//! panel changes hands, the page's requests go to the app's log as shapes
//! ([`super::write`]). `watch_page.js` sees them in the page's world from
//! document start, the `watch` steps of the fill script decide when they may be
//! taken, and this asks for them. Of a filled page it also follows the address,
//! for the draft's id, and hands the manager the answers a channel declares for
//! a press on Publish, which may end the copy. Nothing acts on a shape line.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use moss_build::syndication::signals::{Seen, Signals};

use super::fill::{run, EditorFill};
use super::write::{self, draft_id, Caps, Tally, Write};
use super::{on_plugin_domain, PANEL};
use crate::plugins::PluginManager;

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

    /// The committed page's address and the document that was filled, while `token`'s watch may go on.
    fn watched(&self, token: Token) -> Option<(String, Option<f64>)> {
        (self.watch == token.0).then(|| (self.identity.address().unwrap_or_default().to_owned(), self.filled))
    }
}

fn watched(token: Token) -> Option<(String, Option<f64>)> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).watched(token)
}

/// `answer` ended the last fill, leaving the editor with the person: its document is read for a press.
pub(super) fn filled(fill: &EditorFill, answer: &Value) {
    if handed_over(fill, answer) {
        PANEL.lock().unwrap_or_else(|e| e.into_inner()).filled = answer["page"].as_f64();
    }
}

/// The fill put something in, or refused: the person may publish what is there either way.
fn handed_over(fill: &EditorFill, answer: &Value) -> bool {
    let missing = |what: &str| answer["missing"].as_array().is_some_and(|m| m.iter().any(|v| v == what));
    let placed = answer["placed"].as_u64().is_some_and(|n| n > 0) || (fill.title.is_some() && !missing("title"));
    !fill.more && (answer["result"] == "filled" && placed || answer["result"] == "refused")
}

/// `plugin` opened a page in the panel: watch it, if it is a channel.
pub(super) fn opened(app: &tauri::AppHandle, plugin: &str) {
    let Some(info) = super::load::channels(app).remove(plugin) else { return };
    let token = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        if record.opener().as_deref() != Some(plugin) { return }
        record.watch_token()
    };
    let watch = Watch { app: app.clone(), token, plugin: plugin.to_owned(), domains: info.domains, signals: info.spec.signals };
    tauri::async_runtime::spawn(async move { watch.run().await });
}

struct Watch {
    app: tauri::AppHandle,
    token: Token,
    plugin: String,
    domains: Vec<String>,
    /// The channel's signals in force.
    signals: Option<Signals>,
}

impl Watch {
    fn log(&self, line: std::fmt::Arguments<'_>) {
        log::info!(target: "copy", "{} {line}", moss_build::plugins::registry::listed_name(&self.plugin));
    }

    async fn run(self) {
        let (mut caps, mut tally) = (Caps::default(), Tally::default());
        let (mut ended_filled, mut has_id) = (false, false);
        while let Some((address, filled)) = watched(self.token) {
            ended_filled |= filled.is_some();
            if on_plugin_domain(&address, &self.domains) {
                if let Some(job) = self.begin_document().await {
                    caps.new_document();
                    ended_filled |= self.take(&job, &mut caps, &mut tally, &mut has_id).await;
                    let _ = run(&self.app, json!({ "step": "watch-stop", "channel": job["channel"] }), MARGIN_MS).await;
                }
            }
            tokio::time::sleep(PAUSE).await;
        }
        if let Some(why) = tally.why(self.signals.is_some(), has_id).filter(|_| ended_filled) {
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

    /// Log what the document's page does until it goes, asks to sign in, the
    /// author's press ends the copy, or the watch ends. Whether the page was filled.
    async fn take(&self, job: &Value, caps: &mut Caps, tally: &mut Tally, has_id: &mut bool) -> bool {
        let (mut missed, mut was_filled, mut press) = (0, false, Press::default());
        let mut job = job.clone();
        job["step"] = "watch".into();
        job["ms"] = TAKE_MS.into();
        while let Ok(answer) = run(&self.app, job.clone(), TAKE_MS + MARGIN_MS).await {
            let Some((_, filled)) = watched(self.token) else { break };
            was_filled |= filled.is_some();
            for write in lines(&answer, &self.domains, caps, tally, Instant::now()) {
                self.log(format_args!("{} {write}", if write.is_read() { "read" } else { "write" }));
            }
            let url = filled_at(&answer, filled);
            *has_id |= url.and_then(draft_id).is_some();
            let seen = seen_in(&answer, filled);
            press.add(&seen);
            let pressed = (url.is_some() || !seen.is_empty())
                && crate::plugins::syndicate::open_manager(&self.app).is_some_and(|m| look(&m, &self.plugin, url, &seen));
            press.ended |= pressed;
            missed = answer["missed"].as_u64().unwrap_or(missed);
            if ends(&answer, pressed) {
                break;
            }
        }
        if missed > 0 {
            self.log(format_args!("write missed={missed}"));
        }
        if !press.paths.is_empty() {
            self.log(format_args!("{press}"));
        }
        was_filled
    }
}

/// Tell the channel's copy the draft's address, then whether a finished press
/// in the answer ended it.
fn look(manager: &PluginManager, plugin: &str, url: Option<&str>, seen: &[Seen]) -> bool {
    if let Some(url) = url {
        manager.draft_at(plugin, url)
    }
    manager.pressed(plugin, seen)
}

/// What a document's press answers showed, for one log line, so a real press can
/// be read back: each request as the write lines redact it and the last state
/// word, never an id, an address or text.
#[derive(Default)]
struct Press {
    paths: Vec<String>,
    state: Option<&'static str>,
    ended: bool,
}

impl Press {
    fn add(&mut self, seen: &[Seen]) {
        for line in seen {
            let request = format!("{} {}", fixed(&line.method, &["GET", "POST", "PUT", "PATCH", "DELETE"]), write::path(&line.path));
            if !self.paths.contains(&request) {
                self.paths.push(request);
            }
            self.state = line.state.as_deref().map(|w| fixed(w, &["published", "scheduled", "draft"])).or(self.state);
        }
    }
}

/// A word from the page, kept only when it is one of `words`.
fn fixed(text: &str, words: &[&'static str]) -> &'static str {
    words.iter().find(|w| w.eq_ignore_ascii_case(text)).unwrap_or(&"*")
}

impl std::fmt::Display for Press {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "press paths={} state={} ended={}", self.paths.join(","), self.state.unwrap_or("none"), self.ended)
    }
}

/// Whether the document is done with: it went, it asks to sign in, or the
/// author's press ended the copy.
fn ends(answer: &Value, pressed: bool) -> bool {
    pressed || answer["gone"] == true || answer["signIn"] == true
}

/// Whether the answer is of the document that was filled, once it was.
fn of_filled(answer: &Value, filled: Option<f64>) -> bool {
    filled.is_some() && answer["page"].as_f64() == filled
}

/// The answer's address, which names the draft in the document that was filled and no other.
fn filled_at(answer: &Value, filled: Option<f64>) -> Option<&str> {
    answer["url"].as_str().filter(|_| of_filled(answer, filled))
}

/// The declared answers the page got in the document that was filled, once it
/// was: none before the fill ended, none of another document.
fn seen_in(answer: &Value, filled: Option<f64>) -> Vec<Seen> {
    let lines = answer["seen"].as_array().filter(|_| of_filled(answer, filled)).map(Vec::as_slice).unwrap_or_default();
    lines.iter().filter_map(|l| serde_json::from_str(l.as_str()?).ok()).collect()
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
