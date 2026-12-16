//! A request seen on a channel's page in the panel, as moss may log it. The page
//! can fake what it reports, so nothing here is taken as it came: every word
//! kept is one this file lists, but for the name of an [`operation`].

use std::collections::{BTreeMap, BTreeSet};

use super::super::super::cookie_store::cookie_on_domain;

/// The words an address segment or a field name may be made of.
const WORDS: &[&str] = &[
    "access", "account", "action", "active", "activity", "actor", "api", "app", "appmsg", "archive", "article", "articles", "async", "at", "attachment", "attachments", "audience",
    "author", "authors", "autosave", "available", "ban", "base", "body", "bulk", "bylines", "canonical", "caption", "category", "channel", "channels", "code", "comment", "comments",
    "compose", "config", "content", "count", "cover", "create", "created", "creation", "creator", "cursor", "dash", "data", "date", "delete", "deleted", "delivery",
    "description", "destination", "detail", "details", "draft", "drafts", "edit", "edited", "editor", "elements", "email", "enabled", "entities", "entity", "error", "errors", "event",
    "events", "extensions", "failed", "feed", "fields", "file", "files", "first", "free", "galaxy", "graphql", "has", "i", "id", "ids", "image", "images", "included", "info", "is", "item",
    "items", "job", "key", "kind", "language", "last", "legacy", "lifecycle", "like", "link", "list", "live", "locale", "media", "message", "meta", "metadata", "mode", "modified", "msg", "name",
    "new", "newsletter", "note", "notes", "notification", "now", "of", "ok", "operate", "operation", "owner", "page", "paging", "paid", "party", "permalink", "permission", "permissions", "plain", "post",
    "posts", "preview", "private", "public", "publication", "publications", "publish", "published", "publishing", "pulse", "queue", "reason", "release", "released", "request", "resp", "rest", "result",
    "results", "ret", "retry", "revision", "rexxar", "save", "saved", "schedule", "scheduled", "section", "send", "sent", "series", "session", "set", "settings", "share", "should", "site", "slug", "sns", "start",
    "state", "status", "story", "subject", "submit", "subscribers", "subtitle", "success", "summary", "tag", "tags", "template", "text", "thread", "time", "timestamp", "title", "to", "token", "topic",
    "trigger", "tweet", "type", "unpublish", "unpublished", "update", "updated", "upload", "uri", "url", "urn", "user", "users", "uuid", "v1", "v2", "v3", "validate", "value",
    "version", "video", "view", "visibility", "voyager", "warning", "warnings", "web", "word", "write",
];

/// Names that are more than words of the list, and known whole.
const WHOLE: &[&str] = &["cgi-bin", "voyagerPublishingDashFirstPartyArticles"];

/// The fields whose value says where an article stands, in lower case.
pub(super) const STATE_KEYS: &[&str] = &[
    "is_draft", "is_published", "is_scheduled", "isdraft", "ispublished", "isscheduled", "draft", "published", "scheduled", "lifecycle", "lifecycle_state", "lifecyclestate", "intendedsharelifecyclestate", "ok",
    "state", "status", "success", "visibility",
];
pub(super) const STATE_VALUES: &[&str] = &[
    "active", "archived", "deleted", "draft", "error", "failed", "failure", "live", "ok", "pending", "private", "processing", "public", "published", "publish_failed", "queued", "scheduled",
    "success", "unlisted", "unpublished",
];

const PARTS: usize = 4;
const SEGMENTS: usize = 12;
const FIELDS: usize = 8;
const ID_DIGITS: usize = 5;

/// The draft's id in an editor's address: the longest run of digits in its path.
pub(super) fn draft_id(address: &str) -> Option<&str> {
    address.split(['?', '#']).next()?.split(|c: char| !c.is_ascii_digit()).filter(|run| run.len() >= ID_DIGITS).max_by_key(|run| run.len())
}

/// `text` when it is made of moss's own words and nothing else, at most
/// [`PARTS`] of them; `*` otherwise. The one rule for a string from the page.
/// A hyphen joins the words of a slug, which is a title, so it passes in none.
fn word(text: &str) -> &str {
    if WHOLE.contains(&text) {
        return text;
    }
    let mut parts: Vec<String> = vec![String::new()];
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let starts = c.is_ascii_uppercase()
            && i > 0
            && (!chars[i - 1].is_ascii_uppercase() || chars.get(i + 1).is_some_and(char::is_ascii_lowercase));
        if c == '_' || starts {
            parts.push(String::new());
        }
        if c != '_' {
            parts.last_mut().expect("starts with one part").push(c.to_ascii_lowercase());
        }
    }
    parts.retain(|p| !p.is_empty());
    let known = !parts.is_empty() && parts.len() <= PARTS && parts.iter().all(|p| WORDS.contains(&p.as_str()));
    if known { text } else { "*" }
}

