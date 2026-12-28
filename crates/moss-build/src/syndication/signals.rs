//! How a plugin tells moss where an article stands on its network: which of
//! the editor page's own answers say so, and in which words. The declaration
//! is the manifest's `syndication.signals`; what it reads is in force only
//! where the plugin's recordings show that it can tell the cases apart.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::channel::ChannelSpec;
use super::plan::on_host;
use super::record::{CopyOutcome, CopyRecord, Records, State};
use super::send::{adopt, settle, Outcome, Sent};
use crate::plugins::manager::copies::CopyChannel;

/// What a plugin's `recordings.json` is named, beside its manifest.
const RECORDINGS: &str = "recordings.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signals {
    /// The editor's address with the draft's id in it as `{id}`, and the
    /// author's own host as `{host}`: `https://social.example/edit/{id}`.
    pub address: String,
    /// What the page's answers say; none where the address alone tells which draft was filled.
    #[serde(default)]
    pub answers: Vec<Answer>,
    #[serde(default)]
    pub states: States,
}

/// When an answer is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum On {
    /// As the editor opens a draft, read in a page opened out of sight and only read.
    Load,
    /// After the author presses Publish.
    Publish,
}

/// One of the page's answers, and where in it the facts are: dotted JSON paths
/// (`data.article.id`, an array's place as a number). A `*` is every entry of
/// a list, and the page then reports one [`Seen`] for each entry that has an id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub on: On,
    pub method: String,
    /// The request's path: `{id}` stands for the draft's id, `*` for any one segment.
    pub path: String,
    /// Left out where the id is in `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The draft's own id, where publishing gives the article another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    /// How the answer writes the draft's id, where it is more than the id in
    /// the editor's address: `urn:article:{id}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_as: Option<String>,
    /// The state's path in the reply; with `request`, the state's word itself.
    pub state: String,
    /// The reply has nothing to read (the network answers a press with no body):
    /// the request alone is the answer, by its path and a 2xx status, with the
    /// draft's id in its path, query or body. `state` is the word it stands for,
    /// and the article's address is the editor's own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub request: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The article's address, where the answer has only its last part, as
    /// `{url}`: `https://social.example/p/{url}/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_as: Option<String>,
}

impl Answer {
    /// Whether `named` is how this answer writes the draft `id`.
    fn names(&self, named: Option<&str>, id: &str) -> bool {
        match &self.id_as {
            Some(written) => written.split_once("{id}").is_some_and(|(before, after)| named.and_then(|n| n.strip_prefix(before)?.strip_suffix(after)) == Some(id)),
            None => named == Some(id),
        }
    }

    fn address(&self, url: &str) -> Option<String> {
        let Some(written) = &self.url_as else { return Some(url.to_string()) };
        let one_part = !url.is_empty() && url.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'%'));
        (one_part && written.contains("{url}")).then(|| written.replacen("{url}", url, 1))
    }
}

/// The network's words for each state; a yes or no reads as `true` or `false`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct States {
    #[serde(default)]
    pub draft: Vec<String>,
    #[serde(default)]
    pub published: Vec<String>,
    #[serde(default)]
    pub scheduled: Vec<String>,
}

/// One answer the page got, as the page's script reports it and as a recording
/// keeps it. The page can fake it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub status: u16,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub draft: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

/// What a plugin saw its network answer, all of one article.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recordings {
    id: String,
    /// The editor opening a draft, and the same article once published.
    draft_load: Option<Vec<Seen>>,
    published_load: Option<Vec<Seen>>,
    /// A publish, a schedule and a refused click.
    publish: Option<Vec<Seen>>,
    schedule: Option<Vec<Seen>>,
    refused: Option<Vec<Seen>>,
    /// The editor saving the draft by itself, which a request answer must not read as a press.
    save: Option<Vec<Seen>>,
}

/// Where an article stands, as its network's answers say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Draft,
    Scheduled,
    Published { url: String },
    /// The author said it is published; nothing says where.
    Told,
    /// Never "not published": how many answers were read, how many named the
    /// draft, and what the nearest one lacked.
    NotSeen { read: usize, named: usize, missing: &'static str },
}

impl Standing {
    /// The article is out of the author's hands here: nothing goes into its
    /// draft, and its copy has no more to do.
    pub fn is_out(&self) -> bool {
        matches!(self, Self::Published { .. } | Self::Scheduled | Self::Told)
    }
}

