//! One send of a folder's copies, which a person may stop, and what each copy
//! under way has done that decides how it is recorded if its page is shut.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::signals::{PressCheck, Seen, Standing};
use crate::engine::app_host::Holder;

/// What a copy under way has done so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Facts {
    /// A page of its showed.
    pub shown: bool,
    /// It asked for a page and was refused, its send having been stopped.
    pub refused: bool,
    /// Its page was shut by anyone but its plugin.
    pub shut: bool,
    /// A hint was raised for the filled draft: Publish may have been pressed.
    pub pressed: bool,
    /// It issued a request that may have changed something.
    pub wrote: bool,
    /// It filled an editor, in whole or in part.
    pub filled: bool,
    /// Its last fill was refused: the editor holds no text of the article, though a title may be in it.
    pub bare: bool,
}

impl Facts {
    /// Nothing can have reached the network, so the copy is as it was before
    /// its send. `editor`: its channel declares that this form opens an editor.
    pub fn untouched(self, editor: bool) -> bool {
        self.never_opened() || editor && self.shut && !self.wrote && !self.filled
    }

    /// Its page was refused, and it did nothing else either.
    pub fn never_opened(self) -> bool {
        self.refused && !self.shown && !self.wrote && !self.filled
    }
}

/// Why the network is asked where the filled draft stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hinted {
    /// The page left the draft's address.
    Left,
    /// A request the channel declares for a press.
    Request,
    /// A request whose operation, path or sent state says publish or schedule.
    Word,
    /// The page was taken as its own draft's editor: a press made before that was not heard.
    Opened,
}

impl Hinted {
    /// For the log: fixed words.
    pub fn word(self) -> &'static str {
        match self { Self::Left => "left", Self::Request => "request", Self::Word => "word", Self::Opened => "opened" }
    }
}

/// A page's hint, with the filled draft it was taken for.
#[derive(Debug, Clone)]
pub struct Hint {
    pub id: String,
    pub url: String,
    pub how: Hinted,
}

/// Request hints one fill may have answered Draft before they stop.
const REQUEST_HINTS: u32 = 3;

struct Copy {
    run: u64,
    /// Its place among every copy begun.
    serial: u64,
    stop: CancellationToken,
    shown: Arc<Notify>,
    facts: Facts,
    press: Option<PressCheck>,
    found: Option<Standing>,
    /// What its last fill could not place.
    missing: Vec<String>,
    hint: Option<Hint>,
    hinted: Arc<Notify>,
    /// Request hints of this fill that were answered Draft.
    drafted: u32,
    /// The page is away from the filled draft's address, and the network was asked for that.
    left: bool,
}

#[derive(Default)]
struct Inner {
    /// By folder, with a number telling one run from the next.
    runs: Vec<(u64, String, CancellationToken)>,
    last: u64,
    copies: Vec<(Holder, Copy)>,
    /// Copies whose page is in the panel, by send. One whose draft still waits
    /// there stays after its copy ends: the page is the person's until it closes.
    in_panel: Vec<(u64, u64, Holder)>,
    panel: Arc<Notify>,
    begun: u64,
}

#[derive(Clone, Default)]
pub struct CopyRuns(Arc<Mutex<Inner>>);

/// Ask about `c`'s filled draft. An opening's hint is outside the request hints' count.
fn raise(c: &mut Copy, how: Hinted) {
    let Some((id, url)) = c.press.as_ref().and_then(|p| p.draft().cloned()) else { return };
    if c.facts.shut || c.stop.is_cancelled() || (matches!(how, Hinted::Request | Hinted::Word) && c.drafted >= REQUEST_HINTS) { return }
    // A leaving waits for its ask whatever follows it.
    if how != Hinted::Left && c.hint.as_ref().is_some_and(|h| h.how == Hinted::Left) { c.hinted.notify_one(); return }
    c.hint = Some(Hint { id, url, how });
    // An opening's hint is moss's own: no press was seen.
    c.facts.pressed |= how != Hinted::Opened;
    c.hinted.notify_one();
}

