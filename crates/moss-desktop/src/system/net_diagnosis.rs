//! Consolidated network diagnosis for a failed *manual* update check.
//!
//! The `tauri-plugin-updater` boundary collapses every transport failure into
//! the opaque `error sending request for url (...)` string.
//! `updater::classify_network_failure`
//! recovers what it can from the error's source chain and shows a FAST toast;
//! this module then runs ONE consolidated probe burst to produce a higher-quality
//! [`Verdict`] (offline vs GitHub-blocked vs captive portal vs DNS poisoning),
//! logs the full per-probe table (so `send-logs` surfaces it), and returns the
//! verdict for a refined toast.
//!
//! ## Control host
//! `github.com` (the updater endpoint) and `api.mosspub.com` (moss's OWN backend,
//! already used by send-logs + comment sync) fail together when the machine is
//! offline, so moss's own backend is the natural CONTROL HOST that splits "no
//! internet" from "GitHub blocked" without any new third-party dependency. The control host is resolved from
//! [`HostingEnvironment`] (honoring `MOSS_ENV` / `MOSS_SETA_URL`), never hardcoded,
//! so staging/dev/CI diagnosis never probes production.
//!
//! ## Layering
//! - PURE core: [`Verdict`], [`ProbeStatus`], [`verdict_from_probes`] — fully
//!   unit-tested, no I/O, no async, no Tauri.
//! - ORCHESTRATION: [`run_update_diagnosis`] — runs the probes in parallel, each
//!   wrapped in a `tokio::time::timeout` bound, reusing `domain::setup::probes`
//!   primitives where they fit, and reporting the verdict.
//!
//! The updater endpoint host (`github.com`) is a fixed literal — the updater
//! endpoint is not environment-dependent.

use std::time::Duration;
use tauri::Manager;

/// Per-probe bound for the consolidated diagnosis. SHORTER than the shared
/// `probes::PROBE_TIMEOUT` (10s, owned by the deployment state machine — do NOT
/// lower that const). We enforce the diagnosis bound by wrapping each probe in a
/// `tokio::time::timeout` at THIS layer.
const DIAGNOSIS_PROBE_TIMEOUT: Duration = Duration::from_secs(6);

/// The fixed updater endpoint host. The updater always pulls from GitHub
/// releases, regardless of hosting environment.
const GITHUB_HOST: &str = "github.com";

/// Outcome of one diagnosis probe, reduced to the three states the verdict
/// reasons about. Keeping this an explicit enum (rather than a bare `bool`)
/// makes the verdict table exhaustive and readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    /// The host answered (any HTTP status counts as reachable — a 404/405 from
    /// the control host still proves the network reached it).
    Reachable,
    /// The host did not answer (connection/timeout/handshake failure).
    Unreachable,
    /// The probe could not run / was skipped (e.g. no expected IP, bound hit
    /// before any signal). Treated as "no information".
    Unknown,
}

/// DNS resolution outcome for `github.com`, split so the verdict can detect
/// resolver divergence (a poisoning signal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsStatus {
    /// System and public resolvers agree the host resolves.
    Resolves,
    /// Resolution failed everywhere (the offline / Dns signal).
    Fails,
    /// System resolver and public resolvers DISAGREE (poisoning / hijack signal).
    Diverges,
    /// Could not determine.
    Unknown,
}

/// Captive-portal probe outcome (the `generate_204` heuristic).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptiveStatus {
    /// `generate_204` returned exactly 204 — no captive portal.
    NoPortal,
    /// `generate_204` returned HTML / a redirect / a non-204 status — a portal
    /// is intercepting traffic.
    PortalDetected,
    /// Probe did not run / inconclusive.
    Unknown,
}

/// Honest certainty attached to each verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    High,
    MediumHigh,
    Medium,
    Low,
}

