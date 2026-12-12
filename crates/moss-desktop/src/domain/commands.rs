//! Domain Tauri Commands
//!
//! Provides commands for domain operations exposed to the frontend.
//! Uses the backend for payment and domain registration.
//!
//! # Architecture Note
//!
//! These commands access project context via `State<'_, AppState>` rather
//! than receiving `projectPath` as a parameter. This prevents a class of bugs
//! where frontend passes incorrect or missing paths.
//!
//! The project path is set once in `build_folder()` when the user
//! initiates a publish operation.

use super::config::{get_domain_config, save_domain_config};
use super::seta::client::{MossSetaClient, SetaError, get_seta_url};
use super::types::*;
use crate::identity::Identity;
use serde::{Deserialize, Serialize};
use crate::plugins::{DnsTarget, types::DnsRecord};
use crate::state::AppState;
use tauri::State;

/// Normalize user input for domain search.
///
/// Preserves dots so the user's intended TLD (e.g. "example.io") survives
/// the trip to the backend, which does the final TLD extraction. Prior to
/// this change the sanitizer stripped dots too and destroyed the user's
/// TLD signal.
pub(crate) fn sanitize_base_name(input: &str) -> String {
    input
        .trim()
        .to_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '.', "")
}

/// Map a seta failure to the ONE sentence a domain command shows the user.
///
/// The four domain lookups (`search`, `suggest`, `suggest_fast`,
/// `suggest_extended`) all shared the same two-arm taxonomy — 400 passes the
/// server's authored message through, everything else gets a friendly generic —
/// and that generic told the user to try again. That is right for a 5xx or a
/// dropped connection and WRONG for an edge challenge, which no amount of
/// retrying can clear. `SetaError::Challenge`
/// carries that distinction, so route it to its own arm here — once, for
/// all four commands, instead of four chances to get it wrong.
///
/// `generic` is the caller's fallback copy, since "couldn't check that domain"
/// and "couldn't reach the domain service" differ per command.
fn domain_error_copy(e: &SetaError, generic: &str) -> String {
    match e {
        // 400 = user-input validation. The message is already extracted from
        // the server's `{"error":"..."}` JSON and IS the user-facing string.
        SetaError::Api { status: 400, message } => message.clone(),
        // An edge interstitial blocked us before seta ever saw the request.
        // Display is the authored permanent-block copy — never the generic
        // retry advice, which would send the user back into a futile loop.
        SetaError::Challenge { .. } => e.to_string(),
        // Network failures, 5xx, parse errors: unknown to the user and not
        // actionable — show a single friendly message.
        _ => generic.to_string(),
    }
}

/// Tauri command: unified domain lifecycle orchestrator.
///
/// This is the single entry point for all domain readiness operations from the
/// frontend. Replaces both `ensure_domain_ready_cmd` and `configure_domain_for_deployment`.
///
/// Idempotent, self-healing. Configures DNS + platform, then spawns background polling.
/// Returns immediately after configuration; polling emits `show-toast` event when
/// the site responds with HTTP 200.
///
/// See [`crate::domain::orchestrator`] module docs for guiding principles.
#[tauri::command]
#[specta::specta]
pub async fn ensure_domain_fully_ready_cmd(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<DomainReadyResult, String> {
    let folder_path = state.require_project_path()?;
    // This command backs settings-save / manual "Connect domain" / the email-
    // verification callback — all Deploy-class intents that want the full DNS
    // orchestration. Trigger is hardcoded here (NOT a command param) so it never
    // crosses the specta boundary — the command signature stays state+app and
    // bindings.ts is unchanged.
    super::orchestrator::ensure_domain_fully_ready(
        &app,
        &folder_path.to_string_lossy(),
        super::orchestrator::DomainCheckTrigger::Deploy,
    )
    .await
}

/// Search for available domains
///
/// Queries domain availability and pricing via the backend.
/// This is a public endpoint that does NOT require authentication or identity.
///
/// The `phase` parameter controls which TLDs to search:
/// - "popular" (default): Search 14 popular TLDs (com, net, org, io, etc.)
/// - "extended": Search 14 extended TLDs (online, site, store, etc.)
/// - "all": Search all 28 TLDs
#[tauri::command]
#[specta::specta]
pub async fn search_domains(
    query: String,
    phase: Option<SearchPhase>,
    state: State<'_, AppState>,
) -> Result<DomainSearchResponse, String> {
    // Lenient defense-in-depth strip. The real normalization lives in the
    // frontend (src/panel/domain-validation.ts mirrors the backend regex)
    // and the backend. This layer silently
    // drops anything the client-side validator would have caught — a
    // lifeline for callers that bypass DomainComboInput. Not a source of
    // truth; don't extend it with new sanitization rules.
    let base_name = sanitize_base_name(&query);

    let search_phase = phase.unwrap_or_default();

    if base_name.is_empty() {
        return Ok(DomainSearchResponse {
            results: vec![],
            phase: search_phase,
            has_more: false,
            available_count: 0,
        });
    }

    // Use unauthenticated client - search is a public endpoint
    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);

    match client.search_domains(&base_name, &search_phase).await {
        Ok(response) => {
            // Convert backend results to our types
            let domain_results: Vec<DomainSearchResult> = response
                .results
                .into_iter()
                .map(|r| DomainSearchResult {
                    domain: r.domain,
                    available: r.available,
                    price: r.price,
                    currency: r.currency,
                    premium: false, // the backend doesn't track premium yet
                })
                .collect();

            let available_count = domain_results.iter().filter(|r| r.available).count() as u32;

            Ok(DomainSearchResponse {
                results: domain_results,
                phase: search_phase,
                has_more: response.has_more,
                available_count,
            })
        }
        // One taxonomy for all four domain lookups — see `domain_error_copy`.
        Err(e) => {
            log::error!(target: "seta", "search_domains failed: {}", e);
            Err(domain_error_copy(&e, "Couldn't check that domain. Try again in a moment."))
        }
    }
}

/// Search for domain suggestions using NAME_SUGGEST API
///
/// Returns both exact-match availability (lookup) and AI-generated
/// alternatives (suggestions) in a single API call.
/// This is a public endpoint that does NOT require authentication or identity.
#[tauri::command]
#[specta::specta]
pub async fn suggest_domains(
    query: String,
    state: State<'_, AppState>,
) -> Result<DomainSuggestResponse, String> {
    // Lenient defense-in-depth strip. The real normalization lives in the
    // frontend (src/panel/domain-validation.ts mirrors the backend regex)
    // and the backend. This layer silently
    // drops anything the client-side validator would have caught — a
    // lifeline for callers that bypass DomainComboInput. Not a source of
    // truth; don't extend it with new sanitization rules.
    let base_name = sanitize_base_name(&query);

    if base_name.is_empty() {
        return Ok(DomainSuggestResponse {
            lookup: vec![],
            suggestions: vec![],
            available_count: 0,
            exact_match: None,
        });
    }

    // Use unauthenticated client - suggest is a public endpoint
    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);

    match client.suggest_domains(&base_name).await {
        Ok(response) => Ok(response),
        // One taxonomy for all four domain lookups — see `domain_error_copy`.
        Err(e) => {
            log::error!(target: "seta", "suggest_domains failed: {}", e);
            Err(domain_error_copy(&e, "Couldn't reach the domain service. Check your connection and try again."))
        }
    }
}

