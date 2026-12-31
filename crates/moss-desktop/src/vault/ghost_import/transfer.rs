//! Publisher consent and delivery are separate from creating the local list.
//! An unanswered request keeps its original identity until we have a receipt or the site changes.
use super::*;
use crate::email::client::{ImportAuthority, EmailClient, ImportBatch, ImportCapability, ImportReceipt, ImportResult, TransferRow, IMPORT_STATEMENT};
use crate::infra::folder_state::{session_for, DesktopFolderState};
use crate::system::folder_session::FolderSession;
use moss_build::build::site_config::{get_domain_config, resolve_environment};
use moss_build::types::events::{PublishTarget, PublishVerdict, PublishVerdictState};
use moss_build::config::environment::HostingEnvironment;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tauri::Manager;

// On before the service is in production. `scripts/release-hold.md` keeps this from being
// released until imports, receipts and suppression history are verified there.
pub(crate) const TRANSFER_ENABLED: bool = true;
/// Pasted and CSV lists join the transfer only with this one too.
const LISTS_ENABLED: bool = false;
const CHANGED: &str = "The subscriber list or site changed. Open Subscribers again.";
const WAIT: &str = "Could not verify the newsletter service. The list is saved locally.";

#[tauri::command]
#[specta::specta]
pub fn subscriber_statement_available(folder: String) -> bool { takes_lists(Path::new(&folder)) }

/// The readers kept here that are not on the site.
#[derive(Debug, Default, PartialEq, Serialize, specta::Type)]
pub struct ReadersToAdd {
    /// Readers added without another step by the author.
    count: usize,
    when: ReadersWait,
    not_added: Vec<NotAdded>,
}

/// What the readers not on the site yet are waiting for.
#[derive(Debug, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadersWait {
    /// The first publish.
    AtPublish,
    /// The published site to answer.
    WhenOnline,
    /// This computer's own connection.
    WhenBackOnline,
    /// A later day: the account has used today's share.
    #[default]
    DailyLimit,
}