/// The diagnosis conclusion. Each carries an honest [`Certainty`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing is reachable / DNS fails — no internet. HIGH.
    Offline(Certainty),
    /// The control host (moss backend) is reachable but GitHub is not —
    /// GitHub-specific block. HIGH.
    GitHubBlocked(Certainty),
    /// A captive portal is intercepting traffic. HIGH.
    CaptivePortal(Certainty),
    /// System vs public resolver divergence — DNS poisoning / hijack. MEDIUM-HIGH.
    DnsPoisoning(Certainty),
    /// Reachability ambiguous (black-holed TCP only times out vs is refused).
    /// MEDIUM.
    TimeoutVsRefused(Certainty),
    /// A TLS-interception shape we cannot prove (reqwest collapses these). LOW.
    TlsIntercept(Certainty),
    /// Could not reach a confident conclusion.
    Unknown,
}

impl Verdict {
    /// Map the verdict onto the wire-level [`NetworkFailureClass`] the frontend
    /// already knows how to localize. `None` when the verdict adds nothing over
    /// the fast classifier (Unknown) — in that case we keep the fast toast and
    /// don't emit a refinement.
    pub fn to_failure_class(&self) -> Option<crate::updater::NetworkFailureClass> {
        use crate::updater::NetworkFailureClass as C;
        match self {
            Verdict::Offline(_) => Some(C::Offline),
            Verdict::GitHubBlocked(_) => Some(C::HttpBlocked),
            Verdict::CaptivePortal(_) => Some(C::CaptivePortal),
            Verdict::DnsPoisoning(_) => Some(C::Dns),
            Verdict::TimeoutVsRefused(_) => Some(C::Timeout),
            Verdict::TlsIntercept(_) => Some(C::Tls),
            Verdict::Unknown => None,
        }
    }
}

/// PURE verdict core. Folds the four probe outcomes into a [`Verdict`] with an
/// honest certainty. No I/O.
///
/// Ordering of the rules is significant:
/// 1. Captive portal first — a portal explains everything else and is HIGH.
/// 2. DNS divergence → poisoning (MEDIUM-HIGH) before the offline check, because
///    divergence means SOMETHING resolves (not a clean offline).
/// 3. Control reachable + GitHub not → GitHub blocked (HIGH).
/// 4. Nothing reachable / DNS fails → Offline (HIGH).
/// 5. Else ambiguous reachability → TimeoutVsRefused (MEDIUM) / Unknown.
pub fn verdict_from_probes(
    dns_github: DnsStatus,
    head_github: ProbeStatus,
    head_control: ProbeStatus,
    captive: CaptiveStatus,
) -> Verdict {
    // 1. Captive portal subsumes other signals.
    if captive == CaptiveStatus::PortalDetected {
        return Verdict::CaptivePortal(Certainty::High);
    }

    // 2. Resolver divergence = poisoning / hijack. Something resolves, so this is
    //    not a clean offline; MEDIUM-HIGH because reqwest can't fully prove it.
    if dns_github == DnsStatus::Diverges {
        return Verdict::DnsPoisoning(Certainty::MediumHigh);
    }

    // 3. Control host reachable but GitHub not → GitHub-specific block. The
    //    control host is moss's own China-reachable backend, so this split is
    //    HIGH certainty.
    if head_control == ProbeStatus::Reachable && head_github == ProbeStatus::Unreachable {
        return Verdict::GitHubBlocked(Certainty::High);
    }

    // 4. Offline: DNS fails outright, OR neither host is reachable. HIGH — we
    //    literally see the lookup fail / both control and target down.
    if dns_github == DnsStatus::Fails
        || (head_control == ProbeStatus::Unreachable
            && head_github == ProbeStatus::Unreachable)
    {
        return Verdict::Offline(Certainty::High);
    }

    // 5. Everything that should work resolves AND both hosts answer — the
    //    original failure was transient or non-network. Nothing to escalate.
    if head_control == ProbeStatus::Reachable && head_github == ProbeStatus::Reachable {
        return Verdict::Unknown;
    }

    // Ambiguous: GitHub down, control unknown — black-holed TCP only times out
    // vs is refused. MEDIUM.
    Verdict::TimeoutVsRefused(Certainty::Medium)
}

