//! The folder holds a reference, never an address or an operation that can send.
use super::*;
use crate::email::{storage, OutboxOp, Subscriber, SubscriberStatus};
use std::collections::{BTreeMap, HashSet};
use serde_json::Value;

#[path = "transfer.rs"]
pub(crate) mod transfer;

#[derive(serde::Serialize, serde::Deserialize)]
struct List {
    folder: PathBuf,
    identity: (u64, u64),
    id: String,
    last_handoff: String,
    sources: BTreeMap<String, BTreeMap<String, Entry>>,
    #[serde(default)]
    transfer: Option<transfer::Plan>,
    #[serde(default)]
    migration: Option<transfer::Migration>,
    #[serde(default)]
    pending: BTreeMap<String, transfer::Action>,
    removed: HashSet<String>,
}

fn reference(folder: &Path) -> Result<PathBuf, String> {
    let paths = moss_build::moss_paths::MossPaths::new(folder);
    let dir = paths.data_dir().join("email");
    let file = dir.join("ghost-readers");
    for path in [paths.root(), &paths.data_dir(), &dir, &file] {
        if path.is_symlink() { return Err("The subscriber list must be inside the site.".into()); }
    }
    Ok(file)
}

fn record(app_data: &Path, folder: &Path) -> Result<PathBuf, String> {
    let dir = app_data.join("ghost-subscribers");
    for path in [app_data, &dir] {
        let meta = fs::symlink_metadata(path).map_err(|_| "Private subscriber storage unavailable.")?;
        if !PRIVATE_STORAGE || !meta.is_dir() { return Err("Invalid private subscriber storage.".into()); }
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 { return Err("Subscriber storage must remain private.".into()); }
        }
    }
    let root = fs::canonicalize(app_data).map_err(|_| "Private storage is unavailable.")?;
    if root.starts_with(fs::canonicalize(folder).map_err(|_| "Site unavailable.")?) {
        return Err("Import storage must be outside the site folder.".into());
    }
    Ok(dir.join(folder_key(folder)?))
}

fn read(file: &Path, folder: &Path) -> Result<List, String> {
    let list: List = serde_json::from_slice(&private_read(file)?).map_err(|_| "Invalid subscriber record.")?;
    list.verify(folder)?;
    Ok(list)
}

fn write(file: &Path, list: &List) -> Result<(), String> {
    let bytes = serde_json::to_vec(list).map_err(|_| "Could not record subscribers.")?;
    moss_build::infra::atomic_write::write_private_atomic(file, bytes)
        .map_err(|_| "Could not save the subscriber list.".into())
}

fn normalized(email: &str) -> String { email.trim().to_lowercase() }

fn blocked(dir: &Path, cached: &[Subscriber], display: bool) -> Result<HashSet<String>, String> {
    let mut seen: HashSet<_> = cached.iter().map(|s| normalized(&s.email)).collect();
    let outbox = dir.join("outbox.jsonl");
    let list = dir.join("subscribers.csv");
    if outbox.is_symlink() { return Err("Linked subscriber files.".into()); }
    if display { seen.extend(storage::left_read(&list).map_err(|_| "Cannot read existing subscribers.")?); }
    for op in storage::outbox_read(&outbox).map_err(|_| "Cannot read local subscriber changes.")? {
        match op {
            OutboxOp::Import { rows, .. } => seen.extend(rows.iter().map(|row| normalized(&row.email))),
            OutboxOp::Add { email, .. } => { seen.insert(normalized(&email)); }
            OutboxOp::Remove { email, .. } | OutboxOp::SetScope { email, .. } => {
                if display { seen.insert(normalized(&email)); }
            }
        }
    }
    Ok(seen)
}

impl List {
    fn verify(&self, folder: &Path) -> Result<(), String> {
        if private_read(&reference(folder)?)? != self.id.as_bytes()
            || folder_identity(folder)? != self.identity
            || fs::canonicalize(folder).map_err(|_| "Site unavailable.")? != self.folder {
            return Err("These subscribers belong to a different site.".into());
        }
        Ok(())
    }