/// An address the service left out, and does not try again.
#[derive(Debug, PartialEq, Serialize, specta::Type)]
pub struct NotAdded {
    email: String,
    reason: NotAddedReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum NotAddedReason { Undeliverable, Malformed, SiteLimit, RetryExhausted }

impl NotAddedReason {
    fn of(result: &ImportResult) -> Option<Self> {
        match result.reason.as_deref()? {
            "undeliverable" => Some(Self::Undeliverable),
            "malformed" => Some(Self::Malformed),
            "site_limit" => Some(Self::SiteLimit),
            "retry_exhausted" => Some(Self::RetryExhausted),
            _ => None,
        }
    }
}

/// `opened`: the author just opened the list, so a site that keeps readers waiting is asked again at once.
#[tauri::command]
#[specta::specta]
pub async fn readers_to_add(app: tauri::AppHandle, folder: String, opened: bool) -> Result<ReadersToAdd, String> {
    let Some(session) = session_for(Path::new(&folder)) else { return Ok(ReadersToAdd::default()); };
    if !reference(&session.folder)?.exists() { return Ok(ReadersToAdd::default()); }
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    if opened { online::ask_now(&app, &session); }
    Open { session, data }.readers_to_add(takes_ghost_readers(Path::new(&folder)))
}

/// Whether the readers of a signed-in Ghost import go up by themselves here.
pub(crate) fn takes_ghost_readers(folder: &Path) -> bool { TRANSFER_ENABLED && moss_newsletter(folder) }

/// Whether pasted and CSV lists join the transfer here. Otherwise they use the older request, which takes
/// neither a statement nor withdrawals, so neither is offered.
pub(crate) fn takes_lists(folder: &Path) -> bool { LISTS_ENABLED && takes_ghost_readers(folder) }

fn moss_newsletter(folder: &Path) -> bool {
    crate::domain::config::read_managed_toml(&folder.join(".moss/config.toml"))
        .and_then(|raw| moss_build::config::ConfigFile::parse(&raw.unwrap_or_default())?.hosted_email_channel()).is_ok()
}

/// The open site a pasted or CSV list joins the transfer in, or `None` where such lists use the older request.
pub(crate) fn manual_session(webview: &str, folder: &Path) -> Result<Option<Arc<FolderSession>>, String> {
    if !takes_lists(folder) { return Ok(None); }
    crate::system::window_controller::require_app_shell(webview, "Import subscribers")?;
    crate::infra::folder_state::session_for(folder)
        .filter(|s| s.is_current() && !s.cancel.is_cancelled()).ok_or_else(|| "This site is no longer open.".into()).map(Some)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Action {
    source: String,
    authority: ImportAuthority,
    addresses: BTreeMap<String, Option<String>>,
}

impl Action {
    pub(super) fn new(list: &List, source: &str, id: &str, at: &str, entries: &BTreeMap<String, Entry>, stated: bool) -> Result<Self, String> {
        let addresses: BTreeMap<_, _> = entries.iter().filter(|(_, e)| e.withdrawal().is_some() || e.status == Some(SubscriberStatus::Queued))
            .map(|(email, e)| (email.clone(), e.withdrawal().map(str::to_owned))).collect();
        let authority = if stated {
            ImportAuthority::Manual { statement: IMPORT_STATEMENT.into(), statement_at: at.into() }
        } else {
            ImportAuthority::Migration {
                intent: "import_subscribers".into(), intent_at: at.into(),
                handoff_id: digest((&list.id, list.identity, source, id, at, &addresses))?,
            }
        };
        Ok(Self { source: source.into(), addresses, authority })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Plan {
    destination: String,
    batches: Vec<Batch>,
    #[serde(default)]
    settled: Vec<Settled>,
}

#[derive(Serialize, Deserialize)]
struct Settled {
    batch_id: String,
    retry_of: Option<String>,
    results: Vec<(String, crate::email::client::ImportResult)>,
}

#[derive(Serialize, Deserialize)]
struct Batch {
    #[serde(default)]
    superseded: bool,
    #[serde(default)]
    misses: u8,
    #[serde(default)]
    depth: u8,
    #[serde(default)]
    daily: u8,
    #[serde(default)]
    after: i64,
    request: ImportBatch,
    attempted: bool,
    #[serde(default)]
    refused: bool,
    receipt: Option<ImportReceipt>,
}

impl Batch {
    // Nothing was stored, so the request is unsent again. Only a retry is refused for a reason that can
    // pass: its import is held, and can be released later.
    fn refused(&mut self, checked: &mut HashSet<String>, recheck: &mut Option<i64>) {
        self.attempted = false;
        self.refused = true;
        checked.insert(self.request.batch_id.clone());
        if self.spent() { return; }
        let when = chrono::Utc::now().timestamp() + 86400;
        *recheck = Some(recheck.map_or(when, |old| old.min(when)));
    }

    /// Refused for good.
    fn spent(&self) -> bool { self.refused && self.request.retry_of.is_none() }

    fn submitted(&mut self) {
        self.attempted = true;
        self.refused = false;
    }

    fn missing(&mut self, recheck: &mut Option<i64>) -> Result<(bool, bool), String> {
        if !self.superseded { return Ok((false, false)); }
        // After three delayed checks, look up only on the next independent resume.
        if self.misses < 3 {
            self.misses += 1;
            *recheck = Some(chrono::Utc::now().timestamp() + 300);
            return Ok((true, true));
        }
        Ok((true, false))
    }
}

impl Plan {
    // Keep a receipt reference and the final outcome for each address just once.
    fn schedule(&mut self, child: Batch) -> Result<(), String> {
        let parent = child.request.retry_of.as_deref().ok_or(CHANGED)?;
        let index = self.batches.iter().position(|b| b.request.batch_id == parent).ok_or(CHANGED)?;
        let batch = &self.batches[index];
        let receipt = batch.receipt.as_ref().ok_or(CHANGED)?;
        if !batch.attempted || receipt.batch_id != parent { return Err(CHANGED.into()); }
        if batch.request.rows.iter().all(|r| r.suppressed.is_none()) {
            let next: HashSet<_> = child.request.rows.iter().map(|r| &r.email).collect();
            let mut results = Vec::new();
            for outcome in &receipt.results {
                let row = batch.request.rows.get(outcome.index).ok_or(CHANGED)?;
                if !next.contains(&row.email) { results.push((row.email.clone(), outcome.clone())); }
            }
            self.settled.push(Settled { batch_id: parent.into(), retry_of: batch.request.retry_of.clone(), results });
            self.batches[index] = child;
        } else {
            self.batches.push(child);
        }
        Ok(())
    }

    /// Whether a list's own withdrawals are settled. One the service keeps refusing holds back only its
    /// own kind of list: an address withdrawn in any list is never sent as a reader.
    fn suppressed_first(&self, source: &str) -> bool {
        let mut waiting = HashSet::new();
        for b in self.batches.iter().filter(|b| b.request.source == source) {
            if b.superseded && b.receipt.is_some() { continue; }
            for (index, row) in b.request.rows.iter().enumerate() {
                if row.suppressed.is_none() { continue; }
                let result = b.receipt.as_ref().and_then(|r| r.results.get(index));
                if result.is_some_and(|r| r.index == index && r.status == "suppressed") {
                    waiting.remove(&row.email);
                } else {
                    waiting.insert(&row.email);
                }
            }
        }
        waiting.is_empty()
    }

    pub(super) fn exclude(&mut self, email: &str) {
        // A local removal cannot change a request already sent or erase an opt-out.
        self.batches.retain_mut(|b| {
            if !b.attempted {
                b.request.rows.retain(|row| row.suppressed.is_some() || row.email != email);
            }
            !b.request.rows.is_empty()
        });
    }

    pub(super) fn supersede_ghost(&mut self) {
        self.batches.retain_mut(|b| {
            if b.request.source != "import:ghost" { return true; }
            b.superseded = true;
            b.attempted
        });
    }

    fn next(&self, checked: &HashSet<String>) -> Option<&Batch> {
        let open = || self.batches.iter().filter(|b| b.receipt.is_none() && !b.spent() && !checked.contains(&b.request.batch_id));
        open().find(|b| b.superseded || b.request.rows.iter().all(|r| r.suppressed.is_some()))
            .or_else(|| open().find(|b| self.suppressed_first(&b.request.source)))
    }

    #[cfg(test)]
    pub(super) fn unresolved(&self) -> bool {
        self.batches.iter().any(|b| b.attempted && b.receipt.is_none())
    }

    pub(super) fn in_flight(&self, email: &str) -> bool {
        self.batches.iter().any(|b| b.attempted && b.receipt.is_none()
            && b.request.rows.iter().any(|r| r.email == email))
    }
}

fn digest(value: impl Serialize) -> Result<String, String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&value).map_err(|_| CHANGED)?)))
}

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Migration {
    source: String,
    handoff: String,
    authority: ImportAuthority,
    #[serde(default)]
    sent: bool,
}

