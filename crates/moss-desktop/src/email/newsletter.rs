//! The site's newsletter provider: the folder's `[channels.email] provider`
//! line and seta's connection record, the two halves of one state. The seta
//! calls are moss-build's (`seta::newsletter`), shared with `moss provider`.

use crate::email::client::EmailClient;
use moss_build::build::site_config::read_project_config;
use moss_build::vault::config::save_newsletter_provider;
use serde::Serialize;

pub use moss_build::seta::newsletter::{
    ConnectAnswer, Connected, Connection, ConnectionState, FromMoss, FromMossAbout, ListPick, NewsletterRefusal, Pause,
    ReplacedKey, Sender, SenderAnswer, SenderSource, ServiceList, SetaNewsletter,
};

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct NewsletterStatus {
    /// `[channels.email] provider`; `None` is seta alone.
    pub service: Option<String>,
    /// `None` when seta was not reached, or the site is not published yet.
    pub seta: Option<SetaNewsletter>,
}

/// `[channels.email] provider`, read as the build reads it.
pub(crate) fn named_provider(project_path: &str) -> Result<Option<String>, String> {
    read_project_config(project_path)?.newsletter_service().transpose()
}

pub(crate) async fn read_status(client: Option<&EmailClient>, project_path: &str) -> Result<NewsletterStatus, String> {
    let service = named_provider(project_path)?;
    let seta = match client {
        Some(client) => match client.seta().newsletter_status(client.site_id()).await {
            Ok(s) => Some(s),
            Err(e) => {
                log::warn!(target: "email", "newsletter status not read: {e}");
                None
            }
        },
        None => None,
    };
    Ok(NewsletterStatus { service, seta })
}

/// seta forgets the connection first, so a refused call leaves the line, and
/// the row, as they were.
pub(crate) async fn disconnect_with(client: &EmailClient, project_path: &str) -> Result<(), String> {
    client.seta().newsletter_disconnect(client.site_id()).await.map_err(|e| e.to_string())?;
    save_newsletter_provider(project_path, None)
}

#[tauri::command]
#[specta::specta]
pub async fn newsletter_status(project_path: String) -> Result<NewsletterStatus, String> {
    let client = super::commands::make_client(&project_path).ok();
    read_status(client.as_ref(), &project_path).await
}

/// Writes or removes `[channels.email] provider`; the name is a plugin's.
#[tauri::command]
#[specta::specta]
pub async fn newsletter_set_service(project_path: String, service: Option<String>) -> Result<(), String> {
    save_newsletter_provider(&project_path, service.as_deref())
}

#[tauri::command]
#[specta::specta]
pub async fn newsletter_connect(project_path: String, key: String, list: Option<ListPick>) -> Result<ConnectAnswer, String> {
    match super::commands::make_client(&project_path) {
        Ok(client) => client.seta().newsletter_connect(client.site_id(), &key, list).await,
        Err(e) => {
            log::warn!(target: "email", "newsletter connect: no client: {e}");
            Ok(ConnectAnswer::Refused { refused: NewsletterRefusal::Unreachable })
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn newsletter_pick_sender(project_path: String, sender: Sender) -> Result<SenderAnswer, String> {
    let client = super::commands::make_client(&project_path)?;
    client.seta().newsletter_pick_sender(client.site_id(), sender).await
}

#[tauri::command]
#[specta::specta]
pub async fn newsletter_disconnect(project_path: String) -> Result<(), String> {
    disconnect_with(&super::commands::make_client(&project_path)?, &project_path).await
}

#[cfg(test)]
#[path = "newsletter_tests.rs"]
mod tests;
