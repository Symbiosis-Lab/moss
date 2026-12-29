//! What a send answers: one copy's outcome, and why a copy or a whole send went
//! nowhere.

use serde::Serialize;

use crate::syndication::record::{Cause, Handoff};

/// What held a copy back, and the words for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct EditorRefusal {
    pub cause: Cause,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// About to call the network.
    Sending,
    /// Its page is in the panel, for the author to finish there. `refused`: the
    /// network's editor took none of the text, said while the page stays open.
    Open {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refused: Option<EditorRefusal>,
    },
    /// `missing`: what the draft it was published from went without, as in `HandedOff`.
    Posted {
        url: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        missing: Vec<String>,
    },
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
    /// Nothing was posted, or no edit made; a refused first copy waits for a retry of its channel.
    /// `cut`: about how many characters the network's draft lacks, with `Cause::Cut`.
    Refused {
        cause: Cause,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cut: Option<u32>,
    },
    /// Whether a copy exists is unknown; not retried until the author says so.
    /// `author_looks`: moss cannot look it up, because it waits in its network's
    /// editor or its channel has no lookup.
    Unconfirmed { reason: String, author_looks: bool },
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
    /// The copy was sent from a known account, and the channel's session does
    /// not say whose it is.
    UnnamedAccount,
    /// The channel has no usable session; it waits for someone to sign in.
    SignedOut,
    /// The author stopped the send before this copy's editor held anything.
    Stopped,
    /// The page no longer names the channel, or the author skipped it; it waits for the page to name it again.
    NotNamed,
    /// Another send holds the folder.
    Busy,
    /// The site's settings could not be read.
    Settings,
    /// The site asks for a newer moss than this one.
    NewerMoss,
    /// The channels, or this one's plugin, did not load.
    NotLoaded,
}

/// Why a send as a whole did not run: nothing was sent, and every copy stays as it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Unsent {
    pub why: HeldWhy,
    pub reason: String,
}

impl From<std::fs::TryLockError> for Unsent {
    fn from(e: std::fs::TryLockError) -> Self {
        match e {
            std::fs::TryLockError::WouldBlock => Self { why: HeldWhy::Busy, reason: "another publish of this folder is still sending".into() },
            std::fs::TryLockError::Error(e) => Self { why: HeldWhy::NotRecorded, reason: format!("the copies' records could not be locked ({e})") },
        }
    }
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
}

impl Outcome {
    /// A copy left as it was: its send was stopped, or the author skipped it.
    pub(super) fn not_opened(stopped: bool) -> Self {
        match stopped {
            true => Outcome::Held { why: HeldWhy::Stopped, reason: "publishing was stopped before anything was sent".into() },
            false => Outcome::Held { why: HeldWhy::NotNamed, reason: "skipped before anything was sent".into() },
        }
    }

    pub fn posted(url: impl Into<String>) -> Self {
        Outcome::Posted { url: url.into(), missing: Vec::new() }
    }

    pub(in crate::syndication) fn handed_off(h: Handoff) -> Self {
        Outcome::HandedOff { text: h.text, open_url: h.open_url, missing: h.missing, scheduled: h.scheduled }
    }
}

impl Sent {
    pub(in crate::syndication) fn with_page_write(mut self, error: Option<String>) -> Self {
        self.write_back = match (self.write_back.take(), error) {
            (Some(first), Some(second)) => Some(format!("{first}; {second}")),
            (first, second) => first.or(second),
        };
        self
    }
}
