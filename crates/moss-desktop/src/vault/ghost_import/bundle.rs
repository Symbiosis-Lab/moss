//! Raw Ghost exports and private subscriber records stay outside the site.
use std::{fs, io::Write, path::{Path, PathBuf}};
use sha2::{Digest, Sha256};

static MEMBERS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Handoff directories an import in this process is writing into.
static CLAIMED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// One import's staging: `export/`, the bundle the engine reads. The readers
/// never stay here; the engine writes them into the folder's handoff.
pub struct Bundle {
    root: PathBuf,
    path: PathBuf,
    pub(super) source: String,
    pub missing: Vec<&'static str>,
}

/// Whether owner-only storage exists here. Without it nothing private is
/// written: a Ghost import is the public site's, and no readers ever wait.
pub const PRIVATE_STORAGE: bool = cfg!(unix);

/// How long an unclaimed reader list is kept while its folder still exists.
pub const UNCLAIMED_RETENTION: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 60 * 60);

#[cfg(unix)]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(unix))]
fn create_private_dir(_: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub fn private_dir(path: &Path) -> Result<(), String> {
    if !PRIVATE_STORAGE {
        return Err("Private Ghost imports are not supported on this platform yet.".into());
    }
    if !path.exists() {
        create_private_dir(path).map_err(|_| "Could not create private import storage.".to_string())?;
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| "Could not inspect import storage.")?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("Import storage must be a private directory.".into());
    }
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|_| "Could not protect private import storage.".to_string())?;
    }
    Ok(())
}

/// Check canonical ancestry before permissions or data are written. An app-cache
/// ancestor symlink must not put a private export under the site's synced tree.
pub fn storage_outside_site(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    let folder = fs::canonicalize(folder).map_err(|_| "The site folder is unavailable.")?;
    let resolved = if path.exists() {
        fs::canonicalize(path).map_err(|_| "Private storage is unavailable.")?
    } else {
        let parent = path.parent().ok_or("Private storage has no parent.")?;
        let name = path.file_name().ok_or("Private storage needs a name.")?;
        fs::canonicalize(parent).map_err(|_| "Private storage parent is unavailable.")?.join(name)
    };
    if resolved.starts_with(folder) { return Err("Import storage must be outside the site folder.".into()); }
    private_dir(path)?;
    fs::canonicalize(path).map_err(|_| "Private storage is unavailable.".into())
}

pub fn private_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() })
        .map_err(|_| "Could not save the private import bundle.".to_string())
}

impl Bundle {
    pub fn create(cache: &Path) -> Result<Self, String> {
        private_dir(cache)?;
        let imports = cache.join("imports");
        private_dir(&imports)?;
        let root = imports.join(uuid::Uuid::new_v4().to_string());
        private_dir(&root)?;
        let bundle = Self { path: root.join("export"), root, source: String::new(), missing: vec![] };
        private_dir(&bundle.path)?;
        Ok(bundle)
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        // Names come from the endpoint table, never the server's filename headers.
        let relative = Path::new(name);
        if relative.components().any(|p| !matches!(p, std::path::Component::Normal(_))) {
            return Err("Invalid import bundle filename.".into());
        }
        let target = self.path.join(relative);
        if let Some(parent) = target.parent() { private_dir(parent)?; }
        private_write(&target, bytes)
    }

    pub fn remove(self) -> Result<(), String> {
        fs::remove_dir_all(&self.root).map_err(|_| "Could not remove the temporary import bundle.".to_string())
    }
}

/// Where an import's engine keeps reader files. A kept handoff becomes the
/// folder's waiting list only through `settle` with a succeeded import that
/// wrote readers; any other directory, a handoff left empty, and one dropped
/// unsettled are deleted, so a cancelled or failed import keeps no readers.
/// A retry exports them again.
pub struct Readers {
    directory: PathBuf,
    kept: bool,
    id: String,
}

impl Readers {
    pub fn directory(&self) -> &Path { &self.directory }

    /// Ends the import whose `result` this is, and says whether its readers
    /// are now the folder's waiting list.
    pub fn settle<T, E>(mut self, result: &Result<T, E>) -> bool {
        self.kept &= result.is_ok();
        self.kept && !reader_files(&self.directory).is_empty()
    }

    pub fn settle_signed_in<T, E>(mut self, result: &Result<T, E>) -> Result<bool, String> {
        self.kept &= result.is_ok();
        if !self.kept || reader_files(&self.directory).is_empty() { return Ok(false); }
        let marker = self.directory.join(".ready-ghost");
        if moss_build::infra::atomic_write::write_private_atomic(&marker, self.id.as_bytes()).is_err() {
            self.kept = false;
            return Err("Could not save the reader list. Import again to retry.".into());
        }
        Ok(true)
    }
}

