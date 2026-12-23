//! Typed event bus for moss → frontend.
//!
//! Migration is per-event; new emits go through this bus, old string-literal
//! emits keep working until each subscriber converts.
//!
//! ## Routing table
//!
//! | Variant | Status | Channel |
//! |---|---|---|
//! | BackgroundProgress | wired | `MOSS_EVENT_CHANNEL` |
//! | AssetReady | wired | `MOSS_EVENT_CHANNEL` |
//! | AssetsSettled | wired | `MOSS_EVENT_CHANNEL` |
//! | VideoConversionProgress | wired | `MOSS_EVENT_CHANNEL` |
//! | BuildComplete | wired | `MOSS_EVENT_CHANNEL` |
//! | SitePromoted | wired | `MOSS_EVENT_CHANNEL` |
//! | PluginProgress | wired | `MOSS_EVENT_CHANNEL` |
//! | FileChanged | wired | `MOSS_EVENT_CHANNEL` |
//! | PreviewServerFailed | wired | `MOSS_EVENT_CHANNEL` |
//! | ActionPanelLoaded | wired | `MOSS_EVENT_CHANNEL` |
//! | EditorPanelLoaded | wired | `MOSS_EVENT_CHANNEL` |
//! | LoginDocumentArrived | wired | `MOSS_EVENT_CHANNEL` |
//! | ActionPanelOpened | wired | `MOSS_EVENT_CHANNEL` |
//! | ActionPanelClosed | wired | `MOSS_EVENT_CHANNEL` |
//! | DividerPositionChanged | wired | `MOSS_EVENT_CHANNEL` |
//! | OpenSettingsModal | preview | a toast's Open Subscribers button (`section: "email"`); the tray's "Settings" opens the launcher's App Settings instead |
//! | FullscreenChanged | wired | `MOSS_EVENT_CHANNEL` |
//! | FullscreenWillChange | wired | `MOSS_EVENT_CHANNEL` |
//! | ShowToast / ShowToastUpdate | never broadcast | queued for ONE surface by `system::feedback_router`, which that surface takes (`take_pending_toasts`) |
//! | LocalSubscribersChanged | wired | `MOSS_EVENT_CHANNEL` |
//! | LiveSettingsSettled | wired | `MOSS_EVENT_CHANNEL` |
//! | EmailChannelInstalled | wired | `MOSS_EVENT_CHANNEL` |
//! | PanelTaskUpdate | wired | `MOSS_EVENT_CHANNEL` |
//! | OpenPluginsView | wired | `MOSS_EVENT_CHANNEL` (emit_to "main") |
//! | ReturnToEditor | wired | `MOSS_EVENT_CHANNEL` (emit_to "main") |
//! | LoginBrowserFailed | wired | `MOSS_EVENT_CHANNEL` (emit_to "main") |
//! | SourceAssetChanged | wired | `MOSS_EVENT_CHANNEL` |
//! | RawFileCreated | wired | `MOSS_EVENT_CHANNEL` |
//! | PublishVerdict | wired | `MOSS_EVENT_CHANNEL` |
//! | ThresholdChecking / ThresholdPrompt / ThresholdResolved | wired | `MOSS_EVENT_CHANNEL` (emit_to "preview") |
//! | FolderHealthChanged | wired | `MOSS_EVENT_CHANNEL` (the engine sweep's relay: `emit_moss_event`) |
//! | SnapOverlayHover / SnapOverlayClick | wired | `MOSS_EVENT_CHANNEL` — emitted by `platform::windows` (Windows); subscribed by utils/fullscreen-class.ts for the caption row's hover/active state |
//! | StarterState | wired | `MOSS_EVENT_CHANNEL` (`emit_moss_event_all`: the picker and the preview frame are different webviews) |
//! | PreviewFeatures | wired | `MOSS_EVENT_CHANNEL` (`emit_moss_event_all` after `set_app_config`'s write: every window follows the saved setting) |
//!
//! ## Events that stay on legacy channels (intentionally)
//!
//! Some events do not belong on this bus:
//!
//! - `"initial-build-complete"` — Rust→Rust cross-thread signal
//!   (`lib.rs` listens on its own emit to switch `SiteDirectoryState`).
//!   The frontend does not subscribe. The typed bus is moss→frontend; an
//!   internal coordination event should not pollute it.
//! - `"refresh-preview"` — has frontend `emit()` producers (settings UI
//!   triggers a refresh after schema saves). The typed bus only supports
//!   Rust→frontend today; a `emitMossEvent` frontend helper is out of
//!   scope.
//! - `"action-panel-title-changed"` — JS-emitted from
//!   `TITLE_OBSERVER_SCRIPT` injected into the action-panel webview.
//!   Same constraint as `RefreshPreview` (frontend producer).
//!
//! ## `browser-closed` emits twice, deliberately
//!
//! `plugins/runtime.rs` (`close_action_panel`, programmatic close) and
//! `system/shutdown.rs` (`teardown_workspace_body`, user-driven close) both
//! emit it, targeted at `EventTarget::App`. `ActionPanelClosed` covers the
//! UI's panel-close semantics, but moss-api's plugin SDK (`browser.ts`)
//! awaits `browser-closed` for `BrowserHandle.closed` to resolve — dropping
//! either emit site leaves that promise unresolved.