// ============================================================================
// Orchestration (I/O) — not unit-tested locally (needs a Tauri app + network).
// ============================================================================

/// Run the consolidated diagnosis for a *manual* update-check failure.
///
/// Best-effort and time-bounded: every probe is wrapped in
/// [`DIAGNOSIS_PROBE_TIMEOUT`], and the probes run in parallel, so the whole
/// burst cannot exceed roughly one probe-timeout. Logs the full per-probe table
/// at `info` (surfaced via send-logs) and returns the [`Verdict`].
///
/// Gating note: this MUST be called only from the user-initiated failure arm
/// (`updater::check_for_updates_manual`), never from the background/launch check
/// — so we don't probe on every background hiccup.
pub async fn run_update_diagnosis(app: &tauri::AppHandle) -> Verdict {
    // Resolve the control host from the active hosting environment (honors
    // MOSS_ENV / MOSS_SETA_URL); fall back to Production when no folder is open.
    let env = app
        .try_state::<crate::state::AppState>()
        .map(|s| s.active_environment())
        .unwrap_or(crate::domain::types::HostingEnvironment::Production);
    let control_host = env.beacon_host().to_string();
    // Probe the control host over ITS OWN scheme (http for the local/dev backend,
    // https for staging/prod) — probing a plain-HTTP dev backend over TLS would
    // fail the handshake and misreport a reachable backend as Offline.
    let control_scheme = scheme_for_seta_url(env.seta_url());

    log::info!(
        "[Update][Diagnosis] starting consolidated probe (github={}, control={}://{})",
        GITHUB_HOST,
        control_scheme,
        control_host
    );

    // Run all four probes in parallel; each independently bounded. GitHub is
    // always https (its release endpoint never speaks plain HTTP).
    let (dns_github, head_github, head_control, captive) = tokio::join!(
        bounded(probe_dns_github()),
        bounded(probe_head(GITHUB_HOST.to_string(), "https")),
        bounded(probe_head(control_host.clone(), control_scheme)),
        bounded(probe_captive_portal()),
    );

    let dns_github = dns_github.unwrap_or(DnsStatus::Unknown);
    let head_github = head_github.unwrap_or(ProbeStatus::Unknown);
    let head_control = head_control.unwrap_or(ProbeStatus::Unknown);
    let captive = captive.unwrap_or(CaptiveStatus::Unknown);

    let verdict = verdict_from_probes(dns_github, head_github, head_control, captive);

    // Full per-probe table — the Details/send-logs affordance.
    log::info!(
        "[Update][Diagnosis] table: dns(github)={:?} head(github)={:?} head(control {})={:?} captive={:?} => verdict={:?}",
        dns_github,
        head_github,
        control_host,
        head_control,
        captive,
        verdict
    );

    // Refine the (already-shown) fast toast IFF the verdict is more specific than
    // the fast classifier could be. Sent as an UPDATE of the same toast, so the
    // message sharpens in place and a toast the user already dismissed stays gone.
    if let Some(class) = verdict.to_failure_class() {
        crate::system::feedback_router::present_toast_feedback(
            app,
            crate::events::MossEvent::ShowToastUpdate(crate::updater::feedback::check_failed(
                crate::infra::app_config::app_language(),
                class,
            )),
            true,
        );
    }

    verdict
}

/// Wrap a probe future in the per-probe diagnosis bound. Returns `None` when the
/// bound elapses (the verdict treats a missing signal as Unknown).
async fn bounded<T>(fut: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::time::timeout(DIAGNOSIS_PROBE_TIMEOUT, fut).await.ok()
}