impl Migration {
    // Only a completed signed-in snapshot supplies the handoff and its timestamp.
    pub(super) fn signed(list: &List, source: &str, id: &str, intent_at: String) -> Result<Self, String> {
        let entries = list.sources.get(source).ok_or(CHANGED)?;
        let handoff_id = digest((&list.id, list.identity, source, id, &intent_at, entries))?;
        let authority = ImportAuthority::Migration { intent: "migrate_subscribers".into(), handoff_id, intent_at };
        Ok(Self { source: source.into(), handoff: id.into(), authority, sent: false })
    }
}

/// What each list says about an address: a withdrawal's reason, or `None` for a reader.
type Audience<'a> = BTreeMap<&'a str, BTreeMap<&'static str, Option<&'a str>>>;

fn origin(key: &str) -> &'static str {
    match key {
        "paste" => "paste",
        "import:csv" => "import:csv",
        _ => "import:ghost",
    }
}

// A withdrawal anywhere takes precedence. A second Ghost publication or
// ambiguous evidence cannot confer permission to mail the default audience.
fn audience<'a>(list: &'a List, excluded: &HashSet<String>) -> Result<Audience<'a>, String> {
    if let Some(m) = &list.migration {
        let ImportAuthority::Migration { handoff_id, intent_at, .. } = &m.authority else { return Err(CHANGED.into()); };
        let entries = list.sources.get(&m.source).ok_or(CHANGED)?;
        if &digest((&list.id, list.identity, &m.source, &m.handoff, intent_at, entries))? != handoff_id {
            return Err(CHANGED.into());
        }
    }
    let mut group = Audience::new();
    let mut unclear = HashSet::new();
    let several = list.sources.keys().filter(|s| origin(s) == "import:ghost").count() > 1;
    for (source, entries) in &list.sources {
        let kind = origin(source);
        for (email, entry) in entries.iter().filter(|(_, e)| e.present) {
            let reason = entry.withdrawal();
            if reason.is_none() && (entry.status != Some(SubscriberStatus::Queued) || (several && kind == "import:ghost")) {
                unclear.insert(email.as_str());
                continue;
            }
            let said = group.entry(email.as_str()).or_default().entry(kind).or_insert(reason);
            if reason.map(reason_rank) > said.map(reason_rank) { *said = reason; }
        }
    }
    group.retain(|email, said| {
        if said.values().any(Option::is_some) {
            said.retain(|_, reason| reason.is_some());
            return true;
        }
        !unclear.contains(email) && !excluded.contains(*email) && !list.removed.contains(*email)
    });
    Ok(group)
}

fn stands(group: &Audience, source: &str, row: &TransferRow) -> bool {
    group.get(row.email.as_str()).and_then(|said| said.get(source))
        .is_some_and(|reason| *reason == row.suppressed.as_deref() && row.subscribed == reason.is_none().then_some(true))
}

type Unsent<'a> = BTreeMap<(bool, &'a str, &'a str), (&'a ImportAuthority, Vec<TransferRow>)>;

