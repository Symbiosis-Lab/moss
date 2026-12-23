//! A plugin's `site_settings.live`: settings its service applies as they are
//! saved. The folder's config is the source; this sends the declared keys when
//! they differ from what this computer last sent, and never overwrites a
//! change another computer made.
//!
//! What was last sent is kept per site in this computer's own record of the
//! folder: a synced copy would tell a second computer it had already seen a
//! change it has not.

use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::site_action::{declared, manifest_of, resolve_call, NOT_PUBLISHED};
use super::site_settings::{service_path, LiveSettings, SiteSettingsContribution};
use crate::build::manifest::SealedManifest;
use crate::build::served_path::ServedPath;
use crate::identity::Identity;
use crate::plugins::contributions::public_data::FillContext;
use crate::seta::client::{MossSetaClient, SetaError};

/// Reasons a change waits, as keys the app translates. The first two pass on their own.
const OFFLINE: &str = "offline";
const UNAVAILABLE: &str = "unavailable";
const NOT_OWNER: &str = "not_owner";
const UNSUPPORTED_ADDRESS: &str = "unsupported_address";

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum LiveStatus {
    Live,
    /// Saved in the folder, not yet at the service.
    Pending { reason: String },
    /// The service does not take the value of `field`, a dotted path in the table.
    Refused { field: Option<String>, detail: String },
    /// The service holds settings this computer never sent. `hash` names them in a [`Keep`].
    Conflict { folder: Value, service: Value, hash: String },
}

/// The person's answer to a conflict, naming the service's copy they were shown.
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct Keep {
    keep: KeepSide,
    hash: String,
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum KeepSide {
    Folder,
    Service,
}

/// What this computer last agreed with the service about one site.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Record {
    /// The service it was agreed with, so another environment starts afresh.
    service: String,
    hash: Option<String>,
    sent: Option<Value>,
    /// The published file the service has not read yet, and how often it could not find it.
    #[serde(default)]
    published: Option<(String, u8)>,
}

/// A host's cache can serve the previous file for a moment after a publish; a
/// hash still not found after this many looks was replaced by a later publish.
const LOOKS: u8 = 6;

/// How long a finished publish waits for the services.
const PATIENCE: Duration = Duration::from_secs(10);

/// The service's side, so tests can stand in for it.
trait Service {
    async fn call(&self, method: Method, path: &str, body: Option<&Value>) -> Result<(u16, Value), SetaError>;
}

impl Service for MossSetaClient {
    async fn call(&self, method: Method, path: &str, body: Option<&Value>) -> Result<(u16, Value), SetaError> {
        self.exchange(method, path, body).await
    }
}

/// One plugin's live settings in one folder.
struct Site<S> {
    service: S,
    path: String,
    /// The route and body that introduce the site.
    connect: Option<(String, Value)>,
    published: Option<String>,
    record_at: PathBuf,
    record: Record,
}

fn pending(reason: &str) -> LiveStatus {
    LiveStatus::Pending { reason: reason.to_string() }
}

/// Why an answer that settles nothing leaves the change waiting.
fn waiting(answer: &Result<(u16, Value), SetaError>) -> LiveStatus {
    pending(match answer {
        Err(SetaError::Http(_)) => OFFLINE,
        Ok((403, _)) | Err(SetaError::Identity(_)) => NOT_OWNER,
        Ok((422, body)) if body["error"] == UNSUPPORTED_ADDRESS => UNSUPPORTED_ADDRESS,
        _ => UNAVAILABLE,
    })
}

impl<S: Service> Site<S> {
    /// A call that first introduces a site the service does not know, or that it
    /// knows as another host's: the same id may be given out on each, and the
    /// service then decides whether the introduction may take it.
    async fn call(&self, method: Method, path: &str, body: Option<&Value>) -> Result<(u16, Value), SetaError> {
        let answer = self.service.call(method.clone(), path, body).await;
        let Some((at, who)) = &self.connect else { return answer };
        let unknown = matches!(&answer, Ok((404, said)) if said["error"] == "unknown_site");
        if !unknown && !matches!(answer, Ok((403, _))) {
            return answer;
        }
        match self.service.call(Method::PUT, at, Some(who)).await {
            Ok((200, _)) => self.service.call(method, path, body).await,
            refused if unknown => refused,
            _ => answer,
        }
    }