/// Fast domain suggestions - popular TLDs only (~1s response)
///
/// Returns suggestions for popular TLDs (com, net, org, io, dev, app, ai).
/// Results are cached for 5 minutes on the server side.
/// This is a public endpoint that does NOT require authentication or identity.
#[tauri::command]
#[specta::specta]
pub async fn suggest_domains_fast(
    query: String,
    state: State<'_, AppState>,
) -> Result<DomainSuggestResponse, String> {
    // Lenient defense-in-depth strip. The real normalization lives in the
    // frontend (src/panel/domain-validation.ts mirrors the backend regex)
    // and the backend. This layer silently
    // drops anything the client-side validator would have caught — a
    // lifeline for callers that bypass DomainComboInput. Not a source of
    // truth; don't extend it with new sanitization rules.
    let base_name = sanitize_base_name(&query);

    if base_name.is_empty() {
        return Ok(DomainSuggestResponse {
            lookup: vec![],
            suggestions: vec![],
            available_count: 0,
            exact_match: None,
        });
    }

    // Use unauthenticated client - suggest/fast is a public endpoint
    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);

    match client.suggest_domains_fast(&base_name).await {
        Ok(response) => Ok(response),
        // One taxonomy for all four domain lookups — see `domain_error_copy`.
        Err(e) => {
            log::error!(target: "seta", "suggest_domains_fast failed: {}", e);
            Err(domain_error_copy(&e, "Couldn't reach the domain service. Check your connection and try again."))
        }
    }
}

/// Extended domain suggestions - less common TLDs (~3s response)
///
/// Returns suggestions for extended TLDs (co, me, xyz, tech, etc.).
/// Results are cached for 5 minutes on the server side.
/// This is a public endpoint that does NOT require authentication or identity.
#[tauri::command]
#[specta::specta]
pub async fn suggest_domains_extended(
    query: String,
    state: State<'_, AppState>,
) -> Result<DomainSuggestResponse, String> {
    // Lenient defense-in-depth strip. The real normalization lives in the
    // frontend (src/panel/domain-validation.ts mirrors the backend regex)
    // and the backend. This layer silently
    // drops anything the client-side validator would have caught — a
    // lifeline for callers that bypass DomainComboInput. Not a source of
    // truth; don't extend it with new sanitization rules.
    let base_name = sanitize_base_name(&query);

    if base_name.is_empty() {
        return Ok(DomainSuggestResponse {
            lookup: vec![],
            suggestions: vec![],
            available_count: 0,
            exact_match: None,
        });
    }

    // Use unauthenticated client - suggest/extended is a public endpoint
    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);

    match client.suggest_domains_extended(&base_name).await {
        Ok(response) => Ok(response),
        // One taxonomy for all four domain lookups — see `domain_error_copy`.
        Err(e) => {
            log::error!(target: "seta", "suggest_domains_extended failed: {}", e);
            Err(domain_error_copy(&e, "Couldn't reach the domain service. Check your connection and try again."))
        }
    }
}

/// Get user's owned domains
///
/// Returns all domains owned by the user, tied to their email address.
/// Fetches from the backend, which maintains the authoritative list.
#[tauri::command]
#[specta::specta]
pub async fn get_user_domains(state: State<'_, AppState>) -> Result<Vec<OwnedDomain>, String> {
    // Get identity from AppState
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);

    match client.get_domains().await {
        Ok(response) => {
            // Convert backend response to our OwnedDomain type
            let domains: Vec<OwnedDomain> = response
                .domains
                .into_iter()
                .map(|d| {
                    // Convert timestamps to ISO 8601 strings
                    let purchased_at = chrono::DateTime::from_timestamp(d.registered_at, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default();
                    let expires_at = chrono::DateTime::from_timestamp(d.expires_at, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default();

                    OwnedDomain {
                        domain: d.domain,
                        purchased_at,
                        expires_at,
                        dns_configured: d.dns_configured,
                        auto_renew: d.auto_renew,
                        status: d.status,
                    }
                })
                .collect();

            Ok(domains)
        }
        Err(e) => {
            log::error!(target: "domain", "❌ Failed to get user domains: {}", e);
            Err(format!("Failed to load domains: {}", e))
        }
    }
}

/// Check domain availability using authoritative LOOKUP
///
/// This performs a real-time availability check using OpenSRS LOOKUP API,
/// which is more reliable than the cached NAME_SUGGEST results.
/// Use this BEFORE showing the payment form to ensure the domain is
/// actually available for registration.
///
/// Returns `DomainAvailabilityResult` with `available` boolean and optional error.
#[tauri::command]
#[specta::specta]
pub async fn check_domain_availability(
    domain: String,
    state: State<'_, AppState>,
) -> Result<DomainAvailabilityResult, String> {
    log::debug!(target: "domain", "check_domain_availability: domain={}", domain);

    let env = state.active_environment();
    let client = MossSetaClient::new_for_environment(&env);

    match client.check_domain_availability(&domain).await {
        Ok(result) => {
            log::debug!(
                target: "domain",
                "Availability check result: domain={} available={}",
                domain, result.available
            );
            Ok(result)
        }
        Err(e) => {
            log::error!(target: "domain", "❌ Availability check failed: {}", e);
            Err(format!("Availability check failed: {}", e))
        }
    }
}

/// Initiate domain purchase
///
/// Creates a payment intent via the backend and returns details for frontend payment processing.
#[tauri::command]
#[specta::specta]
pub async fn initiate_domain_purchase(
    state: State<'_, AppState>,
    request: DomainPurchaseRequest,
) -> Result<PaymentIntent, String> {
    log::debug!(
        target: "domain",
        "initiate_domain_purchase: domain={}, years={}, has_contact={}",
        request.domain,
        request.years,
        request.contact.is_some()
    );

    // Only card payments are supported by the backend for now
    if !matches!(request.payment_method, PaymentMethod::Card) {
        return Err("Only card payments are supported at this time".to_string());
    }

    // Get identity from AppState
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);

    log::debug!(target: "domain", "Creating payment intent via the moss server...");

    // Create payment intent via the backend
    let result = client
        .create_payment_intent(&request.domain, request.years as i32)
        .await
        .map_err(|e| {
            log::error!(target: "domain", "❌ Failed to create payment intent: {}", e);
            format!("Failed to create payment intent: {}", e)
        })?;

    log::info!(
        target: "domain",
        "✅ Payment intent created: id={}",
        result.payment_intent_id
    );

    Ok(PaymentIntent {
        id: result.payment_intent_id,
        domain: result.domain,
        amount: result.price_usd as f64 / 100.0, // Convert cents to dollars
        currency: result.currency,
        stripe_client_secret: Some(result.client_secret),
        crypto_addresses: None,
        registrar_cost_cents: result.registrar_cost_cents,
        card_processing_cents: result.card_processing_cents,
        country_hint: result.country_hint,
    })
}

