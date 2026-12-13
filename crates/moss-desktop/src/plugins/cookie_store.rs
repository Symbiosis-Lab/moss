//! Domain-enforced cookie read/write for the engine path.
//!
//! Three-function decomposition:
//! 1. `resolve_plugin_domain` — pure manifest read; unit-testable without AppHandle.
//! 2. `get_any_webview_cookies` lives in `crate::system::window` (shared by all callers).
//! 3. `read_plugin_cookies` / `write_plugin_cookies` — ~5-line compositions using 1+2.
//!
//! Reuses [`crate::system::window::ExtractedCookie`] — the single cookie shape.

use tauri::AppHandle;

// Re-export so callers inside `plugins::engine` can import from one place.
pub use crate::system::window::ExtractedCookie;

/// Pure manifest read: load the plugin and return its declared domain.
///
/// Errors: "Failed to load plugin: ..." if the manifest is missing/unreadable;
/// "Plugin '...' has not registered a domain. Add 'domain' field to manifest.json"
/// if `domain` is absent from the manifest. Pure fn — no AppHandle required;
/// fully unit-testable against a temp project dir.
pub(crate) fn resolve_plugin_domain(
    project_path: &str,
    plugin_name: &str,
) -> Result<String, String> {
    let plugin_dir = crate::plugins::plugin_dir(project_path, plugin_name);
    let plugin = crate::plugins::discovery::load_plugin(&plugin_dir)
        .map_err(|e| format!("Failed to load plugin: {e}"))?;
    plugin.manifest.domain.ok_or_else(|| {
        format!(
            "Plugin '{plugin_name}' has not registered a domain. Add 'domain' field to manifest.json"
        )
    })
}

/// Pure manifest read of the plugin's FULL domain scope — the set of every
/// domain it operates on. Returns `manifest.domains` when present and non-empty
/// (e.g. `["matters.town", "matters.icu"]` for prod + staging Matters), else
/// falls back to the single `[manifest.domain]` (so every single-domain plugin
/// keeps unchanged behavior). Same error as [`resolve_plugin_domain`] when
/// NEITHER is declared.
///
/// Used by the scope-wide cookie clear (force-fresh login wipes EVERY
/// environment's cookies). Get/set keep using [`resolve_plugin_domain`] (the
/// single active env). Pure fn — unit-testable against a temp project dir.
pub(crate) fn resolve_plugin_domains(
    project_path: &str,
    plugin_name: &str,
) -> Result<Vec<String>, String> {
    let plugin_dir = crate::plugins::plugin_dir(project_path, plugin_name);
    let plugin = crate::plugins::discovery::load_plugin(&plugin_dir)
        .map_err(|e| format!("Failed to load plugin: {e}"))?;
    let domains = plugin.manifest.declared_domains();
    if domains.is_empty() {
        return Err(format!(
            "Plugin '{plugin_name}' has not registered a domain. Add 'domain' field to manifest.json"
        ));
    }
    Ok(domains)
}

/// Domain-enforced cookie read for the engine path. Ports the production
/// command's manifest lookup (runtime.rs:317-330): plugins read ONLY their
/// manifest-declared domain — never the whole shared store.
pub async fn read_plugin_cookies(
    app: &AppHandle,
    plugin_name: &str,
    project_path: &str,
) -> Result<Vec<ExtractedCookie>, String> {
    let domain = resolve_plugin_domain(project_path, plugin_name)?;
    crate::system::window::get_any_webview_cookies(app, &domain).await
}

/// Refuse a cookie write that carries no cookies.
///
/// The write loop iterates `cookies`, so an empty list sets nothing, and `Ok(())`
/// would tell a plugin meaning "forget this token" that it had. Naming
/// `clearPluginCookies()` in the refusal is the point — it is the verb that
/// actually removes cookies.
fn refuse_empty_cookie_write(
    cookies: &[crate::plugins::commands::CookieInput],
) -> Result<(), String> {
    if cookies.is_empty() {
        return Err(
            "set_plugin_cookie was called with no cookies, so it would store nothing. \
             To remove stored cookies, call clearPluginCookies() instead."
                .to_string(),
        );
    }
    Ok(())
}

