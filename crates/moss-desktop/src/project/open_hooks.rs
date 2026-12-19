//! Project-open hook coordinator.
//!
//! When the user opens a folder in moss, several things need to happen before
//! the UI is fully useful:
//!   - Pull remote site data (analytics, comments) for moss-hosted sites.
//!   - Migrate legacy config shapes to the current schema.
//!   - Reconcile local identity email with the server if missing.
//!
//! This module exposes one entry point — `run_project_open_hooks` — that
//! sequences every on-open side effect and returns a structured report.
//!
//! ## Design decisions
//!
//! - **Identity resolved once at the top.** The coordinator loads the
//!   `Identity` from `AppState` before running any hook; each sub-hook
//!   takes `&Identity` (or doesn't need one). Sub-hooks never touch state.
//! - **Panic-isolated.** Each hook runs in its own tokio task; a panic
//!   becomes `HookOutcome::Failed { error: "hook panicked: ..." }`.
//! - **Single-flight.** `AppState.project_open_hook_lock` guards the
//!   coordinator. Overlapping calls see every hook reported as
//!   `Skipped { reason: "concurrent run in progress" }`.
//! - **File watcher is NOT paused.** The rebuild-on-save loop is
//!   idempotent; a benign double-rebuild on first-open-post-upgrade is
//!   acceptable.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;
use std::sync::Arc;
use tauri::State;

use crate::identity::commands::ReconcileOutcome;
use crate::identity::Identity;
use crate::state::AppState;

/// Per-hook outcome. Each variant carries enough information for the UI
/// to render/log/ignore without re-fetching.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HookOutcome {
    Skipped { reason: String },
    Ok { summary: String },
    Warning { summary: String },
    Failed { error: String },
}