use crate::build::progress::SitePromoted;

// moss-build owns the event contract, because its SSE carrier
// (`moss_build::ops::serve::events`) publishes the same typed bus; this module
// holds the Tauri emitters.
pub use moss_build::types::events::{moss_event_for, MossEvent, MOSS_EVENT_CHANNEL};

pub fn emit_moss_event<R: tauri::Runtime>(emitter: &impl tauri::Emitter<R>, event: MossEvent) {
    debug_assert!(!is_toast(&event), "{TOAST_IS_NOT_AN_EMIT}");
    // The HTTP carrier's SSE stream, when a browser is attached. This is the
    // desktop half of "one publisher per carrier" — the headless half is
    // `CarrierReporter`, and `tier2_reporter`'s `match app` is what keeps them
    // from ever both running. See `preview::server::events`.
    crate::preview::server::events::publish(&event);
    if emitter.emit(MOSS_EVENT_CHANNEL, &event).is_err() {
        log::error!("failed to emit MossEvent");
    }
}

/// A toast is drawn by ONE surface, the one the user can see. Emitted, every
/// listening webview would draw its own copy and the editor panel, which
/// listens for none, would draw nothing: `system::feedback_router` chooses the
/// surface and queues the toast for it instead. Both emit functions refuse one
/// (`emit_moss_event_all` goes through `emit_moss_event_to`).
fn is_toast(event: &MossEvent) -> bool {
    matches!(event, MossEvent::ShowToast(_) | MossEvent::ShowToastUpdate(_))
}

const TOAST_IS_NOT_AN_EMIT: &str =
    "a toast goes through system::feedback_router (present_toast_feedback / present_workspace_toast), never an emit";

/// Targeted variant of [`emit_moss_event`] — delivers to ONE webview by label.
pub fn emit_moss_event_to(app: &tauri::AppHandle, label: &str, event: MossEvent) {
    use tauri::Emitter;
    debug_assert!(!is_toast(&event), "{TOAST_IS_NOT_AN_EMIT}");
    if let Err(e) = app.emit_to(label, MOSS_EVENT_CHANNEL, &event) {
        log::error!("failed to emit MossEvent to {label}: {e}");
    }
}

/// Payload-less signal to ONE webview (e.g. the workspace-feedback drain
/// ping). Not a `MossEvent`: signals carry no data, so they stay out of the
/// typed channel and the bindings surface. Delivery failure is expected when
/// the target webview is absent/booting — callers rely on a pull-side
/// catch-up, so it is deliberately not logged as an error.
pub fn emit_signal_to(app: &tauri::AppHandle, label: &str, event_name: &str) {
    emit_named_to(app, label, event_name, ());
}

/// Tell one webview to remove the toast `id` it is showing, under an event
/// name only that webview listens for. Not queued, unlike the toasts
/// themselves: a webview that is absent or reloading has no toast to remove.
pub fn emit_toast_dismiss(app: &tauri::AppHandle, label: &str, event_name: &str, id: &str) {
    emit_named_to(app, label, event_name, serde_json::json!({ "id": id }));
}