/// For the log, which may leave the computer: fixed words and counts.
impl std::fmt::Display for Standing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Draft => write!(f, "draft"),
            Self::Scheduled => write!(f, "scheduled"),
            Self::Published { .. } => write!(f, "published"),
            Self::Told => write!(f, "told"),
            Self::NotSeen { read, named, missing } => write!(f, "not-seen read={read} named={named} missing={missing}"),
        }
    }
}

/// What a candidate answer can lack, nearest to a match last.
const LACKS: [&str; 5] = ["answer", "id", "success", "state", "url"];

impl Signals {
    /// What of this is in force for the plugin in `plugin`, with `{host}` as
    /// its setting gives it. An answer its recordings do not prove is dropped.
    pub(crate) fn in_force(mut self, plugin: &Path, host: Option<&str>, domains: &[String]) -> Option<Self> {
        if let Some(host) = host.filter(|h| is_bare_host(h)) {
            self.address = self.address.replace("{host}", host);
        }
        let (host, path) = self.editor()?;
        if !is_bare_host(host) || !on_host(&self.address, domains) || path.split('/').filter(|s| *s == "{id}").count() != 1 {
            return None;
        }
        // The address stands by itself; an answer stays only where the recordings prove it.
        let recordings: Option<Recordings> = std::fs::read(plugin.join(RECORDINGS)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let load = recordings.as_ref().is_some_and(|r| self.proven(On::Load, r, domains));
        // An editor saves a live article by itself with a word for published, so an
        // answer to a press is read only where such an article is never filled: where
        // a load proves a live one is told from a draft, or where no load is read and
        // the channel fills each article into a draft of its own.
        let publish = (load || !self.reads(On::Load)) && recordings.as_ref().is_some_and(|r| self.proven(On::Publish, r, domains));
        // A declared request is a hint that a press may have happened, never proof of one.
        self.answers.retain(|a| match a.on { On::Load => load, On::Publish => publish || a.request });
        Some(self)
    }

    fn proven(&self, on: On, r: &Recordings, domains: &[String]) -> bool {
        // An empty recording shows nothing, so it proves no more than a missing one.
        let reads = |seen: &Option<Vec<Seen>>| seen.as_ref().filter(|s| !s.is_empty()).map(|s| self.standing(on, s, &r.id, domains, true));
        match on {
            On::Load => matches!((reads(&r.draft_load), reads(&r.published_load)), (Some(Standing::Draft), Some(Standing::Published { .. }))),
            On::Publish => {
                let by = |request| self.answers.iter().any(|a| a.on == On::Publish && a.request == request);
                let not_seen = |seen| matches!(reads(seen), Some(Standing::NotSeen { .. }));
                // A reply says scheduled in its own words. A request says only that it was sent,
                // so the editor's other requests for the draft must not read as a press.
                // A network with no word for scheduled has nothing to tell from published there.
                let schedule = match (by(false), self.states.scheduled.is_empty()) {
                    (true, false) => matches!(reads(&r.schedule), Some(Standing::Scheduled)),
                    (true, true) => r.schedule.is_none() || not_seen(&r.schedule),
                    (false, _) => not_seen(&r.schedule),
                };
                matches!(reads(&r.publish), Some(Standing::Published { .. })) && schedule && not_seen(&r.refused) && (!by(true) || not_seen(&r.save))
            }
        }
    }

    /// A press is hinted by a request the manifest declares, not by words in the page's operations.
    pub fn hints_by_request(&self) -> bool {
        self.answers.iter().any(|a| a.on == On::Publish && a.request)
    }

    pub fn reads(&self, on: On) -> bool {
        self.answers.iter().any(|a| a.on == on)
    }

    /// The editor's host, and the path `{id}` is in.
    pub fn editor(&self) -> Option<(&str, &str)> {
        let rest = self.address.strip_prefix("https://")?;
        rest.find('/').map(|at| rest.split_at(at))
    }

    /// The id of the draft the editor is open on at `url`.
    fn draft_at(&self, url: &str) -> Option<String> {
        let ((host, path), url) = (self.editor()?, url::Url::parse(url).ok()?);
        (url.scheme() == "https" && url.port().is_none() && url.host_str() == Some(host)).then(|| id_in(path, url.path()).map(str::to_string)).flatten()
    }

    /// What `seen` says of the draft `id`. Published is said by one answer
    /// whole; two answers that disagree say nothing. `requests`: an answer that is a bare
    /// request counts, which a recording does as proof and a live press never does.
    fn standing(&self, on: On, seen: &[Seen], id: &str, domains: &[String], requests: bool) -> Standing {
        let (mut read, mut named, mut lacks) = (0, 0, 0);
        let mut said: Option<Standing> = None;
        for s in seen {
            let Some((answer, in_path)) = self.answers.iter().filter(|a| a.on == on && (requests || !a.request) && a.method.eq_ignore_ascii_case(&s.method)).find_map(|a| Some((a, id_in(&a.path, &s.path)?))) else { continue };
            read += 1;
            let names = match (&answer.draft, &answer.id) {
                _ if answer.request => s.draft.as_deref(),
                (Some(_), _) => s.draft.as_deref(),
                (None, Some(_)) => s.id.as_deref(),
                (None, None) => Some(in_path),
            };
            if !answer.names(names, id) {
                lacks = lacks.max(1);
                continue;
            }
            named += 1;
            match self.one(answer, s, domains) {
                Err(lack) => lacks = lacks.max(lack),
                Ok(standing) if said.as_ref().is_some_and(|was| *was != standing) => return Standing::NotSeen { read, named, missing: "agreement" },
                Ok(standing) => said = Some(standing),
            }
        }
        said.unwrap_or(Standing::NotSeen { read, named, missing: LACKS[lacks] })
    }

    /// What one answer that names the draft says, or which of [`LACKS`] it lacks.
    fn one(&self, answer: &Answer, s: &Seen, domains: &[String]) -> Result<Standing, usize> {
        if !(200..300).contains(&s.status) {
            return Err(2);
        }
        let word = s.state.as_deref().ok_or(3usize)?;
        let is = |words: &[String]| words.iter().any(|w| w.eq_ignore_ascii_case(word));
        if is(&self.states.published) {
            let url = s.url.as_deref().and_then(|u| answer.address(u)).filter(|u| u.starts_with("https://") && on_host(u, domains)).ok_or(4usize)?;
            return Ok(Standing::Published { url });
        }
        if is(&self.states.scheduled) {
            return Ok(Standing::Scheduled);
        }
        if is(&self.states.draft) { Ok(Standing::Draft) } else { Err(3) }
    }
}

/// The id `path` has where `template` says `{id}`, empty where it says none;
/// `None` when the two are different addresses.
fn id_in<'a>(template: &str, path: &'a str) -> Option<&'a str> {
    let (wanted, given) = (template.trim_matches('/').split('/'), path.trim_matches('/').split('/'));
    if wanted.clone().count() != given.clone().count() {
        return None;
    }
    let mut id = "";
    for (want, has) in wanted.zip(given) {
        match want {
            "{id}" if !has.is_empty() && has.bytes().all(|b| b.is_ascii_digit()) => id = has,
            "*" if !has.is_empty() => {}
            _ if want == has => {}
            _ => return None,
        }
    }
    Some(id)
}

