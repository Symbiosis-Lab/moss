//! What the world sees when it looks up a name.
//!
//! One owner for that question, and it deliberately does **not** use the OS
//! resolver. A laptop on a corporate VPN, behind split-horizon DNS, or with a
//! stale `/etc/hosts` entry reports a view no visitor of the site shares — and
//! the answer this module feeds is used to tell a user whether their domain is
//! set up correctly. Being wrong in the user's favour ("looks fine here") is
//! the worse failure, so the lookup goes out over DNS-over-HTTPS to a public
//! resolver instead.
//!
//! Two resolvers, Cloudflare then Google, the second only as a fallback: one
//! provider being unreachable should not read as "your DNS is broken". Beyond
//! that there is no retry — the probe runs on a timer, so a failed lookup is
//! simply retried by the next tick rather than by a loop inside this call.

use crate::plugins::types::DnsRecord;
use serde::Deserialize;
use std::time::Duration;

/// Per-resolver timeout. Short on purpose: a DNS answer that takes longer
/// than this is not going to change the user's mind about anything, and the
/// probe would rather fall through to the second resolver.
const RESOLVER_TIMEOUT: Duration = Duration::from_secs(5);

/// DoH endpoints, in preference order. Both speak the JSON API
/// (`application/dns-json`), which is why one response type parses both.
const RESOLVERS: [&str; 2] = [
    "https://cloudflare-dns.com/dns-query",
    "https://dns.google/resolve",
];

/// The record types moss ever asks about.
///
/// `Ns` and `Soa` are not part of verification: they say who hosts the zone
/// and which zone a name is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    A,
    Cname,
    Txt,
    Ns,
    Soa,
}

impl RecordType {
    /// The wire code (RFC 1035, section 3.2.2). DoH answers are typed numerically, and
    /// filtering on it is what keeps an A lookup that traversed a CNAME from
    /// reporting the CNAME as though it were an address.
    fn code(self) -> u16 {
        match self {
            RecordType::A => 1,
            RecordType::Ns => 2,
            RecordType::Cname => 5,
            RecordType::Soa => 6,
            RecordType::Txt => 16,
        }
    }

    fn query_name(self) -> &'static str {
        match self {
            RecordType::A => "A",
            RecordType::Ns => "NS",
            RecordType::Soa => "SOA",
            RecordType::Cname => "CNAME",
            RecordType::Txt => "TXT",
        }
    }

    /// How this type is spelled in a `DnsRecord`.
    pub fn as_str(self) -> &'static str {
        self.query_name()
    }
}

/// Why a lookup produced no answer.
///
/// `NxDomain` is separated from the rest because it is the one negative answer
/// that is *information*: the name does not exist, as opposed to moss being
/// unable to find out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The name does not exist (RCODE 3).
    NxDomain,
    /// Neither resolver could be reached, or both answered unusably.
    Unreachable(String),
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResolveError::NxDomain => write!(f, "no such domain"),
            ResolveError::Unreachable(why) => write!(f, "could not reach a DNS resolver: {why}"),
        }
    }
}

#[derive(Debug, Deserialize)]
struct DohResponse {
    #[serde(rename = "Status")]
    status: u16,
    #[serde(rename = "Answer", default)]
    answer: Vec<DohAnswer>,
    #[serde(rename = "Authority", default)]
    authority: Vec<DohAnswer>,
}

#[derive(Debug, Deserialize)]
struct DohAnswer {
    /// The name the record is at. One resolver ends it with a dot, one doesn't.
    name: String,
    #[serde(rename = "type")]
    record_type: u16,
    data: String,
}

impl DohAnswer {
    fn owner(&self) -> String {
        self.name.trim_end_matches('.').to_ascii_lowercase()
    }
}

/// A TXT answer arrives as one or more quoted character-strings; a long value
/// arrives as several concatenated. Strip the quoting so the comparator sees
/// the token the user was asked to paste rather than its wire spelling.
fn unquote_txt(data: &str) -> String {
    if !data.contains('"') {
        return data.to_string();
    }
    let mut out = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in data.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            in_quotes = !in_quotes;
        } else if in_quotes {
            out.push(ch);
        }
    }
    out
}

