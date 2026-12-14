//! What a channel's lookup of a copy says, and what it lets a send do. After the
//! send, one [`look`] at a draft left in its network's editor, once its page is
//! shut: it can only find the draft published or scheduled; any other answer
//! changes nothing.

use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use super::channel::ChannelSpec;
use super::job::Op;
use super::record::{CopyOutcome, CopyRecord, Handoff, Records, State};
use super::send::{build_job, Outcome, Sent, INTERRUPTED};
use super::shape::ShapeOptions;
use super::signals::{settle_found, DraftCheck, Seen, Standing, StillDraft};
use crate::build::scan::article_bodies::BodiedArticle;
use crate::plugins::manager::copies::{CopyCall, CopyChannel};
use crate::plugins::manager::PluginManager;
use crate::plugins::registry::listed_name;

pub(super) enum Found {
    Copy(CopyOutcome),
    /// A draft on the network, still for the author to publish; a channel
    /// may say so without having asked.
    Waiting(Handoff, Option<StillDraft>),
    /// The network says there is no such copy, so sending is safe.
    Absent,
    /// Anything else: a failed or unrecognised answer, or none.
    Unknown(String),
}

/// Ask the channel's `find_copy` whether the copy of an uncertain send exists.
pub(super) async fn reconcile(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, post: &BodiedArticle<'_>, shape: &ShapeOptions, site_url: &str) -> Found {
    let (job, _) = match build_job(record, channel, post, shape, Op::Find, record.site(site_url), None) {
        Ok(j) => j,
        Err(e) => return Found::Unknown(e),
    };
    answer(manager, record, channel, &job).await
}

async fn answer(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, job: &super::job::CopyJob) -> Found {
    match manager.send_copy(job).await {
        CopyCall::Answered(r) if r.success => match r.copy {
            Some(c) if [&c.id, &c.url, &c.handoff.as_ref().and_then(|h| h.id.clone())].into_iter().flatten().any(|named| record.was(named)) => {
                Found::Unknown("the lookup found the copy before this one".into())
            }
            Some(c @ CopyOutcome { id: Some(_), url: Some(_), .. }) => Found::Copy(c),
            Some(c @ CopyOutcome { handoff: Some(_), .. }) => {
                let said = StillDraft::said(&c, record, channel);
                Found::Waiting(c.handoff.unwrap_or_default(), said)
            }
            Some(CopyOutcome { absent: true, .. }) => Found::Absent,
            _ => Found::Unknown("the lookup did not say whether the copy exists".into()),
        },
        CopyCall::Answered(r) => Found::Unknown(r.message.unwrap_or_else(|| "the lookup failed".into())),
        CopyCall::NoExport => Found::Unknown("this channel cannot look a copy up".into()),
        CopyCall::Unknown(e) => Found::Unknown(e),
    }
}

/// Whether each posted copy of the page at `source` is still on its network,
/// asked when the page opens and before it is published. Only a definite
/// "not found" forgets a copy; any other answer leaves it and its link. A link
/// the author took off the page forgets its copy without asking the network.
pub async fn check_copies(folder: &Path, manager: &PluginManager, source: &str, site_url: &str) -> Vec<Sent> {
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(folder));
    let source = crate::build::scan::path_collision::logical_path(source);
    let Ok(content) = std::fs::read_to_string(crate::build::scan::path_collision::on_disk(folder, &source)) else { return Vec::new() };
    let listed = serde_json::to_value(moss_core::frontmatter::parse(&content).frontmatter.get("syndicated")).ok();
    let listed = crate::build::types::syndicated_urls(listed.as_ref());
    let channels = manager.copy_channels();
    // Looked up without the turn: a send started meanwhile must not be turned away.
    let mut gone = Vec::new();
    for record in records.all().into_iter().filter(|r| r.source_path == source && r.state == State::Posted) {
        let Some(remote) = record.remote.clone() else { continue };
        if !listed.contains(&remote.url) {
            gone.push((record.uid, record.channel, remote));
            continue;
        }
        // Known only by its address, a copy has no id to be looked up by.
        let Some(channel) = channels.get(&record.channel).filter(|_| remote.id != remote.url) else { continue };
        if let Found::Absent = answer(manager, &record, channel, &bare_job(&record, Op::Find, site_url)).await {
            gone.push((record.uid, record.channel, remote));
        }
    }
    if gone.is_empty() { return Vec::new() }
    let Some(_turn) = records.turn() else { return Vec::new() };
    // Only a copy still as it was looked up: a send meanwhile may have changed it.
    gone.into_iter()
        .filter_map(|(uid, channel, remote)| records.get(&uid, &channel).filter(|r| r.state == State::Posted && r.remote.as_ref() == Some(&remote)))
        .map(|record| forget(folder, &records, record, true))
        .collect()
}