/// The rows of the lists that are not in a plan yet, by kind, source and action.
fn unsent<'a>(list: &'a List, group: Audience<'a>) -> Result<Unsent<'a>, String> {
    let ghost = list.migration.as_ref().filter(|m| !m.sent
        && list.sources.keys().filter(|k| origin(k) == "import:ghost").count() == 1);
    let mut by_source = BTreeMap::new();
    for (email, said) in group {
        // Only a list that can still be sent carries the address. The gravest reason wins, then the first list.
        let mut best = None;
        for (source, reason) in said {
            let (id, authority) = if source == "import:ghost" {
                let Some(m) = ghost else { continue; };
                ("", &m.authority)
            } else {
                let entry = list.sources.get(source).and_then(|entries| entries.get(email)).ok_or(CHANGED)?;
                let Some(action) = list.pending.get(&entry.handoff) else { continue; };
                if action.source != source || action.addresses.get(email).map(Option::as_deref) != Some(reason) { return Err(CHANGED.into()); }
                (entry.handoff.as_str(), &action.authority)
            };
            if best.is_none_or(|(old, ..): (Option<&str>, _, _, _)| reason.map(reason_rank) > old.map(reason_rank)) {
                best = Some((reason, source, id, authority));
            }
        }
        let Some((reason, source, id, authority)) = best else { continue; };
        by_source.entry((reason.is_none(), source, id)).or_insert_with(|| (authority, Vec::new())).1
            .push(TransferRow { email: email.into(), suppressed: reason.map(str::to_owned), subscribed: reason.is_none().then_some(true) });
    }
    Ok(by_source)
}

fn prepare(list: &List, group: Audience, cap: &ImportCapability, destination: String) -> Result<Plan, String> {
    if !cap.ready || cap.max_rows == 0 || cap.statement != IMPORT_STATEMENT || cap.scopes != [""] { return Err(WAIT.into()); }
    let limit = cap.max_rows.min(10_000);
    let mut batches = Vec::new();
    for ((_, source, _), (authority, rows)) in unsent(list, group)? {
        batches.extend(rows.chunks(limit).map(|chunk| Batch {
            superseded: false, misses: 0, depth: 0, daily: 0, after: 0, attempted: false, refused: false, receipt: None,
            request: ImportBatch {
                version: 1, site_id: cap.site_id.clone(), incarnation: cap.incarnation.clone(), audience: cap.audience.clone(),
                batch_id: uuid::Uuid::new_v4().to_string(), scope: String::new(),
                authority: authority.clone(), source: source.into(),
                rows: chunk.to_vec(), retry_of: None,
            },
        }));
    }
    if batches.iter().any(|b| !b.request.valid_for(&cap.site_id)) { return Err(CHANGED.into()); }
    Ok(Plan { destination, batches, settled: Vec::new() })
}

struct Open {
    session: Arc<FolderSession>,
    data: PathBuf,
}

struct Service {
    client: EmailClient,
    cap: ImportCapability,
    destination: String,
    key: String,
}

/// The moss site a folder is live on. `site` stays the same when the address changes; `key` changes with every publish.
struct Published {
    client: EmailClient,
    key: String,
    site: String,
}

fn published(folder: &Path, verdict: &PublishVerdict, env: &HostingEnvironment) -> Result<Published, String> {
    let path = folder.to_str().ok_or(CHANGED)?;
    let raw = crate::domain::config::read_managed_toml(&folder.join(".moss/config.toml"))?.ok_or(WAIT)?;
    let settings = moss_build::config::ConfigFile::parse(&raw)?;
    // Refuses a site that sends through another newsletter service.
    settings.hosted_email_channel()?;
    let config = get_domain_config(path).map_err(|_| CHANGED)?;
    let (site, generation) = crate::deploy::app_seam::moss_resume_inputs(folder, &config).ok_or(WAIT)?;
    moss_build::deploy::validate_site_id(&site)?;
    if verdict.folder != path || verdict.state != PublishVerdictState::Live || verdict.target != PublishTarget::Moss
        || generation != verdict.generation || crate::build::features::email::read_site_languages(folder).is_none_or(|a| a.first().is_none_or(|root| !root.scope.is_empty()))
        || moss_build::deploy::view_site_url_for(&config, &site, env.clone()) != verdict.url.trim_end_matches('/') {
        return Err(WAIT.into());
    }
    let identity = crate::identity::Identity::load_for_signing(folder).map_err(|_| WAIT)?;
    let client = EmailClient::for_import(site.clone(), &identity, env);
    let site = digest((&identity.pubkey, env.seta_url(), &site))?;
    Ok(Published { client, key: digest((&site, generation, &verdict.url))?, site })
}

/// Whether the next publish is the folder's first to moss.
fn awaits_first_publish(folder: &Path) -> Result<bool, String> {
    let path = folder.to_str().ok_or(CHANGED)?;
    Ok(crate::deploy::current_deploy_plugin(path).is_none()
        && moss_build::build::site_config::read_deployment_state(path)?.never_published_to_moss())
}

fn destination(site: &str, cap: &ImportCapability) -> Result<String, String> {
    digest((site, &cap.incarnation, &cap.audience.audience_id))
}