impl Drop for Readers {
    fn drop(&mut self) {
        let _guard = MEMBERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        CLAIMED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).retain(|d| d != &self.directory);
        if (!self.kept || reader_files(&self.directory).is_empty()) && self.directory.exists()
            && fs::remove_dir_all(&self.directory).is_err() {
            log::error!("Could not remove an import's reader directory.");
        }
    }
}

/// Claim the folder's handoff before content import can fail or be cancelled:
/// its directory and record exist before the engine writes a reader. A list
/// already waiting is never overwritten; a record with no readers beside it,
/// left by an import that ended before writing any, is replaced.
pub fn preserve_members(app_data: &Path, folder: &Path) -> Result<Readers, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    claim(app_data, folder, None)
}

pub fn preserve_signed_in(app_data: &Path, folder: &Path, source: &str) -> Result<Readers, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let mut site = url::Url::parse(source).map_err(|_| "Invalid Ghost site.")?;
    site.set_query(None);
    site.set_fragment(None);
    if !matches!(site.scheme(), "http" | "https") || !site.username().is_empty() || site.password().is_some() {
        return Err("Invalid Ghost site.".into());
    }
    claim(app_data, folder, Some(site.to_string()))
}

#[cfg(unix)]
pub(super) fn folder_identity(folder: &Path) -> Result<(u64, u64), String> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(folder).map(|m| (m.dev(), m.ino())).map_err(|_| "Site unavailable.".into())
}

#[cfg(not(unix))]
pub(super) fn folder_identity(_: &Path) -> Result<(u64, u64), String> { Err("Private storage is unavailable.".into()) }
fn claim(app_data: &Path, folder: &Path, site: Option<String>) -> Result<Readers, String> {
    let identity = site.as_ref().map(|_| folder_identity(folder)).transpose()?;
    let destination = member_directory(app_data, folder)?;
    let mut claimed = CLAIMED.lock().map_err(|_| "Private reader storage is busy.")?;
    let waiting = "Readers are already waiting. Import or discard that list first.";
    if claimed.contains(&destination) { return Err(waiting.into()); }
    if destination.exists() {
        if let Some(old) = handoff_header(&destination)? {
            let marker = destination.join(".ready-ghost");
            if site.is_none() || old.site != site || old.identity != identity || marker.try_exists().map_err(|_| waiting)? {
                return Err(waiting.into());
            }
        }
        fs::remove_dir_all(&destination).map_err(|_| "Could not replace an empty reader record.")?;
    }
    create_private_dir(&destination).map_err(|_| waiting.to_string())?;
    let record = MemberHandoff {
        version: 2,
        identity,
        site,
        id: uuid::Uuid::new_v4().to_string(),
        readers: 0,
        directory: destination.clone(),
        folder: fs::canonicalize(folder).map_err(|_| "The import folder is unavailable.")?,
        created: unix_seconds(std::time::SystemTime::now()),
    };
    let written = serde_json::to_vec(&record).map_err(|_| "Could not record the waiting readers.".to_string())
        .and_then(|bytes| private_write(&destination.join("pending.json"), &bytes));
    if let Err(error) = written {
        let _ = fs::remove_dir_all(&destination);
        return Err(error);
    }
    claimed.push(destination.clone());
    Ok(Readers { directory: destination, kept: true, id: record.id })
}

/// A private directory for readers nobody keeps: an import into a folder whose
/// earlier list is still waiting, or where no private storage exists.
pub fn discarded_readers(cache: &Path) -> Result<Readers, String> {
    let imports = cache.join("imports");
    fs::create_dir_all(&imports).map_err(|_| "Private import cache is unavailable.")?;
    let directory = imports.join(uuid::Uuid::new_v4().to_string());
    if PRIVATE_STORAGE { private_dir(&directory)?; } else {
        fs::create_dir(&directory).map_err(|_| "Private import cache is unavailable.")?;
    }
    Ok(Readers { directory, kept: false, id: String::new() })
}

/// The reader files the engine kept in a handoff: one directory per import
/// beside `pending.json`, holding whatever the export carried.
fn reader_files(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else { return vec![] };
    entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir())
        .filter_map(|path| fs::read_dir(path).ok())
        .flat_map(|files| files.flatten().map(|entry| entry.path()))
        .collect()
}

