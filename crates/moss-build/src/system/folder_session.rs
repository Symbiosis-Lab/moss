//! Per-folder session: owns UiBound work and is cancelled on window close.
//!
//! Cancellation has a single source of
//! truth: the session's `cancel` token, fired by the close handler in
//! `system/utils.rs`. Three classes of consumers attach:
//!
//! 1. New code: `await session.cancel.cancelled()` directly.
//! 2. AtomicBool consumers: bridged via `bridge_to_atomic` at construction.
//! 3. Legacy `*ConversionState` types with their own `.cancel()` API:
//!    bridged via `bridge_call` (see `build_with_preview_window`).
//!
//! `spawn_ui_bound` is scaffolding for future code that wants to spawn a
//! cancellable task into the session's `JoinSet`. Today the JoinSet is
//! empty in production — UiBound work takes a [`UiBoundHold`] instead.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

mod derived_work;
pub use derived_work::{DerivedWorkGate, Encoder};
#[cfg(test)]
pub(crate) use derived_work::CorePool;

pub struct FolderSession {
    pub folder: PathBuf,
    pub id: SessionId,
    /// The registry's current id; this session is current while it holds `id`.
    current_id: Arc<AtomicU64>,
    /// Per-folder state a host keeps, one value per type, dropped with the
    /// session. See [`extension`](Self::extension).
    extensions: StdMutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    pub cancel: CancellationToken,
    preview_requirement: StdMutex<Option<PreviewRequirement>>,
    tasks: Mutex<JoinSet<()>>,
    /// Tasks the cancel bridges park for the session's life, which a test
    /// waiting for its runtime to go quiet must not count as work.
    #[cfg(test)]
    parked: Arc<AtomicU32>,
    /// Counter of in-flight UiBound work (build, image/video conversion,
    /// asset copy). Used by `wait_for_in_flight_work` and the window-close
    /// handler to decide whether to wait for the folder's work to drain.
    /// Folder-scoped (per-FolderSession) so two folders cannot conflate
    /// each other's progress.
    ///
    /// A plain level is enough because the build is FROZEN for the duration of
    /// a publish: `build_shell/watch.rs::attempt_admitted_rebuild`
    /// admits nothing while `deploy::publish_in_flight()`, so the set the
    /// drain waits on can only shrink and the level reaches zero. The
    /// monotonic `admitted`/`completed` totals that briefly lived here existed
    /// to survive admissions *during* the wait; they were fungible (any task's
    /// completion credited any other's snapshot), so they could bound
    /// genuinely-old site-sized work by a 300 s settle timer — an I1
    /// violation. The freeze removes the premise; do not reintroduce them.
    ui_bound: AtomicU32,
    /// The part of `ui_bound` that is a picture or video batch: busy for
    /// seconds to minutes, where a build or a seal is busy for about one.
    converting: AtomicU32,
    /// Serializes access to the folder's mutable `.moss/build.nosync/staging/`
    /// directory between (a) a build's synchronous stage-writing span
    /// (`generate_blocking_content` through notebook processing, in
    /// `build/pipeline.rs::build_inner`) and (b) a PRIOR generation's
    /// detached seal task reading/deleting from that SAME directory
    /// (`ship_phase` + the stale-file/dir cleanup in
    /// `build.rs::advertise_sealed`) — both of which run only AFTER
    /// `await_completion`, i.e. after the rebuild worker has moved on from
    /// this build (see `build_shell/watch.rs::attempt_admitted_rebuild`).
    ///
    /// Without this, a new rebuild's writes into `staging/` can interleave
    /// with a previous generation's still-running seal task reading from —
    /// or deleting stale entries in — that same directory, producing a
    /// generation that gets silently promoted to `current` despite being a
    /// torn mix of two builds' content (or directly deleting a live-served
    /// file out from under a request).
    ///
    /// Deliberately narrower than `ui_bound`: it is held only across the
    /// fast synchronous stage-writing span (through notebook processing),
    /// NEVER across the slow `await_completion` media-conversion wait or
    /// the genuinely-async background image/video/asset workers — so
    /// back-to-back text edits are never throttled by video/image
    /// encoding, only by (at most) one prior generation's
    /// materialize+cleanup pass.
    ///
    /// `Arc`-wrapped so [`FolderSessionRegistry::open`] can CARRY IT FORWARD
    /// into the next session on a reopen of the same folder, instead of
    /// minting a fresh, unrelated `Mutex`. The lock's whole job is
    /// serializing writes to a physical directory (`stage_dir`) that does
    /// not change identity across a reopen — only the session (cancellation,
    /// UI-bound counter) does. A fresh `Mutex` per session would let a build
    /// still running under the prior session and a build admitted under the
    /// new one write `stage_dir` with no exclusion between them at all. See
    /// `tests::reopen_shares_the_stage_write_lock` below.
    stage_write_lock: Arc<Mutex<()>>,
    /// The sweep's "project unavailable" verdict (watcher-reliability design,
    /// 2026-08-18, "Root-gone is a verdict, not a mechanism"): consecutive
    /// root-unreadable sweep passes put the folder here, and a readable pass
    /// clears it. The vault root being gone, renamed, or provider-flapped is
    /// never a rebuild — every disappearance verdict is masked while this
    /// would be true, so the failure mode is one log line, not a storm.
    ///
    /// State only, like the worker's `degraded` flag: nothing gates on it.
    /// The sweep reads it every tick and surfaces transitions to the preview
    /// as `FolderHealthChanged` — the full-window project-unavailable state.
    unavailable: AtomicBool,
    /// The host's Live/Background signal, once a watch attaches one. Read
    /// through [`DerivedWorkGate`]; see `folder_session/derived_work.rs`.
    cadence: derived_work::CadenceSlot,
    /// The variant registry a headless host's builds and preview server share
    /// (`BuildServices::headless_for`). Each watch rebuild gets new host
    /// ports, and the server keeps the registry it started with, so the
    /// registry has to outlive any one build. Carried across a reopen like
    /// `stage_write_lock`, since a running server still holds it.
    assets: Arc<crate::types::assets::AssetRegistry>,
    /// The sharing cards this folder's builds owe.
    cards: Arc<crate::build::page::og_card::queue::CardQueue>,
}