/// Buy the domain and write what the purchase settled into the folder's config.
///
/// The folder's site id, when it has one, rides along so the server attaches
/// the name in the same step. An answer with `attached: true` is recorded the
/// way the orchestrator records its own link; an answer without it (an older
/// server, a failed attach, a folder with no site yet) records only the
/// domain, and the orchestrator's link call follows as it always has.
pub(crate) async fn register_and_record(
    client: &MossSetaClient,
    folder: Option<&str>,
    domain: &str,
    payment_id: &str,
    registrant: &RegistrantContact,
) -> Result<crate::domain::seta::domains::DomainRegistrationResponse, String> {
    let site_id = folder
        .and_then(|f| super::config::get_domain_config(f).ok())
        .and_then(|c| c.site_id);
    let mut registered = client.register_domain(domain, payment_id, registrant, site_id.as_deref()).await;
    // A 403 with a site id means the folder's site belongs to another account;
    // the server refused before touching the payment, so the same purchase
    // goes again without it and the link call follows as for any parked name.
    if site_id.is_some() && matches!(registered, Err(SetaError::Api { status: 403, .. })) {
        log::warn!(target: "domain", "The server refused the folder's site for {}; buying without it", domain);
        registered = client.register_domain(domain, payment_id, registrant, None).await;
    }
    let result = registered.map_err(|e| format!("Domain registration failed: {}", e))?;
    if result.registered {
        if let Some(folder) = folder {
            // Order matters: a changed domain clears the observation, so the attach is recorded after it.
            super::config::set_domain_in_config(folder, &result.domain)?;
            if result.attached {
                if let Err(e) = super::config::record_attached(folder) {
                    log::warn!(target: "domain", "Failed to save domain observation: {}", e);
                }
            } else if let Some(why) = &result.attach_error {
                log::info!(target: "domain", "The server did not attach {}: {}", result.domain, why);
            }
        }
    }
    Ok(result)
}

/// Complete domain purchase after payment confirmation
///
/// Called after successful payment to register domain via the backend.
#[tauri::command]
#[specta::specta]
pub async fn complete_domain_purchase(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    payment_id: String,
    domain: String,
    registrant: RegistrantContact,
) -> Result<DomainPurchaseResult, String> {
    log::debug!(
        target: "domain",
        "complete_domain_purchase: domain={}, payment_id={}, registrant_name={}",
        domain, payment_id, registrant.name
    );

    // Get identity from AppState
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);

    log::debug!(target: "domain", "Registering domain via the moss server...");

    // Register domain via the backend (handles payment verification internally)
    let folder = state.project_path().map(|p| p.to_string_lossy().to_string());
    let result = register_and_record(&client, folder.as_deref(), &domain, &payment_id, &registrant)
        .await
        .map_err(|e| {
            log::error!(target: "domain", "❌ {}", e);
            e
        })?;

    if !result.registered {
        log::error!(target: "domain", "❌ Registration returned registered=false");
        return Ok(DomainPurchaseResult::Error {
            error: "Domain registration failed. Payment may need verification.".to_string(),
            error_type: DomainErrorType::RegistrationFailed,
            refunded: false,
            canceled: false,
        });
    }

    log::info!(target: "domain", "✅ Domain registered successfully: {}", result.domain);

    if let Some(folder) = folder {
        // Auto-trigger DNS orchestrator (idempotent, self-healing). Deploy
        // trigger: the user just registered/connected a domain — a Deploy-class
        // intent that wants the full orchestration.
        let app_bg = app.clone();
        let folder_orch = folder.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = crate::domain::orchestrator::ensure_domain_fully_ready(&app_bg, &folder_orch, crate::domain::orchestrator::DomainCheckTrigger::Deploy).await {
                log::warn!(target: "dns", "Domain check after purchase failed: {}", e);
            }
        });

        // Spawn the deployment-setup runtime so the panel can track progress.
        // Runs alongside orchestrator: orchestrator does the DNS+symlink work,
        // setup runtime probes from the user's machine for visibility.
        {
            use tauri::Manager;
            let setup_state = app.state::<crate::domain::setup_commands::DeploymentSetupState>();
            let setup_seta = MossSetaClient::for_environment(&identity, &env);
            let setup_path = std::path::PathBuf::from(&folder);
            let domain_for_setup = result.domain.clone();
            if let Err(e) = crate::domain::setup_commands::spawn_setup_for_purchased_domain(
                &app, &setup_state, setup_seta, setup_path, domain_for_setup,
            ).await {
                log::warn!(target: "setup", "Failed to spawn setup runtime: {}", e);
            }
        }
    }

    // Convert timestamp to RFC3339 string
    let expires_at = chrono::DateTime::from_timestamp(result.expires_at, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default();

    Ok(DomainPurchaseResult::Success {
        domain: result.domain,
        expires_at,
        verification_email_sent: true,
    })
}

/// Verify cryptocurrency payment status
///
/// Checks blockchain for payment confirmation.
#[tauri::command]
#[specta::specta]
pub async fn verify_crypto_payment(
    _payment_id: String,
    _tx_hash: String,
) -> Result<bool, String> {
    // TODO: Implement blockchain verification
    // For now, always return false (payment not confirmed)
    Ok(false)
}

/// Configure DNS for a domain
///
/// Sets up DNS records to point domain to the deployment target.
/// DNS configuration will be handled by the backend in production.
#[tauri::command]
#[specta::specta]
pub async fn configure_domain_dns(
    state: State<'_, AppState>,
    domain: String,
    records: Vec<DnsRecord>,
) -> Result<(), String> {
    // Configure DNS via the backend
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);

    client.configure_dns(&domain, &records).await.map_err(|e| {
        log::error!(target: "dns", "❌ DNS configuration failed: {}", e);
        format!("DNS configuration failed: {}", e)
    })?;

    // Record the authored domain and the fresh DNS verdict. Order matters:
    // `set_domain_in_config` clears the observation on a domain change, so
    // the verdict below always describes the domain just configured.
    if let Some(project_path) = state.project_path() {
        let project_path_str = project_path.to_string_lossy();
        super::config::set_domain_in_config(&project_path_str, &domain)?;
        super::config::record_dns_verified(&project_path_str)?;
    }

    Ok(())
}

