//! Tests for the probe's readings.
//!
//! The network legs belong to E2E, with DoH and the origin stubbed. What is
//! tested here is how a set of verdicts is read, because each of these
//! questions maps to a different word on the user's screen and getting one
//! wrong tells them something untrue about their own domain.

use super::*;
use crate::plugins::types::DnsRecord;

fn rec(record_type: &str, name: &str, value: &str) -> DnsRecord {
    DnsRecord {
        record_type: record_type.to_string(),
        name: name.to_string(),
        value: value.to_string(),
        ttl: None,
    }
}

fn probe_of(records: Vec<RecordVerdict>, https: HttpsVerdict) -> DomainProbe {
    DomainProbe {
        host: "example.com".to_string(),
        zone: Some("example.com".to_string()),
        records,
        https,
        checked_at: 0,
    }
}

#[test]
fn records_in_place_and_the_site_answering_is_connected() {
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Answered { status: 200 },
    );
    assert!(p.records_complete());
    assert!(p.is_connected());
    assert!(!p.points_elsewhere());
}

#[test]
fn records_in_place_but_nothing_answering_is_not_connected() {
    // This is `Not reachable`: the configuration is still right, the site is
    // not responding. Distinguishing it from a DNS change is the whole reason
    // the two halves are reported separately.
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Silent { reason: "connection refused".to_string() },
    );
    assert!(p.records_complete());
    assert!(!p.is_connected());
    assert!(!p.points_elsewhere());
}

#[test]
fn a_missing_record_is_not_a_domain_pointing_elsewhere() {
    // Nothing has been pasted yet. Nothing may warn.
    let p = probe_of(
        vec![RecordVerdict::Missing { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Skipped,
    );
    assert!(!p.records_complete());
    assert!(!p.points_elsewhere());
    assert!(!p.is_connected());
}

#[test]
fn a_mismatched_record_is_the_only_thing_that_may_warn() {
    let p = probe_of(
        vec![RecordVerdict::Mismatched {
            expected: rec("A", "@", "45.76.13.224"),
            actual: vec!["203.0.113.9".to_string()],
        }],
        HttpsVerdict::Skipped,
    );
    assert!(p.points_elsewhere());
    assert!(!p.is_connected());
}

#[test]
fn an_https_answer_that_is_not_200_still_counts_as_answering() {
    // A 301 to www, or a 404 on `/` from a site with no index, both prove a
    // certificate answered at this name — which is all this half claims.
    for status in [200u16, 301, 404] {
        let p = probe_of(
            vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
            HttpsVerdict::Answered { status },
        );
        assert!(p.is_connected(), "status {status} should read as answering");
    }
}

#[test]
fn a_partially_pasted_set_is_incomplete_without_warning() {
    // Two of GitHub Pages' four apex records. Incomplete, not wrong.
    let p = probe_of(
        vec![
            RecordVerdict::Found { expected: rec("A", "@", "185.199.108.153") },
            RecordVerdict::Found { expected: rec("A", "@", "185.199.109.153") },
            RecordVerdict::Missing { expected: rec("A", "@", "185.199.110.153") },
            RecordVerdict::Missing { expected: rec("A", "@", "185.199.111.153") },
        ],
        HttpsVerdict::Skipped,
    );
    assert!(!p.records_complete());
    assert!(!p.points_elsewhere());
}

#[test]
fn expecting_no_records_is_complete_but_not_connected_without_an_answer() {
    // Degenerate, but reachable: a deployer that supplies no DnsTarget must
    // not be reported as Connected purely because it asked for nothing.
    let p = probe_of(vec![], HttpsVerdict::Skipped);
    assert!(p.records_complete());
    assert!(!p.is_connected());
}

// ============================================================================
// verdict() — the three-outcome fold a persisted verdict is allowed to trust
// ============================================================================

#[test]
fn a_connected_reading_confirms() {
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Answered { status: 200 },
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Confirmed);
}

#[test]
fn a_mismatched_record_contradicts() {
    let p = probe_of(
        vec![RecordVerdict::Mismatched {
            expected: rec("A", "@", "45.76.13.224"),
            actual: vec!["203.0.113.9".to_string()],
        }],
        HttpsVerdict::Skipped,
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Contradicted);
}

#[test]
fn an_unreachable_resolver_reads_as_inconclusive_not_contradicted() {
    // This is the exact regression: `Inconclusive` must never fold into
    // `Contradicted` just because the domain is not `Connected` right now.
    let p = probe_of(
        vec![RecordVerdict::Inconclusive { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Skipped,
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Inconclusive);
}

#[test]
fn a_domain_still_mid_setup_is_inconclusive_for_verdict_purposes() {
    // Missing records are real progress information for the setup ledger, but
    // from the narrow standpoint of "does this beat a recorded verdict" a
    // domain that has never confirmed is indistinguishable from one moss
    // simply cannot say anything definite about yet.
    let p = probe_of(
        vec![RecordVerdict::Missing { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Skipped,
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Inconclusive);
}

// ============================================================================
// HTTPS is evidence too — a rejected certificate is a real answer; a
// struggling or unreachable server is not.
// ============================================================================

#[test]
fn an_expired_or_otherwise_rejected_certificate_contradicts() {
    // Records complete and correct, but the trust store rejects the cert the
    // host presents (expired, wrong host, untrusted issuer): the network
    // answered, and the answer is wrong.
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::CertificateRejected { reason: "certificate has expired".to_string() },
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Contradicted);
    assert!(!p.is_connected());
}

#[test]
fn a_5xx_is_inconclusive_not_a_reaffirmation_and_not_a_contradiction() {
    // The old `is_connected` read ANY status as answering, so a 5xx used to
    // count as Confirmed — re-affirming a good verdict, and (via
    // `ContradictionTracker::clear`) wiping out a pending contradiction on
    // the strength of a server that is simply failing right now. A struggling
    // origin says nothing about whether the DOMAIN is right.
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::ServerError { status: 503 },
    );
    assert!(!p.is_connected(), "a 5xx must not read as Connected");
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Inconclusive);
}

#[test]
fn a_silent_https_leg_stays_inconclusive() {
    let p = probe_of(
        vec![RecordVerdict::Found { expected: rec("A", "@", "45.76.13.224") }],
        HttpsVerdict::Silent { reason: "connection refused".to_string() },
    );
    assert_eq!(p.verdict(), crate::domain::verdict::ProbeVerdict::Inconclusive);
}

// ============================================================================
// check_https — the real network leg's error classification. A live TCP
// listener that never completes a TLS handshake gives us a REAL reqwest
// error without needing a certificate or a network connection to the outside
// world, mirroring `system::net_diagnosis`'s own local-listener tests.
// Neither scenario below ever reaches a TLS certificate, so both must read
// as `Silent` under `is_certificate_rejection` — no positive match, no
// rejection — the same outcome the old is_connect()/is_timeout() heuristic
// happened to reach here, for the opposite (and wrong, in general) reason.
// ============================================================================

#[tokio::test]
async fn a_refused_connection_reads_as_silent_not_certificate_rejected() {
    // Bind a port and immediately drop the listener so the port refuses the
    // next connection attempt.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    match check_https(&addr.to_string()).await {
        HttpsVerdict::Silent { .. } => {}
        other => panic!("a refused connection must read as Silent, got {other:?}"),
    }
}

#[tokio::test]
async fn a_connection_dropped_before_any_tls_reads_as_silent_like_a_reset() {
    // The connection succeeds at the TCP level but the peer drops it before
    // any TLS bytes are exchanged — reqwest's connector treats this the same
    // as a bare refusal (`is_connect()`), which is the RIGHT answer here: "a
    // reset... is inconclusive" is exactly what this reading must be, not a
    // rejected certificate that was never actually presented.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            drop(stream);
        }
    });

    let verdict = check_https(&addr.to_string()).await;
    handle.await.unwrap();
    assert!(
        matches!(verdict, HttpsVerdict::Silent { .. }),
        "a connection reset before any TLS negotiation must read as Silent (inconclusive), got {verdict:?}"
    );
}