/// What the author asked of the copy that was looked up.
pub(super) struct Ask {
    /// Its channel is retried, and it is one a retry reaches.
    pub retry: bool,
    /// Its page was published: this one post, or a deploy that changed it.
    pub asked: bool,
    /// It is handed off and not retried.
    pub rests: bool,
    /// Its channel is retried for this one post.
    pub pressed: bool,
}

/// What a send does after the lookup.
pub(super) enum Next {
    Send(Op, Option<StillDraft>),
    Adopt(CopyOutcome),
    /// Record it as it is now, and say so.
    Settle(Outcome),
    Say(Outcome),
    Rest,
}

impl Ask {
    pub fn next(&self, record: &mut CopyRecord, found: Found, channel: &ChannelSpec) -> Next {
        let Self { retry, asked, rests, pressed } = *self;
        let reopen = record.state == State::HandedOff && asked;
        let in_editor = channel.waits_in_editor(record.form);
        let unreadable = in_editor && !channel.reads_drafts();
        let (scheduled, unread) = record.handoff.as_ref().map_or((false, false), |h| (h.scheduled, h.unread));
        // The press makes a new draft where there is none that moss could read.
        let fresh = pressed && !scheduled && match &found {
            Found::Waiting(h, _) => !h.scheduled && (unreadable || h.id.is_none() && record.draft().is_none()),
            _ => unreadable && record.draft().is_some(),
        };
        match found {
            Found::Copy(outcome) => Next::Adopt(outcome),
            Found::Waiting(..) | Found::Unknown(_) if fresh => {
                record.start_over();
                Next::Send(Op::Publish, None)
            }
            // A retry or a page publish rewrites the draft the network holds,
            // also after an attempt that failed. One in an editor is written
            // into by the id moss recorded before it asked.
            Found::Waiting(found, said) if (retry || asked) && !found.scheduled && (record.draft().is_some() || !in_editor && found.id.is_some()) => {
                let draft = record.handoff.get_or_insert_default();
                if draft.id.is_none() {
                    *draft = found;
                }
                if said.is_some() {
                    (draft.scheduled, draft.unread) = (false, false);
                }
                record.state = State::HandedOff;
                Next::Send(Op::Update, said)
            }
            // A draft still waiting for the author is reported when it
            // first becomes one, and whenever the author asks about its post.
            Found::Waiting(mut handoff, said) => {
                handoff.scheduled |= scheduled && said.is_none();
                handoff.unread = said.is_none() && !handoff.scheduled && (asked || unread);
                if record.handoff.as_ref() == Some(&handoff) && !asked {
                    return Next::Rest;
                }
                record.update_due = false;
                record.state = State::HandedOff;
                record.handoff = Some(handoff.clone());
                record.reason = None;
                Next::Settle(Outcome::handed_off(handoff))
            }
            // A page publish whose lookup fails or finds no draft still reaches it: rewritten
            // when the network gave an id for it, else said again as it stands. A copy
            // without an id may be published, so no second one is made.
            Found::Unknown(_) if reopen && record.draft().is_some() => Next::Send(Op::Update, None),
            Found::Absent | Found::Unknown(_) if reopen && !retry => Next::Settle(Outcome::left_unread(record, false)),
            // A handoff waits for the author whatever the network says,
            // unless they asked for it to be handed off again.
            Found::Absent | Found::Unknown(_) if rests => Next::Rest,
            Found::Absent => {
                record.handoff = None;
                record.discard_attempt();
                record.state = State::Due;
                Next::Send(Op::Publish, None)
            }
            Found::Unknown(_) if retry && record.draft().is_some() => Next::Send(Op::Update, None),
            Found::Unknown(_) if retry => {
                if record.state == State::HandedOff {
                    record.discard_attempt();
                    record.state = State::Due;
                }
                Next::Send(Op::Publish, None)
            }
            Found::Unknown(why) => {
                let interrupted = record.state == State::Sending;
                if interrupted {
                    record.state = State::Unconfirmed;
                    record.reason = Some(INTERRUPTED.into());
                }
                let reason = [record.reason.clone().unwrap_or_default(), why].into_iter().filter(|r| !r.is_empty()).collect::<Vec<_>>().join("; ");
                let said = Outcome::Unconfirmed { reason };
                if interrupted { Next::Settle(said) } else { Next::Say(said) }
            }
        }
    }
}

/// A draft a send left with the author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    uid: String,
    pub channel: String,
    id: String,
}

impl Left {
    /// `None` for a draft moss has no id for.
    pub(super) fn of(record: &CopyRecord) -> Option<Self> {
        let left = Self { uid: record.uid.clone(), channel: record.channel.clone(), id: record.draft()?.id };
        left.waits(record).then_some(left)
    }

    fn waits(&self, record: &CopyRecord) -> bool {
        record.state == State::HandedOff && record.draft().is_some_and(|d| d.id == self.id) && record.handoff.as_ref().is_some_and(|h| !h.scheduled)
    }

    fn record(&self, records: &Records) -> Option<CopyRecord> {
        records.get(&self.uid, &self.channel).filter(|r| self.waits(r))
    }
}

