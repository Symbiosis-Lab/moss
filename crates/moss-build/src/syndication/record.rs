//! The record of every copy: one small JSON file per (post, channel) under
//! `.moss/deploy/copies/`.
//!
//! One file per copy: a cloud client's conflict on one shared file drops
//! entries, and a dropped *posted* entry is a repost. They live in the folder
//! so another computer publishing it sees what was posted.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::job::Op;
use crate::build::scan::article_bodies::{digest, BodiedArticle};
use crate::build::scan::article_map::{ArticleInfo, ArticleMap};
use crate::moss_paths::MossPaths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Planned; the next send posts it.
    Due,
    /// Written before the network is called, so an interrupted send leaves a
    /// mark instead of an empty slot.
    Sending,
    Posted,
    /// The network refused before anything was posted. Sent again when the author
    /// retries its channel, or once its page changes.
    Refused,
    /// The latest published page cannot be copied; a fitting edit can resume it.
    Unavailable,
    /// The author set the network to publish the copy later, by itself. Written
    /// as `handed_off`, which an older moss reads with `scheduled: true`.
    #[serde(rename = "handed_off")]
    Scheduled,
    /// A send stopped mid-call, or ended with no answer to read, on a copy that
    /// may be out. Not retried until the author says so; an API copy is looked up.
    Unconfirmed,
    /// The author asked to delete the posted copy. Saved before the network
    /// is called; the next send that reaches it deletes it and forgets it.
    Removing,
}

/// A copy's id and address on its network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RemoteRef {
    pub id: String,
    pub url: String,
}

/// A copy the author posts by hand: the text to paste and where, or the
/// editor's page for the author to finish it there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Handoff {
    /// Empty for a draft on the network, which already holds the copy.
    pub text: String,
    #[serde(default)]
    pub open_url: Option<String>,
    /// The draft's id on the network. Each later send asks the channel's
    /// `find_copy` whether the author has published it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What the network's editor did not take: picture addresses, and "title".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// The plugin's word that the network publishes it later. Read only at
    /// the file's edge: in the code the state says it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scheduled: bool,
}

/// A copy hook's answer, carried in `HookResult.copy`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CopyOutcome {
    /// The copy (a thread's first part).
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    /// A thread's later parts, in order.
    #[serde(default)]
    pub parts: Vec<RemoteRef>,
    #[serde(default)]
    pub handoff: Option<Handoff>,
    /// `find_copy` only: whether the network called the waiting draft still a draft.
    /// It is used to learn that the author published or scheduled it, never to write into it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draft: bool,
    /// `find_copy` or `update_copy`: the network says there is no such copy.
    /// The one answer that lets moss post it again; any other answer without
    /// the copy leaves whether it exists unknown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
    /// `copy_account` only: the account the channel is signed in to, as an
    /// id that stays the same while it is that account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// `copy_account` only: the account as a person knows it (`@ada`), for
    /// display; never compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `copy_account` only: a definite answer that the channel has no usable
    /// session or credential (it was read and holds none, or the service
    /// refused authentication). A refusal with cause `Auth` means the same.
    /// A read that failed or is not available here is a failed call with any
    /// other cause, which leaves the sign-in as it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed_out: bool,
    /// `copy_account` only: nobody is signed in, and a stored credential
    /// sends the copies without a session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_session: bool,
    /// Why the network refused, with `success: false`.
    #[serde(default)]
    pub refused: Option<CopyRefusal>,
    /// What the site should carry so the network can tie the copy back to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<Verification>,
}

impl CopyOutcome {
    /// A copy known only by its address: see [`CopyRecord::stays`].
    pub(super) fn listed(url: &str) -> Self {
        Self { id: Some(url.into()), url: Some(url.into()), ..Default::default() }
    }
}

/// A channel's ask of the site: a link in the head of the copied page and a
/// file under `.well-known/`. Both pass the identity allowlists at build time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Verification {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_link: Option<VerifyLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_file: Option<VerifyFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct VerifyLink {
    pub rel: String,
    pub href: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct VerifyFile {
    pub path: String,
    pub body: String,
}

/// What kind of refusal it was, so a person knows what to do about it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// The credential is missing, wrong or expired.
    Auth,
    /// The network would not take this text or picture.
    Content,
    /// Too many posts for now.
    Rate,
    Network,
    /// An edit the network will not take for this copy (past its edit window
    /// or revision limit), said only on an explicit refusal.
    Locked,
    /// The network's editor left out part of the text, so its draft is cut short.
    Cut,
    /// Also any cause this moss does not know yet, so a newer plugin's answer still parses.
    #[default]
    #[serde(other)]
    Unknown,
}