/// Get stored payment method
///
/// Returns the user's saved payment method if any.
#[tauri::command]
#[specta::specta]
pub async fn get_stored_payment_method(
    state: State<'_, AppState>,
) -> Result<Option<StoredPaymentMethod>, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    match client.list_payment_methods().await {
        Ok(mut methods) => {
            if methods.is_empty() {
                return Ok(None);
            }
            let m = methods.remove(0);
            Ok(Some(StoredPaymentMethod {
                id: m.id,
                brand: m.brand,
                last4: m.last4,
                exp_month: m.exp_month as u8,
                exp_year: m.exp_year as u16,
            }))
        }
        Err(e) => {
            // Treat seta failures as "no saved method" rather than surfacing an
            // error: the widget falls back to the new-card path, which is the
            // correct UX when the saved card is unavailable for any reason.
            log::warn!(target: "domain", "list_payment_methods failed: {}", e);
            Ok(None)
        }
    }
}

/// Charge the user's saved card for a domain purchase.
///
/// Thin HTTP forwarder over `POST /api/payment/domains/charge-saved`.
/// Callers: first-publish modal / domain purchase flow when a saved card
/// is available.
#[tauri::command]
#[specta::specta]
pub async fn charge_saved_for_domain(
    state: State<'_, AppState>,
    payment_method_id: String,
    domain: String,
    years: i32,
) -> Result<ChargeSavedResult, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    client
        .charge_saved_for_domain(&payment_method_id, &domain, years)
        .await
        .map_err(|e| e.to_string())
}

/// Fetch the billing address on file for a saved payment method.
///
/// Used by the widget after `handleNextAction` resolves 3DS on the saved-card
/// path: Stripe.js (browser) has no `retrievePaymentMethod`, so we proxy
/// through the backend which retrieves it server-side and enforces that the PM
/// belongs to the authed user.
#[tauri::command]
#[specta::specta]
pub async fn get_payment_method_billing(
    state: State<'_, AppState>,
    payment_method_id: String,
) -> Result<BillingAddress, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    client
        .get_payment_method_billing(&payment_method_id)
        .await
        .map_err(|e| e.to_string())
}

/// Get domain deployment status
///
/// Returns the current domain configuration for a project, including
/// whether DNS has been configured.
#[tauri::command]
#[specta::specta]
pub async fn get_domain_status(state: State<'_, AppState>) -> Result<DomainDeploymentConfig, String> {
    let project_path = state.require_project_path()?;
    get_domain_config(&project_path.to_string_lossy())
}

/// Get live DNS zone records for a domain
///
/// Fetches current DNS records from the registrar via the backend.
/// Requires domain ownership (authenticated via identity).
#[tauri::command]
#[specta::specta]
pub async fn get_dns_zone(
    state: State<'_, AppState>,
    domain: String,
) -> Result<super::seta::dns::DnsZoneResponse, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);

    client.get_dns_zone(&domain).await.map_err(|e| {
        log::error!(target: "dns", "❌ Failed to fetch DNS zone for {}: {}", domain, e);
        format!("Failed to fetch DNS zone: {}", e)
    })
}

/// Get Stripe publishable key for frontend.
///
/// For **production** folders the key is resolved at startup from the
/// build-time `STRIPE_PUBLISHABLE_KEY` env var — no network round-trip on
/// the common path.
///
/// For **non-production** folders (staging / local) the key is fetched from
/// the pointed-at backend (`GET /api/config/stripe-publishable-key`).  This
/// ensures the frontend always uses the key that matches the backend's Stripe
/// account.  **We never fall back to the build-time pk_live key** when the
/// backend is staging/local — a live key against a test backend would charge
/// real cards.
#[tauri::command]
#[specta::specta]
pub async fn get_stripe_publishable_key(folder_path: String) -> Result<String, String> {
    let env = crate::domain::config::resolve_environment(&folder_path);
    if env.is_production() {
        return resolve_stripe_publishable_key()
            .ok_or_else(|| "STRIPE_PUBLISHABLE_KEY not configured".to_string());
    }
    // Non-production: fetch the matching key from the pointed-at backend.
    // Do NOT fall back to the build-time pk_live — wrong-mode key against a
    // test backend would charge a real card.
    let client = MossSetaClient::new_for_environment(&env);
    client
        .fetch_stripe_publishable_key()
        .await
        .map_err(|e| format!("Could not fetch the {} Stripe key: {}", env.name(), e))
}

/// Check if payment is available.
///
/// For production: returns true only when the build-time `STRIPE_PUBLISHABLE_KEY`
/// is present and valid (no network).
///
/// For non-production: always returns true — the non-production backend is
/// expected to serve a test key; the actual fetch (and any error) surfaces in
/// `get_stripe_publishable_key`.
#[tauri::command]
#[specta::specta]
pub async fn is_stripe_configured(folder_path: String) -> bool {
    let env = crate::domain::config::resolve_environment(&folder_path);
    if env.is_production() {
        resolve_stripe_publishable_key().is_some()
    } else {
        true
    }
}

/// Resolve a valid Stripe publishable key, trying runtime env var first,
/// then compile-time env var. Returns `None` for missing, empty, or
/// non-publishable values. A valid key starts with `pk_test_` or `pk_live_` —
/// this catches empty env vars and keys accidentally swapped with the
/// secret (`sk_...`) counterpart.
fn resolve_stripe_publishable_key() -> Option<String> {
    if let Ok(key) = std::env::var("STRIPE_PUBLISHABLE_KEY") {
        if is_valid_publishable_key(&key) {
            return Some(key);
        }
    }
    if let Some(key) = option_env!("STRIPE_PUBLISHABLE_KEY") {
        if is_valid_publishable_key(key) {
            return Some(key.to_string());
        }
    }
    None
}

fn is_valid_publishable_key(key: &str) -> bool {
    key.starts_with("pk_test_") || key.starts_with("pk_live_")
}

/// Get the backend URL for the frontend to make direct API calls.
///
/// Returns the configured seta URL, following the same resolution order
/// as the Rust backend: runtime env var → compile-time env var → default.
#[tauri::command]
#[specta::specta]
pub async fn get_moss_seta_url() -> String {
    get_seta_url()
}

/// Pure mapping from `DomainDeploymentConfig` to `DeploymentStatus`.
///
/// `url` is the ORIGINAL serving URL moss wrote at deploy time (the mosspub
/// subdomain, `https://<site>.mosspub.com`). The caption uses this to render
/// "Also redirects from ${subdomain}" under a custom-domain pill. Do NOT
/// override it with the custom domain — that produced a self-referential
/// caption ("Redirects from blakesnotebook.example" when the pill already showed
/// "blakesnotebook.example"). The custom domain is the canonical one the user
/// configured; it lives in `DomainDeploymentConfig.domain` and is read
/// separately by the caller.
///
/// Pure function (no I/O) so `get_deployment_status` can stay a thin Tauri
/// adapter and the pass-through invariant can be unit-tested directly.
pub(crate) fn build_deployment_status(config: DomainDeploymentConfig) -> DeploymentStatus {
    let url = config.last_deployment_url;
    let has_deployment = url.is_some();
    DeploymentStatus {
        has_deployment,
        url,
        deployed_at: config.last_deployment_at,
        dns_target: config.dns_target,
        metadata: config.metadata,
        addresses: config.addresses,
    }
}