/// Normalize one DoH answer into the value a `DnsRecord` would carry.
fn answer_value(rtype: RecordType, data: &str) -> String {
    match rtype {
        RecordType::Txt => unquote_txt(data),
        // Trailing dots are left alone: the comparator already treats
        // `sites.mosspub.com.` and `sites.mosspub.com` as the same answer, and
        // trimming here would quietly drop the distinction for anything that
        // later wants it.
        _ => data.to_string(),
    }
}

/// RCODE 3: this name does not exist. Distinct from an empty answer, which
/// means the name exists with no record of this type (a domain with an A
/// record but no TXT yet, the normal state halfway through a setup).
const NXDOMAIN: u16 = 3;

/// Ask one resolver, once. An `Ok` is an answer, "no such name" included.
async fn query_one(
    client: &reqwest::Client,
    endpoint: &str,
    host: &str,
    rtype: RecordType,
) -> Result<DohResponse, ResolveError> {
    let response = client
        .get(endpoint)
        .query(&[("name", host), ("type", rtype.query_name())])
        .header("Accept", "application/dns-json")
        .timeout(RESOLVER_TIMEOUT)
        .send()
        .await
        .map_err(|e| ResolveError::Unreachable(e.to_string()))?;

    if !response.status().is_success() {
        return Err(ResolveError::Unreachable(format!(
            "{} answered {}",
            endpoint,
            response.status()
        )));
    }

    let body: DohResponse = response
        .json()
        .await
        .map_err(|e| ResolveError::Unreachable(e.to_string()))?;

    if body.status != 0 && body.status != NXDOMAIN {
        return Err(ResolveError::Unreachable(format!(
            "{endpoint} answered RCODE {}",
            body.status
        )));
    }

    Ok(body)
}

/// The first resolver's answer, or the second's when the first gave none.
async fn query(
    client: &reqwest::Client,
    host: &str,
    rtype: RecordType,
) -> Result<DohResponse, ResolveError> {
    let mut last = ResolveError::Unreachable("no resolver configured".to_string());
    for endpoint in RESOLVERS {
        match query_one(client, endpoint, host, rtype).await {
            Ok(body) => return Ok(body),
            Err(e) => {
                log::debug!(target: "dns", "resolver {endpoint} failed for {host} {}: {e}", rtype.query_name());
                last = e;
            }
        }
    }
    Err(last)
}

/// Look up `host` over DNS-over-HTTPS.
///
/// An empty `Ok(vec![])` means "the name exists, but has no record of this
/// type" — which is the ordinary state of `www.example.com` before the user
/// has added anything. Only `NxDomain` says the name itself is absent.
pub async fn resolve(host: &str, rtype: RecordType) -> Result<Vec<String>, ResolveError> {
    let client = crate::system::proxy_reqwest::client();
    resolve_with(&client, host, rtype).await
}

/// `resolve`, against a caller-supplied client.
///
/// The probe resolves several names per tick and reuses one client across
/// them, which is also what keeps the connection to the resolver warm.
pub async fn resolve_with(
    client: &reqwest::Client,
    host: &str,
    rtype: RecordType,
) -> Result<Vec<String>, ResolveError> {
    let body = query(client, host, rtype).await?;
    if body.status == NXDOMAIN {
        return Err(ResolveError::NxDomain);
    }
    Ok(body
        .answer
        .iter()
        .filter(|a| a.record_type == rtype.code())
        .map(|a| answer_value(rtype, &a.data))
        .collect())
}

/// The zone `host` is in: the name its records are added under at the DNS
/// provider. `None` when no resolver could say.
///
/// Asked of DNS, because the number of labels doesn't tell: `example.co.uk` is
/// a zone's root, and `blog.example.com` can be one.
pub async fn zone_of(client: &reqwest::Client, host: &str) -> Option<String> {
    zone_by(host, |name| async move { query(client, &name, RecordType::Soa).await.ok() }).await
}

