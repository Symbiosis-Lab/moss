//! A write request seen on a filled draft's page, as moss may log it. The page
//! can fake what it reports, so nothing here is taken as it came: every word
//! kept is one this file lists.

use std::collections::BTreeSet;

use super::super::super::cookie_store::cookie_on_domain;

/// The words an address segment or a field name may be made of.
const WORDS: &[&str] = &[
    "access", "account", "action", "active", "activity", "actor", "api", "app", "archive", "article", "articles", "async", "at", "attachment", "attachments", "audience",
    "author", "authors", "autosave", "available", "ban", "body", "bulk", "bylines", "canonical", "caption", "category", "channel", "channels", "code", "comment", "comments",
    "compose", "config", "content", "count", "cover", "create", "created", "creation", "cursor", "dash", "data", "date", "delete", "deleted", "delivery",
    "description", "destination", "detail", "details", "draft", "drafts", "edit", "edited", "editor", "elements", "email", "enabled", "entities", "entity", "error", "errors", "event",
    "events", "extensions", "failed", "feed", "fields", "file", "files", "first", "free", "graphql", "has", "i", "id", "ids", "image", "images", "included", "info", "is", "item",
    "items", "job", "key", "kind", "language", "last", "legacy", "lifecycle", "like", "link", "list", "live", "locale", "media", "message", "meta", "metadata", "mode", "modified", "name",
    "new", "newsletter", "note", "notes", "notification", "now", "of", "ok", "operation", "owner", "page", "paging", "paid", "party", "permalink", "permission", "permissions", "plain", "post",
    "posts", "preview", "private", "public", "publication", "publications", "publish", "published", "publishing", "pulse", "queue", "reason", "release", "released", "request", "rest", "result",
    "results", "retry", "revision", "save", "saved", "schedule", "scheduled", "section", "send", "sent", "series", "session", "set", "settings", "share", "should", "site", "slug", "start",
    "state", "status", "story", "subject", "submit", "subscribers", "subtitle", "success", "summary", "tag", "tags", "template", "text", "thread", "time", "timestamp", "title", "to", "token",
    "trigger", "tweet", "type", "unpublish", "unpublished", "update", "updated", "upload", "uri", "url", "urn", "user", "users", "uuid", "v1", "v2", "v3", "validate", "value",
    "version", "video", "view", "visibility", "voyager", "warning", "warnings", "word", "write",
];

/// The fields whose value says where an article stands, in lower case.
pub(super) const STATE_KEYS: &[&str] = &[
    "is_draft", "is_published", "is_scheduled", "isdraft", "ispublished", "isscheduled", "draft", "published", "scheduled", "lifecycle", "lifecycle_state", "lifecyclestate", "ok",
    "state", "status", "success", "visibility",
];
pub(super) const STATE_VALUES: &[&str] = &[
    "active", "archived", "deleted", "draft", "error", "failed", "failure", "live", "ok", "pending", "private", "processing", "public", "published", "publish_failed", "queued", "scheduled",
    "success", "unlisted", "unpublished",
];

const PARTS: usize = 4;
const SEGMENTS: usize = 12;
pub(super) const ID_DIGITS: usize = 5;

/// The draft's id in an editor's address: its longest run of digits.
pub(super) fn draft_id(address: &str) -> Option<&str> {
    address.split(|c: char| !c.is_ascii_digit()).filter(|run| run.len() >= ID_DIGITS).max_by_key(|run| run.len())
}

/// `text` when it is made of moss's own words and nothing else, at most
/// [`PARTS`] of them; `*` otherwise. The one rule for a string from the page.
fn word(text: &str) -> &str {
    let mut parts: Vec<String> = vec![String::new()];
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let starts = c.is_ascii_uppercase()
            && i > 0
            && (!chars[i - 1].is_ascii_uppercase() || chars.get(i + 1).is_some_and(char::is_ascii_lowercase));
        if c == '-' || c == '_' || starts {
            parts.push(String::new());
        }
        if c != '-' && c != '_' {
            parts.last_mut().expect("starts with one part").push(c.to_ascii_lowercase());
        }
    }
    parts.retain(|p| !p.is_empty());
    let known = !parts.is_empty() && parts.len() <= PARTS && parts.iter().all(|p| WORDS.contains(&p.as_str()));
    if known { text } else { "*" }
}

fn path(raw: &str) -> String {
    raw.split('/').filter(|s| !s.is_empty()).take(SEGMENTS).fold(String::new(), |out, s| out + "/" + word(s))
}

