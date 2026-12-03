//! App-global registry of Detached background tasks.
//!
//! Replaces the previous `BackgroundTaskTracker` with typed metadata for
//! Detached tasks (deploy upload, domain verification, large-asset upload,
//! machine-scoped stack install) so a future menu bar UI can render them.
//! UiBound counting lives on `FolderSession` (see [folder_session.rs]).
//!
//! The registry is engine-pure (no Tauri emit inside the mutation path). A thin
//! [`spawn_frontend_forwarder`] pumps the `watch()` channel to an
//! `app.emit("detached-tasks", ...)` so the frontend can render progress —
//! mirroring the pre-existing `download-progress` event shape. The wire
//! projection ([`to_wire`]) is a pure function so it is unit-testable without a
//! Tauri runtime.

use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Tauri event the [`spawn_frontend_forwarder`] emits a full snapshot on every
/// register/deregister/progress change.
pub const DETACHED_TASKS_EVENT: &str = "detached-tasks";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaskId(pub u64);

/// Lifetime scope of a Detached task — WHO owns it and how long it should
/// outlive the thing that started it.
///
/// - `Session`: tied to a window/app session; dies when that session ends.
/// - `Project`: tied to the open folder (deploy, domain verify, asset upload).
/// - `Machine`: app-global, survives folder switches AND window close — a
///   machine-scoped stack install keeps running through a 3–5 min first-run
///   even after the user closes the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DetachedOwner {
    Session,
    Project,
    Machine,
}

/// The kind of Detached task. `StackInstall` carries the catalog channel id it
/// is installing so the frontend can key progress by channel — the reason this
/// enum is `Clone` (a `String` payload) rather than `Copy`. The registry's
/// `snapshot`/`watch` already clone the metadata, so a non-`Copy` data variant
/// is additive and free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetachedKind {
    Deploy,
    DomainVerify,
    AssetUpload,
    /// Machine-scoped download → stage → start of an external stack
    /// (OnionPress). `channel_id` is the catalog id (e.g. "onionpress").
    StackInstall { channel_id: String },
}

impl DetachedKind {
    /// Stable snake_case wire tag for the frontend feed.
    pub fn wire_tag(&self) -> &'static str {
        match self {
            DetachedKind::Deploy => "deploy",
            DetachedKind::DomainVerify => "domain_verify",
            DetachedKind::AssetUpload => "asset_upload",
            DetachedKind::StackInstall { .. } => "stack_install",
        }
    }

    /// The catalog channel id, for `StackInstall` only.
    pub fn channel_id(&self) -> Option<&str> {
        match self {
            DetachedKind::StackInstall { channel_id } => Some(channel_id),
            _ => None,
        }
    }
}

/// Optional structured "what is happening right now" beneath a task's float —
/// a stable step key plus the numbers behind it. The frontend owns the WORDS
/// (i18n: `describeStackStep` in stack-download.ts); this carries only what
/// can't be localized. Today only the stack install/start pipeline sets one.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DetachedStepDetail {
    /// Stable key: "preparing" | "pulling" | "containers" | "tor" |
    /// "waiting" | "ready". An unknown key renders as no detail, so a newer
    /// backend degrades cleanly against an older frontend.
    pub step: String,
    /// Bytes so far / expected, where the step is a transfer (docker pulls).
    /// `f64` on the wire — a `u64` would generate `bigint` in the bindings.
    pub bytes_done: Option<f64>,
    pub bytes_total: Option<f64>,
    /// Percent, where the step reports one (Tor bootstrap).
    pub pct: Option<u8>,
}

impl DetachedStepDetail {
    /// A detail that is just its step key.
    pub fn bare(step: &str) -> Self {
        Self { step: step.to_string(), bytes_done: None, bytes_total: None, pct: None }
    }
}

#[derive(Debug, Clone)]
pub struct DetachedTaskMeta {
    pub id: TaskId,
    pub kind: DetachedKind,
    pub owner: DetachedOwner,
    pub label: String,
    pub started_at: Instant,
    pub progress: Option<f32>,
    pub detail: Option<DetachedStepDetail>,
}

