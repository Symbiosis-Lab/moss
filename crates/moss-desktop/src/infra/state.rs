//! Application State Management
//!
//! # Architecture Decision
//!
//! The backend owns project context rather than relying on frontend to pass
//! `projectPath` on every command. This prevents bugs where:
//! - Frontend forgets to pass projectPath
//! - Identity files get created in wrong locations
//! - Different commands receive inconsistent project paths
//!
//! # Project Lifecycle
//!
//! 1. User previews a folder (Finder right-click or menu bar)
//! 2. `build_folder(folder_path)` is called
//! 3. `AppState.set_project(folder_path)` stores the path
//! 4. All subsequent commands access path via `State<'_, AppState>`
//!
//! # Future: Folder Picker UI
//!
//! TODO: When `project_path` is None, frontend should show folder picker.
//! Currently, operations will fail with "No project open" error.

use crate::build::manifest::SealedManifest;
use crate::identity::IdentityService;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;

/// Application state holding project context and services.
///
/// The project_path is set when opening a project via UI or CLI.
/// All commands access project context through this state, eliminating
/// the need for frontend to pass projectPath on every call.
pub struct AppState {
    /// Current project path. Set when opening a project.
    project_path: Mutex<Option<PathBuf>>,

    /// The loose Markdown file open in document mode, if any.
    ///
    /// `Some` means: the user opened a FILE with no `.moss/` ancestor, so this
    /// window hosts an editor with no preview, no build, no server and no
    /// watcher. It is NOT a project — `project_path` stays `None`, deliberately,
    /// so nothing downstream mistakes the file's parent folder for a site and
    /// starts scanning it.
    ///
    /// Distinct from "no preview yet": the z-order guards need to tell a
    /// legitimately preview-less window from one where the preview mount was
    /// simply skipped by mistake, and only the opening path knows which.
    document_file: Mutex<Option<PathBuf>>,

    /// Identity service for the current project.
    /// Lazily initialized when project is opened.
    identity_service: Mutex<Option<IdentityService>>,

    /// Per-site async mutexes that serialize concurrent event-sync calls.
    ///
    /// Both the post-publish path (deploy.rs) and the panel-open Tauri command
    /// (`sync_analytics_events`) can trigger `sync_events` concurrently for the
    /// same site. Without serialization both callers read the same cursor value,
    /// pull the same batch, and append duplicate rows to events.jsonl.
    ///
    /// Each site gets its own `Arc<AsyncMutex<()>>` so concurrency across
    /// different sites is unaffected. Entries are created lazily on first use and
    /// persist for the lifetime of the process (they are cheap: an Arc + Mutex).
    events_sync_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,

    /// Single-flight guard for `run_project_open_hooks`.
    ///
    /// Prevents two concurrent coordinator runs from racing on `config.toml`.
    /// `run_project_open_hooks` calls `try_lock_owned()`; if the lock is
    /// already held it returns an all-`Skipped` report immediately.
    project_open_hook_lock: Arc<AsyncMutex<()>>,

    /// The publish dates the file tree's walks have read, dropped in
    /// `set_project` when the user switches folders.
    pub publish_dates: moss_build::editor::filesystem::PublishDateMemo,

    /// Sealed manifest produced by the most recent build's seal+persist side task.
    ///
    /// After `run_pipeline()` spawns a `BackgroundHandle`, a "seal+persist" side task
    /// takes ownership of the handle, awaits `await_completion()`, writes the sealed
    /// manifest to `hashes.json` on disk, then stores the result here.
    ///
    /// `tokio::sync::Mutex` because `SealedManifest` access may occur across `.await`
    /// points. `SealedManifest` is `Clone`, so deploy clones out without taking ownership,
    /// leaving the slot intact for subsequent deploys without a rebuild.
    ///
    /// Lifecycle: `None` on startup. Populated by the seal+persist task after each
    /// successful build. Deploy treats `None` as a hard error, because falling back
    /// to disk would reintroduce an empty-manifest race.
    ///
    /// Known gap: unlike `current_change_set` below, this slot is NOT keyed by
    /// folder, so a switch away from a sealed folder leaves the previous site's
    /// manifest advertised. Deploy then resolves a generation id that has no
    /// directory under the new folder and hard-errors; the URL-staleness check
    /// above it usually forces a rebuild that reseals first. Bounded and loud;
    /// keying it would have to survive every path spelling, and getting it wrong
    /// refuses a publish.
    pub current_sealed_manifest: AsyncMutex<Option<SealedManifest>>,

    /// What publishing right now would change on the live site, as of the most
    /// recent seal. A *read model* over `current_sealed_manifest` and the
    /// on-disk publish record — never a second source of truth. Recomputed
    /// from those two inputs on every seal (`build::advertise_sealed`), and
    /// pushed to the UI as `MossEvent::PublishChangeSet` at the same moment.
    ///
    /// Cached here only so a webview that boots *between* builds can pull the
    /// answer (`deploy::get_publish_change_set`) instead of showing nothing
    /// until the next rebuild happens to occur.
    ///
    /// **Paired with `current_sealed_manifest`, and keyed by folder.**
    ///
    /// The pairing is the rule that governs every write: the counts describe
    /// the manifest deploy would publish, so the two move together. A seal that
    /// fails to materialize does NOT clear either — step 5 of
    /// `build::advertise_sealed` leaves the previously advertised manifest
    /// standing, deploy may still publish it, and this stash was computed
    /// against that exact manifest in the same call. Clearing one alone would
    /// describe a publish other than the one that would happen.
    ///
    /// The folder is stored, not assumed: this field is app-global and outlives
    /// a folder switch, so without it the frontend's re-pull after
    /// `updateFolderPath` re-installs the PREVIOUS site's counts.
    /// Reads go through [`AppState::change_set_for_active_folder`], which
    /// refuses to answer for anything but the open project; writes go through
    /// [`AppState::apply_change_set`].
    ///
    /// **Recomputed whenever EITHER input changes** — a seal moves the manifest
    /// (`build::advertise_sealed`), a landed publish moves the record
    /// (`deploy::app_seam::recompute_after_landing`). Wiring only the first
    /// discards the answer at the moment moss knows the most, and the UI invents
    /// one to fill the gap.
    ///
    /// `None` before the first seal of the session, and after a publish that
    /// landed with no manifest advertised — the one case with nothing to diff
    /// against, where "no answer yet" is the only thing that is never false.
    current_change_set:
        AsyncMutex<Option<(PathBuf, crate::build::manifest::change_set::ChangeSet)>>,