/// A host name and nothing else, so a setting cannot widen an address.
fn is_bare_host(host: &str) -> bool {
    // A URL's host may hold a `*`, which a host name cannot.
    host.contains('.') && !host.contains('*') && matches!(url::Host::parse(host), Ok(url::Host::Domain(d)) if d == host)
}

/// A draft whose network tells where it stands as its editor loads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftCheck {
    pub id: String,
    /// Where the draft is open to its author.
    pub url: String,
    signals: Signals,
    domains: Vec<String>,
}

impl DraftCheck {
    /// `None` for a copy with no draft, and for a network that cannot tell.
    pub fn of(record: &CopyRecord, channel: &CopyChannel) -> Option<Self> {
        let signals = channel.spec.signals.clone().filter(|s| s.reads(On::Load))?;
        let draft = record.draft()?;
        Some(Self { id: draft.id, url: draft.url, signals, domains: channel.domains.clone() })
    }

    pub fn is_at(&self, url: &str) -> bool {
        self.signals.draft_at(url).as_ref() == Some(&self.id)
    }

    /// What the answers the editor got as it loaded say. Only one that names the draft says it is a draft.
    pub fn standing(&self, seen: &[Seen]) -> Standing {
        self.signals.standing(On::Load, seen, &self.id, &self.domains, true)
    }
}

