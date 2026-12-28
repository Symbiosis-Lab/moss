//! The watch over the panel's page: from a channel's page opening until the
//! panel changes hands, the page's requests go to the app's log as shapes
//! ([`super::write`]). `watch_page.js` sees them in the page's world from
//! document start, the `watch` steps of the fill script decide when they may be
//! taken, and this asks for them. Of a filled page it also follows the address,
//! for the draft's id, and hands the manager the answers a channel declares for
//! a press on Publish: the network's own reply naming the draft settles the copy,
//! any other answer only makes moss ask. Nothing acts on a shape line.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use moss_build::syndication::copy_run::Hinted;
use moss_build::syndication::signals::{Seen, Signals};

use super::fill::{run, EditorFill};
use super::write::{self, draft_id, Caps, Tally, Write};
use super::{on_plugin_domain, PANEL};

const PAGE_SCRIPT: &str = include_str!("watch_page.js");
const LOAD_MS: u64 = 20_000;
/// How long a loaded document has to show that it asks for a password.
const SETTLE_MS: u64 = 1_500;
const TAKE_MS: u64 = 4_000;
const MARGIN_MS: u64 = 5_000;
/// A page at its own draft's address with no fill begun in this long has none due.
#[cfg(not(test))]
const NO_FILL_MS: u64 = 5_000;
#[cfg(test)]
const NO_FILL_MS: u64 = 0;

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

/// The watch's document `page` is the editor of a draft the copy made without a fill, and is left to the person.
fn own_draft_opened(token: Token, page: Option<f64>) {
    let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
    if record.watch == token.0 && record.filled.is_none() {
        record.filled = page;
    }
}

/// The fill put something in, or refused: the person may publish what is there either way.
/// A fill that carried text, pictures or a title and answered `filled` counts whatever it says it
/// placed: an editor's second fill of a draft that holds the title already places none of it.
fn handed_over(fill: &EditorFill, answer: &Value) -> bool {
    let missing = |what: &str| answer["missing"].as_array().is_some_and(|m| m.iter().any(|v| v == what));
    let carried = !fill.parts.is_empty() || fill.cover.is_some() || (fill.title.is_some() && !missing("title"));
    !fill.more && (answer["result"] == "filled" && carried || answer["result"] == "refused")
}

/// `plugin` opened a page in the panel: watch it, if it is a channel.
pub(super) fn opened(app: &tauri::AppHandle, plugin: &str) {
    let Some(info) = super::load::channels(app).remove(plugin) else { return };
    let token = {
        let record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
        if record.opener().as_deref() != Some(plugin) { return }
        record.watch_token()
    };
    let watch = Watch { app: app.clone(), token, plugin: plugin.to_owned(), domains: info.domains, signals: info.spec.signals, said: Default::default() };
    tauri::async_runtime::spawn(async move { watch.run().await });
}

struct Watch {
    app: tauri::AppHandle,
    token: Token,
    plugin: String,
    domains: Vec<String>,
    /// The channel's signals in force.
    signals: Option<Signals>,
    /// Whether the log has said that a filled page is watched.
    said: std::sync::atomic::AtomicBool,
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
            // A new document, or an address elsewhere: the filled draft's page may have left it.
            if filled.is_some() {
                if let Some(manager) = crate::plugins::syndicate::open_manager(&self.app) {
                    manager.address_at(&self.plugin, &address);
                }
            }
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

