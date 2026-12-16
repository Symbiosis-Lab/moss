//! How a plugin tells moss where an article stands on its network: which of
//! the editor page's own answers say so, and in which words. The declaration
//! is the manifest's `syndication.signals`; what it reads is in force only
//! where the plugin's recordings show that it can tell the cases apart.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::channel::{ChannelSpec, Form};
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
    pub answers: Vec<Answer>,
    pub states: States,
}

/// When an answer is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum On {
    /// As the editor opens a draft.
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
    /// The editor asked its network for the draft and every answer to that was
    /// well-formed and did not name it: the draft no longer exists there.
    Gone,
    /// Never "not published": how many answers were read, how many named the
    /// draft, and what the nearest one lacked.
    NotSeen { read: usize, named: usize, missing: &'static str },
}

impl Standing {
    /// The article is out of the author's hands here: nothing goes into its
    /// draft, and its copy has no more to do.
    pub fn is_out(&self) -> bool {
        matches!(self, Self::Published { .. } | Self::Scheduled)
    }
}

/// For the log, which may leave the computer: fixed words and counts.
impl std::fmt::Display for Standing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Draft => write!(f, "draft"),
            Self::Scheduled => write!(f, "scheduled"),
            Self::Published { .. } => write!(f, "published"),
            Self::Gone => write!(f, "gone"),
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
        let recordings: Recordings = serde_json::from_slice(&std::fs::read(plugin.join(RECORDINGS)).ok()?).ok()?;
        let load = self.proven(On::Load, &recordings, domains);
        // An editor saves a live article by itself with a word for published, so an
        // answer to a press is read only where such an article is never filled.
        let publish = load && self.proven(On::Publish, &recordings, domains);
        self.answers.retain(|a| match a.on { On::Load => load, On::Publish => publish });
        (!self.answers.is_empty()).then_some(self)
    }

    fn proven(&self, on: On, r: &Recordings, domains: &[String]) -> bool {
        // An empty recording shows nothing, so it proves no more than a missing one.
        let reads = |seen: &Option<Vec<Seen>>| seen.as_ref().filter(|s| !s.is_empty()).map(|s| self.standing(on, s, &r.id, domains));
        match on {
            On::Load => matches!((reads(&r.draft_load), reads(&r.published_load)), (Some(Standing::Draft), Some(Standing::Published { .. }))),
            On::Publish => {
                let by = |request| self.answers.iter().any(|a| a.on == On::Publish && a.request == request);
                let not_seen = |seen| matches!(reads(seen), Some(Standing::NotSeen { .. }));
                // A reply says scheduled in its own words. A request says only that it was sent,
                // so the editor's other requests for the draft must not read as a press.
                let schedule = if by(false) { matches!(reads(&r.schedule), Some(Standing::Scheduled)) } else { not_seen(&r.schedule) };
                matches!(reads(&r.publish), Some(Standing::Published { .. })) && schedule && not_seen(&r.refused) && (!by(true) || not_seen(&r.save))
            }
        }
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
    /// whole; two answers that disagree say nothing.
    fn standing(&self, on: On, seen: &[Seen], id: &str, domains: &[String]) -> Standing {
        let (mut read, mut named, mut lacks) = (0, 0, 0);
        // Reads that asked for this draft and got a clean answer that left it out.
        let mut left_out = 0;
        let mut said: Option<Standing> = None;
        for s in seen {
            let Some((answer, in_path)) = self.answers.iter().filter(|a| a.on == on && a.method.eq_ignore_ascii_case(&s.method)).find_map(|a| Some((a, id_in(&a.path, &s.path)?))) else { continue };
            read += 1;
            let names = match (&answer.draft, &answer.id) {
                _ if answer.request => s.draft.as_deref(),
                (Some(_), _) => s.draft.as_deref(),
                (None, Some(_)) => s.id.as_deref(),
                (None, None) => Some(in_path),
            };
            if !answer.names(names, id) {
                lacks = lacks.max(1);
                // A 5xx or an auth refusal says nothing of the draft; a read of another draft's address is not about this one.
                left_out += usize::from((in_path.is_empty() || in_path == id) && matches!(s.status, 200..=299 | 404 | 410));
                continue;
            }
            named += 1;
            match self.one(answer, s, domains) {
                Err(lack) => lacks = lacks.max(lack),
                Ok(standing) if said.as_ref().is_some_and(|was| *was != standing) => return Standing::NotSeen { read, named, missing: "agreement" },
                Ok(standing) => said = Some(standing),
            }
        }
        if on == On::Load && said.is_none() && read > 0 && left_out == read {
            return Standing::Gone;
        }
        said.unwrap_or(Standing::NotSeen { read, named, missing: LACKS[lacks] })
    }

    /// What one answer that names the draft says, or which of [`LACKS`] it lacks.
    fn one(&self, answer: &Answer, s: &Seen, domains: &[String]) -> Result<Standing, usize> {
        if !(200..300).contains(&s.status) {
            return Err(2);
        }
        let word = s.state.as_deref().ok_or(3usize)?;
        let is = |words: &[String]| words.iter().any(|w| w == word);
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

/// A waiting draft whose network tells where it stands as the editor opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftCheck {
    pub id: String,
    /// Where the draft is open to its author.
    pub url: String,
    signals: Signals,
    domains: Vec<String>,
}

/// The recorded article and account selected for one page's next publish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ResumeDraft {
    pub uid: String,
    pub channel: String,
    pub id: String,
    pub account: String,
}

