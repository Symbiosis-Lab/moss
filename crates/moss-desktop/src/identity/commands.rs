//! Tauri commands for identity management.
//!
//! Exposes identity operations to the frontend via Tauri's command system.
//!
//! # Architecture Note
//!
//! These commands access project context via `State<'_, AppState>` rather
//! than receiving `projectPath` as a parameter. This prevents a class of bugs
//! where frontend passes incorrect or missing paths.
//!
//! The project path is set once in `build_folder()` when the user
//! initiates a publish operation.

use super::keypair::Identity;
use crate::domain::seta::client::MossSetaClient;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use std::path::PathBuf;

/// Public, serializable view of an identity — purely on-disk data.
///
/// This struct reflects `public.json` and nothing else. It must NOT carry
/// transient session state (RPC outcomes, last-attempt timestamps). Use
/// `ReconcileOutcome` for session state instead.
///
/// There is no `verified` field: it would be
/// `email.is_some()` — a local-only check, redundant with the email
/// field itself — and callers read it as if it meant "server-verified,"
/// which the struct never delivered. UIs that want "server-confirmed
/// this session" should check
/// `reconcileStore.get()?.state.kind === 'server_linked'`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PublicIdentity {
    /// Public key in hex format
    pub pubkey: String,
    /// Linked email address, if any
    pub email: Option<String>,
}

/// Outcome of a `/auth/whoami` reconcile attempt.
///
/// Failure modes must not collapse into `email = None`, indistinguishable
/// from "identity was just created." These variants let the UI render
/// each case correctly and offer a retry affordance only when retry
/// makes sense.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReconcileState {
    /// Server returned an email; local `public.json` matches (or was
    /// just updated to match).
    ServerLinked,
    /// Server responded 200 with `email: null` — pubkey is not linked
    /// to any email. User should run the magic-link flow.
    ServerUnknown,
    /// Server said the pubkey has no email, but local `public.json` did
    /// — the server revoked authorization from this device (e.g. the
    /// user re-verified from another folder/device). The local email has
    /// been cleared; the UI should surface a "re-verify" affordance.
    Revoked,
    /// Signed call failed (network, 5xx, signature rejection, or the
    /// local save after a successful fetch). `reason` is a short
    /// diagnostic for logging; UI shows a retry button.
    NetworkError { reason: String },
    /// Reconcile was not attempted. Set when:
    ///   - No project is open.
    ///   - No identity exists on disk.
    ///   - Signing key could not be loaded (e.g. keychain locked).
    NotAttempted,
}

/// Pure-data result of a reconcile attempt.
///
/// `identity` is `None` ONLY when there was no identity on disk to
/// reconcile for (no project / no public.json). In every other state
/// — including errors — it carries the identity we tried to reconcile,
/// so the UI can show the pubkey or the last-known email. The frontend
/// caches the whole outcome in a session-scoped store; see
/// `apps/desktop/app/identity/reconcile-store.ts`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ReconcileOutcome {
    pub identity: Option<PublicIdentity>,
    pub state: ReconcileState,
}

/// Generate a new identity for the current project.
///
/// This creates a new random keypair and saves it to `.moss/identity/public.json`.
/// If an identity already exists, this will return an error.
#[tauri::command]
#[specta::specta]
pub async fn generate_identity(
    state: State<'_, AppState>,
) -> Result<PublicIdentity, String> {
    log::info!(target: "identity", "generate_identity: generating new keypair");
    let outcome = async {
        let path = state.require_project_path()?;

        if Identity::exists(&path) {
            return Err("Identity already exists. Use import_identity to replace.".to_string());
        }

        let identity = Identity::generate()
            .map_err(|e| e.to_string())?;

        identity.save(&path)
            .map_err(|e| e.to_string())?;

        // Update the identity service in AppState
        if let Some(service) = state.identity_service().as_mut() {
            service.clear_cache();
        }

        Ok(PublicIdentity {
            pubkey: identity.pubkey,
            email: identity.email,
        })
    }.await;
    match &outcome {
        Ok(id) => log::info!(target: "identity", "generate_identity ok: pubkey={}", id.pubkey.get(..8).unwrap_or(&id.pubkey)),
        Err(e) => log::warn!(target: "identity", "generate_identity failed: {e}"),
    }
    outcome
}