impl Open {
    fn current(&self) -> Result<&Path, String> {
        let folder = &self.session.folder;
        if !self.session.is_current() || self.session.cancel.is_cancelled() || !session_for(folder).is_some_and(|s| Arc::ptr_eq(&s, &self.session)) {
            return Err(CHANGED.into());
        }
        Ok(folder)
    }

    // Called inside MEMBERS. A claim or interrupted export may contain newer opt-outs.
    fn no_import(&self) -> Result<(), String> {
        let dir = member_directory(&self.data, self.current()?)?;
        if CLAIMED.lock().map_err(|_| WAIT)?.contains(&dir) || dir.try_exists().map_err(|_| WAIT)? {
            return Err(WAIT.into());
        }
        Ok(())
    }

    fn client(&self) -> Result<Published, String> {
        let folder = self.current()?;
        let verdict = self.session.extension::<DesktopFolderState>().latest_moss_verdict().ok_or(WAIT)?;
        let found = published(folder, &verdict, &resolve_environment(folder.to_str().ok_or(CHANGED)?))?;
        #[cfg(test)]
        let found = Published { client: upload_tests::client(&self.session), ..found };
        Ok(found)
    }

    async fn service(&self) -> Result<Service, String> {
        let Published { client, key, site } = self.client()?;
        let signed = self.change(|list, _| Ok((list.migration.is_some(), false)))?;
        let cap = client.import_capability(signed).await?;
        if !cap.ready || self.client()?.key != key {
            return Err(WAIT.into());
        }
        let destination = destination(&site, &cap)?;
        Ok(Service { client, cap, destination, key })
    }

    async fn migrate(&self) -> Result<(), String> {
        if !self.change(|list, _| {
            self.no_import()?;
            Ok((pending(list) || list.transfer.is_some(), false))
        })? { return Ok(()); }
        let service = self.service().await?;
        // The readers kept here may be another site's: a transfer or a site made again looks the same to the folder.
        if self.change(|list, _| Ok((list.transfer.as_ref().is_none_or(|p| p.destination != service.destination), false)))? {
            self.refresh(&service).await?;
        }
        self.change(|list, excluded| {
            self.no_import()?;
            let changed = enroll(list, excluded, &service.cap, &service.destination)?;
            Ok(((), changed))
        })
    }

    fn readers_to_add(&self, uploads: bool) -> Result<ReadersToAdd, String> {
        let at_publish = uploads && awaits_first_publish(self.current()?)?;
        let connect = if uploads && !at_publish { self.waits_to_connect()? } else { None };
        let held = if connect.is_some() { self.awaited()?.readers.len() } else { 0 };
        let (count, when) = if at_publish {
            (self.unsent_readers()?, ReadersWait::AtPublish)
        } else if let Some(when) = connect.filter(|_| held > 0) {
            (held, when)
        } else {
            (self.over_daily_limit()?, ReadersWait::DailyLimit)
        };
        Ok(ReadersToAdd { count, when, not_added: self.not_added()? })
    }

    fn not_added(&self) -> Result<Vec<NotAdded>, String> {
        self.change(|list, excluded| {
            let audience = audience(list, &excluded)?;
            let Some(plan) = &list.transfer else { return Ok((Vec::new(), false)); };
            let settled = plan.settled.iter().flat_map(|s| &s.results).map(|(email, result)| (email.as_str(), Some(result)));
            let batches = plan.batches.iter().filter(|b| !b.spent()).flat_map(|b| b.request.rows.iter().enumerate()
                .map(|(i, row)| (row.email.as_str(), b.receipt.as_ref().and_then(|r| r.results.get(i)))));
            let (mut left_out, mut added) = (BTreeMap::new(), HashSet::new());
            // A later answer replaces an earlier one. A retry can stand before an older list's batch, so
            // an address added once counts as added whatever the order.
            for (email, result) in settled.chain(batches) {
                if result.is_some_and(|r| r.status == "added") { added.insert(email); }
                left_out.insert(email, result.and_then(NotAddedReason::of));
            }
            let not_added = left_out.into_iter().filter_map(|(email, reason)| Some((email, reason?)))
                .filter(|(email, _)| !added.contains(email) && audience.get(email).is_some_and(|said| said.values().all(Option::is_none)))
                .map(|(email, reason)| NotAdded { email: email.into(), reason }).collect();
            Ok((not_added, false))
        })
    }

    fn unsent_readers(&self) -> Result<usize, String> {
        self.change(|list, excluded| {
            let rows = unsent(list, audience(list, &excluded)?)?;
            Ok((rows.into_values().flat_map(|(_, rows)| rows).filter(|row| row.suppressed.is_none()).count(), false))
        })
    }

