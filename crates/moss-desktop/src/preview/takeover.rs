//! Folder ownership is resolved before any desktop engine writer starts.
//! Attached interfaces keep using the local source editor; only builds and
//! runtime actions require a held owner guard.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use moss_build::ops::serve::ownership::{self, HostKind, OwnerGuard, Ownership, VerifiedOwner};
use tauri::Manager;

/// An operation keeps this lease until its foreground work has finished.
/// Retirement also waits on every session used by its background writers.
pub struct LocalEngine {
    owner: OwnerGuard,
    sessions: Mutex<Vec<Arc<EngineSession>>>,
}

impl LocalEngine {
    pub fn replaced_stale_record(&self) -> bool { self.owner.replaced_stale_record }

    pub fn bind_session(&self, session: Arc<crate::system::FolderSession>) {
        self.session(session);
    }

    fn session(&self, session: Arc<crate::system::FolderSession>) -> Arc<EngineSession> {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(bound) = sessions.iter().find(|s| Arc::ptr_eq(&s.session, &session)) {
            return bound.clone();
        }
        let bound = Arc::new(EngineSession { session, startup: SessionStartup::default() });
        sessions.push(bound.clone());
        bound
    }

    pub async fn drain(self: Arc<Self>, folder: &Path) {
        // Admission has been removed; background work may still outlive it.
        while Arc::strong_count(&self) > 1 || self.sessions.lock().unwrap().iter().any(|s| s.session.has_ui_bound()) {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        moss_build::build::seal_phase::settle(&moss_build::moss_paths::MossPaths::new(folder)).await;
    }

}

struct EngineSession {
    session: Arc<crate::system::FolderSession>,
    startup: SessionStartup,
}

/// Preparation precedes the first build; serving starts only after readiness.
/// Cells belong to a session, not a folder path or owner: a same-folder reopen
/// must replace the worker even while the previous worker is still draining.
#[derive(Default)]
struct SessionStartup {
    prepared: tokio::sync::OnceCell<()>,
    serving: tokio::sync::OnceCell<()>,
}

impl SessionStartup {
    async fn start(
        &self,
        session: &crate::system::FolderSession,
        prepare: impl std::future::Future<Output = ()>,
        ready: Option<impl std::future::Future<Output = Result<(), String>>>,
        serve: impl FnOnce(),
    ) -> Result<(), String> {
        let active = || if session.cancel.is_cancelled() {
            Err("The open folder has changed".to_string())
        } else { Ok(()) };
        active()?;
        self.prepared.get_or_try_init(|| async {
            active()?;
            prepare.await;
            active()
        }).await?;
        if let Some(ready) = ready {
            self.serving.get_or_try_init(|| async {
                active()?;
                ready.await?;
                active()?;
                serve();
                Ok::<_, String>(())
            }).await?;
        }
        active()
    }
}

pub(crate) enum StartupStage { Prepare, Opened, Takeover }

/// The single desktop owner startup path, shared by GUI open and attachment
/// takeover. Concurrent runtime actions wait for the same readiness attempt;
/// a failed build can retry without replacing the worker or duplicating a watch.
pub(crate) async fn start_local_session(
    app: &tauri::AppHandle,
    owner: &Arc<LocalEngine>,
    session: Arc<crate::system::FolderSession>,
    stage: StartupStage,
) -> Result<(), String> {
    let bound = owner.session(session.clone());
    let folder_path = session.folder.to_string_lossy().into_owned();
    let ready = match stage {
        StartupStage::Prepare => None,
        _ => Some(async {
            if matches!(stage, StartupStage::Takeover) {
                crate::build_shell::build_folder(app.clone(), folder_path.clone(), Some(true), Some(true), tauri::ipc::Channel::new(|_| Ok(()))).await?;
            }
            Ok(())
        }),
    };
    // Boxed: the startup build is large, and every command that needs the engine awaits it.
    Box::pin(bound.startup.start(&session, async {
        crate::build_shell::watch::ensure_rebuild_worker(Some(app.clone()), folder_path.clone());
        crate::build_shell::watch::start_sweep(app.clone(), session.clone()).await;
    }, ready, || {
        crate::system::stack_serving::watch(app.clone(), session.clone());
    })).await
}

#[derive(Clone)]
pub enum EngineHandle {
    Local(Arc<LocalEngine>),
    Attached(Arc<VerifiedOwner>),
    Unresponsive { last_preview: Option<Arc<VerifiedOwner>> },
}

impl EngineHandle {
    pub fn local(&self) -> Option<Arc<LocalEngine>> {
        match self { Self::Local(guard) => Some(guard.clone()), _ => None }
    }

