//! Whether a folder is signed in to moss's service, and signing it in. A key is one account's, and
//! a folder's site is one key's, so the answer is asked of the folder's own site.

use super::keypair::{Identity, IdentityError};
use super::verify_email::verify_folder_email;
use crate::seta::client::MossSetaClient;
use crate::seta::sites::Generation;
use std::path::Path;
use std::time::Duration;

/// An answer later than this counts as none.
const ANSWER_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderSite {
    /// The folder never had one, or its `state.toml` was lost.
    None,
    /// The service has no site of this name in the folder's environment.
    Gone(String),
    /// The folder's key is this site's: signed in.
    Ours(String),
    /// The folder has a site its key is not signed in to.
    NotOurs(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSignIn {
    pub site: FolderSite,
    /// The account the folder's key belongs to; not asked for a site of its own.
    pub account: Option<String>,
    /// A sign-in with the folder's key would be refused: it was revoked, or is
    /// another account's.
    pub needs_own_key: bool,
}

/// Ask the service. An error means there was no answer, or a file of the
/// folder could not be read (one still in iCloud, say). Neither says anything
/// about the key: a caller must never replace one on it.
pub async fn folder_sign_in(folder: &Path) -> Result<FolderSignIn, String> {
    let folder_str = folder.to_string_lossy();
    let config = crate::build::site_config::get_domain_config(&folder_str)?;
    let site_id = config.seta_site_id().map(str::to_string);
    let identity = match Identity::load_for_signing(folder) {
        Ok(identity) => identity,
        // As in a git clone: the sign-in makes one.
        Err(IdentityError::NotFound(_) | IdentityError::PrivateKeyNotFound) => {
            let site = site_id.map_or(FolderSite::None, FolderSite::NotOurs);
            return Ok(FolderSignIn { site, account: None, needs_own_key: false });
        }
        Err(e) => return Err(e.to_string()),
    };
    let unreached = |e: &dyn std::fmt::Display| format!("moss was not reached: {e}");
    let env = crate::build::site_config::resolve_environment(&folder_str);
    let client = MossSetaClient::for_environment(&identity, &env);
    let site = match site_id {
        None => FolderSite::None,
        Some(id) => match client.generation(&id, Some(ANSWER_LIMIT)).await.map_err(|e| unreached(&e))? {
            Generation::Live(_) => return Ok(FolderSignIn { site: FolderSite::Ours(id), account: None, needs_own_key: false }),
            // The account's own key: naming the site signs it in.
            Generation::NotSignedIn { .. } => {
                return Ok(FolderSignIn { site: FolderSite::NotOurs(id), account: None, needs_own_key: false })
            }
            Generation::NotOwner => return Ok(FolderSignIn { site: FolderSite::NotOurs(id), account: None, needs_own_key: true }),
            Generation::NotFound { by_service: true } => FolderSite::Gone(id),
            Generation::NotFound { by_service: false } => {
                return Err(unreached(&"HTTP 404 from something in between"))
            }
        },
    };
    let account = client.whoami().await.map_err(|e| unreached(&e))?.email;
    let needs_own_key = account.is_none() && identity.email.is_some();
    Ok(FolderSignIn { site, account, needs_own_key })
}

/// Sign `folder` in, and return its site's id. A folder that is signed in
/// already is asked nothing; one that has a site gets no new name.
pub async fn sign_in(folder: &Path, email: Option<&str>, name: Option<&str>, interval: Duration, limit: Duration) -> Result<String, String> {
    let now = folder_sign_in(folder).await?;
    if let FolderSite::Ours(id) | FolderSite::NotOurs(id) = &now.site {
        if name.is_some_and(|name| name != id) {
            return Err(format!("This folder is signed in to {id}. A new site needs its own folder."));
        }
    }
    let (site_id, registered) = match now.site {
        FolderSite::Ours(id) => return Ok(id),
        FolderSite::NotOurs(id) => (id, true),
        FolderSite::Gone(id) => (name.map_or(id, str::to_string), false),
        FolderSite::None => (crate::deploy::first_publish_site_id(folder, name), false),
    };
    let same = |account: &str| email.is_none_or(|email| email.trim().eq_ignore_ascii_case(account));
    if !now.account.as_deref().is_some_and(same) {
        let email = email.ok_or("This folder isn't signed in. Give the account's address: --email <address>")?;
        if now.needs_own_key || now.account.is_some() {
            super::service::IdentityService::new(folder).own_key_for_sign_in().map_err(|e| e.to_string())?;
        }
        verify_folder_email(folder, email, Some(&site_id), interval, limit).await?;
        if registered {
            return match folder_sign_in(folder).await?.site {
                FolderSite::Ours(id) => Ok(id),
                _ => Err(format!("{site_id} belongs to another account than {email}.")),
            };
        }
    }
    let identity = Identity::load_for_signing(folder).map_err(|e| e.to_string())?;
    crate::deploy::register_moss_host_site(folder, &site_id, &identity).await.map_err(|e| e.cli_text(folder))
}

#[cfg(test)]
#[path = "folder_sign_in_tests.rs"]
mod tests;