/// The page the preview currently requests. An unresolved source stays pending;
/// a generated page requires proof that this build emitted its URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRequirement {
    pub url_path: String,
    pub source: PreviewSource,
    /// Changes whenever the requested page or its resolved source changes.
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewSource {
    /// A source lookup is still in flight or could not be completed.
    Unresolved,
    /// A source file within the selected folder, by its logical path.
    File(String),
    /// The resolver found no source. The build must still prove this URL has
    /// a current generated output before it can call the page ready.
    Generated,
}

#[cfg(test)]
#[path = "folder_session/preview_requirement_tests.rs"]
mod preview_requirement_tests;

/// See [`FolderSession::hold_ui_bound`].
pub struct UiBoundHold(Arc<FolderSession>);

impl Drop for UiBoundHold {
    fn drop(&mut self) {
        self.0.ui_bound.fetch_sub(1, Ordering::SeqCst);
    }
}

/// See [`FolderSession::hold_converting`].
pub struct ConvertingHold(UiBoundHold);

impl Drop for ConvertingHold {
    fn drop(&mut self) {
        (self.0).0.converting.fetch_sub(1, Ordering::SeqCst);
    }
}

impl FolderSession {
    /// A session no registry holds as current, current to itself for its whole
    /// life: for work on a folder no window has open. It still takes the
    /// folder's one stage lock, so it is never a second writer beside the
    /// current session on the same folder.
    pub fn new(folder: PathBuf) -> Arc<Self> {
        let id = SessionId::mint();
        let stage_write_lock = registry().stage_lock(&folder);
        Self::build(id, Arc::new(AtomicU64::new(id.0)), folder, stage_write_lock, Arc::default())
    }

    fn build(
        id: SessionId,
        current_id: Arc<AtomicU64>,
        folder: PathBuf,
        stage_write_lock: Arc<Mutex<()>>,
        assets: Arc<crate::types::assets::AssetRegistry>,
    ) -> Arc<Self> {
        Arc::new(Self {
            folder,
            id,
            current_id,
            extensions: StdMutex::default(),
            cancel: CancellationToken::new(),
            preview_requirement: StdMutex::new(None),
            tasks: Mutex::new(JoinSet::new()),
            #[cfg(test)]
            parked: Arc::default(),
            ui_bound: AtomicU32::new(0),
            converting: AtomicU32::new(0),
            stage_write_lock,
            unavailable: AtomicBool::new(false),
            cadence: Default::default(),
            assets,
            cards: Arc::default(),
        })
    }

    /// Whether this is still the open folder. Work that outlived its session
    /// checks this, under the stage lock, before it writes the folder.
    pub fn is_current(&self) -> bool {
        self.current_id.load(Ordering::SeqCst) == self.id.0
    }

