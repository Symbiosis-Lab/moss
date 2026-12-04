//! What a channel's lookup of a copy says, and what it lets a send do.

use super::channel::ChannelSpec;
use super::job::Op;
use super::record::{CopyOutcome, CopyRecord, Handoff, State};
use super::send::{build_job, Outcome, SendOptions, INTERRUPTED};
use super::shape::ShapeOptions;
use super::signals::StillDraft;
use crate::build::scan::article_map::ArticleInfo;
use crate::plugins::manager::copies::{CopyCall, CopyChannel};
use crate::plugins::manager::PluginManager;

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
pub(super) async fn reconcile(manager: &PluginManager, record: &CopyRecord, channel: &CopyChannel, post: &ArticleInfo, shape: &ShapeOptions, opts: &SendOptions<'_>) -> Found {
    let (job, _) = match build_job(record, channel, post, shape, Op::Find, record.site(opts.site_url), None) {
        Ok(j) => j,
        Err(e) => return Found::Unknown(e),
    };
    match manager.send_copy(&job).await {
        CopyCall::Answered(r) if r.success => match r.copy {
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
            Found::Absent | Found::Unknown(_) if reopen && !retry => Next::Settle(Outcome::handed_off(record.leave_unread())),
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