    /// Changes the record as it is on disk now, since a publish notes its file
    /// while a call made from an older copy may still be out.
    fn remember(&mut self, change: impl FnOnce(&mut Record)) {
        static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _writing = WRITING.lock().unwrap_or_else(|held| held.into_inner());
        self.record = read_record(&self.record_at, &self.record.service);
        change(&mut self.record);
        // Unwritten, the next sync sends the same settings again, which the service takes as no change.
        if let Err(e) = crate::infra::atomic_write::write_private_atomic(&self.record_at, serde_json::to_vec(&self.record).unwrap_or_default()) {
            log::warn!("could not keep what was synced: {e}");
        }
    }

    fn agreed(&mut self, hash: &Value, sent: &Value) -> LiveStatus {
        let (hash, sent) = (hash.as_str().map(str::to_string), sent.clone());
        self.remember(|r| (r.hash, r.sent) = (hash, Some(sent)));
        LiveStatus::Live
    }

    /// What the folder holds once it takes `theirs`. A key of the folder's that `theirs` lacks was
    /// removed elsewhere when this computer had agreed on it, and otherwise never reached the service.
    fn taking(&self, theirs: &Value, folder: &Value) -> Value {
        let mut taken = theirs.clone();
        let agreed = |key: &str| self.record.sent.as_ref().is_some_and(|sent| sent.get(key).is_some());
        if let (Some(taken), Some(folder)) = (taken.as_object_mut(), folder.as_object()) {
            for (key, value) in folder.iter().filter(|(key, _)| !agreed(key)) {
                taken.entry(key.as_str()).or_insert_with(|| value.clone());
            }
        }
        taken
    }

    fn conflict(&self, folder: &Value, body: &Value) -> LiveStatus {
        LiveStatus::Conflict { folder: folder.clone(), service: self.taking(&body["settings"], folder), hash: body["hash"].as_str().unwrap_or_default().to_string() }
    }

    async fn send(&mut self, folder: &Value, base: Option<String>) -> LiveStatus {
        let path = self.path.clone();
        let put = |base: Option<String>| json!({ "settings": folder, "base": base });
        let mut answer = self.call(Method::PUT, &path, Some(&put(base))).await;
        if let Ok((409, body)) = &answer {
            // Either side of the choice would be this folder's copy, so there is none to make.
            if self.taking(&body["settings"], folder) == *folder {
                answer = self.call(Method::PUT, &path, Some(&put(body["hash"].as_str().map(str::to_string)))).await;
            }
        }
        match &answer {
            Ok((200, body)) => self.agreed(&body["hash"], folder),
            Ok((409, body)) => self.conflict(folder, body),
            Ok((422, body)) if body["error"] != UNSUPPORTED_ADDRESS => LiveStatus::Refused {
                field: body["field"].as_str().map(str::to_string),
                detail: body["detail"].as_str().unwrap_or_default().to_string(),
            },
            _ => waiting(&answer),
        }
    }

    /// Bring the service in line with the folder. `look` asks what the service
    /// holds even when nothing here changed, for a person reading the status.
    async fn sync(&mut self, folder: &Value, look: bool) -> LiveStatus {
        let unchanged = self.record.sent.as_ref() == Some(folder);
        if !unchanged {
            return self.send(folder, self.record.hash.clone()).await;
        }
        if !look {
            return LiveStatus::Live;
        }
        let path = self.path.clone();
        match self.call(Method::GET, &path, None).await {
            Ok((200, body)) if body["hash"].is_string() && body["hash"].as_str() == self.record.hash.as_deref() => LiveStatus::Live,
            // One that lost its copy takes this one; one that holds others compares them and answers.
            Ok((200, _)) => self.send(folder, self.record.hash.clone()).await,
            // The service took these settings before, so silence now does not make them less live.
            Err(SetaError::Http(_)) => LiveStatus::Live,
            answer => waiting(&answer),
        }
    }

    /// Put the service's copy in the folder, if it is still the one the person was shown, and
    /// send back what the folder keeps beside it.
    async fn take(&mut self, project_path: &str, plugin: &str, declared: &SiteSettingsContribution, live: &LiveSettings, hash: &str) -> Result<LiveStatus, String> {
        let folder = in_folder(project_path, plugin, live)?.unwrap_or_default();
        let body = match self.call(Method::GET, &self.path, None).await {
            Ok((200, body)) if body["hash"].as_str() == Some(hash) => body,
            Ok((200, body)) if !body["hash"].is_null() => return Ok(self.conflict(&folder, &body)),
            answer => return Ok(waiting(&answer)),
        };
        let theirs = &body["settings"];
        crate::vault::config::adopt_live_settings(project_path, plugin, declared, &live.keys, &self.taking(theirs, &folder))?;
        self.agreed(&body["hash"], theirs);
        let folder = in_folder(project_path, plugin, live)?.unwrap_or_default();
        Ok(self.sync(&folder, false).await)
    }