    /// This session's `T`, made with `T::default()` on first use.
    pub fn extension<T: Default + Send + Sync + 'static>(&self) -> Arc<T> {
        let mut slots = self.extensions.lock().unwrap();
        let slot = slots.entry(TypeId::of::<T>()).or_insert_with(|| Arc::new(T::default())).clone();
        drop(slots);
        slot.downcast().expect("an extension slot holds the type it is keyed by")
    }

    pub(crate) fn cards(&self) -> Arc<crate::build::page::og_card::queue::CardQueue> {
        self.cards.clone()
    }

    /// See the `assets` field. The desktop GUI host does not read it yet; it
    /// keeps a registry of its own.
    pub fn assets(&self) -> Arc<crate::types::assets::AssetRegistry> {
        self.assets.clone()
    }

    /// Replace the current page requirement. Returns whether it changed, so
    /// repeated bridge echoes do not schedule duplicate work.
    pub fn set_preview_requirement(&self, url_path: String, mut source: PreviewSource) -> Result<bool, String> {
        if !url_path.starts_with('/') || url_path.starts_with("//") || url_path.contains(['?', '#']) {
            return Err("Preview URL must be a root-relative pathname".into());
        }
        if url_path != "/" {
            crate::build::served_path::ServedPath::from_source(url_path.trim_start_matches('/'))
                .map_err(|_| "Preview URL contains an invalid path".to_string())?;
        }
        if let PreviewSource::File(file) = &source {
            if Path::new(file).is_absolute() {
                return Err("Preview source must be root-relative".into());
            }
            let path = self.folder.join(file);
            let absolute = path.to_str().ok_or("Preview source path is not valid UTF-8")?;
            crate::vault::fs::validate_entry_path(&self.folder, absolute)?;
            // The build keys sources by their logical path; the editor may hand over the disk's spelling.
            source = PreviewSource::File(crate::build::scan::path_collision::logical_path(file));
        }
        let mut current = self.preview_requirement.lock().unwrap();
        if current.as_ref().is_some_and(|old| old.url_path == url_path && old.source == source) { return Ok(false); }
        let revision = current.as_ref().map_or(1, |old| old.revision.saturating_add(1));
        *current = Some(PreviewRequirement { url_path, source, revision });
        Ok(true)
    }

    /// `None` only before a page was selected; the build then elects its home.
    pub fn preview_requirement(&self) -> Option<PreviewRequirement> {
        self.preview_requirement.lock().unwrap().clone()
    }

    /// Acquire the stage-write guard from async code — the detached seal
    /// task's post-`await_completion` tail (`ship_phase` + stale-file/dir
    /// cleanup in `advertise_sealed`).
    pub async fn lock_stage_write(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.stage_write_lock.lock().await
    }

    /// Acquire the stage-write guard from sync code running on tokio's
    /// blocking pool (`build_inner`, invoked exclusively via
    /// `tokio::task::spawn_blocking`). Guards the build's own synchronous
    /// stage-dir writes against a prior generation's still-running seal
    /// tail.
    ///
    /// # Panics
    /// Panics if called outside a blocking-pool context (e.g. directly from
    /// a plain `async fn` body without `spawn_blocking`) — see
    /// `tokio::sync::Mutex::blocking_lock`.
    pub fn blocking_lock_stage_write(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.stage_write_lock.blocking_lock()
    }

    /// The stage-write guard, or `None` once another opening replaced this one.
    /// The check runs under the lock, which the next opening of this folder
    /// shares, so a write it admits completes before that opening's first
    /// stage read.
    pub async fn lock_stage_if_current(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        let guard = self.stage_write_lock.lock().await;
        self.is_current().then_some(guard)
    }

    /// [`lock_stage_if_current`](Self::lock_stage_if_current) from the
    /// blocking pool.
    pub fn blocking_lock_stage_if_current(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        let guard = self.stage_write_lock.blocking_lock();
        self.is_current().then_some(guard)
    }

    /// Non-blocking probe of the stage-write guard — the rebuild worker's
    /// try-admission (phase 1b of the watcher-reliability design: "the worker
    /// admits the next build only if `stage_write_lock.try_lock()` succeeds").
    /// `None` means a prior generation's seal tail (or a wedged build) still
    /// holds it; the worker re-parks the request instead of queueing a
    /// blocking-pool thread behind the holder.
    pub fn try_lock_stage_write(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        self.stage_write_lock.try_lock().ok()
    }

    /// Marks the folder busy until the hold drops, the only way to raise or
    /// lower the count: a panic or an early return cannot leave the folder
    /// looking busy for good, which would stall every later publish.
    pub fn hold_ui_bound(self: &Arc<Self>) -> UiBoundHold {
        self.ui_bound.fetch_add(1, Ordering::SeqCst);
        UiBoundHold(self.clone())
    }

    pub fn has_ui_bound(&self) -> bool {
        self.ui_bound.load(Ordering::SeqCst) > 0
    }

    /// [`hold_ui_bound`](Self::hold_ui_bound) for a picture or video batch,
    /// which [`is_converting`](Self::is_converting) also reports.
    pub fn hold_converting(self: &Arc<Self>) -> ConvertingHold {
        self.converting.fetch_add(1, Ordering::SeqCst);
        ConvertingHold(self.hold_ui_bound())
    }

    pub fn is_converting(&self) -> bool {
        self.converting.load(Ordering::SeqCst) > 0
    }

    /// Flip the "project unavailable" verdict; returns the previous value so
    /// the sweep logs each transition exactly once. See the field doc.
    pub fn set_unavailable(&self, v: bool) -> bool {
        self.unavailable.swap(v, Ordering::SeqCst)
    }

    pub fn is_unavailable(&self) -> bool {
        self.unavailable.load(Ordering::SeqCst)
    }

    /// Spawn a UiBound future. Cancelled on window close.
    pub async fn spawn_ui_bound<F>(&self, fut: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let token = self.cancel.clone();
        self.tasks.lock().await.spawn(async move {
            tokio::select! {
                _ = token.cancelled() => {}
                _ = fut => {}
            }
        });
    }

    /// Bridge: forward this session's cancel token to a legacy AtomicBool flag.
    /// Spawns one detached task that flips the flag when the token fires.
    /// Useful for new `Arc<AtomicBool>` flags that are not wrapped in a
    /// `*ConversionState`. For legacy state objects with their own `.cancel()`
    /// API, use `bridge_call` instead.
    ///
    /// Two-phase semantics:
    ///
    /// 1. **Synchronous seed.** If the token is already cancelled at the
    ///    call site, the flag is stored `true` BEFORE spawning the bridge
    ///    task. This eliminates a race where a synchronous consumer
    ///    (`spawn_blocking` runner that never yields) could observe `false`
    ///    on its first `Ordering::SeqCst` load because the bridge task
    ///    hadn't been polled yet.
    /// 2. **Async bridge.** Spawns a task that awaits `cancelled().await`
    ///    and stores `true` when the token fires — handles the
    ///    "cancelled DURING run" case (folder switch mid-conversion,
    ///    deploy cancel button, etc.) that the synchronous seed cannot
    ///    cover by construction.
    ///
    /// Callers MUST NOT add their own pre-seed; this seam owns the race
    /// elimination contract. Adding a second seed is harmless but
    /// indicates a misunderstanding of the seam — flag it in review.
    pub fn bridge_to_atomic(&self, flag: Arc<AtomicBool>) {
        if self.cancel.is_cancelled() {
            flag.store(true, Ordering::SeqCst);
        }
        self.bridge_call(move || flag.store(true, Ordering::SeqCst));
    }

    /// Bridge: call a closure when the cancel token fires.
    ///
    /// Used to forward cancellation to legacy state objects with their own
    /// `.cancel()` API (e.g., `VideoConversionState`). Spawns one detached
    /// task per call that awaits the token and then runs the closure.
    pub fn bridge_call(&self, on_cancel: impl FnOnce() + Send + 'static) {
        let token = self.cancel.clone();
        #[cfg(test)]
        let parked = Parked::new(&self.parked);
        tokio::spawn(async move {
            token.cancelled().await;
            #[cfg(test)]
            drop(parked);
            on_cancel();
        });
    }

    /// How many tasks [`bridge_call`](Self::bridge_call) has parked that
    /// the cancel token has not yet released.
    #[cfg(test)]
    pub(crate) fn parked_tasks(&self) -> usize {
        self.parked.load(Ordering::SeqCst) as usize
    }

    /// Fire cancel and drain the JoinSet within `grace`, then drop the
    /// folder's seal debounce lane (`build::seal_phase::evict`) and the cache
    /// publications still queued for it, which are keyed by folder rather than
    /// owned by this session and would otherwise outlive it. Returns the number of tasks that did not finish before
    /// the grace window expired.
    pub async fn shutdown(self: Arc<Self>, grace: Duration) -> usize {
        self.cancel.cancel();
        let mut tasks = self.tasks.lock().await;
        let mut leaked = 0usize;
        let deadline = tokio::time::Instant::now() + grace;
        loop {
            tokio::select! {
                next = tasks.join_next() => match next {
                    None => break,
                    Some(_) => continue,
                },
                _ = tokio::time::sleep_until(deadline) => {
                    leaked = tasks.len();
                    tasks.abort_all();
                    break;
                }
            }
        }
        crate::build::seal_phase::evict(&self.folder);
        // Queued cache publications hold leases that keep the cache from being
        // collected; a closed folder's are redone by its next build.
        crate::build::cloud_readiness::storage::drop_cache_publications_under(std::path::Path::new(&self.folder));
        leaked
    }

    /// [`shutdown`](Self::shutdown) with the registry's grace, for a session
    /// that was replaced. A task blocking a thread cannot be aborted and is
    /// counted here too; it can only write through this retired session.
    async fn retire(self: Arc<Self>) {
        let folder = self.folder.clone();
        let leaked = self.shutdown(SHUTDOWN_GRACE).await;
        if leaked > 0 {
            log::warn!("folder session for {} closed with leaked={leaked} task(s) aborted", folder.display());
        }
    }
}

