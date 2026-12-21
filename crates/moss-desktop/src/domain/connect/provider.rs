//! Who actually hosts this domain's DNS?
//!
//! "Add this record where you manage example.com" is not merely vague — it is
//! frequently wrong. Records go wherever the **nameservers** point, and a
//! domain bought at Namecheap with its DNS at Cloudflare is entirely ordinary.
//! Sending that user to their registrar's control panel sends them to a screen
//! that cannot help them, which is the specific failure this whole surface
//! exists to avoid. So moss finds out rather than guessing.
//!
//! Three mechanisms, in preference order, each strictly weaker than the last:
//!
//! 1. **Domain Connect (`_domainconnect` TXT).** An open standard (GoDaddy,
//!    2016) in which the provider self-identifies: a TXT record names a host,
//!    and `GET https://{host}/v2/{domain}/settings` returns the provider's own
//!    display name and a link to their manual DNS screen. No brand table, no
//!    guessing, and the deep link comes from the provider rather than from us.
//!    A 404 means they do not host this zone.
//! 2. **NS records + a suffix table.** Universal — every domain has NS records
//!    — but the mapping from `ns1.cloudflare.com` to "Cloudflare" is ours to
//!    maintain and it will rot. Fallback only, and accepted as such.
//! 3. **The raw nameservers, unbranded.** `example.com is served by
//!    ns1.dreamhost.com, ns2.dreamhost.com` is always true and always useful.
//!    moss never says "your registrar", because that is a guess that can name
//!    the wrong company.
//!
//! Discovery needs **no prior arrangement with anyone** — any service may query
//! `_domainconnect` and read the settings endpoint. The one-click *apply* flow
//! is different: a provider honours only the templates it has chosen to deploy,
//! and the link is signed, so it comes from seta (`commands::get_domain_setup_link`).

use crate::domain::connect::resolver::{self, RecordType};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::time::Duration;

const SETTINGS_TIMEOUT: Duration = Duration::from_secs(5);

/// What moss found out about where a domain's DNS lives.
///
/// Every field is optional except the nameservers, because the honest answer
/// is frequently "I know only this much".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct DnsProvider {
    /// The provider's own display name ("Cloudflare", "GoDaddy"), when one of
    /// the two identifying mechanisms produced it. `None` means moss knows the
    /// nameservers and nothing else — print those.
    pub display_name: Option<String>,
    /// A deep link to the provider's manual DNS screen, supplied by the
    /// provider itself via Domain Connect. Never guessed at.
    pub control_panel_url: Option<String>,
    /// The authoritative nameservers, always. The unbranded fallback, and the
    /// evidence behind `display_name` when there is one.
    pub nameservers: Vec<String>,
    /// Which mechanism answered. Diagnostic — the UI does not branch on it.
    pub via: DiscoveryMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMethod {
    /// The provider self-identified over Domain Connect.
    DomainConnect,
    /// moss recognised the nameservers.
    NameserverSuffix,
    /// Nobody was identified; the nameservers are the whole answer.
    Unidentified,
}

/// Nameserver suffix → brand.
///
/// This table is the weak mechanism and it is written to look weak: it is
/// data, it is one place, and a test asserts every entry is a real
/// registrable suffix rather than a hostname somebody pasted. It will rot.
/// That is accepted for a fallback whose failure mode is printing the
/// nameservers instead — which is what moss would have done anyway.
///
/// Ordered longest-suffix-first so a more specific entry wins.
const NAMESERVER_BRANDS: &[(&str, &str)] = &[
    ("domaincontrol.com", "GoDaddy"),
    ("registrar-servers.com", "Namecheap"),
    ("cloudflare.com", "Cloudflare"),
    ("dreamhost.com", "DreamHost"),
    ("googledomains.com", "Google Domains"),
    ("squarespacedns.com", "Squarespace"),
    ("wordpress.com", "WordPress.com"),
    ("nsone.net", "NS1"),
    ("awsdns-00.org", "Amazon Route 53"),
    ("awsdns.com", "Amazon Route 53"),
    ("awsdns.net", "Amazon Route 53"),
    ("awsdns.org", "Amazon Route 53"),
    ("azure-dns.com", "Azure DNS"),
    ("azure-dns.net", "Azure DNS"),
    ("digitalocean.com", "DigitalOcean"),
    ("linode.com", "Linode"),
    ("vultr.com", "Vultr"),
    ("hover.com", "Hover"),
    ("name.com", "Name.com"),
    ("porkbun.com", "Porkbun"),
    ("gandi.net", "Gandi"),
    ("ovh.net", "OVH"),
    ("ionos.com", "IONOS"),
    ("ui-dns.com", "IONOS"),
    ("namesilo.com", "NameSilo"),
    ("dnsimple.com", "DNSimple"),
    ("netlify.com", "Netlify"),
    ("vercel-dns.com", "Vercel"),
    ("bluehost.com", "Bluehost"),
    ("hostgator.com", "HostGator"),
    ("siteground.net", "SiteGround"),
    ("dnsmadeeasy.com", "DNS Made Easy"),
    ("no-ip.com", "No-IP"),
    ("he.net", "Hurricane Electric"),
    ("zoneedit.com", "ZoneEdit"),
    ("alidns.com", "Alibaba Cloud DNS"),
    ("dnspod.net", "DNSPod"),
    ("hetzner.com", "Hetzner"),
    ("infomaniak.com", "Infomaniak"),
    ("one.com", "One.com"),
    ("loopia.se", "Loopia"),
    ("transip.net", "TransIP"),
];