    /// Tell the service which published file to read; `false` when it should be asked again.
    async fn refresh(&mut self) -> bool {
        let (Some((hash, looks)), Some(path)) = (self.record.published.clone(), self.published.clone()) else { return true };
        let answer = self.call(Method::POST, &path, Some(&json!({ "hash": hash }))).await;
        let left = match &answer {
            Ok((200, _)) => None,
            Ok((409, _)) if looks + 1 < LOOKS => Some((hash.clone(), looks + 1)),
            Ok((409 | 422, body)) => {
                log::warn!("the service did not take the published settings: {body}");
                None
            }
            _ => Some((hash.clone(), looks)),
        };
        let done = left.is_none();
        self.remember(|r| {
            if r.published.as_ref().is_some_and(|(asked, _)| *asked == hash) {
                r.published = left;
            }
        });
        done || waiting(&answer) == pending(NOT_OWNER)
    }
}

/// The state for the log, which must not carry the values: one may be private.
fn state_of(status: &LiveStatus) -> &str {
    match status {
        LiveStatus::Live => "live",
        LiveStatus::Pending { reason } => reason,
        LiveStatus::Refused { .. } => "refused",
        LiveStatus::Conflict { .. } => "conflict",
    }
}

/// The declared keys as the folder has them, or `None` when it has none.
fn in_folder(project_path: &str, plugin: &str, live: &LiveSettings) -> Result<Option<Value>, String> {
    let table = crate::vault::config::plugin_settings(project_path, plugin)?;
    let kept: serde_json::Map<_, _> = live.keys.iter().filter_map(|k| Some((k.clone(), table.get(k)?.clone()))).collect();
    Ok((!kept.is_empty()).then_some(Value::Object(kept)))
}

fn record_path(project_path: &str, plugin: &str, site: &str) -> Result<PathBuf, String> {
    let folder = Path::new(project_path);
    let store = crate::infra::folder_store::FolderStores::running_for(folder).ok_or("this computer has nowhere to keep moss's records")?;
    let dir = store.resolve(folder).map_err(|e| e.to_string())?.record_dir;
    Ok(dir.join(format!("live-settings.{plugin}.{site}.json")))
}

fn read_record(at: &Path, service: &str) -> Record {
    let kept = std::fs::read(at).ok().and_then(|b| serde_json::from_slice::<Record>(&b).ok());
    kept.filter(|r| r.service == service).unwrap_or_else(|| Record { service: service.to_string(), ..Record::default() })
}

/// The site behind one plugin, or why no call may be made for it, as `resolve_call` words it.
fn open(project_path: &str, plugin: &str, live: &LiveSettings, identity: impl FnOnce(Option<&str>) -> Result<Identity, String>) -> Result<Site<MossSetaClient>, String> {
    let (manifest, dir) = manifest_of(project_path, plugin)?;
    let folder = FillContext::for_folder(project_path);
    let (base, path) = resolve_call(&manifest, &dir, &live.service, &live.path, &folder)?;
    let site = folder.site_id.clone().ok_or(NOT_PUBLISHED)?;
    let filled = |p: &Option<String>| p.as_ref().and_then(|p| service_path(p, Some(&site)));
    let root = crate::vault_root::VaultRoot::resolve(Path::new(project_path));
    let homepage = Path::new(project_path).join("index.md").exists().then_some("index.md");
    let who = json!({
        "address": crate::deploy::view_site_url(project_path, &site, folder.environment.clone()),
        "name": crate::build::resolve_site_name(&root, homepage),
    });
    let record_at = record_path(project_path, plugin, &site)?;
    Ok(Site {
        service: MossSetaClient::with_identity_and_url(&identity(Some(&site))?, &base),
        path,
        connect: filled(&live.connect).map(|at| (at, who)),
        published: filled(&live.published),
        record: read_record(&record_at, &base),
        record_at,
    })
}