/// Get deployment status from local config
///
/// Returns deployment information including whether a deployment exists,
/// the deployment URL, timestamp, and DNS target information.
#[tauri::command]
#[specta::specta]
pub async fn get_deployment_status(
    _state: State<'_, AppState>,
    folder_path: String,
) -> Result<DeploymentStatus, String> {
    log::debug!(target: "domain", "get_deployment_status: folder_path={}", folder_path);

    let config = super::config::get_domain_config(&folder_path)?;
    Ok(build_deployment_status(config))
}

/// Save domain selection without deploying
///
/// Updates the local config with the selected domain.
/// This allows users to reserve a domain choice without triggering deployment.
#[tauri::command]
#[specta::specta]
pub async fn save_domain_selection(
    _state: State<'_, AppState>,
    folder_path: String,
    domain: String,
) -> Result<(), String> {
    log::debug!(target: "domain", "save_domain_selection: folder_path={}, domain={}", folder_path, domain);

    super::config::set_domain_in_config(&folder_path, &domain)?;
    log::info!(target: "domain", "✅ Domain {} saved to config", domain);

    Ok(())
}

/// The on/off state of each row the Site page draws: comments and every
/// [`SITE_BOOL_TOGGLES`] key; a key absent from `[site]` reads as its default.
#[tauri::command]
#[specta::specta]
pub async fn get_features_toggle(
    folder_path: String,
) -> Result<std::collections::HashMap<String, bool>, String> {
    let cfg = super::config::get_services_config(&folder_path)?;
    let site = super::config::read_project_config(&folder_path).ok();
    let mut out: std::collections::HashMap<String, bool> = SITE_BOOL_TOGGLES
        .iter()
        .map(|&(key, default)| (key.to_string(), site.as_ref().and_then(|c| c.site_bool(key)).unwrap_or(default)))
        .collect();
    out.insert("comments".to_string(), cfg.comments_on().is_some());
    Ok(out)
}

/// The toggles stored as `[site].<key>` bools, each with the default the build
/// gives an absent key; the one other toggle is comments.
const SITE_BOOL_TOGGLES: &[(&str, bool)] = &[
    ("rss_footer", false),
    ("floating_nav", false),
    ("search", false),
    ("selection_tools", false),
    ("colophon", true),
];

/// The values `[site].header` accepts; the first is what an absent or unknown
/// value builds as.
const HEADER_MODES: &[&str] = &["brand", "nav", "none"];