/// An event outside the typed channel, to ONE webview. A webview that is
/// absent or booting misses it, so a listener must also read the state at load.
fn emit_named_to(app: &tauri::AppHandle, label: &str, event_name: &str, payload: impl serde::Serialize + Clone) {
    use tauri::Emitter;
    let _ = app.emit_to(label, event_name, payload);
}

/// Broadcast a MossEvent to EVERY live webview (emit_to per label) AND the SSE
/// carrier, so a caller never has
/// to choose between the two reach guarantees [`emit_moss_event`] and this
/// function. Two `PublishVerdict` producers that picked different ones would
/// diverge silently.
/// Webviews without a listener ignore it; the SSE publish is a no-op with no
/// browser attached.
///
/// Uses `webviews()` (ALL webviews incl. CHILD webviews), NOT `webview_windows()`
/// — the editor/action panel is a CHILD webview (`window.add_child(...)` in
/// `editor/panel.rs`) that `webview_windows()` filters out, so it would never
/// receive the event. Used by `set_app_locale` for the live language switch.
///
/// `app.emit()` reaches child webviews too, and `emit_to(label)` reaches every
/// webview with an untargeted listener, not only the one named: a listener here
/// can hear one event once per live webview.
pub fn emit_moss_event_all(app: &tauri::AppHandle, event: MossEvent) {
    use tauri::Manager;
    crate::preview::server::events::publish(&event);
    for label in app.webviews().into_keys() {
        emit_moss_event_to(app, &label, event.clone());
    }
}

/// The desktop app's [`SealAnnouncer`](crate::build::ports::announcer::SealAnnouncer):
/// webviews hear the promotion and the change set; `AppState` holds the sealed
/// manifest for deploy and stashes the change set for webviews that boot later.
///
/// Behavior is the seal tail's former inline code, verbatim:
///
/// - `promoted` broadcasts per webview (see `emit_moss_event_all`), the action
///   panel being a CHILD webview.
/// - `publish_change_set` pushes only while its session is the open one: the
///   event names no folder, so a tail from the folder we LEFT would paint its
///   counts on the open one's publish button.
pub struct AppAnnouncer {
    app: tauri::AppHandle,
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
}

impl AppAnnouncer {
    pub fn new(app: tauri::AppHandle, session: std::sync::Arc<crate::system::folder_session::FolderSession>) -> Self {
        Self { app, session }
    }

    fn folder_state(&self) -> std::sync::Arc<crate::infra::folder_state::DesktopFolderState> {
        self.session.extension()
    }
}

#[async_trait::async_trait]
impl crate::build::ports::announcer::SealAnnouncer for AppAnnouncer {
    fn promoted(&self, generation_id: &str) {
        emit_moss_event_all(
            &self.app,
            MossEvent::SitePromoted(SitePromoted {
                generation_id: generation_id.to_string(),
            }),
        );
    }

    async fn adopt_sealed(&self, sealed: crate::build::manifest::SealedManifest) {
        *self.folder_state().current_sealed_manifest.lock().await = Some(sealed);
        crate::plugins::live_sync::kick(&self.app, self.session.folder.clone());
    }

    async fn publish_change_set(
        &self,
        _project_root: &std::path::Path,
        change_set: Option<crate::build::manifest::change_set::ChangeSet>,
    ) {
        let stored = self.folder_state().apply_change_set(change_set).await;
        if let Some(cs) = stored.filter(|_| self.session.is_current()) {
            emit_moss_event_all(&self.app, MossEvent::PublishChangeSet(cs));
        }
    }

    async fn note_unadopted_seal(&self, _project_root: &std::path::Path, generation_id: &str) {
        let pending = self.folder_state().mark_change_set_pending(generation_id).await;
        if let Some(cs) = pending.filter(|_| self.session.is_current()) {
            emit_moss_event_all(&self.app, MossEvent::PublishChangeSet(cs));
        }
    }
}

