//! Connecting a domain to a site on moss hosting: the one step behind
//! `moss domain link` and the app's Connect.

use super::cdn::{CdnStatus, DomainCdn};
use super::client::{MossSetaClient, SetaError};
use crate::config::deployment::DnsRecord;
use crate::deploy::MOSSPUB_VPS_IP;
use reqwest::Method;
use std::path::Path;

/// Who runs a domain's DNS decides which records a person adds and which host
/// visitors see.
pub struct Hosting {
    pub apex: String,
    /// Bought through moss: moss writes the DNS and paces the edge hostname.
    pub managed: bool,
}

impl Hosting {
    pub fn www(&self) -> String {
        format!("www.{}", self.apex)
    }

    /// Moss-run domains are served at the apex; owner-run ones redirect the
    /// apex to www.
    pub fn canonical(&self) -> String {
        if self.managed { self.apex.clone() } else { self.www() }
    }

    /// `None` when the account does not list the domain.
    pub async fn of(client: &MossSetaClient, apex: &str) -> Result<Option<Self>, SetaError> {
        let owned = client.get_assignable_domains().await?;
        Ok(owned
            .domains
            .iter()
            .find(|d| d.host == apex)
            .map(|d| Hosting { apex: apex.to_string(), managed: d.source == "moss" }))
    }
}

pub struct ConnectedDomain {
    pub host: Hosting,
    pub site_id: String,
    pub linked: Vec<String>,
    /// The edge hostname of an owner-run domain. An `Err` leaves a domain that
    /// is linked and recorded, and connecting again has only this part left.
    /// `None` when moss runs the DNS and the service paces the hostname.
    pub edge: Option<Result<DomainCdn, SetaError>>,
}

#[derive(Debug)]
pub enum ConnectError {
    /// The name or the folder cannot be connected; trying again changes nothing.
    Refused(String),
    /// Something failed on the way; connecting again is safe.
    Failed(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Refused(m) | Self::Failed(m)) = self;
        f.write_str(m)
    }
}

impl MossSetaClient {
    /// Link a custom domain to a moss-hosted site.
    ///
    /// Creates a symlink on the VPS so Caddy can serve the site for this domain
    /// and a DB record so `/caddy/ask` returns 200 (enabling on-demand TLS).
    ///
    /// Idempotent: if the domain is already linked to this site, returns Ok.
    pub async fn link_custom_domain(
        &self,
        site_id: &str,
        domain: &str,
    ) -> Result<(), SetaError> {
        let path = format!("/api/sites/{}/domains", urlencoding::encode(site_id));
        let response = self.signed_json(Method::POST, &path, &serde_json::json!({ "domain": domain }))?.send().await?;

        let status = response.status().as_u16();
        log::debug!(target: "seta", "Response status: {}", status);

        if matches!(status, 200 | 201) {
            return Ok(());
        }
        // A 409: the domain is claimed by another site.
        if status == 409 {
            log::warn!(target: "seta", "Custom domain {} is already claimed by another site (409)", domain);
        }
        Err(SetaError::from_failed_response(response).await)
    }
}

/// Link `input` to the folder's site, record it as the folder's address, and
/// start the edge hostname of an owner-run domain. Every part is idempotent.
/// The folder is written only once the service has the whole link: an error
/// means the folder still has the address it had.
pub async fn connect_domain(client: &MossSetaClient, folder: &Path, input: &str) -> Result<ConnectedDomain, ConnectError> {
    let failed = |e: SetaError| ConnectError::Failed(e.to_string());
    let apex = normalize_domain(input).map_err(ConnectError::Refused)?;
    let site_id = crate::build::site_config::site_id_for_folder(folder).map_err(ConnectError::Refused)?;

    client.link_custom_domain(&site_id, &apex).await.map_err(failed)?;
    let host = Hosting::of(client, &apex)
        .await
        .map_err(failed)?
        .ok_or_else(|| ConnectError::Failed("the hosting service linked the domain but does not list it".into()))?;
    let mut linked = vec![apex.clone()];
    if !host.managed {
        // The origin redirects a bare domain to www only when a `www.` link
        // exists, and serves the edge's requests for www only under that link.
        client.link_custom_domain(&site_id, &host.www()).await.map_err(failed)?;
        linked.push(host.www());
    }

    let folder = folder.to_string_lossy();
    record_domain(&folder, &apex).map_err(|e| ConnectError::Failed(linked_not_recorded(&e)))?;
    let edge = if host.managed {
        crate::vault::deployment_state::observe_and_record_cdn(client, &apex, &folder).await;
        None
    } else {
        Some(start_edge(client, &apex, &folder).await)
    };
    Ok(ConnectedDomain { host, site_id, linked, edge })
}