/// `[site].header` as the build reads it.
#[tauri::command]
#[specta::specta]
pub async fn get_site_header(folder_path: String) -> Result<String, String> {
    let site = super::config::read_project_config(&folder_path).ok();
    let value = site.as_ref().and_then(|c| c.site_str("header")).filter(|v| HEADER_MODES.contains(v));
    Ok(value.unwrap_or(HEADER_MODES[0]).to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn save_site_header(folder_path: String, value: String) -> Result<(), String> {
    if !HEADER_MODES.contains(&value.as_str()) {
        return Err(format!("Unknown header mode: {value}"));
    }
    super::config::save_site_str(&folder_path, "header", &value)
}

/// Save an on/off toggle: a [`SITE_BOOL_TOGGLES`] key under `[site]`, or
/// `comments` as `[services.comments].enabled`. Nothing else is a switch:
/// analytics follows hosting.
#[tauri::command]
#[specta::specta]
pub async fn save_features_toggle(
    folder_path: String,
    key: String,
    value: bool,
) -> Result<(), String> {
    if SITE_BOOL_TOGGLES.iter().any(|&(k, _)| k == key) {
        return super::config::save_site_bool(&folder_path, &key, value);
    }
    if key != "comments" {
        return Err(format!("Unknown toggle key: {}", key));
    }
    super::config::save_comments_enabled(&folder_path, value)
}

/// What the Search & AI tab shows: the uses as the build reads them.
fn ai_settings_view(folder_path: &str) -> crate::build::feeds::robots::AiSettingsView {
    crate::build::feeds::robots::AiSettings::for_folder(&moss_build::moss_paths::MossPaths::new(std::path::Path::new(folder_path))).view()
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_settings(folder_path: String) -> Result<crate::build::feeds::robots::AiSettingsView, String> {
    Ok(ai_settings_view(&folder_path))
}

/// Write all three switches, so the config states the whole choice, and
/// return what the build will now publish.
#[tauri::command]
#[specta::specta]
pub async fn save_ai_settings(
    folder_path: String,
    search: bool,
    answers: bool,
    training: bool,
) -> Result<crate::build::feeds::robots::AiSettingsView, String> {
    for (key, value) in [("search_engines", search), ("ai_answers", answers), ("ai_training", training)] {
        super::config::save_site_bool(&folder_path, key, value)?;
    }
    Ok(ai_settings_view(&folder_path))
}

/// Call the deploy plugin's configure_domain hook (non-fatal helper)
///
/// This is best-effort: DNS is already configured via the backend.
/// If the plugin hook fails, we log a warning but don't fail the operation.
///
/// Returns `Some(error_message)` on failure, `None` on success.
pub(crate) async fn call_configure_domain_hook(
    app: &tauri::AppHandle,
    folder_path: &str,
    domain: &str,
    deployment_url: &str,
    deployed_at: Option<&str>,
    dns_target: &DnsTarget,
) -> Option<String> {
    use crate::plugins::{ConfigureDomainContext, DeploymentInfo};

    // Get the PluginManager from global state
    let Some(manager) = crate::plugins::tauri_app_host::managers(app).get_existing(folder_path) else {
        log::debug!(target: "domain", "Skipping configure_domain hook: no plugin manager for this project");
        return None;
    };

    // Build DeploymentInfo from what we have in config
    let stored = super::config::get_domain_config(folder_path).ok();
    let deployment_info = DeploymentInfo {
        method: stored.as_ref().and_then(|c| c.deploy_method.clone()).unwrap_or_default(),
        url: deployment_url.to_string(),
        deployed_at: deployed_at.unwrap_or("").to_string(),
        metadata: std::collections::HashMap::new(),
        dns_target: Some(dns_target.clone()),
        addresses: stored.map(|c| c.addresses).unwrap_or_default(),
    };

    let context = ConfigureDomainContext {
        domain: domain.to_string(),
        deployment: deployment_info,
        // Filled by `execute_configure_domain` from the plugin it resolves.
        config: std::collections::HashMap::new(),
    };

    // Execute the hook (non-fatal)
    match manager.execute_configure_domain(&context).await {
        Ok(Some(result)) => {
            if result.success {
                log::info!(
                    target: "domain",
                    "Deploy plugin configure_domain: {}",
                    result.message.as_deref().unwrap_or("OK")
                );
                None
            } else {
                let msg = result.message.unwrap_or_else(|| "Unknown error".to_string());
                log::warn!(
                    target: "domain",
                    "Deploy plugin configure_domain failed: {}",
                    msg
                );
                Some(msg)
            }
        }
        Ok(None) => {
            log::debug!(target: "domain", "Deploy plugin does not implement configure_domain hook");
            None
        }
        Err(e) => {
            let msg = format!("{}", e);
            log::warn!(target: "domain", "Deploy plugin configure_domain error: {}", msg);
            Some(msg)
        }
    }
}

/// Environment info returned to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HostingEnvironmentInfo {
    /// Subdomain suffix for moss-hosted sites (e.g., ".mosspub.com")
    pub site_suffix: String,
    /// The hosting service's name, as a person reads it: `seta` (`localhost` on a local server)
    pub host: String,
    /// Whether this is the production environment
    pub is_production: bool,
    /// Environment name: "production", "staging", or "local"
    pub environment: String,
    /// Resolved site name (from frontmatter title > H1 > folder name).
    /// Used as the default subdomain suggestion in the first-publish modal.
    pub site_name: Option<String>,
    /// The site ID `moss deploy` would mint here — the last-resort subdomain default.
    /// EMITTED, not re-derived: a site ID
    /// is irreversible external state at seta, so the GUI and the CLI must not reach
    /// it by two algorithms. See `default_site_id_tests`.
    pub default_site_id: String,
}

/// Get all domains that can be assigned to the current site.
///
/// Calls GET /api/domains/owned on the backend and returns both moss-purchased
/// and externally-linked domains with their current site assignment (if any).
/// A domain is "assignable" whether or not it is currently attached to
/// another site under the same account; the caller differentiates via the
/// `assigned_to` field.
#[tauri::command]
#[specta::specta]
pub async fn get_assignable_domains(
    state: State<'_, AppState>,
) -> Result<Vec<super::seta::domains::AssignableDomain>, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    client.get_assignable_domains().await
        .map(|r| r.domains)
        .map_err(|e| {
            log::error!(target: "domain", "❌ Failed to fetch assignable domains: {}", e);
            e.to_string()
        })
}

/// Assign (or reassign) an owned domain to the open folder's site, and write it
/// into the folder.
///
/// The domain must already be owned by the authenticated user.
#[tauri::command]
#[specta::specta]
pub async fn assign_domain(
    state: State<'_, AppState>,
    host: String,
) -> Result<(), String> {
    let folder = state.require_project_path()?;
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    assign_to_folder(&client, &folder, &host).await.inspect_err(|e| {
        log::error!(target: "domain", "❌ Failed to assign domain {}: {}", host, e);
    })
}

pub(super) async fn assign_to_folder(client: &MossSetaClient, folder: &std::path::Path, host: &str) -> Result<(), String> {
    let site_id = moss_build::build::site_config::site_id_for_folder(folder)?;
    client.assign_domain(host, &site_id).await.map_err(|e| e.to_string())?;
    moss_build::seta::connect::record_domain(&folder.to_string_lossy(), host)
        .map_err(|e| moss_build::seta::connect::linked_not_recorded(&e))
}

/// Get DNS and TLS certificate status for an owned domain from the backend.
///
/// Calls GET /api/domains/:host/status. Named `get_domain_status_for_host`
/// to avoid collision with the local `get_domain_status` command that reads
/// `.moss/config.toml`.
#[tauri::command]
#[specta::specta]
pub async fn get_domain_status_for_host(
    state: State<'_, AppState>,
    host: String,
) -> Result<super::seta::domains::DomainStatus, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    let name = super::connect::server_name::server_name_for(&client, &host).await;
    client.get_domain_status_for_host(&name).await.map_err(|e| {
        log::error!(target: "domain", "❌ Failed to get domain status for {}: {}", host, e);
        e.to_string()
    })
}

/// What the Domain row shows beside the status for an owned domain; empty when seta has nothing.
#[tauri::command]
#[specta::specta]
pub async fn get_domain_view(
    state: State<'_, AppState>,
    host: String,
) -> Result<super::seta::domains::DomainView, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    let name = super::connect::server_name::server_name_for(&client, &host).await;
    Ok(client.get_domain_view(&name).await)
}

/// Ask the registrar to send its email confirmation again for a bought domain.
#[tauri::command]
#[specta::specta]
pub async fn resend_registrant_verification(
    state: State<'_, AppState>,
    host: String,
) -> Result<(), String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    let name = super::connect::server_name::server_name_for(&client, &host).await;
    client.resend_registrant_verification(&name).await.map_err(|e| {
        log::error!(target: "domain", "❌ Failed to resend verification for {}: {}", host, e);
        e.to_string()
    })
}

/// Get the resolved hosting environment info for the current project.
///
/// Returns the site suffix, environment name, whether it's production,
/// and the resolved site name for subdomain defaulting.
///
/// `async` so Tauri runs it on a worker instead of the main thread: it reads
/// `config.toml`, lists the vault root, and reads the home page's front matter
/// — three chances to touch a file the cloud has evicted, on the thread that
/// paints the window.
#[tauri::command]
#[specta::specta]
pub async fn get_hosting_environment(folder_path: String) -> HostingEnvironmentInfo {
    let env = super::config::resolve_environment(&folder_path);

    // Resolve site name: frontmatter title > H1 > folder name
    let root = crate::vault::paths::VaultRoot::resolve(&folder_path);
    let homepage = crate::build::quick_detect_homepage(&root);
    let site_name = crate::build::resolve_site_name(&root, homepage.as_deref());

    HostingEnvironmentInfo {
        site_suffix: env.site_suffix().to_string(),
        host: crate::deploy::moss_target_name(&env).to_string(),
        is_production: env.is_production(),
        environment: env.name().to_string(),
        site_name,
        default_site_id: moss_build::deploy::derive_site_id_from_root(&root),
    }
}

// Caller-label gating for the domain/payment commands above moved to the
// central plugin-panel allowlist
// (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) — none of them
// are on it, so a browser-panel caller is refused before any of these
// function bodies run. See window_controller.rs's own gate tests.

#[cfg(test)]
mod sanitize_tests {
    use super::sanitize_base_name;

    #[test]
    fn preserves_dot_in_tld() {
        assert_eq!(sanitize_base_name("test999999.io"), "test999999.io");
    }

    #[test]
    fn strips_junk_chars_but_keeps_dots_and_hyphens() {
        assert_eq!(sanitize_base_name("  Hello!@#-World.io  "), "hello-world.io");
    }