/// The name a site's code gives one of the calls that share an address. No list
/// can hold it, since it is what the log is read to learn, so it is kept by its
/// form: letters alone, in two camel-case words or more.
fn operation(text: &str) -> Option<String> {
    let joined = text.as_bytes().windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
    (joined && text.len() <= 60 && text.bytes().all(|b| b.is_ascii_alphabetic())).then(|| text.to_string())
}

/// The whole words of `text`, lowercase, split at camel-case humps and anything but letters.
fn whole_words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = vec![String::new()];
    for (i, &c) in chars.iter().enumerate() {
        let hump = c.is_ascii_uppercase() && i > 0 && (!chars[i - 1].is_ascii_uppercase() || chars.get(i + 1).is_some_and(char::is_ascii_lowercase));
        if hump || !c.is_ascii_alphabetic() {
            words.push(String::new());
        }
        if c.is_ascii_alphabetic() {
            words.last_mut().expect("starts with one word").push(c.to_ascii_lowercase());
        }
    }
    words
}

/// The operation, the last path segment or a sent state has the whole word publish or schedule.
fn press_word(r: &Report) -> bool {
    let last = r.p.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    let sent = r.b.iter().filter_map(|(_, v)| v.as_str());
    [r.o.as_str(), last].into_iter().chain(sent).flat_map(whole_words).any(|w| matches!(w.as_str(), "publish" | "published" | "schedule" | "scheduled"))
}

pub(super) fn path(raw: &str) -> String {
    raw.split('/').filter(|s| !s.is_empty()).take(SEGMENTS).fold(String::new(), |out, s| out + "/" + word(s))
}

/// The declared domain `host` falls under; a subdomain can be the author's
/// handle, so only a fixed few are kept.
fn host(host: &str, domains: &[String]) -> Option<String> {
    let domain = domains.iter().filter(|d| cookie_on_domain(Some(host), d)).max_by_key(|d| d.len())?;
    let kept = host.strip_suffix(domain.as_str()).filter(|sub| matches!(*sub, "www." | "api."));
    Some(format!("{}{domain}", kept.unwrap_or_default()))
}

/// What a field's value looks like; the value itself stays in the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Digits,
    /// An id of another form.
    Other,
    /// An address on the channel's domain.
    Address,
    State,
}

/// A field that could hold the draft's id, its state or its address.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    path: String,
    kind: Kind,
    /// The value is an id in the page's own address.
    in_address: bool,
}

impl Field {
    /// `data.items[].id`, each name by the one rule.
    fn of((path, kind, in_address): &(String, Kind, bool)) -> Self {
        let name = |part: &str| {
            let name = part.trim_end_matches("[]");
            word(name).to_string() + if name.len() < part.len() { "[]" } else { "" }
        };
        Self { path: path.split('.').take(SEGMENTS).map(name).collect::<Vec<_>>().join("."), kind: *kind, in_address: *in_address }
    }
}

impl std::fmt::Display for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.kind { Kind::Digits => "digits", Kind::Other => "other", Kind::Address => "address", Kind::State => "state" };
        write!(f, "{}:{kind}{}", self.path, if self.in_address { "=address-id" } else { "" })
    }
}