/// Ask `left`'s network how the draft stands, and record it if it is out.
/// `load` opens the draft out of sight and answers with what its editor got.
/// Dropped at any point, it has changed nothing.
pub async fn look<F: Future<Output = Vec<Seen>>>(folder: &Path, manager: &Arc<PluginManager>, left: &Left, site_url: &str, load: impl FnOnce(DraftCheck) -> F) -> Option<Sent> {
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(folder));
    let turn = records.channel_turn(&left.channel).await.ok()?;
    let record = left.record(&records)?;
    let channel = manager.copy_channels().remove(&left.channel)?;
    let (standing, _turn) = match DraftCheck::of(&record, &channel) {
        Some(draft) => (draft.standing(&load(draft.clone()).await), turn),
        None if channel.spec.finds_drafts => {
            // On its own task, so that a look that is dropped keeps the channel's
            // turn until the hook has ended: the engine can't run one twice at once.
            let (manager, left, channel, site_url) = (manager.clone(), left.clone(), channel.clone(), site_url.to_string());
            tokio::spawn(async move { (looked_up(&manager, &record, &channel, &left, &site_url).await, turn) }).await.ok()?
        }
        None => return None,
    };
    log::info!(target: "copy", "{} closed {standing}", listed_name(&left.channel));
    if !standing.is_out() {
        return None;
    }
    // The author may have published, skipped or stopped meanwhile.
    let _folder = records.turn()?;
    Some(settle_found(folder, &records, &channel.spec, left.record(&records)?, standing, false))
}

/// By the draft's id, so the post is read only for its address and title.
async fn looked_up(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, left: &Left, site_url: &str) -> Standing {
    let unknown = Standing::NotSeen { read: 0, named: 0, missing: "answer" };
    let Some(post) = &record.post else { return unknown };
    match reconcile(manager, record, channel, &post.bodied(), &ShapeOptions::default(), site_url).await {
        Found::Copy(copy) => copy.url.map_or(unknown, |url| Standing::Published { url }),
        Found::Waiting(draft, said) if draft.id.as_ref() == Some(&left.id) => {
            if draft.scheduled { Standing::Scheduled } else if said.is_some() { Standing::Draft } else { unknown }
        }
        _ => unknown,
    }
}

#[cfg(test)]
#[path = "found_tests.rs"]
mod tests;

/// The copy is no longer on its network: its link leaves the page and the
/// next send posts a fresh one, if the author names its channel again.
/// `off` turns the channel off for the page, when the author did not ask.
pub(super) fn forget(folder: &Path, records: &Records, mut record: CopyRecord, off: bool) -> Sent {
    let url = record.remote.as_ref().map(|r| r.url.clone()).unwrap_or_default();
    record.start_over();
    let source = record.source_path.clone();
    let s = super::send::settle(records, record, Outcome::Deleted { url: url.clone() })
        .with_page_write(super::send::write_back(folder, &source, &url, false).err());
    if off {
        if let Err(e) = super::choose::set_post(folder, &source, &s.channel, false) {
            log::warn!(target: "syndication", "{} stays on for {source}: {e}", crate::plugins::registry::listed_name(&s.channel));
        }
    }
    s
}

/// Delete a copy the author asked to remove. `None`: the network could not
/// be reached or refused, and the removal waits for the next send.
pub(super) async fn remove(folder: &Path, manager: &PluginManager, records: &Records, record: CopyRecord, site_url: &str) -> Option<Sent> {
    let why = match manager.send_copy(&bare_job(&record, Op::Delete, site_url)).await {
        CopyCall::Answered(r) if r.success => return Some(forget(folder, records, record, false)),
        CopyCall::Answered(r) => r.message.unwrap_or_default(),
        CopyCall::NoExport => "this channel cannot delete a copy".into(),
        CopyCall::Unknown(e) => e,
    };
    log::warn!(target: "syndication", "{} copy not removed yet: {why}", crate::plugins::registry::listed_name(&record.channel));
    None
}

/// A job about a copy already on the network, built from its record alone:
/// a lookup or a delete needs the copy's identity, not the page's words.
pub(super) fn bare_job(record: &CopyRecord, op: Op, site_url: &str) -> super::job::CopyJob {
    let site = record.site(site_url).trim_end_matches('/').to_string();
    super::job::CopyJob {
        op,
        channel: record.channel.clone(),
        idempotency_key: super::shape::idempotency_key(&record.uid, &record.channel, record.again),
        site: super::job::SiteRef { url: site.clone(), name: site.clone(), icon: None },
        post: super::job::PostRef {
            url: super::shape::page_url(&site, &record.url_path),
            source_path: record.source_path.clone(),
            title: record.post.as_ref().map(|p| p.article.title.clone()).unwrap_or_default(),
            lang: None,
            date: None,
            tags: Vec::new(),
        },
        copy: None,
        previous: record.remote.clone().map(|copy| super::job::Previous { copy, parts: record.parts.clone() }),
        config: std::collections::HashMap::new(),
    }
}