/// The Domain Connect settings document, trimmed to what moss reads.
#[derive(Debug, Deserialize)]
struct DomainConnectSettings {
    #[serde(rename = "providerDisplayName")]
    provider_display_name: Option<String>,
    #[serde(rename = "providerName")]
    provider_name: Option<String>,
    #[serde(rename = "urlControlPanel")]
    url_control_panel: Option<String>,
    #[serde(rename = "nameServers")]
    #[serde(default)]
    name_servers: Vec<String>,
}

/// Find out who hosts the DNS of the zone `host` is in.
///
/// Never fails. The weakest answer — the nameservers, unbranded — is still an
/// answer, and an empty nameserver list simply means the instruction block
/// says "wherever this domain's nameservers point", which is the wording moss
/// used before any of this existed.
pub async fn discover(host: &str) -> DnsProvider {
    let client = crate::system::proxy_reqwest::client();
    let zone = resolver::zone_of(&client, host).await;
    let domain = zone.as_deref().unwrap_or(host);

    let nameservers = resolver::resolve_with(&client, domain, RecordType::Ns)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|ns| ns.trim_end_matches('.').to_lowercase())
        .collect::<Vec<_>>();

    // 1 — the provider says who it is.
    if let Some(found) = via_domain_connect(&client, domain, &nameservers).await {
        return found;
    }

    // 2 — moss recognises the nameservers.
    if let Some(display_name) = brand_for(&nameservers) {
        return DnsProvider {
            display_name: Some(display_name.to_string()),
            control_panel_url: None,
            nameservers,
            via: DiscoveryMethod::NameserverSuffix,
        };
    }

    // 3 — print what is true.
    DnsProvider {
        display_name: None,
        control_panel_url: None,
        nameservers,
        via: DiscoveryMethod::Unidentified,
    }
}

/// Ask the provider to identify itself, per the Domain Connect spec.
async fn via_domain_connect(
    client: &reqwest::Client,
    domain: &str,
    nameservers: &[String],
) -> Option<DnsProvider> {
    let txt = resolver::resolve_with(client, &format!("_domainconnect.{domain}"), RecordType::Txt)
        .await
        .ok()?;
    let host = txt.first()?.trim().trim_end_matches('/').to_string();
    if host.is_empty() {
        return None;
    }

    // The TXT record holds a bare host. Anything else — a full URL, a scheme,
    // a path — is a record that is not the one this lookup is for.
    if host.contains('/') || host.contains(':') || !host.contains('.') {
        log::debug!(target: "dns", "_domainconnect.{domain} holds {host:?}, not a bare host");
        return None;
    }

    let url = format!("https://{host}/v2/{domain}/settings");
    let response = client
        .get(&url)
        .timeout(SETTINGS_TIMEOUT)
        .send()
        .await
        .ok()?;

    // 404 is the spec's way of saying "we do not host this zone" — a normal
    // answer for a stale TXT record, not an error worth surfacing.
    if !response.status().is_success() {
        log::debug!(target: "dns", "{url} answered {}", response.status());
        return None;
    }

    let settings: DomainConnectSettings = response.json().await.ok()?;
    let display_name = settings
        .provider_display_name
        .clone()
        .or_else(|| settings.provider_name.clone())
        .filter(|s| !s.trim().is_empty());

    // A settings document that names nobody has told us nothing the
    // nameservers would not have. Fall through to the weaker mechanisms
    // rather than reporting a provider with no name.
    display_name.as_ref()?;

    Some(DnsProvider {
        display_name,
        control_panel_url: settings.url_control_panel.clone(),
        nameservers: if nameservers.is_empty() {
            settings
                .name_servers
                .into_iter()
                .map(|ns| ns.trim_end_matches('.').to_lowercase())
                .collect()
        } else {
            nameservers.to_vec()
        },
        via: DiscoveryMethod::DomainConnect,
    })
}

/// The brand behind a set of nameservers, if moss recognises one.
///
/// Matches on a label boundary, never a bare substring: `ns1.notcloudflare.com`
/// is not Cloudflare, and a table that claimed otherwise would send a user to
/// a company they have no account with.
pub fn brand_for(nameservers: &[String]) -> Option<&'static str> {
    nameservers.iter().find_map(|ns| {
        let ns = ns.trim_end_matches('.').to_lowercase();
        NAMESERVER_BRANDS
            .iter()
            .find(|(suffix, _)| ns == *suffix || ns.ends_with(&format!(".{suffix}")))
            .map(|(_, brand)| *brand)
    })
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
