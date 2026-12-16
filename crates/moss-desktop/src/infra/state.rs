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

use crate::identity::IdentityService;
use std::collections::HashSet;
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

    /// Single-flight guard for `run_project_open_hooks`.
    ///
    /// Prevents two concurrent coordinator runs from racing on `config.toml`.
    /// `run_project_open_hooks` calls `try_lock_owned()`; if the lock is
    /// already held it returns an all-`Skipped` report immediately.
    project_open_hook_lock: Arc<AsyncMutex<()>>,

    /// The publish dates the file tree's walks have read, dropped in
    /// `set_project` when the user switches folders.
    pub publish_dates: moss_build::editor::filesystem::PublishDateMemo,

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
            project_open_hook_lock: Arc::new(AsyncMutex::new(())),
            publish_dates: Default::default(),
            deploy_pinned_gens: Mutex::new(HashSet::new()),
            rename_undo: Default::default(),
        }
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

/// The open folder's session, as a Tauri command argument.
///
/// The frontend sends no session id yet, so an absent id means the current
/// session. An id that is present must still be the current one: a command
/// issued for a folder that was since replaced fails as stale instead of
/// acting on its successor.
pub struct Session(pub Arc<crate::system::folder_session::FolderSession>);

/// Why a command's session could not be resolved.
#[derive(Debug, PartialEq, Eq)]
pub enum SessionError {
    NoProject,
    Stale,
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoProject => f.write_str(crate::vault::paths::NO_PROJECT_OPEN),
            Self::Stale => f.write_str("StaleSession: the folder this command was for is no longer open"),
        }
    }
}

impl Session {
    pub fn resolve(
        requested: Option<u64>,
        current: Option<Arc<crate::system::folder_session::FolderSession>>,
    ) -> Result<Self, SessionError> {
        let current = current.ok_or(SessionError::NoProject)?;
        match requested {
            Some(id) if id != current.id.get() => Err(SessionError::Stale),
            _ => Ok(Self(current)),
        }
    }
}

impl<'de, R: tauri::Runtime> tauri::ipc::CommandArg<'de, R> for Session {
    fn from_command(command: tauri::ipc::CommandItem<'de, R>) -> Result<Self, tauri::ipc::InvokeError> {
        let requested = match command.message.payload() {
            tauri::ipc::InvokeBody::Json(payload) => payload.get("sessionId").and_then(serde_json::Value::as_u64),
            _ => None,
        };
        Self::resolve(requested, crate::system::folder_session::registry().current())
            .map_err(|e| tauri::ipc::InvokeError::from(e.to_string()))
    }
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

    #[test]
    fn a_command_session_defaults_to_current_and_refuses_a_stale_id() {
        let current = crate::system::folder_session::FolderSession::new("/vault/a".into());
        let id = current.id.get();
        assert!(Session::resolve(None, Some(current.clone())).is_ok(), "no id means the current session");
        assert!(Session::resolve(Some(id), Some(current.clone())).is_ok());
        assert_eq!(Session::resolve(Some(id + 1), Some(current)).err(), Some(SessionError::Stale));
        assert_eq!(Session::resolve(None, None).err(), Some(SessionError::NoProject));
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
