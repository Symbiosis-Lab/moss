//! The settings side of the plugin secret store: moss writing what the user typed.
//!
//! The plugin side is host functions reached from the engine, where the calling
//! plugin is structural. These are the other half — the credential modal and the
//! settings page — where the plugin id comes from what the user is looking at,
//! and moss is the one doing the collecting. There is deliberately no read
//! command: the frontend renders stored-or-not and never the value, so a
//! screenshot of the settings page cannot leak a token.
//!
//! **`plugin` is a parameter here, so the caller has to be one moss trusts.**
//! On the engine seam the scope is the calling plugin's own Context and cannot
//! be forged. On this seam it is an argument, and every webview moss opens
//! reaches the same command set — including a plugin's action panel and
//! `plugin-runtime` — so without a caller check a plugin webview could write or
//! erase any other plugin's credential by naming it. The check is the shell's
//! label ([`require_app_shell`]), the same gate `nested_site_guard::wire` and
//! `plugins::runtime::binary` already use.
//!
//! Storage, scoping and the reject-erases rule live in
//! [`moss_build::identity::secrets`].

use crate::system::window_controller::require_app_shell;
use moss_build::identity::keystore::Scope;
use moss_build::identity::secrets::SecretStore;

/// Store what the user typed into moss's credential field.
#[tauri::command]
#[specta::specta]
pub fn set_plugin_secret(
    webview: tauri::Webview,
    plugin: String,
    key: String,
    value: String,
) -> Result<(), String> {
    set_plugin_secret_from(webview.label(), &plugin, &key, &value)
}

/// [`set_plugin_secret`] with the caller's label passed in, so the refusal is
/// testable without a live `tauri::Webview`.
fn set_plugin_secret_from(
    label: &str,
    plugin: &str,
    key: &str,
    value: &str,
) -> Result<(), String> {
    require_app_shell(label, "storing a plugin credential")?;
    let scope = Scope::plugin(plugin).map_err(|e| format!("could not store the credential: {e:?}"))?;
    SecretStore::require("set_plugin_secret")?
        .set(&scope, key, value)
        .map_err(|e| format!("could not store the credential: {e:?}"))
}

/// Forget the stored credential — the settings page's Remove, and the same
/// erase a plugin's `rejectSecret` performs.
#[tauri::command]
#[specta::specta]
pub fn clear_plugin_secret(
    webview: tauri::Webview,
    plugin: String,
    key: String,
) -> Result<(), String> {
    clear_plugin_secret_from(webview.label(), &plugin, &key)
}

/// [`clear_plugin_secret`] with the caller's label passed in.
fn clear_plugin_secret_from(label: &str, plugin: &str, key: &str) -> Result<(), String> {
    require_app_shell(label, "removing a plugin credential")?;
    let scope = Scope::plugin(plugin).map_err(|e| format!("could not remove the credential: {e:?}"))?;
    SecretStore::require("clear_plugin_secret")?
        .remove(&scope, key)
        .map_err(|e| format!("could not remove the credential: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin's own webview may not name another plugin's credential.
    ///
    /// The refusal has to come BEFORE the store is touched — these tests run
    /// against the developer's real app-support directory, and the whole point
    /// is that a refused call writes nothing there.
    #[test]
    fn a_plugin_webview_cannot_write_read_or_erase_a_credential() {
        for label in ["plugin-runtime", "action-panel", "browser-panel", "main"] {
            let err = set_plugin_secret_from(label, "ipfs", "pinata_jwt", "stolen")
                .expect_err("only moss's own shell may store a credential");
            assert!(err.contains(label), "{err}");

            clear_plugin_secret_from(label, "ipfs", "pinata_jwt")
                .expect_err("only moss's own shell may erase a credential");
        }
    }
}