    fn visible(&self, mut excluded: HashSet<String>) -> Vec<Subscriber> {
        let mut rows = BTreeMap::new();
        for (email, entry) in self.sources.values().flatten() {
            if !entry.present || self.removed.contains(email) { continue; }
            let Some(status) = entry.status else {
                excluded.insert(email.clone());
                rows.remove(email);
                continue;
            };
            if excluded.contains(email) { continue; }
            rows.entry(email.clone())
                .and_modify(|s: &mut Subscriber| s.status = SubscriberStatus::Uncertain)
                .or_insert_with(|| Subscriber {
                    email: email.clone(), status, scope: String::new(), subscribed_at: entry.date.clone(), legacy_pre_scope: false,
                });
        }
        rows.into_values().collect()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Evidence {
    subscribed: Option<bool>,
    suppressed: bool,
    #[serde(default)]
    reason: Option<String>,
    newsletters: Option<Vec<String>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Entry {
    handoff: String,
    newsletter: Option<String>,
    evidence: Vec<Evidence>,
    present: bool,
    pub(super) status: Option<SubscriberStatus>,
    date: String,
}

fn reason_rank(reason: &str) -> u8 {
    match reason { "complained" => 2, "bounced" => 1, _ => 0 }
}

impl Entry {
    pub(super) fn withdrawal(&self) -> Option<&str> {
        self.evidence.iter().filter_map(|e| {
            if e.suppressed { return Some(e.reason.as_deref().unwrap_or("unsubscribed")); }
            (e.subscribed == Some(false) || e.newsletters.as_ref().is_some_and(Vec::is_empty)).then_some("unsubscribed")
        }).max_by_key(|reason| reason_rank(reason))
    }
}

fn valid_address(raw: &str) -> Option<String> {
    let email = normalized(raw);
    moss_build::identity::verify_email::validate_email(&email).ok()?;
    Some(email)
}

pub(super) fn classify(mut list: Value, handoff: &str) -> Result<BTreeMap<String, Entry>, String> {
    let single = list["moss_single_newsletter_id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let mut entries = BTreeMap::new();
    for member in list.get_mut("members").and_then(Value::as_array_mut).ok_or("Invalid Ghost members.")?.drain(..) {
        let Some(address) = member["email"].as_str() else { continue };
        let Some(email) = valid_address(address) else { continue };
        let entry = entries.entry(email).or_insert_with(|| Entry {
            handoff: handoff.into(), newsletter: single.clone(), evidence: vec![], present: true,
            status: Some(SubscriberStatus::Queued), date: String::new(),
        });
        let suppressed = member.get("email_suppression").is_some_and(|value| {
            let flag = value.get("suppressed").unwrap_or(value);
            !value.is_null() && !value.as_object().is_some_and(|o| o.is_empty()) && flag.as_bool() != Some(false)
        });
        let letters = member["newsletters"].as_array();
        let subscribed = member["subscribed"].as_bool();
        let eligible = if member.get("newsletters").is_some() {
            letters.is_some_and(|letters| !letters.is_empty())
        } else { subscribed == Some(true) };
        if suppressed || subscribed == Some(false) || !eligible {
            entry.status = None;
        } else if entry.status.is_some() && !letters.is_some_and(|letters|
            letters.len() == 1 && single.is_some() && letters[0]["id"].as_str() == single.as_deref()
            && letters[0]["status"].as_str().is_none_or(|status| status == "active")) {
            entry.status = Some(SubscriberStatus::Uncertain);
        }
        let newsletters = letters.and_then(|items| items.iter()
            .map(|letter| letter["id"].as_str().map(str::to_owned)).collect::<Option<Vec<_>>>());
        let reason = member["email_suppression"]["reason"].as_str().and_then(|reason| match reason {
            "bounced" | "complained" | "unsubscribed" => Some(reason.to_owned()),
            _ => None,
        });
        entry.evidence.push(Evidence { subscribed, suppressed, reason, newsletters });
    }
    Ok(entries)
}

pub(super) fn read_members(files: &[PathBuf], id: &str) -> Result<BTreeMap<String, Entry>, String> {
    let mut matches = files.iter().filter(|p| p.file_name().is_some_and(|n| n == "members.json"));
    let file = matches.next().ok_or("No Ghost members were exported.")?;
    if matches.next().is_some() { return Err("Multiple Ghost exports found.".into()); }
    let list: Value = serde_json::from_slice(&private_read(file)?).map_err(|_| "Invalid Ghost members.")?;
    if list["moss_complete"].as_bool() != Some(true) { return Err("The Ghost member list is incomplete.".into()); }
    classify(list, id)
}

pub fn recover_subscribers(app_data: &Path, folder: &Path) -> Result<Option<usize>, String> {
    if !PRIVATE_STORAGE { return Ok(None); }
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let directory = member_directory(app_data, folder)?;
    if CLAIMED.lock().map_err(|_| "Private reader storage is busy.")?.contains(&directory) { return Ok(None); }
    if !directory.join(".ready-ghost").exists() {
        if handoff_header(&directory)?.is_some_and(|record| record.site.is_some()) {
            return Err("The Ghost import did not finish. Try again.".into());
        }
        return Ok(None);
    }
    enqueue(app_data, folder, &directory).map(Some)
}

/// The raw handoff survives until both the private list and its reference are durable.
pub fn queue_subscribers(app_data: &Path, folder: &Path) -> Result<usize, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let directory = member_directory(app_data, folder)?;
    enqueue(app_data, folder, &directory)
}

fn enqueue(app_data: &Path, folder: &Path, directory: &Path) -> Result<usize, String> {
    let Some(handoff) = handoff_header(directory)? else { return Ok(0) };
    if private_read(&directory.join(".ready-ghost"))? != handoff.id.as_bytes() {
        return Err("The Ghost handoff has changed.".into());
    }
    let identity = folder_identity(folder)?;
    if handoff.identity != Some(identity) { return Err("The original import folder is unavailable.".into()); }
    if handoff.folder != fs::canonicalize(folder).map_err(|_| "Site unavailable.")?
        || CLAIMED.lock().map_err(|_| "Private reader storage is busy.")?.iter().any(|path| path == directory) {
        return Err("The waiting reader list changed.".into());
    }
    let source = handoff.site.as_deref().filter(|s| !s.is_empty()).ok_or("Unverified Ghost source.")?;
    let incoming = read_members(&reader_files(directory), &handoff.id)?;
    let count = save_source(app_data, folder, identity, &handoff.id, handoff.created, Update::Snapshot(source, handoff.migrate), incoming)?;
    fs::remove_dir_all(directory).map_err(|_| "Could not remove the private reader export.")?;
    Ok(count)
}

enum Update<'a> { Snapshot(&'a str, bool), Csv, Paste(bool) }

fn save_source(app_data: &Path, folder: &Path, identity: (u64, u64), id: &str, created: u64,
    update: Update<'_>, incoming: BTreeMap<String, Entry>) -> Result<usize, String> {
    let canonical = fs::canonicalize(folder).map_err(|_| "Site unavailable.")?;
    if folder_identity(folder)? != identity { return Err("The import folder changed.".into()); }
    let source = match update { Update::Snapshot(url, _) => url, Update::Csv => "import:csv", Update::Paste(_) => "paste" };
    let link = reference(folder)?;
    let dir = link.parent().ok_or("Invalid subscriber folder.")?;
    let csv = dir.join("subscribers.csv");
    if csv.is_symlink() || dir.join("outbox.jsonl").is_symlink() { return Err("Linked subscriber files.".into()); }
    let cache = storage::subscribers_read(&csv).map_err(|_| "Cannot read existing subscribers.")?;
    private_dir(&app_data.join("ghost-subscribers"))?;
    let file = record(app_data, folder)?;
    let mut list = if file.try_exists().map_err(|_| "Cannot inspect private subscribers.")? {
        let prior: List = serde_json::from_slice(&private_read(&file)?).map_err(|_| "Invalid subscriber record.")?;
        let matches = if link.try_exists().map_err(|_| "Cannot inspect subscriber reference.")? {
            private_read(&link)? == prior.id.as_bytes()
        } else {
            prior.last_handoff == id
        };
        if !matches || prior.folder != canonical || prior.identity != identity {
            return Err("These subscribers belong to another site.".into());
        }
        prior
    } else {
        if link.exists() { return Err("The original private subscriber record is unavailable.".into()); }
        List {
            id: uuid::Uuid::new_v4().to_string(), folder: canonical, identity,
            transfer: None, migration: None, pending: BTreeMap::new(), last_handoff: String::new(), sources: BTreeMap::new(), removed: HashSet::new(),
        }
    };
    let excluded = blocked(dir, &cache, true)?;
    let date = chrono::DateTime::from_timestamp(created as i64, 0).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

    if matches!(update, Update::Snapshot(..)) && list.last_handoff != id {
        if let Some(plan) = list.transfer.as_mut() { plan.supersede_ghost(); }
    }
    if !matches!(update, Update::Snapshot(..)) {
        let action = transfer::Action::new(&list, source, id, &date, &incoming, matches!(update, Update::Paste(true)))?;
        list.pending.insert(id.to_owned(), action);
    }
    let entries = list.sources.entry(source.to_owned()).or_default();
    if let Update::Snapshot(..) = update {
        for (email, old) in &mut *entries { old.present = old.withdrawal().is_some() || incoming.contains_key(email); }
    }
    for (email, mut entry) in incoming {
        entry.date = date.clone();
        if let Some(old) = entries.get(&email) {
            if let Some(reason) = old.withdrawal() {
                if entry.withdrawal().is_none_or(|new| reason_rank(new) <= reason_rank(reason)) { continue; }
            } else if old.status.is_none() && entry.withdrawal().is_none() { continue; }
        }
        entries.insert(email, entry);
    }
    if let Update::Snapshot(url, authorized) = update {
        list.migration = authorized.then(|| transfer::Migration::signed(&list, url, id, date)).transpose()?;
    }
    let count = list.visible(excluded).len();
    list.last_handoff = id.into();
    if folder_identity(folder)? != identity { return Err("The import folder changed.".into()); }
    write(&file, &list)?;
    if folder_identity(folder)? != identity { return Err("The import folder changed.".into()); }
    moss_build::infra::atomic_write::write_private_atomic(&link, list.id.as_bytes())
        .map_err(|_| "Cannot save the subscriber reference.")?;
    Ok(count)
}

fn add_entry(entries: &mut BTreeMap<String, Entry>, raw: &str, opted: Option<bool>, id: &str) -> Option<()> {
    let email = valid_address(raw)?;
    let status = opted.filter(|yes| *yes).map(|_| SubscriberStatus::Queued);
    let entry = entries.entry(email).or_insert_with(|| Entry {
        handoff: id.into(), newsletter: None, evidence: Vec::new(), present: true, status, date: String::new(),
    });
    if status.is_none() { entry.status = None; }
    entry.evidence.push(Evidence { subscribed: opted, suppressed: false, reason: None, newsletters: None });
    Some(())
}

pub(super) fn csv_entries(bytes: &[u8], id: &str) -> Result<BTreeMap<String, Entry>, String> {
    let invalid = || "The waiting reader list is invalid.".to_string();
    let mut reader = csv::Reader::from_reader(bytes);
    let headers = reader.headers().map_err(|_| invalid())?.clone();
    let column = |name: &str| {
        let mut matches = headers.iter().enumerate().filter(|(_, h)| h.trim().eq_ignore_ascii_case(name));
        let first = matches.next().map(|(i, _)| i);
        if matches.next().is_some() { return Err(invalid()); }
        Ok(first)
    };
    let email = column("email")?.ok_or_else(invalid)?;
    let subscribed = column("subscribed_to_emails")?;
    let mut entries = BTreeMap::new();
    for row in reader.records() {
        let row = row.map_err(|_| invalid())?;
        let value = subscribed.and_then(|i| row.get(i)).unwrap_or_default().trim();
        let opted = if value.eq_ignore_ascii_case("true") { Some(true) }
            else if value.eq_ignore_ascii_case("false") { Some(false) } else { None };
        let _ = add_entry(&mut entries, row.get(email).ok_or_else(invalid)?, opted, id);
    }
    Ok(entries)
}

pub(crate) fn append_paste(data: &Path, folder: &Path, rows: &[crate::email::ImportRow], stated: bool) -> Result<(), String> {
    let id = uuid::Uuid::new_v4().to_string();
    let identity = folder_identity(folder)?;
    let mut entries = BTreeMap::new();
    for row in rows {
        if !row.scope.is_empty() { return Err("Choose a single default newsletter.".into()); }
        add_entry(&mut entries, &row.email, Some(true), &id).ok_or("Invalid subscriber address.")?;
    }
    if entries.is_empty() { return Err("No subscriber addresses.".into()); }
    let _mutation = storage::subscriber_mutation();
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let data = storage_outside_site(data, folder)?;
    save_source(&data, folder, identity, &id, unix_seconds(std::time::SystemTime::now()), Update::Paste(stated), entries)?;
    Ok(())
}

pub(crate) fn append_csv(data: &Path, folder: &Path, id: &str) -> Result<usize, String> {
    let _mutation = storage::subscriber_mutation();
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let identity = folder_identity(folder)?;
    let directory = member_directory(data, folder)?;
    let record = read_handoff(&directory)?.ok_or("No readers are waiting.")?;
    if record.id != id || record.needs_sign_in || record.identity != Some(identity)
        || record.folder != fs::canonicalize(folder).map_err(|_| "Site unavailable.")? {
        return Err("The waiting reader list changed.".into());
    }
    let files = reader_files(&directory);
    let mut csvs = files.iter().filter(|f| f.file_name().is_some_and(|n| n == "members.csv"));
    let file = csvs.next().ok_or("Missing subscriber list.")?;
    if csvs.next().is_some() { return Err("Multiple subscriber lists.".into()); }
    let entries = csv_entries(&private_read(file)?, id)?;
    if entries.is_empty() { return Err("No subscriber addresses.".into()); }
    let count = entries.values().filter(|e| e.status.is_some()).count();
    save_source(data, folder, identity, id, unix_seconds(std::time::SystemTime::now()), Update::Csv, entries)?;
    fs::remove_dir_all(directory).map_err(|_| "Could not remove the private reader export.")?;
    Ok(count)
}

pub(crate) fn append_local(app_data: &Path, folder: &Path, rows: &mut Vec<Subscriber>) -> Result<(), String> {
    rows.extend(local_rows(app_data, folder, Some(rows))?);
    Ok(())
}

// The service cache may exclude an address but cannot provide a private row.
pub(crate) fn local_rows(app_data: &Path, folder: &Path, cached: Option<&[Subscriber]>) -> Result<Vec<Subscriber>, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let link = reference(folder)?;
    if !link.try_exists().map_err(|_| "Cannot inspect private subscribers.")? { return Ok(Vec::new()); }
    let list = read(&record(app_data, folder)?, folder)?;
    let dir = link.parent().ok_or("Invalid subscriber folder.")?;
    let cache;
    let rows = match cached {
        Some(rows) => rows,
        None => {
            let csv = dir.join("subscribers.csv");
            if csv.is_symlink() { return Err("Linked subscriber files.".into()); }
            cache = storage::subscribers_read(&csv).map_err(|_| "Cannot read existing subscribers.")?;
            &cache
        }
    };
    let visible = list.visible(blocked(dir, rows, true)?);
    list.verify(folder)?;
    Ok(visible)
}

