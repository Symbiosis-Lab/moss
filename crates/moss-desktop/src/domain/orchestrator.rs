//! Domain Lifecycle Orchestrator
//!
//! Single code path for the entire "make this domain work" lifecycle.
//!
//! # Guiding Principles
//!
//! 1. **One code path** — Every entry point (build, deploy, settings save,
//!    email verification callback) calls [`ensure_domain_fully_ready`]. There is
//!    no other DNS configuration function. If you need domain readiness, call this.
//!
//! 2. **Idempotent** — Safe to call repeatedly. Each step checks current state
//!    and skips work already done. Calling it 10 times produces the same result
//!    as calling it once.
//!
//! 3. **Self-healing** — If any previous step failed (DNS config, platform hook,
//!    HTTP verification), the next invocation retries from that step. No manual
//!    intervention required.
//!
//! 4. **Verified** — The success toast ("domain is live!") is only shown after
//!    HTTP 200 is confirmed via polling. DNS configuration alone is not success.
//!
//! # Lifecycle Steps
//!
//! 1. Load config — bail if no domain or no deployment
//! 2. Load identity (eager — calls `ensure_signing_key`)
//! 3. Query live DNS zone via OpenSRS
//! 4. If records differ AND deployer is NOT moss → configure via OpenSRS.
//!    (moss DNS is server-owned: the seta reconciler writes the zone when the
//!    domain is linked in step 5.)
//! 5. Call deploy plugin's `configure_domain` hook (e.g., platform CNAME)
//! 6. Return immediately to caller with `DnsConfigured` or `Ready`
//! 7. Detached task polls domain via HTTPS until 200, then emits `MossEvent::ShowToast`
//!
//! # Concurrency
//!
//! A RAII drop guard ([`AcquiredGuard`]) prevents multiple simultaneous runs.
//! If a second call arrives while the orchestrator is running, it returns
//! `Err("Domain check already in progress")` immediately.
//!
//! # Cancellation
//!
//! The polling loop checks `state.project_path()` each iteration. If the user
//! switches to a different project, polling stops gracefully.

use crate::domain::config::{get_domain_config, save_domain_config};
use crate::domain::dns::{dns_records_match, generate_dns_records};
use crate::domain::seta::client::MossSetaClient;
use crate::domain::progress::{to_job_state, DomainPhase};
use crate::domain::types::DomainReadyResult;
use crate::identity::Identity;
use crate::state::AppState;
use crate::tasks::{TaskHandle, TaskKind, TaskRegistry, TaskScope, TaskTone, Verb, WindowId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::Manager;

/// What kind of action triggered a domain check. This is DATA on the single
/// `ensure_domain_fully_ready` entry point (preserving the "one code path"
/// principle in this module's doc), NOT a second function or a caller-side
/// `if is_preview`. It lets PREVIEW be strictly read-only/non-networked while
/// DEPLOY keeps the full DNS orchestration.
///
/// Why: a plain local PREVIEW build spawns this orchestrator
/// (build.rs, after every GUI build). When the previewed site's committed
/// config points at a domain the current account doesn't own (e.g. moss's own
/// mosspub.com landing site), a transient live-probe miss would fall through
/// to the ownership-gated seta API → 403 → an interruptive "verify your email"
/// advisory on a read-only preview. `Preview` now returns after the local
/// config read + live probe and NEVER calls the seta API or spawns a Job row;
/// domain state belongs on the Deployment settings page, not a preview
/// interrupt. `Deploy` (deploy, settings-save, manual connect, email-callback)
/// keeps today's full orchestration byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainCheckTrigger {
    Preview,
    Deploy,
}

/// Concurrency guard — prevents multiple simultaneous orchestrator runs.
///
/// Managed as Tauri state. The orchestrator acquires this before running
/// and releases it on completion (or panic) via [`AcquiredGuard`].
///
/// Carries no link-failure backoff: a Preview-triggered call returns at the
/// read-only gate in `run_orchestrator` before any link attempt, and a
/// Deploy-triggered call must force a fresh attempt, so a throttle could only
/// fire on a call it must not apply to. `decide_fast_path`'s evidence gate
/// already returns before any link attempt for a domain with a good verdict.
pub struct DomainOrchestratorGuard {
    running: AtomicBool,
}

impl DomainOrchestratorGuard {
    pub fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
        }
    }
}

/// RAII guard that releases the [`AtomicBool`] on drop (including panics).
///
/// This ensures the orchestrator lock is always released, even if the async
/// function is cancelled or panics.
struct AcquiredGuard<'a>(&'a AtomicBool);

