//! What the desktop app remembers about one open folder.
//!
//! One value per [`FolderSession`], reached through
//! `session.extension::<DesktopFolderState>()` and dropped with the session, so
//! opening another folder starts every cell below empty: nothing here is keyed
//! by folder path, and a task that outlives its folder can only write into the
//! cells of the session it was started under.

use crate::build::manifest::change_set::ChangeSet;
use crate::build::manifest::SealedManifest;
use crate::system::folder_session::FolderSession;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;

#[derive(Default)]
pub struct DesktopFolderState {
    /// Per-site async mutexes that serialize concurrent event-sync calls.
    ///
    /// Both the post-publish path and the panel-open command can run
    /// `sync_events` for the same site at once. Without serialization both read
    /// the same cursor, pull the same batch, and append duplicate rows to
    /// events.jsonl.
    events_sync_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,

    /// Sealed manifest produced by the most recent build's seal+persist task.
    ///
    /// `SealedManifest` is `Clone`, so deploy clones out without taking
    /// ownership, leaving the slot intact for later deploys without a rebuild.
    /// Empty until the first successful seal; deploy treats empty as a hard
    /// error, because falling back to disk would reintroduce an empty-manifest
    /// race.
    pub current_sealed_manifest: AsyncMutex<Option<SealedManifest>>,

    /// What publishing right now would change on the live site, as of the most
    /// recent seal: a read model over `current_sealed_manifest` and the on-disk
    /// publish record, cached so a webview that boots between builds can pull
    /// the answer instead of showing nothing until the next rebuild.
    ///
    /// Paired with `current_sealed_manifest`: the counts describe the manifest
    /// deploy would publish, so a seal that fails to materialize clears
    /// neither. Recomputed whenever either input moves (a seal, a landed
    /// publish). Empty before the first seal, and after a publish that landed
    /// with no manifest advertised, where "no answer yet" is the only thing
    /// that is never false.
    change_set: AsyncMutex<Option<ChangeSet>>,

    /// Completion-scoped page-change summary for a publish that just landed,
    /// keyed by `target` (`moss:<site_id>`) so an overlapping publish to a
    /// different target never donates its summary to this one's receipt.
    /// Written by `AppPorts::after_landing`, read-and-cleared where the receipt
    /// is built.
    page_change_summary_stash: Mutex<HashMap<String, moss_build::deploy::change_record::PageChangeSummary>>,

    /// The most recent moss-hosting verification verdict.
    ///
    /// Written by the verification burst just before it announces the same
    /// verdict over the event bus; read by `get_publish_verdict` for the email
    /// composer, which boots in a separate webview and cannot receive the
    /// verdict as an in-memory argument. `push_site` clears it at the start of
    /// every publish, so a verdict from the previous publish never gates a new
    /// article's Send button.
    latest_moss_verdict: Mutex<Option<moss_build::types::events::PublishVerdict>>,

    /// The running Ghost import, if any.
    pub ghost_import: Mutex<Option<Arc<crate::vault::ghost_browser::Active>>>,
}

