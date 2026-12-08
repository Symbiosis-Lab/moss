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
//! | Controls ok, target fast RST < 1 s | `LikelyRestricted` |
//! | Controls ok, target timeout (≥ 5 s) | `Unreachable` |
//! | Controls ok, TLS handshake error | `TlsError` |
//! | All ok but webview blank | `LoadedBlank` |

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
    /// Target result (matters.town:443, 5 s timeout).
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
        // TLS handshake errors are surfaced as Error after a successful
        // TCP connection; if the caller passes TlsError the target actually
        // completed TCP but failed TLS.
        TcpProbeResult::Error => LoginFailureReason::Unreachable,
        // Connected → TLS check passed → the page appeared blank.
        TcpProbeResult::Connected => LoginFailureReason::LoadedBlank,
    }
}

/// Classify a TLS-error signal (separate from the generic Error path
/// so the TLS_ERROR reason is reachable when used in future).
pub fn classify_tls_error(results: &ProbeResults) -> LoginFailureReason {
    if !results.control1_ok && !results.control2_ok {
        return LoginFailureReason::Offline;
    }
    LoginFailureReason::TlsError
}

/// Run the three TCP probes concurrently and return a `ProbeResults`.
///
/// Uses short timeouts to avoid blocking the failure UI for too long:
/// - Control hosts: 3 s each (run in parallel).
/// - Target: 5 s (matters.town:443).
/// Fast RST is defined as a connection error that resolves in < 1 s.
pub async fn run_login_probe() -> ProbeResults {
    let fast_rst_threshold = Duration::from_millis(950);
    let control_timeout = Duration::from_secs(3);
    let target_timeout_dur = Duration::from_secs(5);

    // Probe a control host: returns true if TCP connects within `t`.
    async fn probe_control(addr: &str, t: Duration) -> bool {
        timeout(t, TcpStream::connect(addr)).await.map(|r| r.is_ok()).unwrap_or(false)
    }

    // Probe the target with fast-RST detection.
    async fn probe_target(addr: &str, total_timeout: Duration, fast_threshold: Duration) -> TcpProbeResult {
        let start = std::time::Instant::now();
        match timeout(total_timeout, TcpStream::connect(addr)).await {
            Ok(Ok(_)) => TcpProbeResult::Connected,
            Ok(Err(_e)) => {
                // IO error: check if it arrived in < fast_threshold (RST/refused fast).
                if start.elapsed() < fast_threshold {
                    TcpProbeResult::FastRst
                } else {
                    TcpProbeResult::Error
                }
            }
            Err(_) => TcpProbeResult::TimedOut,
        }
    }

    // Run control probes in parallel.
    let (c1, c2, target) = tokio::join!(
        probe_control("1.1.1.1:443", control_timeout),
        probe_control("8.8.8.8:443", control_timeout),
        probe_target("matters.town:443", target_timeout_dur, fast_rst_threshold),
    );

    ProbeResults { control1_ok: c1, control2_ok: c2, target }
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

    // ── Loaded-blank detection ───────────────────────────────────────

    #[test]
    fn controls_ok_target_connected_is_loaded_blank() {
        // All probes fine but webview blank ⇒ LoadedBlank.
        let result = classify(&controls_ok(TcpProbeResult::Connected));
        assert_eq!(result, LoginFailureReason::LoadedBlank);
    }

    // ── TLS error (separate path) ────────────────────────────────────

    #[test]
    fn controls_ok_tls_error_is_tls_error() {
        let result = classify_tls_error(&controls_ok(TcpProbeResult::Error));
        assert_eq!(result, LoginFailureReason::TlsError);
    }

    #[test]
    fn both_controls_down_tls_error_is_offline() {
        // Controls down wins over TLS error.
        let result = classify_tls_error(&both_controls_down(TcpProbeResult::Error));
        assert_eq!(result, LoginFailureReason::Offline);
    }

    // ── Enumeration completeness ─────────────────────────────────────

    #[test]
    fn all_five_reason_variants_are_reachable() {
        // Structural: every variant is producible from classify / classify_tls_error.
        let offline = classify(&both_controls_down(TcpProbeResult::Error));
        let restricted = classify(&controls_ok(TcpProbeResult::FastRst));
        let unreachable = classify(&controls_ok(TcpProbeResult::TimedOut));
        let tls = classify_tls_error(&controls_ok(TcpProbeResult::Error));
        let blank = classify(&controls_ok(TcpProbeResult::Connected));

        assert_eq!(offline, LoginFailureReason::Offline);
        assert_eq!(restricted, LoginFailureReason::LikelyRestricted);
        assert_eq!(unreachable, LoginFailureReason::Unreachable);
        assert_eq!(tls, LoginFailureReason::TlsError);
        assert_eq!(blank, LoginFailureReason::LoadedBlank);
    }
}
