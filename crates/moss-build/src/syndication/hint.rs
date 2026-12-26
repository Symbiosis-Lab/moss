//! While a filled editor waits for its author, the page may hint that the draft
//! is out: it left the draft's address, or sent a request that looks like a press.
//! A hint only makes moss ask the network where the draft stands. A copy ends by an
//! answer of published or scheduled to that ask, by the author's word, or by the
//! network's own proven reply to the press that names the draft (a network can fail the
//! ask after publishing while the reply to the press is complete); a bare request never.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use super::copy_run::{CopyHeld, Hint, Hinted};
use super::found::draft_standing;
use super::record::{CopyRecord, Handoff};
use super::signals::{DraftCheck, On, Seen, Standing};
use crate::build::scan::article_bodies::BodiedArticle;
use crate::plugins::manager::copies::CopyChannel;
use crate::plugins::manager::PluginManager;
use crate::plugins::registry::listed_name;

/// Opens a draft out of sight and answers what its editor got as it loaded. It
/// reads the page and never fills it; dropped, it closes the page.
pub type Look<'a> = &'a (dyn Fn(String, DraftCheck) -> Pin<Box<dyn Future<Output = Vec<Seen>> + Send>> + Sync);

/// How a channel is asked where a draft stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// By its `find_copy` hook.
    Hook,
    /// By the answers its editor gets as the draft loads.
    Load,
    Never,
}

/// The question one send asks for its copy.
pub(super) struct Asker<'a> {
    pub manager: &'a PluginManager,
    pub copying: &'a CopyHeld,
    pub record: CopyRecord,
    pub channel: &'a CopyChannel,
    pub post: &'a BodiedArticle<'a>,
    pub site_url: &'a str,
    pub look: Option<Look<'a>>,
    /// One ask at a time: the engine cannot run `find_copy` twice at once.
    pub gate: tokio::sync::Mutex<()>,
}

/// Seconds at which the network is asked, counted from a hint or, `closing`, from
/// the shut page: a load opens a page for each ask, so there are fewer. The first
/// ask follows the hint at once: a hint comes after the network's own 2xx to a
/// press, so the person never waits for a draft that is already out; the later
/// asks are for a network that was slow to show it.
fn live_delays(way: Way, closing: bool) -> &'static [u64] {
    match (way, closing) {
        (Way::Load, true) => &[0, 10],
        (Way::Load, false) => &[1, 10],
        _ => &[0, 3, 10],
    }
}

fn delays(way: Way, closing: bool) -> &'static [u64] {
    match (cfg!(test), way, closing) {
        (true, Way::Load, true) => &[0, 20],
        (true, ..) => &[0, 20, 40],
        _ => live_delays(way, closing),
    }
}

/// The whole of the final ask, after which the network is taken as not telling. A
/// load holds two pages of up to 40 s each and the pause between them (10 s).
fn limit(way: Way) -> Duration {
    match (cfg!(test), way) {
        (true, _) => Duration::from_secs(3),
        (false, Way::Load) => Duration::from_secs(90),
        (false, _) => Duration::from_secs(30),
    }
}

fn pace(seconds: u64) -> Duration {
    if cfg!(test) { Duration::from_millis(seconds) } else { Duration::from_secs(seconds) }
}

impl Asker<'_> {
    fn way(&self) -> Way {
        let spec = &self.channel.spec;
        if spec.finds_drafts {
            Way::Hook
        } else if spec.signals.as_ref().is_some_and(|s| s.reads(On::Load)) {
            Way::Load
        } else {
            Way::Never
        }
    }

    /// Whether the network can be asked where a draft stands, by a hook or a load.
    pub fn can_ask(&self) -> bool {
        self.way() != Way::Never
    }

    /// Ask after each hint, for as long as the copy lasts. Never ends by itself.
    pub async fn run(&self) -> std::convert::Infallible {
        let name = listed_name(&self.record.channel);
        let way = self.way();
        if way == Way::Never {
            std::future::pending::<()>().await;
        }
        loop {
            let hint = self.copying.hint().await;
            log::info!(target: "copy", "{name} hint {}", hint.how.word());
            let (mut out, mut at, mut superseded) = (None, 0, false);
            for &at_s in delays(way, false) {
                // Hints that repeat meanwhile wake the wait but never end it early.
                let due = tokio::time::Instant::now() + pace(at_s - at);
                loop {
                    tokio::select! { () = tokio::time::sleep_until(due) => break, () = self.copying.woken() => {} }
                }
                at = at_s;
                // A page that left the draft is asked about at once, not after the older hint's looks.
                if hint.how != Hinted::Left && self.copying.leave_waits() {
                    superseded = true;
                    break;
                }
                // Once the copy is shut, no answer to a hint is recorded.
                if self.copying.stopped() || self.copying.facts().shut {
                    break;
                }
                let standing = { let _one = self.gate.lock().await; self.ask(&hint).await };
                log::info!(target: "copy", "{name} look {standing}");
                if standing.is_out() {
                    out = Some(standing);
                    break;
                }
            }
            if superseded {
                continue;
            }
            let ended = out.is_some();
            self.copying.asked(&hint, out);
            if ended {
                std::future::pending::<()>().await;
            }
        }
    }

    /// Where the network says draft `id` stands once its page is shut, asked at the
    /// delays and ended early only by published or scheduled. `None`: it cannot be
    /// asked, or time ran out, also while an ask under way is waited for.
    pub async fn last(&self, id: &str, url: &str) -> Option<Standing> {
        let way = self.way();
        if way == Way::Never {
            return None;
        }
        let hint = Hint { id: id.into(), url: url.into(), how: Hinted::Left };
        let mut last = None;
        let asks = async {
            let mut at = 0;
            for &at_s in delays(way, true) {
                tokio::time::sleep(pace(at_s - at)).await;
                at = at_s;
                let standing = { let _one = self.gate.lock().await; self.ask(&hint).await };
                log::info!(target: "copy", "{} closed {standing}", listed_name(&self.record.channel));
                let out = standing.is_out();
                last = Some(standing);
                if out {
                    break;
                }
            }
        };
        tokio::time::timeout(limit(way), asks).await.ok().and(last)
    }

    async fn ask(&self, hint: &Hint) -> Standing {
        let mut record = self.record.clone();
        record.handoff = Some(Handoff { id: Some(hint.id.clone()), open_url: Some(hint.url.clone()), ..Default::default() });
        if self.way() == Way::Load {
            log::info!(target: "copy", "{} look begins", listed_name(&self.record.channel));
            let (Some(look), Some(draft)) = (self.look, DraftCheck::of(&record, self.channel)) else { return Standing::NotSeen { read: 0, named: 0, missing: "answer" } };
            return draft.standing(&look(record.channel.clone(), draft.clone()).await);
        }
        draft_standing(self.manager, &record, self.channel, self.post, &hint.id, self.site_url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_published_draft_is_asked_for_within_two_seconds_of_its_hint() {
        for way in [Way::Hook, Way::Load] {
            assert!(live_delays(way, false)[0] <= 2, "the first ask of a draft that may be out waits too long");
        }
    }
}
