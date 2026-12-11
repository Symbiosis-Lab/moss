//! Commands for attaching a domain the user already owns.
//!
//! The split between local and remote is the design in miniature:
//!
//! * `probe_domain` — **local**. Does the world agree with the records moss
//!   displayed? Answered in the desktop against the deployer's own
//!   `DnsTarget`, never by asking seta, because seta's notion of health is
//!   origin-specific and would report a healthy GitHub Pages domain as broken.
//! * `discover_dns_provider` — **local**. Where should the user go to type
//!   these in? Found out, not guessed at.
//! * `get_domain_setup_link` — **remote**. The link that has the provider
//!   write the records itself is signed, and only seta holds the key.
//! * `link_custom_domain` — **remote**. The same step as `moss domain link`
//!   (`moss_build::seta::connect`).
//! * `get_domain_cdn` — **remote**, for the same reason:
//!   whether Cloudflare has finished validating moss's custom hostname is the
//!   one piece of domain state no local probe can see.
//!
//! They take a project's state from `AppState` rather than from parameters,
//! per the module note in `commands.rs`: the frontend does not get to tell the
//! backend which project it is looking at.

use super::super::config::{
    get_domain_config, record_cdn_status, record_dns_contradicted, record_dns_verified,
};
use super::super::seta::cdn::CdnStatus;
use super::super::seta::client::{MossSetaClient, SetaError};
use super::contradiction::{decide_persist_action, ContradictionTracker, PersistAction};
use super::probe::{self, DomainProbe};
use super::provider::{self, DnsProvider};
use crate::state::AppState;
use moss_build::config::deployment::DnsRecord;
use moss_build::seta::connect::{connect_domain, normalize_domain, record_domain, required_records};
use serde::Serialize;
use specta::Type;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

/// The project path, when `host` is the project's authored domain — the gate
/// on persisting an observation into `[deployment].observed`. A candidate
/// host probed while the user is still typing, or a stale panel asking about
/// a domain that was just changed, must not stamp the record.
fn observation_path(state: &State<'_, AppState>, host: &str) -> Option<String> {
    let path = state.require_project_path().ok()?.to_string_lossy().to_string();
    let authored = get_domain_config(&path).ok()?.domain?;
    (authored == host).then_some(path)
}

/// Check whether a domain points where moss says it should, and whether it
/// answers.
///
/// The expected records come from the project's own `dns_target` — whatever
/// the active deploy plugin published — so this command means the same thing
/// for moss hosting, GitHub Pages and anything that lands later. A project
/// with no `dns_target` yet has nothing to check against, which is an error
/// rather than a silent "all fine".
///
/// Never surfaces a network failure as an error: an unreachable resolver is an
/// *observation*, and the status row has nothing better to do with an `Err`
/// than it does with a verdict. Only a missing answer key fails.
///
/// What gets WRITTEN to `[deployment].observed` is gated on evidence:
/// `Confirmed` persists the good verdict, same as before; `Contradicted`
/// persists only once it repeats 60s+ after a first sighting
/// (`ContradictionTracker`); `Inconclusive` — "could not check" — never
/// touches state.toml and never touches the tracker either, so a network
/// hiccup landing between two real contradictions cannot help confirm either
/// of them.
#[tauri::command]
#[specta::specta]
pub async fn probe_domain(
    state: State<'_, AppState>,
    tracker: State<'_, Arc<ContradictionTracker>>,
    host: String,
) -> Result<DomainProbe, String> {
    let project_path = state.require_project_path()?;
    let config = get_domain_config(&project_path.to_string_lossy())?;

    let target = config.dns_target.ok_or_else(|| {
        "No DNS target for this project yet — publish once so the deploy target can say \
         which records the domain needs."
            .to_string()
    })?;

    let probe = probe::probe(&host, &target).await;

    // Persist the settled verdict, so the next launch can seed the domain
    // pill at rest instead of replaying "Connecting" (stale-while-revalidate).
    match decide_persist_action(probe.verdict(), &tracker, &host, crate::domain::unix_now()) {
        PersistAction::RecordVerified => {
            if let Some(path) = observation_path(&state, &host) {
                if let Err(e) = record_dns_verified(&path) {
                    log::warn!(target: "domain", "failed to persist probe verdict: {}", e);
                }
            }
        }
        PersistAction::RecordContradicted => {
            if let Some(path) = observation_path(&state, &host) {
                if let Err(e) = record_dns_contradicted(&path) {
                    log::warn!(target: "domain", "failed to persist contradicted verdict: {}", e);
                }
            }
        }
        PersistAction::None => {}
    }

    Ok(probe)
}