/// The addresses of the readers who still get emails, from the kept files:
/// Ghost's member list as JSON, else as CSV. A member Ghost sends nothing to
/// never becomes a subscriber.
fn waiting_emails(files: &[PathBuf]) -> Result<Vec<String>, String> {
    let invalid = || "The waiting reader list is invalid.".to_string();
    let named = |name: &str| files.iter().find(|path| path.file_name().is_some_and(|n| n == name));
    let mut emails: Vec<String> = Vec::new();
    let mut excluded = std::collections::HashSet::new();
    if let Some(path) = named("members.json") {
        let list: serde_json::Value = serde_json::from_slice(&private_read(path)?).map_err(|_| invalid())?;
        for (email, entry) in subscribers::classify(list, "")? {
            if entry.status.is_some() { emails.push(email); }
        }
    } else if let Some(path) = named("members.csv") {
        let bytes = private_read(path)?;
        let mut reader = csv::Reader::from_reader(bytes.as_slice());
        let headers = reader.headers().map_err(|_| invalid())?.clone();
        let column = |name: &str| headers.iter().position(|h| h.trim() == name);
        let email = column("email").ok_or_else(invalid)?;
        let subscribed = column("subscribed_to_emails");
        for record in reader.records() {
            let record = record.map_err(|_| invalid())?;
            let status = subscribed.and_then(|i| record.get(i)).unwrap_or_default().trim();
            if !status.eq_ignore_ascii_case("true") {
                if let Some(address) = record.get(email) { excluded.insert(address.trim().to_lowercase()); }
                continue;
            }
            emails.extend(record.get(email).map(|e| e.trim().to_string()));
        }
    }
    emails.retain(|email| email.contains('@') && !excluded.contains(&email.to_lowercase()));
    let mut seen = std::collections::HashSet::new();
    emails.retain(|email| seen.insert(email.to_lowercase()));
    Ok(emails)
}

#[path = "subscribers.rs"]
pub(crate) mod subscribers;
pub use subscribers::{queue_subscribers, recover_subscribers};

/// Safe to expose to the folder report: no member data or private paths.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct MemberReport {
    pub id: String,
    pub readers: usize,
}

/// Native-only handoff for a list importer. Never log or
/// send this value to the site, renderer, or report. The path is validated on read.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberHandoff {
    version: u8,
    #[serde(default)]
    identity: Option<(u64, u64)>,
    #[serde(default)]
    site: Option<String>,
    pub id: String,
    /// Counted from the kept files on every read, never stored.
    #[serde(skip)]
    pub readers: usize,
    pub directory: PathBuf,
    /// The folder's canonical path when the list was kept; the sweep deletes
    /// the list once that folder is gone.
    folder: PathBuf,
    /// Seconds since the Unix epoch.
    created: u64,
}
impl MemberHandoff {
    pub fn report(&self) -> MemberReport {
        MemberReport { id: self.id.clone(), readers: self.readers }
    }
}

fn member_directory(app_data: &Path, folder: &Path) -> Result<PathBuf, String> {
    let app_data = storage_outside_site(app_data, folder)?;
    let imports = app_data.join("imports");
    private_dir(&imports)?;
    Ok(imports.join(folder_key(folder)?))
}

fn folder_key(folder: &Path) -> Result<String, String> {
    let folder = fs::canonicalize(folder).map_err(|_| "The import folder is unavailable.")?;
    Ok(format!("{:x}", Sha256::digest(folder.to_string_lossy().as_bytes())))
}

fn private_read(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "Could not inspect the private reader file.")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("The private reader file is not a regular file.".into());
    }
    #[cfg(unix)] {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if metadata.permissions().mode() & 0o077 != 0 || metadata.nlink() != 1 {
            return Err("The reader file must remain private.".into());
        }
    }
    fs::read(path).map_err(|_| "Could not read the private reader file.".into())
}

/// A record with no reader files beside it is no list: its import is still
/// running, or ended before the engine wrote any.
fn handoff_header(directory: &Path) -> Result<Option<MemberHandoff>, String> {
    if !directory.try_exists().map_err(|_| "Could not inspect private reader storage.")? { return Ok(None); }
    private_dir(directory)?;
    let files = reader_files(directory);
    if files.is_empty() { return Ok(None); }
    let record: MemberHandoff = serde_json::from_slice(&private_read(&directory.join("pending.json"))?)
        .map_err(|_| "The waiting reader record is incomplete or invalid.")?;
    if record.version != 2 || record.directory != directory || uuid::Uuid::parse_str(&record.id).is_err() {
        return Err("The waiting reader record is invalid.".into());
    }
    Ok(Some(record))
}

