//! Is this domain set up, and is it answering?
//!
//! The probe is the instructions read backwards. moss already holds the answer
//! key — the `DnsTarget` it renders as "add these records" is exactly what the
//! zone should resolve to — so verification is the same structure, checked
//! instead of displayed:
//!
//! ```text
//! resolve(host) ⊇ DnsTarget.records   →  pointing at the right place
//! GET https://host succeeds           →  answering, with a valid cert
//! ```
//!
//! Both halves run **here, in the desktop**, and that is a deliberate choice
//! rather than an accident of where the code landed. seta's own `dns_ok` asks
//! "is the A record one of the VPS IPs", which is origin-specific: aimed at a
//! perfectly healthy GitHub Pages domain it is false forever, and moss would
//! report "not reaching moss" about a site that is up. Checking against
//! whatever the deployer's own `DnsTarget` says removes the asymmetry, and it
//! is the reason the vocabulary is two words rather than a special third one
//! for third-party deployers. The only server-observed state left is
//! `cdn_status`, moss's own Cloudflare hostname — the one thing the desktop
//! genuinely cannot see.
//!
//! ## The known overclaim
//!
//! A successful HTTPS GET proves *a* valid certificate answered at that name.
//! It does **not** prove the right origin served it: a parked domain sitting
//! behind somebody else's TLS passes this check, and a wrong-origin answer is
//! `Answered`, never `CertificateRejected`, because nothing here inspects the
//! response body or headers for a marker that says "this is moss." Closing the
//! gap means comparing such a marker against the deployed generation, which is
//! deferred. Anyone reading `HttpsVerdict::Answered` deserves to know exactly
//! how much it claims.

use crate::domain::dns::{mark_unreachable, records_satisfied_by, RecordVerdict};
use crate::domain::connect::resolver;
use crate::domain::verdict::ProbeVerdict;
use crate::plugins::types::{DnsRecord, DnsTarget};
use moss_build::config::deployment::records_for;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::time::Duration;

/// How long to wait for the site to answer before calling it unreachable.
/// Generous next to the DNS timeout: a cold origin legitimately takes seconds.
const HTTPS_TIMEOUT: Duration = Duration::from_secs(10);

/// What happened when moss asked the domain for a page over HTTPS.
///
/// The split follows the same evidence rule as the DNS half
/// (`crate::domain::verdict`):
/// a certificate the trust store rejects is a real answer from the network,
/// wrong; a connection that never completed says nothing either way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HttpsVerdict {
    /// A 2xx, 3xx or 4xx answered over TLS from a certificate the trust store
    /// accepted. See the module doc for what this does and does not prove
    /// about WHICH origin answered.
    Answered { status: u16 },
    /// The TLS handshake completed the connection but the certificate itself
    /// was rejected — expired, wrong host, untrusted issuer. The network
    /// answered, and the answer is wrong: this is a contradiction, not a
    /// failure to check.
    CertificateRejected { reason: String },
    /// The origin answered but is failing (5xx). Says the server is having a
    /// bad moment, not that the domain is misconfigured — neither confirms
    /// nor contradicts.
    ServerError { status: u16 },
    /// Nothing answered — connection refused, reset, or it timed out.
    /// `reason` is diagnostic, not user-facing copy.
    Silent { reason: String },
    /// Not attempted, because DNS does not point here yet and a failed GET
    /// would say nothing the record verdicts have not already said.
    Skipped,
}

/// One observation of a domain, at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct DomainProbe {
    /// The host that was checked.
    pub host: String,
    /// The zone the records are added in. `None` when it could not be found
    /// out: then nothing was checked, and `records` is empty for that reason.
    pub zone: Option<String>,
    /// Per-record verdicts, in the order the deployer listed them. Their
    /// `expected` side, written for this host, is what the records table lists.
    pub records: Vec<RecordVerdict>,
    pub https: HttpsVerdict,
    /// Unix seconds. What the freshness stamp counts from.
    pub checked_at: i64,
}

impl DomainProbe {
    /// Every expected record is in place.
    pub fn records_complete(&self) -> bool {
        self.zone.is_some() && self.records.iter().all(RecordVerdict::is_found)
    }

    /// Something answers where it should not — as opposed to nothing
    /// answering yet. This is the only condition that may say "points
    /// somewhere else", and the warn state is gated on it.
    pub fn points_elsewhere(&self) -> bool {
        self.records
            .iter()
            .any(|v| matches!(v, RecordVerdict::Mismatched { .. }))
    }

    /// The floor: DNS is right and the site answers over HTTPS. This is
    /// `Connected`, and it is a complete, correct setup on its own.
    pub fn is_connected(&self) -> bool {
        self.records_complete() && matches!(self.https, HttpsVerdict::Answered { .. })
    }

