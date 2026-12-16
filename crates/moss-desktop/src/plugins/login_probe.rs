//! Reachability probe + classifier for the login browser-panel failure view.
//!
//! The probe runs entirely on `tokio::net::TcpStream` (natively async, no
//! blocking), with short timeouts.  Never touches the build/UI thread.
//!
//! ## Classification
//!
//! | TCP outcome | `LoginFailureReason` |
//! |-------------|----------------------|
//! | Both 1.1.1.1 AND 8.8.8.8 fail (3 s each) | `Offline` |
//! | Controls ok, target refused or reset in < 1 s | `LikelyRestricted` |
//! | Controls ok, target timeout (≥ 5 s) | `Unreachable` |
//! | All ok but no page arrived | `NotLoaded` |

use std::io::ErrorKind;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;

/// The reason the login browser-panel triggered the failure view; it rides
/// `MossEvent::LoginBrowserFailed`.
pub use moss_build::types::events::LoginFailureReason;


/// Result of a single TCP probe attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TcpProbeResult {
    /// TCP connection succeeded within the timeout.
    Connected,
    /// Connection refused / RST within `fast_threshold` (< 1 s default).
    FastRst,
    /// Connection attempt timed out.
    TimedOut,
    /// IO error (connection refused after threshold, or other error).
    Error,
}

/// Probe results collected from the three targets.
///
/// Kept as a struct rather than inlining into the classifier so that unit
/// tests can exercise the pure classification logic without network I/O.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResults {
    /// Cloudflare DNS (control): `true` = connected within 3 s.
    pub control1_ok: bool,
    /// Google DNS (control): `true` = connected within 3 s.
    pub control2_ok: bool,
    /// The host the panel was opened at (5 s timeout).
    pub target: TcpProbeResult,
}

/// Pure classification — no I/O.  The single source of truth for the
/// classification table; tests cover every branch.
///
/// Called from `run_login_probe` with real results; called from unit tests
/// with synthetic results to verify coverage.
pub fn classify(results: &ProbeResults) -> LoginFailureReason {
    if !results.control1_ok && !results.control2_ok {
        return LoginFailureReason::Offline;
    }
    match &results.target {
        TcpProbeResult::FastRst => LoginFailureReason::LikelyRestricted,
        TcpProbeResult::TimedOut => LoginFailureReason::Unreachable,
        TcpProbeResult::Error => LoginFailureReason::Unreachable,
        // The host answers, but the page never arrived.
        TcpProbeResult::Connected => LoginFailureReason::NotLoaded,
    }
}

/// Longest a refusal may take and still count as a block on the network.
const FAST_RST: Duration = Duration::from_millis(950);

/// Run the three TCP probes concurrently, the third against `target`'s host,
/// with short timeouts so the failure view isn't held up.
pub async fn run_login_probe(target: &url::Url) -> ProbeResults {
    let (control1_ok, control2_ok, target) = tokio::join!(
        probe_control("1.1.1.1:443"),
        probe_control("8.8.8.8:443"),
        probe_target(target),
    );
    ProbeResults { control1_ok, control2_ok, target }
}

async fn probe_control(addr: &str) -> bool {
    matches!(timeout(Duration::from_secs(3), TcpStream::connect(addr)).await, Ok(Ok(_)))
}