impl Drop for AcquiredGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Single orchestrator for the domain lifecycle.
///
/// This is the ONE function that all entry points call. See module-level docs
/// for guiding principles and lifecycle steps.
///
/// Returns after DNS + platform config. Polling runs in a detached task.
/// Drives a Preview-scope Domain Job (the unified Job model) whose Running/
/// Awaiting/Done states the panel renderers consume.
/// Emits `MossEvent::ShowToast` when verified live via HTTP 200 (from detached poll).
pub async fn ensure_domain_fully_ready(
    app: &tauri::AppHandle,
    folder_path: &str,
    trigger: DomainCheckTrigger,
) -> Result<DomainReadyResult, String> {
    // Concurrency guard — return error if already running (not NoDomain, since
    // that would be semantically incorrect)
    let guard_state = app
        .try_state::<DomainOrchestratorGuard>()
        .ok_or("DomainOrchestratorGuard not managed")?;

    if guard_state
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        log::debug!(target: "dns", "Domain orchestrator already running, skipping");
        return Err("Domain check already in progress".to_string());
    }

    // RAII guard ensures release on all paths including panics and timeouts
    let _guard = AcquiredGuard(&guard_state.running);

    // Safety net: if run_orchestrator hangs (e.g. DNS resolution deadlock),
    // the timeout fires and the RAII guard releases the AtomicBool.
    // Normal operations complete in <15s; 60s is a generous upper bound.
    match tokio::time::timeout(
        std::time::Duration::from_secs(60),
        run_orchestrator(app, folder_path, trigger),
    )
    .await
    {
        Ok(result) => result,
        Err(_elapsed) => {
            log::error!(target: "dns", "Domain orchestrator timed out after 60s");
            Err("Domain orchestrator timed out".to_string())
        }
    }
}

/// Pure decision for a read-only PREVIEW domain check: given whether DNS was
/// already configured locally (from the project's saved config), report the
/// local state WITHOUT any network / seta-API call. Extracted so the Preview
/// gate in `run_orchestrator` is unit-testable without an AppHandle. Reaching
/// this point already established the domain + dns_target are present (the two
/// early `NoDomain` / `NeedsDeployment` returns above), so the only remaining
/// distinction is whether DNS was confirmed configured.
fn preview_domain_result(dns_configured: bool, domain: String) -> DomainReadyResult {
    if dns_configured {
        DomainReadyResult::DnsConfigured { domain }
    } else {
        DomainReadyResult::NeedsDeployment { domain }
    }
}

/// What the fast path (a domain marked `dns_configured` in the persisted
/// observation) should do, given one quick probe. Extracted — same reason as
/// [`preview_domain_result`] — so the rule this module exists to enforce is
/// unit-testable without a Tauri app or a network call: **a quick-probe miss
/// against a good verdict is inconclusive, never evidence the domain broke.**
///
/// The three
/// outcomes:
///
/// - `ReadyConfirmed` — the quick probe just confirmed the good verdict live.
/// - `ReadyOnGoodVerdict` — a `Deploy`-triggered miss against a good verdict.
///   One HTTP GET with a 5s timeout cannot tell a slow edge from a real
///   outage, so this is inconclusive: publish proceeds on the strength of the
///   recorded verdict alone, with no visible orchestration and no repeat
///   `link_custom_domain` call.
/// - `RunFullOrchestration` — everything else: no good verdict yet (the
///   domain has never verified, or a confirmed contradiction already reset
///   it — both read the same way here, as `dns_configured = false`), or a
///   `Preview` trigger whose own read-only gate (below, unchanged) decides
///   what to report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FastPathOutcome {
    ReadyConfirmed,
    ReadyOnGoodVerdict,
    RunFullOrchestration,
}

fn decide_fast_path(
    dns_configured: bool,
    quick_probe_live: bool,
    trigger: DomainCheckTrigger,
) -> FastPathOutcome {
    if dns_configured {
        if quick_probe_live {
            return FastPathOutcome::ReadyConfirmed;
        }
        if trigger == DomainCheckTrigger::Deploy {
            return FastPathOutcome::ReadyOnGoodVerdict;
        }
    }
    FastPathOutcome::RunFullOrchestration
}

