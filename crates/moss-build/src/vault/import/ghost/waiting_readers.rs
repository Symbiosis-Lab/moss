//! The list of readers an import leaves for a site, kept in private app data until
//! someone adds them in the app's Subscribers settings. The app and the command
//! line write the same record to the same place.
use std::{fs, io::Write, path::{Path, PathBuf}};
use sha2::{Digest, Sha256};

/// Whether owner-only storage exists here. Without it nothing private is
/// written: a Ghost import is the public site's, and no readers ever wait.
pub const PRIVATE_STORAGE: bool = cfg!(unix);

/// The record's file name; the import's reader files are in a directory beside it.
pub const RECORD: &str = "pending.json";

#[cfg(unix)]
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(unix))]
pub fn create_private_dir(_: &Path) -> std::io::Result<()> {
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
    // allow:raw_write private import bundle, outside the site folder
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() })
        .map_err(|_| "Could not save the private import bundle.".to_string())
}
/// Native-only handoff for a list importer. Never log or
/// send this value to the site, renderer, or report. The path is validated on read.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberHandoff {
    pub version: u8,
    #[serde(default)]
    pub identity: Option<(u64, u64)>,
    #[serde(default)]
    pub site: Option<String>,
    pub id: String,
    /// Counted from the kept files on every read, never stored.
    #[serde(skip)]
    pub readers: usize,
    #[serde(skip)]
    pub needs_sign_in: bool,
    #[serde(skip)]
    pub withdrawals: usize,
    #[serde(default)]
    pub migrate: bool,
    pub directory: PathBuf,
    /// The folder's canonical path when the list was kept; the sweep deletes
    /// the list once that folder is gone.
    pub folder: PathBuf,
    /// Seconds since the Unix epoch.
    pub created: u64,
}

#[cfg(unix)]
pub fn folder_identity(folder: &Path) -> Result<(u64, u64), String> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(folder).map(|m| (m.dev(), m.ino())).map_err(|_| "Site unavailable.".into())
}

#[cfg(not(unix))]
pub fn folder_identity(_: &Path) -> Result<(u64, u64), String> { Err("Private storage is unavailable.".into()) }

/// Where the readers waiting for `folder` are kept, whichever program imported them.
pub fn member_directory(app_data: &Path, folder: &Path) -> Result<PathBuf, String> {
    let app_data = storage_outside_site(app_data, folder)?;
    let imports = app_data.join("imports");
    private_dir(&imports)?;
    Ok(imports.join(folder_key(folder)?))
}

pub fn folder_key(folder: &Path) -> Result<String, String> {
    let folder = fs::canonicalize(folder).map_err(|_| "The import folder is unavailable.")?;
    Ok(format!("{:x}", Sha256::digest(folder.to_string_lossy().as_bytes())))
}

/// Writes into `at` the record of readers kept for `folder` in `destination`,
/// and returns its id. `site` is the Ghost site a sign-in proved.
pub fn write_record(at: &Path, destination: &Path, folder: &Path, site: Option<String>, migrate: bool) -> Result<String, String> {
    let record = MemberHandoff {
        version: 2,
        identity: if PRIVATE_STORAGE { Some(folder_identity(folder)?) } else { None },
        migrate: site.is_some() && migrate,
        site,
        id: uuid::Uuid::new_v4().to_string(),
        readers: 0, needs_sign_in: false, withdrawals: 0,
        directory: destination.to_owned(),
        folder: fs::canonicalize(folder).map_err(|_| "The import folder is unavailable.")?,
        created: unix_seconds(std::time::SystemTime::now()),
    };
    let written = serde_json::to_vec(&record).map_err(|_| "Could not record the waiting readers.")?;
    private_write(&at.join(RECORD), &written)?;
    Ok(record.id)
}

/// A new private directory for one import's reader files, beside the waiting lists.
pub fn staging(app_data: &Path, folder: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(app_data).map_err(|_| "Private import storage is unavailable.")?;
    let list = member_directory(app_data, folder)?;
    let staged = list.with_file_name(uuid::Uuid::new_v4().to_string());
    private_dir(&staged)?;
    Ok(staged)
}

/// Makes the reader files in `staged` the list waiting for `folder`, in one
/// step, once their import has ended. Anything already in that place, a claim
/// without readers included, stays as it is; the files then stay in `staged`.
pub fn put_in_place(app_data: &Path, folder: &Path, staged: &Path) -> Result<(), String> {
    let destination = member_directory(app_data, folder)?;
    let waiting = "Readers are already waiting for this site. Add or discard that list first.";
    if fs::symlink_metadata(&destination).is_ok() { return Err(waiting.into()); }
    write_record(staged, &destination, folder, None, false)?;
    // The record in a list that arrived meanwhile keeps this rename from replacing it.
    fs::rename(staged, &destination).map_err(|_| {
        let _ = fs::remove_file(staged.join(RECORD));
        waiting.to_string()
    })
}

pub fn unix_seconds(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}