/// DNS probe for github.com. `probes::probe_dns_public` is IP-match based (it
/// needs an expected-IP set), but github's IPs rotate and we don't know them, so
/// we MIRROR its resolver setup (system + the same three public resolvers) and
/// answer the binary "who can resolve this host" question instead:
///   - nobody resolves                 => Fails (offline / DNS signal)
///   - system and public both resolve  => Resolves
///   - exactly one side resolves       => Diverges (poisoning / hijack signal)
async fn probe_dns_github() -> DnsStatus {
    // System resolver — what the user's browser will see (getaddrinfo).
    let system_resolves = tokio::net::lookup_host(format!("{}:443", GITHUB_HOST))
        .await
        .map(|mut it| it.next().is_some())
        .unwrap_or(false);

    let public_resolves = public_resolver_sees(GITHUB_HOST).await;

    match (system_resolves, public_resolves) {
        (true, true) => DnsStatus::Resolves,
        (false, false) => DnsStatus::Fails,
        // One resolves and the other does not: divergence (poisoning/hijack or a
        // captive/network split). MEDIUM-HIGH per the verdict table.
        (true, false) | (false, true) => DnsStatus::Diverges,
    }
}

/// True if at least one public resolver (1.1.1.1 / 8.8.8.8 / 9.9.9.9) returns an
/// A record for `host`. Mirrors the resolver setup in `probes::probe_dns_public`
/// but answers the binary "does the public internet see this host" question.
async fn public_resolver_sees(host: &str) -> bool {
    use hickory_resolver::config::{NameServerConfig, ResolverConfig, ResolverOpts};
    use hickory_resolver::net::runtime::TokioRuntimeProvider;
    use hickory_resolver::TokioResolver;
    use std::net::{IpAddr, Ipv4Addr};

    const PUBLIC_RESOLVERS: &[IpAddr] = &[
        IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
        IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)),
    ];

    let mut futs = Vec::with_capacity(PUBLIC_RESOLVERS.len());
    for &resolver_ip in PUBLIC_RESOLVERS {
        let host = host.to_string();
        futs.push(async move {
            let cfg = ResolverConfig::from_parts(
                None,
                vec![],
                vec![NameServerConfig::udp_and_tcp(resolver_ip)],
            );
            let mut opts = ResolverOpts::default();
            opts.cache_size = 0;
            opts.timeout = DIAGNOSIS_PROBE_TIMEOUT;
            // `build()` is fallible only because hickory constructs a TLS config
            // for encrypted transports (DoT/DoH/DoQ) — a branch compiled out here,
            // since moss enables only hickory-resolver's `tokio` feature. So this
            // arm is unreachable in this build. Log it rather than fold it into the
            // `false` that means "this resolver did not see the host": if a future
            // feature change makes it reachable, a resolver fault must not be
            // indistinguishable from a DNS answer.
            let resolver = match TokioResolver::builder_with_config(
                cfg,
                TokioRuntimeProvider::default(),
            )
            .with_options(opts)
            .build()
            {
                Ok(resolver) => resolver,
                Err(e) => {
                    log::error!(
                        "net_diagnosis: DNS resolver construction failed for {resolver_ip}: {e}"
                    );
                    return false;
                }
            };
            resolver
                .lookup_ip(host.as_str())
                .await
                .map(|l| l.iter().next().is_some())
                .unwrap_or(false)
        });
    }
    futures::future::join_all(futs)
        .await
        .into_iter()
        .any(|seen| seen)
}

/// The URL scheme a HEAD probe should use for a control host, derived from its
/// seta URL. The control host is moss's own backend, whose env-resolved
/// `seta_url()` is `http://localhost:8080` in the Local/dev environment but
/// `https://…` in staging/prod. Probing `https://localhost:8080/` fails the TLS
/// handshake (the dev server speaks plain HTTP) → the control host looks
/// Unreachable → the verdict misreads a reachable backend as Offline. Honor the
/// seta URL's own scheme so dev/local probes over http, while staging/prod stay
/// https (identical behavior to before for those).
fn scheme_for_seta_url(seta_url: &str) -> &'static str {
    if seta_url.starts_with("http://") {
        "http"
    } else {
        // https:// (and any unexpected value) → https, the safe default.
        "https"
    }
}