    fn over_daily_limit(&self) -> Result<usize, String> {
        self.change(|list, excluded| {
            let audience = audience(list, &excluded)?;
            let (mut limited, mut unanswered) = (HashSet::new(), HashSet::new());
            for batch in list.transfer.iter().flat_map(|p| &p.batches).filter(|b| !b.superseded) {
                for (i, row) in batch.request.rows.iter().enumerate() {
                    let email = row.email.as_str();
                    if !audience.get(email).is_some_and(|said| said.values().all(Option::is_none)) { continue; }
                    // A retry replaces the batch that was put off, so only `daily` tells why it exists.
                    let retry = batch.daily > 0;
                    match batch.receipt.as_ref().and_then(|r| r.results.get(i)) {
                        None if !retry => { unanswered.insert(email); }
                        Some(r) if r.reason.as_deref() != Some("daily_limit") && !(retry && r.retry_at.is_some()) => {}
                        _ => { limited.insert(email); }
                    }
                }
            }
            if !limited.is_empty() { limited.extend(unanswered); }
            let waiting = limited.len();
            Ok((waiting, false))
        })
    }

    // No network operation can run while either local mutation guard is held.
    fn change<T>(&self, f: impl FnOnce(&mut List, HashSet<String>) -> Result<(T, bool), String>) -> Result<T, String> {
        let _mutation = storage::subscriber_mutation();
        let _guard = MEMBERS.lock().map_err(|_| CHANGED)?;
        let folder = self.current()?;
        let file = record(&self.data, folder)?;
        let mut list = read(&file, folder)?;
        let link = reference(folder)?;
        let dir = link.parent().ok_or(CHANGED)?;
        let csv = dir.join("subscribers.csv");
        if csv.is_symlink() { return Err(CHANGED.into()); }
        let cache = storage::subscribers_read(&csv).map_err(|_| CHANGED)?;
        let excluded = blocked(dir, &cache, true)?;
        list.verify(self.current()?)?;
        let (result, changed) = f(&mut list, excluded)?;
        list.verify(self.current()?)?;
        if changed {
            write(&file, &list)?;
        }
        Ok(result)
    }
}

fn pending(list: &List) -> bool {
    !list.pending.is_empty() || list.migration.as_ref().is_some_and(|m| !m.sent)
}

fn enroll(list: &mut List, excluded: HashSet<String>, cap: &ImportCapability, destination: &str) -> Result<bool, String> {
    // A plan for another site ends here. Its lists were imported for that site and are not sent to this one.
    let moved = list.transfer.take_if(|p| p.destination != destination).is_some();
    if !pending(list) { return Ok(moved); }
    let mut plan = prepare(list, audience(list, &excluded)?, cap, destination.into())?;
    // Kept without batches too, so that a later change of site is noticed.
    match &mut list.transfer {
        Some(prior) => prior.batches.append(&mut plan.batches),
        None => list.transfer = Some(plan),
    }
    if let Some(m) = &mut list.migration { m.sent = true; }
    list.pending.clear();
    Ok(true)
}

#[derive(Default)]
struct Runner {
    lock: tokio::sync::Mutex<()>,
    timer: std::sync::Mutex<Option<moss_build::vault::import::CancellationToken>>,
}

pub(crate) fn resume<A: online::TransferPorts>(app: &A, session: &Arc<FolderSession>) {
    if !TRANSFER_ENABLED { return; }
    let Some(data) = app.private_data() else { return; };
    let app = app.clone();
    let at = Open { data, session: session.clone() };
    let session = session.clone();
    tauri::async_runtime::spawn(async move {
        session.spawn_ui_bound(async move {
            let runner = at.session.extension::<Runner>();
            let _guard = runner.lock.lock().await;
            if let Some(old) = runner.timer.lock().unwrap().take() { old.cancel(); }
            if !reference(&at.session.folder).is_ok_and(|link| link.exists()) { return; }
            if at.change(|list, _| Ok((list.transfer.is_some() || pending(list), false))).unwrap_or(false) {
                let retry = match at.drain().await {
                    Ok(next) => next,
                    // Another try would read the same answer. The site's next one starts the upload.
                    Err(_) if at.held_by_site().is_ok_and(|state| state.is_some()) => {
                        online::keep_asking(&app, &at.session);
                        None
                    }
                    Err(_) => Some(chrono::Utc::now().timestamp() + 300),
                };
                if let Some(when) = retry {
                    let wake = at.session.cancel.child_token();
                    *runner.timer.lock().unwrap() = Some(wake.clone());
                    let session = at.session.clone();
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let seconds = when.saturating_sub(chrono::Utc::now().timestamp()).clamp(60, 604800);
                        tokio::select! {
                            _ = wake.cancelled() => (),
                            _ = tokio::time::sleep(std::time::Duration::from_secs(seconds as u64)) => resume(&app, &session),
                        }
                    });
                }
            }
            if at.current().is_ok() { app.readers_changed(); }
        }).await;
    });
}

