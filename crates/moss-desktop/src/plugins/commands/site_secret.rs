//! A plugin's `site_settings.secrets`: a credential for this site that one
//! moss service needs, such as a calendar's secret address.
//!
//! The value crosses the IPC seam once, from the tab's field into
//! [`set_plugin_site_secret`], and no command returns it. moss's copy lives in
//! the plugin secret store (outside every synced place), keyed to the site, so
//! a provider that lost it can be sent it again; the service keeps the working
//! copy and answers only its state.

use moss_build::plugins::contributions::site_action::{declared, manifest_of, resolve_call, NOT_PUBLISHED};
use crate::state::AppState;
use crate::system::window_controller::require_app_shell;
use moss_build::identity::keystore::Scope;
use moss_build::identity::secrets::SecretStore;
use serde::{Deserialize, Serialize};
use tauri::State;

/// Whether the service holds a value, and whether its owner disconnected it.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Held {
    None,
    Set,
    Forgotten,
}

/// Why the service's last use of the value failed.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SecretError {
    /// The value no longer works, such as a calendar address that was reset.
    Gone,
    Unreadable,
}

/// The service's answer to `GET` and `POST` on the secret's path.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub(crate) struct ServiceState {
    pub state: Held,
    pub fingerprint: Option<String>,
    pub read_at: Option<i64>,
    pub error: Option<SecretError>,
}

/// What the tab draws: never the value.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct SiteSecretStatus {
    pub connected: bool,
    /// The value's host, from this computer's copy; none when another computer set it.
    pub host: Option<String>,
    pub read_at: Option<i64>,
    pub error: Option<SecretError>,
}

/// What the local copy should do, given the service's state.
#[derive(Debug, PartialEq)]
pub(crate) enum Reconcile {
    Keep,
    /// The service has none (a new provider, or one that lost it): send ours.
    Resend,
    /// Someone disconnected or replaced it elsewhere: ours is stale.
    Drop,
}

pub(crate) fn fingerprint(value: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(value.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn reconcile(service: &ServiceState, local: Option<&str>) -> Reconcile {
    match (service.state, local) {
        (Held::None, Some(_)) => Reconcile::Resend,
        (Held::Forgotten, Some(_)) => Reconcile::Drop,
        (Held::Set, Some(value)) if service.fingerprint.as_deref() != Some(fingerprint(value).as_str()) => Reconcile::Drop,
        _ => Reconcile::Keep,
    }
}

fn status(service: &ServiceState, local: Option<&str>) -> SiteSecretStatus {
    let host = local.and_then(|v| url::Url::parse(v).ok()).and_then(|u| u.host_str().map(str::to_string));
    SiteSecretStatus { connected: service.state == Held::Set, host, read_at: service.read_at, error: service.error }
}

/// One site's secret as the commands see it: the service's copy and this computer's.
pub(crate) trait SecretSite {
    async fn fetch(&self) -> Result<ServiceState, String>;
    async fn send(&self, value: Option<&str>) -> Result<ServiceState, String>;
    fn local(&self) -> Result<Option<String>, String>;
    fn keep(&self, value: Option<&str>) -> Result<(), String>;
}

/// The body of [`set_plugin_site_secret`], shared with its tests.
pub(crate) async fn set(site: &impl SecretSite, value: Option<&str>) -> Result<SiteSecretStatus, String> {
    let answer = site.send(value).await?;
    site.keep(value)?;
    Ok(status(&answer, value))
}

/// The body of [`plugin_site_secret_status`], shared with its tests.
pub(crate) async fn open(site: &impl SecretSite) -> Result<SiteSecretStatus, String> {
    let local = site.local()?;
    let answer = site.fetch().await?;
    match reconcile(&answer, local.as_deref()) {
        Reconcile::Keep => Ok(status(&answer, local.as_deref())),
        Reconcile::Drop => {
            site.keep(None)?;
            Ok(status(&answer, None))
        }
        Reconcile::Resend => Ok(status(&site.send(local.as_deref()).await?, local.as_deref())),
    }
}

/// The store entry: the plugin's own scope, one key per site and secret.
fn entry(plugin: &str, site: &str, id: &str) -> Result<(Scope, String), String> {
    let scope = Scope::plugin(plugin).map_err(|e| format!("could not reach the credential store: {e:?}"))?;
    Ok((scope, format!("site.{site}.{id}")))
}

/// Where the secret is sent, and the store entry this folder's copy lives at.
struct Target {
    client: crate::domain::seta::client::MossSetaClient,
    path: String,
    store: SecretStore,
    scope: Scope,
    key: String,
    pattern: Option<String>,
}

fn target(state: &AppState, plugin: &str, id: &str) -> Result<Target, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let (manifest, dir) = manifest_of(&project_path, plugin)?;
    let secret = declared(&manifest)?.secret(id).cloned().ok_or_else(|| format!("plugin `{plugin}` declares no secret `{id}`"))?;
    let folder = moss_build::plugins::contributions::public_data::FillContext::for_folder(&project_path);
    let (base, path) = resolve_call(&manifest, &dir, &secret.service, &secret.path, &folder)?;
    let site = folder.site_id.clone().ok_or(NOT_PUBLISHED)?;
    let (scope, key) = entry(plugin, &site, id)?;
    let identity = state.resolve_identity()?;
    Ok(Target {
        client: crate::domain::seta::client::MossSetaClient::with_identity_and_url(&identity, &base),
        path,
        store: SecretStore::require("a site secret")?,
        scope,
        key,
        pattern: secret.pattern,
    })
}

impl SecretSite for Target {
    async fn fetch(&self) -> Result<ServiceState, String> {
        self.client.get_json(&self.path).await.map_err(|e| e.to_string())
    }

    async fn send(&self, value: Option<&str>) -> Result<ServiceState, String> {
        self.client.post_json(&self.path, &serde_json::json!({ "value": value })).await.map_err(|e| e.to_string())
    }

    fn local(&self) -> Result<Option<String>, String> {
        self.store.get(&self.scope, &self.key).map_err(|e| format!("could not read the credential store: {e:?}"))
    }

    fn keep(&self, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(v) => self.store.set(&self.scope, &self.key, v),
            None => self.store.remove(&self.scope, &self.key),
        }
        .map_err(|e| format!("could not write the credential store: {e:?}"))
    }
}

/// Connect, replace (`Some`) or disconnect (`None`). The local copy changes
/// only after the service has taken the change.
#[tauri::command]
#[specta::specta]
pub async fn set_plugin_site_secret(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    id: String,
    value: Option<String>,
) -> Result<SiteSecretStatus, String> {
    require_app_shell(webview.label(), "a plugin's site secret")?;
    let t = target(&state, &plugin, &id)?;
    let value = value.map(|v| v.trim().to_string());
    if let (Some(v), Some(pattern)) = (&value, &t.pattern) {
        if !regex::Regex::new(pattern).is_ok_and(|re| re.is_match(v)) {
            return Err("pattern".into());
        }
    }
    set(&t, value.as_deref()).await
}

/// The service's state, after bringing this computer's copy in line with it.
#[tauri::command]
#[specta::specta]
pub async fn plugin_site_secret_status(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    id: String,
) -> Result<SiteSecretStatus, String> {
    require_app_shell(webview.label(), "a plugin's site secret")?;
    open(&target(&state, &plugin, &id)?).await
}

#[cfg(test)]
#[path = "site_secret_tests.rs"]
mod tests;