/// Inner orchestrator logic — separated for readability.
///
/// The caller holds the concurrency guard via RAII; nothing here reads it.
async fn run_orchestrator(
    app: &tauri::AppHandle,
    folder_path: &str,
    trigger: DomainCheckTrigger,
) -> Result<DomainReadyResult, String> {
    // Step 1: Load config — bail early if no domain or no deployment
    let config = get_domain_config(folder_path)?;

    let domain = match config.domain {
        Some(ref d) if !d.is_empty() => d.clone(),
        _ => return Ok(DomainReadyResult::NoDomain),
    };

    let dns_target = match config.dns_target {
        Some(ref t) if !t.records.is_empty() => t.clone(),
        _ => return Ok(DomainReadyResult::NeedsDeployment { domain }),
    };

    // Fast path: if DNS was previously configured and domain is already live,
    // skip everything — no zone query, no signing, no hook, no polling.
    // This prevents visual noise (progress bar, toast) on every preview.
    //
    // The quick probe only runs when there IS a good verdict to check —
    // avoids a wasted network call when `decide_fast_path` would run full
    // orchestration regardless (no verdict yet).
    let quick_probe_result = if config.dns_configured {
        quick_probe_live(&domain).await
    } else {
        false
    };
    match decide_fast_path(config.dns_configured, quick_probe_result, trigger) {
        FastPathOutcome::ReadyConfirmed => {
            log::debug!(target: "dns", "Domain {} already configured and live — skipping orchestrator", domain);
            return Ok(DomainReadyResult::Ready { domain });
        }
        FastPathOutcome::ReadyOnGoodVerdict => {
            // A quick-probe miss against a good verdict is INCONCLUSIVE, not
            // evidence the domain broke — see `decide_fast_path`'s doc. The
            // deploy proceeds quietly: no Job row, no repeat
            // `link_custom_domain` call. But "moss probes it when needed"
            // means a publish IS when it is needed — so a real probe (records
            // + HTTPS, the same one the settings panel uses) still runs, just
            // quietly in the background, and feeds the same evidence gate.
            // Only a CONFIRMED contradiction (`domain::connect::contradiction`)
            // may reset `dns_configured` and reopen the full path below.
            log::debug!(
                target: "dns",
                "Domain {} has a good verdict; quick-probe miss is inconclusive — publishing now, verifying quietly in the background",
                domain
            );
            crate::domain::connect::contradiction::spawn_quiet_verification(
                app,
                folder_path,
                domain.clone(),
                dns_target.clone(),
            );
            return Ok(DomainReadyResult::Ready { domain });
        }
        FastPathOutcome::RunFullOrchestration => {
            if config.dns_configured {
                // Domain was configured but isn't reachable on a Preview
                // trigger — fall through to the Preview gate just below,
                // which reports the local state without a network round trip
                // (self-healing continues on the next Deploy).
                log::debug!(target: "dns", "Domain {} marked as configured but not reachable — running full check", domain);
            }
        }
    }

    // PREVIEW GATE: a preview is read-only — it must NEVER call the
    // ownership-gated seta API (get_dns_zone / link_custom_domain) or spawn a
    // Job row. The fast-path above already returned Ready if the domain was live.
    // If we're here on a Preview trigger, the domain is configured-but-not-live
    // (or not yet configured): report the local config state and STOP, without
    // the seta round-trip that produced the 403 "verify your email" advisory on
    // a plain preview. Domain/verification state is surfaced on the Deployment
    // settings page (get_deployment_status, a local read), not here. Deploy
    // (and settings-save / manual-connect / email-callback, which all pass
    // Deploy) fall through to the full orchestration below, unchanged.
    if trigger == DomainCheckTrigger::Preview {
        log::debug!(target: "dns", "Preview trigger for {}: read-only, skipping full DNS orchestration", domain);
        return Ok(preview_domain_result(config.dns_configured, domain));
    }

    // Every line from here down runs only for a Deploy trigger with no good
    // verdict yet: `decide_fast_path` above already returned for a good
    // verdict, and the Preview gate above already returned for a preview. No
    // link-failure backoff throttles this path: its only caller is this
    // Deploy-triggered one, which must force a fresh attempt (see
    // `DomainOrchestratorGuard`'s doc).

    // Step 3: spawn ONE Domain Job on the unified Job model. Scope `Preview`
    // (the glass panel reads Preview-scope Jobs) + `Ambient` tone so the
    // titlebar/inline renderers ignore it. `None` if the registry isn't managed
    // (degrades gracefully — the orchestrator still runs, just without a panel
    // row). This is the sole progress channel: the legacy `domain-dns-progress`
    // string-event stream was retired (no frontend consumer).
    let mut domain_job: Option<TaskHandle> = app
        .try_state::<Arc<TaskRegistry>>()
        .map(|reg| reg.inner().clone())
        .map(|reg| {
            let mut h = reg.spawn(
                WindowId::from("main"),
                TaskScope::Preview,
                TaskKind::Deploy,
                TaskTone::Ambient,
            );
            h.title(crate::infra::app_advisory::fmt(
                "connecting_domain",
                &[("domain", &domain)],
            ));
            h.set_state(to_job_state(&DomainPhase::Checking {
                domain: domain.clone(),
            }));
            h
        });

    // Step 2: Load identity eagerly — calls ensure_signing_key to load key from file
    let identity = match load_identity_eager(app, folder_path) {
        Ok(id) => id,
        Err(e) => {
            log::debug!(target: "dns", "Cannot load identity for domain orchestrator: {}", e);
            if let Some(j) = domain_job.take() {
                j.cancelled();
            }
            return Err(e);
        }
    };

    // Resolve env from the CAPTURED folder_path (not the live active folder):
    // a folder switch during the ~2-min DNS poll must not redirect this orchestrator's backend.
    let env = crate::domain::config::resolve_environment(folder_path);
    let client = MossSetaClient::for_environment(&identity, &env);

    // Step 3: Query live DNS zone via OpenSRS
    let zone = match client.get_dns_zone(&domain).await {
        Ok(z) => z,
        Err(crate::domain::seta::client::SetaError::Api { status: 403, .. }) => {
            log::info!(target: "dns", "Email verification required for DNS operations on {}", domain);
            // The 403 becomes the Awaiting interrupt — a typed
            // Action::InApp{SignIn} ("Open Settings"), not just a toast. The Job
            // stays Awaiting (non-terminal). The toast is removed; the
            // persistent Job row is the home for this advisory.
            if let Some(ref j) = domain_job {
                j.set_state(to_job_state(&DomainPhase::NeedsEmailVerification {
                    domain: domain.clone(),
                }));
            }
            return Ok(DomainReadyResult::NeedsEmailVerification { domain });
        }
        Err(e) => {
            log::warn!(target: "dns", "Failed to query DNS zone for {}: {}", domain, e);
            // Can't determine state — try to configure anyway (self-healing)
            crate::domain::seta::dns::DnsZoneResponse {
                domain: domain.clone(),
                records: vec![],
            }
        }
    };

    // Step 4: Generate expected records and compare against live zone
    let deploy_method = config.deploy_method.as_deref().unwrap_or("");
    let expected = generate_dns_records(&domain, &dns_target, deploy_method);

    if expected.is_empty() {
        if let Some(j) = domain_job.take() {
            j.set_state(to_job_state(&DomainPhase::Dismissed {
                domain: domain.clone(),
            }));
        }
        return Ok(DomainReadyResult::NeedsDeployment { domain });
    }

    // For moss hosting the seta server is the sole DNS writer — it reconciles the
    // OpenSRS zone server-side when the domain is linked below (POST /:domain/dns
    // is a server-side no-op). Skip the redundant client-side write for moss; only
    // plugin-based deployers (GitHub Pages, etc.) still configure DNS from here.
    // The zone read above is kept (it surfaces the email-verification 403).
    let dns_was_configured = if deploy_method != "moss" && !dns_records_match(&zone, &expected) {
        // Records differ — configure via OpenSRS (non-moss deployers only)
        if let Some(ref j) = domain_job {
            j.set_state(to_job_state(&DomainPhase::ConfiguringDns {
                domain: domain.clone(),
            }));
        }

        log::info!(
            target: "dns",
            "DNS records for {} need updating ({} expected records)",
            domain, expected.len()
        );

        match client.configure_dns(&domain, &expected).await {
            Ok(_) => {
                log::info!(target: "dns", "DNS records configured for {}", domain);
                true
            }
            Err(e) => {
                let error = format!("{}", e);
                log::error!(target: "dns", "DNS configuration failed for {}: {}", domain, error);
                // No toast: the persistent Job row (failed)
                // is the home for this failure signal.
                if let Some(j) = domain_job.take() {
                    j.failed(error.clone(), true);
                }
                return Ok(DomainReadyResult::DnsConfigFailed { domain, error });
            }
        }
    } else {
        // Either records already matched (non-moss, idempotent) OR the deployer
        // is moss and the client intentionally skips the write (server-owned zone).
        false
    };

    // Record the fresh DNS verdict if it was just configured or wasn't marked yet
    if dns_was_configured || !config.dns_configured {
        if let Err(e) = super::config::record_dns_verified(folder_path) {
            log::warn!(target: "dns", "Failed to save domain observation: {}", e);
        }
    }

    // Step 5: Platform-specific configuration
    if let Some(ref j) = domain_job {
        j.set_state(to_job_state(&DomainPhase::ConfiguringPlatform {
            domain: domain.clone(),
        }));
    }

    /// Link outcome classifier for moss-hosted domains.
    ///
    /// A 409 conflict means another site already owns this domain (cross-site
    /// conflict) — that is a REAL error requiring user action, not a transient
    /// server glitch. Any other error is treated as transient/soft: we record
    /// it in the backoff guard and show a "NeedsAction" (non-red) Job state so
    /// the user is informed but not alarmed by a red row on every rebuild.
    #[derive(Debug)]
    enum LinkOutcome {
        Ok,
        /// 409 cross-site conflict — requires user action to resolve.
        CrossSiteConflict(String),
        /// Transient/soft server error — backoff + soft Job state.
        Transient(String),
    }

    let link_outcome = if deploy_method == "moss" {
        if let Some(ref site_id) = config.site_id {
            // Link the domain as entered by the user
            let primary_result = client.link_custom_domain(site_id, &domain).await;
            let outcome = match primary_result {
                Ok(()) => {
                    log::info!(target: "dns", "Custom domain {} linked to site {}", domain, site_id);
                    LinkOutcome::Ok
                }
                Err(crate::domain::seta::client::SetaError::Api { status: 409, ref message }) => {
                    log::error!(target: "dns", "Custom domain {} conflict (409): {}", domain, message);
                    LinkOutcome::CrossSiteConflict(message.clone())
                }
                Err(ref e) => {
                    log::error!(target: "dns", "Failed to link custom domain {} to site {}: {}", domain, site_id, e);
                    LinkOutcome::Transient(e.to_string())
                }
            };

            // Also link the www/apex counterpart (non-fatal regardless of outcome)
            let alt_domain = if domain.starts_with("www.") {
                domain.strip_prefix("www.").map(String::from)
            } else {
                Some(format!("www.{}", domain))
            };
            if let Some(alt) = alt_domain {
                match client.link_custom_domain(site_id, &alt).await {
                    Ok(()) => log::info!(target: "dns", "Alt domain {} linked to site {}", alt, site_id),
                    Err(e) => log::warn!(target: "dns", "Failed to link alt domain {}: {} (non-fatal)", alt, e),
                }
            }
            outcome
        } else {
            log::warn!(target: "dns", "Cannot link domain {}: site_id not set (deploy first)", domain);
            LinkOutcome::Ok // No site_id yet — soft skip, not an error
        }
    } else {
        // For plugin-based deploys (GitHub Pages, etc.), call the plugin hook.
        // Hook failure is logged but does NOT immediately fail the Job row.
        // Polling continues via `poll_and_notify` below; the Job terminates via
        // poll success (DNS verified) or poll timeout (Job::failed). No ShowToast
        // is emitted — the Job row is the persistent surface.
        if let Some(error_msg) = call_configure_domain_hook(app, folder_path, &domain, &config).await {
            log::warn!(target: "dns", "configure_domain hook failed for {}: {}", domain, error_msg);
        }
        LinkOutcome::Ok
    };

    // Handle link outcome: 409 conflict = real error (red Job row);
    // transient = soft NeedsAction state. Both are terminal for this call —
    // the domain has no good verdict yet, so the NEXT Deploy-triggered call
    // simply runs this same path again; there is no backoff to manage
    // (see `DomainOrchestratorGuard`'s doc).
    // No toast: the persistent Job row is home.
    match link_outcome {
        LinkOutcome::CrossSiteConflict(msg) => {
            // 409: domain belongs to another site — real user-action required.
            // `recoverable=false` keeps the Job at Blocking (red) severity, in
            // contrast to a transient failure's `recoverable=true`
            // (NeedsAction / amber).
            if let Some(j) = domain_job.take() {
                j.failed(
                    format!("Could not configure {} on the server: {}", domain, msg),
                    false, // NOT recoverable without user action → Blocking (red)
                );
            }
            return Ok(DomainReadyResult::DnsConfigured { domain });
        }
        LinkOutcome::Transient(_err) => {
            // Soft/transient: emit NeedsAction (amber/informational, not red)
            // so the user can see it in Settings without a blocking row.
            if let Some(j) = domain_job.take() {
                j.failed(
                    crate::infra::app_advisory::t("domain_config_incomplete"),
                    true, // recoverable → NeedsAction severity → no blocking toast
                );
            }
            return Ok(DomainReadyResult::DnsConfigured { domain });
        }
        LinkOutcome::Ok => {}
    }

    // Step 6: Poll only if needed
    // If DNS was just configured, always poll (propagation takes time).
    // If DNS already matched, do a quick probe — domain may already be live.
    // This avoids showing a progress bar + success toast on every preview
    // when the domain is already fully configured and reachable.
    let should_poll = if dns_was_configured {
        true
    } else {
        !quick_probe_live(&domain).await
    };

    if should_poll {
        let app_poll = app.clone();
        let domain_poll = domain.clone();
        let folder_poll = folder_path.to_string();
        // Move the Domain Job into the detached poll — it owns the job's
        // remaining lifetime (Verifying -> Done/Failed). `TaskHandle` is `Send`.
        let job_poll = domain_job.take();
        let scope = app
            .try_state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>()
            .map(|s| crate::system::detached_registry::DetachedScope::new(
                s.inner().clone(),
                crate::system::detached_registry::DetachedKind::DomainVerify,
                crate::system::detached_registry::DetachedOwner::Project,
                format!("Verifying domain {}", domain_poll),
            ));
        tauri::async_runtime::spawn(async move {
            let _scope = scope; // move scope into future; Drop deregisters on any exit (incl. panic abort)
            poll_and_notify(&app_poll, &domain_poll, &folder_poll, job_poll).await;
        });
    }

    // If the Job is still held here, polling was skipped because the domain is
    // already live (quick_probe_live) -> terminate as the "Connected" receipt.
    if let Some(mut j) = domain_job.take() {
        j.done_with(Verb::core(Verb::CONNECTED), None, None, vec![]);
    }

    // Return immediately: DNS is configured, polling continues in background
    if dns_was_configured {
        Ok(DomainReadyResult::DnsConfigured { domain })
    } else {
        Ok(DomainReadyResult::Ready { domain })
    }
}

