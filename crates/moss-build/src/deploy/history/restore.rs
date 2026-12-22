//! Writing a version back: one page ([`restore_page`]) or the whole site
//! ([`restore_site`]), both through [`ObjectStore::link_to`] — the same
//! atomic temp-then-rename `link_to` already uses for the output tree, now
//! writing into the vault instead.
//!
//! [`Request::apply`] checks that every overwrite or removal can be undone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::record::{self, Entry};
use super::timeline::held;
use super::{store, VersionScope};
use crate::build::cache::ObjectStore;
use super::tree::SourceTree;
use crate::types::content::{MODE_FILE, MODE_SYMLINK};

/// Where a restored page's bytes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum RestoreMode {
    /// Overwrite the file at its current vault path.
    InPlace,
    /// Write beside the current file as `<stem> (<date>).<ext>`, leaving the
    /// present content untouched.
    AsCopy,
}

/// The outcome of a best-effort site restore: what came back, what could
/// not, and what got trashed to reach the restored state. Never a hard
/// failure — see [`restore_site`]'s doc.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RestoreReport {
    pub restored: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub trashed: Vec<String>,
}

/// Both hosts resolve their target and read the current tree before applying a restore.
pub(super) struct Request<'a> {
    pub vault: &'a Path,
    pub store: super::HistoryStore,
    pub id: String,
    pub current: SourceTree,
    pub target: String,
}

impl Request<'_> {
    pub fn apply(
        self,
        scope: VersionScope,
        mode: RestoreMode,
        trash: &dyn Fn(&Path, &str) -> Result<(), String>,
    ) -> Result<(RestoreReport, Option<String>), String> {
        let Self { store, vault, current, target, id } = self;
        let mut report = RestoreReport::default();
        if let (RestoreMode::AsCopy, VersionScope::Page(path)) = (mode, &scope) {
            match store.restore_page(vault, &id, path, mode) {
                Ok(()) => report.restored.push(path.clone()),
                Err(error) => report.failed.push((path.clone(), error)),
            }
            return Ok((report, None));
        }
        let record = if let VersionScope::Page(path) = &scope {
            let record = store.load_record(&id).ok_or_else(|| format!("no such version: {id}"))?;
            if !record.entries.contains_key(path) {
                report.failed.push((path.clone(), format!("{path} is not part of this version")));
                return Ok((report, None));
            }
            record
        } else {
            store.site_version(&id)?
        };
        let undo = store.save_before_restore(vault, &current, &target, &id)
            .map_err(|e| format!("Could not save a version before restoring: {e}"))?;
        let backup = match &undo {
            Some(id) => store.load_record(id),
            None => store.list_records().into_iter().rev().find(|(_, r)| r.target == target).map(|(_, r)| r),
        };
        let objects = store::object_store(store.store_dir());
        let changes = Changes::new(&record, &current, &scope);
        let verify = |path: &str| {
            let entry = backup.as_ref().and_then(|r| r.entries.get(path));
            verify_undo(&objects, &destination(vault, path)?, entry).map_err(|e| format!("Cannot safely restore {path}: {e}"))
        };
        for path in changes.writes.iter().map(|(path, _)| *path).chain(changes.removals.iter()) {
            verify(path)?;
        }
        Ok((changes.apply(&objects, vault, trash, &verify), undo))
    }
}

fn destination(vault: &Path, path: &str) -> Result<PathBuf, String> {
    let target = vault.join(path);
    if Path::new(path).components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
        return Err("Expected a path inside the site".into());
    }
    crate::vault::fs::recheck_canonical_allowing_missing(vault, &target)?;
    Ok(target)
}

/// A snapshot can name bytes it could not keep. Check the actual destination
/// against its undo entry, including when deduplication reused a prior record.
fn verify_undo(objects: &ObjectStore, path: &Path, entry: Option<&Entry>) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if crate::build::icloud::is_definitely_absent(path, &e) => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let entry = entry.ok_or("the current file has no backup")?;
    if objects.ready_blob(&entry.hash).is_none() {
        return Err("the backup is unavailable".into());
    }
    let matches = if meta.is_symlink() {
        let target = std::fs::read_link(path).map_err(|e| e.to_string())?;
        entry.mode == MODE_SYMLINK && target.to_str().is_some_and(|s| ObjectStore::oid_of(s.as_bytes()) == entry.hash)
    } else {
        meta.is_file() && entry.mode == MODE_FILE && !crate::build::icloud::is_still_in_the_cloud(path)
            && ObjectStore::hash_file(path)? == entry.hash
    };
    if matches { Ok(()) } else { Err("the current file differs from its backup".into()) }
}