/// Named for copies: a host exports every type into one TypeScript module,
/// where the plugin registry's `Refusal` already lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CopyRefusal {
    #[serde(default)]
    pub cause: Cause,
    /// The network's own words.
    #[serde(default)]
    pub message: Option<String>,
    /// With `Cause::Cut`: about how many characters the draft lacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<u32>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopyRecord {
    /// The post's note id; with `channel`, the record's identity.
    pub uid: String,
    pub channel: String,
    pub state: State,
    /// The submitted form survives edits and reconciliation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<super::channel::Form>,
    /// Attempted thread length, retained only until remote ids establish it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_count: Option<usize>,
    /// Where the post was when this record last changed. Informational: the
    /// uid is what follows a renamed post.
    pub source_path: String,
    pub url_path: String,
    /// The site's canonical address when the copy was planned, which the copy
    /// links to; absent, the address the publish reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_url: Option<String>,
    /// The post as a publish published it: the one that made this copy due, then
    /// the one the network was last given. An attempt that may have reached the
    /// network is finished with it, and a computer without that publish sends
    /// it; everywhere else a copy carries the live page (`page.rs`). Kept while
    /// the copy has work left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<Box<PublishedPost>>,
    /// The copy on the network (a thread's first part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteRef>,
    /// A thread's later parts, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<RemoteRef>,
    /// The hash of the shaped copy last sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// The post's source changed in a landed publish after this copy was sent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub update_due: bool,
    /// Why the posted copy stays as it is, from the network's own answer.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "known_stays")]
    pub stays: Option<Stays>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What kind of refusal the last one was; read only while `Refused`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<Handoff>,
    /// The account the copy was sent from, for a channel that says which
    /// (`copy_account`). Signed in to another, the channel leaves it alone.
    /// A record from before accounts were kept takes the channel's account
    /// the next time it is worked on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The run has said the copy waits for the account it was sent from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held_for_account: bool,
    /// What the channel asked the site to carry; read on every build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<Verification>,
    /// How many times it was started over; part of the copy's key, or a network
    /// that remembers keys would answer with the post before.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub again: u32,
    /// The copy it was started over from, kept until the new one is out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Box<CopyRecord>>,
    pub updated_at: String,
}

/// Why a posted copy is not rewritten when its page changes; only an
/// explicit press posts it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stays {
    /// The network refused the edit (`Cause::Locked`).
    Locked,
}

/// A record that once said its copy was deleted reads as posted: the next
/// check of its page finds the copy gone and forgets it.
fn known_stays<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Stays>, D::Error> {
    Ok(match Option::<String>::deserialize(d)?.as_deref() { Some("locked") => Some(Stays::Locked), _ => None })
}

/// Whether a copy follows its page: see [`CopyRecord::edit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Current,
    /// The page changed and the copy can be rewritten.
    Due,
    /// The copy stays as posted. A channel without `update_copy` reads as
    /// `Stays::Locked`.
    Stays(Stays),
}

impl CopyRecord {
    /// Why a posted copy is left as it is: the network's own answer, or that
    /// moss knows it only by its address, which is then its id too and gives a
    /// plugin nothing to edit it by.
    pub fn stays(&self) -> Option<Stays> {
        let by_address = self.state == State::Posted && self.remote.as_ref().is_some_and(|r| r.id == r.url);
        self.stays.or(by_address.then_some(Stays::Locked))
    }

    /// The one reader of a copy's standing. `can_update` is whether the
    /// channel exports `update_copy` now; it is read each run and never
    /// stored, so a channel that gains it updates copies it could not edit.
    pub fn edit(&self, can_update: bool) -> Edit {
        match (self.state, self.stays()) {
            (State::Posted, Some(why)) => Edit::Stays(why),
            (State::Posted, None) if !can_update => Edit::Stays(Stays::Locked),
            (State::Posted, None) if self.update_due => Edit::Due,
            _ => Edit::Current,
        }
    }

    /// What a send does with this copy now, if anything.
    pub fn next_op(&self, idempotent: bool, can_update: bool) -> Option<Op> {
        match self.state {
            State::Unconfirmed => Some(Op::Find),
            // An interrupted send goes again where the key makes that safe,
            // and is looked up first everywhere else.
            State::Sending if !idempotent => Some(Op::Find),
            State::Due | State::Sending => Some(Op::Publish),
            State::Posted => (self.edit(can_update) == Edit::Due).then_some(Op::Update),
            State::Scheduled | State::Refused | State::Unavailable => None,
            State::Removing => Some(Op::Delete),
        }
    }