/// Serializable projection of a [`DetachedTaskMeta`] for the frontend feed.
///
/// `Instant` and `TaskId` are not serializable, so the forwarder projects each
/// meta into this flat DTO. `channel_id` is `Some` only for `StackInstall` —
/// that is the key the stack-download adapter uses to place progress on the
/// right catalog tile. Field names are camelCase to match the frontend.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DetachedTaskSnapshot {
    pub id: u64,
    /// Stable wire tag: "deploy" | "domain_verify" | "asset_upload" | "stack_install".
    pub kind: String,
    pub owner: DetachedOwner,
    /// Present only for `stack_install` — the catalog channel id.
    pub channel_id: Option<String>,
    pub label: String,
    /// 0.0..=1.0, or `None` before the first progress tick.
    pub progress: Option<f32>,
    /// Structured step detail, when the task reports one.
    pub detail: Option<DetachedStepDetail>,
}

/// Pure projection of a live snapshot into the serializable wire shape.
/// Unit-testable without a Tauri runtime.
pub fn to_wire(metas: &[DetachedTaskMeta]) -> Vec<DetachedTaskSnapshot> {
    metas
        .iter()
        .map(|m| DetachedTaskSnapshot {
            id: m.id.0,
            kind: m.kind.wire_tag().to_string(),
            owner: m.owner,
            channel_id: m.kind.channel_id().map(|s| s.to_string()),
            label: m.label.clone(),
            progress: m.progress,
            detail: m.detail.clone(),
        })
        .collect()
}

#[derive(Debug)]
pub struct DetachedRegistry {
    next_id: AtomicU64,
    detached: Mutex<Vec<DetachedTaskMeta>>,
    /// Push channel for consumers (e.g., a future menu-bar indicator) that
    /// want to react to register/deregister/progress changes without polling.
    /// Initial value is the empty list.
    watch_tx: tokio::sync::watch::Sender<Vec<DetachedTaskMeta>>,
}

impl Default for DetachedRegistry {
    fn default() -> Self {
        let (tx, _rx) = tokio::sync::watch::channel(Vec::new());
        Self {
            next_id: AtomicU64::new(0),
            detached: Mutex::new(Vec::new()),
            watch_tx: tx,
        }
    }
}

impl DetachedRegistry {
    pub fn new() -> Arc<Self> { Arc::new(Self::default()) }

    fn notify_watchers(&self) {
        let snapshot = self.detached.lock().unwrap().clone();
        // Send returns Err only if all receivers have been dropped — fine.
        let _ = self.watch_tx.send(snapshot);
    }

    pub fn register_detached(
        &self,
        kind: DetachedKind,
        owner: DetachedOwner,
        label: impl Into<String>,
    ) -> TaskId {
        let id = TaskId(self.next_id.fetch_add(1, Ordering::SeqCst));
        let meta = DetachedTaskMeta {
            id,
            kind,
            owner,
            label: label.into(),
            started_at: Instant::now(),
            progress: None,
            detail: None,
        };
        self.detached.lock().unwrap().push(meta);
        self.notify_watchers();
        id
    }

    pub fn deregister_detached(&self, id: TaskId) {
        self.detached.lock().unwrap().retain(|m| m.id != id);
        self.notify_watchers();
    }

    /// Set progress for a Detached task (0.0..1.0). No-op if id isn't registered.
    /// Leaves any step detail untouched — phases that report only a float must
    /// not wipe the last thing the UI could say.
    pub fn set_progress(&self, id: TaskId, progress: f32) {
        self.update_task(id, |meta| meta.progress = Some(progress.clamp(0.0, 1.0)));
    }

    /// Set progress AND the structured step detail in one push.
    pub fn set_progress_detailed(
        &self,
        id: TaskId,
        progress: f32,
        detail: Option<DetachedStepDetail>,
    ) {
        self.update_task(id, |meta| {
            meta.progress = Some(progress.clamp(0.0, 1.0));
            meta.detail = detail;
        });
    }

    fn update_task(&self, id: TaskId, apply: impl FnOnce(&mut DetachedTaskMeta)) {
        let mut updated = false;
        {
            let mut guard = self.detached.lock().unwrap();
            for meta in guard.iter_mut() {
                if meta.id == id {
                    apply(meta);
                    updated = true;
                    break;
                }
            }
        }
        if updated {
            self.notify_watchers();
        }
    }

    /// Get a `watch::Receiver` that pushes an updated snapshot on every
    /// register/deregister/progress change. The first read returns the
    /// current state (initial value is the empty list).
    pub fn watch(&self) -> tokio::sync::watch::Receiver<Vec<DetachedTaskMeta>> {
        self.watch_tx.subscribe()
    }