/// Identifies one opening of a folder. Opening the same folder twice gives two
/// ids, so work started under the first can tell it is no longer current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(u64);

impl SessionId {
    fn mint() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub fn get(self) -> u64 { self.0 }
}

/// How long a replaced session's tasks get to stop before they are aborted.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// The one current folder session of a process. A folder is reached through
/// the session that opened it, never looked up by its path: work started under
/// a session carries that session, so a late result can only land in it.
#[derive(Default)]
pub struct FolderSessionRegistry {
    current: StdMutex<Option<Arc<FolderSession>>>,
    /// The id of the current session, shared with every session this registry
    /// made, so [`FolderSession::is_current`] needs no registry lookup.
    current_id: Arc<AtomicU64>,
    /// The newest id handed out by [`request`](Self::request).
    latest: AtomicU64,
    opening: Mutex<()>,
    /// One stage lock per folder on disk, shared by every opening of it, so
    /// A, then B, then A again still excludes the first A's last write.
    stage_locks: StdMutex<HashMap<PathBuf, std::sync::Weak<Mutex<()>>>>,
}

/// The process-global registry (2026-08-24 extension: lifetime
/// differences live in the `FolderSession`, and the session must therefore be
/// reachable without an `AppHandle`). Until then this was `app.manage`d, which
/// made every headless path session-less by construction — the watcher's
/// sweep fabricated standalone sessions and the seal tail had no lock to
/// take. Same pattern as the search lane's `LANES` and the sweep's own
/// `SWEEPS`: a `Mutex`-guarded map whose one instance is the process.
static REGISTRY: std::sync::OnceLock<FolderSessionRegistry> = std::sync::OnceLock::new();