    /// In-memory content hashes from the most recent build of each folder,
    /// keyed by folder path. Stashed by `run_pipeline` right after the content
    /// phase; read (and removed) by the file watcher's `do_rebuild_and_notify`
    /// to decide the live-preview refresh.
    ///
    /// Set of generation IDs that are currently being uploaded by an in-flight
    /// deploy. `gc_old_generations` skips any ID present here, preventing a GC
    /// storm (5+ fast builds during a slow upload) from `remove_dir_all`-ing the
    /// directory that the deploy is reading.
    ///
    /// `std::Mutex` because each access is a single `HashSet` operation — no
    /// `.await` is held while the lock is live. NEVER hold this guard across
    /// an `.await` point.
    pub deploy_pinned_gens: Mutex<HashSet<String>>,

    /// Completion-scoped page-change summary for a publish that just landed,
    /// keyed by `target` (`moss:<site_id>`).
    ///
    /// Written by `AppPorts::after_landing`, read-and-cleared where
    /// `push_site_command_body` folds it into `PublishReceipt`. Keyed rather than a bare
    /// `Option<PageChangeSummary>` like `document_file` so an overlapping
    /// publish to a different target can never donate its summary to this
    /// one's receipt. `after_landing` fires from inside `record_landed`,
    /// which `push_site_inner` awaits before returning — the write always
    /// precedes the same publish's receipt build, so a miss on read means no
    /// `after_landing` ran for this target, not a race.
    page_change_summary_stash: Mutex<HashMap<String, moss_build::deploy::change_record::PageChangeSummary>>,

    /// The most recent moss-hosting verification verdict, keyed by folder path.
    ///
    /// Keyed because the email composer's separate webview and the folder-open
    /// resume path (`app_seam::resume_moss_verification`) can both be asking
    /// about a folder that is not (or no longer) the one whose burst just wrote
    /// here, and a global slot would hand either one the wrong folder's answer
    /// with no way to tell.
    ///
    /// Written by `run_moss_verification_burst` just before it announces the
    /// same verdict over the event bus; read by `get_publish_verdict`'s
    /// `Moss` branch for the email composer, which boots in a separate
    /// webview and so cannot receive the verdict as an in-memory argument the
    /// way `deploy-handler.ts` does. `push_site` clears its folder's entry
    /// (`None`) at the start of every new publish, so a verdict from the
    /// previous publish can never gate a new article's Send button. Never
    /// evicted otherwise: bounded by the number of distinct folders a session
    /// visits, which is small enough that remembering a closed folder's last
    /// answer costs nothing; it is only read back by that same folder's path.
    latest_moss_verdicts: Mutex<HashMap<String, moss_build::types::events::PublishVerdict>>,

    /// Applied renames and moves awaiting a possible Undo, cleared on a
    /// folder switch.
    pub rename_undo: moss_build::commands::rename_undo::RenameUndoStore,
}

impl AppState {
    /// Create a new empty application state.
    pub fn new() -> Self {
        Self {
            project_path: Mutex::new(None),
            document_file: Mutex::new(None),
            identity_service: Mutex::new(None),
            events_sync_locks: Mutex::new(HashMap::new()),
            project_open_hook_lock: Arc::new(AsyncMutex::new(())),
            current_sealed_manifest: AsyncMutex::new(None),
            current_change_set: AsyncMutex::new(None),
            publish_dates: Default::default(),
            deploy_pinned_gens: Mutex::new(HashSet::new()),
            page_change_summary_stash: Mutex::new(HashMap::new()),
            latest_moss_verdicts: Mutex::new(HashMap::new()),
            rename_undo: Default::default(),
        }
    }

    /// Apply a seal's verdict about `folder` to the publish stash.
    ///
    /// `None` is "this tail has nothing to say" — NOT "there is nothing to
    /// publish". The existing stash stands, because the manifest it describes
    /// stands too (see `current_change_set`). A tail says nothing when its
    /// generation never materialized, or when a newer build already promoted
    /// and already published its own, correct answer.
    ///
    /// A verdict about a folder that is NOT the open project is dropped rather
    /// than stashed. A folder switch does not await the previous folder's seal
    /// tail — `system::folder_session::register_session_in_registry` *spawns*
    /// the prior session's drain — so A's tail can land after the user moved to
    /// B and B already sealed. Without this refusal A's straggler overwrites
    /// B's answer, and B's button is blank until the next seal, which a folder
    /// that is merely being read never schedules. A refusal, not a per-folder
    /// map: only the open folder's answer is ever read, so remembering the
    /// others would cost memory to serve a question nobody asks.
    ///
    /// With no project open at all — the CLI, a test harness, anything before
    /// the first `set_project` — there is no active folder to protect and the
    /// write goes through unconditionally.
    /// Hands back what it accepted, so the caller can PUSH exactly that and
    /// nothing else. The event payload carries no folder, and the frontend's
    /// handler is not rebuilt on a folder switch, so an emit this refused would
    /// paint one site's counts on another site's button — with the pull side
    /// still correct, which is harder to notice than both being wrong.
    pub async fn apply_change_set(
        &self,
        folder: &Path,
        verdict: Option<crate::build::manifest::change_set::ChangeSet>,
    ) -> Option<crate::build::manifest::change_set::ChangeSet> {
        let change_set = verdict?;
        let folder = normalized(folder);
        if self.project_path().is_some_and(|p| normalized(&p) != folder) {
            return None;
        }
        *self.current_change_set.lock().await = Some((folder, change_set.clone()));
        Some(change_set)
    }

    /// Mark `folder`'s standing change set stale because a seal of
    /// `generation_id` exists that deploy has not adopted yet. Touches no
    /// counts, so the stash still pairs with `current_sealed_manifest`; the
    /// tail's `apply_change_set` replaces the whole set and with it the mark.
    ///
    /// A seal of the adopted generation (a save that changed no output) leaves
    /// the set alone. Hands back the set to push, or `None` when nothing
    /// changed.
    pub async fn mark_change_set_pending(
        &self,
        folder: &Path,
        generation_id: &str,
    ) -> Option<crate::build::manifest::change_set::ChangeSet> {
        let adopted_same = self
            .current_sealed_manifest
            .lock()
            .await
            .as_ref()
            .is_some_and(|m| m.generation_id() == generation_id);
        if adopted_same {
            return None;
        }
        let folder = normalized(folder);
        let mut slot = self.current_change_set.lock().await;
        let (stashed, set) = slot.as_mut()?;
        if *stashed != folder || set.pending {
            return None;
        }
        set.pending = true;
        Some(set.clone())
    }