    pub fn snapshot(&self) -> Vec<DetachedTaskMeta> {
        self.detached.lock().unwrap().clone()
    }

    pub fn has_detached(&self) -> bool {
        !self.detached.lock().unwrap().is_empty()
    }
}

/// Spawn the DetachedRegistry → frontend bridge: pump the registry's `watch()`
/// channel to `app.emit("detached-tasks", <snapshot>)` on every change,
/// mirroring the `download-progress` event shape. Fire-and-forget; the task
/// ends when the last watch sender is dropped (app shutdown).
pub fn spawn_frontend_forwarder(app: tauri::AppHandle, registry: Arc<DetachedRegistry>) {
    use tauri::Emitter;

    let mut rx = registry.watch();
    tauri::async_runtime::spawn(async move {
        loop {
            // Project + drop the borrow guard BEFORE awaiting (a watch Ref must
            // not be held across an await point).
            let wire = { to_wire(&rx.borrow()) };
            let _ = app.emit(DETACHED_TASKS_EVENT, &wire);
            if rx.changed().await.is_err() {
                break; // all senders dropped
            }
        }
    });
}

/// RAII scope for a Detached task — registers on construct, deregisters on drop.
///
/// Pairs with `DetachedRegistry::register_detached` so callers don't have to
/// manually deregister on every exit path.
pub struct DetachedScope {
    supervisor: Arc<DetachedRegistry>,
    id: TaskId,
}

impl DetachedScope {
    pub fn new(
        supervisor: Arc<DetachedRegistry>,
        kind: DetachedKind,
        owner: DetachedOwner,
        label: impl Into<String>,
    ) -> Self {
        let id = supervisor.register_detached(kind, owner, label);
        Self { supervisor, id }
    }

    pub fn id(&self) -> TaskId { self.id }

    /// Set progress on the scoped task (convenience — forwards to the registry).
    pub fn set_progress(&self, progress: f32) {
        self.supervisor.set_progress(self.id, progress);
    }

    /// Set progress plus the structured step detail (forwards to the registry).
    pub fn set_progress_detailed(&self, progress: f32, detail: Option<DetachedStepDetail>) {
        self.supervisor.set_progress_detailed(self.id, progress, detail);
    }

    /// An owned, `'static` progress setter for this scope, carrying the step
    /// detail too, for a callback with a `'static` bound (the DMG byte
    /// callback is a `dyn Fn + 'static`), which a closure borrowing `&self`
    /// cannot satisfy.
    pub fn detail_sink(&self) -> impl Fn(f32, Option<DetachedStepDetail>) + Send + Sync + 'static {
        let supervisor = self.supervisor.clone();
        let id = self.id;
        move |p, d| supervisor.set_progress_detailed(id, p, d)
    }
}

impl Drop for DetachedScope {
    fn drop(&mut self) {
        self.supervisor.deregister_detached(self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detached_round_trip() {
        let s = DetachedRegistry::default();
        assert!(!s.has_detached());
        let id = s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "Uploading site");
        assert!(s.has_detached());
        assert_eq!(s.snapshot().len(), 1);
        s.deregister_detached(id);
        assert!(!s.has_detached());
    }

    #[test]
    fn ids_are_monotonic() {
        let s = DetachedRegistry::default();
        let a = s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "A");
        let b = s.register_detached(DetachedKind::DomainVerify, DetachedOwner::Project, "B");
        assert!(b.0 > a.0);
    }

    #[test]
    fn detached_scope_drops_to_deregister() {
        let s = DetachedRegistry::new();
        assert!(!s.has_detached());
        {
            let _scope = DetachedScope::new(
                s.clone(),
                DetachedKind::Deploy,
                DetachedOwner::Project,
                "scoped",
            );
            assert!(s.has_detached());
        }
        assert!(!s.has_detached(), "scope drop should deregister");
    }