/// What the page's script sends; untrusted.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    m: String,
    h: String,
    p: String,
    s: u16,
    /// Whether the answer was JSON that could be read.
    j: bool,
    /// Path, query, request body, response body.
    i: [bool; 4],
    n: Vec<String>,
    v: Vec<(String, serde_json::Value)>,
    f: Vec<(String, Kind, bool)>,
    /// The operation's name, or nothing.
    #[serde(default)]
    o: String,
    /// The state fields of the request's own body.
    #[serde(default)]
    b: Vec<(String, serde_json::Value)>,
    /// The request had a body that is no text, so what it carried is not known.
    #[serde(default)]
    u: bool,
    /// That body is a file (a picture upload).
    #[serde(default)]
    x: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Endpoint {
    method: &'static str,
    host: String,
    path: String,
    operation: Option<String>,
    status: u16,
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}{}", self.method, self.host, self.path)?;
        self.operation.iter().try_for_each(|name| write!(f, " op={name}"))?;
        write!(f, " {}", self.status)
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Write {
    pub endpoint: Endpoint,
    pub json: bool,
    state: Vec<(&'static str, StateValue)>,
    sent: Vec<(&'static str, StateValue)>,
    unread: bool,
    file: bool,
    fields: Vec<Field>,
    /// Only for a request that carried the draft's id.
    pub answer: Option<Answer>,
    /// A finished request that is not a read and names a press in its operation,
    /// its last path segment or a state it sent: only a hint, since the page can say anything.
    pub hint: bool,
}

impl Write {
    pub(super) fn parse(report: &str, domains: &[String]) -> Option<Self> {
        let r: Report = serde_json::from_str(report).ok()?;
        let method = ["GET", "POST", "PUT", "PATCH", "DELETE"].into_iter().find(|m| *m == r.m)?;
        let endpoint = Endpoint { method, host: host(&r.h, domains)?, path: path(&r.p), operation: operation(&r.o), status: r.s };
        let id_in: Vec<_> = ["path", "query", "request", "response"].into_iter().zip(r.i).filter_map(|(at, seen)| seen.then_some(at)).collect();
        let answer = r.i[..3].contains(&true).then(|| Answer { id_in, names: r.n.iter().take(64).map(|n| word(n).to_string()).collect() });
        let fields: Vec<_> = r.f.iter().take(FIELDS).map(Field::of).collect();
        let state = r.v.iter().take(8).filter_map(state).collect();
        let sent = r.b.iter().take(8).filter_map(self::state).collect();
        let hint = r.m != "GET" && (200..300).contains(&r.s) && press_word(&r);
        let write = Self { endpoint, json: r.j, state, sent, unread: r.u, file: r.x, fields, answer, hint };
        (!write.is_read() || !write.fields.is_empty()).then_some(write)
    }

    pub(super) fn is_read(&self) -> bool {
        self.endpoint.method == "GET"
    }

    /// It has a state field whose word moss does not list.
    pub(super) fn unknown_word(&self) -> bool {
        self.state.is_empty() && self.fields.iter().any(|f| f.kind == Kind::State)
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
        write!(f, "{} {}", self.endpoint, if self.json { "json" } else { "no-json" })?;
        if let Some(answer) = &self.answer {
            write!(f, " draft={}", answer.id_in.join(","))?;
            write!(f, " names={}", answer.names.iter().map(String::as_str).collect::<Vec<_>>().join(","))?;
        }
        for (from, states) in [("", &self.state), ("sent.", &self.sent)] {
            for (key, value) in states {
                match value {
                    StateValue::Flag(b) => write!(f, " {from}{key}={b}")?,
                    StateValue::Word(w) => write!(f, " {from}{key}={w}")?,
                }
            }
        }
        if self.file {
            write!(f, " body=file")?;
        } else if self.unread {
            write!(f, " body=unread")?;
        }
        if !self.fields.is_empty() {
            write!(f, " fields={}", self.fields.iter().map(Field::to_string).collect::<Vec<_>>().join(","))?;
        }
        Ok(())
    }
}

/// The nearest reason that a filled draft's page told moss nothing of where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    NoDeclaration,
    NoId,
    NoAnswer,
    NotJson,
    UnknownWord,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoDeclaration => "no-declaration",
            Self::NoId => "no-id",
            Self::NoAnswer => "no-answer",
            Self::NotJson => "not-json",
            Self::UnknownWord => "unknown-word",
        })
    }
}

/// What was seen of one panel, for the line at its close.
#[derive(Debug, Default)]
pub(super) struct Tally {
    answers: bool,
    json: bool,
    unknown_word: bool,
}

impl Tally {
    pub(super) fn count(&mut self, write: &Write) {
        self.answers = true;
        self.json |= write.json;
        self.unknown_word |= write.unknown_word();
    }

    pub(super) fn why(&self, declared: bool, id: bool) -> Option<Why> {
        Some(match self {
            _ if !declared => Why::NoDeclaration,
            _ if !id => Why::NoId,
            Self { answers: false, .. } => Why::NoAnswer,
            Self { json: false, .. } => Why::NotJson,
            Self { unknown_word: true, .. } => Why::UnknownWord,
            _ => return None,
        })
    }
}

/// How much one watch may add to the log, whatever the page sends.
#[derive(Default)]
pub(super) struct Caps {
    second: Option<std::time::Instant>,
    in_second: u32,
    in_document: u32,
    /// How often each line with the draft's id came in this document: an editor's
    /// autosaves are alike, and must leave a press its room.
    alike: BTreeMap<String, u32>,
    /// Requests without the draft's id, as their lines.
    others: BTreeSet<String>,
    reads: BTreeSet<Endpoint>,
}

impl Caps {
    const PER_SECOND: u32 = 10;
    const PER_DOCUMENT: u32 = 200;
    const ALIKE: u32 = 10;
    const OTHERS: usize = 30;
    const READS: usize = 60;

    pub(super) fn new_document(&mut self) {
        self.in_document = 0;
        self.alike.clear();
    }

    pub(super) fn admits(&mut self, write: &Write, now: std::time::Instant) -> bool {
        if write.is_read() {
            return self.reads.len() < Self::READS && self.reads.insert(write.endpoint.clone());
        }
        let other = write.answer.is_none().then(|| write.to_string());
        if other.as_ref().is_some_and(|line| self.others.len() >= Self::OTHERS || self.others.contains(line)) {
            return false;
        }
        if self.second.is_none_or(|s| now.duration_since(s).as_secs() >= 1) {
            (self.second, self.in_second) = (Some(now), 0);
        }
        if self.in_second >= Self::PER_SECOND || self.in_document >= Self::PER_DOCUMENT {
            return false;
        }
        if write.answer.is_some() {
            let alike = self.alike.entry(write.to_string()).or_default();
            if *alike >= Self::ALIKE {
                return false;
            }
            *alike += 1;
        }
        self.in_second += 1;
        self.in_document += 1;
        self.others.extend(other);
        true
    }
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