    /// Log what the document's page does until it goes, asks to sign in, or the watch ends. Whether the page was filled.
    async fn take(&self, job: &Value, caps: &mut Caps, tally: &mut Tally, has_id: &mut bool) -> bool {
        let (mut missed, mut was_filled, mut press) = (0, false, Press::default());
        let mut at: Option<(String, Instant)> = None;
        let mut job = job.clone();
        job["step"] = "watch".into();
        job["ms"] = TAKE_MS.into();
        while let Ok(answer) = run(&self.app, job.clone(), TAKE_MS + MARGIN_MS).await {
            let Some((_, mut filled)) = watched(self.token) else { break };
            // A fill ends while this document is under watch, so only here is it seen to have.
            if filled.is_some() && !self.said.swap(true, std::sync::atomic::Ordering::Relaxed) {
                self.log(format_args!("filled page watched"));
            }
            if filled.is_none() {
                filled = self.own_draft(&answer, &mut at);
            }
            was_filled |= filled.is_some();
            for write in lines(&answer, &self.domains, caps, tally, Instant::now()) {
                self.log(format_args!("{} {write}", if write.is_read() { "read" } else { "write" }));
            }
            let url = filled_at(&answer, filled);
            *has_id |= url.and_then(draft_id).is_some();
            let seen = seen_in(&answer, filled);
            press.add(&seen);
            self.hint(&answer, filled, &seen);
            missed = answer["missed"].as_u64().unwrap_or(missed);
            if ends(&answer) {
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

impl Watch {
    /// The page's document, once it has stayed at the editor of a draft its copy made without a
    /// fill for [`NO_FILL_MS`]: it is then read for a press as after a fill. A fill begun since
    /// (its copy's own mark) or a page at another draft is not.
    fn own_draft(&self, answer: &Value, at: &mut Option<(String, Instant)>) -> Option<f64> {
        let (url, page) = (answer["url"].as_str()?, answer["page"].as_f64()?);
        let since = match at {
            Some((u, since)) if u == url => *since,
            _ => at.insert((url.to_string(), Instant::now())).1,
        };
        if since.elapsed() < Duration::from_millis(NO_FILL_MS) {
            return None;
        }
        let manager = crate::plugins::syndicate::open_manager(&self.app)?;
        if !manager.opened_draft(&self.plugin, url) {
            return None;
        }
        own_draft_opened(self.token, Some(page));
        self.log(format_args!("own draft watched"));
        Some(page)
    }

    /// A press may have happened in the document that was filled: the page is no longer at the
    /// draft's address, or sent the request the channel declares for one, or else a request whose
    /// words say so. The network's own reply naming the draft settles the copy; anything else
    /// only makes moss ask. No log cap hides one.
    fn hint(&self, answer: &Value, filled: Option<f64>, seen: &[Seen]) {
        let Some(manager) = crate::plugins::syndicate::open_manager(&self.app) else { return };
        let by_request = self.signals.as_ref().is_some_and(Signals::hints_by_request);
        answered(&*manager, &self.plugin, &self.domains, by_request, answer, filled, seen);
    }
}

/// What a watch tells the copy a page belongs to.
pub(super) trait Copies {
    fn draft_at(&self, plugin: &str, url: &str);
    fn address_at(&self, plugin: &str, url: &str);
    fn pressed(&self, plugin: &str, seen: &[Seen]) -> bool;
    fn hinted_by(&self, plugin: &str, seen: &[Seen]);
    fn hinted(&self, plugin: &str, how: Hinted);
}

impl Copies for crate::plugins::PluginManager {
    fn draft_at(&self, plugin: &str, url: &str) {
        Self::draft_at(self, plugin, url)
    }
    fn address_at(&self, plugin: &str, url: &str) {
        Self::address_at(self, plugin, url)
    }
    fn pressed(&self, plugin: &str, seen: &[Seen]) -> bool {
        Self::pressed(self, plugin, seen)
    }
    fn hinted_by(&self, plugin: &str, seen: &[Seen]) {
        Self::hinted_by(self, plugin, seen)
    }
    fn hinted(&self, plugin: &str, how: Hinted) {
        Self::hinted(self, plugin, how)
    }
}

/// One look at the page's document handed to the copy. `by_request`: the channel declares a press request.
fn answered(copies: &impl Copies, plugin: &str, domains: &[String], by_request: bool, answer: &Value, filled: Option<f64>, seen: &[Seen]) {
    // The filled document's own address, which may change with no new document.
    if let Some(url) = filled_at(answer, filled) {
        copies.draft_at(plugin, url);
    }
    if !of_filled(answer, filled) {
        return;
    }
    // The reply settles the copy before the page's leaving the draft makes moss ask.
    if copies.pressed(plugin, seen) {
        return;
    }
    if let Some(url) = filled_at(answer, filled) {
        copies.address_at(plugin, url);
    }
    // A declared reply that moss could not read as published is still a press that may have happened.
    copies.hinted_by(plugin, seen);
    if by_request {
        return;
    }
    let reports = answer["writes"].as_array().map(Vec::as_slice).unwrap_or_default();
    if reports.iter().filter_map(|r| write::Write::parse(r.as_str()?, domains)).any(|w| w.hint) {
        copies.hinted(plugin, Hinted::Word);
    }
}

/// What a document's press answers showed, for one log line, so a real press can
/// be read back: each request as the write lines redact it and the last state
/// word, never an id, an address or text.
#[derive(Default)]
struct Press {
    paths: Vec<String>,
    state: Option<&'static str>,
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
        write!(f, "press paths={} state={}", self.paths.join(","), self.state.unwrap_or("none"))
    }
}

/// Whether the document is done with: it went, or it asks to sign in.
fn ends(answer: &Value) -> bool {
    answer["gone"] == true || answer["signIn"] == true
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