impl HookOutcome {
    pub fn skipped(reason: impl Into<String>) -> Self {
        HookOutcome::Skipped { reason: reason.into() }
    }
    pub fn ok(summary: impl Into<String>) -> Self {
        HookOutcome::Ok { summary: summary.into() }
    }
    pub fn warning(summary: impl Into<String>) -> Self {
        HookOutcome::Warning { summary: summary.into() }
    }
    pub fn failed(error: impl Into<String>) -> Self {
        HookOutcome::Failed { error: error.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ProjectOpenReport {
    pub pull_site_data: HookOutcome,
    pub migrate_legacy_config: HookOutcome,
    pub reconcile_identity: HookOutcome,

    /// Structured reconcile detail. `None` for now.
    #[serde(default)]
    pub reconcile_identity_outcome: Option<ReconcileOutcome>,

    /// The folder's answer and the plugins it carries. The shell asks once,
    /// at the first open of a folder whose plugins wait for an answer.
    #[serde(default)]
    pub folder_trust: crate::plugins::plugin_install::FolderTrust,
}

impl ProjectOpenReport {
    fn all_skipped(reason: &str) -> Self {
        Self {
            pull_site_data: HookOutcome::skipped(reason),
            migrate_legacy_config: HookOutcome::skipped(reason),
            reconcile_identity: HookOutcome::skipped(reason),
            reconcile_identity_outcome: None,
            folder_trust: Default::default(),
        }
    }
}

// --- Hook future type alias (public for test harness below) --------------

pub type BoxedHookFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = HookOutcome> + Send>>;

/// Run a single hook's future with panic isolation.
///
/// Spawns the future as a tokio task so that a panic inside the future
/// is caught by tokio's task machinery and converted into a `JoinError`
/// rather than unwinding into the coordinator. The resulting `JoinError`
/// is mapped to `HookOutcome::Failed { error: "hook panicked: ..." }`.
async fn run_isolated(future: BoxedHookFuture) -> HookOutcome {
    match tokio::task::spawn(future).await {
        Ok(outcome) => outcome,
        Err(join_err) => {
            let msg = if join_err.is_panic() {
                let payload = join_err.into_panic();
                if let Some(s) = payload.downcast_ref::<&str>() {
                    s.to_string()
                } else if let Some(s) = payload.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unknown panic payload".to_string()
                }
            } else {
                "task cancelled".to_string()
            };
            HookOutcome::failed(format!("hook panicked: {}", msg))
        }
    }
}

/// Tauri command entry point.
///
/// Resolves identity from state ONCE, then dispatches to `run_hooks_impl`.
/// Acquires the single-flight lock; if it's already held, returns an
/// all-`Skipped` report.
#[tauri::command]
#[specta::specta]
pub async fn run_project_open_hooks(
    state: State<'_, AppState>,
) -> Result<ProjectOpenReport, String> {
    let project_path = state.require_project_path()?;

    // Single-flight: if another coordinator run is in-flight, skip cleanly.
    let lock = state.project_open_hook_lock();
    let _guard = match lock.try_lock_owned() {
        Ok(g) => g,
        Err(_) => {
            return Ok(ProjectOpenReport::all_skipped("concurrent run in progress"));
        }
    };

    // Resolve identity ONCE. Sub-hooks never re-resolve.
    // If no identity is available (fresh project, no keychain), we still
    // run the hooks — they individually decide whether they need identity.
    let identity = {
        let mut guard = state.identity_service();
        match guard.as_mut() {
            Some(service) => match service.ensure_signing_key() {
                Ok(()) => service.get_or_create().ok().cloned(),
                Err(_) => None,
            },
            None => None,
        }
    };

    Ok(run_hooks_impl(&project_path, identity.as_ref()).await)
}

/// Sequenced execution of every registered hook, with panic isolation.
///
/// Ordering contract: `migrate_legacy_config` → `pull_site_data` →
/// `reconcile_identity`. Migrations must finish first so downstream
/// hooks see the migrated config. `pull_site_data` runs before reconcile
/// to keep the network-heavy call off the critical identity path.
///
/// A benign double-rebuild may occur if the file watcher notices a
/// coordinator-written config change mid-run. We accept this over a
/// watcher pause/resume pair: the rebuild is idempotent and cheap, and a
/// paired pause/resume risks leaving the watcher stuck if a panic fires
/// between them.
pub async fn run_hooks_impl(
    project_path: &Path,
    identity: Option<&Identity>,
) -> ProjectOpenReport {
    // 1. Legacy config migrations: adopt a domain stranded in state.toml
    // into config.toml. Must run before pull_site_data so reconciliation
    // sees the migrated intent.
    let migrate_legacy_config = {
        let path = project_path.to_path_buf();
        run_isolated(Box::pin(async move { migrate_legacy_domain_hook(&path) })).await
    };

    // 1b. Validate services schema v2. Logs warnings on unknown providers or
    // wiring errors; does not abort the open flow. Follow-up work will surface
    // this via the UI through ProjectOpenReport (no warnings field yet).
    {
        let path_str = project_path.to_string_lossy().to_string();
        if let Ok(cfg) = crate::domain::config::get_services_config(&path_str) {
            if let Err(e) = cfg.validate() {
                log::warn!("services config validation failed: {e}");
            }
        }
    }

    // 2. Pull remote site data (moss-hosted analytics, comments).
    let pull_site_data = match identity {
        Some(id) => {
            let path = project_path.to_path_buf();
            let id = id.clone();
            run_isolated(Box::pin(async move { pull_site_data_hook(&path, &id).await })).await
        }
        None => HookOutcome::skipped("no identity available"),
    };

    // 3. Identity email reconcile: no reconciler is registered, so it always skips.
    let reconcile_identity =
        run_isolated(Box::pin(async { HookOutcome::skipped("no reconcile registered") })).await;
    let reconcile_identity_outcome: Option<ReconcileOutcome> = None;

    // 4. The folder's answer and its plugins. A refused `process` or `enhance`
    // plugin leaves no trace on screen, so the shell asks about the folder
    // here. A read, not a hook of its own.
    let folder_trust = crate::plugins::plugin_install::folder_trust(&project_path.to_string_lossy());

    ProjectOpenReport {
        pull_site_data,
        migrate_legacy_config,
        reconcile_identity,
        reconcile_identity_outcome,
        folder_trust,
    }
}

/// One-way adoption of the legacy state.toml `domain` into config.toml
/// `[site].domain`. The state field predates the intent/observation split:
/// domain is authored intent and belongs in the git-tracked file, while
/// state.toml is rewritten wholesale by moss. The legacy field is
/// `skip_serializing`, so the next state save retires it from disk — this
/// hook is what carries the value across before that happens. Known window:
/// if adoption FAILS (config.toml unwritable), a later state save still
/// retires the legacy field, losing the value; keeping the field alive on
/// failure would reopen the drift this split closes, so the window is
/// accepted and named here rather than guarded.
///
/// The adopt/keep/conflict policy is `reconcile_domain` — the same one the
/// server reconcile uses — with the legacy value standing in for "what the
/// server says". Stating it twice is how the two would drift.
fn migrate_legacy_domain_hook(project_path: &Path) -> HookOutcome {
    use moss_build::config::deployment::{reconcile_domain, DomainReconciliation};
    let path_str = project_path.to_string_lossy().to_string();
    let legacy = match moss_build::build::site_config::read_deployment_state(&path_str) {
        Ok(state) => state.domain.filter(|d| !d.trim().is_empty()),
        Err(e) => return HookOutcome::failed(format!("read state.toml: {e}")),
    };
    let Some(legacy) = legacy else {
        return HookOutcome::skipped("no legacy domain in state.toml");
    };
    let authored = crate::domain::config::get_domain_config(&path_str)
        .ok()
        .and_then(|c| c.domain);
    match reconcile_domain(authored.as_deref(), std::slice::from_ref(&legacy)) {
        DomainReconciliation::Settled => HookOutcome::skipped("domain already in config.toml"),
        DomainReconciliation::Adopt(domain) => {
            match crate::domain::config::save_site_str(&path_str, "domain", &domain) {
                Ok(()) => {
                    log::info!("migrated domain {} from state.toml into config.toml", domain);
                    HookOutcome::ok(format!("migrated domain {}", domain))
                }
                Err(e) => HookOutcome::failed(format!("migrate domain {}: {}", domain, e)),
            }
        }
        DomainReconciliation::Conflict { authored, .. } => {
            log::warn!(
                "legacy state.toml domain {} disagrees with config.toml domain {}; keeping config.toml",
                legacy,
                authored
            );
            HookOutcome::ok(format!("kept config.toml domain {} over legacy {}", authored, legacy))
        }
    }
}

/// Wrapper around `deploy::pull_site_data_if_hosted_impl` that converts
/// its `Result` into a `HookOutcome`.
async fn pull_site_data_hook(project_path: &Path, identity: &Identity) -> HookOutcome {
    match crate::deploy::pull_site_data_if_hosted_impl(project_path, identity).await {
        Ok(None) => HookOutcome::skipped("site not moss-hosted"),
        Ok(Some(summary)) => HookOutcome::ok(summary),
        Err(e) => HookOutcome::failed(e),
    }
}

// --- Test harness ---------------------------------------------------------

#[cfg(test)]
pub(crate) struct TestHooks {
    pub pull: BoxedHookFuture,
    pub migrate: BoxedHookFuture,
    pub reconcile: BoxedHookFuture,
}

#[cfg(test)]
pub(crate) async fn run_hooks_with_impl(hooks: TestHooks) -> ProjectOpenReport {
    let migrate_legacy_config = run_isolated(hooks.migrate).await;
    let pull_site_data = run_isolated(hooks.pull).await;
    let reconcile_identity = run_isolated(hooks.reconcile).await;
    ProjectOpenReport {
        pull_site_data,
        migrate_legacy_config,
        reconcile_identity,
        reconcile_identity_outcome: None,
        folder_trust: Default::default(),
    }
}

#[cfg(test)]
type HookFactory =
    Box<dyn Fn() -> BoxedHookFuture + Send + Sync>;

#[cfg(test)]
pub(crate) async fn run_hooks_with_lock(
    lock: Arc<tokio::sync::Mutex<()>>,
    pull: HookFactory,
    migrate: HookFactory,
    reconcile: HookFactory,
) -> ProjectOpenReport {
    let _guard = match Arc::clone(&lock).try_lock_owned() {
        Ok(g) => g,
        Err(_) => return ProjectOpenReport::all_skipped("concurrent run in progress"),
    };
    let migrate_legacy_config = run_isolated(migrate()).await;
    let pull_site_data = run_isolated(pull()).await;
    let reconcile_identity = run_isolated(reconcile()).await;
    ProjectOpenReport {
        pull_site_data,
        migrate_legacy_config,
        reconcile_identity,
        reconcile_identity_outcome: None,
        folder_trust: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    fn mk_ok(summary: &str) -> BoxedHookFuture {
        let s = summary.to_string();
        Box::pin(async move { HookOutcome::ok(s) })
    }

    fn mk_fail(error: &str) -> BoxedHookFuture {
        let e = error.to_string();
        Box::pin(async move { HookOutcome::failed(e) })
    }

    fn mk_panic() -> BoxedHookFuture {
        Box::pin(async move {
            panic!("boom");
        })
    }

    fn mk_hooks(
        pull: BoxedHookFuture,
        migrate: BoxedHookFuture,
        reconcile: BoxedHookFuture,
    ) -> TestHooks {
        TestHooks { pull, migrate, reconcile }
    }

    #[test]
    fn migrate_adopts_legacy_state_domain_into_config_toml() {
        let tmp = tempfile::TempDir::new().unwrap();
        let moss = tmp.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("state.toml"), "[deployment]\ndomain = \"tide-weekly.example\"\n")
            .unwrap();

        let outcome = migrate_legacy_domain_hook(tmp.path());
        assert!(matches!(outcome, HookOutcome::Ok { .. }), "{outcome:?}");

        let config = std::fs::read_to_string(moss.join("config.toml")).unwrap();
        assert!(config.contains("tide-weekly.example"), "domain not adopted: {config}");
        // Second open: nothing left to migrate.
        let again = migrate_legacy_domain_hook(tmp.path());
        assert!(matches!(again, HookOutcome::Skipped { .. }), "{again:?}");
    }

    #[test]
    fn migrate_keeps_config_toml_domain_on_disagreement() {
        let tmp = tempfile::TempDir::new().unwrap();
        let moss = tmp.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("state.toml"), "[deployment]\ndomain = \"stale.example\"\n")
            .unwrap();
        std::fs::write(moss.join("config.toml"), "[site]\ndomain = \"authored.example\"\n")
            .unwrap();

        let outcome = migrate_legacy_domain_hook(tmp.path());
        assert!(matches!(outcome, HookOutcome::Ok { .. }), "{outcome:?}");

        let config = std::fs::read_to_string(moss.join("config.toml")).unwrap();
        assert!(config.contains("authored.example"), "config.toml must win: {config}");
        assert!(!config.contains("stale.example"), "legacy value clobbered the authored one");
    }

    #[tokio::test]
    async fn test_empty_report_when_all_hooks_skipped() {
        let hooks = mk_hooks(
            Box::pin(async { HookOutcome::skipped("no") }),
            Box::pin(async { HookOutcome::skipped("no") }),
            Box::pin(async { HookOutcome::skipped("no") }),
        );
        let report = run_hooks_with_impl(hooks).await;
        assert!(matches!(report.pull_site_data, HookOutcome::Skipped { .. }));
        assert!(matches!(report.migrate_legacy_config, HookOutcome::Skipped { .. }));
        assert!(matches!(report.reconcile_identity, HookOutcome::Skipped { .. }));
        assert!(report.reconcile_identity_outcome.is_none());
    }

    #[tokio::test]
    async fn test_hooks_run_sequentially_not_concurrently() {
        // Documents the ordering contract: migrate → pull → reconcile.
        // A slow migrate must complete before pull starts.
        let counter = Arc::new(AtomicU32::new(0));
        let migrate_seen = Arc::new(AtomicU32::new(99));
        let pull_seen = Arc::new(AtomicU32::new(99));
        let reconcile_seen = Arc::new(AtomicU32::new(99));

        let c1 = counter.clone(); let s1 = migrate_seen.clone();
        let c2 = counter.clone(); let s2 = pull_seen.clone();
        let c3 = counter.clone(); let s3 = reconcile_seen.clone();

        let hooks = mk_hooks(
            Box::pin(async move {
                s2.store(c2.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
                HookOutcome::ok("pull")
            }),
            Box::pin(async move {
                s1.store(c1.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                HookOutcome::ok("migrate")
            }),
            Box::pin(async move {
                s3.store(c3.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
                HookOutcome::ok("reconcile")
            }),
        );

        run_hooks_with_impl(hooks).await;

        assert_eq!(migrate_seen.load(Ordering::SeqCst), 0, "migrate ran first");
        assert_eq!(pull_seen.load(Ordering::SeqCst), 1, "pull ran second");
        assert_eq!(reconcile_seen.load(Ordering::SeqCst), 2, "reconcile ran last");
    }

    #[tokio::test]
    async fn test_failing_hook_does_not_block_subsequent_hooks() {
        let hooks = mk_hooks(
            mk_ok("pulled"),
            mk_fail("boom"),
            mk_ok("ok"),
        );
        let report = run_hooks_with_impl(hooks).await;
        assert!(matches!(report.migrate_legacy_config, HookOutcome::Failed { .. }));
        assert!(matches!(report.reconcile_identity, HookOutcome::Ok { .. }));
    }

    #[tokio::test]
    async fn test_panicking_hook_is_reported_as_failed_not_aborted() {
        // A panic inside one hook must not unwind the coordinator.
        // It must produce HookOutcome::Failed with a "hook panicked" error.
        let hooks = mk_hooks(
            mk_ok("pulled"),
            mk_panic(),                // panics mid-future
            mk_ok("reconciled"),
        );
        let report = run_hooks_with_impl(hooks).await;
        match report.migrate_legacy_config {
            HookOutcome::Failed { ref error } => {
                assert!(error.contains("panic"), "error should mention panic: {}", error);
            }
            other => panic!("expected Failed, got {:?}", other),
        }
        // Subsequent hook still runs.
        assert!(matches!(report.reconcile_identity, HookOutcome::Ok { .. }));
    }

    #[tokio::test]
    async fn test_reentrancy_returns_skipped_for_all_hooks() {
        // Acquire the lock; a second call while held must see every hook
        // reported as Skipped { reason: "concurrent run in progress" }.
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        let _held = lock.clone().lock_owned().await;

        let report = run_hooks_with_lock(
            lock.clone(),
            Box::new(|| Box::pin(async { HookOutcome::ok("unreached") })),
            Box::new(|| Box::pin(async { HookOutcome::ok("unreached") })),
            Box::new(|| Box::pin(async { HookOutcome::ok("unreached") })),
        )
        .await;

        for outcome in [
            &report.pull_site_data,
            &report.migrate_legacy_config,
            &report.reconcile_identity,
        ] {
            match outcome {
                HookOutcome::Skipped { reason } => {
                    assert!(reason.contains("concurrent"), "reason: {}", reason);
                }
                other => panic!("expected Skipped(concurrent), got {:?}", other),
            }
        }
    }
}
