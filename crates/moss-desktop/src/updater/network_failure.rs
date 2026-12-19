//! Naming why a request never reached its server.
//!
//! Split from `updater.rs`: the classification is a self-contained reading of
//! an error's source chain, used by the update check and by Send Logs.

/// Classification of a transport-level network failure, for the class-specific
/// sentence a failed check or a failed Send Logs shows.
///
/// The `tauri-plugin-updater` boundary collapses every network failure into the
/// opaque `error sending request for url (...)` Display string, dropping the
/// real cause. [`classify_network_failure`] recovers the class by walking the
/// error's [`std::error::Error`] source chain — the same technique the
/// plugin/comment HTTP path already uses — so the toast can name the cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkFailureClass {
    /// No internet at all — DNS lookup failed AND we cannot attribute it to a
    /// specific blocked host. In practice DNS failure is the offline signal.
    Offline,
    /// Name resolution failed (getaddrinfo / public resolver marker matched).
    Dns,
    /// The request timed out (`reqwest::Error::is_timeout`).
    Timeout,
    /// The TCP connection was actively refused / unreachable
    /// (`reqwest::Error::is_connect` with no DNS marker).
    ConnectionRefused,
    /// A TLS/secure-connection failure (handshake / cert).
    Tls,
    /// The host was reachable but the HTTP exchange was blocked/rejected.
    HttpBlocked,
    /// A captive portal is intercepting traffic (login/redirect page). Only the
    /// consolidated diagnosis can detect this; the fast classifier never returns it.
    CaptivePortal,
    /// Could not be classified from the available signals.
    Unknown,
}

/// DNS-failure markers across platforms. `getaddrinfo` produces a different
/// string per libc, so we match a SET (macOS / glibc / musl / hickory) rather
/// than the macOS string alone — otherwise the classifier would be macOS-only
/// and the Rust `#[test]`s would not reflect CI (glibc) behavior.
const DNS_MARKERS: &[&str] = &[
    "failed to lookup address information", // macOS getaddrinfo
    "nodename nor servname provided",       // macOS detail
    "name or service not known",            // glibc
    "temporary failure in name resolution", // glibc transient
    "no address associated with hostname",  // glibc EAI_NODATA
    "dns error",                            // hickory-resolver wrapper
    "resolve dns name",                     // moss download/comment path wording
];

/// TLS / certificate failure markers (lowercased match).
const TLS_MARKERS: &[&str] = &[
    "tls",
    "certificate",
    "handshake",
    "ssl",
];

/// Walk the error's source chain and return the lowercased concatenation of
/// every link's `Display`, so a single substring scan can see causes buried
/// deep in the chain (the plugin collapses the class at its boundary).
fn collect_chain_lowercase(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string().to_lowercase();
    let mut source = err.source();
    while let Some(s) = source {
        out.push('\n');
        out.push_str(&s.to_string().to_lowercase());
        source = s.source();
    }
    out
}