impl Open {
    async fn drain(&self) -> Result<Option<i64>, String> {
        self.migrate().await?;
        if !self.change(|list, _| Ok((list.transfer.is_some(), false)))? { return Ok(None); }
        let mut checked = HashSet::new();
        let mut recheck = None;
        loop {
            let service = self.service().await?;
            let next = self.change(|list, excluded| {
                let plan = list.transfer.as_ref().ok_or(CHANGED)?;
                if plan.destination != service.destination { return Err(CHANGED.into()); }
                self.no_import()?;
                let pruned = prune_unsent(list, &excluded)?;
                let plan = list.transfer.as_ref().ok_or(CHANGED)?;
                let Some(next) = plan.next(&checked) else { return Ok((None, pruned)); };
                let batch = next.request.clone();
                if batch.rows.len() > service.cap.max_rows { return Err(CHANGED.into()); }
                Ok((Some((batch, next.attempted)), pruned))
            })?;
            let Some((batch, attempted)) = next else {
                if !self.change(|list, _| Ok((list.transfer.is_some(), false)))? { return Ok(None); }
                self.refresh(&service).await?;
                let (added, when) = self.change(|list, excluded| {
                    self.no_import()?;
                    let (child, when) = deferred(list, &excluded, chrono::Utc::now().timestamp())?;
                    let added = child.is_some();
                    if let Some(batch) = child {
                        list.transfer.as_mut().ok_or(CHANGED)?.schedule(batch)?;
                    }
                    Ok(((added, when), added))
                })?;
                if added { continue; }
                return Ok(when.into_iter().chain(recheck).min());
            };
            let prior = if attempted { service.client.import_receipt(&batch).await? } else { None };
            let receipt = match prior {
                Some(receipt) => receipt,
                None => {
                    if attempted && self.change(|list, _| {
                        let prior = pending_batch(list, &service.destination, &batch)?;
                        prior.missing(&mut recheck)
                    })? {
                        checked.insert(batch.batch_id.clone());
                        continue;
                    }
                    let current = self.service().await?;
                    if current.key != service.key || current.destination != service.destination { return Err(CHANGED.into()); }
                    self.change(|list, excluded| {
                        self.no_import()?;
                        check_rows(list, &excluded, &batch)?;
                        pending_batch(list, &current.destination, &batch)?.submitted();
                        Ok(((), true))
                    })?;
                    self.current()?;
                    match current.client.submit_import(&batch).await? {
                        Some(receipt) => receipt,
                        None => {
                            self.change(|list, _| {
                                pending_batch(list, &service.destination, &batch)?.refused(&mut checked, &mut recheck);
                                Ok(((), true))
                            })?;
                            continue;
                        }
                    }
                }
            };
            if self.client()?.key != service.key { return Err(CHANGED.into()); }
            self.change(|list, _| {
                pending_batch(list, &service.destination, &batch)?.receipt = Some(receipt);
                Ok(((), true))
            })?;
        }
    }

    async fn refresh(&self, service: &Service) -> Result<(), String> {
        let cache = reference(self.current()?)?.with_file_name("subscribers.csv");
        if cache.is_symlink() { return Err(CHANGED.into()); }
        let before = storage::subscribers_read(&cache).map_err(|_| WAIT)?;
        let rows = service.client.import_state(&service.cap.incarnation, &service.cap.audience).await?;
        if self.client()?.key != service.key { return Err(CHANGED.into()); }
        self.change(|list, _| {
            let dir = moss_build::moss_paths::MossPaths::new(&list.folder).data_dir().join("email");
            if !storage::outbox_read(&dir.join("outbox.jsonl")).map_err(|_| WAIT)?.is_empty() { return Err(WAIT.into()); }
            if storage::subscribers_read(&cache).map_err(|_| WAIT)? != before { return Err(WAIT.into()); }
            storage::subscribers_write(&cache, &rows).map_err(|_| WAIT)?;
            Ok(((), false))
        })
    }
}

fn pending_batch<'a>(list: &'a mut List, destination: &str, batch: &ImportBatch) -> Result<&'a mut Batch, String> {
    let plan = list.transfer.as_mut().filter(|p| p.destination == destination).ok_or(CHANGED)?;
    plan.batches.iter_mut().find(|b| b.request.batch_id == batch.batch_id && b.receipt.is_none()).ok_or_else(|| CHANGED.into())
}

// A change to one address cannot discard another import or a durable receipt.
fn prune_unsent(list: &mut List, excluded: &HashSet<String>) -> Result<bool, String> {
    let mut changed = false;
    let mut plan = list.transfer.take().ok_or(CHANGED)?;
    let current = audience(list, excluded)?;
    plan.batches.retain_mut(|batch| {
        if batch.attempted { return true; }
        // Refused after a newer export replaced it. That export lists its withdrawals again.
        if batch.superseded { changed = true; return false; }
        batch.request.rows.retain(|row| {
            let keep = stands(&current, &batch.request.source, row);
            changed |= !keep;
            keep
        });
        !batch.request.rows.is_empty()
    });
    list.transfer = Some(plan);
    Ok(changed)
}