/// Write path. The plugin persists its token via set_plugin_cookie; without
/// this, github auth breaks on the engine. Same manifest-domain enforcement; same handle chain.
pub async fn write_plugin_cookies(
    app: &AppHandle,
    plugin_name: &str,
    project_path: &str,
    cookies: Vec<crate::plugins::commands::CookieInput>,
) -> Result<(), String> {
    refuse_empty_cookie_write(&cookies)?;
    let domain = resolve_plugin_domain(project_path, plugin_name)?;
    // Resolve the first live child webview — browser-panel, action-panel, main,
    // preview — the OAuth page lives in browser-panel.
    // Webview::set_cookie exists at tauri-2.10.2
    // webview/mod.rs:2145 — no absent-fallback needed.
    use tauri::Manager;
    for label in ["browser-panel", "action-panel", "main", "preview"] {
        if let Some(wv) = app.get_webview(label) {
            return write_cookies_to_webview(&wv, &domain, &cookies);
        }
    }
    Err("no live webview to write the shared cookie store".to_string())
}

fn write_cookies_to_webview(
    wv: &tauri::Webview,
    domain: &str,
    cookies: &[crate::plugins::commands::CookieInput],
) -> Result<(), String> {
    use tauri::webview::Cookie;
    for ci in cookies {
        let cookie_domain = format!(".{domain}");
        let cookie_path = ci.path.as_deref().unwrap_or("/");
        let cookie = Cookie::build((ci.name.clone(), ci.value.clone()))
            .domain(cookie_domain)
            .path(cookie_path.to_string())
            .secure(true)
            .http_only(true)
            .build();
        wv.set_cookie(cookie)
            .map_err(|e| format!("Failed to set cookie '{}': {e}", ci.name))?;
    }
    Ok(())
}

/// Pure domain match shared by the clear path — EXACT semantics of
/// `window::extract_for_domain` (`d == domain` or a `.domain` subdomain suffix;
/// leading-dot cookie domains like `.matters.town` match via the suffix arm).
/// The fill fence (`runtime::browser::fill_panel_for_plugin`) asks the same of the panel's host.
pub(crate) fn cookie_on_domain(cookie_domain: Option<&str>, domain: &str) -> bool {
    match cookie_domain {
        Some(d) => d == domain || d.ends_with(&format!(".{domain}")),
        None => false,
    }
}

/// Clear EVERY cookie (incl. server-set httpOnly/Secure/SameSite=None cookies)
/// on the plugin's FULL domain scope from the shared WebKit store. Force-fresh
/// login: matters keeps a server session across cookies that re-issue
/// `__access_token`, so a name-specific clear is silently defeated — clear the
/// whole domain set ({matters.town, matters.icu}).
///
/// The per-OS implementation lives behind the platform seam,
/// [`crate::platform::clear_cookies_for_domains`]: macOS uses Apple's bulk,
/// identity-free `WKWebsiteDataStore.removeDataOfTypes:forDataRecords:` (which
/// removes server-set httpOnly/`SameSite=None` cookies that the old per-cookie
/// `delete_cookie` could NOT match — it round-tripped through wry's
/// `cookie_into_wkwebview`, which DROPS `SameSite`). Non-macOS uses the
/// best-effort [`clear_cookies_delete_loop`].
pub async fn clear_plugin_cookies(
    app: &AppHandle,
    plugin_name: &str,
    project_path: &str,
) -> Result<(), String> {
    let domains = resolve_plugin_domains(project_path, plugin_name)?;
    crate::platform::clear_cookies_for_domains(app, &domains)
}