/// Classify a transport error into a [`NetworkFailureClass`].
///
/// Pure: takes `&dyn std::error::Error` (callable on `reqwest::Error` and the
/// updater's error type alike via `&e as &dyn Error`), performs no I/O.
///
/// Order matters: a DNS-resolution failure surfaces as a *connect-category*
/// error whose real cause is only in the source chain, so we match the DNS
/// marker FIRST, then TLS, then fall back to the reqwest category predicates.
pub fn classify_network_failure(err: &(dyn std::error::Error + 'static)) -> NetworkFailureClass {
    let chain = collect_chain_lowercase(err);

    if DNS_MARKERS.iter().any(|m| chain.contains(m)) {
        // DNS lookup failed: this is the offline/Dns signal with
        // HIGH certainty. We report Dns (the more specific class); the
        // consolidated diagnosis decides Offline-vs-GitHubBlocked.
        return NetworkFailureClass::Dns;
    }

    if TLS_MARKERS.iter().any(|m| chain.contains(m)) {
        return NetworkFailureClass::Tls;
    }

    // Fall back to reqwest's category predicates when the concrete type is a
    // reqwest::Error anywhere in the chain.
    if let Some(re) = find_reqwest_error(err) {
        if re.is_timeout() {
            return NetworkFailureClass::Timeout;
        }
        if re.is_connect() {
            return NetworkFailureClass::ConnectionRefused;
        }
    }

    // Generic string fallbacks for non-reqwest carriers (the updater wraps the
    // error so the concrete reqwest type may not be reachable via downcast).
    if chain.contains("timed out") || chain.contains("timeout") {
        return NetworkFailureClass::Timeout;
    }
    if chain.contains("connection refused") || chain.contains("refused") {
        return NetworkFailureClass::ConnectionRefused;
    }

    NetworkFailureClass::Unknown
}

/// Find a `reqwest::Error` anywhere in the source chain via downcast. The
/// updater wraps its transport error, so the concrete type is often a link
/// below the top. Requires `'static` (downcast/`Any` constraint); the public
/// entry point already takes a `'static` trait object.
fn find_reqwest_error<'a>(err: &'a (dyn std::error::Error + 'static)) -> Option<&'a reqwest::Error> {
    if let Some(re) = err.downcast_ref::<reqwest::Error>() {
        return Some(re);
    }
    let mut source = err.source();
    while let Some(s) = source {
        if let Some(re) = s.downcast_ref::<reqwest::Error>() {
            return Some(re);
        }
        source = s.source();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as StdError;
    use std::fmt;

    /// Minimal error carrier with an optional `source`, so tests can reconstruct
    /// the kind of nested chain the updater/reqwest produce (the real cause is a
    /// link below the opaque top-level Display).
    #[derive(Debug)]
    struct ChainErr {
        msg: String,
        source: Option<Box<ChainErr>>,
    }

    impl ChainErr {
        fn leaf(msg: &str) -> Self {
            ChainErr { msg: msg.to_string(), source: None }
        }
        fn wrap(msg: &str, source: ChainErr) -> Self {
            ChainErr { msg: msg.to_string(), source: Some(Box::new(source)) }
        }
    }

    impl fmt::Display for ChainErr {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&self.msg)
        }
    }

    impl StdError for ChainErr {
        fn source(&self) -> Option<&(dyn StdError + 'static)> {
            self.source.as_ref().map(|s| s.as_ref() as &(dyn StdError + 'static))
        }
    }

    #[test]
    fn classify_dns_marker_macos_is_dns() {
        // The opaque top-level Display, with the macOS
        // getaddrinfo cause buried in the source chain.
        let err = ChainErr::wrap(
            "error sending request for url (https://github.com/.../latest.json)",
            ChainErr::wrap(
                "client error (Connect)",
                ChainErr::leaf(
                    "failed to lookup address information: nodename nor servname provided, or not known",
                ),
            ),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Dns
        );
    }

    #[test]
    fn classify_dns_marker_glibc_is_dns() {
        // Linux CI / glibc surfaces a different getaddrinfo string; the marker
        // SET must still classify it as Dns (otherwise the classifier is
        // macOS-only and CI would diverge).
        let err = ChainErr::wrap(
            "error sending request for url (https://github.com/.../latest.json)",
            ChainErr::leaf("Temporary failure in name resolution"),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Dns
        );
    }

    #[test]
    fn classify_opaque_connect_without_dns_is_unknown() {
        // The other signature: an opaque "error sending request for
        // url (...)" with NO DNS marker and no recoverable reqwest category.
        // Honest result: Unknown (we cannot prove a class from this alone — the
        // consolidated diagnosis is what splits offline vs blocked).
        let err = ChainErr::leaf(
            "error sending request for url (https://github.com/.../latest.json)",
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Unknown
        );
    }

    #[test]
    fn classify_timeout_string_is_timeout() {
        let err = ChainErr::wrap(
            "error sending request for url (https://github.com/...)",
            ChainErr::leaf("operation timed out"),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Timeout
        );
    }

    #[test]
    fn classify_connection_refused_string_is_refused() {
        let err = ChainErr::wrap(
            "error sending request for url (https://github.com/...)",
            ChainErr::leaf("Connection refused (os error 61)"),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::ConnectionRefused
        );
    }

    #[test]
    fn classify_tls_marker_is_tls() {
        let err = ChainErr::wrap(
            "error sending request for url (https://github.com/...)",
            ChainErr::leaf("invalid peer certificate: handshake failure"),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Tls
        );
    }

    #[test]
    fn classify_dns_marker_beats_tls_when_both_present() {
        // DNS is matched first by design: a DNS failure can carry a TLS-flavored
        // wrapper, but the DNS cause is the decisive one.
        let err = ChainErr::wrap(
            "tls connection error",
            ChainErr::leaf("failed to lookup address information"),
        );
        assert_eq!(
            classify_network_failure(&err as &dyn StdError),
            NetworkFailureClass::Dns
        );
    }

}