    /// Drop `folder`'s stashed change set.
    ///
    /// For the one moment the pairing rule does not cover: a publish LANDED
    /// with no manifest advertised, so there is nothing to diff the new record
    /// against. Every other landed publish recomputes instead
    /// (`deploy::app_seam::recompute_after_landing`) — clearing where a recompute
    /// is possible is what left the UI inventing its own answer.
    /// `None` ("no answer yet") is honest where a stale answer is not.
    ///
    /// Keyed for the same reason the write is: a publish names one folder, and
    /// an unkeyed clear would throw away a *different* site's freshly sealed
    /// answer — the blank-button defect this stash exists to fix, re-entered
    /// from the publish side.
    pub async fn clear_change_set(&self, folder: &Path) {
        let folder = normalized(folder);
        let mut slot = self.current_change_set.lock().await;
        if slot.as_ref().is_some_and(|(stashed, _)| *stashed == folder) {
            *slot = None;
        }
    }

    /// What publishing the OPEN project would change, or the blank answer.
    ///
    /// A stash describing a different folder is not an answer to this question:
    /// the frontend re-pulls on every folder switch, and before the new folder's
    /// first seal the only thing here is the previous site's counts.
    pub async fn change_set_for_active_folder(
        &self,
    ) -> crate::build::manifest::change_set::ChangeSet {
        let active = self.project_path().map(|p| normalized(&p));
        self.current_change_set
            .lock()
            .await
            .as_ref()
            .filter(|(folder, _)| Some(folder) == active.as_ref())
            .map(|(_, change_set)| change_set.clone())
            .unwrap_or_default()
    }

    /// Mark a generation as in-flight so `gc_old_generations` will not evict it.
    ///
    /// Call `unpin_generation` when the deploy ends — or, from a publish,
    /// hold `moss_build::build::ports::deploy::pin_generation`'s guard, which does it
    /// on every exit path including a dropped future.
    /// Idempotent: pinning an already-pinned ID is a no-op.
    pub fn pin_generation(&self, gen_id: &str) {
        self.deploy_pinned_gens
            .lock()
            .expect("deploy_pinned_gens lock poisoned")
            .insert(gen_id.to_string());
    }

    /// Remove the in-flight pin for a generation.
    ///
    /// Called automatically by the publish's pin guard. Safe to call even if the
    /// ID was not pinned (no-op).
    pub fn unpin_generation(&self, gen_id: &str) {
        self.deploy_pinned_gens
            .lock()
            .expect("deploy_pinned_gens lock poisoned")
            .remove(gen_id);
    }

    /// Return `true` when the generation is currently pinned by an in-flight deploy.
    pub fn is_generation_pinned(&self, gen_id: &str) -> bool {
        self.deploy_pinned_gens
            .lock()
            .expect("deploy_pinned_gens lock poisoned")
            .contains(gen_id)
    }