/// Get the current identity for the project.
///
/// Returns the public key and email, but never the private key.
/// Uses the cached IdentityService to avoid redundant disk reads.
#[tauri::command]
#[specta::specta]
pub async fn get_identity(state: State<'_, AppState>) -> Result<Option<PublicIdentity>, String> {
    let mut service_guard = state.identity_service();
    let service = service_guard.as_mut()
        .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())?;

    let identity = match service.get().map_err(|e| e.to_string())? {
        Some(id) => id,
        None => return Ok(None),
    };

    Ok(Some(PublicIdentity {
        pubkey: identity.pubkey.clone(),
        email: identity.email.clone(),
    }))
}

/// Check if an identity exists for the project.
#[tauri::command]
#[specta::specta]
pub async fn has_identity(state: State<'_, AppState>) -> Result<bool, String> {
    let path = state.require_project_path()?;
    Ok(Identity::exists(&path))
}

/// Export the identity's private key for backup.
///
/// Returns the private key in a format suitable for backup.
/// Uses the cached identity from IdentityService, then calls
/// `export_private_key()` which may read from the key file if the signing
/// key isn't loaded in memory.
/// WARNING: This exposes the private key - handle with care!
#[tauri::command]
#[specta::specta]
pub async fn export_identity(
    state: State<'_, AppState>,
) -> Result<String, String> {
    let mut service_guard = state.identity_service();
    let service = service_guard.as_mut()
        .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())?;

    service.ensure_signing_key()
        .map_err(|e| e.to_string())?;

    let identity = service.get()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No identity found. Generate one first.".to_string())?;

    identity.export_private_key()
        .map_err(|e| e.to_string())
}

/// Import an identity from a private key.
///
/// This will overwrite any existing identity for the project.
#[tauri::command]
#[specta::specta]
pub async fn import_identity(
    state: State<'_, AppState>,
    private_key: String,
) -> Result<PublicIdentity, String> {
    log::info!(target: "identity", "import_identity: importing keypair from private key");
    let outcome = async {
        let path = state.require_project_path()?;

        let identity = Identity::import(&private_key)
            .map_err(|e| e.to_string())?;

        identity.save(&path)
            .map_err(|e| e.to_string())?;

        // Clear the identity service cache so it reloads
        if let Some(service) = state.identity_service().as_mut() {
            service.clear_cache();
        }

        Ok(PublicIdentity {
            pubkey: identity.pubkey,
            email: identity.email,
        })
    }.await;
    match &outcome {
        Ok(id) => log::info!(target: "identity", "import_identity ok: pubkey={}", id.pubkey.get(..8).unwrap_or(&id.pubkey)),
        Err(e) => log::warn!(target: "identity", "import_identity failed: {e}"),
    }
    outcome
}

/// Link an email address to the identity.
///
/// This is called after successful magic link verification.
/// Uses the cached identity from IdentityService, clones it for mutation,
/// saves the updated identity, then clears the cache so the next read
/// picks up the new email.
#[tauri::command]
#[specta::specta]
pub async fn link_email_to_identity(
    state: State<'_, AppState>,
    email: String,
) -> Result<PublicIdentity, String> {
    log::info!(target: "identity", "link_email: linking email to identity");
    let outcome = async {
        let path = state.require_project_path()?;

        let mut identity = {
            let mut service_guard = state.identity_service();
            let service = service_guard.as_mut()
                .ok_or_else(|| crate::vault::paths::NO_PROJECT_OPEN.to_string())?;

            service.get_or_create()
                .map_err(|e| e.to_string())?
                .clone()
        };

        identity.link_email(email);

        identity.save(&path)
            .map_err(|e| e.to_string())?;

        // Clear the identity service cache so it reloads with the new email
        if let Some(service) = state.identity_service().as_mut() {
            service.clear_cache();
        }

        Ok(PublicIdentity {
            pubkey: identity.pubkey,
            email: identity.email,
        })
    }.await;
    match &outcome {
        Ok(_) => log::info!(target: "identity", "link_email ok"),
        Err(e) => log::warn!(target: "identity", "link_email failed: {e}"),
    }
    outcome
}