    /// Whether the copy may be out unread, and who can tell. An interrupted send that is safe
    /// to repeat is not in doubt.
    pub(super) fn unsure(&self, spec: &super::channel::ChannelSpec) -> Option<Unsure> {
        match self.state {
            State::Sending | State::Unconfirmed if spec.waits_in_editor(self.form) => Some(Unsure::InEditor),
            State::Unconfirmed if self.handoff.is_some() => Some(Unsure::HandedOver),
            State::Unconfirmed => Some(Unsure::MossLooks),
            State::Sending if !spec.idempotent => Some(Unsure::MossLooks),
            _ => None,
        }
    }

    /// Leave the copy on the network, so the next send posts a new one.
    pub(super) fn start_over(&mut self) {
        let first = self.before.take().unwrap_or_else(|| Box::new(self.clone()));
        (self.before, self.again) = (Some(first), self.again + 1);
        self.state = State::Due;
        self.remote = None;
        self.handoff = None;
        self.update_due = false;
        self.stays = None;
        self.reason = None;
        self.discard_attempt();
    }

    /// A copy nothing of which was posted goes again: the next send makes it from the start.
    pub(super) fn retry(&mut self) {
        self.state = State::Due;
        self.reason = None;
        self.discard_attempt();
    }

    /// Whether the next send posts a second copy, which can still be taken back.
    pub(super) fn second(&self) -> bool {
        self.before.is_some() && self.definite_first()
    }

    /// Go back to the copy it was started over from.
    pub(super) fn take_back(mut self) -> Self {
        if !self.second() { return self; }
        self.before.take().map_or(self, |b| *b)
    }

    /// Whether an id or address is the copy's it was started over from.
    pub(super) fn was(&self, named: &str) -> bool {
        self.before.as_ref().is_some_and(|b| b.remote.iter().chain(&b.draft()).any(|r| r.id == named || r.url == named))
    }

    /// No network copy or uncertain attempt exists, so a newer publish may replace this work.
    pub(super) fn definite_first(&self) -> bool {
        matches!(self.state, State::Due | State::Refused | State::Unavailable)
            && self.remote.is_none() && self.handoff.is_none() && self.form.is_none()
            && self.part_count.is_none() && self.hash.is_none() && self.parts.is_empty()
    }

    /// Cancel only definite work. Remote identity and uncertain side effects survive.
    pub(super) fn make_unavailable(&mut self, reason: &str) -> bool {
        if self.state == State::Unavailable && self.reason.as_deref() == Some(reason) {
            return false;
        }
        if self.definite_first() {
            self.state = State::Unavailable;
        } else if self.state == State::Posted && self.update_due {
            self.update_due = false;
        } else { return false; }
        self.post = None;
        self.reason = Some(reason.to_string());
        self.touch();
        true
    }

    /// A definitive refusal or absent lookup leaves no submitted copy to
    /// preserve, unless the network holds one by id.
    pub(super) fn discard_attempt(&mut self) {
        if self.remote.is_none() {
            self.form = None;
            self.part_count = None;
            self.hash = None;
            self.parts.clear();
            self.handoff = None;
        }
    }

    /// The draft a handed-off copy waits in on its network, which a lookup names.
    pub fn draft(&self) -> Option<RemoteRef> {
        let h = self.handoff.as_ref()?;
        Some(RemoteRef { id: h.id.clone()?, url: h.open_url.clone().unwrap_or_default() })
    }

    /// The site address the copy links to: the one planned, else `reported`.
    pub fn site<'a>(&'a self, reported: &'a str) -> &'a str {
        self.site_url.as_deref().unwrap_or(reported)
    }

