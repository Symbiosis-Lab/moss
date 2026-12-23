//! Tauri commands for the deployment-setup state machine.
//!
//! Three commands surface the runtime to the frontend:
//!
//! - [`deployment_setup_get_snapshot`]: synchronous read of the current
//!   `SetupSnapshot`, used by the panel on mount before subscribing to the
//!   `deployment-setup-state` event. Returns `None` when no setup is active.
//! - [`deployment_setup_recheck`]: resets Failed probes to Checking, wakes
//!   the run loop. If the runtime had stopped (terminal), respawns it so a
//!   user can recover from a failed setup.
//! - [`deployment_setup_dismiss`]: stops the runtime and removes the
//!   `[deployment_setup]` section from `state.toml`.
//!
//! Spawning the runtime is the responsibility of the purchase/link flow
//! (see [`spawn_setup_for_purchased_domain`]); this module owns its lifetime
//! after spawn.

use super::seta::client::MossSetaClient;
use super::setup::types::{Hostname, HostKind, SetupSnapshot};
use super::setup::{RecheckResult, SetupRuntime, SetupSession};
use crate::state::AppState;
use std::net::IpAddr;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

/// State managed by Tauri. Holds at most one active runtime per process
/// (one folder open at a time in single-instance moss).
pub struct DeploymentSetupState {
    runtime: Arc<Mutex<Option<SetupRuntime>>>,
}

impl DeploymentSetupState {
    pub fn new() -> Self {
        Self { runtime: Arc::new(Mutex::new(None)) }
    }
}

impl Default for DeploymentSetupState {
    fn default() -> Self {
        Self::new()
    }
}

/// IP of the moss server that purchased domains point at. Centralized so a
/// future migration updates one place.
fn vps_expected_ips() -> Vec<IpAddr> {
    vec![IpAddr::V4(std::net::Ipv4Addr::new(45, 76, 13, 224))]
}

/// Spawn a setup runtime for a freshly-purchased domain. Called by the
/// purchase-completion flow once `complete_domain_purchase` returns 2xx.
///
/// Idempotent: if a runtime is already active for the same canonical host,
/// this is a no-op. If a runtime is active for a DIFFERENT canonical host
/// (e.g. user re-linked), the old runtime is shut down before the new one
/// spawns.
pub async fn spawn_setup_for_purchased_domain(
    app: &AppHandle,
    state: &DeploymentSetupState,
    seta: MossSetaClient,
    project_path: std::path::PathBuf,
    apex_host: String,
) -> Result<(), String> {
    let www_host = format!("www.{}", apex_host);
    let hostnames = vec![
        Hostname { host: apex_host.clone(), kind: HostKind::Apex, is_canonical: false },
        Hostname { host: www_host, kind: HostKind::Www, is_canonical: true },
    ];

    let mut guard = state.runtime.lock().await;

    // If a runtime exists for the same canonical, leave it alone.
    if let Some(existing) = guard.as_ref() {
        let s = existing.session.lock().await;
        if let Ok(canonical) = s.snapshot().canonical() {
            if canonical.host == format!("www.{}", apex_host) {
                log::debug!(target: "setup", "spawn: runtime already active for {}", apex_host);
                return Ok(());
            }
        }
    }

    // Otherwise replace any existing runtime.
    if let Some(existing) = guard.take() {
        log::debug!(target: "setup", "spawn: shutting down previous runtime");
        existing.shutdown().await;
    }

    let session = SetupSession::create(
        project_path,
        true, // is_purchased
        hostnames,
        vps_expected_ips(),
        seta,
        crate::domain::unix_now(),
    )
    .map_err(|e| format!("create setup session: {}", e))?;

    *guard = Some(SetupRuntime::spawn(session, app.clone()));
    log::info!(target: "setup", "Setup runtime spawned for {}", apex_host);
    Ok(())
}

/// Resume an in-progress setup from `state.toml` on app boot. Called once
/// after a project_path is set. Returns `Ok(false)` if no resumable setup
/// exists; `Ok(true)` if one was resumed.
pub async fn resume_setup_if_present(
    app: &AppHandle,
    state: &DeploymentSetupState,
    seta: MossSetaClient,
    project_path: std::path::PathBuf,
) -> Result<bool, String> {
    let session = match SetupSession::resume(
        project_path,
        seta,
        vps_expected_ips(),
        crate::domain::unix_now(),
    ) {
        Ok(Some(s)) => s,
        Ok(None) => return Ok(false),
        Err(e) => return Err(format!("resume setup: {}", e)),
    };
    let mut guard = state.runtime.lock().await;
    if guard.is_some() {
        // Don't replace an already-active runtime; resume only on cold start.
        return Ok(false);
    }
    *guard = Some(SetupRuntime::spawn(session, app.clone()));
    log::info!(target: "setup", "Setup runtime resumed from state.toml");
    Ok(true)
}

