//! Tests for the record comparator and its two observers.
//!
//! `records_satisfied_by` carries the coverage, because it is the code that
//! runs: `dns_records_match` is a thin zone-shaped caller over it, so its own
//! tests here are only the ones about the *adapter* — that a zone's
//! `subdomain`/trailing-dot spelling reaches the comparator intact. The
//! per-case matrix (missing, mismatched, case-insensitivity, empties) lives
//! against the comparator, one level down, rather than being run twice.

use super::*;
use crate::domain::seta::dns::DnsZoneRecord;
use crate::plugins::types::DnsRecord as PluginDnsRecord;

fn make_zone(records: Vec<DnsZoneRecord>) -> DnsZoneResponse {
    DnsZoneResponse {
        domain: "example.com".to_string(),
        records,
    }
}

fn zone_rec(record_type: &str, subdomain: &str, value: &str) -> DnsZoneRecord {
    DnsZoneRecord {
        record_type: record_type.to_string(),
        subdomain: subdomain.to_string(),
        value: value.to_string(),
        priority: None,
    }
}

fn rec(record_type: &str, name: &str, value: &str) -> DnsRecord {
    DnsRecord {
        record_type: record_type.to_string(),
        name: name.to_string(),
        value: value.to_string(),
        ttl: Some(3600),
    }
}

// ============================================================================
// generate_dns_records — plugins supply the records; moss only fills in TTL
// ============================================================================

#[test]
fn test_generate_dns_records_from_plugin() {
    // Plugin provides records directly (e.g., GitHub Pages)
    let target = DnsTarget {
        records: vec![
            PluginDnsRecord {
                record_type: "A".to_string(),
                name: "@".to_string(),
                value: "185.199.108.153".to_string(),
                ttl: None,
            },
            PluginDnsRecord {
                record_type: "A".to_string(),
                name: "@".to_string(),
                value: "185.199.109.153".to_string(),
                ttl: Some(7200),
            },
            PluginDnsRecord {
                record_type: "CNAME".to_string(),
                name: "www".to_string(),
                value: "user.github.io".to_string(),
                ttl: None,
            },
        ],
    };

    let records = generate_dns_records("example.com", &target, "github-pages");

    assert_eq!(records.len(), 3);

    let a_records: Vec<_> = records.iter().filter(|r| r.record_type == "A").collect();
    assert_eq!(a_records.len(), 2);
    // Unspecified TTL takes moss's default; a plugin's explicit TTL survives.
    assert_eq!(a_records[0].ttl, Some(DEFAULT_TTL));
    assert_eq!(a_records[1].ttl, Some(7200));

    let cname_records: Vec<_> = records.iter().filter(|r| r.record_type == "CNAME").collect();
    assert_eq!(cname_records.len(), 1);
    assert_eq!(cname_records[0].name, "www");
    assert_eq!(cname_records[0].value, "user.github.io");
    assert_eq!(cname_records[0].ttl, Some(DEFAULT_TTL));
}

#[test]
fn test_empty_records() {
    let target = DnsTarget { records: vec![] };
    let records = generate_dns_records("example.com", &target, "custom");
    assert!(records.is_empty());
}

// ============================================================================
// records_satisfied_by — the comparator
//
// The valuable cases are the three the ledger renders differently: a record
// that is simply not there yet, a record whose slot is answered by something
// else (which is the only case that can say "points somewhere else"), and a
// partially-transcribed multi-record set, which must NOT read as the second.
// ============================================================================

#[test]
fn every_expected_record_present_is_found() {
    let expected = vec![
        rec("A", "@", "45.76.13.224"),
        rec("CNAME", "www", "sites.mosspub.com"),
    ];
    let observed = expected.clone();

    let verdicts = records_satisfied_by(&expected, &observed);

    assert_eq!(verdicts.len(), 2);
    assert!(verdicts.iter().all(RecordVerdict::is_found));
}

#[test]
fn extra_records_in_the_zone_are_ignored() {
    // A user's zone is full of MX, SPF and DKIM. None of it is moss's
    // business: the check is containment, not equality.
    let expected = vec![rec("A", "@", "45.76.13.224")];
    let observed = vec![
        rec("A", "@", "45.76.13.224"),
        rec("MX", "@", "mail.example.com"),
        rec("TXT", "@", "v=spf1 include:example.com ~all"),
    ];

    assert!(records_satisfied_by(&expected, &observed)
        .iter()
        .all(RecordVerdict::is_found));
}