impl ResumeDraft {
    pub fn of(record: &CopyRecord, channel: &CopyChannel) -> Option<Self> {
        let article_editor = record.form == Some(Form::Long)
            && channel.spec.takes(Form::Long) && channel.spec.waits_in_editor(record.form);
        if !article_editor || record.state != State::HandedOff || record.remote.is_some()
            || record.stays.is_some() || record.handoff.as_ref()?.scheduled {
            return None;
        }
        let account = record.account.as_ref().filter(|s| !s.trim().is_empty())?;
        let check = DraftCheck::of(record, channel)?;
        let url = url::Url::parse(&check.url).ok()?;
        if check.id.is_empty() || !check.is_at(&check.url) || !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        Some(Self { uid: record.uid.clone(), channel: record.channel.clone(), id: check.id, account: account.clone() })
    }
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

    /// What the answers the editor got as it loaded say.
    pub fn standing(&self, seen: &[Seen]) -> Standing {
        self.signals.standing(On::Load, seen, &self.id, &self.domains)
    }
}

/// That the network, asked in this run, called the recorded draft one. Only
/// [`StillDraft::said`] makes it.
pub(super) struct StillDraft(());

impl StillDraft {
    /// What `find_copy`'s answer `found` says of the draft `record` waits in.
    pub(super) fn said(found: &CopyOutcome, record: &CopyRecord, channel: &CopyChannel) -> Option<Self> {
        let draft = found.handoff.as_ref().filter(|_| found.draft && channel.spec.finds_drafts)?;
        (draft.id == Some(record.draft()?.id)).then_some(Self(()))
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

    pub fn draft(&self) -> Option<&(String, String)> {
        self.draft.as_ref()
    }

    /// Where one answer says the filled draft stands, if it is out. Each is read by
    /// itself: the saves before a press say "draft".
    pub fn pressed(&self, seen: &Seen) -> Option<Standing> {
        let (id, _) = self.draft.as_ref()?;
        Some(self.signals.standing(On::Publish, std::slice::from_ref(seen), id, &self.domains)).filter(Standing::is_out)
    }
}

/// Record a draft as the network said it stands: one opened and not filled, or
/// one the author then published or scheduled. `filled`: this run put some of
/// the post into it.
pub(super) fn settle_found(folder: &Path, records: &Records, channel: &ChannelSpec, mut record: CopyRecord, standing: Standing, filled: bool) -> Sent {
    match standing {
        Standing::Published { url } => return adopt(folder, records, channel, record, CopyOutcome::listed(&url)),
        Standing::Scheduled => {
            let draft = record.handoff.get_or_insert_default();
            (draft.scheduled, draft.unread) = (true, false);
            record.state = State::HandedOff;
            record.update_due = false;
        }
        Standing::Draft => record.handoff.get_or_insert_default().unread = false,
        Standing::NotSeen { .. } | Standing::Gone => {
            let outcome = Outcome::left_unread(&mut record, filled);
            return settle(records, record, outcome);
        }
    }
    let draft = record.handoff.clone().unwrap_or_default();
    settle(records, record, Outcome::handed_off(draft))
}

#[cfg(test)]
#[path = "signals_tests.rs"]
pub(crate) mod tests;
