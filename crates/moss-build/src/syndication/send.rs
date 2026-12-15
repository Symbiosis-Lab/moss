//! Sending the copies that are due, after a publish has returned. A failure
//! here never touches the publish: it is already live, and a copy left due is
//! sent by the next run.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::Serialize;

use super::job::{site_icon, CopyJob, Op, PostRef, Previous, SiteRef};
use super::channel::ChannelSpec;
use super::record::{handoffs_to_look_up, Cause, CopyOutcome, CopyRecord, Edit, PublishedPost, Records, State, Stays};
use super::found::{reconcile, Ask, Next};
pub use lines::{render, render_for_app};
use lines::{job_summary, outcome_summary};
use page::Pages;
use super::shape::{idempotency_key, page_url, shape_record, ShapeOptions};
use super::sign_ins::SignIns;
use super::signals::{DraftCheck, PressCheck, ResumeDraft, Standing, StillDraft};
use crate::build::scan::article_bodies::BodiedArticle;
use crate::build::scan::article_map::{ArticleInfo, ArticleMap};
use crate::build::scan::path_collision::{logical_path, on_disk};
use crate::plugins::manager::copies::{Account, CopyCall, CopyChannel};
use crate::plugins::manager::PluginManager;
use crate::plugins::registry::listed_name;

mod lines;
mod page;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures;

/// At most this many new copies per channel per run; the rest stay due. A
/// burst of old posts on someone's timeline cannot be taken back.
pub const PER_RUN: usize = 10;

pub(super) const INTERRUPTED: &str = "the last send stopped before the network answered";

/// What a copy with no `update_copy` carries as its reason: set when the
/// page change is said, cleared by the next one.
pub(super) const CANNOT_EDIT: &str = "the channel cannot edit the copy";

/// What the author is told when a page changed under a copy that stays as posted.
fn stays_posted(record: &CopyRecord) -> Outcome {
    Outcome::AlreadyPosted { url: record.remote.as_ref().map(|r| r.url.clone()).unwrap_or_default() }
}

/// How one attempt on a copy ended.
enum Step {
    Done(Option<Sent>),
    /// The channel exports no `update_copy`: the run stops asking it.
    NoUpdate(Option<Sent>),
    /// The copy on the network is to be replaced: send this record as new.
    Again(CopyRecord),
}

#[cfg(test)]
impl Step {
    fn sent(self) -> Option<Sent> {
        match self {
            Step::Done(s) | Step::NoUpdate(s) => s,
            Step::Again(_) => None,
        }
    }
}

const OTHER_ACCOUNT: &str = "posted from another account. Sign in to that account.";

/// The account each channel is signed in to, asked once per run and only of
/// a channel with a copy to work on. Each answer also updates this computer's
/// sign-in record, so a lapse found while sending shows in settings.
struct Accounts<'a> {
    seen: HashMap<String, Account>,
    sign_ins: Option<&'a SignIns>,
}

impl Accounts<'_> {
    /// `record` tied to its channel's account, or why it waits; see [`bind`].
    async fn check(&mut self, manager: &PluginManager, record: &mut CopyRecord, resume: Option<&ResumeDraft>) -> Result<(), Outcome> {
        if !self.seen.contains_key(&record.channel) {
            let account = manager.copy_account(&record.channel).await;
            if let Some(Err(e)) = self.sign_ins.map(|s| s.record(&record.channel, &account)) {
                log::warn!(target: "syndication", "{}'s sign-in not recorded: {e}", record.channel);
            }
            self.seen.insert(record.channel.clone(), account);
        }
        let account = &self.seen[&record.channel];
        if let Some(selected) = resume {
            match account {
                Account::Unsaid => return Err(Outcome::Held { why: HeldWhy::Failed, reason: "the account for this draft could not be verified".into() }),
                Account::Known { id, .. } if id != &selected.account => return Err(Outcome::Held { why: HeldWhy::OtherAccount, reason: OTHER_ACCOUNT.into() }),
                _ => {}
            }
        }
        bind(record, account)
    }
}

/// Tie `record` to the account its channel is signed in to, or say why it
/// waits: sent from another account, nothing may update, look up or resend
/// it, since the copy is not this account's. A copy never sent, or
/// refused outright, has nothing on the network and goes with the new one.
fn bind(record: &mut CopyRecord, account: &Account) -> Result<(), Outcome> {
    match (account, &record.account) {
        (Account::Unsaid, _) => Ok(()),
        (Account::Unknown(why), _) => Err(Outcome::Held { why: HeldWhy::Failed, reason: format!("which {} account is signed in is unknown ({why})", record.channel) }),
        (Account::SignedOut, _) => Err(Outcome::Held { why: HeldWhy::SignedOut, reason: format!("signed out of {}", record.channel) }),
        (Account::Known { id: now, .. }, Some(sent_from)) if sent_from != now && !record.definite_first() => Err(Outcome::Held { why: HeldWhy::OtherAccount, reason: OTHER_ACCOUNT.into() }),
        (Account::Known { id: now, .. }, _) => {
            record.account = Some(now.clone());
            Ok(())
        }
    }
}

impl Outcome {
    /// A copy left as it was: its send was stopped, or the author skipped it.
    fn not_opened(stopped: bool) -> Self {
        match stopped {
            true => Outcome::Held { why: HeldWhy::Stopped, reason: "publishing was stopped before anything was sent".into() },
            false => Outcome::Held { why: HeldWhy::NotNamed, reason: "skipped before anything was sent".into() },
        }
    }

    pub(super) fn handed_off(h: super::record::Handoff) -> Self {
        if h.unread {
            return Outcome::LeftAsItWas { open_url: h.open_url };
        }
        Outcome::HandedOff { text: h.text, open_url: h.open_url, missing: h.missing, scheduled: h.scheduled }
    }

    /// Leave `record`'s draft unread. What this run `filled` is still in it, so
    /// such a draft is said as saved.
    pub(super) fn left_unread(record: &mut super::record::CopyRecord, filled: bool) -> Self {
        let draft = record.leave_unread();
        Self::handed_off(super::record::Handoff { unread: draft.unread && !filled, ..draft })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// About to call the network.
    Sending,
    /// Its page is in the panel, for the author to finish there.
    Open,
    Posted { url: String },
    Updated { url: String },
    /// The page changed but its copy would not.
    Unchanged,
    /// The page changed and the copy stays as posted: the network cannot
    /// edit it.
    AlreadyPosted { url: String },
    /// The page changed and the copy was deleted on the network.
    Deleted { url: String },
    /// `missing`: what the network's editor did not take (picture addresses, "title").
    /// `scheduled`: the network publishes it later, by itself.
    HandedOff {
        text: String,
        open_url: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        missing: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        scheduled: bool,
    },
    /// A waiting draft moss could not tell was still one, so this run put
    /// nothing in it.
    LeftAsItWas { open_url: Option<String> },
    /// Nothing was posted, or no edit made; a refused first copy waits for a retry of its channel.
    Refused { cause: Cause, reason: String },
    /// Whether a copy exists is unknown; not retried until the author says so.
    Unconfirmed { reason: String },
    /// Left due and sent by a later run. `why` is what a person is told;
    /// `reason` is the detail, for the log and the command line.
    Held { why: HeldWhy, reason: String },
}

/// Why a copy was left for a later run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum HeldWhy {
    /// Its page is not in this publish.
    NotPublished,
    /// Over this run's limit of new copies on the channel.
    OverLimit,
    PageNotAnswering,
    /// Its record could not be written, so nothing was sent.
    NotRecorded,
    /// The channel's plugin failed before answering; the same key makes a
    /// second try safe.
    Failed,
    /// The copy was sent from an account other than the one the channel is
    /// signed in to now.
    OtherAccount,
    /// The channel has no usable session; it waits for someone to sign in.
    SignedOut,
    /// The author stopped the send before this copy's editor held anything.
    Stopped,
    /// The page no longer names the channel, or the author skipped it; it waits for the page to name it again.
    NotNamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Sent {
    pub source_path: String,
    pub channel: String,
    #[serde(flatten)]
    pub outcome: Outcome,
    /// A local write to the copy record or page failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_back: Option<String>,
    /// The draft is in its network's editor and no press was seen: worth one
    /// look now that its page is shut.
    #[serde(skip)]
    pub left: Option<super::found::Left>,
}

pub struct SendOptions<'a> {
    /// The site's public address, for each copy's link to its original.
    pub site_url: &'a str,
    /// Channels whose refused and unconfirmed copies the author asked to try again.
    pub retry: &'a [String],
    pub resume_draft: Option<&'a ResumeDraft>,
    /// Told about each copy as it starts and as it ends, each channel's in order.
    pub emit: &'a (dyn Fn(&Sent) + Sync),
    /// Only this post's copies (by its source file), and only on this channel.
    pub only_source: Option<&'a str>,
    pub only_channel: Option<&'a str>,
    /// New copies per channel this run; [`PER_RUN`] unless the author asked
    /// for the held rest now.
    pub cap: usize,
    /// Fetch each page before posting its copy, so no copy links to a page
    /// that does not answer yet. A host that has its own proof the site is
    /// live says false.
    pub check_pages: bool,
    /// This computer's sign-in records, updated from each channel's answer;
    /// `None` leaves them alone.
    pub sign_ins: Option<&'a SignIns>,
}