// ============================================================================
// is_certificate_rejection — the positive classifier, as a pure function over
// hand-built error chains. reqwest's own error type has no public
// constructor (the reason this function takes `&(dyn Error + 'static)`
// rather than `&reqwest::Error` in the first place), so every case here is
// built from plain std types and this file's own tiny error helpers, and
// exercises the exact same code `check_https` runs on a real `reqwest::Error`
// — reference coercion to the trait object is the only thing that changes.
// ============================================================================

/// An error with no source of its own — the leaf of a hand-built chain.
#[derive(Debug)]
struct Opaque(&'static str);

impl std::fmt::Display for Opaque {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Opaque {}

/// An error whose `.source()` is another boxed error — for chains longer
/// than `io::Error` can express on its own (`io::Error::source()` does not
/// delegate to `get_ref()`; see `is_certificate_rejection`'s doc).
#[derive(Debug)]
struct Chained(Box<dyn std::error::Error + 'static>);

impl std::fmt::Display for Chained {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "chained: {}", self.0)
    }
}

impl std::error::Error for Chained {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

#[test]
fn an_error_with_no_certificate_anywhere_in_it_is_not_a_rejection() {
    assert!(!is_certificate_rejection(&Opaque("connection reset")));
}

#[test]
fn a_bare_io_error_with_a_string_cause_is_not_a_rejection() {
    let err = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused");
    assert!(!is_certificate_rejection(&err));
}

#[test]
fn a_certificate_error_wrapped_directly_in_an_io_error_is_positively_identified() {
    let cert_err = rustls::Error::InvalidCertificate(rustls::CertificateError::Expired);
    let io_err = std::io::Error::new(std::io::ErrorKind::InvalidData, cert_err);
    assert!(is_certificate_rejection(&io_err));
}

#[test]
fn every_named_certificate_error_reason_is_positively_identified() {
    for reason in [
        rustls::CertificateError::Expired,
        rustls::CertificateError::NotValidForName,
        rustls::CertificateError::UnknownIssuer,
    ] {
        let io_err = std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            rustls::Error::InvalidCertificate(reason.clone()),
        );
        assert!(is_certificate_rejection(&io_err), "{reason:?} must be identified");
    }
}

#[test]
fn a_non_certificate_rustls_error_is_not_a_rejection() {
    // Proves the match is specifically `InvalidCertificate`, not "any rustls
    // error whatsoever" — a rustls-level protocol error is real evidence of
    // SOMETHING, but not of a rejected certificate.
    let other = rustls::Error::General("boom".to_string());
    let io_err = std::io::Error::other(other);
    assert!(!is_certificate_rejection(&io_err));
}

#[test]
fn a_certificate_error_several_hops_down_a_mixed_chain_is_still_found() {
    // outer --source()--> middle --source()--> io::Error --get_ref()--> rustls
    // Neither edge alone reaches it; the walk has to follow both kinds.
    let cert_err = rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer);
    let inner_io = std::io::Error::new(std::io::ErrorKind::InvalidData, cert_err);
    let middle = Chained(Box::new(inner_io));
    let outer = Chained(Box::new(middle));
    assert!(is_certificate_rejection(&outer));
}

