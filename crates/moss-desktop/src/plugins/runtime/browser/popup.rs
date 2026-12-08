//! What a platform's sign-in page needs from the browser panel: pop-ups for "Continue with
//! Google" or "Sign in with Apple", and a user agent providers recognise.
//!
//! Both get one sign-in profile, `with_sign_in_profile!`: that agent, and no WebAuthn.
//!
//! A pop-up is built from the opener's configuration, so it shares the panel's cookie jar and
//! keeps `window.opener`, through which the provider answers. It also shares the panel's
//! script controller, and wry removes the controller's `ipc` handler when any webview on it is
//! dropped, so a pop-up is only hidden while its panel lives and is destroyed with the panel.

use std::sync::atomic::{AtomicU64, Ordering};

use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::Manager;

const LABEL_PREFIX: &str = "browser-panel-popup-";

/// WebAuthn hidden from the page. An unentitled WKWebView has
/// `PublicKeyCredential` but rejects every `navigator.credentials.get`, so a
/// provider that sees it offers a passkey that cannot run and then falls to
/// its phone-over-Bluetooth path. Without it the provider offers a password.
/// The wrap goes on `CredentialsContainer.prototype`: a property set on
/// `navigator.credentials` itself is lost when WebKit collects that wrapper.
/// It runs in every frame, so a provider's cross-origin sign-in button sees
/// none either. A pop-up shares its opener's script controller, so this may
/// run twice in one page and must stay idempotent.
const NO_WEBAUTHN_SCRIPT: &str = r#"
(function () {
  delete window.PublicKeyCredential;
  var proto = window.CredentialsContainer && CredentialsContainer.prototype;
  if (!proto || proto.get.name === "refusePublicKey") return;
  function wrap(original) {
    return function refusePublicKey(options) {
      if (options && options.publicKey) return Promise.reject(new DOMException("The operation is not supported.", "NotSupportedError"));
      return original.apply(this, arguments);
    };
  }
  proto.get = wrap(proto.get);
  proto.create = wrap(proto.create);
})();
"#;

/// The sign-in profile, on the panel and on every pop-up: the agent providers
/// recognise, and no WebAuthn.
macro_rules! with_sign_in_profile {
    ($builder:expr) => {{
        let builder = $builder.initialization_script_for_all_frames(NO_WEBAUTHN_SCRIPT);
        match user_agent() {
            Some(agent) => builder.user_agent(agent),
            None => builder,
        }
    }};
}

/// The panel opens its pop-ups here and has the sign-in profile.
pub(super) fn attach(builder: tauri::webview::WebviewBuilder<tauri::Wry>, app: &tauri::AppHandle) -> tauri::webview::WebviewBuilder<tauri::Wry> {
    let app = app.clone();
    with_sign_in_profile!(builder.on_new_window(move |url, features| open(&app, url, features)))
}

/// The same profile, and no pop-up.
pub(super) fn refuse(builder: tauri::webview::WebviewBuilder<tauri::Wry>) -> tauri::webview::WebviewBuilder<tauri::Wry> {
    with_sign_in_profile!(builder.on_new_window(|_, _| NewWindowResponse::Deny))
}

fn open(app: &tauri::AppHandle, url: url::Url, features: NewWindowFeatures) -> NewWindowResponse<tauri::Wry> {
    if !crate::vault::ghost_browser::allow_navigation(&url) {
        return NewWindowResponse::Deny;
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let label = format!("{LABEL_PREFIX}{}", NEXT.fetch_add(1, Ordering::Relaxed));
    log::info!(target: "plugin", "[browser-panel] pop-up {label} → {}", url.origin().ascii_serialization());
    // The opener's configuration navigates the new webview to `url` itself.
    let blank = tauri::WebviewUrl::External("about:blank".parse().expect("about:blank parses"));
    let builder = crate::system::window_controller::webview_window_builder(app, &label, blank)
        .window_features(features)
        .title(url.host_str().unwrap_or_default())
        .on_navigation(crate::vault::ghost_browser::allow_navigation)
        .on_new_window({
            let app = app.clone();
            move |url, features| open(&app, url, features)
        });
    match with_sign_in_profile!(builder).build() {
        Ok(window) => {
            let _ = window.with_webview(|native| crate::platform::isolate_page_from_user_fonts(&native));
            let hide = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = hide.hide();
                }
            });
            NewWindowResponse::Create { window }
        }
        Err(e) => {
            log::warn!(target: "plugin", "[browser-panel] pop-up {label} failed: {e}");
            log_failure(&url, "PopupFailed");
            NewWindowResponse::Deny
        }
    }
}

/// The one line Help → Send Logs carries when sign-in fails: where, never
/// what. A sign-in URL's query and fragment carry codes and state, so only the
/// host and path are written, and `error` is a name moss chose, never page text.
pub(crate) fn log_failure(url: &url::Url, error: &str) {
    log::info!(target: "plugin", "{}", failure_line(url, error));
}

fn failure_line(url: &url::Url, error: &str) -> String {
    format!("[sign-in] {} {} {error}", url.host_str().unwrap_or("-"), url.path())
}

fn popups(app: &tauri::AppHandle) -> impl Iterator<Item = (String, tauri::WebviewWindow)> {
    app.webview_windows().into_iter().filter(|(label, _)| label.starts_with(LABEL_PREFIX))
}

/// The panel moved on, so its pop-ups are done.
pub(super) fn hide_all(app: &tauri::AppHandle) {
    for (_, window) in popups(app) {
        let _ = window.hide();
    }
}

/// The panel is going: its pop-ups go with it.
pub(super) fn destroy_all(app: &tauri::AppHandle) {
    for (label, window) in popups(app) {
        log::info!(target: "plugin", "[browser-panel] pop-up {label} closed");
        // allow:window-destroy a sign-in pop-up, never `main`
        let _ = window.destroy();
    }
}

/// Safari's own user agent on macOS. WKWebView's default one has no Safari token, and
/// Google sends it to the reduced sign-in it keeps for browsers it does not recognise.
fn user_agent() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    {
        static AGENT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        AGENT
            .get_or_init(|| {
                let info = plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist").ok()?;
                let version = info.as_dictionary()?.get("CFBundleShortVersionString")?.as_string()?;
                Some(format!(
                    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{version} Safari/605.1.15"
                ))
            })
            .as_deref()
    }
    #[cfg(not(target_os = "macos"))]
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failure_line_keeps_the_host_and_path_and_drops_the_query_and_fragment() {
        let url = url::Url::parse("https://accounts.google.com/o/oauth2/auth?code=abc&state=xyz#frag").unwrap();
        let line = super::failure_line(&url, "NotAllowedError");
        assert_eq!(line, "[sign-in] accounts.google.com /o/oauth2/auth NotAllowedError");
        for secret in ["code=", "state=", "abc", "xyz", "frag"] {
            assert!(!line.contains(secret), "{secret} reached the log: {line}");
        }
    }
}