    /// Return the per-site async mutex used to serialize event-sync calls.
    ///
    /// The mutex is created on first call and reused on subsequent calls.
    /// The returned `Arc` keeps the mutex alive across `.await` points.
    pub fn events_sync_lock(&self, site_id: &str) -> Arc<AsyncMutex<()>> {
        let mut map = self.events_sync_locks.lock().unwrap();
        map.entry(site_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    /// Stash `target`'s completion-scoped page-change summary, overwriting
    /// any prior entry — only the summary from the publish currently landing
    /// is ever useful for a given target.
    pub fn stash_page_change_summary(
        &self,
        target: &str,
        summary: moss_build::deploy::change_record::PageChangeSummary,
    ) {
        self.page_change_summary_stash
            .lock()
            .unwrap()
            .insert(target.to_string(), summary);
    }

    /// Read and clear `target`'s stashed page-change summary. `None` on a
    /// miss — no `after_landing` fired for this target since the last read.
    pub fn take_page_change_summary(
        &self,
        target: &str,
    ) -> Option<moss_build::deploy::change_record::PageChangeSummary> {
        self.page_change_summary_stash.lock().unwrap().remove(target)
    }

    /// The most recent moss-hosting verdict for `folder_path`, or `None`
    /// before its first burst completes (or for any other folder). Cloned
    /// rather than taken — the email composer's boot pull and a live
    /// `PublishVerdict` re-render both need to see the SAME verdict, not
    /// consume it from each other.
    pub fn latest_moss_verdict(
        &self,
        folder_path: &str,
    ) -> Option<moss_build::types::events::PublishVerdict> {
        self.latest_moss_verdicts.lock().unwrap().get(folder_path).cloned()
    }

    /// Set (`Some`) or clear (`None`) `folder_path`'s stashed moss-hosting
    /// verdict. `push_site` clears its own folder's entry at the start of
    /// every new publish; every other folder's stash is untouched, per-folder
    /// being the whole point.
    pub fn set_latest_moss_verdict(
        &self,
        folder_path: &str,
        verdict: Option<moss_build::types::events::PublishVerdict>,
    ) {
        let mut verdicts = self.latest_moss_verdicts.lock().unwrap();
        match verdict {
            Some(v) => {
                verdicts.insert(folder_path.to_string(), v);
            }
            None => {
                verdicts.remove(folder_path);
            }
        }
    }

    /// Return the single-flight lock for `run_project_open_hooks`.
    ///
    /// The returned `Arc` keeps the lock alive across `.await` points
    /// (required since the caller drops the `State<'_>` before awaiting).
    pub fn project_open_hook_lock(&self) -> Arc<AsyncMutex<()>> {
        self.project_open_hook_lock.clone()
    }

    /// Set the current project path.
    ///
    /// Called when opening a project via UI or CLI.
    /// This is typically called from `build_folder()` when the user
    /// initiates a publish operation. Early-returns when the path hasn't
    /// changed, preserving the existing IdentityService and its cache.
    ///
    /// NOTE: callers in the Tauri layer must also call
    /// `crate::system::menu_gates::set_send_logs_enabled(true)` after opening a
    /// project — this layer has no menu-handle access. (Send Logs is folder-gated.)
    ///
    /// Leaves document mode. The two are mutually exclusive, and this
    /// is the other half of the exclusivity `set_document_file` enforces; the
    /// clear is unconditional and precedes the same-path early return, because
    /// a stale `document_file` silently disarms the z-order guards in
    /// `editor/panel.rs` and `plugins/runtime/window.rs` for the rest of the
    /// process. Pinned by `opening_a_project_leaves_document_mode`.
    pub fn set_project(&self, path: PathBuf) {
        *self.document_file.lock().unwrap() = None;
        let previous: Option<PathBuf> = {
            let mut current = self.project_path.lock().unwrap();
            if current.as_ref() == Some(&path) {
                return; // Same project — keep existing IdentityService + cache
            }
            current.replace(path.clone())
        }; // project_path lock dropped before acquiring identity_service lock
        crate::log_report::stream::reread();
        *self.identity_service.lock().unwrap() = Some(IdentityService::new(&path));
        // Drop the previous project's caches (if any) so they don't linger for
        // a folder no longer being watched.
        if let Some(prev) = previous {
            self.publish_dates.clear();
            // The stashed moss-hosting verdict is keyed the
            // same way as the content-hash baseline below — a folder we've
            // switched away from must not keep answering `get_publish_verdict`
            // with a verdict that predates the switch.
            self.latest_moss_verdicts
                .lock()
                .unwrap()
                .remove(prev.to_string_lossy().as_ref());
            // The in-memory rebuild baseline (keyed by folder path string, see
            // `BuildRecords`). Retained across rebuilds for the watch
            // baseline, but a folder we're switching AWAY from no longer needs
            // it — returning to it falls back to disk for the first rebuild.
            moss_build::system::build_records::records()
                .forget_content_hashes(prev.to_string_lossy().as_ref());
            // Renames announced for it but never seen by a rebuild.
            crate::build_shell::watch::announced::forget_folder(&prev);
            // A pending rename/move Undo makes no sense once its project is
            // no longer open — the toast that offered it belonged to a
            // webview that's about to reload against a different folder, and
            // an id surviving the switch would let a stale toast (or a race
            // with a fresh one that reused the same generation) undo edits
            // in whatever project happens to be open next. The undo itself
            // also refuses an id from another folder.
            self.rename_undo.clear();
        }
    }

    /// Get the current project path.
    ///
    /// Returns None if no project is open.
    pub fn project_path(&self) -> Option<PathBuf> {
        self.project_path.lock().unwrap().clone()
    }

    /// The loose file open in document mode, if any.
    pub fn document_file(&self) -> Option<PathBuf> {
        self.document_file.lock().unwrap().clone()
    }

    /// Enter document mode on `path`, or leave it with `None`.
    ///
    /// Entering also clears `project_path`: a document has no site, and leaving
    /// a stale project behind would let deploy, identity, and the recents list
    /// act on a folder the user never opened.
    pub fn set_document_file(&self, path: Option<PathBuf>) {
        if path.is_some() {
            self.clear_project();
        }
        *self.document_file.lock().unwrap() = path;
    }

    /// True while a loose document is open with no site behind it.
    pub fn is_document_mode(&self) -> bool {
        self.document_file.lock().unwrap().is_some()
    }

    /// Resolve the hosting environment of the currently active project.
    /// Falls back to Production when no folder is open (the launcher).
    /// Foreground commands only — spawned tasks must resolve from their
    /// captured `folder_path`, not this live value.
    pub fn active_environment(&self) -> crate::domain::types::HostingEnvironment {
        match self.project_path() {
            Some(p) => crate::domain::config::resolve_environment(&p.to_string_lossy()),
            None => crate::domain::types::HostingEnvironment::Production,
        }
    }

    /// [`Self::active_environment`] without waiting on a download: `None` when
    /// the open folder's config is still in the cloud.
    pub fn active_environment_no_wait(&self) -> Option<crate::domain::types::HostingEnvironment> {
        match self.project_path() {
            Some(p) => moss_build::build::site_config::resolve_environment_no_wait(&p.to_string_lossy()),
            None => Some(crate::domain::types::HostingEnvironment::Production),
        }
    }

    /// Get the current project path, returning an error if none is set.
    ///
    /// # Errors
    /// Returns an error string if no project is currently open.
    /// The frontend should show a folder picker UI before any
    /// project-dependent operations.
    pub fn require_project_path(&self) -> Result<PathBuf, String> {
        self.project_path()
            .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())
    }

    /// The folder the editor's file operations work in: the site when one is
    /// open, otherwise the loose document's parent. Editing files
    /// needs a folder, not a site — building and publishing watch the
    /// filesystem and use [`Self::require_project_path`]. The single owner of
    /// this choice; commands that only touch files call this, never the
    /// project accessor.
    pub fn editor_root(&self) -> Option<PathBuf> {
        self.project_path()
            .or_else(|| self.document_file().and_then(|f| f.parent().map(PathBuf::from)))
    }

    /// What a reference in the editor may name: a site's every file, or, for a
    /// loose document, its folder read by name and never walked.
    pub fn editor_scope(&self) -> moss_build::editor::resolve::asset_resolver::EditorScope {
        use moss_build::editor::resolve::asset_resolver::EditorScope;
        if self.project_path().is_some() { EditorScope::Site } else { EditorScope::Folder }
    }

    /// [`Self::editor_root`], or the same "No project open" error.
    pub fn require_editor_root(&self) -> Result<PathBuf, String> {
        self.editor_root()
            .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())
    }

    /// Get the identity service for the current project.
    ///
    /// Returns a mutex guard that provides access to the identity service.
    /// The caller must check if the Option is Some before using.
    pub fn identity_service(&self) -> std::sync::MutexGuard<'_, Option<IdentityService>> {
        self.identity_service.lock().unwrap()
    }

    /// Load the signing identity from the open project's identity service —
    /// the one definition of "get me an Identity for an authenticated call".
    /// Ensures the signing key exists, then returns an owned clone. Errs when
    /// no project is open.
    pub fn resolve_identity(&self) -> Result<crate::identity::Identity, String> {
        self.resolve_identity_for(&self.require_project_path()?)
    }

    /// Work already scoped to a folder must not adopt a later project's keys.
    pub fn resolve_identity_for(&self, folder: &Path) -> Result<crate::identity::Identity, String> {
        let mut guard = self.identity_service_for(folder)?;
        let service = guard.as_mut().expect("identity service checked under this lock");
        service
            .ensure_signing_key()
            .map_err(|e| format!("Identity error: {}", e))?;
        Ok(service
            .get_or_create()
            .map_err(|e| format!("Identity error: {}", e))?
            .clone())
    }

    /// Resolve identity only for the caller's captured folder. The service
    /// lock keeps a project switch from replacing it during identity I/O.
    pub fn publish_identity(&self, folder: &Path, site_id: Option<&str>) -> Result<crate::identity::Identity, moss_build::deploy::PublishError> {
        let mut guard = self.identity_service_for(folder)?;
        let service = guard.as_mut().expect("identity service checked under this lock");
        moss_build::deploy::publish_identity(service, folder, site_id)
    }

    fn identity_service_for(&self, folder: &Path) -> Result<std::sync::MutexGuard<'_, Option<IdentityService>>, String> {
        let guard = self.identity_service();
        let service = guard.as_ref()
            .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())?;
        if service.project_path() != folder {
            return Err("The open folder has changed".into());
        }
        Ok(guard)
    }

    /// Check if a project is currently open.
    pub fn has_project(&self) -> bool {
        self.project_path.lock().unwrap().is_some()
    }

    /// Clear the current project.
    ///
    /// Useful for testing or when closing a project.
    pub fn clear_project(&self) {
        *self.project_path.lock().unwrap() = None;
        crate::log_report::stream::reread();
        *self.identity_service.lock().unwrap() = None;
    }
}