    #[test]
    fn empty_after_strip() {
        assert_eq!(sanitize_base_name("!!!"), "");
    }

    #[test]
    fn lowercases_tld() {
        assert_eq!(sanitize_base_name("Example.IO"), "example.io");
    }

    #[test]
    fn strips_non_ascii_letters() {
        // Non-ASCII letters get stripped; DNS labels are ASCII-only and
        // the backend would reject them anyway. The sanitizer is a defense-in-
        // depth layer, so don't forward confusable glyphs.
        assert_eq!(sanitize_base_name("北京.io"), ".io");
        assert_eq!(sanitize_base_name("café.io"), "caf.io");
        assert_eq!(sanitize_base_name("привет.io"), ".io");
    }
}

#[cfg(test)]
mod stripe_key_tests {
    use super::{get_stripe_publishable_key, is_stripe_configured, is_valid_publishable_key};

    #[test]
    fn accepts_test_and_live_pk() {
        assert!(is_valid_publishable_key("pk_test_abc123"));
        assert!(is_valid_publishable_key("pk_live_abc123"));
    }

    #[test]
    fn rejects_empty_and_whitespace() {
        assert!(!is_valid_publishable_key(""));
        assert!(!is_valid_publishable_key("   "));
    }

    #[test]
    fn rejects_secret_key() {
        // Secret key accidentally pasted where publishable belongs.
        assert!(!is_valid_publishable_key("sk_test_abc123"));
        assert!(!is_valid_publishable_key("sk_live_abc123"));
    }

    #[test]
    fn rejects_unknown_prefix() {
        assert!(!is_valid_publishable_key("rk_test_abc"));
        assert!(!is_valid_publishable_key("abc123"));
    }

    /// Production path must return the build-time key without any network call.
    ///
    /// Uses a temp dir with no `.moss/config.toml` (and no MOSS_ENV override)
    /// so `resolve_environment` returns `Production`.
    #[test]
    fn stripe_key_production_uses_build_time_key() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("MOSS_ENV");
        std::env::remove_var("MOSS_SETA_URL");
        std::env::set_var("STRIPE_PUBLISHABLE_KEY", "pk_live_buildtime_test");

        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .unwrap()
            .join("target/test-tmp");
        std::fs::create_dir_all(&base).expect("create target/test-tmp");
        let tmp = tempfile::TempDir::new_in(&base)
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let got = rt.block_on(get_stripe_publishable_key(
            tmp.path().to_string_lossy().to_string(),
        ));
        assert_eq!(got.unwrap(), "pk_live_buildtime_test");

        std::env::remove_var("STRIPE_PUBLISHABLE_KEY");
    }

    /// Production path with no key configured returns an Err (not a fallback).
    #[test]
    fn stripe_key_production_no_key_returns_err() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("MOSS_ENV");
        std::env::remove_var("MOSS_SETA_URL");
        std::env::remove_var("STRIPE_PUBLISHABLE_KEY");

        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .unwrap()
            .join("target/test-tmp");
        std::fs::create_dir_all(&base).expect("create target/test-tmp");
        let tmp = tempfile::TempDir::new_in(&base)
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let got = rt.block_on(get_stripe_publishable_key(
            tmp.path().to_string_lossy().to_string(),
        ));
        assert!(got.is_err());
        assert!(got.unwrap_err().contains("not configured"));
    }

    /// `is_stripe_configured` returns true for non-production without network.
    #[test]
    fn is_stripe_configured_non_production_is_true_without_network() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("MOSS_ENV", "staging");
        // Deliberately leave STRIPE_PUBLISHABLE_KEY unset — the production path
        // would return false, but staging must return true regardless.
        std::env::remove_var("STRIPE_PUBLISHABLE_KEY");

        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .unwrap()
            .join("target/test-tmp");
        std::fs::create_dir_all(&base).expect("create target/test-tmp");
        let tmp = tempfile::TempDir::new_in(&base)
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let configured = rt.block_on(is_stripe_configured(
            tmp.path().to_string_lossy().to_string(),
        ));
        assert!(configured, "staging env should report configured=true");

        std::env::remove_var("MOSS_ENV");
    }
}

// ============================================================================
// build_deployment_status — pinning the pass-through invariant
// ============================================================================
//
// The helper passes `config.last_deployment_url` through unchanged: overriding
// `url` with the custom domain would give self-referential captions
// ("Redirects from blakesnotebook.example" next to a pill already showing
// "blakesnotebook.example"). The caption layer handles the "subdomain ≠ custom
// host" comparison.
//
// If a future change wants to make `url` smarter, do it in a NEW field
// (e.g. `canonical_url`) rather than overriding this one.

#[cfg(test)]
mod build_deployment_status_tests {
    use super::build_deployment_status;
    use crate::domain::types::DomainDeploymentConfig;

    fn config_with(
        domain: Option<&str>,
        dns_configured: bool,
        last_deployment_url: Option<&str>,
    ) -> DomainDeploymentConfig {
        DomainDeploymentConfig {
            prebuilt_output: None,
            cdn_status: None,
            domain: domain.map(String::from),
            dns_configured,
            dns_configured_at: None,
            deploy_method: Some("moss".to_string()),
            last_deployment_url: last_deployment_url.map(String::from),
            last_deployment_at: None,
            dns_target: None,
            metadata: None,
            site_id: None,
            last_deployed_generation_id: None,
            last_verified_generation: None,
            site_url: None,
            onion_name: None,
            addresses: Vec::new(),
        }
    }

    #[test]
    fn url_passes_through_deployment_url_when_dns_configured_with_custom_domain() {
        // `url` must equal `last_deployment_url` verbatim, not the custom
        // domain, or the caption would self-reference.
        let config = config_with(
            Some("blakesnotebook.example"),
            true,
            Some("https://blake.mosspub.com"),
        );
        let status = build_deployment_status(config);
        assert_eq!(
            status.url,
            Some("https://blake.mosspub.com".to_string()),
            "url must be the original mosspub subdomain, not the custom domain"
        );
        assert!(status.has_deployment);
    }

    #[test]
    fn url_passes_through_when_dns_not_configured() {
        let config = config_with(
            Some("example.com"),
            false,
            Some("https://user.mosspub.com"),
        );
        let status = build_deployment_status(config);
        assert_eq!(status.url, Some("https://user.mosspub.com".to_string()));
        assert!(status.has_deployment);
    }

    #[test]
    fn url_passes_through_when_no_custom_domain() {
        let config = config_with(None, false, Some("https://user.mosspub.com"));
        let status = build_deployment_status(config);
        assert_eq!(status.url, Some("https://user.mosspub.com".to_string()));
        assert!(status.has_deployment);
    }