impl CopyRuns {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn begin_run(&self, folder: &str) -> RunHeld {
        let mut inner = self.inner();
        inner.last += 1;
        let (id, stop) = (inner.last, CancellationToken::new());
        inner.runs.push((id, folder.to_string(), stop.clone()));
        RunHeld { runs: self.clone(), id, stop }
    }

    /// Stop `folder`'s send: no editor opens after this.
    pub fn stop(&self, folder: &str) {
        for (_, _, stop) in self.inner().runs.iter().filter(|(_, f, _)| f == folder) {
            stop.cancel();
        }
    }

    /// A close of `holder`'s page by anyone but its plugin: stop `holder.folder`'s send if the
    /// plugin still has a copy or a page in the panel, decided with the stop under one lock. A
    /// copy that is over and left nothing behind has nothing to end: the next channel's page
    /// replacing it is not a person's close.
    pub fn cancel(&self, holder: &Holder) -> bool {
        let mut inner = self.inner();
        let live = inner.copies.iter().any(|(h, _)| h == holder) || inner.in_panel.iter().any(|(_, _, h)| h == holder);
        if live {
            for (_, _, stop) in inner.runs.iter().filter(|(_, f, _)| *f == holder.folder) {
                stop.cancel();
            }
        }
        live
    }

    /// `folder` has a send that was stopped and has not ended yet.
    pub fn stopping(&self, folder: &str) -> bool {
        self.inner().runs.iter().any(|(_, f, stop)| f == folder && stop.is_cancelled())
    }

    /// `press`: where the network can say that the author published it.
    pub fn begin_copy(&self, holder: Holder, press: Option<PressCheck>) -> CopyHeld {
        let mut inner = self.inner();
        let (run, stop) = inner.runs.iter().rev().find(|(_, f, _)| *f == holder.folder).map(|(id, _, stop)| (*id, stop.clone())).unwrap_or_default();
        let (shown, hinted) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        inner.begun += 1;
        let serial = inner.begun;
        inner.copies.push((holder.clone(), Copy { run, serial, stop, shown: shown.clone(), facts: Facts::default(), press, found: None, missing: Vec::new(), hint: None, hinted: hinted.clone(), drafted: 0, left: false }));
        CopyHeld { runs: self.clone(), holder, shown, hinted }
    }

    fn with_copy<T>(&self, holder: &Holder, f: impl FnOnce(&mut Copy) -> T) -> Option<T> {
        self.inner().copies.iter_mut().find(|(h, _)| h == holder).map(|(_, c)| f(c))
    }

    /// The stop of the send `holder`'s copy belongs to.
    pub fn stop_of(&self, holder: &Holder) -> Option<CancellationToken> {
        self.with_copy(holder, |c| c.stop.clone())
    }

    /// Whether `holder`'s copy may show a page now.
    pub fn may_show(&self, holder: &Holder) -> Result<(), String> {
        self.with_copy(holder, |c| {
            if !c.facts.shut && !c.stop.is_cancelled() {
                return Ok(());
            }
            c.facts.refused = true;
            Err("publishing was stopped".to_string())
        }).unwrap_or(Ok(()))
    }

    pub fn page_shown(&self, holder: &Holder) {
        let mut inner = self.inner();
        let Some((run, serial)) = inner.copies.iter_mut().find(|(h, _)| h == holder).map(|(_, c)| {
            c.facts.shown = true;
            c.shown.notify_one();
            (c.run, c.serial)
        }) else { return };
        inner.in_panel.retain(|(_, _, h)| h != holder);
        inner.in_panel.push((run, serial, holder.clone()));
    }

    /// `holder`'s page was shut by anyone but its plugin.
    pub fn page_shut(&self, holder: &Holder) {
        self.mark_shut(holder);
        self.page_left(holder);
    }