impl SendOptions<'_> {
    fn resume_for(&self, record: &CopyRecord) -> Option<&ResumeDraft> {
        self.resume_draft.filter(|r| self.only_source.is_some() && r.channel == record.channel)
    }

    /// The author pressed retry on one post's copy.
    fn pressed(&self, record: &CopyRecord) -> bool {
        self.resume_for(record).is_none() && self.only_source.is_some() && self.retry.contains(&record.channel)
    }

    /// The author pressed retry on one post's posted copy.
    fn presses(&self, record: &CopyRecord) -> bool {
        record.state == State::Posted && self.pressed(record)
    }

    /// What a send does with `record` now. The press rewrites a posted copy
    /// in place, or posts it again where it stays as it is.
    fn op_for(&self, record: &CopyRecord, idempotent: bool, can_update: bool) -> Option<Op> {
        match (self.presses(record), record.stays()) {
            (true, Some(_)) => Some(Op::Publish),
            (true, None) => Some(Op::Update),
            (false, _) if record.state == State::Refused && self.retry.contains(&record.channel) => Some(Op::Publish),
            (false, _) => record.next_op(idempotent, can_update),
        }
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
impl<'a> SendOptions<'a> {
    /// Every copy due, none retried, no page check and no sign-in record.
    pub(crate) fn test(site_url: &'a str, emit: &'a (dyn Fn(&Sent) + Sync)) -> Self {
        Self { site_url, retry: &[], resume_draft: None, emit, only_source: None, only_channel: None, cap: PER_RUN, check_pages: false, sign_ins: None }
    }
}

/// Send the folder's due copies once a publish to `site_url` has landed.
pub async fn after_publish(
    folder: &Path,
    site_url: &str,
    host_ports: &(dyn Fn(&std::sync::Arc<crate::system::folder_session::FolderSession>) -> crate::build::HostPorts + Send + Sync),
    retry: &[String],
    only_source: Option<&str>,
    emit: &(dyn Fn(&Sent) + Sync),
) -> Vec<Sent> {
    let sign_ins = SignIns::app_default();
    let opts = SendOptions { site_url, retry, resume_draft: None, emit, only_source, only_channel: None, cap: PER_RUN, check_pages: true, sign_ins: sign_ins.as_ref() };
    let folder_str = folder.to_string_lossy();
    // Only the host's plugin manager is wanted, so a standalone session will do.
    after_live(folder, &opts, || host_ports(&crate::system::folder_session::FolderSession::new(folder.to_path_buf())).plugins.get_or_create(&folder_str)).await
}

/// Send the folder's due copies, for a host whose publish is live: the
/// channels load only when a copy is due.
pub async fn after_live(
    folder: &Path,
    opts: &SendOptions<'_>,
    manager: impl FnOnce() -> Result<std::sync::Arc<PluginManager>, String>,
) -> Vec<Sent> {
    let mp = crate::moss_paths::MossPaths::new(folder);
    let records = Records::in_vault(&mp);
    // Checked before the lock, which would otherwise be created in every
    // folder after every publish; a send of one post may plan its first copy.
    if records.all().is_empty() && opts.only_source.is_none() {
        return Vec::new();
    }
    let Some(_turn) = records.turn() else { return Vec::new() };
    if let Some(source) = opts.only_source {
        super::landing::plan_for_post(folder, source, Some(opts.site_url));
        if records.all().is_empty() {
            return Vec::new();
        }
    }
    // The latest build's pages: which post a host asks for, and which channels
    // each post still names. A record that keeps its post answers without them.
    let articles: ArticleMap = match ArticleMap::load(&folder.join(".moss")) {
        Ok(map) => map,
        Err(e) => {
            log::warn!(target: "syndication", "the latest build's pages could not be read ({e}); only copies that keep their post are sent");
            ArticleMap::default()
        }
    };
    let latest = latest_by_uid(&articles);
    if !records.all().iter().any(|r| asked_for(r, post_now(r, &latest), opts)) {
        return Vec::new();
    }
    let manager = match manager() {
        Ok(m) => m,
        Err(e) => {
            log::warn!(target: "syndication", "copies not sent: the channels could not be loaded ({e})");
            return Vec::new();
        }
    };
    send_in_turn(folder, &manager, &articles, opts).await
}

/// Send every due copy in the folder's records, each with the post its record
/// keeps; `articles`, the latest build's, answers for a record that keeps none.
pub async fn send_due(folder: &Path, manager: &PluginManager, articles: &ArticleMap, opts: &SendOptions<'_>) -> Vec<Sent> {
    let Some(_turn) = Records::in_vault(&crate::moss_paths::MossPaths::new(folder)).turn() else { return Vec::new() };
    send_in_turn(folder, manager, articles, opts).await
}

/// [`send_due`] for a caller already holding the folder's turn: a second
/// lock on it from this process would be refused, and nothing sent.
///
/// Each channel sends in its own task, so a copy waiting on a person (a
/// sign-in) holds back only its own channel. The channels that open an editor
/// share one task and open them one after another, in id order; stopping
/// the send opens no more of them and leaves their copies due.
/// The result is post by post, each post's channels in id order; `opts.emit`
/// hears each channel's copies in post order, the channels interleaved.
async fn send_in_turn(folder: &Path, manager: &PluginManager, articles: &ArticleMap, opts: &SendOptions<'_>) -> Vec<Sent> {
    let mp = crate::moss_paths::MossPaths::new(folder);
    let records = Records::in_vault(&mp);
    let choices = super::choose::Choices::in_vault(&mp);
    let channels = manager.copy_channels();
    let by_uid = latest_by_uid(articles);

    let mut due = records.all();
    due.sort_by(|a, b| (&a.url_path, &a.channel).cmp(&(&b.url_path, &b.channel)));
    let config = match crate::build::site_config::read_project_config(&folder.to_string_lossy()) {
        Ok(config) => config,
        Err(e) => { log::warn!(target: "syndication", "copies not sent: {e}"); return Vec::new(); }
    };
    let handoffs = handoffs_to_look_up(&due, opts.cap);
    // A channel with nothing to do takes no turn, so it never waits on another send.
    let mut queues: BTreeMap<String, Vec<(usize, CopyRecord)>> = BTreeMap::new();
    for (place, record) in due.into_iter().enumerate() {
        let work = channels.get(&record.channel).is_some_and(|c| {
            opts.op_for(&record, c.spec.idempotent, true).is_some() || matches!(record.edit(true), Edit::Stays(_)) && record.update_due
        });
        if work && asked_for(&record, post_now(&record, &by_uid), opts) {
            queues.entry(record.channel.clone()).or_default().push((place, record));
        }
    }
    // Said once per send, and only when a copy is about to be sent.
    let icon = site_icon(folder, opts.site_url);
    if icon.is_none() && !queues.is_empty() {
        log::warn!(target: "syndication", "this site has no icon of its own at 256 px or more (assets/favicon.svg, or a PNG of at least 256 px), so channels that show one get none");
    }
    let pages = Pages::read(folder, articles, &by_uid);
    let send = manager.begin_send();
    let run = Run { stop: &send.stop, folder, manager, records: &records, choices: &choices, channels: &channels, by_uid: &by_uid, pages: &pages, config: &config, handoffs: &handoffs, opts, icon };
    let out = std::sync::Mutex::new(Vec::new());
    let push = |place: usize, s: Sent| {
        (opts.emit)(&s);
        out.lock().unwrap_or_else(|e| e.into_inner()).push((place, s));
    };
    let opens_editor = |channel: &str| channels.get(channel).is_some_and(|c| !c.spec.editor.is_empty());
    let (editors, silent): (Vec<_>, Vec<_>) = queues.into_iter().partition(|(channel, _)| opens_editor(channel));
    let editors = async {
        for (channel, queue) in editors {
            run.channel(channel, queue, &push).await;
        }
    };
    futures::future::join(editors, futures::future::join_all(silent.into_iter().map(|(channel, queue)| run.channel(channel, queue, &push)))).await;
    let mut out = out.into_inner().unwrap_or_else(|e| e.into_inner());
    out.sort_by_key(|(place, _)| *place);
    out.into_iter().map(|(_, s)| s).collect()
}

/// What every channel's task in one send reads.
struct Run<'a> {
    /// Cancelled when the author stops the send.
    stop: &'a tokio_util::sync::CancellationToken,
    folder: &'a Path,
    manager: &'a PluginManager,
    records: &'a Records,
    choices: &'a super::choose::Choices,
    channels: &'a BTreeMap<String, CopyChannel>,
    by_uid: &'a HashMap<String, &'a ArticleInfo>,
    pages: &'a Pages<'a>,
    config: &'a crate::config::ConfigFile,
    handoffs: &'a HashSet<(String, String)>,
    opts: &'a SendOptions<'a>,
    /// The site's own icon, offered to every channel's jobs.
    icon: Option<String>,
}

impl Run<'_> {
    /// Send one channel's due copies in post order, each tagged with its
    /// place in the whole send. Under the channel's turn, each record is
    /// read again: another send may have settled it meanwhile.
    async fn channel(&self, channel_id: String, queue: Vec<(usize, CopyRecord)>, push: &(dyn Fn(usize, Sent) + Sync)) {
        let Run { folder, manager, records, choices, channels, by_uid, pages, config, handoffs, opts, .. } = *self;
        let _turn = match records.channel_turn(&channel_id).await {
            Ok(turn) => turn,
            Err(e) => {
                log::warn!(target: "syndication", "copies on {channel_id} not sent: {e}");
                return;
            }
        };
        let queue: Vec<(usize, CopyRecord)> = queue.into_iter().filter_map(|(place, r)| Some((place, records.get(&r.uid, &r.channel)?))).collect();
        let mut sent_here = 0usize;
        let mut accounts = Accounts { seen: HashMap::new(), sign_ins: opts.sign_ins };
        // Whether the channel exports `update_copy`, learned from its first
        // answer and forgotten after this run.
        let mut can_update = true;
        for (place, mut record) in queue {
            let push = |s: Sent| push(place, s);
            let now = post_now(&record, &by_uid);
            if !asked_for(&record, now, opts) {
                continue;
            }
            // A removal runs first, whatever the page names now; a publish of the
            // same page then sends one fresh copy.
            let removing = record.state == State::Removing;
            if removing {
                let uid = record.uid.clone();
                let Some(gone) = super::found::remove(folder, manager, records, record, opts.site_url).await else { continue };
                let Some(fresh) = records.get(&uid, &gone.channel) else { continue };
                push(gone);
                record = fresh;
            }
            let now = post_now(&record, &by_uid);
            // The latest build is the author's latest word: a channel the post no
            // longer names gets nothing more, and its record keeps its history.
            if now.is_some_and(|p| !super::Named::of_post(p, &channels, choices).is_some_and(|n| n.ids().contains(&record.channel))) {
                // Asked about this one post, the channel answers rather than
                // staying silent; a removal has already answered.
                if opts.only_source.is_some() && !removing {
                    push(sent(&record, Outcome::Held { why: HeldWhy::NotNamed, reason: "its page does not name this channel".into() }));
                }
                continue;
            }
            let Some(channel) = channels.get(&record.channel) else { continue };
            let resume = opts.resume_for(&record);
            let op = if let Some(selected) = resume {
                // Reread under this channel's turn. A changed copy must never fall
                // through to ordinary dispatch, which could create a replacement.
                if ResumeDraft::of(&record, channel).as_ref() != Some(selected) {
                    push(sent(&record, Outcome::Held { why: HeldWhy::Failed, reason: "the selected draft has changed".into() }));
                    continue;
                }
                Some(Op::Update)
            } else {
                opts.op_for(&record, channel.spec.idempotent, can_update)
            };
            let Some(op) = op else {
                // The page changed under a copy that stays as posted: said on
                // the run that meets the change, and again only after the next.
                if let (Edit::Stays(_), true) = (record.edit(can_update), record.update_due) {
                    let news = record.stays().is_some() || record.reason.is_none();
                    if record.stays().is_some() { record.update_due = false; } else { record.reason = Some(CANNOT_EDIT.into()); }
                    let outcome = stays_posted(&record);
                    let s = settle(&records, record, outcome);
                    if news || s.write_back.is_some() { push(s); }
                }
                continue;
            };
            // The press would send the words already there: what changed waits for a publish.
            if opts.presses(&record) {
                let site = record.site(opts.site_url);
                let Ok(behind) = pages.behind(&record, site).inspect_err(|reason| push(held(&record, reason.clone()))) else { continue };
                let same = behind.is_some_and(|page| build_job(&record, channel, &page.published.bodied(), &page.shape(config, folder, &record.channel), Op::Update, site, None)
                    .is_ok_and(|(_, hash)| record.hash.as_ref() == Some(&hash)));
                if same {
                    push(held(&record, "the site does not have the page's changes yet".into()));
                    continue;
                }
            }
            if op == Op::Publish && record.state == State::Posted {
                record.start_over();
            }
            // A handed-off copy rests there until the author retries its channel
            // for this one post. A publish of its page (this one post, or a deploy
            // that changed it: `update_due`) rewrites the draft with the page as it
            // is now where it still is one, never through `opts.retry`.
            let retry = opts.retry.contains(&record.channel) && (record.state != State::HandedOff || opts.only_source.is_some());
            let asked = record.update_due || opts.only_source.is_some();
            let reopen = record.state == State::HandedOff && asked;
            let rests = record.state == State::HandedOff && !retry;
            if rests && !reopen && !handoffs.contains(&(record.uid.clone(), record.channel.clone())) {
                continue;
            }
            let stopped = || self.stop.is_cancelled() && !channel.spec.editor.is_empty();
            if stopped() {
                push(sent(&record, Outcome::not_opened(true)));
                continue;
            }
            let account = accounts.check(manager, &mut record, resume).await;
            let other = matches!(account, Err(Outcome::Held { why: HeldWhy::OtherAccount, .. }));
            // An account read error leaves a mismatch alone. Report it once unless resuming a draft.
            if other && record.held_for_account && resume.is_none() { continue; }
            if (other || account.is_ok()) && other != record.held_for_account {
                record.held_for_account = other;
                if let Err(held) = save_before_send(records, &record) {
                    push(sent(&record, held));
                    continue;
                }
            }
            if let Err(held) = account {
                if other || !rests || reopen { push(sent(&record, held)); }
                continue;
            }
            let page_of = |record: &CopyRecord, op: Op| pages.of(record, record.site(opts.site_url), op == Op::Update || record.definite_first());
            let not_published = |record: &CopyRecord| held(record, "its page is not in this publish".into());
            let Ok(page) = page_of(&record, op).inspect_err(|reason| push(held(&record, reason.clone()))) else { continue };
            let Some(mut page) = page else {
                if record.state == State::Sending {
                    record.state = State::Unconfirmed;
                    record.reason = Some(INTERRUPTED.into());
                    push(settle(&records, record, Outcome::Unconfirmed { reason: INTERRUPTED.into() }));
                    continue;
                }
                if op == Op::Publish || opts.only_source.is_some() {
                    push(not_published(&record));
                }
                continue;
            };
            let mut shape = page.shape(config, folder, &record.channel);
            // An uncertain copy is looked up before anything is sent again.
            let (op, still_draft) = if op == Op::Find {
                let found = reconcile(manager, &record, channel, &page.published.bodied(), &shape, opts.site_url).await;
                let ask = Ask { retry, asked, rests, pressed: opts.pressed(&record) };
                match ask.next(&mut record, found, &channel.spec) {
                    Next::Send(op, still_draft) => {
                        // The lookup asks about the copy as it was sent; what goes now is the page's own say.
                        let now = match page_of(&record, op) {
                            Ok(Some(now)) => now,
                            Ok(None) => { push(not_published(&record)); continue; }
                            Err(reason) => { push(held(&record, reason)); continue; }
                        };
                        page = now;
                        shape = page.shape(config, folder, &record.channel);
                        (op, still_draft)
                    }
                    Next::Adopt(outcome) => {
                        push(adopt(folder, &records, &channel.spec, record, outcome));
                        continue;
                    }
                    Next::Settle(outcome) => {
                        push(settle(&records, record, outcome));
                        continue;
                    }
                    Next::Say(outcome) => {
                        push(sent(&record, outcome));
                        continue;
                    }
                    Next::Rest => continue,
                }
            } else {
                (op, None)
            };
            if let (Op::Update, Some(h)) = (op, record.handoff.clone().filter(|h| h.scheduled)) {
                record.update_due = false;
                push(settle(&records, record, Outcome::handed_off(h)));
                continue;
            }
            if stopped() {
                push(sent(&record, Outcome::not_opened(true)));
                continue;
            }
            if op == Op::Publish {
                if sent_here >= opts.cap {
                    push(sent(&record, Outcome::Held { why: HeldWhy::OverLimit, reason: format!("over this run's limit of {} new copies on {}", opts.cap, record.channel) }));
                    continue;
                }
                sent_here += 1;
                if opts.check_pages {
                    let address = page_url(record.site(opts.site_url), &page.published.article.url_path);
                    if !answers(&address).await {
                        sent_here -= 1;
                        push(sent(&record, Outcome::Held { why: HeldWhy::PageNotAnswering, reason: format!("its page does not answer yet at {address}") }));
                        continue;
                    }
                }
            }
            let icon = self.icon.as_deref();
            log::info!(target: "copy", "{} page from {}", listed_name(&record.channel), page.from);
            let published = &page.published;
            let (uid, mark) = (record.uid.clone(), manager.copy_mark());
            let mut step = send_one(folder, manager, &records, record, channel, published, &shape, op, still_draft, opts, icon).await;
            // Again comes only from an Update, and a HandedOff Update only under the
            // per-post retry: one copy the author pressed for, on a page that already
            // answered, so the new-copy cap and the page check do not apply.
            if let Step::Again(fresh) = step {
                manager.page_done(&channel_id, mark);
                step = send_one(folder, manager, &records, fresh, channel, published, &shape, Op::Publish, None, opts, icon).await;
            }
            // A draft left in the editor keeps it: the next editor opens once the person is done there.
            if records.get(&uid, &channel_id).is_none_or(|r| r.state != State::HandedOff) { manager.page_done(&channel_id, mark) }
            can_update &= !matches!(step, Step::NoUpdate(_));
            if let Step::Done(Some(s)) | Step::NoUpdate(Some(s)) = step {
                log::info!(target: "copy", "{} outcome {}", listed_name(&s.channel), outcome_summary(&s.outcome));
                push(s);
            }
        }
    }
}

