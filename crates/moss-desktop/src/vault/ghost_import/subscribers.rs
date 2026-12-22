//! The folder holds a reference, never an address or an operation that can send.
use super::*;
use crate::email::{storage, OutboxOp, Subscriber, SubscriberStatus};
use std::collections::{BTreeMap, HashSet};
use serde_json::Value;

#[derive(serde::Serialize, serde::Deserialize)]
struct List {
    folder: PathBuf,
    identity: (u64, u64),
    id: String,
    last_handoff: String,
    sources: BTreeMap<String, BTreeMap<String, Entry>>,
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
    if outbox.is_symlink() { return Err("Linked subscriber files.".into()); }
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

pub(super) fn classify(mut list: Value, handoff: &str) -> Result<BTreeMap<String, Entry>, String> {
    let single = list["moss_single_newsletter_id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let mut entries = BTreeMap::new();
    for member in list.get_mut("members").and_then(Value::as_array_mut).ok_or("Invalid Ghost members.")?.drain(..) {
        let Some(address) = member["email"].as_str() else { continue };
        let email = normalized(address);
        if moss_build::identity::verify_email::validate_email(&email).is_err() { continue; }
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
        let newsletters = letters.map(|items| items.iter()
            .filter_map(|letter| letter["id"].as_str().map(str::to_owned)).collect());
        entry.evidence.push(Evidence { subscribed, suppressed, newsletters });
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
            prior.last_handoff == handoff.id
        };
        if !matches || prior.folder != handoff.folder || prior.identity != identity {
            return Err("These subscribers belong to another site.".into());
        }
        prior
    } else {
        if link.exists() { return Err("The original private subscriber record is unavailable.".into()); }
        List {
            id: uuid::Uuid::new_v4().to_string(), folder: handoff.folder, identity,
            last_handoff: String::new(), sources: BTreeMap::new(), removed: HashSet::new(),
        }
    };
    let excluded = blocked(dir, &cache, true)?;
    let date = chrono::DateTime::from_timestamp(handoff.created as i64, 0).unwrap_or_default().to_rfc3339();
    let incoming = read_members(&reader_files(directory), &handoff.id)?;
    let entries = list.sources.entry(source.to_owned()).or_default();
    for (email, old) in &mut *entries { old.present = incoming.contains_key(email); }
    for (email, mut entry) in incoming {
        entry.date = date.clone();
        if entries.get(&email).is_some_and(|old| old.status.is_none()) { continue; }
        entries.insert(email, entry);
    }
    let count = list.visible(excluded).len();
    list.last_handoff = handoff.id;
    if folder_identity(folder)? != identity { return Err("The import folder changed.".into()); }
    write(&file, &list)?;
    if folder_identity(folder)? != identity { return Err("The import folder changed.".into()); }
    moss_build::infra::atomic_write::write_private_atomic(&link, list.id.as_bytes())
        .map_err(|_| "Cannot save the subscriber reference.")?;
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
        list.removed.insert(email);
        write(&file, &list)?;
    }
    Ok(local)
}