/// Fire-and-forget wrapper around [`resume_setup_if_present`] for the
/// project-open path (`build_folder`, the canonical place a project_path is
/// learned). Detached because opening a folder must not wait on state.toml
/// parsing or identity loading; failures are logged, never surfaced — a
/// project with no identity or no `[deployment_setup]` section is the normal
/// case, not an error.
pub fn resume_setup_on_open(app: &AppHandle, folder_path: &str) {
    let app = app.clone();
    let path = std::path::PathBuf::from(folder_path);
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        let state = app.state::<DeploymentSetupState>();

        // A runtime held for a DIFFERENT project is the previous folder's —
        // shut it down rather than let it keep probing the old domain and
        // emitting snapshots the new project's panel would render.
        // resume_setup_if_present declines while any runtime is held, so
        // without this a folder switch also blocks the new project's resume.
        let mut guard = state.runtime.lock().await;
        // Awaited, not try_lock: the run loop holds the session lock across a
        // whole tick (real network probes), so try_lock would silently keep the
        // stale runtime. Every other session-lock holder takes the runtime guard
        // first and the run loop never touches it, so runtime→session ordering
        // is acyclic and this waits out at most one tick.
        let stale = match guard.as_ref() {
            Some(rt) => rt.session.lock().await.project_path != path,
            None => false,
        };
        if stale {
            let old = guard.take().expect("stale implies a held runtime");
            log::debug!(target: "setup", "shutting down previous project's setup runtime");
            old.shutdown().await;
        }
        drop(guard);

        let seta = match setup_seta_for_project(&path) {
            Ok(s) => s,
            Err(e) => {
                log::debug!(target: "setup", "resume skipped (no identity): {e}");
                return;
            }
        };
        if let Err(e) = resume_setup_if_present(&app, &state, seta, path).await {
            log::warn!(target: "setup", "resume on open failed: {e}");
        }
    });
}

/// Read the current setup snapshot. Frontend calls this on mount before
/// subscribing to `deployment-setup-state` so the panel renders immediately
/// instead of waiting up to one cadence (15-60s) for the next emit.
#[tauri::command]
#[specta::specta]
pub async fn deployment_setup_get_snapshot(
    state: State<'_, DeploymentSetupState>,
) -> Result<Option<SetupSnapshot>, String> {
    let guard = state.runtime.lock().await;
    match guard.as_ref() {
        Some(rt) => {
            let s = rt.session.lock().await;
            Ok(Some(s.snapshot().clone()))
        }
        None => Ok(None),
    }
}

/// Reset Failed probes to Checking and wake the run loop. If the runtime
/// has terminated (all probes settled), respawn it from the on-disk state.
#[tauri::command]
#[specta::specta]
pub async fn deployment_setup_recheck(
    state: State<'_, DeploymentSetupState>,
    app_state: State<'_, AppState>,
    app: AppHandle,
) -> Result<RecheckResult, String> {
    {
        let guard = state.runtime.lock().await;
        match guard.as_ref() {
            Some(rt) if !rt.run_handle.is_finished() => {
                // Hot path: live runtime, just recheck + wake.
                return Ok(rt.recheck(&app).await);
            }
            _ => {}
        }
    }

    // Cold path: no runtime, OR runtime finished. Resume from disk and
    // immediately recheck. The resume() call validates state.toml and the
    // 24h cap.
    let project_path = app_state.require_project_path()?;
    let seta = setup_seta_for_project(&project_path)?;
    let mut session = match SetupSession::resume(
        project_path,
        seta,
        vps_expected_ips(),
        crate::domain::unix_now(),
    )
    .map_err(|e| format!("resume on recheck: {}", e))?
    {
        Some(s) => s,
        None => return Ok(RecheckResult::Noop),
    };
    let result = session.recheck(crate::domain::unix_now());

    // Replace any previous (terminal) runtime with the freshly spawned one.
    let mut guard = state.runtime.lock().await;
    if let Some(old) = guard.take() {
        old.shutdown().await;
    }
    *guard = Some(SetupRuntime::spawn(session, app.clone()));
    Ok(result)
}

/// Stop the run loop and remove `[deployment_setup]` from state.toml.
#[tauri::command]
#[specta::specta]
pub async fn deployment_setup_dismiss(
    state: State<'_, DeploymentSetupState>,
    app: AppHandle,
) -> Result<(), String> {
    let mut guard = state.runtime.lock().await;
    let rt = match guard.take() {
        Some(rt) => rt,
        None => return Ok(()),
    };
    rt.dismiss(&app).await.map_err(|e| format!("dismiss: {}", e))
}

/// Build a MossSetaClient using the project's identity. Helper for the
/// recheck respawn path.
fn setup_seta_for_project(project_path: &std::path::Path) -> Result<MossSetaClient, String> {
    use crate::identity::Identity;
    // load_for_signing (not bare load) forces the secret-key file into memory so
    // the non-lazy seta auth path can sign — see the helper's doc comment.
    let identity = Identity::load_for_signing(project_path)
        .map_err(|e| format!("load identity: {}", e))?;
    let env = crate::domain::config::resolve_environment(&project_path.to_string_lossy());
    Ok(MossSetaClient::for_environment(&identity, &env))
}

#[cfg(test)]
mod identity_signing_tests {
    use super::*;
    use crate::identity::Identity;

    #[test]
    fn setup_seta_for_project_force_loads_signing_key() {
        // Sibling of the email make_client bug: setup_seta_for_project built a
        // seta client from a LAZILY-loaded identity, so the non-lazy auth path
        // (signing_key_loaded()) failed with PrivateKeyNotFound
        // even though the secret-key file is on disk.
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        // Deterministic env → Production (https) so for_environment's validate_url
        // can't panic on a leaked non-localhost http MOSS_SETA_URL.
        std::env::remove_var("MOSS_SETA_URL");
        std::env::remove_var("MOSS_ENV");

        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        Identity::generate().unwrap().save(root).unwrap();

        let client = setup_seta_for_project(root).expect("client builds");
        assert!(
            client.can_sign(),
            "setup_seta_for_project must force-load the signing key so seta calls can sign"
        );
    }
}