pub fn registry() -> &'static FolderSessionRegistry {
    REGISTRY.get_or_init(FolderSessionRegistry::default)
}

impl FolderSessionRegistry {
    pub fn new() -> Self { Self::default() }

    /// The current session, for entry points only (a command, the CLI's start,
    /// the watcher's arm). Work they start carries the handle from here on.
    pub fn current(&self) -> Option<Arc<FolderSession>> {
        self.current.lock().unwrap().clone()
    }

    /// Claim the next open before anything slow runs (a dialog, a guard), so an
    /// open that began earlier and resumes later loses to this one in
    /// [`open_requested`](Self::open_requested).
    pub fn request(&self) -> SessionId {
        let id = SessionId::mint();
        self.latest.fetch_max(id.0, Ordering::SeqCst);
        id
    }

    /// Whether `id` is still the newest open requested.
    pub fn is_latest(&self, id: SessionId) -> bool {
        self.latest.load(Ordering::SeqCst) == id.0
    }

    /// Make `folder` current now.
    pub async fn open(&self, folder: &Path) -> Arc<FolderSession> {
        let _serial = self.opening.lock().await;
        let id = self.request();
        self.swap_in(id, folder)
    }

    /// Make `folder` current under the id [`request`](Self::request) gave,
    /// unless a later open was requested meanwhile: the latest open wins.
    pub async fn open_requested(&self, id: SessionId, folder: &Path) -> Option<Arc<FolderSession>> {
        let _serial = self.opening.lock().await;
        if !self.is_latest(id) { return None; }
        Some(self.swap_in(id, folder))
    }

    /// Called under `opening`. Never waits for the old session: its shutdown
    /// runs detached and logs what it had to abort.
    fn swap_in(&self, id: SessionId, folder: &Path) -> Arc<FolderSession> {
        let prior = self.current();
        // A reopen of the same folder keeps the lock over its one `.moss/`
        // stage and the variant registry a running preview server holds.
        let assets = prior.as_ref().filter(|p| p.folder == folder).map(|p| p.assets.clone()).unwrap_or_default();
        let stage_write_lock = self.stage_lock(folder);
        // The new session's stage reads and writes take the very lock the old
        // one's writes hold while they check `is_current`. An old write that
        // saw itself current therefore finishes before the new session's
        // first stage read, and is simply the folder's last write; one that
        // checks after this swap is skipped. The swap itself does not take
        // the lock, so a wedged build cannot hold up an open.
        let session = FolderSession::build(id, self.current_id.clone(), folder.to_path_buf(), stage_write_lock, assets);
        *self.current.lock().unwrap() = Some(session.clone());
        self.current_id.store(id.0, Ordering::SeqCst);
        if let Some(prior) = prior {
            tokio::spawn(prior.retire());
        }
        session
    }

    /// The folder's stage lock: keyed by path because it guards the directory,
    /// not the session.
    fn stage_lock(&self, folder: &Path) -> Arc<Mutex<()>> {
        let mut locks = self.stage_locks.lock().unwrap();
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(folder).and_then(std::sync::Weak::upgrade) { return lock; }
        let lock = Arc::default();
        locks.insert(folder.to_path_buf(), Arc::downgrade(&lock));
        lock
    }

    /// Empty the registry and hand back the session it held, for a workspace
    /// close or quit to shut down.
    pub fn close(&self) -> Option<Arc<FolderSession>> {
        let prior = self.current.lock().unwrap().take();
        self.current_id.store(0, Ordering::SeqCst);
        prior
    }
}


/// One task parked by a cancel bridge, counted until it is released.
#[cfg(test)]
struct Parked(Arc<AtomicU32>);