/// Detached polling task: drive the domain job to its terminal state and emit
/// the durable "is live!" ack on success.
///
/// Runs independently after the main orchestrator returns. Progress surfaces on
/// the Domain Job (Preview scope) — `poll_domain_until_live` drives the Job to
/// `Verifying` with a per-attempt fraction.
///
/// Failure toasts are gone; the persistent Job `failed` row is the
/// correct home for poll-timeout / hook-fail signals. The `is live!` success ack
/// is kept as a persistent shelf record (design home: durable positive result).
async fn poll_and_notify(
    app: &tauri::AppHandle,
    domain: &str,
    folder_path: &str,
    mut job: Option<TaskHandle>,
) {
    // The per-attempt `Verifying` fraction is driven on the Domain Job inside
    // `poll_domain_until_live` (borrowing the handle); the terminal transition
    // (Done / Failed) happens here once it returns.
    let is_live = poll_domain_until_live(app, domain, folder_path, job.as_ref()).await;

    if is_live {
        // Re-call platform hook now that site is verified live.
        // Some platforms need a second call after liveness (e.g., to enforce HTTPS).
        // Reload config fresh — domain may have changed during 2-min polling window.
        // A hook failure is logged; no toast (the Job row is home).
        if let Ok(config) = crate::domain::config::get_domain_config(folder_path) {
            let current_domain = config.domain.as_deref().unwrap_or("");
            if current_domain.eq_ignore_ascii_case(domain) {
                if let Some(error_msg) = call_configure_domain_hook(app, folder_path, domain, &config).await {
                    log::warn!(target: "dns", "post-live configure_domain hook failed for {}: {}", domain, error_msg);
                }
            }
        }

        // Terminal "Connected" receipt (Verb::CONNECTED). The is-live ack below is
        // a separate shelf surface — both must fire.
        if let Some(ref mut j) = job {
            j.done_with(Verb::core(Verb::CONNECTED), None, None, vec![]);
        }

        // Verified principle: only show success after HTTP 200.
        // Persistent ack — a durable positive result, not ephemeral.
        crate::system::feedback_router::present_workspace_toast(
            app,
            crate::events::MossEvent::ShowToast(
                crate::system::utils::ToastPayload::ack(format!("{} is live!", domain))
                    .persistent(),
            ),
        );
    } else {
        // Polling timed out — terminal Failed (recoverable; the site may still
        // come up). The Job row is the persistent home; no ShowToast.
        if let Some(ref j) = job {
            j.failed(
                format!("DNS configured for {}. Site may take a few minutes to become available.", domain),
                true,
            );
        }
    }
}