    #[test]
    fn set_progress_updates_meta() {
        let s = DetachedRegistry::default();
        let id = s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "Uploading");
        assert_eq!(s.snapshot()[0].progress, None);
        s.set_progress(id, 0.42);
        assert_eq!(s.snapshot()[0].progress, Some(0.42));
        s.set_progress(id, 1.5); // clamped to 1.0
        assert_eq!(s.snapshot()[0].progress, Some(1.0));
        s.set_progress(id, -0.5); // clamped to 0.0
        assert_eq!(s.snapshot()[0].progress, Some(0.0));
    }

    #[test]
    fn step_detail_travels_to_the_wire_and_survives_plain_progress() {
        let s = DetachedRegistry::default();
        let id = s.register_detached(
            DetachedKind::StackInstall { channel_id: "onionpress".into() },
            DetachedOwner::Machine,
            "Installing OnionPress",
        );
        let detail = DetachedStepDetail { pct: Some(45), ..DetachedStepDetail::bare("waiting") };
        s.set_progress_detailed(id, 0.9, Some(detail.clone()));

        let wire = to_wire(&s.snapshot());
        let w = wire[0].detail.as_ref().expect("detail rides the wire");
        assert_eq!((w.step.as_str(), w.pct), ("waiting", Some(45)));

        // A float-only update must not wipe the words under the bar.
        s.set_progress(id, 0.95);
        assert_eq!(s.snapshot()[0].progress, Some(0.95));
        assert_eq!(s.snapshot()[0].detail, Some(detail));
    }

    #[test]
    fn step_detail_serializes_camel_case_for_the_frontend() {
        let d = DetachedStepDetail {
            bytes_done: Some(1000.0),
            bytes_total: Some(2000.0),
            ..DetachedStepDetail::bare("pulling")
        };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"bytesDone\""), "{json}");
        assert!(json.contains("\"bytesTotal\""), "{json}");
        assert!(json.contains("\"step\":\"pulling\""), "{json}");
    }

    #[test]
    fn set_progress_unknown_id_is_noop() {
        let s = DetachedRegistry::default();
        s.set_progress(TaskId(999), 0.5); // should not panic
        assert!(!s.has_detached());
    }

    #[test]
    fn stack_install_carries_channel_id() {
        let kind = DetachedKind::StackInstall {
            channel_id: "onionpress".to_string(),
        };
        assert_eq!(kind.wire_tag(), "stack_install");
        assert_eq!(kind.channel_id(), Some("onionpress"));
        // Non-stack kinds have no channel id.
        assert_eq!(DetachedKind::Deploy.channel_id(), None);
    }

    #[test]
    fn to_wire_projects_stack_install_key_and_owner() {
        let s = DetachedRegistry::default();
        let id = s.register_detached(
            DetachedKind::StackInstall { channel_id: "onionpress".to_string() },
            DetachedOwner::Machine,
            "Installing OnionPress",
        );
        s.set_progress(id, 0.5);

        let wire = to_wire(&s.snapshot());
        assert_eq!(wire.len(), 1);
        let w = &wire[0];
        assert_eq!(w.id, id.0);
        assert_eq!(w.kind, "stack_install");
        assert_eq!(w.channel_id.as_deref(), Some("onionpress"));
        assert_eq!(w.owner, DetachedOwner::Machine);
        assert_eq!(w.progress, Some(0.5));
    }

    #[test]
    fn to_wire_omits_channel_id_for_non_stack_kinds() {
        let s = DetachedRegistry::default();
        s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "Deploying");
        let wire = to_wire(&s.snapshot());
        assert_eq!(wire[0].kind, "deploy");
        assert_eq!(wire[0].channel_id, None);
        assert_eq!(wire[0].owner, DetachedOwner::Project);
    }

    #[test]
    fn detached_owner_serializes_snake_case() {
        assert_eq!(
            serde_json::to_string(&DetachedOwner::Machine).unwrap(),
            "\"machine\""
        );
        assert_eq!(
            serde_json::to_string(&DetachedOwner::Project).unwrap(),
            "\"project\""
        );
    }

    #[tokio::test]
    async fn watch_pushes_on_register_and_deregister() {
        let s = DetachedRegistry::default();
        let mut rx = s.watch();
        // Initial value
        assert!(rx.borrow().is_empty());
        // Register fires a push
        let id = s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "X");
        // wait for the value to change
        rx.changed().await.unwrap();
        assert_eq!(rx.borrow().len(), 1);
        // Deregister fires a push
        s.deregister_detached(id);
        rx.changed().await.unwrap();
        assert!(rx.borrow().is_empty());
    }

    #[tokio::test]
    async fn watch_pushes_on_set_progress() {
        let s = DetachedRegistry::default();
        let mut rx = s.watch();
        let id = s.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "X");
        rx.changed().await.unwrap();
        s.set_progress(id, 0.5);
        rx.changed().await.unwrap();
        assert_eq!(rx.borrow()[0].progress, Some(0.5));
    }
}
