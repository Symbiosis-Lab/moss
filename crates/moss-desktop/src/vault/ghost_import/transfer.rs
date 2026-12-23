//! Publisher consent and delivery are separate from creating the local list.
//! An unanswered request keeps its original identity until we have a receipt.
use super::*;
use crate::email::client::{ImportAuthority, EmailClient, ImportBatch, ImportCapability, ImportReceipt, TransferRow, IMPORT_STATEMENT};
use crate::infra::folder_state::{session_for, DesktopFolderState};
use crate::system::folder_session::FolderSession;
use moss_build::build::site_config::{get_domain_config, resolve_environment};
use moss_build::types::events::{PublishTarget, PublishVerdictState};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Manager;

// Enable only after owner authorization, receipts and suppression history
// have been verified on the serving deployment.
pub(crate) const TRANSFER_ENABLED: bool = false;
// Pasted and CSV lists use the older import request until the service takes
// them for every site that request serves.
pub(crate) const MANUAL_TRANSFER_ENABLED: bool = false;
const CHANGED: &str = "The subscriber list or site changed. Open Subscribers again.";
const WAIT: &str = "Could not verify the newsletter service. The list is saved locally.";

#[tauri::command]
#[specta::specta]
pub fn subscriber_statement_available() -> bool { MANUAL_TRANSFER_ENABLED }