/// Load identity eagerly — calls `ensure_signing_key` to load from the key file.
///
/// Unlike `get_identity_from_app_if_ready()` (which only returns cached keys),
/// this actively loads the signing key. This is necessary because the orchestrator
/// is the first thing that runs on app start, before any authenticated operation
/// has cached the key.
fn load_identity_eager(app: &tauri::AppHandle, folder_path: &str) -> Result<Identity, String> {
    let state: tauri::State<'_, AppState> = app
        .try_state::<AppState>()
        .ok_or("No app state")?;
    state.resolve_identity_for(std::path::Path::new(folder_path))
}

/// Call deploy plugin's `configure_domain` hook (non-fatal).
///
/// Delegates to the existing helper in `commands.rs`. This is what tells
/// the deploy platform about the custom domain.
/// If it fails, we log a warning but don't fail the orchestrator — DNS is
/// already configured, and the platform hook can be retried on next invocation
/// (self-healing principle).
///
/// Returns `Some(error_message)` on failure, `None` on success.
async fn call_configure_domain_hook(
    app: &tauri::AppHandle,
    folder_path: &str,
    domain: &str,
    config: &crate::domain::types::DomainDeploymentConfig,
) -> Option<String> {
    let dns_target = match config.dns_target {
        Some(ref t) => t,
        None => return None,
    };
    let deployment_url = config.last_deployment_url.as_deref().unwrap_or("");
    let deployed_at = config.last_deployment_at.as_deref();

    super::commands::call_configure_domain_hook(
        app, folder_path, domain, deployment_url, deployed_at, dns_target,
    )
    .await
}