/// Restore one page from one version, in place or as a sibling copy.
///
/// Refuses when the content was not kept (over the ceiling, or otherwise
/// never stored), naming the reason rather than leaving the caller to infer
/// it from a missing file. `root` is the resolved site directory
/// ([`super::HistoryStore`]'s own field).
pub(crate) fn restore_page(root: &Path, vault_root: &Path, id: &str, path: &str, mode: RestoreMode) -> Result<(), String> {
    let record = store::load_record(root, id).ok_or_else(|| format!("no such version: {id}"))?;
    let entry = record.entries.get(path).ok_or_else(|| format!("{path} is not part of this version"))?;
    let object_store = store::object_store(root);
    let mut target = destination(vault_root, path)?;
    if mode == RestoreMode::AsCopy {
        target = copy_sibling_path(vault_root, path, &record.published_at);
        crate::vault::fs::recheck_canonical_allowing_missing(vault_root, &target)?;
    }
    restore_entry(&object_store, entry, &target, mode).map_err(|e| format!("{path}: {e}"))
}

/// Restore what `scope` holds (the whole site, or one folder) to one version:
/// every entry whose hash differs from `current` is written back (this covers
/// both an edit since then and a deletion since then — a deleted-since path
/// simply is not in `current`'s hashes); every page source and theme file `current` has
/// that this version does not goes to the OS Trash ([`files_to_trash`]).
/// Other files absent from the version, and everything outside `scope`, stay
/// on disk.
///
/// Best-effort like the rest of publish history: one page's restore or trash
/// failing does not stop the rest, and the report says exactly what
/// happened rather than a single pass/fail bit. `trash` takes `(vault_root,
/// vault-relative path)`; production wires it to
/// [`crate::vault::fs::delete_entry_inner`] ([`real_trash`]), and every test
/// in this module passes a fake that records the call instead of moving a
/// temp file into the developer's real OS Trash — the same
/// dependency-injection shape [`super::record::record_one`] already uses for
/// `is_evicted`, for the same reason: the real thing is not something a test
/// may trigger.
pub(crate) fn restore_site(
    root: &Path,
    vault_root: &Path,
    id: &str,
    current: &SourceTree,
    scope: &VersionScope,
    trash: &dyn Fn(&Path, &str) -> Result<(), String>,
) -> RestoreReport {
    let mut report = RestoreReport::default();
    let record = match site_version(root, id) {
        Ok(record) => record,
        Err(e) => {
            report.failed.push(("*".to_string(), e));
            return report;
        }
    };
    Changes::new(&record, current, scope).apply(&store::object_store(root), vault_root, trash, &|path| {
        destination(vault_root, path).map(drop)
    })
}

/// The same write set drives both the all-or-nothing backup check and the restore.
struct Changes<'a> {
    writes: Vec<(&'a String, &'a Entry)>,
    removals: Vec<String>,
}

impl<'a> Changes<'a> {
    fn new(record: &'a super::PublishRecord, current: &SourceTree, scope: &VersionScope) -> Self {
        if let VersionScope::Page(path) = scope {
            return Self { writes: record.entries.get_key_value(path).into_iter().collect(), removals: vec![] };
        }
        let hashes = held(current.hashes(), scope);
        let writes = record.entries.iter().filter(|(path, e)| scope.holds(path) && hashes.get(*path) != Some(&e.hash)).collect();
        let removals = files_to_trash(&held(record::flat_hashes(record), scope), &hashes, record.holds_theme());
        Self { writes, removals }
    }

    // Earlier changes or another writer can invalidate a later destination.
    fn apply(
        self,
        objects: &ObjectStore,
        vault: &Path,
        trash: &dyn Fn(&Path, &str) -> Result<(), String>,
        verify: &dyn Fn(&str) -> Result<(), String>,
    ) -> RestoreReport {
        let mut report = RestoreReport::default();
        for (path, entry) in self.writes {
            match verify(path).and_then(|()| restore_entry(objects, entry, &vault.join(path), RestoreMode::InPlace)) {
                Ok(()) => report.restored.push(path.clone()),
                Err(e) => report.failed.push((path.clone(), e)),
            }
        }
        for path in self.removals {
            match verify(&path).and_then(|()| trash(vault, &path)) {
                Ok(()) => report.trashed.push(path),
                Err(e) => report.failed.push((path, e)),
            }
        }
        report.failed.sort_by(|a, b| a.0.cmp(&b.0));
        report
    }
}

