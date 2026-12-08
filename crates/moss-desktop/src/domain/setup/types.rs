//! Types for the deployment-setup state machine.
//!
//! Data-only module: no I/O, no async, no logic. The session and probe
//! primitives operate on these types.
//!
//! Vocabulary maps 1:1 to the wire format on the Tauri event. Field names
//! serialize as snake_case for both TOML and JSON via the serde derives.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    Apex,
    Www,
    Subdomain,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Hostname {
    pub host: String,
    pub kind: HostKind,
    pub is_canonical: bool,
}

/// Probe states. Four values:
///
/// - `Checking`: probe is in flight or hasn't run yet. Whether it has been
///   attempted is derivable from `last_attempt_at`.
/// - `Warn`: probe has been Checking longer than its soft timeout. Stored as a
///   real state (not derived from elapsed time on the renderer) because
///   `state_since` is reset by upstream regression, which would break the
///   client-side derivation.
/// - `Ok`: probe has succeeded. NOT sticky. If a probe's input regresses, it
///   flips back to Checking. Sticky-reachable was tried and removed: it caused
///   incoherent UI (green headline with two yellow rows above it).
/// - `Failed`: hard timeout reached, or definitive error from the probe.
///   Won't retry without a recheck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ProbeState {
    Checking,
    Warn,
    Ok,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ProbeKind {
    HostStatus,
    DnsPublic,
    Cert,
    Reachable,
}

/// One probe row. Identity is `(kind, host)` where `host` is `None` for
/// global probes (currently `HostStatus`).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Probe {
    pub kind: ProbeKind,
    /// `None` for global probes (currently `HostStatus`), `Some(host)` per-host.
    /// `Option<String>` rather than empty-string convention so probe identity
    /// is type-checked, not string-magic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub state: ProbeState,
    /// When the user-visible state last changed. Used for warn-threshold
    /// timing display. Updated only on transitions.
    pub state_since: i64,
    /// When this probe most recently entered Checking from any non-Checking
    /// state. Used by the session for hard-timeout calculation: total time to
    /// Failed is `now - first_checking_at > hard_timeout(kind)`. Separate
    /// from `state_since` so warn-state visibility doesn't interfere with
    /// the hard-timeout clock. Always set on probe construction; resets on
    /// Ok→Checking, Failed→Checking, and Warn→Checking transitions.
    #[serde(default)]
    pub first_checking_at: i64,
    /// Most recent attempt timestamp. None until first attempt. Used by the
    /// renderer to display "last checked Xs ago" on each row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_attempt_at: Option<i64>,
    /// Human detail for the row. The renderer treats this as opaque text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Full session state, persisted to `.moss/state.toml` under `[deployment_setup]`
/// and emitted on the `deployment-setup-state` Tauri event.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SetupSnapshot {
    /// Schema version for future migrations. v1 is the initial release.
    /// `resume()` rejects unknown versions and treats them as no-snapshot.
    #[serde(default = "default_schema_version")]
    pub schema_version: u8,
    /// True iff moss registered the domain via OpenSRS (drives whether the
    /// `host_status` probe exists in the probe list).
    pub is_purchased: bool,
    /// Anchor for elapsed-time cadence and the 24h hard cap. Set once at
    /// session creation, never updated.
    pub started_at: i64,
    /// Most recent tick start time.
    pub last_tick_at: i64,
    /// Most recent recheck timestamp. Drives the 5s debounce.
    #[serde(default)]
    pub last_recheck_at: i64,
    /// Aggregate-network-error counter. Incremented when ALL probes in a tick
    /// returned a transport-level network error; reset to 0 on any non-network
    /// outcome. Used by the renderer to show a single "No internet" banner
    /// instead of N yellow rows.
    #[serde(default)]
    pub network_error_streak: u32,
    /// 1 or 2 entries. Order is not significant; renderer sorts.
    pub hostname: Vec<Hostname>,
    /// All probes for this setup. Set is fixed at session creation, never
    /// grows or shrinks.
    pub probe: Vec<Probe>,
}

fn default_schema_version() -> u8 {
    1
}

pub const CURRENT_SCHEMA_VERSION: u8 = 1;

impl SetupSnapshot {
    /// Find the canonical hostname. Invariant: exactly one hostname has
    /// `is_canonical = true`. Asserted at session creation; this method
    /// returns Err if the invariant has been violated.
    pub fn canonical(&self) -> Result<&Hostname, &'static str> {
        let mut iter = self.hostname.iter().filter(|h| h.is_canonical);
        let canonical = iter.next().ok_or("no canonical hostname")?;
        if iter.next().is_some() {
            return Err("multiple canonical hostnames");
        }
        Ok(canonical)
    }

    pub fn probe_mut(&mut self, kind: ProbeKind, host: Option<&str>) -> Option<&mut Probe> {
        self.probe
            .iter_mut()
            .find(|p| p.kind == kind && p.host.as_deref() == host)
    }

    pub fn probe_state(&self, kind: ProbeKind, host: Option<&str>) -> Option<ProbeState> {
        self.probe
            .iter()
            .find(|p| p.kind == kind && p.host.as_deref() == host)
            .map(|p| p.state)
    }
}