/// HEAD reachability probe. ANY HTTP response (incl. 4xx/5xx) proves the network
/// reached the host, so we map "got a response" => Reachable and only a
/// transport error => Unreachable. Reuses the same reqwest+system-trust shape as
/// `probes::probe_cert`. `scheme` is "https" for the GitHub endpoint (always
/// TLS) and is derived from the control host's seta URL for the control probe
/// (see [`scheme_for_seta_url`]) so a plain-HTTP dev backend isn't misprobed
/// over TLS.
async fn probe_head(host: String, scheme: &str) -> ProbeStatus {
    let client = match crate::system::proxy_reqwest::client_builder()
        // The control-host probe HEADs the seta/mosspub Cloudflare zone. A
        // missing User-Agent is a bot signal there (Bot Fight Mode), and this probe runs exactly when the network is already
        // suspect — so an anonymous probe risks provoking the very block it was
        // sent to diagnose. Same constant as the shared seta client so the two
        // cannot drift apart again.
        .user_agent(crate::system::user_agent())
        .timeout(DIAGNOSIS_PROBE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => return ProbeStatus::Unknown,
    };
    let url = format!("{}://{}/", scheme, host);
    match client.head(&url).send().await {
        Ok(_) => ProbeStatus::Reachable,
        Err(_) => ProbeStatus::Unreachable,
    }
}

