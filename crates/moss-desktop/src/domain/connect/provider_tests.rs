//! Tests for provider discovery.
//!
//! The two network mechanisms are exercised end-to-end; what is pinned here is
//! the brand table, because it is the mechanism most likely to be wrong in a
//! way nothing else catches — a bad entry sends a user to a company they have
//! no account with, and it fails silently.

use super::*;

fn ns(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_recognised_nameserver_names_its_brand() {
    assert_eq!(
        brand_for(&ns(&["kate.ns.cloudflare.com", "rob.ns.cloudflare.com"])),
        Some("Cloudflare")
    );
    assert_eq!(
        brand_for(&ns(&["ns1.dreamhost.com", "ns2.dreamhost.com"])),
        Some("DreamHost")
    );
    assert_eq!(
        brand_for(&ns(&["ns53.domaincontrol.com"])),
        Some("GoDaddy")
    );
}

#[test]
fn matching_is_on_a_label_boundary_not_a_substring() {
    // The failure this guards against is silent and sends the user to the
    // wrong company's login screen.
    assert_eq!(brand_for(&ns(&["ns1.notcloudflare.com"])), None);
    assert_eq!(brand_for(&ns(&["cloudflare.com.evil.example"])), None);
}

#[test]
fn a_trailing_dot_and_upper_case_do_not_defeat_the_table() {
    // DoH hands back FQDNs with a trailing dot, and DNS is case-insensitive.
    assert_eq!(brand_for(&ns(&["NS1.DreamHost.COM."])), Some("DreamHost"));
}

#[test]
fn an_unknown_nameserver_names_nobody_rather_than_guessing() {
    assert_eq!(brand_for(&ns(&["ns1.some-tiny-host.example"])), None);
    assert_eq!(brand_for(&[]), None);
}

#[test]
fn the_suffix_itself_matches_as_well_as_a_subdomain_of_it() {
    assert_eq!(brand_for(&ns(&["porkbun.com"])), Some("Porkbun"));
    assert_eq!(brand_for(&ns(&["curitiba.ns.porkbun.com"])), Some("Porkbun"));
}

/// The table's entries must be registrable suffixes, not hostnames somebody
/// pasted out of a `dig` output. `ns1.cloudflare.com` as an entry would match
/// only that one nameserver and silently miss every other name in the fleet.
#[test]
fn every_entry_is_a_suffix_rather_than_a_specific_nameserver() {
    for (suffix, brand) in NAMESERVER_BRANDS {
        assert!(
            suffix.contains('.'),
            "{brand}: {suffix:?} is not a domain"
        );
        assert!(
            !suffix.starts_with("ns") || !suffix.split('.').next().unwrap().ends_with(char::is_numeric),
            "{brand}: {suffix:?} looks like one specific nameserver, not the suffix its fleet shares"
        );
        assert_eq!(
            *suffix,
            suffix.to_lowercase(),
            "{brand}: {suffix:?} must be lowercase — lookups are lowercased before matching"
        );
        assert!(
            !suffix.starts_with('.') && !suffix.ends_with('.'),
            "{brand}: {suffix:?} must carry no leading or trailing dot"
        );
    }
}

#[test]
fn the_table_holds_no_duplicate_suffixes() {
    // Two rows for one suffix means the second is dead and its brand silently
    // never appears.
    let mut seen = std::collections::HashSet::new();
    for (suffix, _) in NAMESERVER_BRANDS {
        assert!(seen.insert(*suffix), "{suffix:?} appears twice");
    }
}

#[test]
fn a_more_specific_suffix_wins_over_a_broader_one() {
    // `ui-dns.com` and `ionos.com` are both IONOS; whichever matches, the
    // brand must be the same, so ordering can never produce a wrong name.
    assert_eq!(brand_for(&ns(&["ns1075.ui-dns.com"])), Some("IONOS"));
    assert_eq!(brand_for(&ns(&["ns1.ionos.com"])), Some("IONOS"));
}

/// The template a DNS provider applies must ask for the records moss tells users
/// to add by hand: the apex at moss's server, `www` at the edge, and the two
/// values Cloudflare mints per hostname.
///
/// Drift here is silent: the template is published to a repository moss does
/// not control and then held by each provider, so a stale address writes a dead
/// record into a real zone and nothing reports it. seta signs the apply link
/// against the same constants in the backend's Domain Connect service.
#[test]
fn the_template_asks_for_the_records_moss_asks_for() {
    let raw = include_str!("../../../domain-connect/mosspub.com.website.json");
    let template: serde_json::Value = serde_json::from_str(raw).expect("template is valid JSON");

    assert_eq!(template["providerId"], "mosspub.com");
    assert_eq!(template["serviceId"], "website");

    let records = template["records"].as_array().expect("records is an array");
    let rows: Vec<(&str, &str, &str)> = records
        .iter()
        .map(|r| {
            let value = r["pointsTo"].as_str().or(r["data"].as_str());
            (
                r["type"].as_str().unwrap_or_default(),
                r["host"].as_str().unwrap_or_default(),
                value.unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("A", "@", crate::deploy::MOSSPUB_VPS_IP),
            ("CNAME", "www", "sites.mosspub.com"),
            ("CNAME", "_acme-challenge.www", "%dcvtarget%"),
            ("TXT", "_cf-custom-hostname.www", "%ownertoken%"),
        ],
        "the template and the records moss asks for disagree"
    );
}

/// Two values are supplied by whoever builds the apply link, so the link must be
/// signed, and Cloudflare checks a signature on every template anyway. The key
/// lives on seta, which builds the link; it can never ship in this app, where
/// anyone could extract it and sign a link pointing a stranger's zone elsewhere.
#[test]
fn the_template_is_signed_by_the_server() {
    let raw = include_str!("../../../domain-connect/mosspub.com.website.json");
    let template: serde_json::Value = serde_json::from_str(raw).unwrap();

    assert_eq!(template["syncPubKeyDomain"], "domainconnect.mosspub.com");
    assert_eq!(template["syncBlock"], false);
    // Deprecated in the current draft and MUST NOT be set in new templates.
    assert!(template.get("warnPhishing").is_none());
}