/// The desktop app's [`Spawner`](crate::build::ports::spawner::Spawner) — dispatches
/// onto `tauri::async_runtime`.
///
/// That choice is load-bearing, not incidental: moss runs one runtime, and
/// spawning build work onto a second corrupts the heap (see the warning in
/// `build/watch.rs`). `tauri::async_runtime` is a lazily-initialized global, so
/// this needs the tauri *crate* but never an `App` — which is why the port can
/// be satisfied without holding a handle.
pub struct TauriSpawner;

impl crate::build::ports::spawner::Spawner for TauriSpawner {
    fn spawn_blocking(&self, task: Box<dyn FnOnce() + Send + 'static>) {
        tauri::async_runtime::spawn_blocking(task);
    }

    fn spawn(&self, task: crate::build::ports::spawner::Task) -> crate::build::ports::spawner::Joining {
        let handle = tauri::async_runtime::spawn(task);
        Box::pin(async move { handle.await.map_err(|e| e.to_string()) })
    }
}

/// The one writer of the `icloud-sync` event payload.
///
/// Two independent producers emit this event and they must not drift: the build
/// emits the gate verdict (`home_ready` / `home_waiting`) from its own output,
/// and the engine's sweep (`ops::watch::sweep`, through `TauriReporter::cloud_sync`) emits download progress (`materializing` /
/// `stalled`). Each owns its phases exclusively — that is what keeps them from
/// contradicting each other — but they describe the same download to the same
/// listener, so the field names are written out here rather than twice.
///
/// `provider` is passed in, not detected: the build already knows whether it
/// found anything evicted and deliberately skips the filesystem probe when it
/// did not.
pub(crate) fn emit_cloud_sync(app: &tauri::AppHandle, status: &crate::build::ports::reporter::CloudSync<'_>) {
    use tauri::Emitter;
    let _ = app.emit(
        "icloud-sync",
        serde_json::json!({
            "folder": status.folder,
            "phase": status.phase,
            "provider": status.provider.map(|p| p.id()).unwrap_or("unknown"),
            "provider_label": status.provider.and_then(|p| p.display_name()).unwrap_or("cloud"),
            "total": status.total,
            "remaining": status.remaining,
            // Absent from the build's ticks on purpose — see `CloudSync`. The
            // listener falls back to `remaining` when it is null, which is the
            // meaning every tick carried.
            "blocking": status.blocking,
            "downloaded": status.downloaded,
            "unavailable_count": status.unavailable_count,
            "unavailable": status.unavailable,
        }),
    );
}

/// The scan walk's event sink, wired to the shell's untyped `scan-*` events.
///
/// The abstraction is `ScanEventEmitter`'s own closure — only its construction
/// named tauri, so only its construction moved.
pub(crate) fn scan_event_emitter(app: tauri::AppHandle) -> crate::build::scan::scan::ScanEventEmitter {
    use crate::build::scan::scan::ScanEvent;
    use tauri::Emitter;
    crate::build::scan::scan::ScanEventEmitter::new(Box::new(move |event| match event {
        ScanEvent::Progress { found, evicted } => {
            let _ = app.emit(
                "scan-progress",
                crate::types::events::ScanProgress { found, evicted },
            );
        }
        ScanEvent::Complete {
            total_files,
            evicted_count,
            cloud_provider,
        } => {
            let _ = app.emit(
                "scan-complete",
                crate::types::events::ScanComplete {
                    total_files,
                    evicted_count,
                    cloud_provider,
                },
            );
        }
    }))
}

/// The pipeline's reporter for a given shell: the typed bus when there is one,
/// discard-but-terminal when there isn't.
///
/// One place, so `BuildServices` and the background-sync spawn cannot drift on
/// what "no app" means.
pub(crate) fn tier2_reporter(
    app: Option<&tauri::AppHandle>,
) -> std::sync::Arc<dyn crate::build::ports::reporter::BuildReporter> {
    match app {
        Some(a) => std::sync::Arc::new(TauriReporter::tier2(a.clone())),
        // Was `HeadlessReporter`, which discarded every Tier-2 event because
        // there was nowhere to send it. There is now: the HTTP carrier's SSE
        // stream. `CarrierReporter` is `HeadlessReporter` plus that publish,
        // and it is the ONLY publisher on this branch — the `Some` arm's
        // events reach the same stream through `emit_moss_event`.
        None => std::sync::Arc::new(crate::preview::server::events::CarrierReporter),
    }
}