/// Make `domain` the folder's address, the one the build reads. A folder that
/// names it already, with or without `www.`, keeps its own spelling.
pub fn record_domain(folder: &str, domain: &str) -> Result<(), String> {
    let bare = |d: &str| d.strip_prefix("www.").unwrap_or(d).to_string();
    let now = crate::build::site_config::get_domain_config(folder)?.domain;
    if now.is_some_and(|d| bare(&d) == bare(domain)) {
        return Ok(());
    }
    crate::vault::config::set_domain_in_config(folder, domain)
}

/// What a caller that had already linked the domain says when [`record_domain`] fails.
pub fn linked_not_recorded(why: &str) -> String {
    format!("domain linked, but failed to record it locally: {why}")
}

/// Starting replaces the hostname the site is served from, spends a quota
/// shared by every user and mints fresh validation values. The service also
/// answers with no records when it cannot read them, so only the status decides.
async fn start_edge(client: &MossSetaClient, apex: &str, folder: &str) -> Result<DomainCdn, SetaError> {
    let mut cdn = client.get_domain_cdn(apex).await?;
    if matches!(cdn.cdn_status, CdnStatus::Disabled | CdnStatus::Failed) {
        cdn = client.start_domain_cdn(apex).await?;
    }
    if let Some(word) = cdn.cdn_status.wire_word() {
        let _ = crate::vault::deployment_state::record_cdn_status(folder, word);
    }
    Ok(cdn)
}

/// Reduce what a person types (`https://Blog.Example.com/`, `www.example.com.`)
/// to the name a host serves: a leading `www.` goes while two labels remain.
pub fn clean_domain(input: &str) -> Result<String, String> {
    let mut d = input.trim().to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = d.strip_prefix(scheme) {
            d = rest.trim_end_matches('/').to_string();
        }
    }
    let d = d.trim_end_matches('.');
    let d = d.strip_prefix("www.").filter(|rest| rest.contains('.')).unwrap_or(d);
    let label_ok = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let labels: Vec<&str> = d.split('.').collect();
    if labels.len() < 2 || !labels.iter().all(|l| label_ok(l)) {
        return Err(format!("{}: not a domain name such as example.com", input));
    }
    Ok(d.to_string())
}

/// The registered domain moss's server keys its rows by. Only a name of
/// exactly two labels qualifies: telling `example.co.uk` from `blog.example.com`
/// takes a public-suffix list, which this does not carry.
pub fn normalize_domain(input: &str) -> Result<String, String> {
    match clean_domain(input) {
        Ok(d) if d.split('.').count() == 2 => Ok(d),
        _ => Err(format!(
            "{}: only a registered domain such as example.com is supported, not a subdomain or any other name",
            input
        )),
    }
}

/// What the owner must have in their zone: the apex address (the apex
/// redirects to www from the origin) followed by the records the service
/// listed for the edge.
pub fn required_records(service: &[DnsRecord]) -> Vec<DnsRecord> {
    let is_apex_a = |r: &DnsRecord| r.record_type == "A" && matches!(r.name.as_str(), "@" | "");
    let mut records = Vec::new();
    if !service.iter().any(is_apex_a) {
        records.push(DnsRecord {
            record_type: "A".into(),
            name: "@".into(),
            value: MOSSPUB_VPS_IP.into(),
            ttl: None,
        });
    }
    records.extend(service.iter().cloned().map(|mut r| {
        if r.name.is_empty() {
            r.name = "@".into();
        }
        r
    }));
    records
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
