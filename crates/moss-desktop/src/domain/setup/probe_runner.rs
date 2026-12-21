//! [`ProbeRunner`] trait and its two implementations:
//! [`RealProbeRunner`] (production — calls probe primitives over the network)
//! and [`MockProbeRunner`] (test — returns scripted outcomes keyed on
//! `(ProbeKind, Option<host>)`).
//!
//! The trait exists solely so `SetupSession::tick()` can be exercised in unit
//! tests without a live `MossSetaClient` or real DNS / TLS connections.
//! In production, `SetupSession` always holds a `RealProbeRunner`.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;

use super::probes;
use super::types::{ProbeKind, ProbeOutcome, ProbeState, SetupSnapshot};
use crate::domain::seta::client::MossSetaClient;

/// Key used by `MockProbeRunner` to look up scripted outcomes.
/// `host` is `None` for global probes (currently `HostStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProbeKey {
    pub kind: ProbeKind,
    pub host: Option<String>,
}

impl ProbeKey {
    pub fn new(kind: ProbeKind, host: Option<&str>) -> Self {
        Self { kind, host: host.map(|s| s.to_owned()) }
    }
}

/// One probe attempt. Takes `(kind, host)`, returns `ProbeOutcome`.
/// Decoupled from `SetupSnapshot` so that the trait can be passed as a
/// `Box<dyn ProbeRunner>` without capturing the session lifetime.
#[async_trait::async_trait]
pub trait ProbeRunner: Send + Sync {
    async fn run(&self, kind: ProbeKind, host: Option<&str>, snapshot: &SetupSnapshot) -> ProbeOutcome;
}

/// Production implementation: delegates to the probe primitives in
/// [`super::probes`].
pub struct RealProbeRunner {
    pub seta: MossSetaClient,
    /// Expected IPs for `DnsPublic` probes.
    pub expected_ips: Vec<IpAddr>,
}

#[async_trait::async_trait]
impl ProbeRunner for RealProbeRunner {
    async fn run(&self, kind: ProbeKind, host: Option<&str>, snapshot: &SetupSnapshot) -> ProbeOutcome {
        match kind {
            ProbeKind::HostStatus => {
                use super::types::HostKind;
                let apex_host = snapshot
                    .hostname
                    .iter()
                    .find(|h| h.kind == HostKind::Apex)
                    .map(|h| h.host.as_str());
                let host_arg = match apex_host {
                    Some(h) => h,
                    None => {
                        return ProbeOutcome {
                            state: ProbeState::Failed,
                            detail: Some(
                                "Internal error: purchased setup has no apex hostname".into(),
                            ),
                            is_network_error: false,
                        };
                    }
                };
                probes::probe_host_status(&self.seta, host_arg).await
            }
            ProbeKind::DnsPublic => {
                let h = host.unwrap_or("");
                let expected = probes::expected_ips_for(
                    h,
                    &self.expected_ips,
                    probes::cdn_addresses().await,
                );
                probes::probe_dns_public(h, &expected).await
            }
            ProbeKind::Cert => {
                let h = host.unwrap_or("");
                probes::probe_cert(h).await
            }
            ProbeKind::Reachable => {
                let h = host.unwrap_or("");
                let expect = super::reachable_expectation(snapshot, h);
                probes::probe_reachable(h, expect).await
            }
        }
    }
}

/// Test-only implementation: returns scripted `ProbeOutcome` values keyed on
/// `(ProbeKind, Option<host>)`. Panics if an unexpected key is probed, so
/// tests detect accidental probe invocations immediately.
///
/// Outcomes are consumed from a `Vec` per key in FIFO order. Once the Vec is
/// exhausted, the last outcome is repeated indefinitely so simple tests don't
/// need to pre-fill every tick.
#[cfg(any(test, feature = "testing"))]
pub struct MockProbeRunner {
    /// Keyed script: each entry is a queue of outcomes to return in order.
    script: Mutex<HashMap<ProbeKey, Vec<ProbeOutcome>>>,
}

#[cfg(any(test, feature = "testing"))]
impl MockProbeRunner {
    /// Construct an empty mock. Add outcomes with [`Self::script`].
    pub fn new() -> Self {
        Self { script: Mutex::new(HashMap::new()) }
    }

    /// Queue `outcomes` to be returned (FIFO) when `(kind, host)` is probed.
    /// If `outcomes` is empty the call is a no-op (use a non-empty vec).
    pub fn add(&self, kind: ProbeKind, host: Option<&str>, outcomes: Vec<ProbeOutcome>) {
        let key = ProbeKey::new(kind, host);
        let mut map = self.script.lock().unwrap();
        map.entry(key).or_insert_with(Vec::new).extend(outcomes);
    }

    /// Convenience: add a single outcome.
    pub fn add_one(&self, kind: ProbeKind, host: Option<&str>, outcome: ProbeOutcome) {
        self.add(kind, host, vec![outcome]);
    }
}

#[cfg(any(test, feature = "testing"))]
#[async_trait::async_trait]
impl ProbeRunner for MockProbeRunner {
    async fn run(&self, kind: ProbeKind, host: Option<&str>, _snapshot: &SetupSnapshot) -> ProbeOutcome {
        let key = ProbeKey::new(kind, host);
        let mut map = self.script.lock().unwrap();
        let queue = map
            .get_mut(&key)
            .unwrap_or_else(|| panic!("MockProbeRunner: unexpected probe {:?}", key));

        if queue.len() == 1 {
            // Last entry: clone and keep it so subsequent calls repeat it.
            queue[0].clone()
        } else {
            // Consume the front.
            queue.remove(0)
        }
    }
}
