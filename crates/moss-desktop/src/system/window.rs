//! Window management utilities for preview windows
//!
//! Provides shared logic for creating and configuring preview windows with
//! build configuration injection, and the domain filter every cookie reader
//! shares.

use tauri::{AppHandle, Manager};
use serde::{Serialize, Deserialize};
use specta::Type;

/// The part of the preview webview's init script that does not depend on a
/// folder: locale, the morph flag, the crash reporter's DSN and the app version
/// (`window.__MOSS_APP__`), and the two chrome metrics. Every preview starts on
/// this alone and shows "Starting moss" until `preview_page` brings the folder.
pub fn generate_shell_init_script(locale: &str, version: &str) -> String {
    format!(
        r#"
          {}
          window.__MOSS_APP__ = {{ sentry_dsn: {}, version: {} }};
          // Authoritative titlebar height and window corner radius from Rust;
          // tokens.css carries matching fallbacks for standalone CSS preview.
          document.documentElement.style.setProperty('--moss-titlebar-height', '{}px');
          document.documentElement.style.setProperty('--moss-window-radius', '{}px');
        "#,
        app_shell_globals(locale),
        // Empty where the Rust half has nowhere to report either.
        serde_json::Value::from(crate::sentry_integration::dsn().unwrap_or_default()),
        serde_json::Value::from(version),
        crate::system::utils::TITLEBAR_HEIGHT as u32,
        crate::system::utils::WINDOW_CORNER_RADIUS as u32,
    )
}

/// The globals every app webview starts with: the language, the morph flag
/// (Rust drives the editor's open sweep; MOSS_RUST_MORPH=0 restores the JS
/// morph) and, on Linux, `__MOSS_BUTTON_LAYOUT__`, the desktop's window-button
/// layout that `applyOwnTitlebarClass` places moss's own buttons by.
pub fn app_shell_globals(locale: &str) -> String {
    let layout = crate::platform::window_button_layout()
        .map(|layout| format!(" window.__MOSS_BUTTON_LAYOUT__ = {};", serde_json::Value::from(layout)))
        .unwrap_or_default();
    format!(
        "window.__MOSS_LOCALE__ = {:?}; window.__MOSS_RUST_MORPH__ = {};{layout}",
        locale,
        if crate::system::utils::rust_morph_enabled() { "true" } else { "false" },
    )
}

/// Result of cookie extraction from a webview
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ExtractedCookie {
    /// Cookie name
    pub name: String,
    /// Cookie value
    pub value: String,
    /// Cookie domain
    pub domain: String,
}

/// Pure domain filter shared by every cookie reader: `d == domain`, or a
/// subdomain match via a ".domain" suffix. It was extracted from an inline
/// filter in a second cookie reader that has since been deleted, leaving this
/// the one owner of the rule.
pub(crate) fn extract_for_domain(
    all: Vec<tauri::webview::Cookie<'static>>,
    domain: &str,
) -> Vec<ExtractedCookie> {
    all.into_iter()
        .filter(|c| {
            c.domain()
                .map(|d| d == domain || d.ends_with(&format!(".{domain}")))
                .unwrap_or(false)
        })
        .map(|c| ExtractedCookie {
            name: c.name().to_string(),
            value: c.value().to_string(),
            domain: c.domain().unwrap_or(domain).to_string(),
        })
        .collect()
}

/// Read `domain`'s cookies through ANY live webview. The WebKit store is
/// PROCESS-SHARED (wry: WKWebsiteDataStore::defaultDataStore; moss sets neither
/// incognito nor an identifier) so any handle sees the same cookies. NOTE:
/// get_webview_window only resolves WebviewWindows — child webviews
/// (browser-panel/action-panel/main/preview) need get_webview; the old action-panel fallback
/// was dead code. wry's cookies() has a HARD 1s timeout pumping the main run
/// loop — treat TimedOut during heavy main-thread traffic as transient, not as
/// auth failure (reading cookies natively via objc2 is deferred).
pub(crate) async fn get_any_webview_cookies(
    app: &AppHandle,
    domain: &str,
) -> Result<Vec<ExtractedCookie>, String> {
    for label in ["browser-panel", "action-panel", "main", "preview"] {
        if let Some(wv) = app.get_webview(label) {
            let all = wv.cookies().map_err(|e| format!("cookies() failed: {e}"))?;
            return Ok(extract_for_domain(all, domain));
        }
    }
    Err("no live webview to read the shared cookie store".to_string())
}