    /// Refuse `holder`'s writes from now on, its page still in the panel.
    pub fn mark_shut(&self, holder: &Holder) {
        self.with_copy(holder, |c| c.facts.shut = true);
    }

    /// Until no copy of `folder`'s send has a page in the panel, or the send
    /// is stopped. An editor left with the person (a draft handed over, a
    /// re-fill refused) is theirs until they publish, skip or close it.
    pub async fn panel_free(&self, folder: &str) {
        let Some((run, stop)) = self.inner().runs.iter().rev().find(|(_, f, _)| f == folder).map(|(id, _, stop)| (*id, stop.clone())) else { return };
        self.while_in_panel(stop, |(r, _, _)| *r == run).await
    }

    /// A page `held` picks is in the panel and its send goes on.
    fn held_in_panel(&self, stop: &CancellationToken, held: &impl Fn(&(u64, u64, Holder)) -> bool) -> bool {
        !stop.is_cancelled() && self.inner().in_panel.iter().any(held)
    }

    async fn while_in_panel(&self, stop: CancellationToken, held: impl Fn(&(u64, u64, Holder)) -> bool) {
        loop {
            let panel = self.inner().panel.clone();
            let mut changed = std::pin::pin!(panel.notified());
            changed.as_mut().enable();
            if !self.held_in_panel(&stop, &held) {
                return;
            }
            tokio::select! {
                () = changed => {}
                () = stop.cancelled() => {}
            }
        }
    }

    /// `holder`'s page is no longer the person's: it closed, by its plugin or
    /// anyone, its draft went out, or its copy finished with no draft there.
    pub fn page_left(&self, holder: &Holder) {
        self.pages_left(holder, 0);
    }

    /// The copies begun so far, to tell a page shown after this from one before.
    pub fn mark(&self) -> u64 {
        self.inner().begun
    }

    /// `holder`'s pages shown by copies begun after `mark` are no longer the person's.
    pub fn pages_left(&self, holder: &Holder, mark: u64) {
        let mut inner = self.inner();
        inner.in_panel.retain(|(_, serial, h)| h != holder || *serial <= mark);
        inner.panel.notify_waiters();
    }

    /// Before `holder`'s copy sends a request that may change something.
    pub fn begin_write(&self, holder: &Holder) -> Result<(), String> {
        self.begin(holder, |f| f.wrote = true)
    }

    /// Before `holder`'s copy puts something in an editor, since a shut can cut
    /// the fill in the middle. Returns whether an earlier fill had.
    pub fn begin_fill(&self, holder: &Holder) -> Result<bool, String> {
        let mut before = false;
        self.begin(holder, |f| before = std::mem::replace(&mut f.filled, true))?;
        Ok(before)
    }

    /// That fill put nothing in.
    pub fn undo_fill(&self, holder: &Holder, before: bool) {
        self.with_copy(holder, |c| c.facts.filled = before);
    }

    /// `holder`'s draft stands as `found`. One that is published or scheduled
    /// ends its copy: it shows and sends nothing more.
    pub fn found_standing(&self, holder: &Holder, found: Standing) {
        self.found(holder, found, false);
    }

    /// As [`found_standing`](Self::found_standing), `ask`ed after a hint: nothing is
    /// recorded for a copy whose page was shut or whose send was stopped, the check
    /// and the record being one step.
    fn found(&self, holder: &Holder, found: Standing, ask: bool) {
        let out = found.is_out();
        let done = self.with_copy(holder, |c| {
            if ask && (c.facts.shut || c.stop.is_cancelled()) {
                return false;
            }
            if out {
                c.facts.shut = true;
                c.hint = None;
                c.shown.notify_one();
            }
            c.found = Some(found);
            true
        });
        if out && done == Some(true) {
            self.page_left(holder);
        }
    }

    /// The author says `holder`'s draft is published. Taken only for a copy whose editor is
    /// shown, filled or opened by a request alone; false for any other, which nothing is
    /// recorded for.
    pub fn told(&self, holder: &Holder) -> bool {
        if self.with_copy(holder, |c| c.facts.shown && !c.facts.shut && c.found.is_none() && !c.stop.is_cancelled()) != Some(true) {
            return false;
        }
        self.found_standing(holder, Standing::Told);
        true
    }