/// The cross-platform per-cookie `delete_cookie` loop over the plugin's domain
/// scope — the body of the non-macOS `platform::clear_cookies_for_domains`
/// impls (windows/other). Deletes non-server cookies only; server httpOnly
/// cookies survive (the exact limitation the macOS `WKWebsiteDataStore` path
/// fixes). Lives here (not in platform/) because it has NO native code — just
/// tauri's cross-platform webview cookie API.
#[cfg(not(target_os = "macos"))]
pub(crate) fn clear_cookies_delete_loop(app: &AppHandle, domains: &[String]) -> Result<(), String> {
    use tauri::Manager;
    let on_scope = |cookie_domain: Option<&str>| -> bool {
        domains.iter().any(|d| cookie_on_domain(cookie_domain, d))
    };
    for label in ["browser-panel", "action-panel", "main", "preview"] {
        if let Some(wv) = app.get_webview(label) {
            let all = wv.cookies().map_err(|e| format!("cookies() failed: {e}"))?;
            for c in all.into_iter().filter(|c| on_scope(c.domain())) {
                wv.delete_cookie(c)
                    .map_err(|e| format!("delete_cookie failed: {e}"))?;
            }
            return Ok(());
        }
    }
    Err("no live webview to clear the shared cookie store".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty write is refused rather than reported as success, and the
    /// refusal names the verb that does remove cookies. github's `clearToken`
    /// called `setPluginCookie([])` for exactly this and cleared nothing.
    #[test]
    fn empty_cookie_write_is_refused_and_names_the_clear_verb() {
        let err = refuse_empty_cookie_write(&[])
            .expect_err("an empty cookie write stores nothing and must not report success");
        assert!(
            err.contains("clearPluginCookies()"),
            "the refusal must name the verb that actually removes cookies, got: {err}"
        );
    }

    #[test]
    fn non_empty_cookie_write_is_allowed() {
        let cookies = [crate::plugins::commands::CookieInput {
            name: "session".to_string(),
            value: "abc123".to_string(),
            domain: None,
            path: None,
        }];
        assert!(refuse_empty_cookie_write(&cookies).is_ok());
    }

    // =========================================================================
    // resolve_plugin_domain tests
    // =========================================================================

    fn make_temp_project() -> tempfile::TempDir {
        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap();
        tempfile::TempDir::new_in(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap()
    }

    #[test]
    fn resolve_plugin_domain_missing_manifest_errors() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        // No plugin dir at all → "Failed to load plugin"
        let err = resolve_plugin_domain(pp, "nonexistent_plugin")
            .expect_err("missing plugin manifest must Err");
        assert!(
            err.contains("Failed to load plugin"),
            "error must say 'Failed to load plugin'; got: {err}"
        );
    }

    #[test]
    fn resolve_plugin_domain_missing_domain_field_errors() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        // Create a manifest.json WITHOUT a domain field (but with required entry)
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("github");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"github","version":"1.0.0","entry":"main.bundle.js","capabilities":["deploy"]}"#,
        ).unwrap();
        // load_plugin also checks entry file exists
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let err = resolve_plugin_domain(pp, "github")
            .expect_err("manifest without domain must Err");
        assert!(
            err.contains("has not registered a domain"),
            "error must say 'has not registered a domain'; got: {err}"
        );
    }

    #[test]
    fn resolve_plugin_domain_returns_domain() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("github");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"github","version":"1.0.0","entry":"main.bundle.js","capabilities":["deploy"],"domain":"github.com"}"#,
        ).unwrap();
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let domain = resolve_plugin_domain(pp, "github").expect("manifest with domain must succeed");
        assert_eq!(domain, "github.com");
    }

    // =========================================================================
    // resolve_plugin_domains tests (parity with resolve_plugin_domain_*)
    // =========================================================================

    #[test]
    fn resolve_plugin_domains_missing_manifest_errors() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let err = resolve_plugin_domains(pp, "nonexistent_plugin")
            .expect_err("missing plugin manifest must Err");
        assert!(
            err.contains("Failed to load plugin"),
            "error must say 'Failed to load plugin'; got: {err}"
        );
    }

    #[test]
    fn resolve_plugin_domains_no_domain_or_domains_errors() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("github");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"github","version":"1.0.0","entry":"main.bundle.js","capabilities":["deploy"]}"#,
        ).unwrap();
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let err = resolve_plugin_domains(pp, "github")
            .expect_err("manifest without domain or domains must Err");
        assert!(
            err.contains("has not registered a domain"),
            "error must say 'has not registered a domain'; got: {err}"
        );
    }

    #[test]
    fn resolve_plugin_domains_falls_back_to_single_domain() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("github");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        // Only `domain`, no `domains` → returns [domain].
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"github","version":"1.0.0","entry":"main.bundle.js","capabilities":["deploy"],"domain":"github.com"}"#,
        ).unwrap();
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let domains = resolve_plugin_domains(pp, "github")
            .expect("manifest with only `domain` must succeed");
        assert_eq!(domains, vec!["github.com".to_string()]);
    }

    #[test]
    fn resolve_plugin_domains_returns_domains_list_when_present() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("matters");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        // `domains` present → the full scope is returned (NOT just `domain`).
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"matters","version":"1.0.0","entry":"main.bundle.js","capabilities":["syndicate"],"domain":"matters.town","domains":["matters.town","matters.icu"]}"#,
        ).unwrap();
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let domains = resolve_plugin_domains(pp, "matters")
            .expect("manifest with `domains` must succeed");
        assert_eq!(
            domains,
            vec!["matters.town".to_string(), "matters.icu".to_string()]
        );
    }

    #[test]
    fn resolve_plugin_domains_empty_list_falls_back_to_domain() {
        let tmp = make_temp_project();
        let pp = tmp.path().to_str().unwrap();
        let plugin_dir = tmp.path().join(".moss").join("plugins").join("matters");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        // An EMPTY `domains` list is ignored → falls back to `[domain]`.
        std::fs::write(
            plugin_dir.join("manifest.json"),
            r#"{"name":"matters","version":"1.0.0","entry":"main.bundle.js","capabilities":["syndicate"],"domain":"matters.town","domains":[]}"#,
        ).unwrap();
        std::fs::write(plugin_dir.join("main.bundle.js"), "// bundle").unwrap();
        let domains = resolve_plugin_domains(pp, "matters")
            .expect("empty `domains` must fall back to `[domain]`");
        assert_eq!(domains, vec!["matters.town".to_string()]);
    }

    #[test]
    fn cookie_on_domain_matches_exact_and_subdomain_only() {
        // Mirrors window::extract_for_domain semantics exactly.
        assert!(cookie_on_domain(Some("matters.town"), "matters.town"));
        assert!(cookie_on_domain(Some(".matters.town"), "matters.town"));
        assert!(cookie_on_domain(Some("server.matters.town"), "matters.town"));
        assert!(!cookie_on_domain(Some("evil-matters.town"), "matters.town"));
        assert!(!cookie_on_domain(Some("github.com"), "matters.town"));
        assert!(!cookie_on_domain(None, "matters.town"));
    }

    /// The ExtractedCookie type serializes correctly.
    #[test]
    fn extracted_cookie_serializes() {
        let c = ExtractedCookie {
            name: "__access_token".into(),
            value: "abc".into(),
            domain: "matters.town".into(),
        };
        let j = serde_json::to_string(&c).unwrap();
        assert!(
            j.contains("\"name\""),
            "serialized cookie must have a `name` key; got: {j}"
        );
        assert!(
            j.contains("__access_token"),
            "serialized cookie must contain the cookie name value; got: {j}"
        );
        assert!(
            j.contains("matters.town"),
            "serialized cookie must contain the domain; got: {j}"
        );
    }
}