async fn probe_target(url: &url::Url) -> TcpProbeResult {
    // An IPv6 host comes in brackets, which a socket address does not take.
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let port = url.port_or_known_default().unwrap_or(443);
    let start = std::time::Instant::now();
    match timeout(Duration::from_secs(5), TcpStream::connect((host, port))).await {
        Ok(Ok(_)) => TcpProbeResult::Connected,
        // A name that doesn't resolve also fails fast, and is no sign of a block.
        Ok(Err(e)) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset) && start.elapsed() < FAST_RST => {
            TcpProbeResult::FastRst
        }
        Ok(Err(_)) => TcpProbeResult::Error,
        Err(_) => TcpProbeResult::TimedOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: an OK control pair.
    fn controls_ok(target: TcpProbeResult) -> ProbeResults {
        ProbeResults { control1_ok: true, control2_ok: true, target }
    }

    /// Helper: both controls down.
    fn both_controls_down(target: TcpProbeResult) -> ProbeResults {
        ProbeResults { control1_ok: false, control2_ok: false, target }
    }

    /// Helper: one control down, one up.
    fn one_control_down(target: TcpProbeResult) -> ProbeResults {
        ProbeResults { control1_ok: true, control2_ok: false, target }
    }

    // ── Offline detection ────────────────────────────────────────────

    #[test]
    fn both_controls_fail_is_offline() {
        // Both 1.1.1.1 and 8.8.8.8 unreachable ⇒ Offline (target doesn't matter).
        let result = classify(&both_controls_down(TcpProbeResult::Error));
        assert_eq!(result, LoginFailureReason::Offline);
    }

    #[test]
    fn both_controls_fail_target_timeout_still_offline() {
        let result = classify(&both_controls_down(TcpProbeResult::TimedOut));
        assert_eq!(result, LoginFailureReason::Offline);
    }

    #[test]
    fn both_controls_fail_target_connected_still_offline() {
        // Unusual but the invariant holds: both controls down ⇒ Offline.
        let result = classify(&both_controls_down(TcpProbeResult::Connected));
        assert_eq!(result, LoginFailureReason::Offline);
    }

    // ── One control OK is NOT offline ────────────────────────────────

    #[test]
    fn one_control_ok_fast_rst_is_restricted() {
        // One control up is enough — NOT offline; fast RST ⇒ LikelyRestricted.
        let result = classify(&one_control_down(TcpProbeResult::FastRst));
        assert_eq!(result, LoginFailureReason::LikelyRestricted);
    }

    // ── Restricted detection (fast RST) ─────────────────────────────

    #[test]
    fn controls_ok_fast_rst_is_restricted() {
        // Controls reachable + fast RST ⇒ LikelyRestricted.
        let result = classify(&controls_ok(TcpProbeResult::FastRst));
        assert_eq!(result, LoginFailureReason::LikelyRestricted);
    }

    // ── Timeout detection ────────────────────────────────────────────

    #[test]
    fn controls_ok_target_timeout_is_unreachable() {
        let result = classify(&controls_ok(TcpProbeResult::TimedOut));
        assert_eq!(result, LoginFailureReason::Unreachable);
    }

    // ── Generic error (slow) → Unreachable ──────────────────────────

    #[test]
    fn controls_ok_target_slow_error_is_unreachable() {
        // Generic IO error (e.g. refused after threshold) ⇒ Unreachable.
        let result = classify(&controls_ok(TcpProbeResult::Error));
        assert_eq!(result, LoginFailureReason::Unreachable);
    }

    // ── Not-loaded detection ────────────────────────────────────────

    #[test]
    fn controls_ok_target_connected_is_not_loaded() {
        // All probes fine but no page ⇒ NotLoaded.
        let result = classify(&controls_ok(TcpProbeResult::Connected));
        assert_eq!(result, LoginFailureReason::NotLoaded);
    }

    // ── The target is the panel's own host ───────────────────────────

    #[tokio::test]
    async fn the_target_is_the_host_and_port_of_the_panels_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = url::Url::parse(&format!("http://{}/ghost/#/signin", listener.local_addr().unwrap())).unwrap();
        assert_eq!(probe_target(&url).await, TcpProbeResult::Connected);
        drop(listener);
        assert_eq!(probe_target(&url).await, TcpProbeResult::FastRst);
    }

    #[tokio::test]
    async fn a_name_that_does_not_resolve_is_not_a_block() {
        let url = url::Url::parse("https://no-such-host.invalid/ghost/").unwrap();
        assert_ne!(probe_target(&url).await, TcpProbeResult::FastRst);
    }
}