fn latest_by_uid(articles: &ArticleMap) -> HashMap<String, &ArticleInfo> {
    articles.articles.values().filter_map(|a| Some((a.uid.clone()?, a))).collect()
}

/// A record's post as the author last left it: the latest build's page, else
/// the post the record keeps.
fn post_now<'a>(record: &'a CopyRecord, latest: &HashMap<String, &'a ArticleInfo>) -> Option<&'a ArticleInfo> {
    latest.get(&record.uid).copied().or(record.post.as_ref().map(|p| &p.article))
}

/// Whether `source` is a page of the latest build, in any spelling of it.
pub fn is_a_page(folder: &Path, source: &str) -> bool {
    let map = std::fs::read(crate::moss_paths::MossPaths::new(folder).article_map()).ok().and_then(|b| serde_json::from_slice::<ArticleMap>(&b).ok());
    map.is_some_and(|m| m.articles.values().any(|a| a.source_path == logical_path(source)))
}

/// A host may hand over the disk's spelling of the source; pages are keyed by
/// its logical path.
fn asked_for(record: &CopyRecord, now: Option<&ArticleInfo>, opts: &SendOptions<'_>) -> bool {
    if opts.only_source.is_none() && opts.resume_draft.is_some_and(|draft| draft.channel == record.channel) {
        return false;
    }
    opts.only_source.is_none_or(|s| now.is_some_and(|p| p.source_path == logical_path(s))) && opts.only_channel.is_none_or(|c| c == record.channel)
}

#[allow(clippy::too_many_arguments)]
async fn send_one(
    folder: &Path,
    manager: &PluginManager,
    records: &Records,
    mut record: CopyRecord,
    channel: &CopyChannel,
    published: &PublishedPost,
    shape: &ShapeOptions,
    op: Op,
    still_draft: Option<StillDraft>,
    opts: &SendOptions<'_>,
    icon: Option<&str>,
) -> Step {
    let post = &published.bodied();
    record.source_path.clone_from(&post.source_path);
    record.url_path.clone_from(&post.url_path);
    let check = if op == Op::Update { DraftCheck::of(&record, channel) } else { None };
    // The author may have published what waits in an editor. So moss writes into it
    // only where this run reads it as a draft (the lookup has, or its page will),
    // or where the author never saw it.
    if op == Op::Update && record.state != State::Posted && channel.spec.waits_in_editor(record.form) {
        let opens = record.handoff.as_ref().is_some_and(|h| h.unseen) || (check.is_some() && (opts.resume_for(&record).is_some() || opts.pressed(&record) || !record.handoff.as_ref().is_some_and(|h| h.unread)));
        if !opens && still_draft.is_none() {
            let outcome = Outcome::left_unread(&mut record, false);
            return Step::Done(Some(settle(records, record, outcome)));
        }
    }
    let (job, hash) = match build_job(&record, channel, post, shape, op, record.site(opts.site_url), icon.map(str::to_string)) {
        Ok(j) => j,
        // A copy already on the network keeps its saved record as it is.
        Err(reason) if record.remote.is_some() => return Step::Done(Some(sent(&record, Outcome::Refused { cause: Cause::Content, reason }))),
        Err(reason) => return Step::Done(Some(settle(records, record, Outcome::Refused { cause: Cause::Content, reason }))),
    };
    log::info!(target: "copy", "{} job {}", listed_name(&record.channel), job_summary(&job));
    let before = record.clone();
    let press = opts.presses(&record);
    let had_uncertain_attempt = record.handoff.is_some()
        || matches!(record.state, State::Sending | State::Unconfirmed)
        || (record.state == State::Due && record.form.is_some());
    // The source changed but the copy would not (writing `syndicated:` back
    // is such an edit): nothing to send, nothing to say.
    if op == Op::Update && !press && record.state == State::Posted && record.hash.as_deref() == Some(hash.as_str()) {
        record.update_due = false;
        record.touch();
        return Step::Done(Some(sent(&record, save_before_send(records, &record).err().unwrap_or(Outcome::Unchanged))));
    }

    if let Some(copy) = &job.copy {
        record.form = Some(copy.form);
        record.part_count = (record.remote.is_none() && copy.form == super::channel::Form::Thread).then_some(copy.parts.len());
    }
    // Before the copy begins, so a skip of the page it waits on does not reach it.
    let editor = job.copy.as_ref().is_some_and(|c| channel.spec.editor.contains(&c.form));
    if editor { manager.panel_free().await }
    (opts.emit)(&sent(&record, Outcome::Sending));
    // The record keeps the post the network was last given, not one that never reached it.
    let kept = || Some(Box::new(published.clone()));
    let copying = manager.begin_copy(&record.channel, check, PressCheck::of(&record, channel));
    if op == Op::Publish {
        record.post = kept();
        record.state = State::Sending;
        record.touch();
        if let Err(held) = save_before_send(records, &record) { return Step::Done(Some(sent(&record, held))); }
    }

    let unknown = |mut record: CopyRecord, reason: String| {
        if op == Op::Update {
            return settle(records, record, Outcome::Refused { cause: Cause::Unknown, reason });
        }
        record.state = if channel.spec.idempotent { State::Due } else { State::Unconfirmed };
        record.reason = Some(reason.clone());
        let outcome = if channel.spec.idempotent {
            Outcome::Held { why: HeldWhy::Failed, reason: format!("{reason}; sent again next run with the same key") }
        } else {
            Outcome::Unconfirmed { reason }
        };
        settle(records, record, outcome)
    };

    let call = {
        let mut call = std::pin::pin!(manager.send_copy(&job));
        loop {
            tokio::select! {
                biased;
                answer = &mut call => break answer,
                _ = copying.news() => if copying.found().is_some_and(|s| s.is_out()) {
                    manager.end_hook(&record.channel);
                } else {
                    (opts.emit)(&sent(&record, Outcome::Open));
                },
            }
        }
    };
    // A refused fill leaves the editor with the person, who may still publish what
    // is there: the copy waits on its page, so a press is read and the next one waits.
    if editor && matches!(&call, CopyCall::Answered(r) if !r.success) { copying.page_gone().await }
    let facts = copying.facts();
    copying.missing_into(&mut record);
    // The editor was asked for the recorded draft and the network did not name it:
    // that draft is gone, so this send makes a new one.
    if copying.found() == Some(Standing::Gone) { return again(before); }
    if let Some(standing) = copying.found() {
        let mut found = if facts.filled { CopyRecord { post: kept(), ..record } } else { before };
        if copying.filled_draft().is_some() { found.handoff = Some(copying.name_draft(found.handoff.take().unwrap_or_default())); }
        // The author may publish a draft that stays open unread.
        let left = (facts.shown && !standing.is_out()).then(|| super::found::Left::of(&found)).flatten();
        return Step::Done(Some(Sent { left, ..super::signals::settle_found(folder, records, &channel.spec, found, standing, facts.filled) }));
    }
    let left = |record: &CopyRecord, s: Sent| Sent { left: facts.holds_article().then(|| super::found::Left::of(record)).flatten(), ..s };
    // A plugin refused its page may still name the editor as where its draft waits.
    let answered = matches!(&call, CopyCall::Answered(r) if r.success && r.copy.as_ref().is_some_and(|c| c.handoff.is_none() || !facts.never_opened()));
    if !answered && facts.untouched(editor) {
        return Step::Done(Some(settle(records, before, Outcome::not_opened(copying.stopped()))));
    }
    // Whatever the author left in the editor is a draft, named or not.
    if !answered && facts.shut && facts.filled && record.state != State::Posted {
        let draft = copying.name_draft(super::record::Handoff { unread: false, unseen: facts.unseen, ..record.handoff.clone().unwrap_or_default() });
        record.update_due = false;
        record.state = State::HandedOff;
        record.post = kept();
        record.hash = Some(hash);
        record.handoff = Some(draft.clone());
        record.reason = None;
        return Step::Done(Some(left(&record.clone(), settle(records, record, Outcome::handed_off(draft)))));
    }

    Step::Done(Some(match call {
        CopyCall::Answered(result) if !result.success => {
            let refusal = result.copy.and_then(|c| c.refused);
            let cause = refusal.as_ref().map(|r| r.cause).unwrap_or_default();
            let reason = refusal
                .and_then(|r| r.message)
                .or(result.message)
                .unwrap_or_else(|| "the network refused the copy".into());
            if op == Op::Update && cause == Cause::Locked && record.state == State::Posted {
                if press { return again(record); }
                record.stays = Some(Stays::Locked);
                record.update_due = false;
                let outcome = stays_posted(&record);
                settle(records, record, outcome)
            } else if op != Op::Update && had_uncertain_attempt {
                unknown(record, reason)
            } else {
                if op != Op::Update {
                    record.state = State::Refused;
                    record.discard_attempt();
                }
                settle(records, record, Outcome::Refused { cause, reason })
            }
        }
        CopyCall::Answered(result) => match result.copy {
            // The network no longer has the copy: its link and channel go, unless the author pressed to post it again.
            Some(CopyOutcome { absent: true, .. }) if op == Op::Update => {
                if opts.pressed(&record) { return again(record); }
                if record.state == State::HandedOff {
                    let outcome = Outcome::left_unread(&mut record, facts.filled);
                    return Step::Done(Some(settle(records, record, outcome)));
                }
                super::found::forget(folder, records, record, true)
            }
            Some(CopyOutcome { handoff: Some(handoff), .. }) => {
                let handoff = if handoff.id.is_none() { copying.name_draft(handoff) } else { handoff };
                record.update_due = false;
                record.state = State::HandedOff;
                record.post = kept();
                record.hash = Some(hash);
                record.handoff = Some(handoff.clone());
                record.reason = None;
                left(&record.clone(), settle(records, record, Outcome::handed_off(handoff)))
            }
            Some(CopyOutcome { id: Some(id), url: Some(url), parts, verify, .. }) => {
                record.state = State::Posted;
                record.verify = verify.or(record.verify.take());
                record.remote = Some(super::record::RemoteRef { id, url: url.clone() });
                if op != Op::Update || !parts.is_empty() {
                    record.parts = parts;
                }
                record.hash = Some(hash);
                record.update_due = false;
                record.reason = None;
                record.handoff = None;
                let write_back = write_back(folder, &record.source_path, &url, true).err();
                let outcome = if op == Op::Update { Outcome::Updated { url } } else { Outcome::Posted { url } };
                settle(records, record, outcome).with_page_write(write_back)
            }
            _ => unknown(record, format!("{} answered without the copy's id and address", op.hook())),
        },
        CopyCall::NoExport if op == Op::Update && record.state == State::HandedOff => {
            let said = opts.only_source.is_some() || record.update_due;
            let outcome = Outcome::left_unread(&mut record, false);
            let s = settle(records, record, outcome);
            return Step::NoUpdate((said || s.write_back.is_some()).then_some(s));
        }
        CopyCall::NoExport if op == Op::Update => {
            if press { return again(record); }
            let news = record.reason.is_none();
            record.reason = Some(CANNOT_EDIT.into());
            let outcome = stays_posted(&record);
            return Step::NoUpdate(Some(settle(records, record, outcome)).filter(|s| news || s.write_back.is_some()));
        }
        CopyCall::NoExport if had_uncertain_attempt => unknown(record, "the channel exports no publish_copy".into()),
        CopyCall::NoExport => {
            record.state = State::Refused;
            record.discard_attempt();
            settle(records, record, Outcome::Refused { cause: Cause::Unknown, reason: "the channel exports no publish_copy".into() })
        }
        CopyCall::Unknown(reason) => unknown(record, reason),
    }))
}