/// Outcome of a single probe attempt. Returned by probe primitives, applied
/// by the session.
#[derive(Debug, Clone)]
pub struct ProbeOutcome {
    pub state: ProbeState,
    pub detail: Option<String>,
    /// True if the probe failed due to a transport-level network error
    /// (DNS lookup failed, connection refused, no route to host). False for
    /// protocol errors (HTTP 4xx, "TLS handshake failed because cert hasn't
    /// been issued yet"). Drives the aggregate network-error streak.
    pub is_network_error: bool,
}

/// Typed errors for the setup module. Match the SetaError style used elsewhere
/// in `domain/`.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("read state.toml: {0}")]
    StateRead(#[source] std::io::Error),
    #[error("persist state.toml: {0}")]
    StatePersist(String),
    #[error("parse state.toml: {0}")]
    StateParse(#[from] toml::de::Error),
    #[error("serialize state.toml: {0}")]
    StateSerialize(String),
    #[error("invalid setup state: {0}")]
    Invariant(&'static str),
    #[error("seta: {0}")]
    Seta(#[from] crate::domain::seta::client::SetaError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> SetupSnapshot {
        SetupSnapshot {
            schema_version: CURRENT_SCHEMA_VERSION,
            is_purchased: true,
            started_at: 1_777_215_000,
            last_tick_at: 1_777_215_240,
            last_recheck_at: 0,
            network_error_streak: 0,
            hostname: vec![
                Hostname { host: "mira-vale.example".into(), kind: HostKind::Apex, is_canonical: false },
                Hostname { host: "www.mira-vale.example".into(), kind: HostKind::Www, is_canonical: true },
            ],
            probe: vec![
                Probe {
                    kind: ProbeKind::HostStatus,
                    host: None,
                    state: ProbeState::Ok,
                    state_since: 1_777_215_001,
                    first_checking_at: 1_777_215_000,
                    last_attempt_at: Some(1_777_215_001),
                    detail: None,
                },
                Probe {
                    kind: ProbeKind::DnsPublic,
                    host: Some("www.mira-vale.example".into()),
                    state: ProbeState::Warn,
                    state_since: 1_777_215_240,
                    first_checking_at: 1_777_215_001,
                    last_attempt_at: Some(1_777_215_240),
                    detail: Some("1 of 3 public resolvers see this host".into()),
                },
            ],
        }
    }

    #[test]
    fn snapshot_toml_round_trip() {
        let snap = sample_snapshot();
        let toml_str = toml::to_string(&snap).unwrap();
        // None options must be omitted, not serialized as empty string.
        assert!(!toml_str.contains(r#"host = """#));
        assert!(!toml_str.contains(r#"detail = """#));
        let back: SetupSnapshot = toml::from_str(&toml_str).unwrap();
        assert_eq!(back.hostname.len(), 2);
        assert_eq!(back.probe.len(), 2);
        assert_eq!(back.probe[0].host, None);
        assert_eq!(back.probe[1].host.as_deref(), Some("www.mira-vale.example"));
        assert_eq!(back.probe[1].state, ProbeState::Warn);
    }

    #[test]
    fn snapshot_json_round_trip() {
        let snap = sample_snapshot();
        let json = serde_json::to_string(&snap).unwrap();
        // Tauri events use JSON. Verify lowercase state names round-trip.
        assert!(json.contains(r#""state":"warn""#));
        assert!(json.contains(r#""state":"ok""#));
        assert!(json.contains(r#""kind":"host_status""#));
        let back: SetupSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back.probe[1].state, ProbeState::Warn);
    }

    #[test]
    fn canonical_invariant_holds() {
        let snap = sample_snapshot();
        assert_eq!(snap.canonical().unwrap().host, "www.mira-vale.example");
    }

    #[test]
    fn canonical_invariant_violation_is_detected() {
        let mut snap = sample_snapshot();
        snap.hostname[0].is_canonical = true; // both canonical
        assert!(snap.canonical().is_err());
        snap.hostname[0].is_canonical = false;
        snap.hostname[1].is_canonical = false; // none canonical
        assert!(snap.canonical().is_err());
    }

    #[test]
    fn schema_version_default_is_one_for_old_files() {
        let toml_without_version = r#"
is_purchased = false
started_at = 0
last_tick_at = 0
hostname = []
probe = []
"#;
        let parsed: SetupSnapshot = toml::from_str(toml_without_version).unwrap();
        assert_eq!(parsed.schema_version, 1);
    }
}