#[cfg(test)]
impl Parked {
    fn new(count: &Arc<AtomicU32>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

#[cfg(test)]
impl Drop for Parked {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_busy_until_its_last_hold_drops() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-1"));
        let (first, second) = (s.hold_ui_bound(), s.hold_ui_bound());
        drop(first);
        assert!(s.has_ui_bound());
        drop(second);
        assert!(!s.has_ui_bound());
    }

    /// The rebuild worker's try-admission probe: never blocks, answers "held"
    /// while any holder (seal tail or build) has the guard, and succeeds
    /// again the moment it is released.
    #[tokio::test]
    async fn try_lock_stage_write_probes_without_blocking() {
        let s = FolderSession::new(PathBuf::from("/tmp/test-try-lock"));
        let guard = s.lock_stage_write().await;
        assert!(
            s.try_lock_stage_write().is_none(),
            "the probe must report a held lock, not wait for it"
        );
        drop(guard);
        assert!(
            s.try_lock_stage_write().is_some(),
            "the probe must succeed once the holder releases"
        );
    }

    /// Reopening the same folder must inherit the PRIOR session's
    /// `stage_write_lock`, not mint a fresh, unrelated one — the reopen half
    /// of the seal-persist-race-404 class part 1 of the open-double-build fix
    /// left open. `open`'s shutdown of the prior
    /// session fires `cancel` and drains `tasks` (empty in production), but
    /// does NOT wait for `ui_bound` to reach zero — a build started under the
    /// prior session can still be running (unkillable — `spawn_blocking`)
    /// when the new session is handed back. Simulated here by simply holding
    /// the first session's guard across the reopen, standing in for that
    /// still-running build: the second session's probe must see it held.
    #[tokio::test]
    async fn reopen_shares_the_stage_write_lock() {
        let reg = FolderSessionRegistry::new();
        let folder = Path::new("/tmp/reopen-stage-lock-test");

        let first = reg.open(folder).await;
        let held = first.lock_stage_write().await; // stands in for an in-flight build

        let second = reg.open(folder).await;
        assert!(
            second.try_lock_stage_write().is_none(),
            "a reopen must inherit the prior session's stage_write_lock — a \
             build still running under the OLD session must block a build \
             admitted under the NEW one, not race it on an unrelated Mutex"
        );

        drop(held);
        assert!(
            second.try_lock_stage_write().is_some(),
            "the inherited lock must still work once the prior build releases it"
        );
        assert!(
            Arc::ptr_eq(&first.assets(), &second.assets()),
            "a reopen keeps the registry a running preview server already holds"
        );
    }

    /// Every session on a folder in this process, standalone or opened, takes
    /// the folder's one stage lock: a headless build of the open folder waits
    /// for the window's write instead of racing it.
    #[tokio::test]
    async fn sessions_on_one_folder_share_its_stage_lock() {
        let folder = PathBuf::from("/tmp/shared-stage-lock-test");
        let first = FolderSession::new(folder.clone());
        let held = first.lock_stage_write().await;
        let second = FolderSession::new(folder);
        assert!(second.try_lock_stage_write().is_none(), "a second session must not write beside the first");
        drop(held);
        assert!(second.try_lock_stage_write().is_some());
    }

    /// The inheritance above is keyed on folder path, not "whatever was
    /// registered" — opening a DIFFERENT folder while one is in flight must
    /// get its own, independent lock rather than blocking on an unrelated
    /// folder's build.
    #[tokio::test]
    async fn opening_a_different_folder_gets_its_own_stage_write_lock() {
        let reg = FolderSessionRegistry::new();
        let a = reg.open(Path::new("/tmp/reopen-stage-lock-test-a")).await;
        let _held = a.lock_stage_write().await;

        let b = reg.open(Path::new("/tmp/reopen-stage-lock-test-b")).await;
        assert!(
            b.try_lock_stage_write().is_some(),
            "a different folder's session must not inherit folder A's lock"
        );
    }

    /// Deterministic proof (no wall-clock/virtual-time dependency — pure
    /// cooperative-scheduling handshake) that `stage_write_lock` serializes
    /// a prior generation's seal-tail (`ship_phase` + stale cleanup) against
    /// the next rebuild's stage-writing phase — the seal-persist-race-404
    /// fix.
    ///
    /// Task A simulates the seal-tail: acquires the guard, signals that it
    /// holds it, then waits to be told to release. Task B simulates the
    /// next rebuild's stage-write phase: attempts to acquire the SAME guard
    /// while A still holds it. The test explicitly asserts B has logged
    /// NOTHING while A holds the lock (proving genuine mutual exclusion,
    /// not just lucky ordering), then releases A and confirms B only
    /// proceeds afterward.
    #[tokio::test]
    async fn stage_write_lock_serializes_seal_tail_against_next_rebuild_write() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-2"));
        let log: Arc<StdMutex<Vec<&'static str>>> = Arc::new(StdMutex::new(Vec::new()));
        let a_acquired = Arc::new(tokio::sync::Notify::new());
        let release_a = Arc::new(tokio::sync::Notify::new());

        // Task A simulates a build's detached seal-tail (ship_phase +
        // stale-file/dir cleanup in advertise_sealed): holds the guard
        // until explicitly told to release (analogous to walking/copying
        // staging/ taking real wall-clock time).
        let log_a = log.clone();
        let s_a = s.clone();
        let a_acquired_tx = a_acquired.clone();
        let release_a_rx = release_a.clone();
        let task_a = tokio::spawn(async move {
            let _guard = s_a.lock_stage_write().await;
            log_a.lock().unwrap().push("seal-tail-enter");
            a_acquired_tx.notify_one();
            release_a_rx.notified().await;
            log_a.lock().unwrap().push("seal-tail-exit");
        });

        // Wait until A actually holds the lock before spawning B.
        a_acquired.notified().await;

        // Task B simulates the NEXT rebuild's stage-writing phase
        // (generate_blocking_content..notebook processing in build_inner),
        // triggered by a file edit while A's seal-tail is still running.
        let log_b = log.clone();
        let s_b = s.clone();
        let task_b = tokio::spawn(async move {
            let _guard = s_b.lock_stage_write().await;
            log_b.lock().unwrap().push("next-rebuild-write-enter");
        });

        // Give the (single-threaded) executor a chance to poll B up to its
        // (blocking) lock acquisition. No real-time wait — just cooperative
        // yields — so this is not a wall-clock race.
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }

        // Prove B is genuinely blocked on the guard while A still holds it.
        assert_eq!(
            *log.lock().unwrap(),
            vec!["seal-tail-enter"],
            "next rebuild's stage-write must not proceed while the prior \
             generation's seal-tail still holds stage_write_lock"
        );

        release_a.notify_one();
        task_a.await.unwrap();
        task_b.await.unwrap();