#[test]
fn a_record_with_nothing_in_its_slot_is_missing_not_mismatched() {
    // Nothing answers at `www` yet. The user has not got there — the domain
    // is not pointed at the wrong place, so nothing may say so.
    let expected = vec![
        rec("A", "@", "45.76.13.224"),
        rec("CNAME", "www", "sites.mosspub.com"),
    ];
    let observed = vec![rec("A", "@", "45.76.13.224")];

    let verdicts = records_satisfied_by(&expected, &observed);

    assert!(verdicts[0].is_found());
    assert_eq!(
        verdicts[1],
        RecordVerdict::Missing {
            expected: rec("CNAME", "www", "sites.mosspub.com")
        }
    );
}

#[test]
fn a_slot_answered_by_something_else_carries_what_it_actually_resolves_to() {
    // This is the case the ledger's active step prints verbatim:
    // "resolves to 203.0.113.9, expected 45.76.13.224". Discarding `actual`
    // here would reduce that line to "waiting for DNS".
    let expected = vec![rec("A", "@", "45.76.13.224")];
    let observed = vec![rec("A", "@", "203.0.113.9")];

    let verdicts = records_satisfied_by(&expected, &observed);

    assert_eq!(
        verdicts[0],
        RecordVerdict::Mismatched {
            expected: rec("A", "@", "45.76.13.224"),
            actual: vec!["203.0.113.9".to_string()],
        }
    );
}

#[test]
fn a_half_transcribed_record_set_reads_as_incomplete_not_as_wrong() {
    // GitHub Pages wants four apex A records. Two are in. The other two are
    // Missing — NOT Mismatched against their own siblings, which would tell a
    // user mid-paste that their domain points somewhere else.
    let expected = vec![
        rec("A", "@", "185.199.108.153"),
        rec("A", "@", "185.199.109.153"),
        rec("A", "@", "185.199.110.153"),
        rec("A", "@", "185.199.111.153"),
    ];
    let observed = vec![
        rec("A", "@", "185.199.108.153"),
        rec("A", "@", "185.199.109.153"),
    ];

    let verdicts = records_satisfied_by(&expected, &observed);

    assert_eq!(verdicts.iter().filter(|v| v.is_found()).count(), 2);
    assert!(
        verdicts.iter().all(|v| v.is_found()
            || matches!(v, RecordVerdict::Missing { .. })),
        "a partially pasted set must never report a mismatch: {verdicts:?}"
    );
}

#[test]
fn a_wrong_apex_beside_a_right_one_still_reports_the_stray_value() {
    // The user added moss's A record but left an old one in place. Two answers
    // in the slot, one claimed, one not — and the unclaimed one is the news.
    let expected = vec![
        rec("A", "@", "185.199.108.153"),
        rec("A", "@", "185.199.109.153"),
    ];
    let observed = vec![
        rec("A", "@", "185.199.108.153"),
        rec("A", "@", "203.0.113.9"),
    ];

    let verdicts = records_satisfied_by(&expected, &observed);

    assert!(verdicts[0].is_found());
    assert_eq!(
        verdicts[1],
        RecordVerdict::Mismatched {
            expected: rec("A", "@", "185.199.109.153"),
            actual: vec!["203.0.113.9".to_string()],
        }
    );
}

#[test]
fn cname_and_a_at_the_same_name_are_different_slots() {
    // An A record at `www` does not satisfy a CNAME at `www`, and must not be
    // reported as the CNAME resolving to an IP.
    let expected = vec![rec("CNAME", "www", "sites.mosspub.com")];
    let observed = vec![rec("A", "www", "45.76.13.224")];

    assert_eq!(
        records_satisfied_by(&expected, &observed)[0],
        RecordVerdict::Missing {
            expected: rec("CNAME", "www", "sites.mosspub.com")
        }
    );
}

#[test]
fn type_and_value_comparison_ignores_case_and_trailing_dots() {
    // RFC 4343 for case; a zone file writes `user.github.io.` for what a
    // plugin calls `user.github.io`.
    let expected = vec![rec("CNAME", "www", "user.github.io")];
    let observed = vec![rec("cname", "www", "User.GitHub.IO.")];

    assert!(records_satisfied_by(&expected, &observed)[0].is_found());
}

#[test]
fn expecting_nothing_is_vacuously_satisfied() {
    assert!(records_satisfied_by(&[], &[rec("A", "@", "1.2.3.4")]).is_empty());
}