/// Pure reconciliation helper, isolated from `State<AppState>` for testing.
///
/// Takes an owned `Identity` (which MAY already carry an email — the
/// server is authoritative under the pubkey-ACL model, so we must
/// reconcile even when local state looks complete), a project path for
/// persistence, and an async closure that fetches the email from the
/// server. Returns a `ReconcileOutcome` describing the result.
///
/// # Semantics
///
/// - `Ok(Some(server_email))` matching `local.email` → `ServerLinked`,
///   no write.
/// - `Ok(Some(server_email))` differing from `local.email` (or local had
///   no email) → update local, save, `ServerLinked`.
/// - `Ok(None)` with `local.email == Some(_)` → the server has revoked
///   this device's authorization (likely because the user re-verified
///   from another folder/device). Clear local email, save, `Revoked`.
/// - `Ok(None)` with `local.email == None` → `ServerUnknown` (pubkey
///   known to server, not yet linked).
/// - `Err(_)` → `NetworkError { reason }`, local untouched.
async fn reconcile_identity_email_impl<F, Fut, E>(
    mut identity: Identity,
    project_path: PathBuf,
    fetch: F,
) -> ReconcileOutcome
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Option<String>, E>>,
    E: std::fmt::Display,
{
    let pubkey = identity.pubkey.clone();
    let local_email = identity.email.clone();

    match fetch().await {
        Ok(Some(server_email)) => {
            if local_email.as_deref() == Some(server_email.as_str()) {
                // Already in sync — no write.
                ReconcileOutcome {
                    identity: Some(PublicIdentity {
                        pubkey,
                        email: Some(server_email),
                    }),
                    state: ReconcileState::ServerLinked,
                }
            } else {
                // Local was missing or stale — update to match server.
                identity.link_email(server_email.clone());
                match identity.save(&project_path) {
                    Ok(()) => ReconcileOutcome {
                        identity: Some(PublicIdentity {
                            pubkey,
                            email: Some(server_email),
                        }),
                        state: ReconcileState::ServerLinked,
                    },
                    Err(e) => {
                        log::warn!(target: "identity",
                            "reconcile: failed to save identity after server-linked email: {}", e);
                        ReconcileOutcome {
                            identity: Some(PublicIdentity { pubkey, email: local_email }),
                            state: ReconcileState::NetworkError {
                                reason: format!("save failed: {}", e),
                            },
                        }
                    }
                }
            }
        }
        Ok(None) => {
            if local_email.is_some() {
                // Server revoked — clear local.
                log::warn!(target: "identity",
                    "reconcile: server has no email for pubkey but local had one — treating as revoked");
                identity.email = None;
                match identity.save(&project_path) {
                    Ok(()) => ReconcileOutcome {
                        identity: Some(PublicIdentity { pubkey, email: None }),
                        state: ReconcileState::Revoked,
                    },
                    Err(e) => {
                        log::warn!(target: "identity",
                            "reconcile: failed to save identity after revocation: {}", e);
                        ReconcileOutcome {
                            identity: Some(PublicIdentity { pubkey, email: local_email }),
                            state: ReconcileState::NetworkError {
                                reason: format!("save failed: {}", e),
                            },
                        }
                    }
                }
            } else {
                log::debug!(target: "identity", "reconcile: pubkey has no linked email on server");
                ReconcileOutcome {
                    identity: Some(PublicIdentity { pubkey, email: None }),
                    state: ReconcileState::ServerUnknown,
                }
            }
        }
        Err(e) => {
            let reason = e.to_string();
            log::warn!(target: "identity", "reconcile: whoami call failed: {}", reason);
            ReconcileOutcome {
                identity: Some(PublicIdentity { pubkey, email: local_email }),
                state: ReconcileState::NetworkError { reason },
            }
        }
    }
}