/// Quick single-probe check: is the domain already reachable?
///
/// Uses a cache-busted URL to bypass CDN cached responses and disables
/// redirect following so 301/302 count as live.
///
/// Only checks HTTP status code. Platform-specific false-positive detection
/// (e.g., deploy platform returning 200 with an error page) is the plugin's
/// responsibility.
async fn quick_probe_live(domain: &str) -> bool {
    let url = format!("https://{}?_cb={}", domain,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0));

    let client = match crate::system::proxy_reqwest::client_builder()
        .timeout(std::time::Duration::from_secs(5))
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        // Match the browser/system proxy per request (see system::proxy) so the
        // liveness probe reaches a Cloudflare-fronted domain through the user's
        // proxy behind the GFW instead of a reset direct connection.
        .proxy(crate::system::proxy_reqwest::system_proxy())
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };

    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            log::debug!(target: "dns", "Quick probe: {} is already live (HTTP 200)", domain);
            true
        }
        Ok(resp) if resp.status().as_u16() == 301 || resp.status().as_u16() == 302 => {
            log::debug!(target: "dns", "Quick probe: {} is already live (HTTP {})", domain, resp.status());
            true
        }
        Ok(_) | Err(_) => false,
    }
}

/// Poll a domain until it responds with HTTP 200 (or redirect).
///
/// Tries every 5 seconds for up to 2 minutes (24 attempts).
/// Uses `danger_accept_invalid_certs(true)` because the SSL certificate
/// may not be provisioned yet during DNS propagation.
///
/// Only checks HTTP status code. Platform-specific false-positive detection
/// is the plugin's responsibility.
///
/// # Cancellation
///
/// Checks `state.project_path()` each iteration. If the user switches
/// to a different project folder, polling stops immediately.
async fn poll_domain_until_live(
    app: &tauri::AppHandle,
    domain: &str,
    folder_path: &str,
    job: Option<&TaskHandle>,
) -> bool {
    let base_url = format!("https://{}", domain);
    let client = match crate::system::proxy_reqwest::client_builder()
        .timeout(std::time::Duration::from_secs(5))
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        // Match the browser/system proxy per request (see system::proxy) so
        // polling reaches a Cloudflare-fronted domain through the user's proxy
        // behind the GFW instead of a reset direct connection.
        .proxy(crate::system::proxy_reqwest::system_proxy())
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            log::warn!(target: "dns", "Failed to create HTTP client for polling: {}", e);
            return false;
        }
    };

    for attempt in 1..=24 {
        // Cancellation: check if project switched
        // Env resolution follows the same captured-vs-live discipline: this orchestrator keys off the captured folder_path throughout.
        if let Some(state) = app.try_state::<AppState>() {
            if let Some(current_path) = state.project_path() {
                if current_path.to_string_lossy() != folder_path {
                    log::debug!(target: "dns", "Project switched during polling, stopping");
                    return false;
                }
            }
        }

        // Drive the Domain Job's per-attempt `Verifying` fraction (the ACL maps
        // attempt → (attempt - 1) / total). This is the sole progress surface
        // now that the legacy `domain-dns-progress` stream is retired.
        if let Some(j) = job {
            j.set_state(to_job_state(&DomainPhase::Verifying {
                domain: domain.to_string(),
                attempt,
                total: 24,
            }));
        }

        // Cache-bust: CDN may cache error responses and ignore Cache-Control
        // from clients. A unique query string forces a fresh origin fetch.
        let url = format!("{}?_cb={}", base_url,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0));
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                log::info!(target: "dns", "{} is live! (HTTP 200)", domain);
                return true;
            }
            Ok(resp) if resp.status().as_u16() == 301
                || resp.status().as_u16() == 302 =>
            {
                log::info!(target: "dns", "{} is live! (HTTP {})", domain, resp.status());
                return true;
            }
            Ok(resp) => {
                log::debug!(
                    target: "dns",
                    "Poll {}: HTTP {} (attempt {}/24)",
                    domain, resp.status(), attempt
                );
            }
            Err(e) => {
                log::debug!(
                    target: "dns",
                    "Poll {}: error {} (attempt {}/24)",
                    domain, e, attempt
                );
            }
        }

        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }

    log::info!(target: "dns", "Polling timeout for {} after 24 attempts", domain);
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn guard_new_starts_not_running() {
        let guard = DomainOrchestratorGuard::new();
        assert!(!guard.running.load(Ordering::SeqCst));
    }

    // ── Preview gate: a Preview-triggered check is read-only and
    // reports the LOCAL config state via preview_domain_result, never calling
    // the seta API. These lock the mapping; the "no seta / no Job on Preview"
    // guarantee is structural — run_orchestrator returns here BEFORE the seta
    // client is ever constructed (client.get_dns_zone) or a Job is spawned.
    #[test]
    fn preview_result_dns_configured_maps_to_dns_configured() {
        let r = preview_domain_result(true, "example.com".to_string());
        assert!(matches!(r, DomainReadyResult::DnsConfigured { domain } if domain == "example.com"));
    }

    #[test]
    fn preview_result_not_configured_maps_to_needs_deployment() {
        let r = preview_domain_result(false, "example.com".to_string());
        assert!(matches!(r, DomainReadyResult::NeedsDeployment { domain } if domain == "example.com"));
    }

    // ── decide_fast_path — a quick-probe miss against a good verdict is
    // inconclusive, never evidence the domain broke. See its doc.

    #[test]
    fn a_good_verdict_confirmed_live_is_ready_without_touching_anything_else() {
        assert_eq!(
            decide_fast_path(true, true, DomainCheckTrigger::Deploy),
            FastPathOutcome::ReadyConfirmed
        );
        assert_eq!(
            decide_fast_path(true, true, DomainCheckTrigger::Preview),
            FastPathOutcome::ReadyConfirmed
        );
    }

    #[test]
    fn a_good_verdict_and_a_quick_probe_miss_on_deploy_is_inconclusive() {
        // This is the exact regression: a slow edge or a hiccup must not spawn
        // the "connecting domain" job or call link_custom_domain again for a
        // domain that has worked for months.
        assert_eq!(
            decide_fast_path(true, false, DomainCheckTrigger::Deploy),
            FastPathOutcome::ReadyOnGoodVerdict
        );
    }

    #[test]
    fn a_good_verdict_and_a_quick_probe_miss_on_preview_still_self_heals() {
        // Preview never spawns a Job or calls the seta API (the Preview
        // gate) — RunFullOrchestration here means "fall through to
        // that read-only gate," not "run the visible orchestration."
        assert_eq!(
            decide_fast_path(true, false, DomainCheckTrigger::Preview),
            FastPathOutcome::RunFullOrchestration
        );
    }

    #[test]
    fn no_verdict_yet_always_runs_the_full_path_regardless_of_the_probe() {
        // A domain that has never verified (or whose verdict a confirmed
        // contradiction just reset) always gets the full, visible
        // orchestration — the quick-probe result must not matter here at all.
        for quick_probe_live in [true, false] {
            assert_eq!(
                decide_fast_path(false, quick_probe_live, DomainCheckTrigger::Deploy),
                FastPathOutcome::RunFullOrchestration
            );
            assert_eq!(
                decide_fast_path(false, quick_probe_live, DomainCheckTrigger::Preview),
                FastPathOutcome::RunFullOrchestration
            );
        }
    }

    #[test]
    fn domain_check_trigger_preview_and_deploy_differ() {
        assert_ne!(DomainCheckTrigger::Preview, DomainCheckTrigger::Deploy);
    }

    #[test]
    fn guard_acquire_sets_running() {
        let guard = DomainOrchestratorGuard::new();
        let result = guard
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
        assert!(result.is_ok());
        assert!(guard.running.load(Ordering::SeqCst));
    }

    #[test]
    fn guard_double_acquire_fails() {
        let guard = DomainOrchestratorGuard::new();
        let first = guard
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
        assert!(first.is_ok());

        let second = guard
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
        assert!(second.is_err());
    }

    #[test]
    fn acquired_guard_releases_on_drop() {
        let flag = AtomicBool::new(true);
        {
            let _guard = AcquiredGuard(&flag);
            assert!(flag.load(Ordering::SeqCst));
        }
        // After drop, flag should be false
        assert!(!flag.load(Ordering::SeqCst));
    }

    #[test]
    fn acquired_guard_releases_on_panic() {
        let flag = AtomicBool::new(true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = AcquiredGuard(&flag);
            panic!("simulated panic");
        }));
        assert!(result.is_err());
        // RAII cleanup should have run even after panic
        assert!(!flag.load(Ordering::SeqCst));
    }

    /// Verify that if a future is wrapped in `tokio::time::timeout` and the
    /// timeout fires, the RAII guard still drops and releases the AtomicBool.
    /// This is the fundamental property that makes the timeout safety net work.
    #[tokio::test]
    async fn guard_releases_after_timeout() {
        let flag = AtomicBool::new(true);

        let result = {
            let _guard = AcquiredGuard(&flag);
            assert!(flag.load(Ordering::SeqCst));

            // Simulate a stuck operation that takes longer than the timeout
            tokio::time::timeout(
                std::time::Duration::from_millis(10),
                tokio::time::sleep(std::time::Duration::from_secs(60)),
            )
            .await
        };

        // Timeout should have fired
        assert!(result.is_err());
        // Guard should have been released by RAII drop
        assert!(!flag.load(Ordering::SeqCst));
    }

}