/// One exchange at a time, so a save, a rebuild and a publish never race on the record.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Where a plugin's live settings stand, after sending what is unsent. `None`
/// for a plugin that declares none, or a folder that has set none.
pub async fn status(
    project_path: &str,
    plugin: &str,
    keep: Option<Keep>,
    identity: impl FnOnce(Option<&str>) -> Result<Identity, String>,
) -> Result<Option<LiveStatus>, String> {
    let (manifest, _) = manifest_of(project_path, plugin)?;
    let site_settings = declared(&manifest)?;
    let Some(live) = &site_settings.live else { return Ok(None) };
    let _turn = TURN.lock().await;
    let Some(folder) = in_folder(project_path, plugin, live)? else { return Ok(None) };
    let mut site = match open(project_path, plugin, live, identity) {
        Ok(site) => site,
        Err(why) => return Ok(Some(LiveStatus::Pending { reason: why })),
    };
    let answer = match keep {
        None => site.sync(&folder, true).await,
        Some(Keep { keep: KeepSide::Folder, hash }) => site.send(&folder, Some(hash)).await,
        Some(Keep { keep: KeepSide::Service, hash }) => site.take(project_path, plugin, site_settings, live, &hash).await?,
    };
    Ok(Some(answer))
}

/// Send whatever the folder's plugins have unsent. Answers whether to try
/// again soon; anything else is shown where the settings are.
pub async fn sync_folder(project_path: &str, identity: impl Fn(Option<&str>) -> Result<Identity, String>) -> bool {
    let _turn = TURN.lock().await;
    let mut again = false;
    for (plugin, live) in with_live(project_path) {
        let folder = match in_folder(project_path, &plugin, &live) {
            Ok(Some(folder)) => folder,
            Ok(None) => continue,
            Err(e) => {
                log::warn!("the settings of plugin `{plugin}` were not read: {e}");
                continue;
            }
        };
        match open(project_path, &plugin, &live, &identity) {
            Ok(mut site) => {
                let status = site.sync(&folder, false).await;
                if status != LiveStatus::Live {
                    log::info!("the settings of plugin `{plugin}` are saved but not live: {}", state_of(&status));
                }
                again |= status == pending(OFFLINE) || status == pending(UNAVAILABLE) || !site.refresh().await;
            }
            Err(why) => log::debug!("the settings of plugin `{plugin}` are not sent: {why}"),
        }
    }
    again
}

fn with_live(project_path: &str) -> Vec<(String, LiveSettings)> {
    let installed = crate::plugins::discovery::discover_installed_plugins(project_path).unwrap_or_default();
    installed.into_iter().filter_map(|p| Some((p.manifest.name, p.manifest.contributes?.site_settings?.live?))).collect()
}

/// After a publish: the services read the file it published, and take any
/// settings still unsent. Best effort, since the site is already live: what is
/// left goes with a later sync.
pub async fn after_publish(folder: &Path, sealed: &SealedManifest, identity: &Identity) {
    let project_path = folder.to_string_lossy();
    let generation = crate::moss_paths::MossPaths::new(folder).generation_dir(sealed.generation_id());
    for (plugin, live) in with_live(&project_path) {
        let served = ServedPath::for_extension_data(&plugin);
        // allow:raw_read the generation this publish just built, never the vault
        let Some(body) = sealed.files().contains_key(served.as_str()).then(|| std::fs::read(generation.join(served.as_str())).ok()).flatten() else { continue };
        // Without waiting for a turn, which a silent service can hold.
        if let Ok(mut site) = open(&project_path, &plugin, &live, |_| Ok(identity.clone())) {
            use sha2::{Digest, Sha256};
            let hash = format!("{:x}", Sha256::digest(&body));
            site.remember(|r| r.published = Some((hash, 0)));
        }
    }
    look_twice(|| sync_folder(&project_path, |_| Ok(identity.clone()))).await;
}

/// `send`, and once more for a host still serving the previous file, but never
/// long enough to look like a publish that stalled.
async fn look_twice<F: std::future::Future<Output = bool>>(send: impl Fn() -> F) {
    let looks = async {
        if send().await {
            tokio::time::sleep(Duration::from_secs(2)).await;
            send().await;
        }
    };
    if tokio::time::timeout(PATIENCE, looks).await.is_err() {
        log::info!("a service is slow to answer after the publish; it is told again later");
    }
}

#[cfg(test)]
#[path = "live_settings_tests.rs"]
mod tests;
