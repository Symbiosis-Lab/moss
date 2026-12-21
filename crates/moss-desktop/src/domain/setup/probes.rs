//! Probe primitives. Each function takes inputs, performs one network
//! operation, returns a [`ProbeOutcome`]. No retry, no timing, no state
//! awareness — that's the session's job.
//!
//! Four primitives:
//!
//! - [`probe_host_status`]: HTTP GET to seta for the existing `DomainStatus`
//!   endpoint. We map seta's `dns_ok && first_configured_at.is_some()` to our
//!   `host_status: Ok`. Skipped at session level when not purchased.
//! - [`probe_dns_public`]: Parallel A-record queries against three public
//!   resolvers (1.1.1.1, 8.8.8.8, 9.9.9.9) PLUS the system resolver. The
//!   system-resolver row is what the user's browser will see; if it diverges
//!   from the public resolvers, we surface that explicitly ("your network").
//! - [`probe_cert`]: HTTPS HEAD via reqwest with the system trust store. If
//!   handshake succeeds, the cert chain validates back to system roots AND
//!   the cert's SAN matches the URL host (reqwest checks both). That is
//!   exactly what user browsers will accept; manual rustls + x509-parser
//!   inspection buys nothing over that.
//! - [`probe_reachable`]: HEAD with redirects disabled. Canonical: 2xx.
//!   Non-canonical apex of a purchased domain: 3xx with `Location` matching
//!   canonical (accepts 301 OR 308).
//!
//! All probes return `is_network_error = true` for transport-level failures
//! (DNS NXDOMAIN, connection refused, no route to host, timeout). Cert-not-
//! issued is NOT a network error: it's a probe-domain signal. The session
//! uses the network-error flag to detect aggregate offline state and show a
//! single "No internet" banner instead of N rows.

use super::types::{ProbeOutcome, ProbeState};
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Three well-known public resolvers, used in addition to the OS resolver.
/// Const literals so we never panic on parse.
const PUBLIC_RESOLVERS: &[IpAddr] = &[
    IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
    IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
    IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)),
];

/// Probe seta for whether the user's purchased domain has finished
/// registration and DNS-zone setup at OpenSRS. Maps seta's existing
/// `DomainStatus` fields (`dns_ok`, `first_configured_at`) to our probe
/// vocabulary; no seta-side change required.
///
/// Errors from seta (network, 4xx, 5xx) are treated as "checking, will
/// retry". The session promotes long-Checking to Warn, then to Failed only
/// on hard timeout.
pub async fn probe_host_status(
    seta: &crate::domain::seta::client::MossSetaClient,
    host: &str,
) -> ProbeOutcome {
    match seta.get_domain_status_for_host(host).await {
        Ok(status) => {
            // Treat seta's `dns_ok` AND `first_configured_at.is_some()` as
            // "registered with OpenSRS and DNS zone configured." `cert_ok`
            // is seta's own cert probe; we don't use it (we run our own
            // client-side cert probe per hostname).
            let configured = status.first_configured_at.is_some();
            if status.dns_ok && configured {
                ProbeOutcome {
                    state: ProbeState::Ok,
                    detail: None,
                    is_network_error: false,
                }
            } else if !configured {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some("Registering domain".into()),
                    is_network_error: false,
                }
            } else {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some("Setting up DNS".into()),
                    is_network_error: false,
                }
            }
        }
        Err(e) => {
            // SetaError::Http carries reqwest::Error (transport); SetaError::Io
            // is also transport-flavored. Other variants (Identity, Api, Parse)
            // are not network errors.
            let is_net = matches!(
                &e,
                crate::domain::seta::client::SetaError::Http(_)
                    | crate::domain::seta::client::SetaError::Io(_)
            );
            ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some("Cannot reach moss right now".into()),
                is_network_error: is_net,
            }
        }
    }
}

/// Where a purchased domain's `www` points once the CDN serves it.
const CDN_HOST: &str = "sites.mosspub.com";

/// The addresses the CDN host resolves to right now. Resolved fresh rather
/// than hard-coded, because the edge's addresses are the CDN's to change; an
/// empty list (lookup failed) leaves the VPS address as the only expectation.
pub async fn cdn_addresses() -> Vec<IpAddr> {
    match tokio::time::timeout(PROBE_TIMEOUT, tokio::net::lookup_host(format!("{CDN_HOST}:443"))).await {
        Ok(Ok(addrs)) => addrs.map(|sa| sa.ip()).collect(),
        _ => Vec::new(),
    }
}

