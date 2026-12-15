//! Route the updater the way the browser goes: the system proxy for the update
//! host, or a direct connection, never the stale proxy environment variables.

use tauri_plugin_updater::UpdaterBuilder;

/// The origin (`scheme://host[:port]/`) of the updater's configured endpoint —
/// the unit proxy resolution keys on. Proxy rules are per-host (split tunnels),
/// and a tauri updater endpoint may be `{{...}}`-templated in its path/query at
/// runtime, so we strip to the origin: it decides the route and is always a
/// clean absolute URL for the CFNetwork resolver, even when the full templated
/// URL is not.
fn endpoint_origin(endpoint: &str) -> Option<String> {
    let u = url::Url::parse(endpoint).ok()?;
    let host = u.host_str()?;
    Some(match u.port() {
        Some(port) => format!("{}://{}:{}/", u.scheme(), host, port),
        None => format!("{}://{}/", u.scheme(), host),
    })
}

/// The browser/system proxy for the updater endpoint's host, or `None` for a
/// direct connection. Wraps the same resolver the seta/deploy client and the
/// ureq download path use (`crate::system::proxy`), so the updater matches the
/// WKWebView's routing behind a split-tunnel VPN / GFW proxy.
fn resolve_updater_proxy(endpoint: &str) -> Option<url::Url> {
    let origin = endpoint_origin(endpoint)?;
    let proxy = crate::system::proxy::resolve_proxy_for_url(&origin)?;
    url::Url::parse(&proxy).ok()
}

/// The updater's configured endpoint URL (the GitHub `latest.json`), read from
/// tauri.conf.json (`plugins.updater.endpoints[0]`) so proxy resolution targets
/// the real update host and never drifts from the shipped config.
///
/// `None` in a build that takes no updates (`tauri.test-build.conf.json`).
pub(super) fn updater_endpoint(app: &tauri::AppHandle) -> Option<String> {
    first_endpoint(app.config().plugins.0.get("updater")?)
}

fn first_endpoint(updater: &serde_json::Value) -> Option<String> {
    updater.get("endpoints")?.get(0)?.as_str().map(str::to_string)
}

/// Match the browser's proxy for the update host, applying it to `builder`.
///
/// The updater plugin's internal reqwest client defaults to
/// `auto_sys_proxy = true`, which reads the stale `http_proxy`/`https_proxy`
/// env vars — the LAST moss HTTP path still doing so, and why the update check
/// also failed behind the GFW while the browser reached GitHub through the
/// user's proxy. BOTH branches here disable that env auto-detection (reqwest
/// clears `auto_sys_proxy` the moment a proxy or `no_proxy` is set explicitly),
/// so env vars never leak in either state:
///   * `Some(proxy)` → route through the browser's proxy for this host.
///   * `None`        → `.no_proxy()`: connect DIRECT and ignore the env vars,
///                     matching the browser when the system proxy is off.
/// The plugin takes a single `Url` (not a per-request closure like reqwest's
/// `Proxy::custom`), which is fine — the updater hits one host, resolved fresh
/// on every check, so it still follows a live proxy change.
pub(super) fn apply_system_proxy(app: &tauri::AppHandle, builder: UpdaterBuilder) -> UpdaterBuilder {
    match updater_endpoint(app).as_deref().and_then(resolve_updater_proxy) {
        Some(proxy) => builder.proxy(proxy),
        None => builder.no_proxy(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped GitHub endpoint must reduce to its bare origin — the host the
    /// per-URL proxy resolution keys on (its path is irrelevant to routing).
    #[test]
    fn endpoint_origin_strips_path_to_scheme_host() {
        assert_eq!(
            endpoint_origin(
                "https://github.com/Symbiosis-Lab/moss/releases/latest/download/latest.json"
            )
            .as_deref(),
            Some("https://github.com/")
        );
    }

    /// A `{{...}}`-templated endpoint with an explicit port must still yield a
    /// clean origin (the full templated URL would not parse for CFNetwork, but
    /// only scheme+host+port decide the proxy route).
    #[test]
    fn endpoint_origin_keeps_port_and_survives_templated_path() {
        assert_eq!(
            endpoint_origin(
                "https://updates.example.com:8443/{{target}}/{{arch}}/{{current_version}}/latest.json"
            )
            .as_deref(),
            Some("https://updates.example.com:8443/")
        );
    }

    #[test]
    fn only_the_shipped_config_names_an_update_endpoint() {
        let updater = |config: &str| {
            serde_json::from_str::<serde_json::Value>(config).unwrap()["plugins"]["updater"].clone()
        };
        let shipped = updater(include_str!("../../tauri.conf.json"));
        let test_build = updater(include_str!("../../tauri.test-build.conf.json"));
        assert!(first_endpoint(&shipped).is_some());
        // Present and empty: a missing key would inherit the shipped endpoint.
        assert_eq!(test_build["endpoints"], serde_json::json!([]));
        assert_eq!(first_endpoint(&test_build), None);
    }

    #[test]
    fn endpoint_origin_none_for_unparseable() {
        assert!(endpoint_origin("not a url").is_none());
    }

    /// Drives the `None` → `.no_proxy()` decision in `apply_system_proxy`: an
    /// unparseable endpoint yields no proxy, so the updater connects direct AND
    /// (crucially) ignores the stale env proxy — the leak this fix closes.
    #[test]
    fn resolve_updater_proxy_none_for_unparseable_endpoint() {
        assert!(resolve_updater_proxy("not a url").is_none());
    }
}