    /// `holder`'s page hints that its filled draft may be out. Taken only for a draft
    /// moss filled, a copy still open, and a request while the fill's drafted answers allow.
    pub fn hinted(&self, holder: &Holder, how: Hinted) {
        self.with_copy(holder, |c| raise(c, how));
    }

    /// `seen` holds the request `holder`'s channel declares for a press of its filled draft.
    pub fn hinted_by(&self, holder: &Holder, seen: &[Seen]) {
        if self.with_copy(holder, |c| c.press.as_ref().is_some_and(|p| seen.iter().any(|s| p.hints(s)))) == Some(true) {
            self.hinted(holder, Hinted::Request);
        }
    }

    /// `holder`'s page is at `url`: a hint, once, where that is not the filled draft's editor.
    pub fn left_at(&self, holder: &Holder, url: &str) {
        let leaves = self.with_copy(holder, |c| {
            let at = c.press.as_ref()?.at_draft(url)?;
            let first = !at && !c.left;
            c.left = !at;
            Some(first)
        });
        if leaves == Some(Some(true)) {
            self.hinted(holder, Hinted::Left);
        }
    }

    /// A fill of `holder`'s draft ended, its page at `url` if it named one, with
    /// `missing` left out. `text_in`: the editor took the text.
    pub fn filled_at(&self, holder: &Holder, url: Option<&str>, missing: Vec<String>, text_in: bool) {
        self.with_copy(holder, |c| {
            c.missing = missing;
            c.facts.bare = !text_in;
            (c.left, c.drafted, c.facts.pressed) = (false, 0, false);
            if let (Some(press), Some(url)) = (&mut c.press, url) { press.filled_at(url) }
        });
    }

    /// `holder`'s copy opened its page at `url`, a draft editor, with no fill begun: the page is its
    /// own draft, made by a request, and is left to the person as after a fill. A page of another
    /// draft than the one the copy waits on, or of a copy that filled or is over, is not.
    pub fn opened_draft(&self, holder: &Holder, url: &str) -> bool {
        self.with_copy(holder, |c| {
            let Some(press) = &mut c.press else { return false };
            if c.facts.filled || c.facts.shut || c.found.is_some() {
                return false;
            }
            let taken = if press.draft().is_some() {
                press.at_draft(url) == Some(true)
            } else {
                press.filled_at(url);
                press.draft().is_some()
            };
            // The person may have pressed before the page was known as the draft's: ask once.
            if taken { raise(c, Hinted::Opened) }
            taken
        }).unwrap_or(false)
    }

    /// The document `holder`'s copy was filled in is at `url` now.
    pub fn seen_at(&self, holder: &Holder, url: &str) {
        self.with_copy(holder, |c| if let Some(press) = &mut c.press { press.seen_at(url) });
    }

    /// Answers `holder`'s page got after a fill. Whether one is the network's reply to a
    /// press that says the author published or scheduled the draft, which settles the copy
    /// whatever an ask of the network would say, its page shut or not.
    pub fn pressed(&self, holder: &Holder, seen: &[Seen]) -> bool {
        let out = self.with_copy(holder, |c| seen.iter().find_map(|s| c.press.as_ref()?.pressed(s))).flatten();
        let Some(out) = out else { return false };
        self.found_standing(holder, out);
        true
    }

    fn begin(&self, holder: &Holder, mark: impl FnOnce(&mut Facts)) -> Result<(), String> {
        self.with_copy(holder, |c| {
            if c.facts.shut {
                return Err("its page was closed, so nothing more is sent".to_string());
            }
            // Only a draft the network says is published or scheduled is found.
            if c.found.is_some() {
                return Err("its draft was published or scheduled by the author, so nothing more is sent".to_string());
            }
            mark(&mut c.facts);
            Ok(())
        }).unwrap_or(Ok(()))
    }
}