/// What `host` may resolve to and still point here: the VPS for any host,
/// plus the CDN's addresses for a `www.` host, whose CNAME to the CDN is the
/// intended state once it is active. The apex never gains the CDN addresses.
pub fn expected_ips_for(host: &str, vps: &[IpAddr], cdn: Vec<IpAddr>) -> Vec<IpAddr> {
    let mut ips = vps.to_vec();
    if host.starts_with("www.") {
        ips.extend(cdn);
    }
    ips
}

/// One resolver's answer, reduced to whether it supports `expected` — the
/// vote [`crate::domain::verdict::resolver_consensus`] folds into a verdict.
/// Kept local (not the shared `ProbeVerdict`) because a single resolver vote
/// is not itself a probe outcome; only the fold of all of them is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResolverVote {
    /// Resolved to (at least one of) the expected IPs.
    Agree,
    /// Resolved successfully, to something else entirely — a real answer,
    /// just not the one expected.
    Disagree,
    /// Could not be asked (transport failure), or answered with nothing at
    /// all. Casts no vote either way: an empty-but-successful answer is
    /// ambiguous (not-yet-propagated looks identical to "nothing here"), and
    /// treating it as a `Disagree` would read ordinary propagation lag as a
    /// contradiction.
    NoAnswer,
}

/// Probe public DNS. Asks each of three public resolvers AND the system
/// resolver for an A record on `host`, counts matches against `expected`.
///
/// Returns `Ok` when ALL queried sources agree. `Checking` with `n of m`
/// detail when partial. The session promotes long-Checking to Warn and
/// Failed; never returned directly here.
///
/// On corporate firewalls that block port 53 outbound, the three public
/// resolver queries fail; the system resolver still works and the user
/// sees an actionable detail. Without the system fallback, the panel
/// would be stuck at "0 of 3 seen" with no clue.
///
/// We allocate a fresh resolver per probe per tick. Pooling them would
/// complicate cancellation on runtime shutdown; resolver+config allocation
/// is cheap.
pub async fn probe_dns_public(host: &str, expected: &[IpAddr]) -> ProbeOutcome {
    use hickory_resolver::config::{NameServerConfig, ResolverConfig, ResolverOpts};
    use hickory_resolver::net::runtime::TokioRuntimeProvider;
    use hickory_resolver::TokioResolver;

    if expected.is_empty() {
        return ProbeOutcome {
            state: ProbeState::Checking,
            detail: Some("No expected IP configured".into()),
            is_network_error: false,
        };
    }

    let mut futs = Vec::with_capacity(PUBLIC_RESOLVERS.len());
    for &resolver_ip in PUBLIC_RESOLVERS {
        let host = host.to_string();
        let expected = expected.to_vec();
        futs.push(async move {
            let cfg = ResolverConfig::from_parts(
                None,
                vec![],
                vec![NameServerConfig::udp_and_tcp(resolver_ip)],
            );
            let mut opts = ResolverOpts::default();
            opts.cache_size = 0;
            opts.timeout = PROBE_TIMEOUT;
            // `build()` is fallible only because hickory constructs a TLS config
            // for encrypted transports (DoT/DoH/DoQ) — a branch compiled out here,
            // since moss enables only hickory-resolver's `tokio` feature. So this
            // arm is unreachable in this build. Log it rather than fold it into
            // `NoAnswer` silently: if a future feature change makes it reachable,
            // a resolver fault must not be indistinguishable from a DNS answer.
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
                        "probe_dns_public: DNS resolver construction failed for {resolver_ip}: {e}"
                    );
                    return ResolverVote::NoAnswer;
                }
            };
            match resolver.lookup_ip(&host).await {
                Ok(lookup) => {
                    let ips: Vec<_> = lookup.iter().collect();
                    if ips.is_empty() {
                        ResolverVote::NoAnswer
                    } else if ips.iter().any(|ip| expected.contains(ip)) {
                        ResolverVote::Agree
                    } else {
                        ResolverVote::Disagree
                    }
                }
                Err(_) => ResolverVote::NoAnswer,
            }
        });
    }
    let public_votes: Vec<ResolverVote> = futures::future::join_all(futs).await;

    // System resolver query — what the user's browser will see. Hits
    // getaddrinfo with the OS's NXDOMAIN cache. If the OS has cached
    // negatives (macOS does for ~5 min), this can lag the public resolvers;
    // detail string makes that explicit.
    let system_vote = match tokio::time::timeout(
        PROBE_TIMEOUT,
        tokio::net::lookup_host(format!("{}:443", host)),
    )
    .await
    {
        Ok(Ok(addrs)) => {
            let ips: Vec<_> = addrs.map(|sa| sa.ip()).collect();
            if ips.is_empty() {
                ResolverVote::NoAnswer
            } else if ips.iter().any(|ip| expected.contains(ip)) {
                ResolverVote::Agree
            } else {
                ResolverVote::Disagree
            }
        }
        _ => ResolverVote::NoAnswer,
    };

    // `public_seen`/`system_match` drive the SAME Ok/Checking gate and detail
    // string as before this refinement — only `is_network_error`, below,
    // changes. Counting `Agree` votes here is byte-identical to the old
    // bool-per-resolver count, so the settled-vs-still-checking behavior this
    // probe has always had is untouched.
    let public_seen = public_votes.iter().filter(|v| **v == ResolverVote::Agree).count();
    let public_total = public_votes.len();
    let system_match = system_vote == ResolverVote::Agree;
    let all_agree = public_seen == public_total && system_match;

    let detail = if !system_match && public_seen == public_total {
        format!(
            "{}/{} public resolvers see this host (your network does not yet, usually clears in a few minutes)",
            public_seen, public_total
        )
    } else if system_match && public_seen < public_total {
        format!(
            "{}/{} public resolvers see this host (your network: yes)",
            public_seen, public_total
        )
    } else if all_agree {
        format!("All {} resolvers see this host", public_total + 1)
    } else {
        format!(
            "{}/{} public resolvers see this host (your network: no)",
            public_seen, public_total
        )
    };

    // The scattered "is this a network error" check this replaced was
    // `public_seen == 0 && !system_match` — true whenever nobody CONFIRMED
    // the expected IP, which reads "every resolver actively answered with a
    // DIFFERENT real IP" (a genuine misconfiguration) exactly the same as
    // "every resolver could not be reached" (a real outage). Folding the
    // votes through the shared consensus (`crate::domain::verdict`) instead
    // makes the two distinguishable: a real disagreement is evidence, not a
    // network error, so it must not inflate the "No internet" streak.
    let disagree = public_votes.iter().filter(|v| **v == ResolverVote::Disagree).count()
        + usize::from(system_vote == ResolverVote::Disagree);
    let agree = public_seen + usize::from(system_match);
    let is_network_error = crate::domain::verdict::resolver_consensus(agree, disagree)
        == crate::domain::verdict::ProbeVerdict::Inconclusive;

    if all_agree {
        ProbeOutcome {
            state: ProbeState::Ok,
            detail: Some(detail),
            is_network_error: false,
        }
    } else {
        ProbeOutcome {
            state: ProbeState::Checking,
            detail: Some(detail),
            is_network_error,
        }
    }
}