/// What a filled draft's page is read for: the draft's id, from the editor's
/// address, and whether the author published or scheduled it there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PressCheck {
    /// The draft the last fill ended at: its id and address.
    draft: Option<(String, String)>,
    /// No fill has ended yet, or the page showed a second draft since: no draft
    /// is known to be the filled one.
    two: bool,
    signals: Signals,
    domains: Vec<String>,
}

impl PressCheck {
    /// `None` for a copy that is published already, whose own edits answer alike,
    /// and for a network that cannot tell.
    pub fn of(record: &CopyRecord, channel: &CopyChannel) -> Option<Self> {
        let signals = channel.spec.signals.clone().filter(|_| record.state != State::Posted)?;
        Some(Self { draft: None, two: true, signals, domains: channel.domains.clone() })
    }

    /// A fill ended with the page at `url`.
    pub fn filled_at(&mut self, url: &str) {
        (self.draft, self.two) = (self.signals.draft_at(url).map(|id| (id, url.to_string())), false);
    }

    /// The filled document is at `url` now: a new draft gets its id when the page first saves it.
    pub fn seen_at(&mut self, url: &str) {
        let Some(id) = self.signals.draft_at(url) else { return };
        match &self.draft {
            Some((first, _)) if *first != id => (self.draft, self.two) = (None, true),
            None if !self.two => self.draft = Some((id, url.to_string())),
            _ => {}
        }
    }

    /// The id of the draft whose editor is at `url`.
    pub fn draft_of(&self, url: &str) -> Option<String> {
        self.signals.draft_at(url)
    }

    #[cfg(test)]
    pub fn reset(&mut self) {
        (self.draft, self.two) = (None, true);
    }

    pub fn draft(&self) -> Option<&(String, String)> {
        self.draft.as_ref()
    }

    /// Whether the editor at `url` is the filled draft's; `None` where no draft is known to be filled.
    pub fn at_draft(&self, url: &str) -> Option<bool> {
        let (id, _) = self.draft.as_ref()?;
        Some(self.signals.draft_at(url).as_ref() == Some(id))
    }

    /// Whether `seen` is a declared press answered 2xx: a press may have happened, which
    /// only the network can say. A bare request must carry the filled draft's id; a
    /// reply is the page's own call for this document, so it hints whether or not moss
    /// can read it as published.
    pub fn hints(&self, seen: &Seen) -> bool {
        let Some((id, _)) = &self.draft else { return false };
        (200..300).contains(&seen.status)
            && self.signals.answers.iter().any(|a| {
                a.on == On::Publish && a.method.eq_ignore_ascii_case(&seen.method) && id_in(&a.path, &seen.path).is_some() && (!a.request || a.names(seen.draft.as_deref(), id))
            })
    }

    /// Where one answer says the filled draft stands, if it is out. Each is read by
    /// itself: the saves before a press say "draft". Only a network's reply that names
    /// the draft, as its recordings prove, can say so: a bare request only ever hints.
    pub fn pressed(&self, seen: &Seen) -> Option<Standing> {
        let (id, _) = self.draft.as_ref()?;
        Some(self.signals.standing(On::Publish, std::slice::from_ref(seen), id, &self.domains, false)).filter(Standing::is_out)
    }
}

/// Record a draft the network says is out, in the author's hands.
pub(super) fn settle_out(folder: &Path, records: &Records, channel: &ChannelSpec, mut record: CopyRecord, standing: Standing) -> Sent {
    if let Standing::Published { url } = standing {
        return adopt(folder, records, channel, record, CopyOutcome::listed(&url));
    }
    if standing == Standing::Told {
        return adopt(folder, records, channel, record, CopyOutcome::default());
    }
    record.handoff.get_or_insert_default().scheduled = true;
    record.state = State::Scheduled;
    record.update_due = false;
    let draft = record.handoff.clone().unwrap_or_default();
    settle(records, record, Outcome::handed_off(draft))
}

pub(super) const NOT_POSTED: &str = "not posted: the page was closed before it was published";
pub(super) const UNREAD: &str = "the page was closed and its network did not say whether it was published";

#[cfg(test)]
#[path = "signals_tests.rs"]
pub(crate) mod tests;