    /// This reading, folded into the shared three-outcome vocabulary (see
    /// `crate::domain::verdict`). Only `Contradicted` may ever overturn a
    /// persisted good verdict; everything short of real evidence — a "points
    /// elsewhere" DNS record, or a certificate the trust store rejected —
    /// reads as `Inconclusive` from the standpoint of "does this beat what
    /// moss already recorded." A domain still mid-setup (never yet confirmed)
    /// is not affected: nothing here rewrites a verdict that does not exist
    /// yet, which is why the setup ledger's own `Missing`-driven progress
    /// display is untouched by this method existing.
    ///
    /// `CertificateRejected` can only ever appear when every record is
    /// already `Found` — `probe()` skips the HTTPS leg entirely otherwise —
    /// so it is never reachable while `points_elsewhere()` is also true; the
    /// two checks below never compete for the same reading. A `ServerError`
    /// or `Silent` HTTPS reading falls through to `Inconclusive` like any
    /// other unsettled state: a struggling or unreachable server is not
    /// evidence the DOMAIN is wrong.
    pub fn verdict(&self) -> ProbeVerdict {
        if self.is_connected() {
            return ProbeVerdict::Confirmed;
        }
        if self.points_elsewhere() {
            return ProbeVerdict::Contradicted;
        }
        if matches!(self.https, HttpsVerdict::CertificateRejected { .. }) {
            return ProbeVerdict::Contradicted;
        }
        ProbeVerdict::Inconclusive
    }
}

/// Observe `host` against the records `target` says it should have.
///
/// Never fails: an unreachable resolver and an unreachable site are both
/// *observations*, and the caller (a poller behind a status row) has nothing
/// useful to do with an `Err` that it cannot do with a verdict.
pub async fn probe(host: &str, target: &DnsTarget) -> DomainProbe {
    let zone = resolver::zone_of(&crate::system::proxy_reqwest::client(), host).await;
    probe_in(zone, host, target, |zone, expected| async move {
        resolver::observe(&zone, &expected).await
    })
    .await
}

/// `probe` with the zone known and the lookups passed in.
async fn probe_in<F, Fut>(zone: Option<String>, host: &str, target: &DnsTarget, observe: F) -> DomainProbe
where
    F: FnOnce(String, Vec<DnsRecord>) -> Fut,
    Fut: std::future::Future<Output = resolver::Observation>,
{
    let Some(zone) = zone else {
        return DomainProbe {
            host: host.to_string(),
            zone: None,
            records: Vec::new(),
            https: HttpsVerdict::Skipped,
            checked_at: crate::domain::unix_now(),
        };
    };
    let expected = records_for(&target.records, &host.to_ascii_lowercase(), &zone);
    let observation = observe(zone.clone(), expected.clone()).await;
    let mut records = mark_unreachable(
        records_satisfied_by(&expected, &observation.records),
        &observation.unreachable,
    );
    let on_cdn = cdn_fronted_names(&records, &zone).await;
    records = accept_cdn_cnames(records, &zone, &on_cdn);

    // Asking for the page before DNS points here would only ever produce a
    // failure that the record verdicts already explain, and it costs a
    // ten-second timeout to learn nothing.
    let https = if records.iter().all(RecordVerdict::is_found) {
        check_https(host).await
    } else {
        HttpsVerdict::Skipped
    };

    DomainProbe {
        host: host.to_string(),
        zone: Some(zone),
        records,
        https,
        checked_at: crate::domain::unix_now(),
    }
}

/// Where a purchased domain's `www` points once the CDN serves it: the
/// Cloudflare-for-SaaS fallback origin. A CNAME here is the intended state,
/// not a stray record.
const CDN_CNAME_TARGET: &str = "sites.mosspub.com";

/// Names (as `fqdn_for` spells them) that an unsatisfied `A` record would be
/// looked up at and that CNAME to the CDN instead. One CNAME lookup per
/// unsatisfied `A` slot; a failed lookup just leaves the verdict as it was.
async fn cdn_fronted_names(verdicts: &[RecordVerdict], zone: &str) -> Vec<String> {
    let client = crate::system::proxy_reqwest::client();
    let mut found = Vec::new();
    for v in verdicts {
        let exp = v.expected();
        if v.is_found() || !exp.record_type.eq_ignore_ascii_case("A") {
            continue;
        }
        let fqdn = resolver::fqdn_for(&exp.name, zone);
        if found.contains(&fqdn) {
            continue;
        }
        if let Ok(targets) = resolver::resolve_with(&client, &fqdn, resolver::RecordType::Cname).await {
            if targets.iter().any(|t| t.trim_end_matches('.').eq_ignore_ascii_case(CDN_CNAME_TARGET)) {
                found.push(fqdn);
            }
        }
    }
    found
}