/// One send under way, until dropped.
pub struct RunHeld {
    runs: CopyRuns,
    id: u64,
    pub stop: CancellationToken,
}

impl Drop for RunHeld {
    fn drop(&mut self) {
        let mut inner = self.runs.inner();
        inner.runs.retain(|(id, _, _)| *id != self.id);
        inner.in_panel.retain(|(run, _, _)| *run != self.id);
        inner.panel.notify_waiters();
    }
}

/// One copy under way, until dropped.
pub struct CopyHeld {
    runs: CopyRuns,
    holder: Holder,
    shown: Arc<Notify>,
    hinted: Arc<Notify>,
}

impl CopyHeld {
    /// Resolves each time the copy shows a page, and when its draft needs nothing from it.
    pub async fn news(&self) {
        self.shown.notified().await;
    }

    /// Resolves with the latest hint that the filled draft may be out.
    pub async fn hint(&self) -> Hint {
        loop {
            if let Some(hint) = self.runs.with_copy(&self.holder, |c| c.hint.take()).flatten() {
                use futures::FutureExt;
                let _ = self.hinted.notified().now_or_never(); // the permit this hint left
                return hint;
            }
            self.hinted.notified().await;
        }
    }

    /// Resolves when a hint comes, which stays for [`hint`](Self::hint).
    pub async fn woken(&self) {
        self.hinted.notified().await;
    }

    /// The page left the draft's address while an older hint was being asked about.
    pub fn leave_waits(&self) -> bool {
        self.runs.with_copy(&self.holder, |c| c.hint.as_ref().is_some_and(|h| h.how == Hinted::Left)) == Some(true)
    }

    /// A round of asks after `hint` ended: a hint of the same kind that came meanwhile is
    /// folded into it, any other kind is kept for its own ask, and one answered Draft counts against the request hints.
    pub fn asked(&self, hint: &Hint, out: Option<Standing>) {
        match out {
            Some(standing) => self.runs.found(&self.holder, standing, true),
            None => { self.runs.with_copy(&self.holder, |c| c.drafted += u32::from(matches!(hint.how, Hinted::Request | Hinted::Word))); }
        }
        self.runs.with_copy(&self.holder, |c| if c.hint.as_ref().is_some_and(|h| h.how == hint.how) { c.hint = None });
    }

    /// How the network said the copy's draft stands, where that kept moss from
    /// filling it or the author then published it.
    pub fn found(&self) -> Option<Standing> {
        self.runs.with_copy(&self.holder, |c| c.found.clone()).flatten()
    }

    /// The draft its page was filled on, id and address, where the channel declares its editor.
    pub fn filled_draft(&self) -> Option<(String, String)> {
        self.runs.with_copy(&self.holder, |c| c.press.as_ref().and_then(|p| p.draft().cloned())).flatten()
    }

    /// `draft` carrying the id and address of the draft the page was filled on, where there is one.
    pub fn name_draft(&self, mut draft: super::record::Handoff) -> super::record::Handoff {
        if let Some((id, url)) = self.filled_draft() {
            (draft.id, draft.open_url) = (Some(id), Some(url));
        }
        draft
    }

    /// The copy's page is in the panel now, which `page_gone` waits out.
    pub fn page_open(&self) -> bool {
        self.runs.stop_of(&self.holder).is_some_and(|stop| self.runs.held_in_panel(&stop, &|(_, _, h): &(u64, u64, Holder)| *h == self.holder))
    }

    /// Until the copy's page leaves the panel (a press, a skip, a close) or its send is stopped.
    pub async fn page_gone(&self) {
        let Some(stop) = self.runs.stop_of(&self.holder) else { return };
        self.runs.while_in_panel(stop, |(_, _, h)| *h == self.holder).await
    }

    /// The send this copy belongs to was stopped.
    pub fn stopped(&self) -> bool {
        self.runs.stop_of(&self.holder).is_some_and(|stop| stop.is_cancelled())
    }

