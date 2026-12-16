//! Tests for the DoH resolver's pure parts.
//!
//! The network legs are not tested here — they are covered end-to-end with a
//! stubbed resolver at the E2E level. What is worth pinning down in a unit
//! test is the parsing, because every one of these cases is a way a correct
//! zone could be read as a broken one.

use super::*;

#[test]
fn a_txt_answer_is_unquoted_to_the_token_the_user_pasted() {
    // DoH returns TXT as quoted character-strings. Comparing the wire
    // spelling against the token moss displayed would never match.
    assert_eq!(
        unquote_txt("\"00000000-0000-4000-8000-000000000000\""),
        "00000000-0000-4000-8000-000000000000"
    );
}

#[test]
fn a_long_txt_answer_split_across_strings_is_rejoined() {
    // Anything over 255 bytes arrives as several concatenated strings. Read
    // naively that is a value with quotes and a space in the middle of it.
    assert_eq!(unquote_txt("\"abc\" \"def\""), "abcdef");
}

#[test]
fn an_unquoted_txt_answer_is_left_alone() {
    assert_eq!(unquote_txt("plain-token"), "plain-token");
}

#[test]
fn escaped_quotes_inside_a_txt_value_survive() {
    assert_eq!(unquote_txt("\"a\\\"b\""), "a\"b");
}

#[test]
fn the_apex_label_resolves_to_the_domain_itself() {
    assert_eq!(fqdn_for("@", "example.com"), "example.com");
    assert_eq!(fqdn_for("", "example.com"), "example.com");
}

#[test]
fn a_bare_label_is_qualified_under_the_domain() {
    assert_eq!(fqdn_for("www", "example.com"), "www.example.com");
    assert_eq!(
        fqdn_for("_acme-challenge.www", "example.com"),
        "_acme-challenge.www.example.com"
    );
}

#[test]
fn an_already_qualified_label_is_not_qualified_twice() {
    // This is the `www.example.com` trap the records table warns about, read
    // from the other end: moss must not produce
    // `www.example.com.example.com` when looking a record back up.
    assert_eq!(fqdn_for("www.example.com", "example.com"), "www.example.com");
    assert_eq!(fqdn_for("example.com", "example.com"), "example.com");
    assert_eq!(fqdn_for("WWW.Example.COM", "example.com"), "WWW.Example.COM");
}

#[test]
fn a_label_that_merely_resembles_the_domain_is_still_qualified() {
    // "notexample.com" ends with "example.com" as a *string* but not as a
    // label boundary, so it is a subdomain label like any other.
    assert_eq!(
        fqdn_for("notexample.com", "example.com"),
        "notexample.com.example.com"
    );
}

#[test]
fn record_types_round_trip_through_their_plugin_spelling() {
    for (spelling, rtype) in [
        ("A", RecordType::A),
        ("cname", RecordType::Cname),
        ("Txt", RecordType::Txt),
        ("NS", RecordType::Ns),
    ] {
        assert_eq!(parse_type(spelling), Some(rtype));
        assert_eq!(parse_type(rtype.as_str()), Some(rtype));
    }
    // A type moss has no opinion about is skipped rather than guessed at.
    assert_eq!(parse_type("MX"), None);
    assert_eq!(parse_type("AAAA"), None);
}

#[test]
fn the_wire_codes_are_the_ones_that_filter_a_doh_answer() {
    // An A lookup that traverses a CNAME returns both in the Answer array.
    // Getting these wrong reports the CNAME as an address.
    assert_eq!(RecordType::A.code(), 1);
    assert_eq!(RecordType::Ns.code(), 2);
    assert_eq!(RecordType::Cname.code(), 5);
    assert_eq!(RecordType::Txt.code(), 16);
}

fn at(name: &str, rtype: RecordType) -> DohAnswer {
    DohAnswer { name: name.to_string(), record_type: rtype.code(), data: String::new() }
}

/// `zone_of` against canned answers: `(asked, status, answer, authority)`. A
/// name not in the list gets no answer.
async fn zone(host: &str, canned: &[(&str, u16, &[(&str, RecordType)], &[(&str, RecordType)])]) -> Option<String> {
    let rows = |of: &[(&str, RecordType)]| of.iter().map(|(n, t)| at(n, *t)).collect();
    zone_by(host, |name| {
        let body = canned.iter().find(|c| c.0 == name).map(|(_, status, answer, authority)| DohResponse {
            status: *status,
            answer: rows(answer),
            authority: rows(authority),
        });
        async move { body }
    })
    .await
}

#[tokio::test]
async fn two_labels_are_their_own_zone_without_a_lookup() {
    assert_eq!(zone("example.com", &[]).await.as_deref(), Some("example.com"));
    assert_eq!(zone("WWW.Example.com.", &[]).await.as_deref(), Some("example.com"));
    assert_eq!(zone("www.com", &[]).await.as_deref(), Some("www.com"));
}

#[tokio::test]
async fn the_zone_of_a_longer_name_is_what_dns_says() {
    use RecordType::{Cname, Soa};
    let cases: &[(&str, &[(&str, u16, &[(&str, RecordType)], &[(&str, RecordType)])], Option<&str>)] = &[
        // A root of three labels, and a subdomain that is a zone of its own.
        ("example.co.uk", &[("example.co.uk", 0, &[("example.co.uk.", Soa)], &[])], Some("example.co.uk")),
        ("blog.example.com", &[("blog.example.com", 0, &[("blog.example.com", Soa)], &[])], Some("blog.example.com")),
        // Inside a zone, whether the name exists yet or not.
        ("blog.example.com", &[("blog.example.com", 0, &[], &[("example.com", Soa)])], Some("example.com")),
        ("blog.example.com", &[("blog.example.com", 3, &[], &[("Example.com.", Soa)])], Some("example.com")),
        // Past a CNAME, though the SOA beside it is a parent of the name.
        (
            "a.b.example.com",
            &[
                ("a.b.example.com", 0, &[("a.b.example.com.", Cname)], &[("example.com.", Soa)]),
                ("b.example.com", 0, &[("b.example.com.", Soa)], &[]),
            ],
            Some("b.example.com"),
        ),
        ("blog.example.com", &[("blog.example.com", 3, &[("blog.example.com", Cname)], &[("github.io", Soa)])], Some("example.com")),
        // Nobody has registered it, under a real ending and a made-up one.
        ("a.blog.example.com", &[("a.blog.example.com", 3, &[], &[("com", Soa)])], Some("example.com")),
        ("blog.example.nope", &[("blog.example.nope", 3, &[], &[(".", Soa)])], Some("example.nope")),
        // An SOA that isn't the name's, and no answer.
        ("blog.example.com", &[("blog.example.com", 0, &[], &[("ample.com", Soa)])], None),
        ("blog.example.com", &[], None),
    ];
    for (host, canned, expected) in cases {
        assert_eq!(zone(host, canned).await.as_deref(), *expected, "{host} {canned:?}");
    }
}