impl DesktopFolderState {
    /// The per-site mutex serializing event-sync calls, made on first use.
    pub fn events_sync_lock(&self, site_id: &str) -> Arc<AsyncMutex<()>> {
        let mut map = self.events_sync_locks.lock().unwrap();
        map.entry(site_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    /// Store a seal's verdict about the publish change set.
    ///
    /// `None` is "this tail has nothing to say", not "there is nothing to
    /// publish": the standing set stays, because the manifest it describes
    /// stands too. A tail says nothing when its generation never materialized,
    /// or when a newer build already published its own, correct answer. Hands
    /// back what it stored, so the caller pushes exactly that.
    pub async fn apply_change_set(&self, verdict: Option<ChangeSet>) -> Option<ChangeSet> {
        let change_set = verdict?;
        *self.change_set.lock().await = Some(change_set.clone());
        Some(change_set)
    }

    /// Mark the standing change set stale because a seal of `generation_id`
    /// exists that deploy has not adopted yet. Touches no counts, so the set
    /// still pairs with `current_sealed_manifest`; the tail's
    /// [`apply_change_set`](Self::apply_change_set) replaces the whole set and
    /// with it the mark.
    ///
    /// A seal of the adopted generation (a save that changed no output) leaves
    /// the set alone. Hands back the set to push, or `None` when nothing
    /// changed.
    pub async fn mark_change_set_pending(&self, generation_id: &str) -> Option<ChangeSet> {
        let adopted_same = self
            .current_sealed_manifest
            .lock()
            .await
            .as_ref()
            .is_some_and(|m| m.generation_id() == generation_id);
        if adopted_same {
            return None;
        }
        let mut slot = self.change_set.lock().await;
        let set = slot.as_mut()?;
        if set.pending {
            return None;
        }
        set.pending = true;
        Some(set.clone())
    }

    /// Drop the stored change set, for the one moment the pairing rule does not
    /// cover: a publish landed with no manifest advertised, so there is nothing
    /// to diff the new record against. `None` ("no answer yet") is honest where
    /// a stale answer is not.
    pub async fn clear_change_set(&self) {
        *self.change_set.lock().await = None;
    }

    /// What publishing this folder would change, or the blank answer.
    pub async fn change_set(&self) -> ChangeSet {
        self.change_set.lock().await.clone().unwrap_or_default()
    }

    /// Stash `target`'s page-change summary, overwriting any prior entry: only
    /// the summary from the publish currently landing is ever useful.
    pub fn stash_page_change_summary(
        &self,
        target: &str,
        summary: moss_build::deploy::change_record::PageChangeSummary,
    ) {
        self.page_change_summary_stash.lock().unwrap().insert(target.to_string(), summary);
    }

    /// Read and clear `target`'s stashed summary. `None` on a miss: no
    /// `after_landing` fired for this target since the last read.
    pub fn take_page_change_summary(
        &self,
        target: &str,
    ) -> Option<moss_build::deploy::change_record::PageChangeSummary> {
        self.page_change_summary_stash.lock().unwrap().remove(target)
    }

    /// The most recent moss-hosting verdict, or `None` before the first burst
    /// completes. Cloned rather than taken: the composer's boot pull and a live
    /// re-render both need to see the same verdict.
    pub fn latest_moss_verdict(&self) -> Option<moss_build::types::events::PublishVerdict> {
        self.latest_moss_verdict.lock().unwrap().clone()
    }

    /// Set (`Some`) or clear (`None`) the stashed moss-hosting verdict.
    pub fn set_latest_moss_verdict(&self, verdict: Option<moss_build::types::events::PublishVerdict>) {
        *self.latest_moss_verdict.lock().unwrap() = verdict;
    }
}

/// The current session when it is the one open on `folder`. An entry point that
/// is handed a folder path by the frontend resolves it here once and carries the
/// session from then on.
pub fn session_for(folder: &Path) -> Option<Arc<FolderSession>> {
    crate::system::folder_session::registry().current().filter(|s| s.folder == folder)
}

/// [`session_for`], or a standalone session when `folder` is not the open one:
/// for work that builds a folder no window has open, as a headless build does.
pub fn session_or_standalone(folder: &Path) -> Arc<FolderSession> {
    session_for(folder).unwrap_or_else(|| FolderSession::new(folder.to_path_buf()))
}

/// The current session when it is the one open on `folder`, else `folder`
/// opened now. For an entry point that may be the first thing to reach a folder.
pub async fn session_or_open(folder: &Path) -> Arc<FolderSession> {
    let registry = crate::system::folder_session::registry();
    match session_for(folder) {
        Some(session) => session,
        None => registry.open(folder).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_build::types::events::{PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState};

    fn a_change_set(edited: u32) -> ChangeSet {
        ChangeSet { classified: true, edited, ..Default::default() }
    }

    fn a_verdict() -> PublishVerdict {
        PublishVerdict {
            target: PublishTarget::Moss,
            folder: "/vault/a".to_string(),
            state: PublishVerdictState::Live,
            origin: PublishVerdictOrigin::Publish,
            generation: "gen1".to_string(),
            url: "https://example.mosspub.com/".to_string(),
            http_code: Some("200".to_string()),
            bootstrap_pct: None,
            pages: Vec::new(),
        }
    }

    #[test]
    fn an_events_sync_lock_is_shared_per_site() {
        let state = DesktopFolderState::default();
        assert!(Arc::ptr_eq(&state.events_sync_lock("site-a"), &state.events_sync_lock("site-a")));
        assert!(!Arc::ptr_eq(&state.events_sync_lock("site-a"), &state.events_sync_lock("site-b")));
    }

    #[tokio::test]
    async fn an_events_sync_lock_serializes_concurrent_access() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let state = Arc::new(DesktopFolderState::default());
        let counter = Arc::new(AtomicUsize::new(0));
        let task = || {
            let (state, counter) = (state.clone(), counter.clone());
            tokio::spawn(async move {
                let lock = state.events_sync_lock("my-site");
                let _guard = lock.lock().await;
                counter.fetch_add(1, Ordering::SeqCst)
            })
        };
        let (v1, v2) = tokio::try_join!(task(), task()).unwrap();
        assert_ne!(v1, v2, "tasks must have run sequentially, not concurrently");
        assert_eq!(counter.load(Ordering::SeqCst), 2, "both tasks must complete");
    }

    /// A tail with nothing to say (a failed materialize, or a superseded tail
    /// whose newer sibling already published the right answer) leaves the set
    /// standing, because the sealed manifest stands too. Only a landed publish
    /// clears it.
    #[tokio::test]
    async fn a_silent_seal_leaves_the_change_set_standing_and_a_publish_clears_it() {
        let state = DesktopFolderState::default();
        let _ = state.apply_change_set(Some(a_change_set(2))).await;

        let _ = state.apply_change_set(None).await;
        assert_eq!(state.change_set().await.edited, 2, "a seal that cannot describe a publish must not erase the one that can");

        state.clear_change_set().await;
        assert!(!state.change_set().await.classified);
    }

    #[test]
    fn the_moss_verdict_round_trips_and_clears() {
        let state = DesktopFolderState::default();
        assert_eq!(state.latest_moss_verdict(), None);

        state.set_latest_moss_verdict(Some(a_verdict()));
        assert_eq!(state.latest_moss_verdict(), Some(a_verdict()));

        state.set_latest_moss_verdict(None);
        assert_eq!(state.latest_moss_verdict(), None, "a new publish must clear the previous verdict");
    }

    /// The cells belong to the session, so a folder opened later starts blank
    /// and a task still holding the earlier session writes only into its own.
    #[tokio::test]
    async fn each_session_has_its_own_cells() {
        let (a, b) = (FolderSession::new("/vault/a".into()), FolderSession::new("/vault/b".into()));
        a.extension::<DesktopFolderState>().set_latest_moss_verdict(Some(a_verdict()));
        let _ = a.extension::<DesktopFolderState>().apply_change_set(Some(a_change_set(3))).await;

        assert_eq!(b.extension::<DesktopFolderState>().latest_moss_verdict(), None);
        assert!(!b.extension::<DesktopFolderState>().change_set().await.classified);
        assert_eq!(a.extension::<DesktopFolderState>().change_set().await.edited, 3);
    }
}