    pub fn due(uid: &str, channel: &str, source_path: &str, url_path: &str) -> Self {
        Self {
            uid: uid.to_string(),
            channel: channel.to_string(),
            state: State::Due,
            form: None,
            part_count: None,
            source_path: source_path.to_string(),
            url_path: url_path.to_string(),
            site_url: None,
            post: None,
            remote: None,
            parts: Vec::new(),
            hash: None,
            update_due: false,
            stays: None,
            reason: None,
            handoff: None,
            cause: None,
            account: None,
            held_for_account: false,
            verify: None,
            again: 0,
            before: None,
            updated_at: now(),
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = now();
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// A post as one publish published it, with the language it was published in
/// and its own copy of the text: a record syncs between computers and the
/// object store the article map's bodies live in does not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "PostOnDisk", into = "PostOnDisk")]
pub struct PublishedPost {
    /// Without a `body`: the text is in `content` and `html_content`.
    pub article: ArticleInfo,
    pub content: String,
    pub html_content: Option<String>,
    /// Its rendered language, with authored/edition fallbacks for older maps.
    pub lang: Option<String>,
}

/// The shape a record has always had on disk: the text beside the article's
/// other fields.
#[derive(Serialize, Deserialize)]
struct PostOnDisk {
    article: ArticleOnDisk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lang: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ArticleOnDisk {
    #[serde(flatten)]
    info: ArticleInfo,
    #[serde(default)]
    content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    html_content: Option<String>,
}

impl From<PostOnDisk> for PublishedPost {
    fn from(d: PostOnDisk) -> Self {
        Self { article: d.article.info, content: d.article.content, html_content: d.article.html_content, lang: d.lang }
    }
}

impl From<PublishedPost> for PostOnDisk {
    fn from(p: PublishedPost) -> Self {
        Self { article: ArticleOnDisk { info: p.article, content: p.content, html_content: p.html_content }, lang: p.lang }
    }
}

impl std::ops::Deref for PublishedPost {
    type Target = ArticleInfo;
    fn deref(&self) -> &ArticleInfo {
        &self.article
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
impl PublishedPost {
    /// An article as a test writes it in JSON, `content` and `html_content` beside its other fields.
    pub(crate) fn fixture(json: serde_json::Value) -> Self {
        serde_json::from_value::<ArticleOnDisk>(json).map(|d| Self::from(PostOnDisk { article: d, lang: None })).unwrap()
    }

    /// This post's page and its text, in `map`, its text stored in `folder` as a build stores it.
    pub(crate) fn put_in(self, folder: &std::path::Path, map: &mut ArticleMap) {
        Self::put_all(folder, map, [self]);
    }

    /// These posts' pages and their text, in `map`: stored together, since a second store replaces the first.
    pub(crate) fn put_all(folder: &std::path::Path, map: &mut ArticleMap, posts: impl IntoIterator<Item = Self>) {
        let posts: Vec<Self> = posts.into_iter().collect();
        let texts: Vec<(&str, &str, Option<&str>)> = posts.iter().map(|p| (p.article.url_path.as_str(), p.content.as_str(), p.html_content.as_deref())).collect();
        for p in &posts {
            map.articles.insert(p.article.url_path.clone(), p.article.clone());
        }
        crate::build::scan::article_bodies::give_bodies(folder, map, &texts).unwrap();
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
impl std::ops::DerefMut for PublishedPost {
    fn deref_mut(&mut self) -> &mut ArticleInfo {
        &mut self.article
    }
}

impl PublishedPost {
    /// `article` as `map`, the build it is in, publishes it; its body is read
    /// through `map`, and an error says why it cannot be.
    pub fn new(article: &ArticleInfo, map: &ArticleMap) -> Result<Self, String> {
        let body = map.body_of(article)?;
        let mut info = article.clone();
        info.body = None;
        Ok(Self { article: info, content: body.content, html_content: body.html_content, lang: effective_language(article, Some(map), None).map(|l| l.into_owned()) })
    }

    /// The post with its text, as shaping a copy reads it.
    pub fn bodied(&self) -> BodiedArticle<'_> {
        BodiedArticle::new(&self.article, &self.content, self.html_content.as_deref())
    }

    /// Whether a copy shaped from the page `now` of `map` would be this one's:
    /// the markdown is compared, not its rendering, and its text by digest, so no shard is read when the
    /// map records one.
    pub(crate) fn is_copy_of_now(&self, now: &ArticleInfo, map: &ArticleMap) -> Result<bool, String> {
        let lang = effective_language(now, Some(map), None);
        if !self.same_but_text(now, lang.as_deref()) { return Ok(false); }
        let now_digest = match &now.body {
            Some(body) => body.content_sha.clone(),
            None => digest(&map.body_of(now)?.content),
        };
        Ok(digest(&self.content) == now_digest)
    }

    fn same_but_text(&self, b: &ArticleInfo, lang: Option<&str>) -> bool {
        let a = &self.article;
        let authored = ["title", "description", "cover", "date"];
        self.lang.as_deref() == lang
            && (&a.title, a.untitled, &a.url_path, &a.tags) == (&b.title, b.untitled, &b.url_path, &b.tags)
            && authored.iter().all(|key| a.frontmatter.get(*key) == b.frontmatter.get(*key))
    }
}

/// Authored language, rendered language, edition, then the site's fallback.
pub(super) fn effective_language<'a>(article: &'a ArticleInfo, map: Option<&'a ArticleMap>, fallback: Option<&'a str>) -> Option<std::borrow::Cow<'a, str>> {
    article.frontmatter.get("lang").and_then(|l| l.as_str()).map(std::borrow::Cow::Borrowed)
        .or_else(|| map.and_then(|m| m.page_languages.get(&article.url_path)).map(|l| std::borrow::Cow::Borrowed(l.as_str())))
        .or_else(|| map.map(|m| m.editions.of(&article.url_path)).filter(|l| !l.is_empty()).map(std::borrow::Cow::Owned))
        .or_else(|| fallback.map(std::borrow::Cow::Borrowed))
}

/// Held while one run sends a site's copies; see [`Records::turn`].
pub struct SendTurn(std::fs::File);

/// Unlocked explicitly rather than by closing the file: the kernel keeps the
/// lock while any copy of the descriptor is open, and a child this process
/// forks meanwhile holds one until it execs.
impl Drop for SendTurn {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// The records of one site.
pub struct Records {
    dir: PathBuf,
}

impl Records {
    pub fn in_vault(mp: &MossPaths) -> Self {
        Self { dir: mp.deploy_dir().join("copies") }
    }

    #[cfg(test)]
    pub(crate) fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, uid: &str, channel: &str) -> Result<PathBuf, String> {
        if !plain_id(uid) || !plain_id(channel) {
            return Err(format!("a copy record needs a plain note id and channel id, not {uid:?} / {channel:?}"));
        }
        Ok(self.dir.join(format!("{uid}.{channel}.json")))
    }

    pub fn get(&self, uid: &str, channel: &str) -> Option<CopyRecord> {
        let path = self.path(uid, channel).ok()?;
        read(&path)
    }

    /// [`Self::get`] without waiting on a download: a record still in the
    /// cloud or unreadable is an error; only an absent one is `Ok(None)`.
    pub fn get_no_wait(&self, uid: &str, channel: &str) -> Result<Option<CopyRecord>, String> {
        crate::build::cloud_readiness::read_json_no_wait(&self.path(uid, channel)?)
    }

    /// The channels holding a record for `uid`, sorted. By file name alone: no read, so a record
    /// still in the cloud is never waited on.
    pub fn channels_of(&self, uid: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let prefix = format!("{uid}.");
        let mut out: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|n| n.strip_prefix(&prefix)?.strip_suffix(".json").map(str::to_owned))
            .filter(|c| plain_id(c))
            .collect();
        out.sort();
        out
    }

    /// Every readable record. A file that does not parse is skipped with a
    /// warning rather than treated as absent-and-due, which would repost.
    pub fn all(&self) -> Vec<CopyRecord> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut out: Vec<CopyRecord> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| read(&p))
            .collect();
        out.sort_by(|a, b| (a.channel.as_str(), a.url_path.as_str()).cmp(&(b.channel.as_str(), b.url_path.as_str())));
        out
    }

    /// Whether a record file exists, readable or not. The planner asks this
    /// rather than [`Self::get`], so an unreadable record blocks a repost.
    pub fn exists(&self, uid: &str, channel: &str) -> bool {
        self.path(uid, channel).is_ok_and(|p| p.exists())
    }

    /// This run's turn to send the site's copies, refused while another
    /// run in the folder holds it: two runs working from the same due records
    /// would both post. The turn is an OS lock, so it ends with the process
    /// that took it, however that process ends.
    pub fn turn(&self) -> Result<SendTurn, std::fs::TryLockError> {
        lock(&self.dir.with_extension("lock"))
    }

    /// This run's turn on one channel's copies, waited for while another send
    /// holds it, so two sends never post the same record: whoever holds it
    /// re-reads the channel's records under it. Lock order: a channel turn is
    /// taken before the action panel's turn, never while holding it.
    pub async fn channel_turn(&self, channel: &str) -> Result<SendTurn, String> {
        if !plain_id(channel) {
            return Err(format!("a channel needs a plain id, not {channel:?}"));
        }
        let path = self.dir.with_extension(format!("{channel}.lock"));
        loop {
            match lock(&path) {
                Ok(turn) => return Ok(turn),
                Err(std::fs::TryLockError::WouldBlock) => tokio::time::sleep(CHANNEL_TURN_POLL).await,
                Err(std::fs::TryLockError::Error(e)) => return Err(format!("{} could not be locked ({e})", path.display())),
            }
        }
    }

    /// Settled copies need neither a publication snapshot nor an attempted count.
    pub fn save(&self, record: &CopyRecord) -> Result<(), String> {
        let mut saved = record.clone();
        if saved.state == State::Scheduled { saved.handoff.get_or_insert_default().scheduled = true; }
        if saved.state != State::Refused && saved.next_op(false, true).is_none() { saved.post = None; }
        if saved.remote.is_some() { saved.part_count = None; }
        if saved.state == State::Posted { saved.before = None; }
        let record = &saved;
        let path = self.path(&record.uid, &record.channel)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("create {}: {e}", self.dir.display()))?;
        let json = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
        crate::infra::atomic_write::write_atomic(&path, &json)
    }
}

/// Who can tell whether a copy that may be out is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unsure {
    /// The next send asks the network before it posts.
    MossLooks,
    /// It waits in the network's editor for the author, and only a press sends it again.
    InEditor,
    /// Handed over as text or to a composer, and waiting for the author.
    HandedOver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "at", rename_all = "kebab-case")]