/// Fire-and-forget reconcile: safe to call on every project open and
/// on every "retry" button click. This is the **pure** entry point
/// called by the project-open-hooks coordinator; see
/// `crates/moss-desktop/src/project/open_hooks.rs`. The `#[tauri::command]`
/// wrapper below just forwards here.
///
/// Returns an outcome whose `state` is:
///   - `NotAttempted` — nothing to do (no project, no identity, or
///     signing key unavailable).
///   - `ServerLinked` — whoami returned an email matching (or now
///     matching) the local copy.
///   - `ServerUnknown` — pubkey known, no email linked server-side and
///     local also had none.
///   - `Revoked` — server has no email but local did; local was
///     cleared. UI should prompt re-verification.
///   - `NetworkError { reason }` — signed call or local save failed.
///
/// `outcome.identity` is `None` only when no identity exists on disk.
///
/// # Why we never skip when local email is present
///
/// Under the pubkey-ACL model the server can revoke a pubkey (e.g. when the
/// user re-verifies from another device / folder), so a local email does not
/// guarantee the server still agrees. We must call whoami every time to
/// detect revocation.
///
/// On `ServerLinked` (with write) or `Revoked` the identity service
/// cache is cleared so the next `get_identity` reads the updated email.
pub async fn reconcile_identity_email_if_needed_impl(
    state: &AppState,
) -> ReconcileOutcome {
    // Borrow identity + path, then drop the guard before awaiting.
    let (identity, project_path, pubkey, starting_email) = {
        let mut service_guard = state.identity_service();
        let Some(service) = service_guard.as_mut() else {
            // No project open.
            return ReconcileOutcome {
                identity: None,
                state: ReconcileState::NotAttempted,
            };
        };

        let identity_ref = match service.get() {
            Ok(Some(id)) => id,
            Ok(None) => {
                // Project open but no identity file yet.
                return ReconcileOutcome {
                    identity: None,
                    state: ReconcileState::NotAttempted,
                };
            }
            Err(e) => {
                log::warn!(target: "identity",
                    "reconcile_if_needed: identity load failed: {}", e);
                return ReconcileOutcome {
                    identity: None,
                    state: ReconcileState::NotAttempted,
                };
            }
        };

        let pubkey = identity_ref.pubkey.clone();
        let starting_email = identity_ref.email.clone();
        let mut identity = identity_ref.clone();
        if !identity.has_signing_key_loaded() {
            if let Err(e) = identity.signing_key() {
                log::warn!(target: "identity",
                    "reconcile_if_needed: signing key unavailable, skipping: {}", e);
                // A key confirmed gone leaves the folder signed out, and its
                // sign-in (`key_for_sign_in`) makes the replacement. A key
                // that can't be read yet is waited for.
                let state = match e {
                    super::IdentityError::PrivateKeyNotFound => ReconcileState::Revoked,
                    _ => ReconcileState::NotAttempted,
                };
                return ReconcileOutcome {
                    identity: Some(PublicIdentity { pubkey, email: starting_email }),
                    state,
                };
            }
        }

        (identity, service.project_path().to_path_buf(), pubkey, starting_email)
    };

    // Resolve from the captured project_path (not live active_environment): this
    // reconcile may run detached from the foreground folder.
    let env = crate::domain::config::resolve_environment(&project_path.to_string_lossy());
    let client = MossSetaClient::for_environment(&identity, &env);
    let outcome = reconcile_identity_email_impl(identity, project_path, || async move {
        client.whoami().await.map(|r| r.email).map_err(|e| e.to_string())
    })
    .await;

    // Clear the identity-service cache whenever we wrote to disk so subsequent
    // reads pick up the change.
    let wrote_to_disk = match &outcome.state {
        ReconcileState::Revoked => true,
        ReconcileState::ServerLinked => {
            // ServerLinked only writes when the server email differs from local.
            let server_email = outcome.identity.as_ref().and_then(|i| i.email.as_deref());
            server_email != starting_email.as_deref()
        }
        _ => false,
    };
    if wrote_to_disk {
        if let Some(service) = state.identity_service().as_mut() {
            service.clear_cache();
        }
    }

    // Preserve pubkey invariant: on success / error paths we carry the pubkey
    // we reconciled for, not None.
    debug_assert!(outcome.identity.is_some(), "non-guarded path must carry identity");
    debug_assert_eq!(outcome.identity.as_ref().map(|i| &i.pubkey), Some(&pubkey));
    outcome
}

