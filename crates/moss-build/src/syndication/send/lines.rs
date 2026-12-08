//! What the log says about a send, in fixed words and counts, and what a
//! terminal says.

use super::{Outcome, Sent};
use crate::syndication::job::CopyJob;
use crate::syndication::pictures::Block;
use crate::syndication::shape::Shaped;

/// What the log says about a job: its shape in counts, never its text.
pub(super) fn job_summary(job: &CopyJob) -> String {
    match &job.copy {
        Some(copy) => format!("{} · {}", job.op.hook(), shape_summary(copy)),
        None => job.op.hook().to_string(),
    }
}

/// A long copy's pictures are in its article's blocks, a plain copy's attached.
fn shape_summary(copy: &Shaped) -> String {
    let article = copy.article.as_ref();
    let in_blocks = article.map_or(0, |a| a.blocks.iter().filter(|b| matches!(b, Block::Picture { .. })).count());
    let cover = if article.is_some_and(|a| a.cover.is_some()) { "yes" } else { "no" };
    let form = serde_json::to_value(copy.form).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    format!("{form} · {} parts · {} pictures · cover {cover}", copy.parts.len(), copy.pictures.len() + in_blocks)
}

/// What the log says about an outcome: fixed words and a count. Its reason and
/// its addresses are the network's and the author's, and stay in the record.
pub(super) fn outcome_summary(outcome: &Outcome) -> String {
    const KEPT: [&str; 3] = ["outcome", "cause", "why"];
    let v = serde_json::to_value(outcome).unwrap_or_default();
    let mut said: Vec<String> = KEPT.iter().filter_map(|k| Some(format!("{k}={}", v[k].as_str()?))).collect();
    if let Some(missing) = v["missing"].as_array() {
        said.push(format!("missing={}", missing.len()));
    }
    said.join(" ")
}

/// One line per copy for a terminal.
pub fn render(sent: &[Sent]) -> String {
    render_with(sent, true)
}

/// What the desktop log says: the same lines without the command to run, since
/// its Send already tries again.
pub fn render_for_app(sent: &[Sent]) -> String {
    render_with(sent, false)
}

fn render_with(sent: &[Sent], advice: bool) -> String {
    let mut out = String::new();
    for s in sent {
        let line = match &s.outcome {
            Outcome::Sending | Outcome::Open | Outcome::Unchanged => continue,
            Outcome::AlreadyPosted { url } => format!("already posted to {}, which cannot edit it: {url}", s.channel),
            Outcome::Deleted { url } => format!("deleted on {}: {url}", s.channel),
            Outcome::Posted { url } => format!("posted to {}: {url}", s.channel),
            Outcome::Updated { url } => format!("updated on {}: {url}", s.channel),
            Outcome::LeftAsItWas { open_url } => format!(
                "left as it is on {}, as moss couldn't tell if it's published{}",
                s.channel,
                open_url.as_deref().map(|u| format!(": {u}")).unwrap_or_default()
            ),
            Outcome::HandedOff { text, open_url, .. } if text.is_empty() => {
                format!("waiting for you to publish it on {}: {}", s.channel, open_url.as_deref().unwrap_or_default())
            }
            Outcome::HandedOff { text, open_url, .. } => format!(
                "ready to paste into {}{}:\n{}\n",
                s.channel,
                open_url.as_deref().map(|u| format!(" ({u})")).unwrap_or_default(),
                text
            ),
            Outcome::Refused { cause, reason } => format!(
                "not posted to {} ({}): {reason}{}",
                s.channel, serde_json::to_value(cause).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(),
                if advice { format!(". To try again, run moss publish --retry-copies={}", s.channel) } else { String::new() }
            ),
            Outcome::Unconfirmed { reason } if !advice => format!("unconfirmed on {}: {reason}", s.channel),
            Outcome::Unconfirmed { reason } => format!(
                "unconfirmed on {}: {reason}. If the copy is there, add its address to syndicated: (for a thread, the first post's: moss tracks only that one). If it is not, run moss publish --retry-copies={}; any part of a thread that did get through is posted a second time",
                s.channel, s.channel
            ),
            Outcome::Held { reason, .. } => format!("held for {}: {reason}", s.channel),
        };
        out.push_str(&format!("{} — {line}\n", s.source_path));
        if let Some(e) = &s.write_back {
            out.push_str(&format!("  the address is in moss's record but not in the page: {e}\n"));
        }
    }
    out
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