/// The page and theme sources `current` has that the version does not,
/// sorted: what a restore moves to the Trash, and what its confirmation
/// counts first. Images and other files are left alone, and so are theme
/// files unless the version `holds_theme`.
pub(crate) fn files_to_trash(version: &HashMap<String, String>, current: &HashMap<String, String>, holds_theme: bool) -> Vec<String> {
    let trashable = |path: &str| {
        (holds_theme && path.starts_with(".moss/theme/")) || crate::build::scan::classify::is_page_path(Path::new(path))
    };
    let mut paths: Vec<String> = current
        .keys()
        .filter(|path| !version.contains_key(*path) && trashable(path))
        .cloned()
        .collect();
    paths.sort();
    paths
}

/// The record `id` names, when the whole site can be restored to it. A kept
/// outside edit holds one page, so restoring the site to it would trash every
/// other page; callers check this before saving the present as a version, so
/// a refused restore leaves no backup behind.
pub(crate) fn site_version(root: &Path, id: &str) -> Result<super::PublishRecord, String> {
    let record = store::load_record(root, id).ok_or_else(|| format!("no such version: {id}"))?;
    match record.trigger {
        super::Trigger::Displaced => Err(format!("{id} is one page's kept outside edit; restore that page instead")),
        _ => Ok(record),
    }
}

/// Move a vault-relative path to the OS Trash through the existing delete
/// core, the same one the desktop `delete_entry` command and the HTTP
/// mutation arm use — restoring an older version never gets a second,
/// bespoke way to remove a file. The default a real `restore_site` caller
/// passes (`cli::run_restore_site`, since slice 2); a test passes its own
/// fake instead, since this one is not something a test may trigger (it
/// moves a real file to the real OS Trash).
pub(crate) fn real_trash(vault_root: &Path, path: &str) -> Result<(), String> {
    let full = vault_root.join(path);
    crate::vault::fs::delete_entry_inner(vault_root, &full.to_string_lossy())
}

fn restore_entry(store: &ObjectStore, entry: &Entry, target: &Path, mode: RestoreMode) -> Result<(), String> {
    if entry.mode == MODE_SYMLINK {
        let blob = store.ready_blob(&entry.hash).ok_or_else(|| store::unreadable_reason(store, entry))?;
        // allow:raw_read .moss/history/ — cloud-synced now, but content-addressed and write-once: a missing/evicted blob already reads as "not kept," never silently as fresh
        let target_str =
            std::fs::read_to_string(&blob).map_err(|e| format!("could not read the kept symlink target: {e}"))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("could not create {}: {e}", parent.display()))?;
        }
        // `link_to` handles its own atomic replace for a regular file; a
        // symlink has no such helper, so remove-then-create is the whole
        // operation. Best-effort remove: "already gone" is not a failure.
        if mode == RestoreMode::InPlace { let _ = std::fs::remove_file(target); }
        symlink_to(&target_str, target)
    } else {
        let blob = store.ready_blob(&entry.hash).ok_or_else(|| store::unreadable_reason(store, entry))?;
        if mode == RestoreMode::InPlace { return store.link_to(&entry.hash, target); }
        let parent = target.parent().ok_or("Missing destination folder")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        // allow:raw_read ready_blob verified the local history object
        let mut source = std::fs::File::open(blob).map_err(|e| e.to_string())?;
        std::io::copy(&mut source, &mut tmp).map_err(|e| e.to_string())?;
        tmp.persist_noclobber(target).map(drop).map_err(|e| e.error.to_string())
    }
}

#[cfg(unix)]
fn symlink_to(target_str: &str, dest: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(target_str, dest).map_err(|e| format!("could not recreate the symlink: {e}"))
}

#[cfg(windows)]
fn symlink_to(target_str: &str, dest: &Path) -> Result<(), String> {
    std::os::windows::fs::symlink_file(target_str, dest).map_err(|e| format!("could not recreate the symlink: {e}"))
}

/// `<stem> (<date>).<ext>` beside the original — "Save a copy" leaves the
/// present file alone and writes the version next to it.
fn copy_sibling_path(vault_root: &Path, path: &str, published_at: &str) -> PathBuf {
    let original = vault_root.join(path);
    let stem = original.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let date = record::format_date(published_at);
    let filename = match original.extension() {
        Some(ext) => format!("{stem} ({date}).{}", ext.to_string_lossy()),
        None => format!("{stem} ({date})"),
    };
    original.with_file_name(filename)
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