    /// A fill replaces the draft's content, so `record`'s draft takes what this
    /// copy's last fill left out, not what an earlier run's did.
    pub fn missing_into(&self, record: &mut super::record::CopyRecord) {
        let Some(draft) = record.handoff.as_mut() else { return };
        if let Some(missing) = self.runs.with_copy(&self.holder, |c| c.facts.filled.then(|| c.missing.clone())).flatten() {
            draft.missing = missing;
        }
    }

    pub fn facts(&self) -> Facts {
        self.runs.with_copy(&self.holder, |c| c.facts).unwrap_or_default()
    }
}

impl Drop for CopyHeld {
    fn drop(&mut self) {
        self.runs.inner().copies.retain(|(h, _)| h != &self.holder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A late "published" answer to a hint's ask, after the page was shut or the send stopped, records nothing.
    #[test]
    fn an_answer_after_the_page_was_shut_or_the_send_stopped_records_nothing() {
        for end in ["shut", "stop", "neither"] {
            let holder = Holder { folder: "/site".into(), plugin: "social".into() };
            let runs = CopyRuns::default();
            let _run = runs.begin_run("/site");
            let held = runs.begin_copy(holder.clone(), None);
            match end {
                "shut" => runs.page_shut(&holder),
                "stop" => runs.stop("/site"),
                _ => {}
            }
            held.asked(&Hint { id: "1".into(), url: String::new(), how: Hinted::Word }, Some(Standing::Published { url: "https://social.example/p/1".into() }));
            assert_eq!(held.found().is_some(), end == "neither", "{end}");
        }
    }

    #[test]
    fn a_publish_reply_retires_the_queued_opening_lookup() {
        for reply in [Standing::Published { url: "https://ada.social.example/p/1".into() }, Standing::Scheduled] {
            let (runs, holder, _held, _dir) = unfilled_runs();
            assert!(runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
            assert_eq!(runs.with_copy(&holder, |c| c.hint.is_some()), Some(true));
            runs.found_standing(&holder, reply);
            assert_eq!(runs.with_copy(&holder, |c| c.hint.is_some()), Some(false));
        }
    }

    #[test]
    fn a_late_opening_lookup_cannot_replace_the_publish_reply() {
        let (runs, holder, held, _dir) = unfilled_runs();
        assert!(runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
        let opening = runs.with_copy(&holder, |c| c.hint.take()).flatten().unwrap();
        let reply = Standing::Published { url: "https://ada.social.example/p/1".into() };
        runs.found_standing(&holder, reply.clone());
        held.asked(&opening, Some(Standing::Published { url: "https://ada.social.example/p/2".into() }));
        assert_eq!(held.found(), Some(reply));
    }

    fn press_runs() -> (CopyRuns, Holder, CopyHeld, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let signals: crate::syndication::signals::Signals = serde_json::from_value(serde_json::json!({ "address": "https://ada.social.example/edit/{id}" })).unwrap();
        let mut channel = crate::plugins::manager::copies::CopyChannel::default();
        (channel.spec.signals, channel.domains) = (signals.in_force(dir.path(), None, &["social.example".into()]), vec!["social.example".into()]);
        let record = crate::syndication::record::CopyRecord::due("page-a", "social", "post.md", "post/");
        let press = PressCheck::of(&record, &channel);
        let holder = Holder { folder: "/site".into(), plugin: "social".into() };
        let runs = CopyRuns::default();
        let held = runs.begin_copy(holder.clone(), press);
        runs.filled_at(&holder, Some("https://ada.social.example/edit/77"), Vec::new(), true);
        (runs, holder, held, dir)
    }

    fn hinting(runs: &CopyRuns, holder: &Holder) -> bool {
        runs.hinted(holder, Hinted::Word);
        runs.with_copy(holder, |c| c.hint.take().is_some()) == Some(true)
    }

    /// A fill that left its draft open with a standing that is not out does not mute the press hints.
    #[test]
    fn a_fill_that_left_the_draft_open_does_not_mute_a_hint() {
        let (runs, holder, _held, _dir) = press_runs();
        runs.found_standing(&holder, Standing::Draft);
        assert!(hinting(&runs, &holder));
    }

    /// The fourth hint of one fill asks nothing, and a new fill asks again.
    #[test]
    fn the_request_hints_stop_after_three_drafts_of_one_fill_and_a_new_fill_starts_again() {
        let (runs, holder, held, _dir) = press_runs();
        let hint = Hint { id: "77".into(), url: String::new(), how: Hinted::Word };
        for _ in 0..3 {
            assert!(hinting(&runs, &holder));
            held.asked(&hint, None);
        }
        assert!(!hinting(&runs, &holder), "the fourth");
        runs.filled_at(&holder, Some("https://ada.social.example/edit/77"), Vec::new(), true);
        assert!(hinting(&runs, &holder), "after a new fill");
    }

    fn unfilled_runs() -> (CopyRuns, Holder, CopyHeld, tempfile::TempDir) {
        let (runs, holder, held, dir) = press_runs();
        let (runs, holder, held) = {
            let fresh = CopyRuns::default();
            let press = runs.with_copy(&holder, |c| c.press.clone()).flatten().map(|mut p| { p.reset(); p });
            let held2 = fresh.begin_copy(holder.clone(), press);
            drop(held);
            (fresh, holder, held2)
        };
        (runs, holder, held, dir)
    }

    /// A page the copy opened at the editor of a draft it made by request is left to the person, so a
    /// press hint is taken; a fill begun, another draft, or a second page at a different draft is not.
    #[test]
    fn a_draft_made_by_request_and_opened_with_no_fill_is_left_to_the_person() {
        let (runs, holder, _held, _dir) = unfilled_runs();
        assert!(!hinting(&runs, &holder), "before the page is its own draft's");
        assert!(runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
        assert!(hinting(&runs, &holder));
        assert!(!runs.opened_draft(&holder, "https://ada.social.example/edit/99"), "another draft");
    }

    /// Taking the page as its own draft's editor asks the network once, since a press made before
    /// that was heard by no one; its Draft answer uses up none of the later presses' looks.
    #[test]
    fn taking_the_page_as_its_own_draft_asks_once_and_costs_a_later_press_nothing() {
        let (runs, holder, held, _dir) = unfilled_runs();
        assert!(runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
        let hint = runs.with_copy(&holder, |c| c.hint.clone()).flatten().expect("a hint when taken");
        assert_eq!(hint.how, Hinted::Opened);
        for _ in 0..5 {
            held.asked(&hint, None);
            runs.opened_draft(&holder, "https://ada.social.example/edit/88");
        }
        assert_eq!(runs.with_copy(&holder, |c| c.drafted), Some(0));
        assert!(hinting(&runs, &holder), "a press 20 s later still asks");
    }

    /// A press that comes while the opening's looks run is kept for its own ask.
    #[test]
    fn a_press_during_the_opening_ask_is_kept() {
        let (runs, holder, held, _dir) = unfilled_runs();
        assert!(runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
        let opening = runs.with_copy(&holder, |c| c.hint.take()).flatten().unwrap();
        runs.hinted(&holder, Hinted::Word);
        held.asked(&opening, None);
        assert_eq!(runs.with_copy(&holder, |c| c.hint.as_ref().map(|h| h.how)).flatten(), Some(Hinted::Word));
    }

    #[test]
    fn a_page_where_a_fill_has_begun_is_not_taken_as_opened_with_none() {
        let (runs, holder, _held, _dir) = unfilled_runs();
        runs.begin_fill(&holder).unwrap();
        assert!(!runs.opened_draft(&holder, "https://ada.social.example/edit/88"));
        assert!(!runs.opened_draft(&holder, "https://elsewhere.example/edit/88"));
    }
}