/// Captive-portal probe via the well-known `generate_204` endpoint. A normal
/// network returns exactly HTTP 204 with no body; a portal returns HTML or a
/// redirect. Self-contained here (its only consumer) rather than extending the
/// shared `probes.rs`, so the deployment state machine is untouched.
async fn probe_captive_portal() -> CaptiveStatus {
    const GENERATE_204: &str = "http://connectivitycheck.gstatic.com/generate_204";
    let client = match crate::system::proxy_reqwest::client_builder()
        .timeout(DIAGNOSIS_PROBE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => return CaptiveStatus::Unknown,
    };
    match client.get(GENERATE_204).send().await {
        Ok(resp) => {
            if resp.status().as_u16() == 204 {
                CaptiveStatus::NoPortal
            } else {
                // Non-204 (redirect to a login page, or HTML) => portal.
                CaptiveStatus::PortalDetected
            }
        }
        // Transport error: we cannot say there's a portal. Inconclusive.
        Err(_) => CaptiveStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captive_portal_wins_over_everything() {
        let v = verdict_from_probes(
            DnsStatus::Resolves,
            ProbeStatus::Reachable,
            ProbeStatus::Reachable,
            CaptiveStatus::PortalDetected,
        );
        assert_eq!(v, Verdict::CaptivePortal(Certainty::High));
    }

    #[test]
    fn offline_when_dns_fails() {
        let v = verdict_from_probes(
            DnsStatus::Fails,
            ProbeStatus::Unreachable,
            ProbeStatus::Unreachable,
            CaptiveStatus::Unknown,
        );
        assert_eq!(v, Verdict::Offline(Certainty::High));
    }

    #[test]
    fn offline_when_nothing_reachable_even_if_dns_unknown() {
        let v = verdict_from_probes(
            DnsStatus::Unknown,
            ProbeStatus::Unreachable,
            ProbeStatus::Unreachable,
            CaptiveStatus::NoPortal,
        );
        assert_eq!(v, Verdict::Offline(Certainty::High));
    }

    #[test]
    fn github_blocked_when_control_ok_and_github_down() {
        // The decisive split: moss's own backend answers, GitHub does not.
        let v = verdict_from_probes(
            DnsStatus::Resolves,
            ProbeStatus::Unreachable,
            ProbeStatus::Reachable,
            CaptiveStatus::NoPortal,
        );
        assert_eq!(v, Verdict::GitHubBlocked(Certainty::High));
    }

    #[test]
    fn dns_poisoning_on_resolver_divergence() {
        // Divergence is checked before the GitHub-blocked / offline rules so a
        // poisoned resolver is not misreported as a clean block.
        let v = verdict_from_probes(
            DnsStatus::Diverges,
            ProbeStatus::Unreachable,
            ProbeStatus::Reachable,
            CaptiveStatus::NoPortal,
        );
        assert_eq!(v, Verdict::DnsPoisoning(Certainty::MediumHigh));
    }

    #[test]
    fn unknown_when_everything_reachable() {
        // Both hosts answer and DNS resolves: the original failure was transient
        // or not network-related. Don't invent a verdict.
        let v = verdict_from_probes(
            DnsStatus::Resolves,
            ProbeStatus::Reachable,
            ProbeStatus::Reachable,
            CaptiveStatus::NoPortal,
        );
        assert_eq!(v, Verdict::Unknown);
    }

    #[test]
    fn timeout_vs_refused_when_github_down_and_control_unknown() {
        // GitHub unreachable but we couldn't probe the control host: ambiguous,
        // MEDIUM.
        let v = verdict_from_probes(
            DnsStatus::Resolves,
            ProbeStatus::Unreachable,
            ProbeStatus::Unknown,
            CaptiveStatus::NoPortal,
        );
        assert_eq!(v, Verdict::TimeoutVsRefused(Certainty::Medium));
    }

    #[test]
    fn control_probe_scheme_follows_the_seta_url_scheme() {
        // Plain-HTTP dev backend → http (the bug: probing it over https failed
        // the TLS handshake and misread a reachable backend as Offline).
        assert_eq!(scheme_for_seta_url("http://localhost:8080"), "http");
        // Staging / prod backends stay https — behavior identical to before.
        assert_eq!(scheme_for_seta_url("https://staging.mosspub.com"), "https");
        assert_eq!(scheme_for_seta_url("https://api.mosspub.com"), "https");
        // Unexpected / schemeless values fall back to the safe https default.
        assert_eq!(scheme_for_seta_url("api.mosspub.com"), "https");
    }

    #[test]
    fn control_probe_scheme_matches_each_hosting_environment() {
        use crate::domain::types::HostingEnvironment as Env;
        // Tie the derivation to the real env seta URLs so a future URL change is
        // caught here: Local is the only http (and the only one that was broken).
        assert_eq!(scheme_for_seta_url(Env::Local.seta_url()), "http");
        assert_eq!(scheme_for_seta_url(Env::Staging.seta_url()), "https");
        assert_eq!(scheme_for_seta_url(Env::Production.seta_url()), "https");
    }

    /// The diagnosis probe HEADs the seta/mosspub Cloudflare zone, whose Bot
    /// Fight Mode blocks a request with no User-Agent. It fires precisely when
    /// the network is already suspect, so a bare client would provoke the very
    /// block the probe is meant to explain.
    ///
    /// Drives the real `probe_head` against a local server so a dropped
    /// `.user_agent(..)` fails here rather than in the field.
    #[tokio::test]
    async fn probe_head_identifies_moss_like_every_other_client() {
        use std::net::SocketAddr;
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let captured: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let captured_bg = Arc::clone(&captured);

        let listener = TcpListener::bind::<SocketAddr>("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).await.unwrap();
            *captured_bg.lock().unwrap() = Some(String::from_utf8_lossy(&buf[..n]).to_string());
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await.unwrap();
            stream.shutdown().await.ok();
        });

        let status = probe_head(addr.to_string(), "http").await;
        handle.await.unwrap();
        assert_eq!(status, ProbeStatus::Reachable, "the local server did answer");

        let req = captured.lock().unwrap().clone().expect("server captured request");
        let ua = req
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("user-agent:"))
            .unwrap_or_else(|| panic!("probe sent NO User-Agent — the bot signal is back:\n{req}"))
            .splitn(2, ':')
            .nth(1)
            .unwrap()
            .trim()
            .to_string();
        // Must be the SHARED constant, not a second literal that can drift out
        // of step with the seta client's.
        assert_eq!(ua, crate::system::user_agent());
    }
}