/// Find out who hosts a domain's DNS, so the instruction block can name them.
///
/// Never fails: the weakest answer — the authoritative nameservers, printed
/// unbranded — is still true and still useful, and is what the block falls
/// back to. See `provider.rs` for why moss never says "your registrar".
#[tauri::command]
#[specta::specta]
pub async fn discover_dns_provider(host: String) -> Result<DnsProvider, String> {
    Ok(provider::discover(&host).await)
}

/// seta answers in about a second; past this the records table stands alone.
const SETUP_LINK_TIMEOUT: Duration = Duration::from_secs(10);

/// The link that has the DNS provider write this domain's records itself,
/// signed by seta, or `None`.
///
/// `Ok(None)` is an answer: no link for this domain now, so one on screen
/// goes. `Err` is no answer (the folder's settings could not be read, sign-in
/// failed, seta refused, failed or was slow), and the panel keeps what it had. Asked while the panel waits rather than once: seta has
/// no link until the domain is linked and its Cloudflare hostname exists, and
/// a recreated hostname mints new values into it.
#[tauri::command]
#[specta::specta]
pub async fn get_domain_setup_link(
    state: State<'_, AppState>,
    host: String,
) -> Result<Option<String>, String> {
    let deploy_method = match state.require_project_path() {
        Ok(path) => get_domain_config(&path.to_string_lossy()).map(|config| config.deploy_method),
        Err(_) => Ok(None),
    };
    let sign_in = || {
        let identity = state.resolve_identity().map_err(|e| e.to_string())?;
        Ok(MossSetaClient::for_environment(&identity, &state.active_environment()))
    };
    setup_link(deploy_method, &host, SETUP_LINK_TIMEOUT, sign_in).await
}

/// On moss hosting only, and never for a domain moss sold: the template writes
/// moss's records, which would take any other host's site down. `sign_in` runs after that check because
/// resolving an identity writes a key into the folder.
async fn setup_link(
    deploy_method: Result<Option<String>, String>,
    host: &str,
    within: Duration,
    sign_in: impl FnOnce() -> Result<MossSetaClient, String>,
) -> Result<Option<String>, String> {
    if deploy_method?.as_deref() != Some("moss") {
        return Ok(None);
    }
    let client = sign_in()?;
    let ask = async {
        let owned = client.get_assignable_domains().await.map(|r| r.domains).unwrap_or_default();
        let names: Vec<String> = owned.iter().map(|d| d.host.clone()).collect();
        let name = super::server_name::pick_server_name(host, &names);
        // moss runs a bought domain's DNS: there is nothing for a provider to
        // write, and the server refuses the link route with a 409.
        if owned.iter().any(|d| d.host == name && d.source == "moss") {
            return Ok(None);
        }
        client.get_domain_connect(&name).await
    };
    match tokio::time::timeout(within, ask).await {
        Ok(Ok(link)) => Ok(link.map(|l| l.url)),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err(format!("seta did not answer in {within:?}")),
    }
}

