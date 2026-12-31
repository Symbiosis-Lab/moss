//! What a channel's lookup of a copy says, and what it lets a send do. After the
//! send, [`draft_standing`] asks where a draft left in an editor stands.

use std::path::Path;

use super::job::Op;
use super::record::{CopyOutcome, CopyRecord, Records, State};
use super::send::{build_job, Accounts, Outcome, Sent, INTERRUPTED};
use super::shape::ShapeOptions;
use super::signals::Standing;
use crate::build::scan::article_bodies::BodiedArticle;
use crate::plugins::manager::copies::{CopyCall, CopyChannel};
use crate::plugins::manager::PluginManager;
use crate::plugins::registry::listed_name;

pub(super) enum Found {
    Copy(CopyOutcome),
    /// The network says there is no such copy, so sending is safe.
    Absent,
    /// Anything else: a failed or unrecognised answer, or none.
    Unknown(String),
    /// The channel has no `find_copy`: only the author can tell.
    CannotLook,
}

/// Ask the channel's `find_copy` whether the copy of an uncertain send exists.
pub(super) async fn reconcile(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, post: &BodiedArticle<'_>, shape: &ShapeOptions, site_url: &str) -> Found {
    let (job, _) = match build_job(record, channel, post, shape, Op::Find, record.site(site_url), None) {
        Ok(j) => j,
        Err(e) => return Found::Unknown(e),
    };
    answer(manager, record, &job).await
}

fn names_earlier(c: &CopyOutcome, record: &CopyRecord) -> bool {
    [&c.id, &c.url, &c.handoff.as_ref().and_then(|h| h.id.clone())].into_iter().flatten().any(|named| record.was(named))
}

async fn answer(manager: &PluginManager, record: &CopyRecord, job: &super::job::CopyJob) -> Found {
    match manager.send_copy(job).await {
        CopyCall::Answered(r) if r.success => match r.copy {
            Some(c) if names_earlier(&c, record) => Found::Unknown("the lookup found the copy before this one".into()),
            Some(c @ CopyOutcome { id: Some(_), url: Some(_), .. }) => Found::Copy(c),
            Some(CopyOutcome { absent: true, .. }) => Found::Absent,
            _ => Found::Unknown("the lookup did not say whether the copy exists".into()),
        },
        CopyCall::Answered(r) => Found::Unknown(r.message.unwrap_or_else(|| "the lookup failed".into())),
        CopyCall::NoExport => Found::CannotLook,
        CopyCall::Unknown(e) => Found::Unknown(e),
    }
}

/// Whether each posted copy of the page at `source` is still on its network,
/// asked when the page opens and before it is published. Only a definite
/// "not found" forgets a copy, and only from the account that posted it, since
/// another account never had it; any other answer leaves it and its link. A link
/// the author took off the page forgets its copy without asking the network.
pub async fn check_copies(folder: &Path, manager: &PluginManager, source: &str, site_url: &str) -> Vec<Sent> {
    let records = Records::in_vault(&crate::moss_paths::MossPaths::new(folder));
    let source = crate::build::scan::path_collision::logical_path(source);
    let Ok(content) = std::fs::read_to_string(crate::build::scan::path_collision::on_disk(folder, &source)) else { return Vec::new() };
    let listed = serde_json::to_value(moss_core::frontmatter::parse(&content).frontmatter.get("syndicated")).ok();
    let listed = crate::build::types::syndicated_urls(listed.as_ref());
    let channels = manager.copy_channels();
    // Looked up without the turn: a send started meanwhile must not be turned away.
    let (mut gone, mut accounts) = (Vec::new(), Accounts::default());
    for mut record in records.all().into_iter().filter(|r| r.source_path == source && r.state == State::Posted) {
        let Some(remote) = record.remote.clone() else { continue };
        if !listed.contains(&remote.url) {
            gone.push((record.uid, record.channel, remote));
            continue;
        }
        // Known only by its address, a copy has no id to be looked up by.
        if !channels.contains_key(&record.channel) || remote.id == remote.url { continue }
        let found = answer(manager, &record, &bare_job(&record, Op::Find, site_url)).await;
        if matches!(found, Found::Absent) && accounts.check(manager, &mut record).await.is_ok() {
            gone.push((record.uid, record.channel, remote));
        }
    }
    if gone.is_empty() { return Vec::new() }
    let Ok(_turn) = records.turn() else { return Vec::new() };
    // Only a copy still as it was looked up: a send meanwhile may have changed it.
    gone.into_iter()
        .filter_map(|(uid, channel, remote)| records.get(&uid, &channel).filter(|r| r.state == State::Posted && r.remote.as_ref() == Some(&remote)))
        .map(|record| forget(folder, &records, record, true))
        .collect()
}

