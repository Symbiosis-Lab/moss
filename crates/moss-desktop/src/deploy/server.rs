//! "Your own server" in Settings › Publishing: its rows, its Check, and the
//! publish the Publish button sends there. The engine is moss's
//! `deploy::direct`; this file only adapts it to commands.

use std::path::Path;
use std::sync::Arc;

use moss_build::build::manifest::SealedManifest;
use moss_build::deploy::direct::check::{self, Checked};
use moss_build::deploy::direct::connect;
use moss_build::deploy::direct::server::{self, Keys, Server};
use moss_build::deploy::direct::{Allow, Published};
use serde::Serialize;
use specta::Type;

use crate::deploy::progress::DeploySink;

/// Where the folder publishes, as the Server, User and Folder rows show it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ServerFields {
    pub user: String,
    /// `example.com`, or `example.com:2222` off port 22.
    pub host: String,
    pub folder: String,
}

impl From<&Server> for ServerFields {
    fn from(s: &Server) -> Self {
        let host = if s.host.contains(':') { format!("[{}]", s.host) } else { s.host.clone() };
        let host = if s.port == 22 { host } else { format!("{host}:{}", s.port) };
        ServerFields { user: s.user.clone(), host, folder: s.folder.clone() }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ServerRows {
    pub server: Option<ServerFields>,
    pub address: Option<String>,
    /// The public line to add to the server's `authorized_keys`. Made the
    /// first time it is asked for, on this computer only.
    pub key: String,
}

pub(crate) fn rows(folder: &Path) -> Result<ServerRows, String> {
    let settings = server::settings(folder)?;
    let config = moss_build::build::site_config::read_project_config(&folder.to_string_lossy())?;
    let key = Keys::on_this_computer()?.public_line(&server::publisher(folder)?, &check::label(folder))?;
    Ok(ServerRows {
        server: settings.as_ref().map(|s| ServerFields::from(&s.server)),
        address: config.site_address().ok().flatten(),
        key,
    })
}

/// Save what the Server, User and Folder rows hold, or one pasted
/// `deploy@example.com:/var/www/html` / `sftp://…` line.
pub(crate) fn save(folder: &Path, text: &str) -> Result<ServerFields, String> {
    let parsed = Server::parse(text)?;
    server::save_server(folder, &parsed)?;
    Ok(ServerFields::from(&parsed))
}

/// Save the Address row: `[site].url`, which the build bakes into links and
/// the publish reports. It replaces an older `[site].domain`, which would
/// otherwise name a second host. Empty clears it.
pub(crate) fn save_address(folder: &Path, url: &str) -> Result<(), String> {
    use moss_build::vault::config::{edit_config, subtable};
    let url = url.trim();
    if !url.is_empty() {
        moss_build::build::site_url::SiteUrl::parse(url).map_err(|e| e.to_string())?;
    }
    edit_config(folder, |root| {
        let site = subtable(root, "site")?;
        site.remove("domain");
        match url {
            "" => site.remove("url"),
            url => site.insert("url".into(), toml::Value::String(url.into())),
        };
        Ok(())
    })
}

pub(crate) async fn run_check(folder: &Path, trust: Option<&str>) -> Result<Checked, String> {
    check::check(folder, &Keys::on_this_computer()?, trust).await
}

/// Connect: sign in once as the person's own ssh does (or with the server's
/// password, held for this sign-in only) and add moss's key, then check.
pub(crate) async fn run_connect(folder: &Path, password: Option<String>) -> Result<Checked, String> {
    let password = password.filter(|p| !p.is_empty()).map(connect::Password::new);
    connect::connect(folder, &Keys::on_this_computer()?, password).await
}

/// Publish what the watcher sealed. A server whose key was never trusted is
/// checked first, so a refusal reads as Check's sentence for the failed step.
pub(crate) async fn publish(
    folder: &Path,
    sealed: Option<&SealedManifest>,
    ports: &dyn moss_build::build::ports::deploy::DeployPorts,
    sink: &Arc<dyn DeploySink>,
) -> Result<(crate::plugins::DeploymentInfo, Published), String> {
    let keys = Keys::on_this_computer()?;
    if server::settings(folder)?.is_some_and(|s| s.host_key.is_none()) {
        let checked = check::check(folder, &keys, None).await?;
        if !checked.passed() {
            return Err(checked.steps.last().map(|s| s.text.clone()).unwrap_or_default());
        }
    }
    check::publish_sealed(folder, sealed, &keys, ports, sink, Allow::default()).await
}

/// A landed server publish in the shape the publish panel reads from a
/// plugin.
pub(crate) fn landed(deployment: crate::plugins::DeploymentInfo) -> crate::plugins::DeployResult {
    crate::plugins::DeployResult::Completed {
        result: crate::plugins::HookResult {
            success: true,
            message: None,
            toast: None,
            context: None,
            deployment: Some(deployment),
            setup: None,
            copy: None,
        },
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_server_rows(state: tauri::State<'_, crate::state::AppState>) -> Result<ServerRows, String> {
    rows(&state.require_project_path()?)
}

#[tauri::command]
#[specta::specta]
pub async fn save_server(state: tauri::State<'_, crate::state::AppState>, text: String) -> Result<ServerFields, String> {
    save(&state.require_project_path()?, &text)
}

#[tauri::command]
#[specta::specta]
pub async fn save_server_address(state: tauri::State<'_, crate::state::AppState>, url: String) -> Result<(), String> {
    save_address(&state.require_project_path()?, &url)
}

#[tauri::command]
#[specta::specta]
pub async fn check_server(
    state: tauri::State<'_, crate::state::AppState>,
    trust: Option<String>,
) -> Result<Checked, String> {
    run_check(&state.require_project_path()?, trust.as_deref()).await
}

#[tauri::command]
#[specta::specta]
pub async fn connect_server(
    state: tauri::State<'_, crate::state::AppState>,
    password: Option<String>,
) -> Result<Checked, String> {
    run_connect(&state.require_project_path()?, password).await
}