/// Replace the copy on the network: the loop sends the record as new.
fn again(mut record: CopyRecord) -> Step {
    record.start_over();
    Step::Again(record)
}

/// Whether a reader elsewhere following `url` gets the page: a few tries,
/// since a publish can land a little before every edge serves it. An onion
/// address is taken on trust, as nothing here can reach one.
async fn answers(url: &str) -> bool {
    if url.split('/').nth(2).is_some_and(|host| host.ends_with(".onion")) {
        return true;
    }
    let Ok(client) = crate::system::proxy_reqwest::build_client(|builder| {
        builder.timeout(std::time::Duration::from_secs(10))
    }) else {
        return true;
    };
    for wait in [0, 2, 5] {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        if client.get(url).send().await.is_ok_and(|r| r.status().is_success()) {
            return true;
        }
    }
    false
}

/// Record a copy the network holds. The caller holds the folder's send turn.
pub(super) fn adopt(folder: &Path, records: &Records, channel: &ChannelSpec, mut record: CopyRecord, outcome: CopyOutcome) -> Sent {
    // The author published it in the network's editor, where a rewrite would go
    // into the live article.
    if channel.waits_in_editor(record.form) {
        record.stays = Some(Stays::Locked);
        record.update_due = false;
    }
    let url = outcome.url.unwrap_or_default();
    record.state = State::Posted;
    record.verify = outcome.verify.or(record.verify.take());
    record.remote = Some(super::record::RemoteRef { id: outcome.id.unwrap_or_default(), url: url.clone() });
    if !outcome.parts.is_empty() {
        record.parts = outcome.parts;
    }
    record.reason = None;
    record.handoff = None;
    let s = settle(records, record, Outcome::Posted { url: url.clone() });
    let error = write_back(folder, &s.source_path, &url, true).err();
    s.with_page_write(error)
}

/// The job for one copy, and the hash of the copy it carries.
pub(super) fn build_job(record: &CopyRecord, channel: &CopyChannel, post: &BodiedArticle<'_>, options: &ShapeOptions, op: Op, site_url: &str, icon: Option<String>) -> Result<(CopyJob, String), String> {
    let copy = match shape_record(post, &channel.spec, site_url, options, record) {
        Ok(copy) => Some(copy),
        // A lookup needs the stable identity even when changed limits prevent
        // this payload from being sent again.
        Err(_) if op == Op::Find => None,
        Err(e) => return Err(e),
    };
    let hash = copy.as_ref().map(|c| c.hash()).unwrap_or_default();
    let job = CopyJob {
        op,
        channel: record.channel.clone(),
        idempotency_key: idempotency_key(&record.uid, &record.channel, record.again),
        site: SiteRef {
            url: site_url.trim_end_matches('/').to_string(),
            name: super::shape::site_name(options, site_url).unwrap_or_else(|| site_url.to_string()),
            icon,
        },
        post: PostRef {
            url: page_url(site_url, &post.url_path),
            source_path: post.source_path.clone(),
            title: post.title.clone(),
            lang: options.lang.clone(),
            date: post.date.clone(),
            tags: post.tags.clone(),
        },
        copy,
        previous: record.remote.clone().or_else(|| record.draft()).map(|copy| Previous { copy, parts: record.parts.clone() }),
        config: HashMap::new(),
    };
    Ok((job, hash))
}

fn save_before_send(records: &Records, record: &CopyRecord) -> Result<(), Outcome> {
    records.save(record).map_err(|e| Outcome::Held {
        why: HeldWhy::NotRecorded, reason: format!("its record could not be written, so nothing was sent ({e})"),
    })
}

impl Sent {
    pub(super) fn with_page_write(mut self, error: Option<String>) -> Self {
        self.write_back = match (self.write_back.take(), error) {
            (Some(first), Some(second)) => Some(format!("{first}; {second}")),
            (first, second) => first.or(second),
        };
        self
    }
}

/// Once a network has answered, a local error cannot undo its result.
pub(super) fn settle(records: &Records, mut record: CopyRecord, outcome: Outcome) -> Sent {
    if let Outcome::Refused { reason, cause } = &outcome {
        (record.reason, record.cause) = (Some(reason.clone()), Some(*cause));
    }
    record.touch();
    let mut s = sent(&record, outcome);
    if let Err(e) = records.save(&record) {
        log::warn!(target: "syndication", "copy record for {} on {} not saved: {e}", record.source_path, record.channel);
        s.write_back = Some("the copy record could not be saved".into());
    }
    s
}

fn sent(record: &CopyRecord, outcome: Outcome) -> Sent {
    Sent { source_path: record.source_path.clone(), channel: record.channel.clone(), outcome, write_back: None, left: None }
}

fn held(record: &CopyRecord, reason: String) -> Sent {
    sent(record, Outcome::Held { why: HeldWhy::NotPublished, reason })
}

/// The one writer of a page's `syndicated:` list: lists `url`, or takes it
/// off, changing only that field.
pub(super) fn write_back(folder: &Path, source_path: &str, url: &str, listed: bool) -> Result<(), String> {
    use moss_core::frontmatter::FieldEdit;
    crate::build::cloud_readiness::rewrite_input(&on_disk(folder, source_path), |bytes| {
        let content = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let mut list: Vec<serde_yaml::Value> = match moss_core::frontmatter::parse(content).frontmatter.get("syndicated") {
            Some(serde_yaml::Value::Sequence(items)) => items.clone(),
            Some(serde_yaml::Value::String(one)) => vec![serde_yaml::Value::String(one.clone())],
            _ => Vec::new(),
        };
        if list.iter().any(|v| v.as_str() == Some(url)) == listed {
            return Ok(None);
        }
        let edit = if listed {
            list.push(serde_yaml::Value::String(url.to_string()));
            FieldEdit::Set { key: "syndicated".into(), value: serde_yaml::Value::Sequence(list) }
        } else {
            list.retain(|v| v.as_str() != Some(url));
            if list.is_empty() { FieldEdit::Remove { key: "syndicated".into() } } else { FieldEdit::Set { key: "syndicated".into(), value: serde_yaml::Value::Sequence(list) } }
        };
        moss_core::frontmatter::edit_fields(content, &[edit]).map(Some)
    })
    .map(drop)
}

#[cfg(test)]
#[path = "send_account_tests.rs"]
mod account_tests;

#[cfg(test)]
#[path = "send_read_tests.rs"]
mod read_tests;
#[cfg(test)]
#[path = "send_retry_tests.rs"]
mod retry_tests;

#[cfg(test)]
#[path = "send_state_tests.rs"]
mod state_tests;
#[cfg(test)]
#[path = "send_remove_tests.rs"]
mod remove_tests;

#[cfg(test)]
#[path = "send_turn_tests.rs"]
mod turn_tests;