        assert_eq!(
            *log.lock().unwrap(),
            vec!["seal-tail-enter", "seal-tail-exit", "next-rebuild-write-enter"],
            "the next rebuild's stage-dir write must not start until the prior \
             generation's seal-tail released stage_write_lock — otherwise the \
             two can interleave and corrupt the materialized generation"
        );
    }

    /// Proves the guard actually excludes across the real production
    /// interop: `build_inner` (pipeline.rs) acquires via
    /// `blocking_lock_stage_write()` on tokio's blocking pool, while
    /// `advertise_sealed` (build.rs) acquires via
    /// `lock_stage_write().await` from a plain async task. Both must
    /// exclude each other on the SAME underlying mutex, not just
    /// same-flavor callers (covered by the test above).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stage_write_lock_serializes_across_blocking_and_async_callers() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-3"));
        let log: Arc<StdMutex<Vec<&'static str>>> = Arc::new(StdMutex::new(Vec::new()));
        let acquired = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());

        // Async side simulates advertise_sealed's seal-tail.
        let s1 = s.clone();
        let log1 = log.clone();
        let acquired1 = acquired.clone();
        let release1 = release.clone();
        let async_task = tokio::spawn(async move {
            let _g = s1.lock_stage_write().await;
            log1.lock().unwrap().push("async-enter");
            acquired1.notify_one();
            release1.notified().await;
            log1.lock().unwrap().push("async-exit");
        });

        acquired.notified().await;

        // Blocking side simulates build_inner running on the blocking pool.
        let s2 = s.clone();
        let log2 = log.clone();
        let blocking_task = tokio::task::spawn_blocking(move || {
            let _g = s2.blocking_lock_stage_write();
            log2.lock().unwrap().push("blocking-enter");
        });

        // Bounded poll (real OS thread on the other side, so we can't use
        // cooperative yields as in the pure-async test above) proving the
        // blocking caller does not proceed while the async guard is held.
        // Same polling pattern as this file's existing
        // bridge_flips_atomic/bridge_call_invokes_closure tests.
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            *log.lock().unwrap(),
            vec!["async-enter"],
            "blocking_lock_stage_write() must not proceed while the async \
             lock_stage_write() guard is still held — they must share the \
             SAME underlying lock"
        );

        release.notify_one();
        async_task.await.unwrap();
        blocking_task.await.unwrap();

        assert_eq!(
            *log.lock().unwrap(),
            vec!["async-enter", "async-exit", "blocking-enter"]
        );
    }

    #[tokio::test]
    async fn cancellation_aborts_future() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-4"));
        let counter = Arc::new(AtomicU32::new(0));
        let c = counter.clone();
        s.spawn_ui_bound(async move {
            tokio::time::sleep(Duration::from_secs(60)).await;
            c.fetch_add(1, Ordering::SeqCst);
        }).await;
        s.clone().shutdown(Duration::from_millis(50)).await;
        assert_eq!(counter.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn fast_task_completes_within_grace() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-5"));
        let counter = Arc::new(AtomicU32::new(0));
        let c = counter.clone();
        s.spawn_ui_bound(async move {
            // tasks not selecting on cancel get aborted by JoinSet
            // so we demonstrate one that does the work first
            c.fetch_add(1, Ordering::SeqCst);
        }).await;
        // give the task a tick to run before we shutdown
        tokio::task::yield_now().await;
        let leaked = s.clone().shutdown(Duration::from_millis(500)).await;
        assert_eq!(leaked, 0);
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn bridge_flips_atomic() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-6"));
        let flag = Arc::new(AtomicBool::new(false));
        s.bridge_to_atomic(flag.clone());
        assert!(!flag.load(Ordering::SeqCst));
        s.cancel.cancel();
        // Bridge task is detached; give it a moment.
        for _ in 0..100 {
            if flag.load(Ordering::SeqCst) { break; }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(flag.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn bridge_call_invokes_closure() {
        let s = FolderSession::new(PathBuf::from("/tmp/folder-session-test-7"));
        let counter = Arc::new(AtomicU32::new(0));
        let c = counter.clone();
        s.bridge_call(move || { c.fetch_add(42, Ordering::SeqCst); });
        assert_eq!(counter.load(Ordering::SeqCst), 0);
        s.cancel.cancel();
        for _ in 0..100 {
            if counter.load(Ordering::SeqCst) > 0 { break; }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(counter.load(Ordering::SeqCst), 42);
    }

    #[tokio::test]
    async fn open_makes_the_folder_current_and_retires_the_one_before() {
        let reg = FolderSessionRegistry::new();
        let a = reg.open(Path::new("/tmp/open-a")).await;
        assert!(a.is_current() && !a.cancel.is_cancelled());
        let b = reg.open(Path::new("/tmp/open-b")).await;
        assert!(Arc::ptr_eq(&reg.current().unwrap(), &b));
        assert!(!a.is_current() && b.is_current());
        for _ in 0..100 {
            if a.cancel.is_cancelled() { break; }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(a.cancel.is_cancelled(), "the replaced session is shut down");
        assert!(reg.close().is_some_and(|s| Arc::ptr_eq(&s, &b)));
        assert!(reg.current().is_none() && !b.is_current());
    }

    /// A, then B, then A again while the first A's write, admitted before the
    /// switch, is still running: the second A's first stage read waits for it.
    #[tokio::test]
    async fn a_reopen_after_another_folder_waits_for_the_first_openings_write() {
        let reg = FolderSessionRegistry::new();
        let (folder_a, folder_b) = (Path::new("/tmp/aba-lock-a"), Path::new("/tmp/aba-lock-b"));
        let a1 = reg.open(folder_a).await;
        let writing = a1.lock_stage_if_current().await.expect("the first A is current");
        reg.open(folder_b).await;
        let a2 = reg.open(folder_a).await;
        assert!(a2.try_lock_stage_write().is_none(), "the second A must wait for the first A's write");
        drop(writing);
        assert!(a2.try_lock_stage_write().is_some());
    }

    #[test]
    fn a_session_no_registry_holds_is_current_to_itself() {
        let (a, b) = (FolderSession::new(PathBuf::from("/a")), FolderSession::new(PathBuf::from("/a")));
        assert!(a.is_current() && b.is_current());
        assert_ne!(a.id, b.id);
    }

    #[derive(Default)]
    struct Shown(StdMutex<Vec<&'static str>>);

    /// A, then B, then A again, while work started under the first A is still
    /// running. When it resolves it writes only into the session that started
    /// it: the second A's state and `.moss/` stage are untouched, and what it
    /// reports carries the first A's id.
    #[tokio::test]
    async fn work_of_an_earlier_opening_lands_only_in_its_own_session() {
        let root = tempfile::tempdir().unwrap();
        let (folder_a, folder_b) = (root.path().join("a"), root.path().join("b"));
        let stage = folder_a.join(".moss/stage-probe");
        std::fs::create_dir_all(folder_a.join(".moss")).unwrap();
        let reg = FolderSessionRegistry::new();
        let a1 = reg.open(&folder_a).await;
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let reported = Arc::new(StdMutex::new(Vec::new()));
        let work = tokio::spawn({
            let (session, reported, stage) = (a1.clone(), reported.clone(), stage.clone());
            async move {
                released.await.unwrap();
                session.extension::<Shown>().0.lock().unwrap().push("late result");
                reported.lock().unwrap().push(session.id);
                if let Some(_stage) = session.lock_stage_if_current().await {
                    std::fs::write(&stage, "late").unwrap();
                }
            }
        });

        reg.open(&folder_b).await;
        let a2 = reg.open(&folder_a).await;
        release.send(()).unwrap();
        work.await.unwrap();

        assert!(a2.extension::<Shown>().0.lock().unwrap().is_empty(), "the second A shows nothing of the first");
        assert_eq!(*a1.extension::<Shown>().0.lock().unwrap(), ["late result"]);
        assert!(!stage.exists(), "the first A must not write the second A's stage");
        assert_eq!(*reported.lock().unwrap(), [a1.id]);
        assert_ne!(a1.id, a2.id);
    }

    /// The open of A waits at a question (the nested-site guard) while B is
    /// opened. When A's open resumes it loses: B stays current.
    #[tokio::test]
    async fn an_open_that_resumes_after_a_later_one_loses() {
        let reg = FolderSessionRegistry::new();
        let a = reg.request();
        let b = reg.open_requested(reg.request(), Path::new("/tmp/latest-b")).await.unwrap();
        assert!(reg.open_requested(a, Path::new("/tmp/latest-a")).await.is_none());
        assert!(Arc::ptr_eq(&reg.current().unwrap(), &b));
        assert!(b.is_current());
    }

    /// Sets a flag when the future holding it is dropped, as an abort does.
    struct DroppedFlag(Arc<AtomicBool>);

    impl Drop for DroppedFlag {
        fn drop(&mut self) { self.0.store(true, Ordering::SeqCst); }
    }

    /// A task that ignores its cancel token does not hold up the next open.
    /// The replaced session's shutdown aborts it after the grace and warns
    /// with the count.
    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_hung_task_does_not_hold_up_the_next_open() {
        crate::build::cache::tests::install_capture();
        let folder_a = PathBuf::from("/tmp/hung-task-a-6f1c");
        let reg = FolderSessionRegistry::new();
        let a = reg.open(&folder_a).await;
        let aborted = Arc::new(AtomicBool::new(false));
        let flag = DroppedFlag(aborted.clone());
        a.tasks.lock().await.spawn(async move {
            let _flag = flag;
            std::future::pending::<()>().await;
        });

        let before = tokio::time::Instant::now();
        let b = reg.open(Path::new("/tmp/hung-task-b-6f1c")).await;
        assert_eq!(tokio::time::Instant::now(), before, "open(B) must not wait for A's tasks");
        assert!(b.is_current());
        assert!(!aborted.load(Ordering::SeqCst));

        tokio::time::sleep(SHUTDOWN_GRACE + Duration::from_millis(1)).await;
        for _ in 0..10 { tokio::task::yield_now().await; }
        assert!(aborted.load(Ordering::SeqCst), "the hung task is aborted after the grace");
        let warned = crate::build::cache::tests::logged_lines(log::Level::Warn, "hung-task-a-6f1c");
        assert!(warned.iter().any(|l| l.contains("leaked=1")), "{warned:?}");
    }
}
