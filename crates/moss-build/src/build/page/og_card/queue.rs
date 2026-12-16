//! The cards a folder's builds owe, kept between builds.
//!
//! A build can carry a page an earlier build rendered and has not sealed. That
//! page's card is in no manifest yet, so the folder keeps what each unsealed
//! page planned, and the build that carries the page owes its card too. Cards
//! are drawn while no build is on its way to the preview.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::deferred::CardRequest;
use crate::deploy::freeze::publish_in_flight;

/// A publish that starts while cards wait lifts the wait without signalling it.
const RECHECK: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub(crate) struct CardQueue {
    state: Mutex<State>,
    moved: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// The render `planned` describes.
    render: Option<String>,
    planned: HashMap<String, Vec<CardRequest>>,
    /// The addresses in `planned`.
    owed: HashSet<String>,
    /// Addresses being drawn (`None`), or drawn, with the hash of the bytes.
    drawn: HashMap<String, Option<String>>,
    /// Builds that have not shown their render.
    unshown: usize,
}

pub(super) enum Claim {
    Mine(Drawing),
    Drawn(String),
    /// Another build's worker is drawing it.
    Taken,
    /// A newer render's pages no longer name it.
    Dropped,
}

impl CardQueue {
    /// The queue of the build's session; one of its own for a build with none.
    pub(crate) fn of(session: Option<&Arc<crate::system::folder_session::FolderSession>>) -> Arc<Self> {
        session.map(|session| session.cards()).unwrap_or_default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether every unsealed page `render` left on the stage has its cards here.
    pub(crate) fn describes(&self, render: &str) -> bool {
        self.lock().render.as_deref() == Some(render)
    }

    /// Record what `render` planned and answer every card it owes: its own, and
    /// those of the `carried` pages an earlier render planned.
    pub(crate) fn plan(&self, render: Option<&str>, carried: &HashSet<String>, own: Vec<CardRequest>) -> Vec<CardRequest> {
        let mut state = self.lock();
        state.render = render.map(str::to_string);
        state.planned.retain(|page, _| carried.contains(page));
        for request in own {
            state.planned.entry(request.page.clone()).or_default().push(request);
        }
        let mut owed = HashSet::new();
        let requests: Vec<_> =
            state.planned.values().flatten().filter(|r| owed.insert(r.served_path.as_str().to_string())).cloned().collect();
        state.drawn.retain(|address, hash| hash.is_none() || owed.contains(address));
        state.owed = owed;
        requests
    }

    /// Cards wait until the hold drops, so a build's preview comes first.
    pub(crate) fn hold(self: &Arc<Self>) -> Painting {
        self.lock().unshown += 1;
        Painting(self.clone())
    }

    #[cfg(test)]
    pub(crate) fn is_held(&self) -> bool {
        self.lock().unshown > 0
    }

    /// Wait for the builds on their way to the preview. A publish never waits,
    /// and `stop` ends the wait.
    pub(super) fn wait_for_paint(&self, stop: &dyn Fn() -> bool) {
        let mut state = self.lock();
        while state.unshown > 0 && !publish_in_flight() && !stop() {
            state = self.wait(state);
        }
    }

    pub(super) fn wait_for_another_worker(&self) {
        drop(self.wait(self.lock()));
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.moved.wait_timeout(state, RECHECK).unwrap_or_else(PoisonError::into_inner).0
    }

    pub(super) fn claim(self: &Arc<Self>, request: &CardRequest, on_stage: bool) -> Claim {
        let address = request.served_path.as_str();
        let mut state = self.lock();
        if !state.owed.contains(address) {
            return Claim::Dropped;
        }
        match state.drawn.get(address) {
            Some(None) => Claim::Taken,
            Some(Some(hash)) if on_stage => Claim::Drawn(hash.clone()),
            _ => {
                state.drawn.insert(address.to_string(), None);
                Claim::Mine(Drawing { queue: self.clone(), address: address.to_string(), hash: None })
            }
        }
    }
}

/// See [`CardQueue::hold`].
#[must_use]
pub(crate) struct Painting(Arc<CardQueue>);

impl Drop for Painting {
    fn drop(&mut self) {
        self.0.lock().unshown -= 1;
        self.0.moved.notify_all();
    }
}

/// One address being drawn. Dropped before [`finish`](Self::finish), it is free for another worker.
pub(super) struct Drawing {
    queue: Arc<CardQueue>,
    address: String,
    hash: Option<String>,
}

impl Drawing {
    pub(super) fn finish(mut self, hash: &str) {
        self.hash = Some(hash.to_string());
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        let mut state = self.queue.lock();
        match self.hash.take() {
            Some(hash) => state.drawn.insert(std::mem::take(&mut self.address), Some(hash)),
            None => state.drawn.remove(&self.address),
        };
        drop(state);
        self.queue.moved.notify_all();
    }
}
