//! One send of a folder's copies, which a person may stop, and what each copy
//! under way has done that decides how it is recorded if its page is shut.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::signals::{DraftCheck, PressCheck, Seen, Standing};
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
    /// Shut before the person saw it: what it holds is only moss's.
    pub unseen: bool,
    /// It issued a request that may have changed something.
    pub wrote: bool,
    /// It filled an editor, in whole or in part.
    pub filled: bool,
}

impl Facts {
    /// Nothing can have reached the network, so the copy is as it was before
    /// its send. `editor`: its channel declares that this form opens an editor.
    pub fn untouched(self, editor: bool) -> bool {
        self.never_opened() || editor && self.shut && !self.wrote && !self.filled
    }

    /// Its page showed with the article in it, filled there or by a request.
    pub fn holds_article(self) -> bool {
        self.shown && (self.filled || self.wrote)
    }

    /// Its page was refused, and it did nothing else either.
    pub fn never_opened(self) -> bool {
        self.refused && !self.shown && !self.wrote && !self.filled
    }
}

struct Copy {
    run: u64,
    /// Its place among every copy begun.
    serial: u64,
    stop: CancellationToken,
    shown: Arc<Notify>,
    facts: Facts,
    draft: Option<Arc<DraftCheck>>,
    press: Option<PressCheck>,
    found: Option<Standing>,
    /// What its last fill could not place.
    missing: Vec<String>,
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

    /// `folder` has a send that was stopped and has not ended yet.
    pub fn stopping(&self, folder: &str) -> bool {
        self.inner().runs.iter().any(|(_, f, stop)| f == folder && stop.is_cancelled())
    }

    /// `draft`: the waiting draft it goes to, where the network can say how it stands.
    /// `press`: where the network can say that the author published it.
    pub fn begin_copy(&self, holder: Holder, draft: Option<DraftCheck>, press: Option<PressCheck>) -> CopyHeld {
        let mut inner = self.inner();
        let (run, stop) = inner.runs.iter().rev().find(|(_, f, _)| *f == holder.folder).map(|(id, _, stop)| (*id, stop.clone())).unwrap_or_default();
        let shown = Arc::new(Notify::new());
        inner.begun += 1;
        let serial = inner.begun;
        inner.copies.push((holder.clone(), Copy { run, serial, stop, shown: shown.clone(), facts: Facts::default(), draft: draft.map(Arc::new), press, found: None, missing: Vec::new() }));
        CopyHeld { runs: self.clone(), holder, shown }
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

    /// `holder`'s page was shut by anyone but its plugin; `seen`: it had
    /// shown to the person.
    pub fn page_shut(&self, holder: &Holder, seen: bool) {
        self.with_copy(holder, |c| (c.facts.shut, c.facts.unseen) = (true, !seen));
        self.page_left(holder);
    }

    /// Until no copy of `folder`'s send has a page in the panel, or the send
    /// is stopped. An editor left with the person (a draft handed over, a
    /// re-fill refused) is theirs until they publish, skip or close it.
    pub async fn panel_free(&self, folder: &str) {
        let Some((run, stop)) = self.inner().runs.iter().rev().find(|(_, f, _)| f == folder).map(|(id, _, stop)| (*id, stop.clone())) else { return };
        self.while_in_panel(stop, |(r, _, _)| *r == run).await
    }

    async fn while_in_panel(&self, stop: CancellationToken, held: impl Fn(&(u64, u64, Holder)) -> bool) {
        loop {
            let panel = self.inner().panel.clone();
            let mut changed = std::pin::pin!(panel.notified());
            changed.as_mut().enable();
            if stop.is_cancelled() || !self.inner().in_panel.iter().any(&held) {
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

    pub fn waiting_draft(&self, holder: &Holder) -> Option<Arc<DraftCheck>> {
        self.with_copy(holder, |c| c.draft.clone()).flatten()
    }

    /// `holder`'s draft stands as `found`. One that is published or scheduled
    /// ends its copy: it shows and sends nothing more.
    pub fn found_standing(&self, holder: &Holder, found: Standing) {
        let out = found.is_out();
        self.with_copy(holder, |c| {
            if out {
                c.facts.shut = true;
                c.shown.notify_one();
            }
            c.found = Some(found);
        });
        if out {
            self.page_left(holder);
        }
    }

    /// A fill of `holder`'s draft ended, its page at `url` if it named one, with
    /// `missing` left out.
    pub fn filled_at(&self, holder: &Holder, url: Option<&str>, missing: Vec<String>) {
        self.with_copy(holder, |c| {
            c.missing = missing;
            if let (Some(press), Some(url)) = (&mut c.press, url) { press.filled_at(url) }
        });
    }

    /// The document `holder`'s copy was filled in is at `url` now.
    pub fn seen_at(&self, holder: &Holder, url: &str) {
        self.with_copy(holder, |c| if let Some(press) = &mut c.press { press.seen_at(url) });
    }

    /// Answers `holder`'s page got after a fill. Whether one says the author
    /// published or scheduled the draft, which ends the copy, its page shut or not.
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
            if c.found.is_some() {
                return Err("its draft was left as it is, so nothing more is sent".to_string());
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
}

impl CopyHeld {
    /// Resolves each time the copy shows a page, and when its draft needs nothing from it.
    pub async fn news(&self) {
        self.shown.notified().await;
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