    fn preview(&self) -> Option<&VerifiedOwner> {
        match self {
            Self::Attached(owner) => Some(owner),
            Self::Unresponsive { last_preview } => last_preview.as_deref(),
            Self::Local(_) => None,
        }
    }

    pub fn view(&self) -> EngineView {
        let owner = self.preview();
        EngineView {
            mode: match self { Self::Local(_) => EngineMode::Local, Self::Attached(_) => EngineMode::Attached, Self::Unresponsive { .. } => EngineMode::Unresponsive },
            preview_port: owner.filter(|o| o.capabilities.preview)
                .and_then(|o| url::Url::parse(&o.record.url).ok()).and_then(|u| u.port_or_known_default()),
            engine_version: owner.map(|o| o.record.version.clone()),
            health_version: owner.map(|o| o.health_version.clone()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode { Local, Attached, Unresponsive }

#[derive(Clone, serde::Serialize, specta::Type)]
pub struct EngineView {
    pub mode: EngineMode,
    pub preview_port: Option<u16>,
    pub engine_version: Option<String>,
    pub health_version: Option<String>,
}

#[derive(Default)]
pub struct EngineState {
    admission: tokio::sync::Mutex<()>,
    handles: Mutex<HashMap<PathBuf, EngineHandle>>,
    revision: std::sync::atomic::AtomicU64,
}

impl EngineState {
    pub async fn resolve(&self, folder: &Path, version: String) -> Result<EngineHandle, String> {
        let folder = std::fs::canonicalize(folder).map_err(|e| e.to_string())?;
        let _admission = self.admission.lock().await;
        let revision = self.revision.load(std::sync::atomic::Ordering::Acquire);
        let previous = self.handles.lock().unwrap().get(&folder).cloned();
        if let Some(handle @ EngineHandle::Local(_)) = previous { return Ok(handle); }
        let next = match ownership::resolve_owner(&folder, HostKind::Desktop, version, String::new(), None).await? {
            Ownership::Acquired(guard) => EngineHandle::Local(Arc::new(LocalEngine { owner: guard, sessions: Mutex::new(Vec::new()) })),
            Ownership::Verified(owner) => EngineHandle::Attached(Arc::new(owner)),
            Ownership::Unresponsive => EngineHandle::Unresponsive { last_preview: match previous {
                Some(EngineHandle::Attached(owner)) => Some(owner),
                Some(EngineHandle::Unresponsive { last_preview }) => last_preview,
                _ => None,
            } },
        };
        let mut handles = self.handles.lock().unwrap();
        if revision != self.revision.load(std::sync::atomic::Ordering::Acquire) {
            return Err("The open folder has changed".into());
        }
        handles.insert(folder, next.clone());
        Ok(next)
    }

    pub fn take_except(&self, keep: Option<&Path>) -> Vec<(PathBuf, EngineHandle)> {
        let keep = keep.and_then(|p| std::fs::canonicalize(p).ok());
        let mut handles = self.handles.lock().unwrap();
        self.revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let keys: Vec<_> = handles.keys().filter(|p| Some(*p) != keep.as_ref()).cloned().collect();
        let retiring: Vec<_> = keys.into_iter().filter_map(|p| handles.remove(&p).map(|h| (p, h))).collect();
        for (_, handle) in &retiring {
            if let EngineHandle::Local(engine) = handle {
                for session in engine.sessions.lock().unwrap().iter() { session.session.cancel.cancel(); }
            }
        }
        retiring
    }

    fn get(&self, folder: &Path) -> Option<EngineHandle> {
        let folder = std::fs::canonicalize(folder).ok()?;
        self.handles.lock().unwrap().get(&folder).cloned()
    }
}

pub fn local_guard(app: &tauri::AppHandle, folder: &Path) -> Option<Arc<LocalEngine>> {
    app.try_state::<EngineState>()?.get(folder)?.local()
}

pub fn view(app: &tauri::AppHandle, folder: &Path) -> Option<EngineView> {
    Some(app.try_state::<EngineState>()?.get(folder)?.view())
}

fn ensure_active_folder(app: &tauri::AppHandle, folder: &Path) -> Result<(), String> {
    if app.try_state::<crate::state::AppState>().and_then(|s| s.project_path()).is_some_and(|p| p != folder) {
        return Err("The open folder has changed".into());
    }
    Ok(())
}

pub async fn resolve(app: &tauri::AppHandle, folder: &Path) -> Result<EngineHandle, String> {
    ensure_active_folder(app, folder)?;
    let engine = app.state::<EngineState>().resolve(folder, app.package_info().version.to_string()).await?;
    ensure_active_folder(app, folder)?;
    Ok(engine)
}

#[tauri::command]
#[specta::specta]
pub async fn folder_engine(app: tauri::AppHandle, folder_path: String) -> Result<EngineView, String> {
    let mut view = resolve(&app, Path::new(&folder_path)).await?.view();
    if view.mode == EngineMode::Local {
        view.preview_port = crate::build_shell::resolve_preview_server_port(&app, &folder_path);
    }
    Ok(view)
}

#[derive(Clone, Copy)]
pub enum RuntimeAction { Publish, Plugins }

impl RuntimeAction {
    pub(crate) fn message(self) -> &'static str {
        crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), match self {
            Self::Publish => "engine_publish_stop", Self::Plugins => "engine_plugins_stop",
        })
    }
}

/// The public handshake currently promises no publishing, plugin activation,
/// or cooperative yield. An accepted events token cannot grant those powers.
pub async fn require_runtime(app: &tauri::AppHandle, folder: &Path, action: RuntimeAction) -> Result<Arc<LocalEngine>, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    loop {
        if let Some(guard) = resolve(app, folder).await?.local() {
            let folder_path = folder.to_string_lossy();
            let session = crate::system::folder_session::registry().get(&folder_path)
                .unwrap_or_else(|| crate::system::folder_session::register_session(&folder_path));
            start_local_session(app, &guard, session, StartupStage::Takeover).await?;
            crate::events::emit_signal_to(app, "preview", "folder-engine-ready");
            return Ok(guard);
        }
        let message = action.message().to_string();
        let lang = crate::infra::app_config::app_language();
        let label = |key| crate::infra::app_strings::app_t(lang, key).to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog().message(message.clone())
            .buttons(MessageDialogButtons::OkCancelCustom(label("engine_retry"), label("guard_cancel")))
            .show(move |retry| { let _ = tx.send(retry); });
        if !rx.await.unwrap_or(false) { return Err(message); }
    }
}

/// Remove admission before cancelling tasks. Each retiring guard stays held
/// until its session's foreground/background writers have finished. A timeout
/// is never permission to release ownership underneath a writer.
pub fn retire(app: &tauri::AppHandle, keep: Option<&Path>) {
    let Some(state) = app.try_state::<EngineState>() else { return };
    let retiring = state.take_except(keep);
    for (folder, handle) in retiring {
        let Some(guard) = handle.local() else { continue };
        if let Some(servers) = app.try_state::<Mutex<crate::types::runtime::ServerState>>() {
            if let Ok(mut servers) = servers.lock() {
                let key = folder.join(".moss").to_string_lossy().to_string();
                if let Some(mut server) = servers.active_servers.remove(&key) { server.shutdown(); }
            }
        }
        tauri::async_runtime::spawn(async move { guard.drain(&folder).await; });
    }
}

#[cfg(test)]
#[path = "takeover_tests.rs"]
mod tests;