#[cfg(test)]
mod tests {
    use super::*;

    // =========================================================================
    // extract_for_domain tests
    // =========================================================================

    fn make_cookie(name: &str, value: &str, domain: Option<&str>) -> tauri::webview::Cookie<'static> {
        use tauri::webview::Cookie;
        let mut b = Cookie::build((name.to_string(), value.to_string()));
        if let Some(d) = domain {
            b = b.domain(d.to_string());
        }
        b.build()
    }

    #[test]
    fn extract_for_domain_exact_match() {
        let cookies = vec![
            make_cookie("__token", "abc", Some("matters.town")),
            make_cookie("other", "xyz", Some("github.com")),
        ];
        let result = extract_for_domain(cookies, "matters.town");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "__token");
        assert_eq!(result[0].domain, "matters.town");
    }

    #[test]
    fn extract_for_domain_subdomain_match() {
        // ".matters.town" — the subdomain form the cookie store uses
        let cookies = vec![
            make_cookie("sid", "val", Some(".matters.town")),
            make_cookie("unrelated", "v", Some("other.com")),
        ];
        let result = extract_for_domain(cookies, "matters.town");
        assert_eq!(result.len(), 1, "subdomain form .matters.town must match matters.town");
        assert_eq!(result[0].name, "sid");
    }

    #[test]
    fn extract_for_domain_non_match_no_dot() {
        // "mymatters.town" must NOT match "matters.town" — suffix needs the dot
        let cookies = vec![
            make_cookie("tok", "v", Some("mymatters.town")),
        ];
        let result = extract_for_domain(cookies, "matters.town");
        assert!(result.is_empty(), "mymatters.town must NOT match matters.town (no leading dot)");
    }

    #[test]
    fn extract_for_domain_no_domain_excluded() {
        // A cookie with no domain set must be excluded
        let cookies = vec![
            make_cookie("nodomain", "v", None),
        ];
        let result = extract_for_domain(cookies, "matters.town");
        assert!(result.is_empty(), "cookie with no domain must be excluded");
    }

    // =========================================================================

    #[test]
    fn the_shell_script_carries_everything_but_the_folder() {
        let shell = generate_shell_init_script("de", "0.7.9");
        assert!(shell.contains("window.__MOSS_LOCALE__ = \"de\""));
        assert!(shell.contains("window.__MOSS_APP__"));
        assert!(shell.contains("--moss-titlebar-height"));
        assert!(shell.contains(&format!("'{}px'", crate::system::utils::TITLEBAR_HEIGHT as u32)));
        assert!(shell.contains("--moss-window-radius"));
        assert!(shell.contains(&format!("'{}px'", crate::system::utils::WINDOW_CORNER_RADIUS as u32)));
        // The folder comes from `preview_page`, for a reload must find the
        // current one and an init script never changes.
        assert!(!shell.contains("__MOSS_BUILD_CONFIG__"));
    }

    #[test]
    fn test_generate_init_script_injects_sentry_dsn() {
        let script = generate_shell_init_script("en", "0.7.9");
        assert!(script.contains("sentry_dsn: \"\""), "a test build has nowhere to report: {script}");
        // version must also be present so the TS frontend can form the release string.
        assert!(
            script.contains("version"),
            "version field must be present in __MOSS_APP__"
        );
        assert!(
            script.contains("0.7.9"),
            "version value must be injected into __MOSS_APP__"
        );
    }

}