/// Probe TLS cert. HTTPS HEAD via reqwest with the system trust store. If
/// the request succeeds, reqwest verified:
///   1. the certificate chain is valid back to system roots, and
///   2. the cert's SAN matches the URL host
/// — which is exactly what user browsers check. We don't need custom
/// verification.
///
/// "Cert not issued yet" produces a TLS handshake failure (Caddy returns
/// no cert for unknown SNI). We classify this as `Checking` with detail
/// "Certificate not yet issued" and `is_network_error: false`: the user's
/// network is fine, our cert just isn't ready. This is critical for the
/// network-error streak detection: cert-still-issuing must not register as
/// "no internet."
pub async fn probe_cert(host: &str) -> ProbeOutcome {
    let client = match crate::system::proxy_reqwest::client_builder()
        .timeout(PROBE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        // Match the browser/system proxy per request so this probe reaches the
        // (Cloudflare-fronted) host through the user's proxy behind the GFW,
        // instead of a reset direct connection. See system::proxy.
        .proxy(crate::system::proxy_reqwest::system_proxy())
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some(format!("Client init failed: {}", short(&e.to_string()))),
                is_network_error: false,
            };
        }
    };

    let url = format!("https://{}/", host);
    match client.head(&url).send().await {
        Ok(_) => ProbeOutcome {
            state: ProbeState::Ok,
            detail: Some("Certificate accepted".into()),
            is_network_error: false,
        },
        Err(e) => {
            // Three categories:
            //   - Connect failure (no route, refused, DNS): network error.
            //   - Timeout: ambiguous; treat as network error (typically
            //     reflects connectivity, not a cert problem).
            //   - Anything else (TLS handshake failure being the common
            //     case before Caddy issues the cert): NOT a network error.
            //     The user's network is fine; the cert just isn't ready.
            if e.is_connect() {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some(format!("Cannot reach {}", host)),
                    is_network_error: true,
                }
            } else if e.is_timeout() {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some("Connection timed out".into()),
                    is_network_error: true,
                }
            } else {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some("Certificate not yet issued".into()),
                    is_network_error: false,
                }
            }
        }
    }
}