/// The app side of the pipeline's host seam — `host_ports` and the closure
/// constructors it is built from.
pub mod host_ports;
pub use host_ports::host_ports;

// Both fields can carry details intended for the open window only.
fn pipeline_failure_log(event: &crate::build::progress::PipelineEvent) -> Option<&'static str> {
    use crate::build::progress::PipelineEvent;
    match event {
        PipelineEvent::Error { phase, .. } if phase == "build" => Some("[build] failed"),
        PipelineEvent::Error { .. } => Some("[pipeline] failed"),
        _ => None,
    }
}

/// Emit a Tier-2 pipeline event onto the typed bus.
///
/// The relocated body of `build::progress::emit_tier2` — it was never anything
/// but this app-side translation `PipelineEvent` -> `MossEvent` -> emit, and
/// living under `build/` was the one thing keeping tauri in the module that
/// defines the events, which the open `moss-build` crate cannot carry.
///
/// [`TauriReporter`] is the way the pipeline reaches this. The free-function
/// shape survives for the handful of app-side callers that hold a bare
/// `AppHandle` and no reporter -- the seal tail in `build.rs`, plugin-init
/// failures.
///
/// Takes `&AppHandle`, not `Option`: the old `app: None` arm returned early
/// and was silently dead — a headless watch rebuild's `FileChanged` died here
/// instead of reaching the SSE carrier (now fixed; a caller with no app
/// wants [`tier2_reporter`], whose `None` arm is `CarrierReporter`).
pub(crate) fn emit_tier2(
    handle: &tauri::AppHandle,
    event: &crate::build::progress::PipelineEvent,
) {
    if let Some(summary) = pipeline_failure_log(event) {
        log::error!("{summary}");
    }
    if let Some(m) = moss_event_for(event) {
        emit_moss_event(handle, m);
    }
}

/// The desktop app's [`BuildReporter`](crate::build::ports::reporter::BuildReporter):
/// Tier-1 progress to the loading screen over an IPC channel, everything else
/// onto the typed bus above.
///
/// This is the one implementation that names tauri, and it lives here rather
/// than under `build/` for that reason — the build tree becomes the open
/// `moss-build` crate, which may not reach tauri at all.
pub struct TauriReporter {
    /// `None` when this reporter serves the typed bus only — see [`Self::tier2`].
    channel: Option<tauri::ipc::Channel<crate::types::events::ProgressUpdate>>,
    app: tauri::AppHandle,
}

impl TauriReporter {
    /// The full sink: Tier-1 to the loading screen, Tier-2 to the typed bus.
    pub fn new(
        channel: tauri::ipc::Channel<crate::types::events::ProgressUpdate>,
        app: tauri::AppHandle,
    ) -> Self {
        Self { channel: Some(channel), app }
    }

    /// The typed bus alone — `BuildServices.reporter`.
    ///
    /// The pipeline's background workers reach the frontend through the app
    /// handle, never through the loading screen's channel: they run after the
    /// screen is gone, and a GUI rebuild (deploy, plugin install) has no
    /// channel at all while its events must still arrive. This is the port
    /// shape of the old `BuildServices.event_sink: Option<AppHandle>`, whose
    /// `Some` meant exactly "there is a shell listening".
    pub fn tier2(app: tauri::AppHandle) -> Self {
        Self { channel: None, app }
    }
}

impl crate::build::ports::reporter::BuildReporter for TauriReporter {
    fn wants_tier1(&self) -> bool {
        self.channel.is_some()
    }

    fn shell_listening(&self) -> bool {
        true
    }

    fn stage_ready(&self, site_path: &std::path::Path) {
        use tauri::Emitter;
        let _ = self.app.emit(
            "initial-build-complete",
            serde_json::json!({ "site_path": site_path.to_string_lossy().to_string() }),
        );
    }

    fn cloud_sync(&self, status: &crate::build::ports::reporter::CloudSync<'_>) {
        emit_cloud_sync(&self.app, status);
    }