/// `zone_of` with the question passed in. Two labels are their own zone, and
/// cost no lookup.
async fn zone_by<F, Fut>(host: &str, soa: F) -> Option<String>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Option<DohResponse>>,
{
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let mut name = match host.strip_prefix("www.") {
        Some(rest) if rest.contains('.') => rest,
        _ => &host,
    };
    while name.matches('.').count() > 1 {
        let body = soa(name.to_string()).await?;
        // A name with a CNAME is no zone's root, and the SOA beside it is that
        // of the name it points at.
        if body.answer.iter().any(|a| a.record_type == RecordType::Cname.code() && a.owner() == name) {
            name = name.split_once('.')?.1;
            continue;
        }
        let zone = body
            .answer
            .iter()
            .chain(&body.authority)
            .filter(|a| a.record_type == RecordType::Soa.code())
            .map(DohAnswer::owner)
            .find(|zone| !zone.contains('.') || name == zone || name.ends_with(&format!(".{zone}")))?;
        if zone.contains('.') {
            return Some(zone);
        }
        // The registry answered: nobody has registered a name here yet.
        while let Some((_, parent)) = name.split_once('.').filter(|(_, p)| p.contains('.')) {
            name = parent;
        }
    }
    Some(name.to_string())
}

/// One pass over every slot `expected` names.
///
/// `records` is in the comparator's shape, ready for `records_satisfied_by`.
/// `unreachable` names the slots — `(name, record_type)`, zone-relative, in
/// [`DnsRecord`]'s own spelling — where NEITHER resolver could be reached: a
/// transport failure, not an answer. The comparator alone cannot tell that
/// case apart from "this resolver, reachable, says nothing lives here" — both
/// leave the slot out of `records` — so the caller hands `unreachable` to
/// [`crate::domain::dns::mark_unreachable`] to recover the distinction before
/// it disappears into a `Missing` verdict.
pub struct Observation {
    pub records: Vec<DnsRecord>,
    pub unreachable: Vec<(String, String)>,
}

/// Resolve every distinct slot named by `expected`, relative to `host`.
///
/// A slot that cannot be resolved because both resolvers say "no such name"
/// contributes nothing and is not marked unreachable — `NxDomain` is an
/// answer (there is nothing there), just not an informative one for this
/// comparison. A slot where neither resolver could even be asked lands in
/// `unreachable` instead, so a caller can tell "not there" from "could not
/// check" — see [`Observation`].
pub async fn observe(host: &str, expected: &[DnsRecord]) -> Observation {
    let client = crate::system::proxy_reqwest::client();
    let mut slots: Vec<(String, RecordType)> = Vec::new();
    for rec in expected {
        let Some(rtype) = parse_type(&rec.record_type) else {
            continue;
        };
        let slot = (rec.name.clone(), rtype);
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }

    let mut records = Vec::new();
    let mut unreachable = Vec::new();
    for (name, rtype) in slots {
        let fqdn = fqdn_for(&name, host);
        match resolve_with(&client, &fqdn, rtype).await {
            Ok(values) => {
                for value in values {
                    records.push(DnsRecord {
                        record_type: rtype.as_str().to_string(),
                        name: name.clone(),
                        value,
                        ttl: None,
                    });
                }
            }
            Err(ResolveError::NxDomain) => {
                log::debug!(target: "dns", "no {} answer at {fqdn}: no such name", rtype.as_str());
            }
            Err(e @ ResolveError::Unreachable(_)) => {
                log::debug!(target: "dns", "could not check {} at {fqdn}: {e}", rtype.as_str());
                unreachable.push((name.clone(), rtype.as_str().to_string()));
            }
        }
    }
    Observation { records, unreachable }
}

/// The fully-qualified name a zone-relative record label refers to.
///
/// `@` is the apex; everything else is a label under it. A label that already
/// ends in the domain is left alone — the `www.example.com` trap the records
/// table warns about produces `www.example.com.example.com` at the provider,
/// and moss should not reproduce it when reading back.
pub fn fqdn_for(name: &str, host: &str) -> String {
    let name = name.trim_end_matches('.');
    if name == "@" || name.is_empty() {
        return host.to_string();
    }
    if name.eq_ignore_ascii_case(host) || name.to_lowercase().ends_with(&format!(".{}", host.to_lowercase())) {
        return name.to_string();
    }
    format!("{name}.{host}")
}

/// Parse a record type as a plugin spells it.
pub fn parse_type(s: &str) -> Option<RecordType> {
    match s.to_ascii_uppercase().as_str() {
        "A" => Some(RecordType::A),
        "CNAME" => Some(RecordType::Cname),
        "TXT" => Some(RecordType::Txt),
        "NS" => Some(RecordType::Ns),
        _ => None,
    }
}

#[cfg(test)]
#[path = "resolver_tests.rs"]
mod tests;