fn read_handoff(directory: &Path) -> Result<Option<MemberHandoff>, String> {
    if CLAIMED.lock().map_err(|_| "Private reader storage is busy.")?.iter().any(|d| d == directory) {
        return Ok(None);
    }
    let Some(mut record) = handoff_header(directory)? else { return Ok(None); };
    if record.site.is_some() { return Ok(None); }
    let files = reader_files(directory);
    for file in &files { private_read(file)?; }
    record.readers = waiting_emails(&files)?.len();
    Ok(Some(record))
}

/// Read/report the waiting list after restart. A later step may read the reader files
/// under this validated native-only directory; it acknowledges consumption by id
/// ONLY after its list import commits. A failed import leaves the handoff untouched.
pub fn pending_members(app_data: &Path, folder: &Path) -> Result<Option<MemberHandoff>, String> {
    if !PRIVATE_STORAGE {
        return Ok(None);
    }
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    read_handoff(&member_directory(app_data, folder)?)
}

/// The addresses in the list `expected_id` names, read for adding them as
/// subscribers. The list stays until [`remove_pending_members`] is called.
pub fn pending_emails(app_data: &Path, folder: &Path, expected_id: &str) -> Result<Vec<String>, String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let directory = member_directory(app_data, folder)?;
    let record = read_handoff(&directory)?.ok_or("No readers are waiting.")?;
    if record.id != expected_id { return Err("The waiting reader list changed. Open its report again.".into()); }
    let files = reader_files(&directory);
    if files.iter().any(|p| p.file_name().is_some_and(|name| name == "members.json")) {
        return Err("Sign in to Ghost to verify newsletter membership.".into());
    }
    waiting_emails(&files)
}

/// Acknowledge committed consumption, or an explicit discard. The expected id
/// prevents a stale report or old consumer from deleting a newer waiting list.
pub fn remove_pending_members(app_data: &Path, folder: &Path, expected_id: &str) -> Result<(), String> {
    let _guard = MEMBERS.lock().map_err(|_| "Private reader storage is busy.")?;
    let directory = member_directory(app_data, folder)?;
    let record = read_handoff(&directory)?.ok_or("No readers are waiting.")?;
    if record.id != expected_id { return Err("The waiting reader list changed. Open its report again.".into()); }
    fs::remove_dir_all(directory).map_err(|_| "Could not remove the private reader list.".into())
}

fn unix_seconds(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// Run at app start. A list is keyed by its folder's path, so one whose folder
/// was deleted, moved or renamed can never be claimed: it is deleted at once.
/// Any other list is deleted once unclaimed for `UNCLAIMED_RETENTION`.
pub fn sweep_handoffs(app_data: &Path) {
    sweep_at(app_data, std::time::SystemTime::now());
}

pub(super) fn sweep_at(app_data: &Path, now: std::time::SystemTime) {
    let Ok(entries) = fs::read_dir(app_data.join("imports")) else {
        return;
    };
    let _guard = MEMBERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = unix_seconds(now);
    let claimed = CLAIMED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for directory in entries.flatten().map(|entry| entry.path()).filter(|d| !claimed.contains(d)) {
        if expired(&directory, now) && fs::remove_dir_all(&directory).is_err() {
            log::error!("Could not remove an unclaimed reader list.");
        }
    }
}

/// A record with no readers is an import that ended before writing any. A
/// missing or unreadable record expires by its directory's age, so readers'
/// addresses are not kept forever. A folder whose parent is also missing (an
/// unmounted volume, say) is not taken as gone; it waits out the retention instead.
fn expired(directory: &Path, now: u64) -> bool {
    if directory.join("pending.json").exists() && reader_files(directory).is_empty() { return true; }
    let retention = UNCLAIMED_RETENTION.as_secs();
    let record = private_read(&directory.join("pending.json")).ok()
        .and_then(|bytes| serde_json::from_slice::<MemberHandoff>(&bytes).ok());
    let Some(record) = record else {
        let modified = fs::metadata(directory).and_then(|metadata| metadata.modified());
        return modified.is_ok_and(|time| unix_seconds(time).saturating_add(retention) <= now);
    };
    let parent_present = record.folder.parent().is_some_and(Path::exists);
    let folder_gone = matches!(fs::symlink_metadata(&record.folder), Err(error) if error.kind() == std::io::ErrorKind::NotFound);
    let completed = private_read(&directory.join(".ready-ghost")).is_ok_and(|id| id == record.id.as_bytes());
    (folder_gone && parent_present) || (!completed && record.created.saturating_add(retention) <= now)
}

impl Drop for Bundle {
    fn drop(&mut self) {
        if self.root.exists() && fs::remove_dir_all(&self.root).is_err() {
            log::error!("Could not remove private import staging.");
        }
    }
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