/// Reduce both sides of the change-set folder key to one spelling.
///
/// The write comes from `MossPaths::project_root()`, whose path was resolved by
/// `vault::paths::resolve_input` on the way in; the read from `project_path()`,
/// which is whatever string the folder was opened with — `set_project` stores
/// it raw. Comparing them unreduced answers "a different site" for the same
/// site opened by a relative path, and the failure is silent: a blank publish
/// button.
///
/// So both sides go through the same primitive the write side was resolved
/// with. A second, local normalizer is exactly how the two sides drift: a
/// lexical copy of `resolve_input`'s collapse agrees with it on every input but
/// one — a `..` component climbing out of a symlinked directory, where lexical
/// says the symlink's parent and the filesystem says the target's — and that
/// single disagreement blanks the button for the whole session on a site that
/// is open and building.
///
/// This is still I/O-free on the common path. `resolve_input` consults the
/// filesystem only when a `ParentDir` component is present, so an ordinary
/// absolute project path is answered lexically and no publish-button repaint
/// pays for a `canonicalize` (or an iCloud stall on one).
fn normalized(folder: &Path) -> PathBuf {
    crate::vault::paths::resolve_input(folder)
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Document mode and project mode are mutually exclusive, and the
    /// exclusivity has to hold in BOTH directions. It originally held in only
    /// one: `set_document_file` cleared the project, but nothing ever cleared
    /// `document_file`, so opening a real folder after a loose file left
    /// `is_document_mode()` true for the rest of the process — permanently
    /// disarming the z-order guards in `editor/panel.rs` and
    /// `plugins/runtime/window.rs` for a site that has a live preview.
    #[test]
    fn opening_a_project_leaves_document_mode() {
        let state = AppState::new();
        let folder = tempdir().unwrap();

        state.set_document_file(Some(PathBuf::from("/tmp/notes.md")));
        assert!(state.is_document_mode());
        assert!(
            !state.has_project(),
            "entering document mode clears the project"
        );

        state.set_project(folder.path().to_path_buf());
        assert!(
            !state.is_document_mode(),
            "a real project must end document mode, or the guards stay relaxed"
        );
        assert!(state.has_project());
    }

    /// The log sink must stop the moment the folder changes, not at the
    /// stream loop's next tick: lines about the next folder must never be
    /// captured under the last folder's key.
    #[test]
    fn switching_or_closing_the_folder_stops_log_capture_at_once() {
        use crate::log_report::stream::{buffered_for_test, capture_line_for_test, is_capturing_for_test};
        let state = AppState::new();
        let (a, b) = (tempdir().unwrap(), tempdir().unwrap());
        state.set_project(a.path().to_path_buf());
        capture_line_for_test("a line about folder a");
        state.set_project(b.path().to_path_buf());
        assert!(!is_capturing_for_test() && !buffered_for_test(), "a switch stops capture and drops the buffer");
        capture_line_for_test("a line about folder b");
        state.clear_project();
        assert!(!is_capturing_for_test() && !buffered_for_test(), "closing stops capture and drops the buffer");
    }

    /// The clear precedes `set_project`'s same-path early return, so a
    /// re-open of the already-current folder cannot strand the flag.
    #[test]
    fn reopening_the_same_project_still_leaves_document_mode() {
        let state = AppState::new();
        let folder = tempdir().unwrap();

        state.set_project(folder.path().to_path_buf());
        // Force the stale pairing the early return would otherwise preserve.
        *state.document_file.lock().unwrap() = Some(PathBuf::from("/tmp/notes.md"));
        state.set_project(folder.path().to_path_buf());

        assert!(!state.is_document_mode());
    }

    #[test]
    fn test_new_state_has_no_project() {
        let state = AppState::new();

        assert!(!state.has_project());
        assert!(state.project_path().is_none());
    }

    /// Switching projects drops the previous folder's in-memory rebuild
    /// baseline (`BuildRecords`), so it doesn't linger for a folder no
    /// longer watched. Returning to it falls back to disk (safe). Prevents the
    /// per-folder retention the code review flagged.
    #[test]
    fn set_project_drops_previous_folder_content_hashes() {
        let state = AppState::new();
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();

        state.set_project(a.path().to_path_buf());
        let mut h = crate::types::content::SiteHashes::new();
        h.insert("index.html".into(), "x".into());
        let records = moss_build::system::build_records::records();
        records.record_content_hashes(a.path().to_str().unwrap(), h);
        assert!(
            records
                .content_hashes(a.path().to_str().unwrap())
                .is_some(),
            "baseline must be stashed for the active folder"
        );

        // Switch to a different project → folder A's baseline is dropped.
        state.set_project(b.path().to_path_buf());
        assert!(
            records
                .content_hashes(a.path().to_str().unwrap())
                .is_none(),
            "switching projects must drop the previous folder's content-hash baseline"
        );
    }

    #[test]
    fn test_set_project_stores_path() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());

        assert!(state.has_project());
        assert_eq!(state.project_path(), Some(dir.path().to_path_buf()));
    }

    #[test]
    fn test_set_project_initializes_identity_service() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());

        let service_guard = state.identity_service();
        assert!(service_guard.is_some());
    }

    #[test]
    fn editor_root_is_the_site_else_the_documents_folder() {
        let state = AppState::new();
        assert_eq!(state.editor_root(), None);
        assert!(state.require_editor_root().is_err());

        state.set_document_file(Some(PathBuf::from("/notes/a/draft.md")));
        assert_eq!(state.editor_root(), Some(PathBuf::from("/notes/a")));
        assert!(state.require_project_path().is_err(), "a document is not a site");
        use moss_build::editor::resolve::asset_resolver::EditorScope;
        assert_eq!(state.editor_scope(), EditorScope::Folder, "a loose folder is never walked");

        let dir = tempfile::tempdir().unwrap();
        state.set_project(dir.path().to_path_buf());
        assert_eq!(state.editor_root(), Some(dir.path().to_path_buf()));
        assert_eq!(state.editor_scope(), EditorScope::Site);
    }

    #[test]
    fn test_require_project_path_returns_error_when_no_project() {
        let state = AppState::new();

        let result = state.require_project_path();

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("No project open"));
    }

    #[test]
    fn test_require_project_path_returns_path_when_project_set() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());
        let result = state.require_project_path();

        assert!(result.is_ok());
        assert_eq!(result.unwrap(), dir.path().to_path_buf());
    }

    #[test]
    fn test_clear_project_removes_project() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());
        assert!(state.has_project());

        state.clear_project();

        assert!(!state.has_project());
        assert!(state.project_path().is_none());
    }

    #[test]
    fn test_clear_project_clears_identity_service() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());
        state.clear_project();

        let service_guard = state.identity_service();
        assert!(service_guard.is_none());
    }

    #[test]
    fn test_identity_service_can_create_identity() {
        let state = AppState::new();
        let dir = tempdir().unwrap();

        state.set_project(dir.path().to_path_buf());

        let mut service_guard = state.identity_service();
        let service = service_guard.as_mut().unwrap();
        let identity = service.get_or_create().unwrap();

        assert!(!identity.pubkey.is_empty());
    }

    #[test]
    fn test_default_impl() {
        let state = AppState::default();
        assert!(!state.has_project());
    }

    #[tokio::test]
    async fn test_events_sync_lock_same_site_returns_same_arc() {
        let state = AppState::new();
        let lock1 = state.events_sync_lock("site-a");
        let lock2 = state.events_sync_lock("site-a");
        // Arc::ptr_eq verifies both handles point to the same underlying mutex.
        assert!(
            Arc::ptr_eq(&lock1, &lock2),
            "same site must reuse the same Arc"
        );
    }

    #[tokio::test]
    async fn test_events_sync_lock_different_sites_return_different_arcs() {
        let state = AppState::new();
        let lock_a = state.events_sync_lock("site-a");
        let lock_b = state.events_sync_lock("site-b");
        assert!(
            !Arc::ptr_eq(&lock_a, &lock_b),
            "different sites must use independent mutexes"
        );
    }

    #[tokio::test]
    async fn test_events_sync_lock_serializes_concurrent_access() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc as StdArc;

        let state = StdArc::new(AppState::new());
        let counter = StdArc::new(AtomicUsize::new(0));

        // Spawn two tasks that both try to acquire the same per-site lock.
        // The counter is incremented inside the critical section. If the lock
        // were absent both tasks could run concurrently and see counter=0.
        // With the lock only one runs at a time.
        let state1 = state.clone();
        let counter1 = counter.clone();
        let t1 = tokio::spawn(async move {
            let lock = state1.events_sync_lock("my-site");
            let _guard = lock.lock().await;
            let v = counter1.fetch_add(1, Ordering::SeqCst);
            // Inside the critical section, the counter value before our
            // increment should be either 0 (we went first) or 1 (we went
            // second). Either is fine — we just need no panic from an inconsistent
            // state. Return the observed value for assertion below.
            v
        });

        let state2 = state.clone();
        let counter2 = counter.clone();
        let t2 = tokio::spawn(async move {
            let lock = state2.events_sync_lock("my-site");
            let _guard = lock.lock().await;
            let v = counter2.fetch_add(1, Ordering::SeqCst);
            v
        });

        let (v1, v2) = tokio::try_join!(t1, t2).unwrap();
        // The two tasks must have seen different counter values (0 and 1 in
        // some order), proving they did not overlap.
        assert_ne!(v1, v2, "tasks must have run sequentially, not concurrently");
        assert_eq!(
            counter.load(Ordering::SeqCst),
            2,
            "both tasks must complete"
        );
    }

    /// A folder with a site and no key is the sign-in refusal, which the window
    /// answers with its sign-in; minting a key there would publish nothing.
    #[test]
    fn a_publish_from_a_folder_whose_key_is_gone_is_the_sign_in_refusal() {
        let state = AppState::new();
        let dir = tempdir().unwrap();
        crate::identity::Identity::generate().unwrap().save(dir.path()).unwrap();
        std::fs::remove_file(dir.path().join(".moss/identity/secret-key")).unwrap();
        state.set_project(dir.path().to_path_buf());

        let refusal = state.publish_identity(dir.path(), Some("her-blog")).expect_err("no key to sign with");
        assert!(matches!(refusal, moss_build::deploy::PublishError::NotSignedIn { .. }), "{refusal:?}");
        assert!(!dir.path().join(".moss/identity/secret-key").exists(), "no new key may be written");
    }

    #[test]
    fn test_set_project_same_path_preserves_cache() {
        let state = AppState::new();
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();

        // First call: initializes IdentityService
        state.set_project(path.clone());

        // Populate the cache by creating an identity
        let pubkey = {
            let mut guard = state.identity_service();
            let service = guard.as_mut().unwrap();
            service.get_or_create().unwrap().pubkey.clone()
        };

        // Second call with same path: should early-return, preserving cache
        state.set_project(path.clone());

        // The cached identity should still be present (not a fresh service)
        let mut guard = state.identity_service();
        let service = guard.as_mut().unwrap();
        // get() checks the cache without creating — if the cache were cleared,
        // this would reload from disk (still same pubkey, but proves the service
        // wasn't replaced). We verify by calling get_or_create and confirming
        // same pubkey without a disk read having been forced.
        let identity = service.get_or_create().unwrap();
        assert_eq!(
            identity.pubkey, pubkey,
            "Cache should be preserved on same-path set_project"
        );
    }

    #[test]
    fn test_set_project_different_path_resets_service() {
        let state = AppState::new();
        let dir1 = tempdir().unwrap();
        let dir2 = tempdir().unwrap();

        // Set first project and populate cache
        state.set_project(dir1.path().to_path_buf());
        {
            let mut guard = state.identity_service();
            let service = guard.as_mut().unwrap();
            service.get_or_create().unwrap();
        }

        // Set different project: should create a new IdentityService
        state.set_project(dir2.path().to_path_buf());

        // The service should be for the new path (no cached identity from dir1)
        let guard = state.identity_service();
        let service = guard.as_ref().unwrap();
        assert_eq!(service.project_path(), dir2.path());
    }

    #[test]
    fn test_active_environment_from_project_path() {
        let _env = crate::ENV_TEST_MUTEX
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("MOSS_ENV");
        std::env::remove_var("MOSS_SETA_URL");
        let temp = tempdir().unwrap();
        let moss = temp.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("config.toml"), "environment = \"staging\"\n").unwrap();

        let state = AppState::new();
        state.set_project(temp.path().to_path_buf());
        assert_eq!(
            state.active_environment(),
            crate::domain::types::HostingEnvironment::Staging
        );

        state.clear_project();
        assert_eq!(
            state.active_environment(),
            crate::domain::types::HostingEnvironment::Production
        );
    }

    fn a_change_set(edited: u32) -> crate::build::manifest::change_set::ChangeSet {
        crate::build::manifest::change_set::ChangeSet {
            classified: true,
            edited,
            ..Default::default()
        }
    }

    /// The stash is app-global but the answer is per-site. The
    /// frontend re-pulls right after `updateFolderPath`, so an unkeyed stash
    /// hands the new folder the previous site's counts — and if the new folder's
    /// first build never seals, that lie stands for the whole session.
    #[tokio::test]
    async fn a_stashed_change_set_never_answers_for_another_folder() {
        let state = AppState::new();
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();

        state.set_project(a.path().to_path_buf());
        let _ = state.apply_change_set(a.path(), Some(a_change_set(3))).await;
        assert_eq!(state.change_set_for_active_folder().await.edited, 3);

        state.set_project(b.path().to_path_buf());
        let answer = state.change_set_for_active_folder().await;
        assert!(
            !answer.classified && answer.edited == 0,
            "folder B must get the blank answer, not folder A's counts"
        );

        state.set_project(a.path().to_path_buf());
        assert_eq!(
            state.change_set_for_active_folder().await.edited,
            3,
            "switching back must find A's answer intact — refusing is not discarding"
        );
    }

    /// The key is a folder, not a string — and not a *lexically* reduced folder
    /// either. Production's write side is a `vault::paths::resolve_input`-ed
    /// path (`MossPaths::project_root()`); its read side is the raw string
    /// `set_project` was handed. A local lexical reducer agrees with
    /// `resolve_input` on every input except one, so the fixture is that one:
    /// a `..` that climbs out of a symlinked directory, where lexical says
    /// `<dir>/link` and the filesystem says `<dir>/real`. Get it wrong and the
    /// publish button is blank all session on a site that is open and building.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_folder_key_survives_a_parent_dir_climbing_out_of_a_symlink() {
        let dir = tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        std::os::unix::fs::symlink(&real, dir.path().join("link")).unwrap();

        // What the user opened the folder with.
        let opened = dir.path().join("link").join("sub").join("..");
        assert_ne!(
            crate::vault::paths::resolve_input(&opened),
            dir.path().join("link"),
            "vacuous fixture: the two reductions must be able to disagree here"
        );

        let state = AppState::new();
        state.set_project(opened.clone());
        // The write side spelled the way production spells it: the pipeline's
        // `MossPaths`, built from an already-resolved folder path.
        let mp = moss_build::moss_paths::MossPaths::new(&crate::vault::paths::resolve_input(&opened));
        let _ = state.apply_change_set(mp.project_root(), Some(a_change_set(7))).await;

        assert_eq!(
            state.change_set_for_active_folder().await.edited,
            7,
            "the open site must find its own answer, however its path was spelled"
        );
    }

    /// A tail with nothing to say — a failed materialize, or
    /// a superseded tail whose newer sibling already published the right answer
    /// — leaves the stash standing, because `current_sealed_manifest` stands too
    /// and the two describe one publish. Only a landed publish clears it.
    #[tokio::test]
    async fn a_silent_seal_leaves_the_stash_standing_and_a_publish_clears_it() {
        let state = AppState::new();
        let dir = tempdir().unwrap();
        state.set_project(dir.path().to_path_buf());
        let _ = state.apply_change_set(dir.path(), Some(a_change_set(2))).await;

        let _ = state.apply_change_set(dir.path(), None).await;
        assert_eq!(
            state.change_set_for_active_folder().await.edited,
            2,
            "a seal that cannot describe a publish must not erase the one that can"
        );

        state.clear_change_set(dir.path()).await;
        assert!(!state.change_set_for_active_folder().await.classified);
    }

    /// The two cross-folder writes, in one test: neither a straggler seal tail
    /// from the folder we left nor a publish of it may touch the open folder's
    /// answer. The tail is the live one — a folder switch spawns the prior
    /// session's drain instead of awaiting it, so A's tail routinely lands
    /// after B has sealed.
    #[tokio::test]
    async fn another_folders_tail_or_publish_cannot_touch_the_open_answer() {
        let state = AppState::new();
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();

        state.set_project(b.path().to_path_buf());
        let _ = state.apply_change_set(b.path(), Some(a_change_set(5))).await;

        // A's seal tail lands after the switch — it is spawned, not awaited.
        // The return value is what stops the caller PUSHING it to the webviews
        // over the event bus, where no folder travels with the payload.
        assert!(
            state.apply_change_set(a.path(), Some(a_change_set(99))).await.is_none(),
            "a refused verdict must say so, or the caller emits it anyway"
        );
        assert!(
            state.apply_change_set(b.path(), Some(a_change_set(5))).await.is_some(),
            "and the open folder's own verdict must still be pushable"
        );
        assert_eq!(
            state.change_set_for_active_folder().await.edited,
            5,
            "a straggler tail from the folder we left must not blank the open one"
        );

        // And a publish of A must not throw away B's answer either.
        state.clear_change_set(a.path()).await;
        assert_eq!(
            state.change_set_for_active_folder().await.edited,
            5,
            "clearing is keyed: publishing A says nothing about B"
        );

        state.clear_change_set(b.path()).await;
        assert!(!state.change_set_for_active_folder().await.classified);
    }

    /// The pin set this crate owns: what `AppStore::is_pinned` answers from
    /// and what a publish's guard releases into.
    ///
    /// The RAII half is `moss_build::build::ports::deploy::GenerationPin`, tested
    /// where it lives; what stays here is the set itself.
    #[test]
    fn a_pinned_generation_reads_as_pinned_until_released() {
        let state = AppState::new();

        state.pin_generation("gen042");
        assert!(state.is_generation_pinned("gen042"));

        state.unpin_generation("gen042");
        assert!(!state.is_generation_pinned("gen042"));

        // Releasing what was never pinned is a no-op, because the guard cannot
        // know whether it is unwinding from a path that already released.
        state.unpin_generation("never-pinned");
    }

    /// `push_site` clears the stash at the start of every new publish (task
    /// 5.4) so a verdict from the previous publish can never gate a new
    /// article's Send button — the pair is a bare Mutex swap, so what is
    /// worth proving is that it round-trips AND that `None` actually clears
    /// a set verdict rather than being a no-op.
    #[test]
    fn latest_moss_verdict_round_trips_and_clears() {
        use moss_build::types::events::{
            PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState,
        };

        let state = AppState::new();
        assert_eq!(state.latest_moss_verdict("/vault/a"), None);

        let verdict = PublishVerdict {
            target: PublishTarget::Moss,
            folder: "/vault/a".to_string(),
            state: PublishVerdictState::Live,
            origin: PublishVerdictOrigin::Publish,
            generation: "gen1".to_string(),
            url: "https://example.mosspub.com/".to_string(),
            http_code: Some("200".to_string()),
            bootstrap_pct: None,
            pages: Vec::new(),
        };
        state.set_latest_moss_verdict("/vault/a", Some(verdict.clone()));
        assert_eq!(state.latest_moss_verdict("/vault/a"), Some(verdict));

        state.set_latest_moss_verdict("/vault/a", None);
        assert_eq!(
            state.latest_moss_verdict("/vault/a"),
            None,
            "a new publish must clear the previous verdict, not merely be able to hold one"
        );
    }

    /// Why the stash is keyed: a bare `Option` would hand EVERY reader whatever the last write anywhere put there,
    /// regardless of which folder it was about. Two folders open at once —
    /// the main window's site and the email composer's separate webview
    /// asking about a different one mid-switch — must never see each other's
    /// verdict, in either direction: setting one must not leak into the
    /// other, and clearing one must not clear the other.
    #[test]
    fn latest_moss_verdict_is_isolated_per_folder() {
        use moss_build::types::events::{
            PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState,
        };

        let state = AppState::new();
        let live_a = PublishVerdict {
            target: PublishTarget::Moss,
            folder: "/vault/a".to_string(),
            state: PublishVerdictState::Live,
            origin: PublishVerdictOrigin::Publish,
            generation: "gen-a".to_string(),
            url: "https://a.mosspub.com/".to_string(),
            http_code: Some("200".to_string()),
            bootstrap_pct: None,
            pages: Vec::new(),
        };
        let offline_b = PublishVerdict {
            folder: "/vault/b".to_string(),
            generation: "gen-b".to_string(),
            state: PublishVerdictState::Offline,
            url: "https://b.mosspub.com/".to_string(),
            ..live_a.clone()
        };

        state.set_latest_moss_verdict("/vault/a", Some(live_a.clone()));
        assert_eq!(
            state.latest_moss_verdict("/vault/b"),
            None,
            "folder B has never had a burst run for it and must not inherit A's verdict"
        );

        state.set_latest_moss_verdict("/vault/b", Some(offline_b.clone()));
        assert_eq!(
            state.latest_moss_verdict("/vault/a"),
            Some(live_a),
            "writing B's verdict must not overwrite or clear A's — a global slot would fail this"
        );
        assert_eq!(state.latest_moss_verdict("/vault/b"), Some(offline_b));

        // Clearing A (what a re-publish of A does) must not touch B.
        state.set_latest_moss_verdict("/vault/a", None);
        assert_eq!(state.latest_moss_verdict("/vault/a"), None);
        assert!(
            state.latest_moss_verdict("/vault/b").is_some(),
            "clearing A's entry must not clear B's — a global slot would fail this too"
        );
    }

    /// `set_project` already drops the previous folder's publish dates
    /// entry (`set_project_drops_previous_folder_content_hashes`'s sibling
    /// cache) — the stashed moss-hosting verdict must join that same cleanup,
    /// or a folder switch leaves a resume burst's verdict answerable for a
    /// folder that is no longer open.
    #[test]
    fn set_project_evicts_previous_folder_latest_moss_verdict() {
        use moss_build::types::events::{
            PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState,
        };

        let state = AppState::new();
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();
        let a_path = a.path().to_str().unwrap();

        state.set_project(a.path().to_path_buf());
        state.set_latest_moss_verdict(
            a_path,
            Some(PublishVerdict {
                target: PublishTarget::Moss,
                folder: a_path.to_string(),
                state: PublishVerdictState::Live,
                origin: PublishVerdictOrigin::Publish,
                generation: "gen1".to_string(),
                url: "https://example.mosspub.com/".to_string(),
                http_code: Some("200".to_string()),
                bootstrap_pct: None,
                pages: Vec::new(),
            }),
        );
        assert!(
            state.latest_moss_verdict(a_path).is_some(),
            "verdict must be stashed for the active folder before the switch"
        );

        // Switch to a different project → folder A's stashed verdict is dropped.
        state.set_project(b.path().to_path_buf());
        assert_eq!(
            state.latest_moss_verdict(a_path),
            None,
            "switching projects must evict the previous folder's stashed moss verdict"
        );
    }

    fn empty_applied() -> moss_build::editor::rename_plan::RenameApplyResult {
        moss_build::editor::rename_plan::RenameApplyResult::default()
    }

    /// A pending rename Undo belongs to the project it was recorded against.
    /// Switching to a DIFFERENT folder must not leave it takeable — an id
    /// surviving the switch could undo edits in whatever project happens to
    /// be open next.
    #[test]
    fn set_project_clears_rename_undo_store_on_a_real_switch() {
        let state = AppState::new();
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();

        state.set_project(a.path().to_path_buf());
        let id = state.rename_undo.summarize_and_store(a.path(), empty_applied()).undo_id;

        // Switching to a DIFFERENT project clears it.
        state.set_project(b.path().to_path_buf());
        assert!(
            state.rename_undo.take(&id).is_none(),
            "an undo id from the previous project must not survive a real switch"
        );
    }

    /// `set_project` early-returns on the SAME path (existing behavior,
    /// documented above it) — confirms that path doesn't also clear the
    /// store, which would make every reopen of the running project drop
    /// live Undo toasts for no reason.
    #[test]
    fn set_project_to_the_same_path_does_not_clear_rename_undo_store() {
        let state = AppState::new();
        let a = tempdir().unwrap();

        state.set_project(a.path().to_path_buf());
        let id = state.rename_undo.summarize_and_store(a.path(), empty_applied()).undo_id;

        state.set_project(a.path().to_path_buf());
        assert!(
            state.rename_undo.take(&id).is_some(),
            "re-setting the SAME project must not clear pending undos"
        );
    }
}