/// Thin Tauri command for the Deployment-tab retry button. For the
/// project-open path, see `run_project_open_hooks` in
/// `project::open_hooks`, which calls the `_impl` helper directly.
#[tauri::command]
#[specta::specta]
pub async fn reconcile_identity_email_if_needed(
    state: State<'_, AppState>,
) -> Result<ReconcileOutcome, String> {
    Ok(reconcile_identity_email_if_needed_impl(&state).await)
}

/// Send a sign-in link for the open folder through moss's one sign-in
/// request, which names the folder and its site, and gives a folder holding a
/// key signed in to another site a key of its own.
async fn send_sign_in(state: &AppState, email: &str, session_id: &str) -> Result<(), String> {
    let email_regex = regex::Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$")
        .map_err(|e| e.to_string())?;
    if !email_regex.is_match(email) {
        return Err("Invalid email format".to_string());
    }
    let folder = state.require_project_path()?;
    let client = MossSetaClient::new_for_environment(&state.active_environment());
    let lang = crate::infra::app_config::app_language().as_locale_str();
    let waiting = |wait: std::time::Duration| log::info!(target: "identity", "sign-in: asking again in {} s", wait.as_secs());
    let sent = moss_build::identity::verify_email::request_sign_in(&folder, &client, email, session_id, Some(lang), waiting).await;
    // The folder may have been given a new key.
    if let Some(service) = state.identity_service().as_mut() {
        service.clear_cache();
    }
    sent.map(|_| ()).map_err(|e| {
        log::error!(target: "identity", "sign-in request failed: {e}");
        match &e {
            crate::domain::seta::client::SetaError::Http(_) => "Could not reach server. Check your connection.".to_string(),
            crate::domain::seta::client::SetaError::Api { message, .. } => message.clone(),
            _ => e.to_string(),
        }
    })
}

/// Send a sign-in link for the open folder; the frontend polls `session_id`.
#[tauri::command]
#[specta::specta]
pub async fn request_email_verification(
    email: String,
    session_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if session_id.len() != 64 {
        return Err("Invalid session ID".to_string());
    }
    send_sign_in(&state, &email, &session_id).await
}

/// Send a sign-in link for the open folder to `email`, which the caller
/// supplies because a signed-out folder's identity no longer records it.
/// Returns the session id to poll with `check_email_verification`.
#[tauri::command]
#[specta::specta]
pub async fn request_reverify(
    state: State<'_, AppState>,
    email: String,
) -> Result<String, String> {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let session_id: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    send_sign_in(&state, &email, &session_id).await?;
    Ok(session_id)
}