pub(crate) fn remove_local(app_data: &Path, folder: &Path, email: &str, local: bool) -> Result<bool, String> {
    local_change(app_data, folder, email, Some(local))
}

pub(crate) fn local_only(app_data: &Path, folder: &Path, email: &str) -> Result<bool, String> {
    local_change(app_data, folder, email, None)
}

fn local_change(app_data: &Path, folder: &Path, email: &str, remove: Option<bool>) -> Result<bool, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let link = reference(folder)?;
    let dir = link.parent().ok_or("Invalid subscriber folder.")?;
    let csv = dir.join("subscribers.csv");
    if csv.is_symlink() { return Err("Linked subscriber files.".into()); }
    let cache = storage::subscribers_read(&csv).map_err(|_| "Cannot read existing subscribers.")?;
    let email = normalized(email);
    let canonical = blocked(dir, &cache, false)?.contains(&email);
    // The button belongs to the list the publisher saw before confirming.
    // A missing private record never authorizes a remote operation.
    let changed = "The subscriber list changed. Open Subscribers again.";
    let local = !canonical;
    if remove.is_some_and(|expected_local| expected_local != local) { return Err(changed.into()); }
    if !link.try_exists().map_err(|_| changed)? {
        return if canonical { Ok(false) } else { Err(changed.into()) };
    }
    let file = record(app_data, folder)?;
    if canonical && !file.try_exists().map_err(|_| changed)? { return Ok(false); }
    let mut list = read(&file, folder)?;
    if !list.sources.values().any(|entries| entries.contains_key(&email)) {
        return if canonical { Ok(false) } else { Err(changed.into()) };
    }
    if remove.is_some() {
        if list.transfer.as_ref().is_some_and(|plan| plan.in_flight(&email)) {
            return Err("Checking this subscriber. Try again after the check finishes.".into());
        }
        if let Some(plan) = list.transfer.as_mut() { plan.exclude(&email); }
        list.removed.insert(email);
        write(&file, &list)?;
    }
    Ok(local)
}