    #[test]
    fn has_deployment_false_when_deployment_url_is_none() {
        let config = config_with(Some("example.com"), true, None);
        let status = build_deployment_status(config);
        assert_eq!(status.url, None);
        assert!(!status.has_deployment);
    }

}

/// Every domain lookup routes its failure through `domain_error_copy`. A
/// permanent Cloudflare block answered with "try again in a moment" is the
/// failure to avoid, so the load-bearing assertion here is that a challenge
/// NEVER receives the generic retry copy.
#[cfg(test)]
mod domain_error_copy_tests {
    use super::domain_error_copy;
    use crate::domain::seta::client::SetaError;

    const GENERIC: &str = "Couldn't check that domain. Try again in a moment.";

    /// A challenge is permanent for a native client. Handing it the generic
    /// copy would invite pointless retries on the domain-search surface, so pin that
    /// the user gets the actionable permanent-block copy instead.
    #[test]
    fn a_challenge_never_gets_the_generic_retry_copy() {
        let msg = domain_error_copy(&SetaError::Challenge { status: 403 }, GENERIC);
        assert_ne!(msg, GENERIC, "a challenge must not inherit the retry copy");
        assert!(
            !msg.to_lowercase().contains("try again")
                && !msg.to_lowercase().contains("in a moment"),
            "a permanently blocked user must not be told to retry: {msg}"
        );
        assert!(
            msg.contains("retrying won't fix"),
            "expected the permanent-block copy, got: {msg}"
        );
    }

    /// A challenge can arrive on 503 too — the one status that would otherwise
    /// read as a retryable blip. Classification is by variant, never status.
    #[test]
    fn a_503_challenge_is_still_permanent_copy() {
        let msg = domain_error_copy(&SetaError::Challenge { status: 503 }, GENERIC);
        assert!(msg.contains("retrying won't fix"), "got: {msg}");
    }

    /// The 400 passthrough must survive the refactor: the server's authored
    /// validation message IS the user-facing string.
    #[test]
    fn a_400_passes_the_servers_authored_message_through() {
        let e = SetaError::Api { status: 400, message: "domain name too long".into() };
        assert_eq!(domain_error_copy(&e, GENERIC), "domain name too long");
    }

    /// A genuine transient failure SHOULD still invite a retry — the fix must
    /// not overcorrect into never suggesting one.
    #[test]
    fn a_server_error_still_gets_the_generic_retry_copy() {
        let e = SetaError::Api { status: 503, message: "upstream restarting".into() };
        assert_eq!(domain_error_copy(&e, GENERIC), GENERIC);
        let e = SetaError::Parse("bad json".into());
        assert_eq!(domain_error_copy(&e, GENERIC), GENERIC);
    }

    /// A real 403 that is NOT a challenge keeps the generic copy — it must not
    /// be dressed up as a security-check block.
    #[test]
    fn a_plain_403_is_not_dressed_up_as_a_challenge() {
        let e = SetaError::Api { status: 403, message: "forbidden".into() };
        assert_eq!(domain_error_copy(&e, GENERIC), GENERIC);
    }
}

#[cfg(test)]
mod default_site_id_tests {
    use super::get_hosting_environment;
    use crate::vault::paths::VaultRoot;

    /// The site ID is irreversible external state at seta. `moss deploy` mints it with
    /// `derive_site_id_from_root`; the GUI's first-publish modal reads the answer from this
    /// command, so the two must be the same function, not merely similar: two
    /// algorithms for ONE external identity would drift.
    #[tokio::test]
    async fn default_site_id_is_the_same_answer_the_cli_mints() {
        for path in [
            "/Users/alice/My Blog",
            "/projects/Stage2 Verify!",
            "/tmp/--Foo--",
            "/tmp/ab",
            "/Users/bob/my-site-123",
            // A trailing separator and a `.` component are the two shapes the deleted
            // TS split answered differently from `VaultRoot::name()`.
            "/Users/alice/My Blog/",
            "/Users/alice/My Blog/.",
        ] {
            let expected = moss_build::deploy::derive_site_id_from_root(&VaultRoot::resolve(path));
            assert_eq!(
                get_hosting_environment(path.to_string()).await.default_site_id,
                expected,
                "site ID for {path} must come from derive_site_id_from_root"
            );
        }
    }

    /// The pathological root: no name, so the CLI's `site-` guard applies here too.
    #[tokio::test]
    async fn default_site_id_stays_valid_for_a_nameless_root() {
        let id = get_hosting_environment("/".to_string()).await.default_site_id;
        assert!(id.len() >= 3, "site ID must satisfy validate_site_id: {id}");
    }
}

#[cfg(test)]
mod features_toggle_tests {
    use super::*;

    #[tokio::test]
    async fn analytics_is_not_a_switch() {
        let site = tempfile::tempdir().unwrap();
        let folder = site.path().to_string_lossy().to_string();
        let err = save_features_toggle(folder.clone(), "analytics".into(), false).await.unwrap_err();
        assert!(err.contains("analytics"), "err = {err}");
        assert!(!site.path().join(".moss/config.toml").exists(), "a refused toggle writes nothing");
        let drawn = get_features_toggle(folder).await.unwrap();
        assert!(!drawn.contains_key("analytics"), "{drawn:?}");
    }

    #[tokio::test]
    async fn comments_and_site_bools_round_trip() {
        let site = tempfile::tempdir().unwrap();
        let folder = site.path().to_string_lossy().to_string();
        for key in ["comments", "selection_tools"] {
            assert_eq!(get_features_toggle(folder.clone()).await.unwrap().get(key), Some(&false), "{key}");
            save_features_toggle(folder.clone(), key.into(), true).await.unwrap();
            assert_eq!(get_features_toggle(folder.clone()).await.unwrap().get(key), Some(&true), "{key}");
        }
    }

    #[tokio::test]
    async fn the_moss_credit_reads_on_until_switched_off() {
        let site = tempfile::tempdir().unwrap();
        let folder = site.path().to_string_lossy().to_string();
        assert_eq!(get_features_toggle(folder.clone()).await.unwrap().get("colophon"), Some(&true));
        save_features_toggle(folder.clone(), "colophon".into(), false).await.unwrap();
        assert_eq!(get_features_toggle(folder).await.unwrap().get("colophon"), Some(&false));
    }

    #[tokio::test]
    async fn header_saves_only_a_mode_the_build_knows() {
        let site = tempfile::tempdir().unwrap();
        let folder = site.path().to_string_lossy().to_string();
        assert_eq!(get_site_header(folder.clone()).await.unwrap(), "brand");
        save_site_header(folder.clone(), "nav".into()).await.unwrap();
        assert_eq!(get_site_header(folder.clone()).await.unwrap(), "nav");
        assert!(save_site_header(folder.clone(), "banner".into()).await.is_err());
        assert_eq!(get_site_header(folder).await.unwrap(), "nav");
    }
}