#[test]
fn an_empty_world_makes_every_record_missing() {
    let expected = vec![rec("A", "@", "45.76.13.224")];
    let verdicts = records_satisfied_by(&expected, &[]);
    assert!(matches!(verdicts[0], RecordVerdict::Missing { .. }));
}

// ============================================================================
// mark_unreachable — "could not check" must never read as "missing"
//
// A resolver that could not be reached and a resolver that was reached and
// answered "nothing here" produce the identical `Missing` verdict out of
// `records_satisfied_by`, because that function only ever sees what actually
// came back. `mark_unreachable` is where the caller's knowledge of which
// slots it never got an answer from rejoins the comparator's output.
// ============================================================================

#[test]
fn an_unreachable_slot_becomes_inconclusive_not_missing() {
    let expected = vec![rec("A", "@", "45.76.13.224")];
    let verdicts = records_satisfied_by(&expected, &[]);
    assert_eq!(verdicts[0], RecordVerdict::Missing { expected: expected[0].clone() });

    let overlaid = mark_unreachable(verdicts, &[("@".to_string(), "A".to_string())]);
    assert_eq!(
        overlaid[0],
        RecordVerdict::Inconclusive { expected: expected[0].clone() },
        "a resolver that could not be asked must not read as a confirmed absence"
    );
}

#[test]
fn a_missing_slot_that_was_actually_reachable_stays_missing() {
    // The resolver answered "nothing here" — that IS information (mid-setup),
    // not a failure to check, so it must not be swept into Inconclusive just
    // because some OTHER slot in the same probe was unreachable.
    let expected = vec![rec("A", "@", "45.76.13.224"), rec("CNAME", "www", "sites.mosspub.com")];
    let verdicts = records_satisfied_by(&expected, &[]);
    let overlaid = mark_unreachable(verdicts, &[("www".to_string(), "CNAME".to_string())]);

    assert_eq!(overlaid[0], RecordVerdict::Missing { expected: expected[0].clone() });
    assert_eq!(overlaid[1], RecordVerdict::Inconclusive { expected: expected[1].clone() });
}

#[test]
fn found_and_mismatched_verdicts_are_never_overlaid() {
    // Both came from a real answer — there is nothing to demote, even if the
    // caller (wrongly) named this slot as unreachable.
    let expected = vec![rec("A", "@", "45.76.13.224")];
    let observed = vec![rec("A", "@", "45.76.13.224")];
    let found = records_satisfied_by(&expected, &observed);
    let overlaid = mark_unreachable(found.clone(), &[("@".to_string(), "A".to_string())]);
    assert_eq!(overlaid, found);

    let mismatched_expected = vec![rec("A", "@", "45.76.13.224")];
    let mismatched_observed = vec![rec("A", "@", "203.0.113.9")];
    let mismatched = records_satisfied_by(&mismatched_expected, &mismatched_observed);
    let overlaid = mark_unreachable(mismatched.clone(), &[("@".to_string(), "A".to_string())]);
    assert_eq!(overlaid, mismatched);
}

#[test]
fn unreachable_slot_matching_ignores_case_and_trailing_dots() {
    let expected = vec![rec("cname", "WWW.", "sites.mosspub.com")];
    let verdicts = records_satisfied_by(&expected, &[]);
    let overlaid = mark_unreachable(verdicts, &[("www".to_string(), "CNAME".to_string())]);
    assert!(matches!(overlaid[0], RecordVerdict::Inconclusive { .. }));
}

// ============================================================================
// dns_records_match — the zone observer
//
// Only the adapter is tested here: that a `DnsZoneResponse`'s `subdomain`
// field and trailing-dot spelling reach the comparator intact. Everything
// else is the comparator's, above.
// ============================================================================

#[test]
fn zone_records_reach_the_comparator_under_their_subdomain_name() {
    let zone = make_zone(vec![
        zone_rec("A", "@", "185.199.108.153"),
        zone_rec("CNAME", "www", "user.github.io"),
    ]);
    let expected = vec![
        rec("A", "@", "185.199.108.153"),
        rec("CNAME", "www", "user.github.io"),
    ];
    assert!(dns_records_match(&zone, &expected));

    // And a zone missing one of them does not match.
    let short = make_zone(vec![zone_rec("A", "@", "185.199.108.153")]);
    assert!(!dns_records_match(&short, &expected));
}

#[test]
fn zone_trailing_dots_do_not_defeat_the_match() {
    let zone = make_zone(vec![zone_rec("CNAME", "www", "user.github.io.")]);
    assert!(dns_records_match(&zone, &[rec("CNAME", "www", "user.github.io")]));
}