#[cfg(test)]
#[path = "send_load_tests.rs"]
mod load_tests;
#[cfg(test)]
#[path = "send_press_tests.rs"]
mod press_tests;
#[cfg(test)]
#[path = "send_stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn planning_and_send_share_emitted_formula_assets() {
        use super::super::{plan, shape};
        use crate::build::emit::math_png::{email_math_img, emit_math_pngs};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let site = "https://example.org";
        let expected_url = page_url(site, email_math_img("x", false).unwrap().served_path().as_str());
        let js = format!(r#"{{ publish_copy: async function(job) {{
            if (job.pictures.length !== 1 || job.pictures[0].url !== {} ||
                job.pictures[0].alt !== '$x$' || job.included_pictures !== 1 || job.post.lang !== 'zh-Hans')
                throw new Error('formula or saved language differs from preview');
            return {{ success: true, copy: {{ id: 'formula', url: 'https://example.social/formula' }} }};
        }} }}"#, serde_json::to_string(&expected_url).unwrap());
        super::super::test_channel(root, "one", &js);
        let manifest_path = root.join(".moss/plugins/one/manifest.json");
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        manifest["contributes"]["channel"]["syndication"]["images"] = serde_json::json!({"max": 4, "alt": true});
        std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let mp = crate::moss_paths::MossPaths::new(root);
        let doc = crate::build::types::ParsedDocument { content: "$x$".into(), ..Default::default() };
        emit_math_pngs(&[doc], true, &mp.initial_serve_dir(), &mut crate::build::manifest::PendingManifest::new(Default::default())).unwrap();
        std::fs::write(root.join("page.md"), "---\nuid: aa11aa11\nsyndicate: one\n---\n$x$\n").unwrap();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "page.md", "title": "", "content": "$x$", "url_path": "page/", "uid": "aa11aa11", "syndicate": ["one"],
            "html_content": crate::build::markdown::math::render_math("x", false).unwrap()
        }));
        let mut map = ArticleMap::default();
        post.clone().put_in(root, &mut map);
        map.page_languages.insert(post.url_path.clone(), "zh-Hans".into());
        map.page_site_names.insert(post.url_path.clone(), "山居".into());
        std::fs::create_dir_all(mp.article_map().parent().unwrap()).unwrap();
        std::fs::write(mp.article_map(), serde_json::to_vec(&map).unwrap()).unwrap();
        let config = crate::build::site_config::read_project_config(&root.to_string_lossy()).unwrap();
        let channels = super::super::landing::channels(root);
        let records = Records::in_vault(&mp);
        let plans = plan::decide(&plan::PlanInputs {
            folder: root, articles: &map, previously_live: None, edited_sources: &Default::default(),
            channels: &channels, config: &config, site_url: Some(site), choices: &Default::default(),
        }, &records);
        assert_eq!(plans[0].entries[0].action, plan::Action::Due);
        let options = ShapeOptions::new(&config, root, &map, &post, "one", None);
        assert_eq!(options.site_name.as_deref(), Some("山居"));
        let planned = shape::assess(&post.bodied(), &channels["one"].spec, Some(site), &options, &CopyRecord::due("aa11aa11", "one", "page.md", "page/")).unwrap();
        assert_eq!(planned.pictures.len(), 1);
        assert_eq!(planned.pictures[0].url, expected_url);
        plan::apply(plans, &records, Some(site), Some(&map), &Default::default());
        // A subsequent build's language cannot change the saved publication.
        map.page_languages.insert(post.url_path.clone(), "en".into());
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions::test(site, &emit);
        let sent = send_due(root, &manager, &map, &opts).await;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].outcome, Outcome::Posted { url: "https://example.social/formula".into() });
    }

    #[tokio::test]
    async fn a_job_carries_the_site_icon_the_latest_build_served() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        super::super::test_channel(root, "one", "{ publish_copy: async function(job) {
            if (job.site.icon !== 'https://example.org/assets/favicon-512.png') throw new Error('icon: ' + job.site.icon);
            return { success: true, copy: { id: 'x', url: 'https://example.social/x', verify: { site_file: { path: '.well-known/site.standard.publication', body: 'at://p' } } } };
        } }");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(root.join("assets/favicon.svg"), "<svg/>").unwrap();
        let served = crate::moss_paths::MossPaths::new(root).current_ptr().join("assets");
        std::fs::create_dir_all(&served).unwrap();
        std::fs::write(served.join("favicon-512.png"), "png").unwrap();
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        std::fs::write(root.join("page.md"), "---\nuid: aa11aa11\nsyndicate: one\n---\nHello.\n").unwrap();
        let post = PublishedPost::fixture(serde_json::json!({"source_path": "page.md", "title": "", "content": "Hello.", "url_path": "page/", "uid": "aa11aa11", "syndicate": ["one"]}));
        let mut map = ArticleMap::default();
        post.put_in(root, &mut map);
        records.save(&CopyRecord::due("aa11aa11", "one", "page.md", "page/")).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions::test("https://example.org", &emit);
        let sent = send_due(root, &manager, &map, &opts).await;
        assert_eq!(sent[0].outcome, Outcome::Posted { url: "https://example.social/x".into() }, "{:?}", sent[0].outcome);
        let kept = records.get("aa11aa11", "one").unwrap().verify.expect("the record keeps what the channel asked the site to carry");
        assert_eq!(kept.site_file.unwrap().body, "at://p");
    }

    #[tokio::test]
    async fn only_definitively_failed_first_publications_discard_their_form() {
        use super::super::channel::{ChannelSpec, Form};
        struct Case { name: &'static str, js: &'static str, op: Op, uncertain: bool, state: State, form: Option<Form> }
        for Case { name, js, op, uncertain, state: expected_state, form: expected_form } in [
            Case { name: "missing export", js: "{}", op: Op::Publish, uncertain: false, state: State::Refused, form: None },
            Case { name: "first refusal", js: "{ publish_copy: async function () { return { success: false }; } }", op: Op::Publish, uncertain: false, state: State::Refused, form: None },
            Case { name: "lost answer", js: "{ publish_copy: async function () { throw new Error('lost answer'); } }", op: Op::Publish, uncertain: false, state: State::Unconfirmed, form: Some(Form::Short) },
            Case { name: "update refusal", js: "{ update_copy: async function () { return { success: false }; } }", op: Op::Update, uncertain: false, state: State::Posted, form: Some(Form::Short) },
            Case { name: "uncertain missing export", js: "{}", op: Op::Publish, uncertain: true, state: State::Unconfirmed, form: Some(Form::Short) },
            Case { name: "uncertain refusal", js: "{ publish_copy: async function () { return { success: false }; } }", op: Op::Publish, uncertain: true, state: State::Unconfirmed, form: Some(Form::Short) },
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            super::super::test_channel(root, "one", js);
            let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
            let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
            let mut record = CopyRecord::due("u", "one", "page.md", "page/");
            if uncertain {
                record.state = State::Unconfirmed;
                record.form = Some(Form::Short);
                record.part_count = Some(1);
            }
            if op == Op::Update {
                record.state = State::Posted;
                record.form = Some(Form::Short);
                record.part_count = Some(1);
                record.remote = Some(super::super::record::RemoteRef { id: "1".into(), url: "https://example.social/1".into() });
                record.update_due = true;
            }
            let channel = CopyChannel { spec: ChannelSpec { forms: vec![Form::Short], max_chars: Some(300), ..Default::default() }, ..Default::default() };
            let post = PublishedPost::fixture(serde_json::json!({"source_path": "page.md", "title": "", "content": "Hello.", "url_path": "page/"}));
            let emit = |_: &Sent| {};
            let opts = SendOptions::test("https://example.org", &emit);
            send_one(root, &manager, &records, record, &channel, &post, &ShapeOptions::default(), op, None, &opts, None).await.sent().unwrap();
            let saved = records.get("u", "one").unwrap();
            assert_eq!(saved.state, expected_state, "{name}");
            assert_eq!(saved.form, expected_form, "{name}");
            assert_eq!(saved.part_count, None, "short copies need no attempted thread count: {name}");
        }
    }

    #[tokio::test]
    async fn old_posted_copies_are_frozen_without_mutating_the_record() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        super::super::test_channel(root, "one", "{ update_copy: async function () { throw new Error('must not send'); } }");
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let mut record = CopyRecord::due("u", "one", "page.md", "page/");
        record.state = State::Posted;
        record.remote = Some(super::super::record::RemoteRef { id: "1".into(), url: "https://example.social/1".into() });
        record.update_due = true;
        records.save(&record).unwrap();
        let before = records.get("u", "one").unwrap();
        let post = PublishedPost::fixture(serde_json::json!({"source_path": "edited.md", "title": "New", "content": "Edited", "url_path": "edited/"}));
        let channel = CopyChannel { spec: super::super::channel::ChannelSpec { forms: vec![super::super::channel::Form::Long], ..Default::default() }, ..Default::default() };
        let emit = |_: &Sent| panic!("a frozen copy cannot send");
        let opts = SendOptions::test("https://example.org", &emit);
        let result = send_one(root, &manager, &records, record, &channel, &post, &ShapeOptions::default(), Op::Update, None, &opts, None).await.sent().unwrap();
        assert!(matches!(result.outcome, Outcome::Refused { reason, .. } if reason.contains("retaining the prior version")));
        assert_eq!(records.get("u", "one").unwrap(), before);
    }

    #[test]
    fn lookup_keeps_the_identity_when_the_original_form_no_longer_fits() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = CopyRecord::due("u", "one", "page.md", "page/");
        record.form = Some(super::super::channel::Form::Short);
        record.part_count = Some(1);
        let channel = CopyChannel { spec: super::super::channel::ChannelSpec { forms: vec![super::super::channel::Form::Short], max_chars: Some(1), ..Default::default() }, ..Default::default() };
        let post = PublishedPost::fixture(serde_json::json!({ "source_path": "page.md", "title": "", "content": "Longer than allowed", "url_path": "page/", "date": null }));
        let (job, _) = build_job(&record, &channel, &post.bodied(), &ShapeOptions::default(), Op::Find, "https://example.org", None).unwrap();
        assert_eq!(job.idempotency_key, idempotency_key("u", "one", 0));
        assert!(job.copy.is_none());
        assert!(build_job(&record, &channel, &post.bodied(), &ShapeOptions::default(), Op::Publish, "https://example.org", None).is_err());
    }

    #[test]
    fn a_job_names_the_site_its_post_lives_on() {
        let record = CopyRecord::due("u", "one", "page.md", "page/");
        let channel = CopyChannel { spec: super::super::channel::ChannelSpec { forms: vec![super::super::channel::Form::Short], max_chars: Some(300), ..Default::default() }, ..Default::default() };
        let post = PublishedPost::fixture(serde_json::json!({ "source_path": "page.md", "title": "", "content": "Hi", "url_path": "page/", "date": null }));
        let (job, _) = build_job(&record, &channel, &post.bodied(), &ShapeOptions::default(), Op::Publish, "https://example.org/", None).unwrap();
        assert_eq!(job.site.url, "https://example.org");
        assert!(job.post.url.starts_with(&job.site.url), "the post's address is built on the same base");
        assert_eq!(job.site.name, "example.org");
        let named = ShapeOptions { site_name: Some("山居".into()), ..Default::default() };
        let (job, _) = build_job(&record, &channel, &post.bodied(), &named, Op::Publish, "https://example.org", None).unwrap();
        assert_eq!(job.site.name, "山居");
        let json = serde_json::to_value(&job).unwrap();
        assert_eq!(json["site"], serde_json::json!({ "url": "https://example.org", "name": "山居" }));
    }

    #[test]
    fn the_desktop_log_never_tells_a_person_to_run_a_command() {
        let sent = [Sent { source_path: "a.md".into(), channel: "linkedin".into(), outcome: Outcome::Refused { cause: Cause::Content, reason: "the draft could not be filled again".into() }, write_back: None, left: None },
            Sent { source_path: "a.md".into(), channel: "bluesky".into(), outcome: Outcome::Unconfirmed { reason: INTERRUPTED.into() }, write_back: None, left: None }];
        let line = render_for_app(&sent);
        assert!(line.contains("the draft could not be filled again") && !line.contains("moss publish"), "{line}");
        assert!(render(&sent).contains("moss publish --retry-copies=linkedin"));
    }

    #[test]
    fn an_unconfirmed_copy_names_what_each_recovery_costs_a_thread() {
        let line = render(&[Sent {
            source_path: "a.md".into(),
            channel: "bluesky".into(),
            outcome: Outcome::Unconfirmed { reason: INTERRUPTED.into() },
            write_back: None,
            left: None,
        }]);
        assert!(line.contains("syndicated: (for a thread, the first post's"), "{line}");
        assert!(line.contains("--retry-copies=bluesky; any part of a thread that did get through is posted a second time"), "{line}");
    }

    #[test]
    fn a_copy_address_is_added_to_syndicated_and_nothing_else_changes() {
        let dir = tempfile::tempdir().unwrap();
        let page = "---\ntitle: A  # kept\nsyndicated:\n  - https://matters.town/a/1\n---\nBody.\n";
        std::fs::write(dir.path().join("a.md"), page).unwrap();
        write_back(dir.path(), "a.md", "https://bsky.app/x/1", true).unwrap();
        write_back(dir.path(), "a.md", "https://bsky.app/x/1", true).unwrap();
        let after = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        assert!(after.starts_with("---\ntitle: A  # kept\n"), "{after}");
        assert_eq!(after.matches("https://bsky.app/x/1").count(), 1);
        assert!(after.contains("https://matters.town/a/1") && after.ends_with("---\nBody.\n"));
    }

    /// While another run holds the folder's turn, a send loads no channel and
    /// touches no copy.
    #[tokio::test]
    async fn a_run_that_finds_the_folder_busy_loads_no_channel_and_sends_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        super::super::test_channel(root, "removes", "{ publish_copy: async function () { return { success: true }; } }");
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let mut r = CopyRecord::due("ab12cd34", "removes", "notes/a.md", "notes/a/");
        r.state = State::Posted;
        r.remote = Some(super::super::record::RemoteRef { id: "r-1".into(), url: "https://example.social/r-1".into() });
        records.save(&r).unwrap();
        let mp = crate::moss_paths::MossPaths::new(root);
        std::fs::create_dir_all(mp.article_map().parent().unwrap()).unwrap();
        std::fs::write(mp.article_map(), serde_json::to_vec(&ArticleMap::default()).unwrap()).unwrap();
        let _held = records.turn().expect("the turn is free");

        let emit = |_: &Sent| {};
        let opts = SendOptions::test("https://example.org", &emit);
        assert!(after_live(root, &opts, || panic!("no channel may load")).await.is_empty());
        assert_eq!(records.get("ab12cd34", "removes"), Some(r), "the copy and its record stay");
    }

    /// A post is asked for by its source file, which the latest build names
    /// (a page renamed since its copy was planned answers to its new name),
    /// and a post no record has loads no channel.
    #[tokio::test]
    async fn a_post_is_asked_for_by_its_source_and_one_without_copies_loads_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        records.save(&CopyRecord::due("aaaa0001", "one", "notes/old.md", "notes/old/")).unwrap();
        let mut articles = ArticleMap::default();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "notes/new.md", "title": "", "content": "Hello.\n", "url_path": "notes/new/", "date": null,
            "uid": "aaaa0001", "syndicate": ["one"]
        }));
        post.put_in(root, &mut articles);
        let mp = crate::moss_paths::MossPaths::new(root);
        std::fs::create_dir_all(mp.article_map().parent().unwrap());
        std::fs::write(mp.article_map(), serde_json::to_vec(&articles).unwrap()).unwrap();
        let emit = |_: &Sent| {};
        let opts = |only_source| SendOptions { only_source, ..SendOptions::test("https://example.org", &emit) };

        assert!(after_live(root, &opts(Some("notes/other.md")), || panic!("no channel may load")).await.is_empty());
        assert!(after_live(root, &opts(Some("notes/old.md")), || panic!("no channel may load")).await.is_empty());
        let loaded = std::sync::atomic::AtomicBool::new(false);
        after_live(root, &opts(Some("notes/new.md")), || {
            loaded.store(true, std::sync::atomic::Ordering::SeqCst);
            Err("no channels here".into())
        })
        .await;
        assert!(loaded.into_inner(), "the renamed post's copy is asked for by its new name");
    }

    /// A host may hand over the name a sync client wrote decomposed; the page
    /// is keyed by its composed spelling.
    #[tokio::test]
    async fn a_post_asked_for_by_its_decomposed_name_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        records.save(&CopyRecord::due("aaaa0001", "one", "notes/caf\u{e9}.md", "notes/cafe/")).unwrap();
        let mut articles = ArticleMap::default();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "notes/caf\u{e9}.md", "title": "", "content": "Hello.\n", "url_path": "notes/cafe/", "date": null,
            "uid": "aaaa0001", "syndicate": ["one"]
        }));
        post.put_in(root, &mut articles);
        let mp = crate::moss_paths::MossPaths::new(root);
        std::fs::create_dir_all(mp.article_map().parent().unwrap());
        std::fs::write(mp.article_map(), serde_json::to_vec(&articles).unwrap()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions { only_source: Some("notes/cafe\u{301}.md"), ..SendOptions::test("https://example.org", &emit) };
        let loaded = std::sync::atomic::AtomicBool::new(false);
        after_live(root, &opts, || {
            loaded.store(true, std::sync::atomic::Ordering::SeqCst);
            Err("no channels here".into())
        })
        .await;
        assert!(loaded.into_inner());
    }

    /// What a host asks for: one post's copy on one channel now, or the held
    /// rest under its own limit.
    #[tokio::test]
    async fn a_host_sends_one_posts_copy_on_one_channel_or_the_rest_under_its_limit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let posts = "{ publish_copy: async function (job) { return { success: true, copy: { id: job.post.url, url: 'https://example.social/' + job.post.source_path } }; } }";
        super::super::test_channel(root, "one", posts);
        super::super::test_channel(root, "two", posts);
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let mut articles = ArticleMap::default();
        let mut bodied = Vec::new();
        for (uid, name) in [("aaaa0001", "a"), ("aaaa0002", "b"), ("aaaa0003", "c")] {
            let (source, url) = (format!("notes/{name}.md"), format!("notes/{name}/"));
            std::fs::create_dir_all(root.join("notes")).unwrap();
            std::fs::write(root.join(&source), "Hello.\n").unwrap();
            for channel in ["one", "two"] {
                let mut r = CopyRecord::due(uid, channel, &source, &url);
                // The address the planner recorded wins over the one the publish reported.
                r.site_url = (name == "b").then(|| "https://notes.example.org".into());
                records.save(&r).unwrap();
            }
            let post = PublishedPost::fixture(serde_json::json!({
                "source_path": source, "title": "", "content": "Hello.\n", "url_path": url, "date": null,
                "uid": uid, "syndicate": ["one", "two"]
            }));
            bodied.push(post);
        }
        PublishedPost::put_all(root, &mut articles, bodied);
        let cache = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());
        let manager = cache.get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = |only_source, only_channel, cap| SendOptions { only_source, only_channel, cap, ..SendOptions::test("https://publish.example.net", &emit) };
        let outcomes = |sent: &[Sent]| sent.iter().map(|s| (s.source_path.clone(), s.channel.clone(), s.outcome.clone())).collect::<Vec<_>>();
        let posted = |path: &str| Outcome::Posted { url: format!("https://example.social/{path}") };

        let one = send_due(root, &manager, &articles, &opts(Some("notes/b.md"), Some("two"), PER_RUN)).await;
        assert_eq!(outcomes(&one), [("notes/b.md".into(), "two".into(), posted("notes/b.md"))]);
        assert_eq!(records.get("aaaa0002", "two").unwrap().remote.unwrap().id, "https://notes.example.org/notes/b/");

        let rest = send_due(root, &manager, &articles, &opts(None, None, 1)).await;
        let got = outcomes(&rest);
        let held = |s: &&(String, String, Outcome)| matches!(&s.2, Outcome::Held { why: HeldWhy::OverLimit, .. });
        assert_eq!(got.iter().filter(|s| matches!(s.2, Outcome::Posted { .. })).count(), 2, "one new copy per channel: {got:?}");
        assert_eq!(got.iter().filter(held).count(), 3, "{got:?}");
        assert_eq!(records.get("aaaa0001", "two").unwrap().remote.unwrap().id, "https://publish.example.net/notes/a/");
    }

    /// A plugin that throws is held for the next run, which its key makes
    /// safe, and says so as a kind a person can be told, with the throw's own
    /// words as the detail.
    #[tokio::test]
    async fn a_channel_whose_plugin_throws_is_held_as_failed_with_its_words() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        super::super::test_channel(root, "keyed", "{ publish_copy: async function () { throw new TypeError('no route'); } }");
        let manifest = root.join(".moss/plugins/keyed/manifest.json");
        let mut m: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
        m["contributes"]["channel"]["syndication"]["idempotent"] = true.into();
        std::fs::write(&manifest, m.to_string()).unwrap();
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::write(root.join("notes/a.md"), "Hello.\n").unwrap();
        Records::in_vault(&crate::moss_paths::MossPaths::new(root)).save(&CopyRecord::due("aaaa0001", "keyed", "notes/a.md", "notes/a/")).unwrap();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "notes/a.md", "title": "", "content": "Hello.\n", "url_path": "notes/a/", "date": null,
            "uid": "aaaa0001", "syndicate": ["keyed"]
        }));
        let mut articles = ArticleMap::default();
        post.put_in(root, &mut articles);
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions::test("https://example.org", &emit);
        let sent = send_due(root, &manager, &articles, &opts).await;
        let Some(Outcome::Held { why, reason }) = sent.last().map(|s| s.outcome.clone()) else { panic!("{sent:?}") };
        assert_eq!(why, HeldWhy::Failed);
        assert!(reason.contains("TypeError: no route") && !reason.contains("Exception"), "{reason}");
    }

    /// The author's latest word decides: a channel the post's `syndicate:` no
    /// longer names is sent nothing, though the post the record keeps named it,
    /// and its record, posted copy included, stays as it was.
    #[tokio::test]
    async fn a_channel_the_post_no_longer_names_is_sent_nothing_and_keeps_its_record() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let posts = "{ publish_copy: async function (job) { return { success: true, copy: { id: job.post.url, url: 'https://example.social/' + job.post.source_path } }; }, update_copy: async function () { return { success: true, copy: { id: 'x', url: 'https://example.social/updated' } }; } }";
        super::super::test_channel(root, "one", posts);
        super::super::test_channel(root, "two", posts);
        std::fs::create_dir_all(root.join("notes")).unwrap();
        let article = |uid: &str, name: &str, syndicate: &[&str]| -> ArticleInfo {
            std::fs::write(root.join(format!("notes/{name}.md")), "Hello.\n").unwrap();
            serde_json::from_value(serde_json::json!({
                "source_path": format!("notes/{name}.md"), "title": "", "content": "Hello.\n", "url_path": format!("notes/{name}/"), "date": null,
                "uid": uid, "syndicate": syndicate
            }))
            .unwrap()
        };
        let mut landed = ArticleMap::default();
        for a in [article("aaaa0001", "a", &["one", "two"]), article("aaaa0002", "b", &["two"])] {
            landed.articles.insert(a.url_path.clone(), a);
        }
        crate::build::scan::article_bodies::give_bodies(root, &mut landed, &[("notes/a/", "Hello.\n", None), ("notes/b/", "Hello.\n", None)]).unwrap();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        for channel in ["one", "two"] {
            let mut r = CopyRecord::due("aaaa0001", channel, "notes/a.md", "notes/a/");
            r.post = Some(Box::new(PublishedPost::new(&landed.articles["notes/a/"], &landed).unwrap()));
            records.save(&r).unwrap();
        }
        let mut posted = CopyRecord::due("aaaa0002", "two", "notes/b.md", "notes/b/");
        posted.state = State::Posted;
        posted.update_due = true;
        posted.remote = Some(super::super::record::RemoteRef { id: "b-1".into(), url: "https://example.social/b-1".into() });
        posted.post = Some(Box::new(PublishedPost::new(&landed.articles["notes/b/"], &landed).unwrap()));
        records.save(&posted).unwrap();

        let mut latest = ArticleMap::default();
        for a in [article("aaaa0001", "a", &["one"]), article("aaaa0002", "b", &[])] {
            latest.articles.insert(a.url_path.clone(), a);
        }
        let cache = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());
        let manager = cache.get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions::test("https://publish.example.net", &emit);
        let sent = send_due(root, &manager, &latest, &opts).await;

        let got: Vec<_> = sent.iter().map(|s| (s.source_path.as_str(), s.channel.as_str(), &s.outcome)).collect();
        assert_eq!(got, [("notes/a.md", "one", &Outcome::Posted { url: "https://example.social/notes/a.md".into() })]);
        assert_eq!(records.get("aaaa0001", "two").unwrap().state, State::Due);
        let kept = records.get("aaaa0002", "two").unwrap();
        assert!(kept.state == State::Posted && kept.update_due && kept.remote.unwrap().id == "b-1");
    }

    /// Records are kept under ids, so a page that names a channel as its
    /// network is called still has its copies sent.
    #[tokio::test]
    async fn a_page_that_names_a_channel_by_its_networks_name_has_its_copies_sent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let posts = "{ publish_copy: async function (job) { return { success: true, copy: { id: job.post.url, url: 'https://example.social/' + job.channel } }; } }";
        super::super::test_channel(root, "one", posts);
        super::super::test_channel_named(root, "xcom", "X", posts);
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::write(root.join("notes/a.md"), "Hello.\n").unwrap();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "notes/a.md", "title": "", "content": "Hello.\n", "url_path": "notes/a/", "date": null, "uid": "aaaa0001", "syndicate": ["x", "one"]
        }));
        let mut landed = ArticleMap::default();
        post.put_in(root, &mut landed);
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        for channel in ["one", "xcom"] {
            let mut r = CopyRecord::due("aaaa0001", channel, "notes/a.md", "notes/a/");
            r.post = Some(Box::new(PublishedPost::new(&landed.articles["notes/a/"], &landed).unwrap()));
            records.save(&r).unwrap();
        }
        let cache = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());
        let manager = cache.get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions::test("https://publish.example.net", &emit);
        let sent = send_due(root, &manager, &landed, &opts).await;

        let got: Vec<_> = sent.iter().filter(|s| s.outcome != Outcome::Sending).map(|s| (s.channel.as_str(), &s.outcome)).collect();
        assert_eq!(got, [
            ("one", &Outcome::Posted { url: "https://example.social/one".into() }),
            ("xcom", &Outcome::Posted { url: "https://example.social/xcom".into() }),
        ]);
    }

    /// Two runs in one folder, the second started once the first has read its
    /// records and is about to post: the second sends nothing, so the copy
    /// goes out once.
    #[tokio::test]
    async fn a_second_run_in_the_folder_sends_nothing_while_the_first_is_sending() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        super::super::test_channel(root, "once", "{ publish_copy: async function () { return { success: true, copy: { id: 'c-1', url: 'https://example.social/c-1' } }; } }");
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::write(root.join("notes/a.md"), "Hello.\n").unwrap();
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        records.save(&CopyRecord::due("aaaa0001", "once", "notes/a.md", "notes/a/")).unwrap();
        let post = PublishedPost::fixture(serde_json::json!({
            "source_path": "notes/a.md", "title": "", "content": "Hello.\n", "url_path": "notes/a/", "date": null,
            "uid": "aaaa0001", "syndicate": ["once"]
        }));
        let mut articles = ArticleMap::default();
        post.put_in(root, &mut articles);
        async fn run(root: &Path, articles: &ArticleMap, emit: &(dyn Fn(&Sent) + Sync)) -> Vec<Sent> {
            let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
            let opts = SendOptions::test("https://example.org", emit);
            send_due(root, &manager, articles, &opts).await
        }
        let posted = |sent: &[Sent]| sent.iter().filter(|s| matches!(s.outcome, Outcome::Posted { .. })).count();

        let second: std::sync::Mutex<Option<Vec<Sent>>> = std::sync::Mutex::new(None);
        let start_second = |s: &Sent| {
            if s.outcome != Outcome::Sending || second.lock().unwrap().is_some() {
                return;
            }
            let quiet = |_: &Sent| {};
            let sent = std::thread::scope(|scope| {
                scope
                    .spawn(|| tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(run(root, &articles, &quiet)))
                    .join()
                    .unwrap()
            });
            *second.lock().unwrap() = Some(sent);
        };
        let first = run(root, &articles, &start_second).await;

        let second = second.into_inner().unwrap().expect("the second run started");
        assert_eq!(posted(&first), 1, "{first:?}");
        assert_eq!(posted(&second), 0, "the second run posted the copy again: {second:?}");
        assert_eq!(records.get("aaaa0001", "once").unwrap().state, State::Posted);
    }

    /// A channel whose lookup answers `state` for every copy, and posts every
    /// new copy as `p-<uid>`.
    fn lookup_channel(root: &Path, state: &str) {
        let js = format!(
            "{{ publish_copy: async function (job) {{ return {{ success: true, copy: {{ id: 'p', url: 'https://social.example.net/p-' + job.post.source_path }} }}; }}, \
             find_copy: async function (job) {{ \
               return '{state}' === 'found' ? {{ success: true, copy: {{ id: 'f', url: 'https://social.example.net/f-' + job.post.source_path }} }} \
                 : '{state}' === 'waiting' ? {{ success: true, copy: {{ handoff: {{ text: '', open_url: 'https://social.example.net/draft', id: 'd-1' }} }} }} \
                 : '{state}' === 'absent' ? {{ success: true, copy: {{ absent: true }} }} \
                 : {{ success: true, copy: null }}; }} }}"
        );
        if root.join(".moss/plugins/social").exists() {
            std::fs::write(root.join(".moss/plugins/social/main.bundle.js"), format!("window.SOCIALPlugin = {js};")).unwrap();
        } else {
            super::super::test_channel(root, "social", &js);
        }
    }

    /// Posts `a0.md`, `a1.md`, … each naming the channel, with a record in
    /// `state` handed off (or last touched) `i` days ago.
    fn lookup_site(root: &Path, states: &[State]) -> (Records, ArticleMap) {
        let records = Records::in_vault(&crate::moss_paths::MossPaths::new(root));
        let mut articles = ArticleMap::default();
        let mut bodied = Vec::new();
        for (i, state) in states.iter().enumerate() {
            let (source, url, uid) = (format!("a{i}.md"), format!("a{i}/"), format!("aaaa000{i}"));
            std::fs::write(root.join(&source), "---\ntitle: A\n---\nBody.\n").unwrap();
            let mut r = CopyRecord::due(&uid, "social", &source, &url);
            r.state = *state;
            r.form = Some(super::super::channel::Form::Short);
            if *state == State::HandedOff {
                r.handoff = Some(super::super::record::Handoff { text: "Body".into(), open_url: Some("https://social.example.net/new".into()), id: None, missing: vec![], scheduled: false, unread: false, unseen: false });
            }
            r.updated_at = (chrono::Utc::now() - chrono::Duration::days(i as i64)).to_rfc3339();
            records.save(&r).unwrap();
            let post = PublishedPost::fixture(serde_json::json!({
                "source_path": source, "title": "A", "content": "Body.\n", "url_path": url, "date": null, "uid": uid, "syndicate": ["social"]
            }));
            bodied.push(post);
        }
        PublishedPost::put_all(root, &mut articles, bodied);
        (records, articles)
    }

    async fn run_lookups(root: &Path, articles: &ArticleMap, retry: &[String], only_source: Option<&str>, cap: usize) -> Vec<Sent> {
        let manager = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned()).get_or_create(&root.to_string_lossy()).unwrap();
        let emit = |_: &Sent| {};
        let opts = SendOptions { retry, only_source, cap, ..SendOptions::test("https://example.org", &emit) };
        send_due(root, &manager, articles, &opts).await.into_iter().filter(|s| s.outcome != Outcome::Sending).collect()
    }

    #[test]
    fn what_the_editor_did_not_take_reaches_the_send_dialog() {
        let answer: super::super::record::Handoff = serde_json::from_value(serde_json::json!({
            "text": "", "open_url": "https://network.example/edit/1", "missing": ["https://example.org/a.png", "title"]
        })).unwrap();
        let said = serde_json::to_value(Outcome::handed_off(answer)).unwrap();
        assert_eq!(said["missing"], serde_json::json!(["https://example.org/a.png", "title"]));
        let older: super::super::record::Handoff = serde_json::from_value(serde_json::json!({ "text": "Post it" })).unwrap();
        assert!(serde_json::to_value(Outcome::handed_off(older)).unwrap().get("missing").is_none(), "a plugin that names nothing adds nothing");
    }

    /// A handed-off copy is looked up whether or not the network keeps a
    /// draft id; only a published copy changes it, and silence, an empty
    /// answer or absence leaves it waiting for the author.
    #[tokio::test]
    async fn a_handed_off_copy_is_adopted_once_found_and_otherwise_waits_quietly() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = lookup_site(root, &[State::HandedOff]);
        for state in ["unknown", "absent", "waiting"] {
            lookup_channel(root, state);
            let before = records.get("aaaa0000", "social").unwrap();
            let out = run_lookups(root, &articles, &[], None, PER_RUN).await;
            let after = records.get("aaaa0000", "social").unwrap();
            assert_eq!(after.state, State::HandedOff, "{state}");
            if state == "waiting" {
                assert!(matches!(&out[..], [Sent { outcome: Outcome::HandedOff { .. }, .. }]), "a new draft is said once: {out:?}");
            } else {
                assert!(out.is_empty(), "{state}: {out:?}");
                assert_eq!(after, before, "{state}");
            }
        }
        assert!(run_lookups(root, &articles, &[], None, PER_RUN).await.is_empty(), "the same draft is not said again");
        let asked = run_lookups(root, &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(matches!(&asked[..], [Sent { outcome: Outcome::LeftAsItWas { .. }, .. }]), "unless its post is asked about: {asked:?}");
        lookup_channel(root, "found");
        let out = run_lookups(root, &articles, &[], None, PER_RUN).await;
        assert_eq!(out[0].outcome, Outcome::Posted { url: "https://social.example.net/f-a0.md".into() });
        assert!(std::fs::read_to_string(root.join("a0.md")).unwrap().contains("f-a0.md"));
    }

    /// Two waiting drafts with ids on one channel whose `find_copy` answers
    /// `find`; `a0.md`'s record is flagged when `a0_changed` (a deploy changed
    /// its page). `publish_copy` throws: a new draft is never made.
    fn waiting_drafts(root: &Path, find: &str, update_copy: bool, a0_changed: bool) -> (Records, ArticleMap) {
        let (records, articles) = lookup_site(root, &[State::HandedOff, State::HandedOff]);
        lookup_channel(root, "waiting");
        let update = if update_copy {
            ", update_copy: async function () { return { success: true, copy: { handoff: { text: 'Updated', open_url: 'https://social.example.net/new', id: 'd-1' } } }; }"
        } else { "" };
        let js = format!("{{ publish_copy: async function () {{ throw new Error('a second draft'); }}, find_copy: async function () {{ return {find}; }}{update} }}");
        std::fs::write(root.join(".moss/plugins/social/main.bundle.js"), format!("window.SOCIALPlugin = {js};")).unwrap();
        for uid in ["aaaa0000", "aaaa0001"] {
            let mut r = records.get(uid, "social").unwrap();
            r.handoff.as_mut().unwrap().id = Some("d-1".into());
            r.update_due = a0_changed && uid == "aaaa0000";
            records.save(&r).unwrap();
        }
        (records, articles)
    }

    /// `waiting_drafts` from before drafts had ids: no handoff carries one, and
    /// `publish_copy` makes the new draft `d-new`.
    fn waiting_without_ids(root: &Path, find: &str) -> (Records, ArticleMap) {
        let (records, articles) = waiting_drafts(root, find, true, false);
        let bundle = root.join(".moss/plugins/social/main.bundle.js");
        let js = std::fs::read_to_string(&bundle).unwrap().replace(
            "throw new Error('a second draft');",
            "return { success: true, copy: { handoff: { text: 'New', open_url: 'https://social.example.net/new', id: 'd-new' } } };",
        );
        std::fs::write(&bundle, js).unwrap();
        for uid in ["aaaa0000", "aaaa0001"] {
            let mut r = records.get(uid, "social").unwrap();
            r.handoff.as_mut().unwrap().id = None;
            records.save(&r).unwrap();
        }
        (records, articles)
    }

    /// A copy handed off with no draft id may be published, so a publish makes
    /// no second one, whether the lookup answers or fails. The author's press
    /// does, and its id is what the next publish rewrites.
    #[tokio::test]
    async fn a_draft_without_an_id_is_made_again_only_by_the_press() {
        for find in [WAITING_NO_ID, "null"] {
            let dir = tempfile::tempdir().unwrap();
            let (records, articles) = waiting_without_ids(dir.path(), find);
            let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
            assert!(matches!(&out[..], [Sent { source_path, outcome: Outcome::LeftAsItWas { open_url: Some(_) }, .. }] if source_path == "a0.md"), "{find}: {out:?}");
            assert!(records.get("aaaa0000", "social").unwrap().draft().is_none(), "{find}");
            let out = run_lookups(dir.path(), &articles, &["social".into()], Some("a0.md"), PER_RUN).await;
            assert!(only_a0_said(&out, "New"), "{find}: {out:?}");
            let a = records.get("aaaa0000", "social").unwrap();
            assert_eq!(a.draft().map(|d| d.id), Some("d-new".into()), "{find}");
            assert!(records.get("aaaa0001", "social").unwrap().draft().is_none(), "{find}: the other draft is left");
            let again = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
            assert!(only_a0_said(&again, "Updated"), "{find}: the next publish rewrites: {again:?}");
        }
    }

    /// A draft the network says is gone, with no id, is not made again.
    #[tokio::test]
    async fn a_page_publish_of_an_idless_absent_draft_makes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_without_ids(dir.path(), "{ success: true, copy: { absent: true } }");
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(matches!(&out[..], [Sent { outcome: Outcome::LeftAsItWas { .. }, .. }]), "still waiting, and said: {out:?}");
        let a = records.get("aaaa0000", "social").unwrap();
        assert!(a.state == State::HandedOff && a.draft().is_none());
    }

    const WAITING_NO_ID: &str = "{ success: true, copy: { handoff: { text: 'Body', open_url: 'https://social.example.net/new' } } }";
    const WAITING: &str = "{ success: true, copy: { handoff: { text: 'Body', open_url: 'https://social.example.net/new', id: 'd-1' } } }";

    fn only_a0_said(out: &[Sent], text: &str) -> bool {
        matches!(out, [Sent { source_path, outcome: Outcome::HandedOff { text: t, open_url: Some(_), .. }, .. }] if source_path == "a0.md" && t == text)
    }

    /// A one-page publish rewrites that post's waiting draft with the page as
    /// it is now, and leaves the other waiting draft alone.
    #[tokio::test]
    async fn a_page_publish_rewrites_its_waiting_draft() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_drafts(dir.path(), WAITING, true, false);
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(only_a0_said(&out, "Updated"), "{out:?}");
        let (a, b) = (records.get("aaaa0000", "social").unwrap(), records.get("aaaa0001", "social").unwrap());
        assert!(a.state == State::HandedOff && a.handoff.as_ref().is_some_and(|h| h.text == "Updated" && h.id.as_deref() == Some("d-1")));
        assert_eq!(b.handoff.as_ref().unwrap().text, "Body");
    }

    /// `waiting_drafts` on a channel that is signed out, and that fails the
    /// test if a copy is made or rewritten.
    fn signed_out_drafts(root: &Path, a0_changed: bool) -> ArticleMap {
        let (_, articles) = waiting_drafts(root, WAITING, true, a0_changed);
        let bundle = root.join(".moss/plugins/social/main.bundle.js");
        let js = std::fs::read_to_string(&bundle).unwrap()
            .replace("return { success: true, copy: { handoff: { text: 'Updated'", "throw new Error('rewritten'); return { success: true, copy: { handoff: { text: 'Updated'")
            .replace("{ publish_copy:", "{ copy_account: async function () { return { success: true, copy: { signed_out: true } }; }, publish_copy:");
        std::fs::write(&bundle, js).unwrap();
        articles
    }

    /// A signed-out channel says so for the draft a page publish would
    /// rewrite, and neither makes nor rewrites a copy.
    #[tokio::test]
    async fn a_page_publish_of_a_draft_on_a_signed_out_channel_says_signed_out() {
        let dir = tempfile::tempdir().unwrap();
        let articles = signed_out_drafts(dir.path(), false);
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(matches!(&out[..], [Sent { source_path, outcome: Outcome::Held { why: HeldWhy::SignedOut, .. }, .. }] if source_path == "a0.md"), "{out:?}");
    }

    /// A draft nothing is rewriting rests without a word, signed out or not.
    #[tokio::test]
    async fn a_resting_draft_on_a_signed_out_channel_stays_silent() {
        let dir = tempfile::tempdir().unwrap();
        let articles = signed_out_drafts(dir.path(), false);
        assert!(run_lookups(dir.path(), &articles, &[], None, PER_RUN).await.is_empty());
    }

    /// A deploy rewrites the drafts of the pages it changed once; pages it did
    /// not change rest, and the same deploy's second send says nothing.
    #[tokio::test]
    async fn a_deploy_rewrites_only_the_drafts_of_changed_pages() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_drafts(dir.path(), WAITING, true, true);
        let out = run_lookups(dir.path(), &articles, &[], None, PER_RUN).await;
        assert!(only_a0_said(&out, "Updated"), "{out:?}");
        assert!(!records.get("aaaa0000", "social").unwrap().update_due);
        let (_, articles) = waiting_drafts(dir.path(), WAITING, true, false);
        assert!(run_lookups(dir.path(), &articles, &[], None, PER_RUN).await.is_empty(), "no page changed: neither update nor publish");
    }

    /// A failed lookup does not leave the draft stale: it is rewritten.
    #[tokio::test]
    async fn a_page_publish_rewrites_a_draft_whose_lookup_failed() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_drafts(dir.path(), "null", true, false);
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(only_a0_said(&out, "Updated"), "{out:?}");
        assert_eq!(records.get("aaaa0000", "social").unwrap().handoff.unwrap().text, "Updated");
    }

    /// A channel installed before `update_copy` existed says the stored draft
    /// again, once and as left, whether its lookup answers or fails; it makes no new one.
    #[tokio::test]
    async fn a_channel_without_update_copy_says_its_draft_again() {
        for find in [WAITING, "null"] {
            let dir = tempfile::tempdir().unwrap();
            let (records, articles) = waiting_drafts(dir.path(), find, false, true);
            let out = run_lookups(dir.path(), &articles, &[], None, PER_RUN).await;
            assert!(matches!(&out[..], [Sent { source_path, outcome: Outcome::LeftAsItWas { open_url: Some(_) }, .. }] if source_path == "a0.md"), "{find}: {out:?}");
            let r = records.get("aaaa0000", "social").unwrap();
            assert!(!r.update_due && r.handoff.unwrap().unread, "{find}");
            assert!(run_lookups(dir.path(), &articles, &[], None, PER_RUN).await.is_empty(), "{find}");
        }
    }

    /// A channel with no `find_copy` at all (LinkedIn) still has its draft
    /// rewritten by a page publish: `update_copy` runs, `publish_copy` never.
    #[tokio::test]
    async fn a_channel_without_find_copy_has_its_draft_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_drafts(dir.path(), "null", true, false);
        let bundle = dir.path().join(".moss/plugins/social/main.bundle.js");
        let js = std::fs::read_to_string(&bundle).unwrap().replace("find_copy: async function () { return null; }, ", "");
        assert!(!js.contains("find_copy"), "{js}");
        std::fs::write(&bundle, js).unwrap();
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(only_a0_said(&out, "Updated"), "{out:?}");
        assert_eq!(records.get("aaaa0000", "social").unwrap().handoff.unwrap().text, "Updated");
    }

    /// A draft the author already published is adopted, never overwritten; one
    /// the author deleted is left, and no new one is made.
    #[tokio::test]
    async fn a_page_publish_never_overwrites_a_published_draft_or_remakes_a_deleted_one() {
        let dir = tempfile::tempdir().unwrap();
        let (records, articles) = waiting_drafts(dir.path(), "{ success: true, copy: { absent: true } }", true, true);
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert!(matches!(&out[..], [Sent { outcome: Outcome::LeftAsItWas { .. }, .. }]), "still waiting, and said: {out:?}");
        assert_eq!(records.get("aaaa0000", "social").unwrap().state, State::HandedOff);
        let (records, articles) = waiting_drafts(dir.path(), "{ success: true, copy: { id: 'f', url: 'https://social.example.net/f' } }", true, true);
        let out = run_lookups(dir.path(), &articles, &[], Some("a0.md"), PER_RUN).await;
        assert_eq!(out[0].outcome, Outcome::Posted { url: "https://social.example.net/f".into() });
        assert_eq!(records.get("aaaa0000", "social").unwrap().state, State::Posted);
    }

    /// Only an explicit absence lets an interrupted send go again: an empty
    /// answer, which an earlier plugin gave for "not found", leaves it held.
    #[tokio::test]
    async fn only_an_explicit_absence_lets_an_uncertain_copy_be_sent_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = lookup_site(root, &[State::Unconfirmed]);
        lookup_channel(root, "unknown");
        let out = run_lookups(root, &articles, &[], None, PER_RUN).await;
        assert!(matches!(&out[..], [Sent { outcome: Outcome::Unconfirmed { .. }, .. }]), "{out:?}");
        assert_eq!(records.get("aaaa0000", "social").unwrap().state, State::Unconfirmed);
        lookup_channel(root, "absent");
        let out = run_lookups(root, &articles, &[], None, PER_RUN).await;
        assert_eq!(out[0].outcome, Outcome::Posted { url: "https://social.example.net/p-a0.md".into() });
    }

    /// One run asks about at most `cap` handed-off copies per channel, the
    /// newest, and none handed off longer ago than the lookup window.
    #[tokio::test]
    async fn a_run_looks_up_a_bounded_number_of_handoffs_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = lookup_site(root, &[State::HandedOff; 6]);
        // Ages run against the order the run walks the records in.
        for i in 0..6 {
            let mut r = records.get(&format!("aaaa000{i}"), "social").unwrap();
            let days = if i == 0 { super::super::record::HANDOFF_LOOKUP_DAYS + 1 } else { 6 - i as i64 };
            r.updated_at = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
            records.save(&r).unwrap();
        }
        lookup_channel(root, "found");
        let adopted = |out: Vec<Sent>| out.into_iter().map(|s| s.source_path).collect::<Vec<_>>();
        assert_eq!(adopted(run_lookups(root, &articles, &[], None, 3).await), ["a3.md", "a4.md", "a5.md"], "the three newest");
        assert_eq!(adopted(run_lookups(root, &articles, &[], None, 3).await), ["a1.md", "a2.md"], "the rest inside the window");
        assert_eq!(records.get("aaaa0000", "social").unwrap().state, State::HandedOff, "never one handed off before the window");
    }

    /// Retrying a channel sends its uncertain copies again and leaves its
    /// handed-off ones as they are; a retry for one post hands that post's
    /// copy off again.
    #[tokio::test]
    async fn a_retry_hands_off_again_only_the_post_it_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (records, articles) = lookup_site(root, &[State::Unconfirmed, State::HandedOff, State::HandedOff]);
        lookup_channel(root, "unknown");
        let handed = [records.get("aaaa0001", "social").unwrap(), records.get("aaaa0002", "social").unwrap()];
        let retry = ["social".to_string()];
        let out = run_lookups(root, &articles, &retry, None, PER_RUN).await;
        assert_eq!(out.iter().map(|s| (s.source_path.as_str(), &s.outcome)).collect::<Vec<_>>(), [("a0.md", &Outcome::Posted { url: "https://social.example.net/p-a0.md".into() })]);
        assert_eq!([records.get("aaaa0001", "social").unwrap(), records.get("aaaa0002", "social").unwrap()], handed);

        let out = run_lookups(root, &articles, &retry, Some("a2.md"), PER_RUN).await;
        assert_eq!(out.iter().map(|s| (s.source_path.as_str(), &s.outcome)).collect::<Vec<_>>(), [("a2.md", &Outcome::Posted { url: "https://social.example.net/p-a2.md".into() })]);
        assert_eq!(records.get("aaaa0001", "social").unwrap(), handed[0]);
    }

    #[test]
    fn a_copy_is_in_the_posts_own_language_else_its_editions() {
        let post = |path: &str, lang: Option<&str>| -> ArticleInfo {
            let mut fm = serde_json::json!({});
            if let Some(l) = lang {
                fm["lang"] = l.into();
            }
            serde_json::from_value(serde_json::json!({
                "source_path": format!("{path}.md"), "title": "", "content": "", "url_path": format!("{path}/"), "frontmatter": fm
            }))
            .unwrap()
        };
        let mut articles = ArticleMap { editions: moss_core::home::Editions::new("zh", ["de/a.md"]), ..Default::default() };
        for path in ["de/a", "notes/a", "a"] {
            articles.articles.insert(format!("{path}/"), post(path, None));
        }
        let dir = tempfile::tempdir().unwrap();
        crate::build::scan::article_bodies::give_bodies(dir.path(), &mut articles, &[("de/a/", "", None), ("notes/a/", "", None), ("a/", "", None)]).unwrap();
        // The pages differ from the stored ones only in language; the body a page names is the same.
        let lang = |p: ArticleInfo| PublishedPost::new(&ArticleInfo { body: articles.articles[&p.url_path].body.clone(), ..p }, &articles).unwrap().lang;
        assert_eq!(lang(post("notes/a", Some("en"))).as_deref(), Some("en"));
        assert_eq!(lang(post("de/a", None)).as_deref(), Some("de"));
        assert_eq!(lang(post("notes/a", None)), None, "a send falls back to the site's");
    }

    #[test]
    fn a_handoff_prints_its_text_and_where_to_paste_it() {
        let s = Sent {
            source_path: "essays/a.md".into(),
            channel: "substack".into(),
            outcome: Outcome::HandedOff { text: "Autumn\n\nhttps://example.org/a/".into(), open_url: Some("https://example.substack.com/publish".into()), missing: vec![], scheduled: false },
            write_back: None,
            left: None,
        };
        let text = render(&[s]);
        assert!(text.contains("ready to paste into substack (https://example.substack.com/publish)"));
        assert!(text.contains("Autumn\n\nhttps://example.org/a/"));
    }

    #[test]
    fn a_draft_on_the_network_says_where_to_publish_it_and_nothing_to_paste() {
        let s = Sent {
            source_path: "essays/a.md".into(),
            channel: "matters".into(),
            outcome: Outcome::HandedOff { text: String::new(), open_url: Some("https://articles.example.net/draft/d-1".into()), missing: vec![], scheduled: false },
            write_back: None,
            left: None,
        };
        assert_eq!(render(std::slice::from_ref(&s)), "essays/a.md — waiting for you to publish it on matters: https://articles.example.net/draft/d-1\n");
        let Outcome::HandedOff { open_url, .. } = s.outcome.clone() else { unreachable!() };
        let unread = Sent { outcome: Outcome::LeftAsItWas { open_url }, ..s };
        assert_eq!(render(&[unread]), "essays/a.md — left as it is on matters, as moss couldn't tell if it's published: https://articles.example.net/draft/d-1\n");
    }
}