fn check_rows(list: &List, excluded: &HashSet<String>, batch: &ImportBatch) -> Result<(), String> {
    if list.transfer.as_ref().ok_or(CHANGED)?.batches.iter().any(|b| b.superseded && b.request.batch_id == batch.batch_id) {
        return Err(CHANGED.into());
    }
    // A saved request carries its own authority. Only the current sign-in may send Ghost readers.
    if batch.source == "import:ghost" && !list.migration.as_ref().is_some_and(|m| m.authority == batch.authority) {
        return Err(CHANGED.into());
    }
    let current = audience(list, excluded)?;
    if !batch.rows.iter().all(|row| stands(&current, &batch.source, row)) { return Err(CHANGED.into()); }
    Ok(())
}

/// Rows the service put off, and when it takes them again.
struct Retry<'a> {
    batch: &'a Batch,
    when: i64,
    daily: bool,
    /// The service could not judge the rows. It is expected to within minutes.
    outage: bool,
    rows: Vec<TransferRow>,
}

// Undated deferrals require a change of plan or capacity. Only the service
// can specify a retry time. The server accepts one ordered child per parent.
fn retries<'a>(plan: &'a Plan, group: &Audience) -> Result<Vec<Retry<'a>>, String> {
    let parents: HashSet<_> = plan.batches.iter().filter_map(|b| b.request.retry_of.as_deref())
        .chain(plan.settled.iter().filter_map(|b| b.retry_of.as_deref())).collect();
    let mut found = Vec::new();
    for b in &plan.batches {
        if b.superseded || parents.contains(b.request.batch_id.as_str()) { continue; }
        let Some(receipt) = &b.receipt else { continue; };
        let mut due = None;
        let mut outage = false;
        let mut rows = Vec::new();
        for result in &receipt.results {
            let Some(date) = result.retry_at.as_deref() else { continue; };
            if result.status != "deferred" { return Err(CHANGED.into()); }
            let when = chrono::DateTime::parse_from_rfc3339(date).map_err(|_| CHANGED)?.timestamp();
            if when <= b.after { continue; }
            let daily = result.reason.as_deref() == Some("daily_limit");
            if due.replace((when, daily)).is_some_and(|d| d != (when, daily)) { return Err(CHANGED.into()); }
            outage |= result.reason.as_deref() == Some("history_unavailable");
            let row = b.request.rows.get(result.index).ok_or(CHANGED)?;
            if stands(group, &b.request.source, row) { rows.push(row.clone()); }
        }
        let Some((when, daily)) = due.filter(|_| !rows.is_empty()) else { continue; };
        // Service outages must not consume the days a large list needs.
        if (daily && b.daily >= 52) || (!daily && b.depth >= 13) { continue; }
        found.push(Retry { batch: b, when, daily, outage, rows });
    }
    Ok(found)
}

fn deferred(list: &List, excluded: &HashSet<String>, now: i64) -> Result<(Option<Batch>, Option<i64>), String> {
    let plan = list.transfer.as_ref().ok_or(CHANGED)?;
    // An unanswered request may still have been stored, so nothing is asked again beside it.
    if plan.batches.iter().any(|b| !b.superseded && b.attempted && b.receipt.is_none()
        && (b.request.rows.iter().all(|r| r.suppressed.is_some()) || plan.suppressed_first(&b.request.source))) {
        return Err(CHANGED.into());
    }
    let mut earliest: Option<i64> = None;
    for Retry { batch: b, when, daily, rows, .. } in retries(plan, &audience(list, excluded)?)? {
        if rows.iter().any(|r| r.suppressed.is_none()) && !plan.suppressed_first(&b.request.source) { continue; }
        if when >= now {
            earliest = Some(earliest.map_or(when, |old| old.min(when)));
            continue;
        }
        let request = ImportBatch {
            batch_id: uuid::Uuid::new_v4().to_string(), retry_of: Some(b.request.batch_id.clone()),
            rows, ..b.request.clone()
        };
        check_rows(list, excluded, &request)?;
        return Ok((Some(Batch { request, superseded: false, misses: 0, depth: b.depth + u8::from(!daily), daily: b.daily + u8::from(daily), after: when, attempted: false, refused: false, receipt: None }), None));
    }
    Ok((None, earliest))
}

#[path = "transfer/awaited.rs"]
pub(crate) mod awaited;
#[path = "transfer/online.rs"]
pub(crate) mod online;
pub(crate) use awaited::readers_uploaded;

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "upload_tests.rs"]
mod upload_tests;