pub enum Rest {
    /// The next publish sends it. `second`: as a second post, which can still be
    /// taken back.
    Goes { second: bool },
    /// It may be out, and the next publish looks before it sends.
    Looks,
    /// On the network, with nothing to send. `since`: when moss last heard of it.
    /// `scheduled`: the network publishes it later.
    Out { url: Option<String>, since: Option<String>, scheduled: bool },
    /// No publish sends it; the author decides. `failed`: nothing was posted.
    /// Otherwise it may be out, and moss can't tell.
    Needs { failed: bool, url: Option<String>, reason: Option<String>, cause: Option<Cause> },
    /// Waiting to be deleted from its network; the author can still keep it.
    Removing { url: String },
}

impl CopyRecord {
    /// How the copy stands while nothing is being sent, the one answer a
    /// channel's mark is drawn from. `edited`: the page changed since its last publish.
    pub fn rest(&self, channel: &super::channel::ChannelSpec, edited: bool) -> Rest {
        let open_url = self.handoff.as_ref().and_then(|h| h.open_url.clone());
        let needs = |failed| Rest::Needs { failed, url: open_url.clone(), reason: self.reason.clone(), cause: self.cause.filter(|_| self.state == State::Refused) };
        let goes = Rest::Goes { second: self.second() };
        match self.state {
            State::Due => goes,
            State::Sending | State::Unconfirmed => match self.unsure(channel) {
                None => goes,
                Some(Unsure::MossLooks) => Rest::Looks,
                Some(Unsure::InEditor | Unsure::HandedOver) => needs(false),
            },
            State::Refused | State::Unavailable if edited && self.definite_first() => goes,
            State::Refused | State::Unavailable => needs(true),
            State::Posted => {
                let stays = self.stays().is_some() || self.reason.as_deref() == Some(super::send::CANNOT_EDIT);
                if !stays && (self.update_due || edited) { return goes; }
                Rest::Out { url: self.remote.as_ref().map(|r| r.url.clone()), since: Some(self.updated_at.clone()), scheduled: false }
            }
            State::Scheduled => Rest::Out { url: open_url, since: Some(self.updated_at.clone()), scheduled: true },
            State::Removing => Rest::Removing { url: self.remote.as_ref().map(|r| r.url.clone()).unwrap_or_default() },
        }
    }
}