/// The declared domain `host` falls under; a subdomain can be the author's
/// handle, so only a fixed few are kept.
fn host(host: &str, domains: &[String]) -> Option<String> {
    let domain = domains.iter().filter(|d| cookie_on_domain(Some(host), d)).max_by_key(|d| d.len())?;
    let kept = host.strip_suffix(domain.as_str()).filter(|sub| matches!(*sub, "www." | "api."));
    Some(format!("{}{domain}", kept.unwrap_or_default()))
}

/// What the page's script sends; untrusted.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    m: String,
    h: String,
    p: String,
    s: u16,
    /// Path, query, request body, response body.
    i: [bool; 4],
    n: Vec<String>,
    v: Vec<(String, serde_json::Value)>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Endpoint {
    method: &'static str,
    host: String,
    path: String,
    status: u16,
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}{} {}", self.method, self.host, self.path, self.status)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StateValue {
    Flag(bool),
    Word(&'static str),
}

/// What a write that carried the draft's id said back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Answer {
    id_in: Vec<&'static str>,
    names: BTreeSet<String>,
    state: Vec<(&'static str, StateValue)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Write {
    pub endpoint: Endpoint,
    /// Only for a request that carried the draft's id.
    pub answer: Option<Answer>,
}

impl Write {
    pub(super) fn parse(report: &str, domains: &[String]) -> Option<Self> {
        let r: Report = serde_json::from_str(report).ok()?;
        let method = ["POST", "PUT", "PATCH", "DELETE"].into_iter().find(|m| *m == r.m)?;
        let endpoint = Endpoint { method, host: host(&r.h, domains)?, path: path(&r.p), status: r.s };
        let id_in: Vec<_> = ["path", "query", "request", "response"].into_iter().zip(r.i).filter_map(|(at, seen)| seen.then_some(at)).collect();
        if !r.i[..3].contains(&true) {
            return Some(Self { endpoint, answer: None });
        }
        let names = r.n.iter().take(64).map(|n| word(n).to_string()).collect();
        let state = r.v.iter().take(8).filter_map(state).collect();
        Some(Self { endpoint, answer: Some(Answer { id_in, names, state }) })
    }
}

fn state((key, value): &(String, serde_json::Value)) -> Option<(&'static str, StateValue)> {
    let listed = |list: &[&'static str], text: &str| list.iter().copied().find(|k| text.eq_ignore_ascii_case(k));
    let value = match value {
        serde_json::Value::Bool(b) => StateValue::Flag(*b),
        serde_json::Value::String(s) => StateValue::Word(listed(STATE_VALUES, s)?),
        _ => return None,
    };
    Some((listed(STATE_KEYS, key)?, value))
}

impl std::fmt::Display for Write {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.endpoint)?;
        let Some(answer) = &self.answer else { return Ok(()) };
        write!(f, " draft={}", answer.id_in.join(","))?;
        write!(f, " names={}", answer.names.iter().map(String::as_str).collect::<Vec<_>>().join(","))?;
        for (key, value) in &answer.state {
            match value {
                StateValue::Flag(b) => write!(f, " {key}={b}")?,
                StateValue::Word(w) => write!(f, " {key}={w}")?,
            }
        }
        Ok(())
    }
}

/// How much one watch may add to the log, whatever the page sends.
#[derive(Default)]
pub(super) struct Caps {
    second: Option<std::time::Instant>,
    in_second: u32,
    in_document: u32,
    others: BTreeSet<Endpoint>,
}

impl Caps {
    const PER_SECOND: u32 = 10;
    const PER_DOCUMENT: u32 = 200;
    const OTHERS: usize = 30;

    pub(super) fn new_document(&mut self) {
        self.in_document = 0;
    }

    pub(super) fn admits(&mut self, write: &Write, now: std::time::Instant) -> bool {
        if write.answer.is_none() && (self.others.len() >= Self::OTHERS || self.others.contains(&write.endpoint)) {
            return false;
        }
        if self.second.is_none_or(|s| now.duration_since(s).as_secs() >= 1) {
            (self.second, self.in_second) = (Some(now), 0);
        }
        if self.in_second >= Self::PER_SECOND || self.in_document >= Self::PER_DOCUMENT {
            return false;
        }
        self.in_second += 1;
        self.in_document += 1;
        if write.answer.is_none() {
            self.others.insert(write.endpoint.clone());
        }
        true
    }
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