/// Probe site reachability. HEAD request to `https://{host}/` with redirects
/// disabled.
pub enum ReachableExpectation {
    /// Canonical host: serve the site directly. Any 2xx is `Ok`.
    Reachable2xx,
    /// Non-canonical apex of a purchased domain: must redirect to canonical.
    /// Accepts 301 OR 308 (Caddy's redirect codes vary).
    RedirectTo { canonical: String },
}

pub async fn probe_reachable(host: &str, expect: ReachableExpectation) -> ProbeOutcome {
    let client = match crate::system::proxy_reqwest::client_builder()
        .timeout(PROBE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        // Match the browser/system proxy per request (see system::proxy) so
        // reachability is judged over the same path the user's browser uses.
        .proxy(crate::system::proxy_reqwest::system_proxy())
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some(format!("Client init failed: {}", short(&e.to_string()))),
                is_network_error: false,
            };
        }
    };

    let url = format!("https://{}/", host);
    let resp = match client.head(&url).send().await {
        Ok(r) => r,
        Err(e) => {
            return ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some(format!("Request failed: {}", short(&e.to_string()))),
                is_network_error: e.is_connect() || e.is_timeout(),
            };
        }
    };

    let status = resp.status();
    match expect {
        ReachableExpectation::Reachable2xx => {
            if status.is_success() {
                ProbeOutcome {
                    state: ProbeState::Ok,
                    detail: Some(format!("HTTP {}", status.as_u16())),
                    is_network_error: false,
                }
            } else {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some(format!("HTTP {} (waiting for 2xx)", status.as_u16())),
                    is_network_error: false,
                }
            }
        }
        ReachableExpectation::RedirectTo { canonical } => {
            if !status.is_redirection() {
                return ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some(format!(
                        "HTTP {} (waiting for redirect)",
                        status.as_u16()
                    )),
                    is_network_error: false,
                };
            }
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            if location_matches(location, &canonical) {
                ProbeOutcome {
                    state: ProbeState::Ok,
                    detail: Some(format!("Redirects to {}", canonical)),
                    is_network_error: false,
                }
            } else {
                ProbeOutcome {
                    state: ProbeState::Checking,
                    detail: Some(format!(
                        "Redirects to {} (expected {})",
                        location, canonical
                    )),
                    is_network_error: false,
                }
            }
        }
    }
}

fn location_matches(location: &str, canonical: &str) -> bool {
    let normalized = location
        .trim()
        .trim_end_matches('/')
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    normalized == canonical
}

/// Truncate an error message to keep state.toml readable.
fn short(msg: &str) -> String {
    msg.lines().next().unwrap_or("").chars().take(100).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn www_may_resolve_to_the_cdn_but_the_apex_may_not() {
        let vps: Vec<IpAddr> = vec!["45.76.13.224".parse().unwrap()];
        let cdn: Vec<IpAddr> = vec!["192.0.2.25".parse().unwrap()];
        let www = expected_ips_for("www.blakesnotebook.example", &vps, cdn.clone());
        assert!(www.contains(&cdn[0]) && www.contains(&vps[0]));
        assert_eq!(expected_ips_for("blakesnotebook.example", &vps, cdn), vps);
    }

    #[test]
    fn location_match_exact() {
        assert!(location_matches("https://www.mira-vale.example/", "www.mira-vale.example"));
        assert!(location_matches("https://www.mira-vale.example", "www.mira-vale.example"));
        assert!(location_matches("http://www.mira-vale.example/", "www.mira-vale.example"));
    }

    #[test]
    fn location_match_rejects_different_host() {
        assert!(!location_matches("https://other.com/", "www.mira-vale.example"));
    }

    #[test]
    fn short_truncates() {
        let long = "first line\nsecond line".to_string() + &"x".repeat(200);
        assert_eq!(short(&long), "first line");
        let very_long = "x".repeat(200);
        assert_eq!(short(&very_long).len(), 100);
    }
}