/// Check email verification status by polling session.
///
/// Returns `AuthSessionStatus` on success. Returns Err("expired") on 410,
/// Err("pending") on 404, or the error string on other failures.
#[tauri::command]
#[specta::specta]
pub async fn check_email_verification(
    session_id: String,
    state: State<'_, AppState>,
) -> Result<crate::domain::seta::client::AuthSessionStatus, String> {
    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);
    match client.check_auth_status(&session_id).await {
        Ok(status) => Ok(status),
        Err(crate::domain::seta::client::SetaError::Api { status, message }) => {
            if status == 410 {
                Err("expired".to_string())
            } else if status == 404 {
                Err("pending".to_string())
            } else {
                log::error!(target: "identity", "Auth status check failed: {} {}", status, message);
                Err("pending".to_string()) // Keep polling on server errors
            }
        }
        Err(e) => {
            log::error!(target: "identity", "Auth status poll failed: {}", e);
            Err("pending".to_string()) // Keep polling on network errors
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    // export_identity's caller-label gating moved to the central plugin-panel
    // allowlist (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) —
    // `export_identity` is not on it, so a browser-panel caller is refused
    // before this function body ever runs. See
    // window_controller.rs's own gate tests.

    fn new_identity_without_email(project_path: &std::path::Path) -> Identity {
        let identity = Identity::generate().expect("generate identity");
        identity.save(project_path).expect("save identity");
        // Reload so signing_key path + no email from disk is the starting state
        Identity::load(project_path).expect("load identity")
    }

    #[tokio::test]
    async fn test_reconcile_outcome_server_linked_persists_email() {
        let identity = Identity::generate().unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        identity.save(temp_dir.path()).unwrap();
        let reloaded = Identity::load(temp_dir.path()).unwrap();

        let outcome = reconcile_identity_email_impl(
            reloaded,
            temp_dir.path().to_path_buf(),
            || async { Ok::<_, String>(Some("user@example.com".to_string())) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::ServerLinked));
        let identity = outcome.identity.expect("outcome.identity should be Some");
        assert_eq!(identity.email.as_deref(), Some("user@example.com"));

        // And the email is actually persisted to disk.
        let on_disk = Identity::load(temp_dir.path()).unwrap();
        assert_eq!(on_disk.email.as_deref(), Some("user@example.com"));
    }

    #[tokio::test]
    async fn test_reconcile_outcome_server_unknown_returns_email_none() {
        let identity = Identity::generate().unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        identity.save(temp_dir.path()).unwrap();
        let reloaded = Identity::load(temp_dir.path()).unwrap();

        let outcome = reconcile_identity_email_impl(
            reloaded,
            temp_dir.path().to_path_buf(),
            || async { Ok::<_, String>(None) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::ServerUnknown));
        let identity = outcome.identity.expect("outcome.identity should be Some");
        assert_eq!(identity.email, None);
    }

    #[tokio::test]
    async fn test_reconcile_outcome_network_error_carries_reason() {
        let identity = Identity::generate().unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        identity.save(temp_dir.path()).unwrap();
        let reloaded = Identity::load(temp_dir.path()).unwrap();

        let outcome = reconcile_identity_email_impl(
            reloaded,
            temp_dir.path().to_path_buf(),
            || async { Err::<Option<String>, _>("timeout".to_string()) },
        ).await;

        match &outcome.state {
            ReconcileState::NetworkError { reason } => assert!(reason.contains("timeout")),
            other => panic!("expected NetworkError, got {:?}", other),
        }
        let identity = outcome.identity.expect("outcome.identity should be Some");
        assert_eq!(identity.email, None);
    }

    #[tokio::test]
    async fn test_reconcile_outcome_save_failure_is_network_error() {
        // A failure to persist the email (e.g. read-only disk) should surface
        // as NetworkError so the UI offers a retry — not as ServerLinked with
        // a ghost email that isn't on disk. We simulate failure by pointing at
        // a path whose parent is a regular file (mkdir_all fails).
        let temp_dir = tempfile::tempdir().unwrap();
        let blocked = temp_dir.path().join("blocked");
        std::fs::write(&blocked, b"not a dir").unwrap();

        let identity = Identity::generate().unwrap();
        // Do NOT save; we want the save inside reconcile to fail on `blocked`.

        let outcome = reconcile_identity_email_impl(
            identity,
            blocked,
            || async { Ok::<_, String>(Some("user@example.com".to_string())) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::NetworkError { .. }));
        // identity is still Some — we know WHICH identity we tried to reconcile
        // for, we just couldn't persist the email.
        assert!(outcome.identity.is_some());
        assert_eq!(outcome.identity.unwrap().email, None);
    }

    // ── Legacy reconcile tests (retained for regression) ────────────────────

    #[tokio::test]
    async fn reconcile_writes_email_when_server_returns_one() {
        let dir = tempdir().unwrap();
        let identity = new_identity_without_email(dir.path());
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(Some("user@example.com".to_string())) },
        ).await;

        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert_eq!(outcome.identity.as_ref().and_then(|i| i.email.as_deref()), Some("user@example.com"));
        assert!(matches!(outcome.state, ReconcileState::ServerLinked));

        // Persisted to disk.
        let loaded = Identity::load(dir.path()).unwrap();
        assert_eq!(loaded.email.as_deref(), Some("user@example.com"));
    }

    #[tokio::test]
    async fn reconcile_leaves_state_unchanged_when_server_returns_none() {
        let dir = tempdir().unwrap();
        let identity = new_identity_without_email(dir.path());
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(None) },
        ).await;

        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert!(outcome.identity.as_ref().and_then(|i| i.email.as_ref()).is_none());
        assert!(matches!(outcome.state, ReconcileState::ServerUnknown));

        let loaded = Identity::load(dir.path()).unwrap();
        assert!(loaded.email.is_none(), "disk should still have no email");
    }

    #[tokio::test]
    async fn reconcile_silently_ignores_network_errors() {
        let dir = tempdir().unwrap();
        let identity = new_identity_without_email(dir.path());
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Err::<Option<String>, _>("network unreachable".to_string()) },
        ).await;

        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert!(outcome.identity.as_ref().and_then(|i| i.email.as_ref()).is_none());
        assert!(matches!(outcome.state, ReconcileState::NetworkError { .. }));

        let loaded = Identity::load(dir.path()).unwrap();
        assert!(loaded.email.is_none(), "disk should be unchanged on error");
    }

    #[tokio::test]
    async fn reconcile_returns_network_error_when_save_fails() {
        let dir = tempdir().unwrap();
        let identity = new_identity_without_email(dir.path());

        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, b"not a dir").unwrap();

        let outcome = reconcile_identity_email_impl(
            identity,
            blocked,
            || async { Ok::<_, String>(Some("user@example.com".to_string())) },
        ).await;

        assert!(outcome.identity.is_some());
        assert!(outcome.identity.as_ref().and_then(|i| i.email.as_ref()).is_none(),
            "save failure must not surface the email");
        assert!(matches!(outcome.state, ReconcileState::NetworkError { .. }));
    }

    // ── pubkey-ACL model: whoami-always, revocation detection ─────────

    /// Helper: generate a fresh identity, save it with a pre-linked email,
    /// and reload it from disk so it starts in the "already verified" state.
    fn new_identity_with_email(project_path: &std::path::Path, email: &str) -> Identity {
        let mut identity = Identity::generate().expect("generate identity");
        identity.link_email(email.to_string());
        identity.save(project_path).expect("save identity");
        Identity::load(project_path).expect("load identity")
    }

    /// A folder whose key file is gone reads as signed out, so Settings offers
    /// its sign-in; nothing is minted until that sign-in.
    #[tokio::test]
    async fn reconcile_reports_a_lost_key_as_signed_out_and_mints_nothing() {
        let dir = tempdir().unwrap();
        let identity = new_identity_with_email(dir.path(), "user@example.com");
        std::fs::remove_file(dir.path().join(".moss/identity/secret-key")).unwrap();
        let state = AppState::new();
        state.set_project(dir.path().to_path_buf());

        let outcome = reconcile_identity_email_if_needed_impl(&state).await;

        assert!(matches!(outcome.state, ReconcileState::Revoked), "{:?}", outcome.state);
        assert_eq!(outcome.identity.and_then(|i| i.email).as_deref(), Some("user@example.com"));
        assert_eq!(Identity::read_pubkey(dir.path()), Some(identity.pubkey));
        assert!(!dir.path().join(".moss/identity/secret-key").exists());
    }

    #[tokio::test]
    async fn reconcile_server_none_with_local_email_clears_and_returns_revoked() {
        // The server has forgotten this pubkey's email (either
        // because another device re-verified, or the row was deleted), but
        // local still has it. We must clear the local email and surface
        // Revoked so the UI can prompt re-verification.
        let dir = tempdir().unwrap();
        let identity = new_identity_with_email(dir.path(), "user@example.com");
        let pubkey = identity.pubkey.clone();
        assert_eq!(identity.email.as_deref(), Some("user@example.com"),
            "precondition: identity on disk has an email");

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(None) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::Revoked),
            "expected Revoked, got {:?}", outcome.state);
        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert!(outcome.identity.as_ref().and_then(|i| i.email.as_ref()).is_none(),
            "outcome email must be cleared on revocation");

        // And the email is actually removed from disk.
        let on_disk = Identity::load(dir.path()).unwrap();
        assert!(on_disk.email.is_none(), "disk email must be cleared after revocation");
    }

    #[tokio::test]
    async fn reconcile_server_none_without_local_email_returns_server_unknown() {
        // Server says "no email linked" and local never had one: that's the
        // fresh-install state, NOT a revocation. No write.
        let dir = tempdir().unwrap();
        let identity = new_identity_without_email(dir.path());
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(None) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::ServerUnknown),
            "expected ServerUnknown, got {:?}", outcome.state);
        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert!(outcome.identity.as_ref().and_then(|i| i.email.as_ref()).is_none());

        let on_disk = Identity::load(dir.path()).unwrap();
        assert!(on_disk.email.is_none());
    }

    #[tokio::test]
    async fn reconcile_server_matching_email_is_idempotent_no_write() {
        // Server and local agree: ServerLinked, no save. We detect "no save"
        // by staging a read-only parent for the save path — the test would
        // fail with NetworkError instead of ServerLinked if we wrote.
        let dir = tempdir().unwrap();
        let identity = new_identity_with_email(dir.path(), "user@example.com");
        let pubkey = identity.pubkey.clone();

        // Corrupt the public.json on disk so that a save() would overwrite
        // our sentinel. We'll re-read after and assert the sentinel survived.
        let pubjson = dir.path().join(".moss").join("identity").join("public.json");
        let original = std::fs::read_to_string(&pubjson).unwrap();
        std::fs::write(&pubjson, format!("{}\n// sentinel", original)).unwrap();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(Some("user@example.com".to_string())) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::ServerLinked),
            "expected ServerLinked, got {:?}", outcome.state);
        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert_eq!(
            outcome.identity.as_ref().and_then(|i| i.email.as_deref()),
            Some("user@example.com"),
        );

        // The sentinel comment should still be on disk — we didn't rewrite.
        let after = std::fs::read_to_string(&pubjson).unwrap();
        assert!(after.contains("// sentinel"),
            "expected no save on matching email (sentinel gone)");
    }

    #[tokio::test]
    async fn reconcile_server_different_email_updates_local() {
        // Server disagrees with local (new email for the same pubkey — e.g.
        // the user re-verified with a different address that now owns the
        // pubkey). Update local to match.
        let dir = tempdir().unwrap();
        let identity = new_identity_with_email(dir.path(), "old@example.com");
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Ok::<_, String>(Some("new@example.com".to_string())) },
        ).await;

        assert!(matches!(outcome.state, ReconcileState::ServerLinked),
            "expected ServerLinked, got {:?}", outcome.state);
        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert_eq!(
            outcome.identity.as_ref().and_then(|i| i.email.as_deref()),
            Some("new@example.com"),
        );

        let on_disk = Identity::load(dir.path()).unwrap();
        assert_eq!(on_disk.email.as_deref(), Some("new@example.com"));
    }

    #[tokio::test]
    async fn reconcile_network_error_leaves_local_email_unchanged() {
        // Network error must never touch local state — the UI shows a retry
        // affordance, and the already-verified email remains usable
        // offline.
        let dir = tempdir().unwrap();
        let identity = new_identity_with_email(dir.path(), "user@example.com");
        let pubkey = identity.pubkey.clone();

        let outcome = reconcile_identity_email_impl(
            identity,
            dir.path().to_path_buf(),
            || async { Err::<Option<String>, _>("timeout".to_string()) },
        ).await;

        match &outcome.state {
            ReconcileState::NetworkError { reason } => assert!(reason.contains("timeout")),
            other => panic!("expected NetworkError, got {:?}", other),
        }
        assert_eq!(outcome.identity.as_ref().map(|i| i.pubkey.as_str()), Some(pubkey.as_str()));
        assert_eq!(
            outcome.identity.as_ref().and_then(|i| i.email.as_deref()),
            Some("user@example.com"),
            "network error must preserve the local email on the outcome",
        );

        let on_disk = Identity::load(dir.path()).unwrap();
        assert_eq!(on_disk.email.as_deref(), Some("user@example.com"),
            "network error must not touch disk");
    }
}