#[test]
fn a_redirect_loop_is_not_a_certificate_rejection() {
    // Stands in for a real `reqwest::Error` with `is_redirect() == true`
    // (reqwest's error type has no public constructor for a test to build
    // one directly) — the exact shape the old is_connect()/is_timeout()
    // heuristic mistook for a rejected certificate, because a redirect loop
    // is neither of those either.
    let err = Chained(Box::new(Opaque("too many redirects")));
    assert!(!is_certificate_rejection(&err));
}

#[test]
fn a_request_or_body_error_is_not_a_certificate_rejection() {
    let err = Chained(Box::new(Opaque("error reading response body")));
    assert!(!is_certificate_rejection(&err));
}

#[test]
fn an_http2_protocol_error_after_a_successful_handshake_is_not_a_certificate_rejection() {
    let err = Chained(Box::new(Opaque("http2 error: protocol error")));
    assert!(!is_certificate_rejection(&err));
}

#[tokio::test]
async fn a_name_inside_a_zone_is_checked_against_the_one_record_for_it() {
    let target = DnsTarget {
        records: vec![
            rec("A", "@", "185.199.108.153"),
            rec("A", "@", "185.199.109.153"),
            rec("A", "@", "185.199.110.153"),
            rec("A", "@", "185.199.111.153"),
            rec("CNAME", "www", "owner.github.io"),
        ],
    };
    let zone = Some("example.com".to_string());
    // Answering from elsewhere, so the page isn't asked for.
    let p = probe_in(zone, "Blog.Example.com", &target, |zone, expected| async move {
        assert_eq!(zone, "example.com");
        assert_eq!(expected, vec![rec("CNAME", "blog", "owner.github.io")]);
        resolver::Observation { records: vec![rec("CNAME", "blog", "old.example.net")], unreachable: vec![] }
    })
    .await;
    assert_eq!(
        p.records,
        vec![RecordVerdict::Mismatched {
            expected: rec("CNAME", "blog", "owner.github.io"),
            actual: vec!["old.example.net".to_string()],
        }]
    );
}

#[tokio::test]
async fn without_a_zone_nothing_is_checked_and_nothing_is_confirmed() {
    let target = DnsTarget { records: vec![rec("CNAME", "www", "owner.github.io")] };
    let mut p = probe_in(None, "blog.example.com", &target, |_, _| async { panic!("nothing to look up") }).await;
    assert_eq!((p.records.len(), &p.https), (0, &HttpsVerdict::Skipped));
    assert_eq!(p.verdict(), ProbeVerdict::Inconclusive);

    p.https = HttpsVerdict::Answered { status: 200 };
    assert_eq!(p.verdict(), ProbeVerdict::Inconclusive);
}

#[test]
fn a_www_cname_to_the_cdn_satisfies_the_deployers_a_record_but_the_apex_does_not_borrow_it() {
    let www = RecordVerdict::Mismatched {
        expected: rec("A", "www", "45.76.13.224"),
        actual: vec!["192.0.2.25".into(), "198.51.100.135".into()],
    };
    let apex = RecordVerdict::Mismatched {
        expected: rec("A", "@", "45.76.13.224"),
        actual: vec!["203.0.113.9".into()],
    };
    let out = accept_cdn_cnames(
        vec![www, apex.clone()],
        "blakesnotebook.example",
        &["www.blakesnotebook.example".to_string()],
    );
    assert!(out[0].is_found());
    assert_eq!(out[1], apex);
}