/// The open site a pasted or CSV list joins the transfer in, or `None` while such lists use the older request.
pub(crate) fn manual_session(webview: &str, folder: &Path) -> Result<Option<Arc<FolderSession>>, String> {
    if !MANUAL_TRANSFER_ENABLED { return Ok(None); }
    crate::system::window_controller::require_app_shell(webview, "Import subscribers")?;
    crate::infra::folder_state::session_for(folder)
        .filter(|s| s.is_current() && !s.cancel.is_cancelled()).ok_or_else(|| "This site is no longer open.".into()).map(Some)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Action {
    #[serde(default)]
    sign_in: Option<String>,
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
        Ok(Self { source: source.into(), addresses, authority, sign_in: list.migration.as_ref().map(|m| m.handoff.clone()) })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Plan {
    destination: String,
    batches: Vec<Batch>,
    #[serde(default)]
    settled: Vec<Settled>,
    #[serde(default)]
    retired: Vec<Retired>,
}

#[derive(Serialize, Deserialize)]
struct Retired {
    destination: String,
    batches: Vec<Batch>,
    settled: Vec<Settled>,
    pending: BTreeMap<String, Action>,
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
    weekly: u8,
    #[serde(default)]
    after: i64,
    request: ImportBatch,
    attempted: bool,
    receipt: Option<ImportReceipt>,
}

impl Batch {
    // Nothing was stored, so the request is unsent again. A held import can be released later.
    fn refused(&mut self, checked: &mut HashSet<String>, recheck: &mut Option<i64>) {
        self.attempted = false;
        checked.insert(self.request.batch_id.clone());
        let when = chrono::Utc::now().timestamp() + 86400;
        *recheck = Some(recheck.map_or(when, |old| old.min(when)));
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

    fn suppressed_first(&self) -> bool {
        let mut waiting = HashSet::new();
        for b in &self.batches {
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
        let ready = self.suppressed_first();
        self.batches.iter().find(|b| b.receipt.is_none() && !checked.contains(&b.request.batch_id)
            && (b.superseded || ready || b.request.rows.iter().all(|r| r.suppressed.is_some())))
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
    host: Option<String>,
}

impl Migration {
    // Only a completed signed-in snapshot supplies the handoff and its timestamp.
    pub(super) fn signed(list: &List, source: &str, id: &str, intent_at: String) -> Result<Self, String> {
        let entries = list.sources.get(source).ok_or(CHANGED)?;
        let handoff_id = digest((&list.id, list.identity, source, id, &intent_at, entries))?;
        let authority = ImportAuthority::Migration { intent: "migrate_subscribers".into(), handoff_id, intent_at };
        Ok(Self { source: source.into(), handoff: id.into(), authority, host: None })
    }
}

struct Audience {
    migration: Option<ImportAuthority>,
    rows: Vec<(String, TransferRow)>,
}

fn origin(key: &str) -> &'static str {
    match key {
        "paste" => "paste",
        "import:csv" => "import:csv",
        _ => "import:ghost",
    }
}

// A withdrawal anywhere takes precedence. A second Ghost publication or
// ambiguous evidence cannot confer permission to mail the default audience.
fn audience(list: &List, mut excluded: HashSet<String>) -> Result<Option<Audience>, String> {
    if let Some(m) = &list.migration {
        let ImportAuthority::Migration { handoff_id, intent_at, .. } = &m.authority else { return Err(CHANGED.into()); };
        let entries = list.sources.get(&m.source).ok_or(CHANGED)?;
        if &digest((&list.id, list.identity, &m.source, &m.handoff, intent_at, entries))? != handoff_id {
            return Err(CHANGED.into());
        }
    }
    let mut negatives = BTreeMap::new();
    let mut positives = BTreeMap::new();
    let several = list.sources.keys().filter(|s| origin(s) == "import:ghost").count() > 1;
    for (source, entries) in &list.sources {
        let kind = origin(source);
        for (email, entry) in entries {
            if !entry.present { continue; }
            if let Some(reason) = entry.withdrawal() {
                let previous = negatives.entry(email).or_insert((kind, reason));
                if reason_rank(reason) > reason_rank(previous.1) { *previous = (kind, reason); }
                excluded.insert(email.clone());
            } else if entry.status != Some(SubscriberStatus::Queued) || (several && kind == "import:ghost") {
                excluded.insert(email.clone());
            } else {
                positives.entry(email).or_insert(kind);
            }
        }
    }
    let mut rows = Vec::new();
    for (email, (kind, reason)) in negatives {
        rows.push((kind.to_owned(), TransferRow { email: email.clone(), suppressed: Some(reason.into()), subscribed: None }));
    }
    for (email, kind) in positives {
        if !excluded.contains(email) && !list.removed.contains(email) {
            rows.push((kind.to_owned(), TransferRow { email: email.clone(), suppressed: None, subscribed: Some(true) }));
        }
    }
    if rows.is_empty() && list.transfer.is_none() { return Ok(None); }
    Ok(Some(Audience { migration: list.migration.as_ref().filter(|m| m.host.is_none()).map(|m| m.authority.clone()), rows }))
}

fn prepare(list: &List, audience: Audience, cap: &ImportCapability, destination: String) -> Result<Plan, String> {
    if !cap.ready || cap.max_rows == 0 || cap.statement != IMPORT_STATEMENT || cap.scopes != [""] { return Err(WAIT.into()); }
    let limit = cap.max_rows.min(10_000);
    let mut by_source = BTreeMap::new();
    for (source, row) in audience.rows {
        let (id, authority) = if source == "import:ghost" {
            let Some(authority) = &audience.migration else { continue; };
            if list.sources.keys().filter(|k| origin(k) == "import:ghost").count() != 1 { continue; }
            ("", authority)
        } else {
            let entry = list.sources.get(&source).and_then(|entries| entries.get(&row.email)).ok_or(CHANGED)?;
            let Some(action) = list.pending.get(&entry.handoff) else { continue; };
            if action.source != source || action.addresses.get(&row.email) != Some(&row.suppressed) { return Err(CHANGED.into()); }
            (entry.handoff.as_str(), &action.authority)
        };
        by_source.entry((row.suppressed.is_none(), source, id)).or_insert_with(|| (authority, Vec::new())).1.push(row);
    }
    let mut batches = Vec::new();
    for ((_, source, _), (authority, rows)) in by_source {
        batches.extend(rows.chunks(limit).map(|chunk| Batch {
            superseded: false, misses: 0, depth: 0, weekly: 0, after: 0, attempted: false, receipt: None,
            request: ImportBatch {
                version: 1, site_id: cap.site_id.clone(), incarnation: cap.incarnation.clone(), audience: cap.audience.clone(),
                batch_id: uuid::Uuid::new_v4().to_string(), scope: String::new(),
                authority: authority.clone(), source: source.clone(),
                rows: chunk.to_vec(), retry_of: None,
            },
        }));
    }
    if batches.iter().any(|b| !b.request.valid_for(&cap.site_id)) { return Err(CHANGED.into()); }
    Ok(Plan { destination, batches, settled: Vec::new(), retired: Vec::new() })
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

    fn client(&self) -> Result<(EmailClient, String, String, String), String> {
        let folder = self.current()?;
        let path = folder.to_str().ok_or(CHANGED)?;
        let raw = crate::domain::config::read_managed_toml(&folder.join(".moss/config.toml"))?.ok_or(WAIT)?;
        let settings = moss_build::config::ConfigFile::parse(&raw)?;
        if !settings.hosted_email_channel()? { return Err(WAIT.into()); }
        let config = get_domain_config(path).map_err(|_| CHANGED)?;
        let (site, generation) = crate::deploy::app_seam::moss_resume_inputs(folder, &config).ok_or(WAIT)?;
        moss_build::deploy::validate_site_id(&site)?;
        let verdict = self.session.extension::<DesktopFolderState>().latest_moss_verdict().ok_or(WAIT)?;
        let env = resolve_environment(path);
        if verdict.folder != path || verdict.state != PublishVerdictState::Live || verdict.target != PublishTarget::Moss
            || generation != verdict.generation || crate::build::features::email::read_site_languages(folder).is_none_or(|a| a.len() != 1 || !a[0].scope.is_empty())
            || moss_build::deploy::view_site_url_for(&config, &site, env.clone()) != verdict.url.trim_end_matches('/') {
            return Err(WAIT.into());
        }
        let identity = crate::identity::Identity::load_for_signing(folder).map_err(|_| WAIT)?;
        let key = digest((&identity.pubkey, env.seta_url(), &site, &verdict.url))?;
        Ok((EmailClient::for_import(site, &identity, &env), digest((&key, generation))?, verdict.url, key))
    }

    async fn service(&self) -> Result<Service, String> {
        if !TRANSFER_ENABLED { return Err(WAIT.into()); }
        let (client, key, address, stable) = self.client()?;
        let signed = self.change(|list, _| Ok((list.migration.is_some(), false)))?;
        let cap = client.import_capability(signed).await?;
        if !cap.ready || self.client()?.1 != key {
            return Err(WAIT.into());
        }
        let site = digest((&stable, &address, &cap.site_id, &cap.incarnation, &cap.audience.audience_id, &cap.owner_email, &cap.scopes, &cap.statement))?;
        let destination = format!("{site}:{}", cap.audience.audience_revision);
        Ok(Service { client, cap, destination, key })
    }

    async fn migrate(&self) -> Result<(), String> {
        if !self.change(|list, _| {
            self.no_import()?;
            Ok((pending(list), false))
        })? { return Ok(()); }
        let service = self.service().await?;
        self.change(|list, excluded| {
            self.no_import()?;
            let changed = enroll(list, excluded, &service.cap, &service.destination)?;
            Ok(((), changed))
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
    !list.pending.is_empty() || list.migration.as_ref().is_some_and(|m| m.host.is_none())
}

fn enroll(list: &mut List, excluded: HashSet<String>, cap: &ImportCapability, destination: &str) -> Result<bool, String> {
    if !pending(list) { return Ok(false); }
    if list.migration.as_ref().and_then(|m| m.host.as_deref()).is_some_and(|host| host != destination) {
        return Err(CHANGED.into());
    }
    if let Some(plan) = list.transfer.as_mut().filter(|p| p.destination != destination) {
        // A fresh sign-in can start a new revision of this audience only.
        let (site, revision) = destination.split_once(':').ok_or(CHANGED)?;
        let (previous, _) = plan.destination.split_once(':').ok_or(CHANGED)?;
        if site != previous || revision != cap.audience.audience_revision
            || !list.migration.as_ref().is_some_and(|m| m.host.is_none())
            || plan.retired.iter().any(|r| r.destination == destination) {
            return Err(CHANGED.into());
        }
        let sign_in = &list.migration.as_ref().ok_or(CHANGED)?.handoff;
        let (fresh, pending) = std::mem::take(&mut list.pending).into_iter()
            .partition(|(_, action)| action.sign_in.as_ref() == Some(sign_in));
        list.pending = fresh;
        plan.retired.push(Retired {
            destination: std::mem::replace(&mut plan.destination, destination.into()),
            batches: std::mem::take(&mut plan.batches),
            settled: std::mem::take(&mut plan.settled),
            pending,
        });
    }
    if let Some(group) = audience(list, excluded)? {
        let mut plan = prepare(list, group, cap, destination.into())?;
        if let Some(prior) = &mut list.transfer {
            prior.batches.append(&mut plan.batches);
        } else if !plan.batches.is_empty() {
            list.transfer = Some(plan);
        }
    }
    if let Some(m) = &mut list.migration { m.host = Some(destination.into()); }
    list.pending.clear();
    Ok(true)
}

#[derive(Default)]
struct Runner {
    lock: tokio::sync::Mutex<()>,
    timer: std::sync::Mutex<Option<moss_build::vault::import::CancellationToken>>,
}

pub(crate) fn resume(app: &tauri::AppHandle, session: &Arc<FolderSession>) {
    if !TRANSFER_ENABLED { return; }
    let Ok(data) = app.path().app_data_dir() else { return; };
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
            if at.current().is_ok() {
                crate::events::emit_moss_event(&app, crate::events::MossEvent::LocalSubscribersChanged);
            }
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
                        pending_batch(list, &current.destination, &batch)?.attempted = true;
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
            if self.client()?.1 != service.key { return Err(CHANGED.into()); }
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
        if self.client()?.1 != service.key { return Err(CHANGED.into()); }
        self.change(|list, _| {
            let plan = list.transfer.as_ref().ok_or(CHANGED)?;
            if plan.destination != service.destination { return Err(CHANGED.into()); }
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
    let current = audience(list, excluded.clone())?.ok_or(CHANGED)?;
    let available: BTreeMap<_, _> = current.rows.iter().map(|(source, row)| (&row.email, (source, row))).collect();
    let mut changed = false;
    list.transfer.as_mut().ok_or(CHANGED)?.batches.retain_mut(|batch| {
        if batch.attempted { return true; }
        // Refused after a newer export replaced it. That export lists its withdrawals again.
        if batch.superseded { changed = true; return false; }
        batch.request.rows.retain(|row| {
            let keep = available.get(&row.email).is_some_and(|(source, expected)|
                *source == &batch.request.source && row.subscribed == expected.subscribed && row.suppressed == expected.suppressed);
            changed |= !keep;
            keep
        });
        !batch.request.rows.is_empty()
    });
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
    let current = audience(list, excluded.clone())?.ok_or(CHANGED)?;
    let available: BTreeMap<_, _> = current.rows.iter().map(|(source, row)| (&row.email, (source, row))).collect();
    for row in &batch.rows {
        let (source, expected) = available.get(&row.email).ok_or(CHANGED)?;
        if *source != &batch.source || expected.suppressed != row.suppressed || expected.subscribed != row.subscribed {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

// Undated deferrals require a change of plan or capacity. Only the service
// can specify a retry time. The server accepts one ordered child per parent.
fn deferred(list: &List, excluded: &HashSet<String>, now: i64) -> Result<(Option<Batch>, Option<i64>), String> {
    let plan = list.transfer.as_ref().ok_or(CHANGED)?;
    let ready = plan.suppressed_first();
    let parents: HashSet<_> = plan.batches.iter().filter_map(|b| b.request.retry_of.as_deref())
        .chain(plan.settled.iter().filter_map(|b| b.retry_of.as_deref())).collect();
    let mut earliest: Option<i64> = None;
    for b in &plan.batches {
        if b.superseded || parents.contains(b.request.batch_id.as_str()) { continue; }
        if !ready && b.request.rows.iter().any(|r| r.suppressed.is_none()) { continue; }
        if !b.attempted { continue; }
        let receipt = b.receipt.as_ref().ok_or(CHANGED)?;
        let mut due = None;
        let mut rows = Vec::new();
        for result in &receipt.results {
            let Some(date) = result.retry_at.as_deref() else { continue; };
            if result.status != "deferred" { return Err(CHANGED.into()); }
            let when = chrono::DateTime::parse_from_rfc3339(date).map_err(|_| CHANGED)?.timestamp();
            if when <= b.after { continue; }
            let weekly = matches!(result.reason.as_deref(), Some("weekly_limit" | "site_limit"));
            if due.replace((when, weekly)).is_some_and(|d| d != (when, weekly)) { return Err(CHANGED.into()); }
            let row = b.request.rows.get(result.index).ok_or(CHANGED)?;
            if !list.removed.contains(&row.email) && (!excluded.contains(&row.email) || row.suppressed.is_some()) {
                rows.push(row.clone());
            }
        }
        let Some((when, weekly)) = due.filter(|_| !rows.is_empty()) else { continue; };
        // Service outages must not consume a large list's weekly admission windows.
        if (weekly && b.weekly >= 52) || (!weekly && b.depth >= 8) { continue; }
        if when >= now {
            earliest = Some(earliest.map_or(when, |old| old.min(when)));
            continue;
        }
        let request = ImportBatch {
            batch_id: uuid::Uuid::new_v4().to_string(), retry_of: Some(b.request.batch_id.clone()),
            rows, ..b.request.clone()
        };
        check_rows(list, excluded, &request)?;
        return Ok((Some(Batch { request, superseded: false, misses: 0, depth: b.depth + u8::from(!weekly), weekly: b.weekly + u8::from(weekly), after: when, attempted: false, receipt: None }), None));
    }
    Ok((None, earliest))
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
