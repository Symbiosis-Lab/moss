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