/// Connect a domain the user already owns to the open folder's site, and write
/// it into the folder. Also "Finish setting up acceleration", since every part
/// is idempotent.
///
/// Ownership needs no separate challenge: pointing DNS at the deployer's
/// target *is* the proof, and the server's 409 covers the one case that
/// matters — a hostname already claimed by somebody else's site.
#[tauri::command]
#[specta::specta]
pub async fn link_custom_domain(state: State<'_, AppState>, domain: String) -> Result<LinkedDomain, String> {
    let folder = state.require_project_path()?;
    let identity = state.resolve_identity()?;
    let client = MossSetaClient::for_environment(&identity, &state.active_environment());
    connect_folder(&client, &folder, &domain).await.inspect_err(|e| {
        log::error!(target: "domain", "❌ Failed to connect {}: {}", domain, e);
    })
}

/// The domain is connected, whatever this says.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct LinkedDomain {
    /// Acceleration was asked for and refused; asking again is safe.
    pub acceleration_failed: bool,
}

/// A folder another host publishes only records the domain: moss's server
/// doesn't serve it, and its plugin sets the domain up at the next publish.
async fn connect_folder(client: &MossSetaClient, folder: &Path, domain: &str) -> Result<LinkedDomain, String> {
    let path = folder.to_string_lossy();
    let deploy_method = get_domain_config(&path)?.deploy_method;
    if deploy_method.is_some_and(|m| m != "moss") {
        record_domain(&path, &normalize_domain(domain)?)?;
        return Ok(LinkedDomain { acceleration_failed: false });
    }
    let connected = connect_domain(client, folder, domain).await.map_err(|e| e.to_string())?;
    let refused = connected.edge.and_then(Result::err);
    if let Some(why) = &refused {
        log::warn!(target: "domain", "{} is connected without acceleration: {}", domain, why);
    }
    Ok(LinkedDomain { acceleration_failed: refused.is_some() })
}

/// A domain as moss's server has it.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct HostedDomain {
    pub cdn_status: CdnStatus,
    /// moss runs the DNS, so there is nothing for the user to add or to start.
    pub managed: bool,
    /// What the user has to have in their zone. Empty for a managed domain,
    /// before a hostname exists, and when the server could not read them.
    pub records: Vec<DnsRecord>,
}

async fn hosted_domain(client: &MossSetaClient, host: &str) -> Result<HostedDomain, SetaError> {
    let owned = client.get_assignable_domains().await?.domains;
    let names: Vec<String> = owned.iter().map(|d| d.host.clone()).collect();
    let name = super::server_name::pick_server_name(host, &names);
    let managed = owned.iter().any(|d| d.host == name && d.source == "moss");
    let cdn = client.get_domain_cdn(&name).await?;
    let records = if managed || cdn.records.is_empty() { Vec::new() } else { required_records(&cdn.records) };
    Ok(HostedDomain { cdn_status: cdn.cdn_status, managed, records })
}

/// Who runs this domain's DNS, where its CDN hostname is, and the records that
/// get it there, as the server sees them.
///
/// The only remote half of the status row: everything else the panel says is
/// observed locally by `probe_domain`. Read-only, so it is safe to poll while
/// the user is waiting for validation.
#[tauri::command]
#[specta::specta]
pub async fn get_domain_cdn(state: State<'_, AppState>, host: String) -> Result<HostedDomain, String> {
    let identity = state.resolve_identity()?;
    let env = state.active_environment();
    let client = MossSetaClient::for_environment(&identity, &env);
    let hosted = hosted_domain(&client, &host).await.map_err(|e| {
        log::error!(target: "domain", "❌ Failed to read CDN status for {}: {}", host, e);
        e.to_string()
    })?;

    // Same persistence as the probe's verdict: seta's word on the CDN is the
    // other half of what seeds the pill at rest on the next launch.
    if let Some(word) = hosted.cdn_status.wire_word() {
        if let Some(path) = observation_path(&state, &host) {
            if let Err(e) = record_cdn_status(&path, word) {
                log::warn!(target: "domain", "failed to persist cdn status: {}", e);
            }
        }
    }

    Ok(hosted)
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