/// An `A` record that is not in the zone is satisfied when its name CNAMEs to
/// the CDN: an address cannot be asked of a name the zone aliases elsewhere.
fn accept_cdn_cnames(
    verdicts: Vec<RecordVerdict>,
    zone: &str,
    on_cdn: &[String],
) -> Vec<RecordVerdict> {
    verdicts
        .into_iter()
        .map(|v| {
            let exp = v.expected();
            let covered = !v.is_found()
                && exp.record_type.eq_ignore_ascii_case("A")
                && on_cdn.contains(&resolver::fqdn_for(&exp.name, zone));
            if covered {
                RecordVerdict::Found { expected: exp.clone() }
            } else {
                v
            }
        })
        .collect()
}

/// One GET, following redirects, over TLS.
///
/// A transport error is `CertificateRejected` only when [`is_certificate_rejection`]
/// positively identifies the TLS library's own certificate-error type
/// somewhere in the error's source chain. Everything else — a refused or
/// reset connection, a timeout, a redirect loop, a decode/body error, an
/// HTTP/2 protocol error, or any other shape this HTTP stack can produce —
/// is `Silent`: not evidence, because it was never positively identified as
/// one.
async fn check_https(host: &str) -> HttpsVerdict {
    let client = match crate::system::proxy_reqwest::client_builder().timeout(HTTPS_TIMEOUT).build() {
        Ok(c) => c,
        Err(e) => return HttpsVerdict::Silent { reason: e.to_string() },
    };
    match client.get(format!("https://{host}/")).send().await {
        Ok(resp) => {
            let status = resp.status();
            if status.is_server_error() {
                HttpsVerdict::ServerError { status: status.as_u16() }
            } else {
                HttpsVerdict::Answered { status: status.as_u16() }
            }
        }
        Err(e) => {
            if is_certificate_rejection(&e) {
                HttpsVerdict::CertificateRejected { reason: e.to_string() }
            } else {
                HttpsVerdict::Silent { reason: e.to_string() }
            }
        }
    }
}

/// Walk an error's source chain for the TLS library's own signal that the
/// certificate itself was rejected — `rustls::Error::InvalidCertificate`
/// (covers expired, not-valid-for-this-name, untrusted-issuer, and every
/// other reason rustls' verifier can refuse a certificate; reqwest's default
/// backend since 0.12, confirmed via `Cargo.lock`).
///
/// Takes `&(dyn Error + 'static)` rather than `&reqwest::Error` on purpose:
/// reqwest's error type has no public constructor, so a test cannot build one
/// with a scripted source chain. Any hand-built `impl Error` chain — see
/// `probe_tests.rs` — exercises the exact same code this function runs on a
/// real `reqwest::Error`, because `&reqwest::Error` coerces to this same
/// trait object at the one real call site, in `check_https`.
///
/// Deliberately narrow. A redirect loop (`is_redirect()`), a request/body
/// error, an HTTP/2 protocol error after a successful handshake, or any other
/// shape this HTTP stack can produce is NOT a certificate rejection merely
/// for failing to be `is_connect()`/`is_timeout()` — that inversion was the
/// bug this function replaces. Only a positive match counts; everything else
/// is the caller's `Silent`.
///
/// `rustls::Error` normally arrives wrapped inside a `std::io::Error`
/// (`tokio_rustls`'s handshake code does `io::Error::new(kind, rustls_err)`),
/// and — verified empirically, `probe_tests.rs` — `io::Error::source()` does
/// NOT delegate to `get_ref()`'s wrapped error. So this function walks BOTH
/// edges at every node: `.source()` (the normal chain) and, for an
/// `io::Error`, `.get_ref()` too (recursively — nothing here assumes there is
/// only one layer of `io::Error` between reqwest's own error and rustls').
/// Recursion depth is bounded by how many wrappers one HTTP stack nests
/// around a single real cause, a handful at most.
///
/// The downcast only works while this crate's direct `rustls` dependency and
/// the HTTP client's transitive one resolve to the same version — a split
/// would make `rustls::Error` two different types and stop the match
/// silently; `rustls_single_version_invariant_test.rs` in `crates/moss-desktop/tests/`
/// guards that.
fn is_certificate_rejection(err: &(dyn std::error::Error + 'static)) -> bool {
    if matches!(
        err.downcast_ref::<rustls::Error>(),
        Some(rustls::Error::InvalidCertificate(_))
    ) {
        return true;
    }
    if let Some(io_err) = err.downcast_ref::<std::io::Error>() {
        if let Some(inner) = io_err.get_ref() {
            if is_certificate_rejection(inner) {
                return true;
            }
        }
    }
    match err.source() {
        Some(next) => is_certificate_rejection(next),
        None => false,
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