    fn download_progress(&self, binary: &str, bytes: u64, total: Option<u64>) {
        use tauri::Emitter;
        let _ = self.app.emit(
            "download-progress",
            serde_json::json!({
                "binary": binary,
                "bytes_downloaded": bytes,
                "total_bytes": total,
            }),
        );
    }

    fn report(&self, event: &crate::build::progress::PipelineEvent) {
        // Tier-1: the loading screen's progress bar, over the IPC channel.
        if let (Some(channel), Some(update)) = (self.channel.as_ref(), event.progress_update()) {
            let _ = channel.send(update);
        }
        // Tier-2: everything else, onto the typed bus.
        emit_tier2(&self.app, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advisory::{Action, Advisory, Scope, Severity};
    use crate::build::progress::BackgroundProgress;

    #[test]
    fn pipeline_failure_details_stay_on_the_event_bus_and_out_of_the_log() {
        for (phase, summary) in [("build", "[build] failed"), ("private phase", "[pipeline] failed")] {
            let event = crate::build::progress::PipelineEvent::Error {
                phase: phase.into(),
                message: "private file".into(),
            };
            assert_eq!(pipeline_failure_log(&event), Some(summary));
            assert!(matches!(moss_event_for(&event), Some(MossEvent::BuildFailed { message }) if message == "private file"));
        }
    }

    /// A toast that reached an emit would be drawn by every listening window
    /// and by none in the editor panel. Both emit functions refuse one, and
    /// `emit_moss_event_all` emits only through `emit_moss_event_to`.
    #[test]
    fn no_emit_function_carries_a_toast() {
        let toast = crate::system::utils::ToastPayload::ack("Sent");
        assert!(is_toast(&MossEvent::ShowToast(toast.clone())));
        assert!(is_toast(&MossEvent::ShowToastUpdate(toast)));
        assert!(!is_toast(&MossEvent::FullscreenChanged { is_fullscreen: true }));

        let src = include_str!("events.rs");
        let body = |signature: &str| {
            let start = src.find(signature).unwrap_or_else(|| panic!("{signature} exists"));
            &src[start..start + src[start..].find("\n\u{7d}\n").expect("fn end")]
        };
        for signature in ["pub fn emit_moss_event<", "pub fn emit_moss_event_to("] {
            assert!(body(signature).contains("debug_assert!(!is_toast(&event)"), "{signature} refuses a toast");
        }
        let all = body("pub fn emit_moss_event_all(");
        assert!(all.contains("emit_moss_event_to(") && !all.contains(".emit"), "{all}");
    }

    #[test]
    fn unit_variant_serializes_with_just_kind() {
        let json = serde_json::to_value(MossEvent::ActionPanelLoaded).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "ActionPanelLoaded" }));
    }

    #[test]
    fn locale_changed_serializes_with_kind_and_hyphenated_payload() {
        // Payload is the frontend AppLocale tag (hyphenated), NOT the snake_case
        // specta AppLanguage — the frontend validates against ['en','de','zh-hans','zh-hant'].
        let json = serde_json::to_value(MossEvent::LocaleChanged {
            locale: "zh-hans".to_string(),
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "LocaleChanged", "payload": { "locale": "zh-hans" } })
        );
    }

    #[test]
    fn data_variant_serializes_with_kind_and_payload() {
        let bg = BackgroundProgress {
            task: "videos".into(),
            current: 2,
            total: 5,
            message: "Converting (2/5)".into(),
            completed: false,
            advisories: vec![Advisory {
                scope: Scope::Environment,
                severity: Severity::NeedsAction,
                item: None,
                what: "slow encode".into(),
                action: Action::None,
            }],
        };
        let json = serde_json::to_value(MossEvent::BackgroundProgress(bg)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "BackgroundProgress",
                "payload": {
                    "task": "videos",
                    "current": 2,
                    "total": 5,
                    "message": "Converting (2/5)",
                    "completed": false,
                    "advisories": [{
                        "scope": "Environment",
                        "severity": "NeedsAction",
                        "item": null,
                        "what": "slow encode",
                        "action": "None"
                    }]
                }
            })
        );
    }

    #[test]
    fn tuple_variant_handles_unicode_path() {
        use crate::types::events::FileChangeEvent;
        let mut fc = FileChangeEvent::new();
        fc.modified_paths = Some(vec!["test-sites/潮汐/index.md".into()]);
        let json = serde_json::to_value(MossEvent::FileChanged(fc)).unwrap();
        assert_eq!(
            json["payload"]["modified_paths"][0].as_str().unwrap(),
            "test-sites/潮汐/index.md"
        );
    }

    #[test]
    fn open_plugins_view_serializes_with_its_folder() {
        // Contract: the frontend listener in app.ts subscribes to
        // `{ kind: "OpenPluginsView", payload: { folder_path } }`.
        // If this wire shape changes the editor's Plugin card silently
        // does nothing — pin it here.
        let json = serde_json::to_value(MossEvent::OpenPluginsView {
            folder_path: "/sites/empty".into(),
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "OpenPluginsView",
                "payload": {
                    "folder_path": "/sites/empty"
                }
            })
        );
    }

    #[test]
    fn publish_verdict_serializes_with_lowercase_state() {
        // Contract: the frontend publish surfaces subscribe to
        // `{ kind: "PublishVerdict", payload: { target, folder, state,
        // origin, generation, url, http_code, bootstrap_pct } }` with state
        // in "checking"|"live"|"unreachable". A drifted shape silently
        // strands the publish flow on "checking" — pin it here. `target`
        // is what OnionPress's own verdicts carry, `"onionpress"`.
        use crate::system::stack_serving::{
            PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState,
        };
        let json = serde_json::to_value(MossEvent::PublishVerdict(PublishVerdict {
            target: PublishTarget::Onionpress,
            folder: "/vault/a".into(),
            state: PublishVerdictState::Live,
            origin: PublishVerdictOrigin::Publish,
            generation: "moss-1755300000".into(),
            url: "http://x.onion".into(),
            http_code: Some("200".into()),
            bootstrap_pct: Some(100),
            pages: Vec::new(),
        }))
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "PublishVerdict",
                "payload": {
                    "target": "onionpress",
                    "folder": "/vault/a",
                    "state": "live",
                    "origin": "publish",
                    "generation": "moss-1755300000",
                    "url": "http://x.onion",
                    "http_code": "200",
                    "bootstrap_pct": 100,
                    "pages": []
                }
            })
        );
    }

    #[test]
    fn tuple_variant_with_struct_payload_serializes() {
        use crate::types::events::FileChangeEvent;
        let mut fc = FileChangeEvent::new();
        fc.changed_output_files = Some(vec!["notes/draft.html".into()]);
        let json = serde_json::to_value(MossEvent::FileChanged(fc)).unwrap();
        assert_eq!(json["kind"], "FileChanged");
        assert_eq!(
            json["payload"]["changed_output_files"][0].as_str().unwrap(),
            "notes/draft.html"
        );
    }

        #[test]
    fn assets_settled_moss_event_serializes_with_kind() {
        // The typed-bus payload tags as "AssetsSettled" and carries the paths.
        let ev = crate::events::MossEvent::AssetsSettled(crate::build::progress::AssetsSettled {
            changed: vec![crate::build::progress::SettledAsset { path: "assets/pic.webp".into(), asset_type: "image".into() }],
        });
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.contains("\"kind\":\"AssetsSettled\""));
        assert!(json.contains("assets/pic.webp"));
    }
}

/// An invalidation only: the shell reads identity through its guarded command.
pub(crate) fn emit_panel_chrome_changed(app: &tauri::AppHandle) {
    use tauri::Emitter;
    let _ = app.emit_to("preview", "panel-chrome-changed", ());
}

/// Desktop-only input transport to the single shell divider controller.
/// Kept out of the portable MossEvent bus: no SSE/browser consumer.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DividerPointer {
    pub phase: DividerPointerPhase,
    pub screen_x: f64,
    pub client_y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum DividerPointerPhase { Down, Move, Up, Cancel, Enter, Leave }

impl tauri_specta::Event for DividerPointer {
    const NAME: &'static str = "divider-pointer";
}

pub fn emit_divider_pointer(app: &tauri::AppHandle, input: DividerPointer) -> Result<(), String> {
    tauri_specta::Event::emit_to(&input, app, "preview").map_err(|e| e.to_string())
}