/// What a send does after the lookup.
pub(super) enum Next {
    Send(Op),
    Adopt(CopyOutcome),
    /// Record it as it is now, and say so.
    Settle(Outcome),
    Say(Outcome),
    /// A copy handed over outside an editor stays as it is, silently.
    Rest,
}

/// What the lookup of an uncertain copy lets a send do; `retry`: the author
/// asked to try its channel again. `rests`: the copy was handed over outside an
/// editor and its page was not named, so a network that has nothing of it hands
/// nothing over again. `asked`: its page was named.
pub(super) fn next(record: &mut CopyRecord, found: Found, retry: bool, rests: bool, asked: bool) -> Next {
    match found {
        Found::Copy(outcome) => Next::Adopt(outcome),
        // A hand-over waits for the author whatever the network says, said again as it stands where its page is asked about.
        Found::Absent | Found::Unknown(_) | Found::CannotLook if rests && asked => Next::Say(Outcome::handed_off(record.handoff.clone().unwrap_or_default())),
        Found::Absent | Found::Unknown(_) | Found::CannotLook if rests => Next::Rest,
        Found::Absent => {
            record.handoff = None;
            record.discard_attempt();
            record.state = State::Due;
            Next::Send(Op::Publish)
        }
        Found::Unknown(_) | Found::CannotLook if retry => Next::Send(Op::Publish),
        Found::Unknown(_) | Found::CannotLook => {
            let (why, author_looks) = match found {
                Found::Unknown(why) => (why, false),
                _ => ("this channel cannot look a copy up".into(), true),
            };
            let interrupted = record.state == State::Sending;
            if interrupted {
                record.state = State::Unconfirmed;
                record.reason = Some(INTERRUPTED.into());
            }
            let reason = [record.reason.clone().unwrap_or_default(), why].into_iter().filter(|r| !r.is_empty()).collect::<Vec<_>>().join("; ");
            let said = Outcome::Unconfirmed { reason, author_looks };
            if interrupted { Next::Settle(said) } else { Next::Say(said) }
        }
    }
}

/// Where the network says draft `id` stands, by the channel's `find_copy`; `record`
/// names the draft. Never "not published": any answer but a plain one is unknown.
pub(super) async fn draft_standing(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, post: &BodiedArticle<'_>, id: &str, site_url: &str) -> Standing {
    let unknown = Standing::NotSeen { read: 0, named: 0, missing: "answer" };
    let Ok((job, _)) = build_job(record, channel, post, &ShapeOptions::default(), Op::Find, record.site(site_url), None) else { return unknown };
    let (standing, why) = match manager.send_copy(&job).await {
        CopyCall::Answered(r) if r.success => match r.copy {
            Some(c) if names_earlier(&c, record) => (unknown, "failed"),
            Some(CopyOutcome { id: Some(_), url: Some(url), .. }) => (Standing::Published { url }, ""),
            Some(CopyOutcome { handoff: Some(d), draft, .. }) if d.id.as_deref() == Some(id) => {
                if d.scheduled { (Standing::Scheduled, "") } else if draft && channel.spec.finds_drafts { (Standing::Draft, "") } else { (unknown, "no-word") }
            }
            Some(CopyOutcome { handoff: Some(_), .. }) => (unknown, "other-draft"),
            Some(CopyOutcome { absent: true, .. }) => (unknown, "absent"),
            _ => (unknown, "failed"),
        },
        _ => (unknown, "failed"),
    };
    if !why.is_empty() {
        log::info!(target: "copy", "{} look unknown why={why}", listed_name(&record.channel));
    }
    standing
}

/// The copy is no longer on its network: its link leaves the page and the
/// next send posts a fresh one, if the author names its channel again.
/// `off` turns the channel off for the page, when the author did not ask.
pub(super) fn forget(folder: &Path, records: &Records, mut record: CopyRecord, off: bool) -> Sent {
    let url = record.remote.as_ref().map(|r| r.url.clone()).unwrap_or_default();
    record.start_over();
    let source = record.source_path.clone();
    let s = super::send::settle(records, record, Outcome::Deleted { url: url.clone() })
        .with_page_write(super::send::write_back(folder, &source, &url, false).err());
    if off && super::choose::set_post(folder, &source, &s.channel, false).is_err() {
        log::warn!(target: "syndication", "{} stays on: could not update post selection", listed_name(&s.channel));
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