pub(super) fn plain_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

const CHANNEL_TURN_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// An OS lock on `path`, which ends with the process however it ends.
fn lock(path: &Path) -> Result<SendTurn, std::fs::TryLockError> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        // allow:raw_write the lock file under .moss/deploy, opened without truncating; its bytes are never read
        .and_then(|()| std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path))
        .map_err(std::fs::TryLockError::Error)
        .and_then(|file| file.try_lock().map(|()| SendTurn(file)))
}

fn read(path: &Path) -> Option<CopyRecord> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<CopyRecord>(&text) {
        // A hand-off moss no longer watches may have been published by hand. One kept over a posted copy
        // (an older update's answer) is that copy still. A text or composer address handed over with no
        // draft behind it rests, looked up, until its page is named; a draft in an editor is made anew.
        Ok(mut r) => {
            if r.state == State::Scheduled && !r.handoff.as_ref().is_some_and(|h| h.scheduled) {
                if r.remote.is_some() {
                    (r.state, r.handoff) = (State::Posted, None);
                } else if r.handoff.as_ref().is_some_and(|h| h.id.is_none()) {
                    r.state = State::Unconfirmed;
                } else {
                    r.state = State::Due;
                    r.discard_attempt();
                }
            }
            Some(r)
        }
        Err(e) => {
            log::warn!(target: "syndication", "copy record {} is unreadable ({e}); its post is not sent again until it is fixed or removed", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cause_this_moss_does_not_know_reads_as_unknown() {
        let cause: Cause = serde_json::from_str("\"some_future_cause\"").unwrap();
        assert_eq!(cause, Cause::Unknown);
        assert_eq!(serde_json::from_str::<Cause>("\"locked\"").unwrap(), Cause::Locked);
    }

    /// Saved by a moss that kept a deleted copy's link: it still loads, as posted.
    #[test]
    fn a_record_saved_as_deleted_reads_as_posted() {
        let mut r = CopyRecord::due("ab12cd34", "c", "a.md", "a/");
        r.stays = Some(Stays::Locked);
        let saved = serde_json::to_string(&r).unwrap();
        assert!(saved.contains("\"stays\":\"locked\""), "{saved}");
        let read = |stays: &str| serde_json::from_str::<CopyRecord>(&saved.replace("\"locked\"", stays)).unwrap().stays;
        assert_eq!(read("\"locked\""), Some(Stays::Locked));
        assert_eq!(read("\"deleted\""), None);
    }

    /// As the previous release wrote them, field for field: a copy handed over as text or to a composer,
    /// with no draft id, loads as resting; one with a draft id loads as due and gets a new draft.
    #[test]
    fn a_record_saved_as_handed_off_reads_as_resting_unless_a_draft_stands_behind_it() {
        let saved = |handoff: serde_json::Value| serde_json::json!({
            "uid": "ab12cd34", "channel": "social", "state": "handed_off", "form": "short", "source_path": "a.md", "url_path": "a/",
            "site_url": "https://example.org", "hash": "h1", "update_due": false, "redrafted": false, "handoff": handoff,
            "held_for_account": false, "updated_at": "2026-01-01T00:00:00+00:00"
        });
        let read = |v: serde_json::Value| {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("copy.json");
            std::fs::write(&path, v.to_string()).unwrap();
            read(&path).expect("a record the previous release wrote still loads")
        };
        let pasted = read(saved(serde_json::json!({ "text": "paste me", "open_url": "https://social.example/new" })));
        assert_eq!((pasted.state, pasted.handoff.is_some(), pasted.next_op(false, true)), (State::Unconfirmed, true, Some(Op::Find)));
        let composer = read(saved(serde_json::json!({ "text": "", "open_url": "https://social.example/compose?text=hi" })));
        assert_eq!(composer.state, State::Unconfirmed, "text empty is no sign of a draft: a composer address carries the words");
        let draft = read(saved(serde_json::json!({ "text": "", "open_url": "https://social.example/edit/7", "id": "7" })));
        assert_eq!(draft.state, State::Due, "a draft in an editor is made anew");
    }

    /// A child forked while the turn is held (an encoder, a plugin host)
    /// carries a copy of its descriptor until it execs, and the kernel keeps
    /// the lock while any copy is open.
    #[test]
    fn a_released_turn_is_free_while_a_copy_of_its_descriptor_is_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::at(dir.path().join("copies"));
        let turn = records.turn().expect("the turn is free");
        let inherited = turn.0.try_clone().unwrap();
        drop(turn);
        assert!(records.turn().is_ok(), "the run that let go of the turn still holds it through the copy");
        drop(inherited);
    }

    #[test]
    fn each_state_says_what_a_send_does_next() {
        let at = |state, update_due, idempotent| {
            let mut r = CopyRecord::due("ab12cd34", "c", "a.md", "a/");
            r.state = state;
            r.update_due = update_due;
            r.next_op(idempotent, true)
        };
        assert_eq!(at(State::Sending, false, true), Some(Op::Publish), "the same key makes a second copy impossible");
        assert_eq!(at(State::Sending, false, false), Some(Op::Find));
        assert_eq!(at(State::Unconfirmed, false, true), Some(Op::Find));
        assert_eq!(at(State::Refused, false, false), None, "only a retry sends it");
        assert_eq!(at(State::Posted, true, false), Some(Op::Update));
        assert_eq!(at(State::Posted, false, false), None);
        assert_eq!(at(State::Scheduled, false, false), None, "a scheduled copy is left to its network");
    }

    /// Planning the same unavailable copy again leaves its record, and its
    /// file, as they were.
    #[test]
    fn an_unavailable_copy_is_not_rewritten_for_the_same_reason() {
        let mut r = CopyRecord::due("ab12cd34", "c", "a.md", "a/");
        assert!(r.make_unavailable("too long"));
        r.updated_at = "then".into();
        assert!(!r.make_unavailable("too long"));
        assert_eq!(r.updated_at, "then");
        assert!(r.make_unavailable("no pictures"), "a new reason is saved");
    }

    #[test]
    fn a_record_round_trips_through_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::at(dir.path().join("copies"));
        let mut r = CopyRecord::due("ab12cd34", "bluesky", "notes/a.md", "notes/a/");
        records.save(&r).unwrap();
        r.state = State::Posted;
        r.remote = Some(RemoteRef { id: "at://x/1".into(), url: "https://bsky.app/x".into() });
        records.save(&r).unwrap();
        assert_eq!(records.get("ab12cd34", "bluesky"), Some(r.clone()));
        assert!(dir.path().join("copies/ab12cd34.bluesky.json").exists());
        assert_eq!(records.all(), vec![r]);
    }

    #[test]
    fn a_record_is_never_named_like_a_sync_copy() {
        let records = Records::at("copies".into());
        for (uid, channel) in [("Letter 2", "bluesky"), ("ab12", "bluesky 2"), (" 2", "bluesky"), ("ab12.x 2", "bluesky")] {
            assert!(records.path(uid, channel).is_err(), "{uid:?} / {channel:?}");
            let mp = MossPaths::new(std::path::Path::new("site"));
            assert!(super::super::choose::record_choice(&mp, uid, channel, None).is_err(), "{uid:?} / {channel:?}");
        }
    }

    #[test]
    fn an_unreadable_record_still_counts_as_existing() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::at(dir.path().to_path_buf());
        std::fs::write(dir.path().join("ab12cd34.mastodon.json"), "{ not json").unwrap();
        assert!(records.get("ab12cd34", "mastodon").is_none());
        assert!(records.exists("ab12cd34", "mastodon"));
    }

    #[test]
    fn ids_that_would_escape_the_folder_are_refused() {
        let records = Records::at(PathBuf::from("/nowhere"));
        assert!(records.save(&CopyRecord::due("../x", "bluesky", "", "")).is_err());
        assert!(records.save(&CopyRecord::due("ab12", "blue/sky", "", "")).is_err());
    }

    fn posted(update_due: bool, stays: Option<Stays>) -> CopyRecord {
        let mut r = CopyRecord::due("ab12cd34", "c", "a.md", "a/");
        r.state = State::Posted;
        r.remote = Some(RemoteRef { id: "1".into(), url: "https://x.example/1".into() });
        r.update_due = update_due;
        r.stays = stays;
        r
    }

    #[test]
    fn a_posted_copy_is_edited_only_when_due_capable_and_not_locked() {
        assert_eq!(posted(true, None).next_op(false, true), Some(Op::Update));
        assert_eq!(posted(true, None).edit(true), Edit::Due);
        assert_eq!(posted(true, None).next_op(false, false), None, "no update_copy export: nothing to send");
        assert_eq!(posted(true, None).edit(false), Edit::Stays(Stays::Locked));
        assert_eq!(posted(true, Some(Stays::Locked)).next_op(false, true), None, "refused before: left as posted");
        assert_eq!(posted(true, Some(Stays::Locked)).edit(true), Edit::Stays(Stays::Locked));
        assert_eq!(posted(false, None).edit(true), Edit::Current);
        let mut listed = posted(true, None);
        listed.remote = Some(RemoteRef { id: "https://x.example/1".into(), url: "https://x.example/1".into() });
        assert_eq!((listed.edit(true), listed.next_op(false, true)), (Edit::Stays(Stays::Locked), None), "known only by its address");
    }

    #[test]
    fn a_channel_that_gains_update_copy_updates_a_copy_it_could_not_edit() {
        let r = posted(true, None);
        assert_eq!(r.next_op(false, false), None);
        assert_eq!(r.next_op(false, true), Some(Op::Update), "the record kept the change; only the capability moved");
    }

    #[test]
    fn an_attempt_holding_a_remote_is_never_discarded() {
        let mut r = CopyRecord::due("ab12cd34", "c", "a.md", "a/");
        r.hash = Some("h".into());
        r.discard_attempt();
        assert!(r.hash.is_none());
        r.remote = Some(RemoteRef { id: "1".into(), url: "u".into() });
        r.hash = Some("h".into());
        r.discard_attempt();
        assert!(r.hash.is_some());
    }
}
