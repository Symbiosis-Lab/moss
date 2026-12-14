//! DNS record CRUD endpoints for seta.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use super::client::{MossSetaClient, SetaError};

/// Response from DNS zone GET endpoint.
#[derive(Debug, Deserialize, Serialize, specta::Type)]
pub struct DnsZoneResponse {
    pub domain: String,
    pub records: Vec<DnsZoneRecord>,
}

/// A DNS record returned by the zone GET endpoint.
#[derive(Debug, Deserialize, Serialize, specta::Type)]
pub struct DnsZoneRecord {
    #[serde(rename = "type")]
    pub record_type: String,
    pub subdomain: String,
    pub value: String,
    pub priority: Option<i32>,
}

impl MossSetaClient {
    /// Get current DNS zone records for a domain.
    ///
    /// Fetches the live DNS records from OpenSRS via seta.
    /// Requires domain ownership verification (authenticated endpoint).
    ///
    /// # Arguments
    /// * `domain` - The domain to fetch DNS records for
    pub async fn get_dns_zone(&self, domain: &str) -> Result<DnsZoneResponse, SetaError> {
        self.get_json(&format!("/api/domains/{}/dns", urlencoding::encode(domain))).await
    }
}
