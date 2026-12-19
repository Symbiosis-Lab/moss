//! Rust-side owner of the recent-folders list (`recent.json` in appDataDir),
//! and its single writer. The open tail in `system::utils::open` records every
//! successful open through [`record_recent_folder_path`]; the frontend never
//! records one itself.
//!
//! The on-disk schema is the JS design's, plus an optional `bookmark`:
//! `{"folders": [{"path", "name", "lastOpened", "bookmark"?}]}` — most-recent
//! first, deduped by path, uncapped. An older moss ignores the extra key, so a
//! downgrade keeps the list. The list is every site moss has opened on this
//! machine, which the launcher shows.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// How many sites File → Open Recent shows; the launcher shows them all.
pub const MENU_RECENT_LIMIT: usize = 10;

/// One entry in `recent.json`. The camelCase keys (`path`, `name`,
/// `lastOpened`) are the on-disk format older versions still read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentFolderEntry {
    /// Full path to the folder.
    pub path: String,
    /// Display name (last path segment).
    #[serde(default)]
    pub name: String,
    /// ISO-8601 timestamp of last open (JS `Date.toISOString()` format).
    #[serde(default)]
    pub last_opened: String,
    /// Base64 macOS bookmark data, which finds the folder after a rename or
    /// move. Absent on other platforms and for entries not yet bookmarked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
}

#[derive(Serialize)]
struct RecentFoldersFile {
    folders: Vec<RecentFolderEntry>,
}

/// The file as read: each entry parsed on its own, so one bad entry costs
/// only itself, never the whole list.
#[derive(Deserialize)]
struct RawRecentFoldersFile {
    folders: Vec<serde_json::Value>,
}

/// Display name for a folder path, from the one owner of root names.
///
/// Only the `/` root, which has no last segment, falls back to the full path.
fn extract_folder_name(folder_path: &str) -> String {
    let root = crate::vault::paths::VaultRoot::resolve(folder_path);
    root.name_opt().map_or_else(|| folder_path.to_string(), str::to_string)
}

// The JS `Date.toISOString()` timestamp the recents file has always used;
// owned by moss-build since the registry cache crossed and stamps the same
// form (format pinned there by `now_iso_matches_js_to_iso_string_format`).
pub(crate) use moss_build::system::now_iso;

/// Pure merge of a newly-opened folder into the existing recents list:
/// dedupe by path (an existing entry moves to the top with a fresh timestamp
/// and keeps its bookmark), most-recent first.
pub fn merge_recent(
    existing: Vec<RecentFolderEntry>,
    new_path: &str,
    now_iso: &str,
) -> Vec<RecentFolderEntry> {
    let mut bookmark = None;
    let mut folders: Vec<RecentFolderEntry> = existing
        .into_iter()
        .filter(|f| {
            if f.path == new_path {
                bookmark = f.bookmark.clone();
                return false;
            }
            true
        })
        .collect();
    folders.insert(
        0,
        RecentFolderEntry {
            path: new_path.to_string(),
            name: extract_folder_name(new_path),
            last_opened: now_iso.to_string(),
            bookmark,
        },
    );
    folders
}

/// True for folders agents, tests and builds make and throw away: under the
/// system temp directory, inside a `.worktrees/` checkout, or inside a cargo
/// `target/` directory. Such folders are never recorded as sites.
pub fn is_scratch_path(path: &Path) -> bool {
    let temp = std::env::temp_dir();
    let temp_roots = [
        temp.canonicalize().unwrap_or_else(|_| temp.clone()),
        temp,
        "/tmp".into(),
        "/private/tmp".into(),
        "/var/folders".into(),
        "/private/var/folders".into(),
    ];
    if temp_roots.iter().any(|root| path.starts_with(root)) {
        return true;
    }
    // Names scratch folders; never decides which folder is a site.
    path.ancestors().any(|dir| match dir.file_name().and_then(|n| n.to_str()) { // allow:root-name
        Some(".worktrees") => true,
        Some("target") => dir.parent().is_some_and(|p| p.join("Cargo.toml").is_file()),
        _ => false,
    })
}

/// Read the full recents list from `recent.json`, most-recent first.
///
/// Like the JS read path, entries are re-sorted by `lastOpened` (descending)
/// as a defensive measure — the writer already maintains that order, so this
/// is a no-op for files we wrote ourselves. The sort is lexicographic, which
/// is chronologically correct for the fixed-width ISO-8601 UTC strings
/// [`now_iso`] produces.
///
/// A missing or unreadable file reads as an empty list rather than blocking
/// startup; an entry that does not parse is skipped and the rest are kept.
pub fn load_recent_entries(app_data_dir: &Path) -> Vec<RecentFolderEntry> {
    let file_path = app_data_dir.join("recent.json");
    let raw = match std::fs::read_to_string(&file_path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    match serde_json::from_str::<RawRecentFoldersFile>(&raw) {
        Ok(parsed) => {
            let mut folders: Vec<RecentFolderEntry> = parsed
                .folders
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect();
            folders.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
            folders
        }
        Err(e) => {
            log::warn!("Failed to parse recent.json ({e}); treating as empty");
            Vec::new()
        }
    }
}

/// Read the list of recent folder paths from `recent.json`, most-recent
/// first. Thin projection of [`load_recent_entries`] for the consumers that
/// only need paths (startup dispatch, bringup, File → Open Recent menu).
pub fn load_recent_folder_paths(app_data_dir: &Path) -> Vec<String> {
    load_recent_entries(app_data_dir)
        .into_iter()
        .map(|f| f.path)
        .collect()
}

/// Write the recents list to `recent.json`. Creates `app_data_dir` if missing.
pub fn save_recent_entries(
    app_data_dir: &Path,
    folders: Vec<RecentFolderEntry>,
) -> Result<(), String> {
    crate::infra::atomic_write::write_json_atomic(
        &app_data_dir.join("recent.json"),
        &RecentFoldersFile { folders },
    )
}

/// One writer at a time: every change to the list reads, changes and writes
/// it under this lock, so a slow listing cannot write over a concurrent open
/// or removal.
static SITES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Read the list, let `change` edit it, and write it back if it changed.
/// Returns what `change` returned and whether anything was written.
pub fn update_sites<T>(
    app_data_dir: &Path,
    change: impl FnOnce(&mut Vec<RecentFolderEntry>) -> T,
) -> Result<(T, bool), String> {
    let _held = SITES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_recent_entries(app_data_dir);
    let before = entries.clone();
    let out = change(&mut entries);
    let changed = entries != before;
    if changed {
        save_recent_entries(app_data_dir, entries)?;
    }
    Ok((out, changed))
}

/// Empty the recents list (File → Open Recent → Clear Menu).
pub fn clear_recents(app_data_dir: &Path) -> Result<(), String> {
    update_sites(app_data_dir, |entries| entries.clear()).map(|_| ())
}

/// Record a folder open into `recent.json` (read → merge → atomic write) and
/// refill File → Open Recent.
pub fn record_recent_folder_path(
    app: &tauri::AppHandle,
    folder_path: &str,
) -> Result<(), String> {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data directory: {e}"))?;
    record_in_dir(&dir, folder_path, &now_iso())?;
    site_list_changed(app);
    Ok(())
}

/// Keep File → Open Recent in step with the list the launcher shows.
pub fn site_list_changed(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    crate::startup::app_menu::refresh_open_recent(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Testable core of [`record_recent_folder_path`]: scratch folders are skipped.
pub fn record_in_dir(app_data_dir: &Path, folder_path: &str, now_iso: &str) -> Result<(), String> {
    if is_scratch_path(Path::new(folder_path)) {
        return Ok(());
    }
    update_sites(app_data_dir, |entries| {
        *entries = merge_recent(std::mem::take(entries), folder_path, now_iso);
    })
    .map(|_| ())
}

/// Drop a folder from `recent.json` (read → filter → atomic write). Used by
/// the nested-site guard when a losing root is un-vaulted: a removed root
/// must not linger as a recents entry that would recreate it on click.
pub fn remove_recent_folder_path(
    app: &tauri::AppHandle,
    folder_path: &str,
) -> Result<(), String> {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data directory: {e}"))?;
    remove_recent_in_dir(&dir, folder_path)?;
    site_list_changed(app);
    Ok(())
}

/// Testable core of [`remove_recent_folder_path`].
///
/// Entries are recorded root-resolved (the open tail resolves via
/// `VaultRoot::resolve` before recording), but the guard hands this the
/// caller's raw spelling — so both spellings are matched, or a trailing
/// slash would leave the removed root sitting in the launcher.
pub fn remove_recent_in_dir(app_data_dir: &Path, folder_path: &str) -> Result<(), String> {
    remove_site_in_dir(app_data_dir, folder_path).map(|_| ())
}

/// What the launcher knows about one listed site right now.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum SiteStatus {
    Ready,
    Missing,
    /// On an external drive that is not connected.
    Unmounted { volume: String },
}

/// One row of the launcher's site list.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SiteRow {
    pub path: String,
    pub name: String,
    /// Where the site lives, as the author would say it ("iCloud Drive › Notes").
    pub location: String,
    pub last_opened: String,
    pub status: SiteStatus,
}

/// The cloud folder `dir` is the root of, by the name its app gives it.
fn cloud_root_name(dir: &Path, home: &Path) -> Option<String> {
    if dir == home.join("Library/Mobile Documents/com~apple~CloudDocs") {
        return Some("iCloud Drive".into());
    }
    if dir.parent()? != home.join("Library/CloudStorage") {
        return None;
    }
    let provider = dir.file_name()?.to_str()?.split('-').next()?;
    Some(match provider {
        "GoogleDrive" => "Google Drive".into(),
        other => other.to_string(),
    })
}

/// The site's parent and grandparent folder names, joined by " › ", with a
/// cloud folder named by its app and the home folder named "Home". The full
/// path stays available in the row's tooltip.
pub fn location_label(path: &Path, home: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    // Reads display names upward; never decides which folder is a site.
    for dir in path.ancestors().skip(1) { // allow:root-name
        if let Some(cloud) = cloud_root_name(dir, home) {
            parts.push(cloud);
            break;
        }
        if dir == home {
            if parts.is_empty() {
                parts.push("Home".into());
            }
            break;
        }
        match dir.file_name().and_then(|n| n.to_str()) {
            Some(name) if dir != Path::new("/Volumes") => parts.push(name.to_string()),
            _ => break,
        }
        if parts.len() == 2 {
            break;
        }
    }
    parts.reverse();
    parts.join(" › ")
}

/// A folder in the Trash is gone as far as the author is concerned: a bookmark
/// follows a folder moved there, and a site must not be built from it.
fn in_trash(path: &Path) -> bool {
    path.components().any(|c| matches!(c.as_os_str().to_str(), Some(".Trash" | ".Trashes")))
}

fn status_of(path: &Path) -> SiteStatus {
    if in_trash(path) {
        return SiteStatus::Missing;
    }
    if path.is_dir() {
        return SiteStatus::Ready;
    }
    if let Ok(rest) = path.strip_prefix("/Volumes") {
        if let Some(volume) = rest.components().next() {
            let volume = volume.as_os_str().to_string_lossy().into_owned();
            if !Path::new("/Volumes").join(&volume).exists() {
                return SiteStatus::Unmounted { volume };
            }
        }
    }
    SiteStatus::Missing
}

fn encode_bookmark(data: Vec<u8>) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// Bring one entry up to date: follow its bookmark to a moved folder, and make
/// a bookmark where there is none or the old one went stale. Returns whether
/// the entry changed.
fn refresh_entry(entry: &mut RecentFolderEntry) -> bool {
    use base64::Engine;
    let before = entry.clone();
    let resolved = entry
        .bookmark
        .as_deref()
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .and_then(|data| crate::platform::resolve_bookmark(&data));
    if let Some(found) = &resolved {
        if found.path != Path::new(&entry.path) && found.path.is_dir() && !in_trash(&found.path) {
            let found_path = found.path.to_string_lossy().into_owned();
            entry.name = extract_folder_name(&found_path);
            entry.path = found_path;
        }
    }
    let needs_bookmark = entry.bookmark.is_none() || resolved.as_ref().is_some_and(|r| r.stale);
    if needs_bookmark && Path::new(&entry.path).is_dir() {
        if let Some(data) = crate::platform::make_bookmark(Path::new(&entry.path)) {
            entry.bookmark = Some(encode_bookmark(data));
        }
    }
    *entry != before
}

/// The launcher's list: every recorded site, newest first, each followed to
/// where it lives now. Scratch entries are dropped. Returns the rows and
/// whether the stored list changed.
pub fn list_sites_in_dir(
    app_data_dir: &Path,
    home: &Path,
    is_scratch: impl Fn(&Path) -> bool,
) -> (Vec<SiteRow>, bool) {
    let listed = update_sites(app_data_dir, |entries| {
        entries.retain(|e| !is_scratch(Path::new(&e.path)));
        for entry in entries.iter_mut() {
            refresh_entry(entry);
        }
        // A folder that moved onto another entry's path is one site.
        let mut seen = std::collections::HashSet::new();
        entries.retain(|e| seen.insert(e.path.clone()));
        entries.clone()
    });
    let (entries, changed) = listed.unwrap_or_else(|e| {
        log::warn!("Failed to save the refreshed site list: {e}");
        (load_recent_entries(app_data_dir), false)
    });
    let rows = entries
        .into_iter()
        .map(|e| SiteRow {
            location: location_label(Path::new(&e.path), home),
            status: status_of(Path::new(&e.path)),
            path: e.path,
            name: e.name,
            last_opened: e.last_opened,
        })
        .collect();
    (rows, changed)
}

/// Take one site off the list (never touching the folder). The path is
/// matched as given and root-resolved: entries are recorded resolved, while
/// the nested-site guard hands over the caller's raw spelling.
pub fn remove_site_in_dir(app_data_dir: &Path, path: &str) -> Result<Option<RecentFolderEntry>, String> {
    let resolved = crate::vault::paths::VaultRoot::resolve(path);
    update_sites(app_data_dir, |entries| {
        let index = entries.iter().position(|e| e.path == path || e.path == resolved.as_str())?;
        Some(entries.remove(index))
    })
    .map(|(removed, _)| removed)
}

/// Key of the "Removed from the list" toast's Undo button
/// (`feedback_router::toast_action`).
pub const RESTORE_SITE_ACTION: &str = "sites:restore";

/// The site the last removal took off the list, for its toast's Undo.
static LAST_REMOVED: std::sync::Mutex<Option<RecentFolderEntry>> = std::sync::Mutex::new(None);

pub fn remember_removed(removed: RecentFolderEntry) {
    *LAST_REMOVED.lock().unwrap() = Some(removed);
}

/// Put back the last removed site, once. Returns whether there was one.
pub fn restore_last_removed_in_dir(app_data_dir: &Path) -> Result<bool, String> {
    let Some(removed) = LAST_REMOVED.lock().unwrap().take() else {
        return Ok(false);
    };
    restore_site_in_dir(app_data_dir, removed)?;
    Ok(true)
}

/// The toast's Undo: restore, then tell the launcher to show the list again.
pub fn restore_last_removed(app: &tauri::AppHandle) {
    use tauri::Manager;
    let restored = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())
        .and_then(|dir| restore_last_removed_in_dir(&dir));
    match restored {
        Ok(true) => {
            site_list_changed(app);
            crate::events::emit_signal_to(
                app,
                crate::startup::launcher::LAUNCHER_LABEL,
                SITES_CHANGED_SIGNAL,
            );
        }
        Ok(false) => {}
        Err(e) => log::warn!("Undo of a site removal failed: {e}"),
    }
}

/// Tells the launcher its list changed behind its back (an Undo).
pub const SITES_CHANGED_SIGNAL: &str = "launcher-sites-changed";

/// Undo [`remove_site_in_dir`]: put the entry back. If the site was opened
/// again in between, the newer entry stands.
pub fn restore_site_in_dir(app_data_dir: &Path, removed: RecentFolderEntry) -> Result<(), String> {
    update_sites(app_data_dir, |entries| {
        if entries.iter().any(|e| e.path == removed.path) {
            return;
        }
        entries.push(removed);
        entries.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
    })
    .map(|_| ())
}

/// Point a missing entry at where its site went: the entry keeps its place,
/// and any other entry already at `new_path` folds into it.
pub fn relocate_site(
    entries: Vec<RecentFolderEntry>,
    old_path: &str,
    new_path: &str,
    bookmark: Option<String>,
) -> Vec<RecentFolderEntry> {
    entries
        .into_iter()
        .filter(|e| e.path != new_path || e.path == old_path)
        .map(|mut e| {
            if e.path == old_path {
                e.path = new_path.to_string();
                e.name = extract_folder_name(new_path);
                e.bookmark = bookmark.clone();
            }
            e
        })
        .collect()
}

/// [`relocate_site`] on the stored list, with a fresh bookmark for the new place.
pub fn relocate_in_dir(app_data_dir: &Path, old_path: &str, new_path: &str) -> Result<(), String> {
    let bookmark = crate::platform::make_bookmark(Path::new(new_path)).map(encode_bookmark);
    update_sites(app_data_dir, |entries| {
        *entries = relocate_site(std::mem::take(entries), old_path, new_path, bookmark);
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// Root all tempdirs at `<crate>/target/test-tmp/recent-folders/` so
    /// artifacts stay inside the repo tree.
    /// `target/` is gitignored, so the directory is never committed.
    fn repo_local_temp() -> TempDir {
        let base = std::env::current_dir()
            .expect("current_dir")
            .join("target/test-tmp/recent-folders");
        fs::create_dir_all(&base).expect("create test-tmp base");
        TempDir::new_in(&base).expect("tempdir in repo-local base")
    }

    #[test]
    fn missing_file_returns_empty() {
        let dir = repo_local_temp();
        let paths = load_recent_folder_paths(dir.path());
        assert!(paths.is_empty());
    }

    #[test]
    fn valid_file_returns_paths_in_order() {
        let dir = repo_local_temp();
        let json = r#"{
            "folders": [
                { "path": "/users/alice/blog", "name": "blog", "lastOpened": "2026-05-28T00:00:00Z" },
                { "path": "/users/alice/notes", "name": "notes", "lastOpened": "2026-05-27T00:00:00Z" }
            ]
        }"#;
        fs::write(dir.path().join("recent.json"), json).expect("write");
        let paths = load_recent_folder_paths(dir.path());
        assert_eq!(paths, vec!["/users/alice/blog".to_string(), "/users/alice/notes".to_string()]);
    }

    #[test]
    fn malformed_json_returns_empty() {
        let dir = repo_local_temp();
        fs::write(dir.path().join("recent.json"), "not json").expect("write");
        let paths = load_recent_folder_paths(dir.path());
        assert!(paths.is_empty());
    }

    #[test]
    fn empty_folders_array_returns_empty() {
        let dir = repo_local_temp();
        fs::write(dir.path().join("recent.json"), r#"{"folders":[]}"#).expect("write");
        let paths = load_recent_folder_paths(dir.path());
        assert!(paths.is_empty());
    }

    // ---- merge_recent (pure) ----

    fn entry(path: &str, last_opened: &str) -> RecentFolderEntry {
        RecentFolderEntry {
            path: path.to_string(),
            name: extract_folder_name(path),
            last_opened: last_opened.to_string(),
            bookmark: None,
        }
    }

    #[test]
    fn merge_into_empty_adds_entry_with_name_and_timestamp() {
        let merged = merge_recent(Vec::new(), "/users/alice/blog", "2026-06-11T00:00:00.000Z");
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].path, "/users/alice/blog");
        assert_eq!(merged[0].name, "blog");
        assert_eq!(merged[0].last_opened, "2026-06-11T00:00:00.000Z");
    }

    #[test]
    fn merge_moves_existing_path_to_top_without_duplicate() {
        let existing = vec![
            entry("/users/alice/notes", "2026-06-10T00:00:00.000Z"),
            entry("/users/alice/blog", "2026-06-09T00:00:00.000Z"),
        ];
        let merged = merge_recent(existing, "/users/alice/blog", "2026-06-11T00:00:00.000Z");
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].path, "/users/alice/blog");
        assert_eq!(merged[0].last_opened, "2026-06-11T00:00:00.000Z");
        assert_eq!(merged[1].path, "/users/alice/notes");
    }

    #[test]
    fn extract_folder_name_uses_the_owner_and_survives_a_trailing_slash() {
        // Was `split(['/', '\\']).next_back()` — an independent basename algorithm.
        // For a trailing slash the last element is "" and the stored `name` became the
        // ENTIRE absolute path; that value is in users' recent.json today, and the
        // previous version of this test pinned it as CORRECT.
        assert_eq!(extract_folder_name("/users/alice/my-blog"), "my-blog");
        assert_eq!(extract_folder_name("/users/alice/my-blog/"), "my-blog");
        // `Path` is separator-aware on Windows and not on Unix, so the backslash case
        // is asserted only there. Not a lost case: this value only ever arrives from a
        // resolved root, which is `\`-separated on Windows and `/`-separated elsewhere.
        #[cfg(windows)]
        assert_eq!(extract_folder_name("C:\\Users\\alice\\my-blog"), "my-blog");
    }

    #[test]
    fn a_trailing_slash_cannot_create_a_second_recents_entry() {
        // `merge_recent` dedups by exact string. Before the entry points normalized,
        // `/x/blog/` and `/x/blog` were two different strings for one folder and the
        // launcher listed it twice. The dedup itself needs no change — normalization
        // upstream is what makes the collision unreachable.
        use crate::vault::paths::VaultRoot;
        let plain = VaultRoot::resolve("/users/alice/my-blog");
        let slashed = VaultRoot::resolve("/users/alice/my-blog/");
        assert_eq!(plain.as_str(), slashed.as_str());

        let first = merge_recent(vec![], plain.as_str(), "2026-07-24T00:00:00.000Z");
        let second = merge_recent(first, slashed.as_str(), "2026-07-24T00:00:01.000Z");
        assert_eq!(second.len(), 1, "one folder must produce one recents entry");
        assert_eq!(second[0].name, "my-blog");
    }

    // ---- schema / timestamp contract ----

    #[test]
    fn entry_serializes_with_js_compatible_camel_case_keys() {
        let json = serde_json::to_value(entry("/a/b", "2026-06-11T00:00:00.000Z")).expect("serialize");
        assert_eq!(json["path"], "/a/b");
        assert_eq!(json["name"], "b");
        assert_eq!(json["lastOpened"], "2026-06-11T00:00:00.000Z");
        assert!(json.get("last_opened").is_none());
    }

    // ---- save / load / clear (IO) ----

    #[test]
    fn save_then_load_roundtrips_entries_in_order() {
        let dir = repo_local_temp();
        let entries = vec![
            entry("/users/alice/blog", "2026-06-11T00:00:00.000Z"),
            entry("/users/alice/notes", "2026-06-10T00:00:00.000Z"),
        ];
        save_recent_entries(dir.path(), entries.clone()).expect("save");
        assert_eq!(load_recent_entries(dir.path()), entries);
        // The paths reader sees the same file.
        assert_eq!(
            load_recent_folder_paths(dir.path()),
            vec!["/users/alice/blog".to_string(), "/users/alice/notes".to_string()]
        );
    }

    #[test]
    fn save_creates_missing_parent_dir() {
        let dir = repo_local_temp();
        let nested = dir.path().join("does/not/exist/yet");
        save_recent_entries(&nested, vec![entry("/a/b", "2026-06-11T00:00:00.000Z")]).expect("save");
        assert_eq!(load_recent_folder_paths(&nested), vec!["/a/b".to_string()]);
    }

    #[test]
    fn load_sorts_by_last_opened_most_recent_first() {
        // Mirrors the JS read path, which re-sorted on load as a defensive measure.
        let dir = repo_local_temp();
        let json = r#"{
            "folders": [
                { "path": "/old", "name": "old", "lastOpened": "2026-06-01T00:00:00.000Z" },
                { "path": "/new", "name": "new", "lastOpened": "2026-06-10T00:00:00.000Z" }
            ]
        }"#;
        fs::write(dir.path().join("recent.json"), json).expect("write");
        let entries = load_recent_entries(dir.path());
        assert_eq!(entries[0].path, "/new");
        assert_eq!(entries[1].path, "/old");
    }

    #[test]
    fn clear_recents_leaves_valid_empty_file() {
        let dir = repo_local_temp();
        save_recent_entries(dir.path(), vec![entry("/a/b", "2026-06-11T00:00:00.000Z")]).expect("save");
        clear_recents(dir.path()).expect("clear");
        assert!(dir.path().join("recent.json").exists());
        assert!(load_recent_entries(dir.path()).is_empty());
    }

    // ---- scratch folders and the uncapped list ----

    #[test]
    fn scratch_paths_are_never_recorded() {
        let tmp = std::env::temp_dir().join("moss-scratch-site");
        assert!(is_scratch_path(&tmp));
        assert!(is_scratch_path(std::path::Path::new("/private/tmp/claude-1/site")));
        assert!(is_scratch_path(std::path::Path::new("/private/var/folders/ab/T/site")));
        assert!(is_scratch_path(std::path::Path::new("/Users/alice/repo/.worktrees/feature/site")));
        // A cargo build directory: `target` beside a Cargo.toml.
        let in_target = repo_local_temp();
        assert!(is_scratch_path(in_target.path()));
        assert!(!is_scratch_path(std::path::Path::new("/Users/alice/Sites/blog")));
        assert!(!is_scratch_path(std::path::Path::new("/Users/alice/target/blog")));

        let dir = repo_local_temp();
        record_in_dir(dir.path(), "/private/tmp/claude-1/site", "2026-10-28T00:00:00.000Z").expect("record");
        assert!(load_recent_entries(dir.path()).is_empty());
        record_in_dir(dir.path(), "/Users/alice/Sites/blog", "2026-10-28T00:00:00.000Z").expect("record");
        assert_eq!(load_recent_folder_paths(dir.path()), vec!["/Users/alice/Sites/blog".to_string()]);
    }

    #[test]
    fn merge_keeps_more_than_ten() {
        let existing: Vec<RecentFolderEntry> = (0..30)
            .map(|i| entry(&format!("/users/alice/site-{i}"), "2026-06-01T00:00:00.000Z"))
            .collect();
        let merged = merge_recent(existing, "/users/alice/new", "2026-06-11T00:00:00.000Z");
        assert_eq!(merged.len(), 31);
        assert_eq!(merged[0].path, "/users/alice/new");
    }

    #[test]
    fn merge_keeps_the_bookmark_of_an_existing_entry() {
        let mut old = entry("/users/alice/blog", "2026-06-01T00:00:00.000Z");
        old.bookmark = Some("Ym9vaw==".into());
        let merged = merge_recent(vec![old], "/users/alice/blog", "2026-06-11T00:00:00.000Z");
        assert_eq!(merged[0].bookmark.as_deref(), Some("Ym9vaw=="));
    }

    #[test]
    fn a_file_without_bookmarks_loads_and_none_is_not_written() {
        let dir = repo_local_temp();
        fs::write(
            dir.path().join("recent.json"),
            r#"{"folders":[{"path":"/a/b","name":"b","lastOpened":"2026-06-11T00:00:00.000Z"}]}"#,
        )
        .expect("write");
        let entries = load_recent_entries(dir.path());
        assert_eq!(entries[0].bookmark, None);
        let json = serde_json::to_value(&entries[0]).expect("serialize");
        assert!(json.get("bookmark").is_none());
    }

    // ---- the launcher's site list ----

    fn home() -> std::path::PathBuf {
        std::path::PathBuf::from("/Users/alice")
    }

    #[test]
    fn location_names_the_place_the_author_recognises() {
        let h = home();
        let label = |p: &str| location_label(std::path::Path::new(p), &h);
        assert_eq!(
            label("/Users/alice/Library/Mobile Documents/com~apple~CloudDocs/Mira Vale Website/Mira Vale Studio"),
            "iCloud Drive › Mira Vale Website"
        );
        assert_eq!(label("/Users/alice/Library/Mobile Documents/com~apple~CloudDocs/pine-garden"), "iCloud Drive");
        assert_eq!(
            label("/Users/alice/Library/CloudStorage/Nextcloud-cloud.example.org-Alice/Notes"),
            "Nextcloud"
        );
        assert_eq!(
            label("/Users/alice/Library/CloudStorage/GoogleDrive-alice@example.com/My Drive/blog"),
            "Google Drive › My Drive"
        );
        assert_eq!(
            label("/Users/alice/Sites/Gardens/garden-records"),
            "Sites › Gardens"
        );
        assert_eq!(label("/Users/alice/Sites/blog"), "Sites");
        assert_eq!(label("/Users/alice/blog"), "Home");
        assert_eq!(label("/Volumes/Archive/sites/old"), "Archive › sites");
        assert_eq!(label("/Volumes/Archive/old"), "Archive");
        assert_eq!(label("/Users/alice/文档/我的网站"), "文档");
    }

    fn real_site(dir: &std::path::Path, name: &str) -> String {
        let site = dir.join(name);
        fs::create_dir_all(&site).expect("site");
        site.to_string_lossy().into_owned()
    }

    #[test]
    fn list_marks_a_deleted_folder_missing() {
        let dir = repo_local_temp();
        let kept = real_site(dir.path(), "kept");
        let gone = real_site(dir.path(), "gone");
        save_recent_entries(dir.path(), vec![entry(&kept, "2026-06-02T00:00:00.000Z"), entry(&gone, "2026-06-01T00:00:00.000Z")]).expect("save");
        fs::remove_dir(&gone).expect("remove");

        let (rows, _) = list_sites_in_dir(dir.path(), &home(), |_| false);
        assert_eq!(rows.len(), 2, "a missing site stays listed");
        assert_eq!(rows[0].status, SiteStatus::Ready);
        assert_eq!(rows[1].status, SiteStatus::Missing);
    }

    #[test]
    fn list_reads_an_unmounted_volume_as_unmounted() {
        let dir = repo_local_temp();
        save_recent_entries(dir.path(), vec![entry("/Volumes/No Such Drive moss/blog", "2026-06-01T00:00:00.000Z")]).expect("save");
        let (rows, _) = list_sites_in_dir(dir.path(), &home(), |_| false);
        assert_eq!(rows[0].status, SiteStatus::Unmounted { volume: "No Such Drive moss".into() });
    }

    #[test]
    fn list_drops_scratch_entries_and_saves() {
        let dir = repo_local_temp();
        let kept = real_site(dir.path(), "kept");
        save_recent_entries(dir.path(), vec![entry(&kept, "2026-06-02T00:00:00.000Z"), entry("/private/tmp/x/site", "2026-06-01T00:00:00.000Z")]).expect("save");
        let (rows, changed) = list_sites_in_dir(dir.path(), &home(), |p| p.starts_with("/private/tmp"));
        assert!(changed);
        assert_eq!(rows.len(), 1);
        assert_eq!(load_recent_entries(dir.path()).len(), 1, "the pruned list is saved");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn list_follows_a_renamed_folder() {
        let dir = repo_local_temp();
        let before = real_site(dir.path(), "blog");
        save_recent_entries(dir.path(), vec![entry(&before, "2026-06-01T00:00:00.000Z")]).expect("save");
        // The first listing makes the bookmark.
        list_sites_in_dir(dir.path(), &home(), |_| false);
        let after = dir.path().join("blog-renamed");
        fs::rename(&before, &after).expect("rename");

        let (rows, _) = list_sites_in_dir(dir.path(), &home(), |_| false);
        assert_eq!(rows[0].status, SiteStatus::Ready);
        assert_eq!(rows[0].name, "blog-renamed");
        assert_eq!(
            std::path::Path::new(&rows[0].path).canonicalize().unwrap(),
            after.canonicalize().unwrap()
        );
    }

    #[test]
    fn remove_then_restore_round_trips() {
        let dir = repo_local_temp();
        let entries = vec![
            entry("/a/one", "2026-06-03T00:00:00.000Z"),
            entry("/a/two", "2026-06-02T00:00:00.000Z"),
            entry("/a/three", "2026-06-01T00:00:00.000Z"),
        ];
        save_recent_entries(dir.path(), entries.clone()).expect("save");
        let removed = remove_site_in_dir(dir.path(), "/a/two").expect("remove").expect("found");
        assert_eq!(load_recent_folder_paths(dir.path()), vec!["/a/one".to_string(), "/a/three".to_string()]);
        restore_site_in_dir(dir.path(), removed).expect("restore");
        assert_eq!(load_recent_entries(dir.path()), entries);
    }

    // ---- Locate… ----

    #[test]
    fn relocate_replaces_in_place() {
        let entries = vec![entry("/a/one", "2026-06-03T00:00:00.000Z"), entry("/a/old", "2026-06-02T00:00:00.000Z")];
        let out = relocate_site(entries, "/a/old", "/b/new", Some("Ym0=".into()));
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].path, "/b/new");
        assert_eq!(out[1].name, "new");
        assert_eq!(out[1].bookmark.as_deref(), Some("Ym0="));
        assert_eq!(out[1].last_opened, "2026-06-02T00:00:00.000Z");
    }

    #[test]
    fn relocate_merges_a_duplicate() {
        let entries = vec![entry("/b/new", "2026-06-03T00:00:00.000Z"), entry("/a/old", "2026-06-02T00:00:00.000Z")];
        let out = relocate_site(entries, "/a/old", "/b/new", None);
        assert_eq!(out.len(), 1, "one folder is one site");
        assert_eq!(out[0].path, "/b/new");
    }


    #[test]
    fn undo_restores_only_the_last_removal_and_only_once() {
        let dir = repo_local_temp();
        save_recent_entries(dir.path(), vec![entry("/a/one", "2026-06-02T00:00:00.000Z"), entry("/a/two", "2026-06-01T00:00:00.000Z")]).expect("save");
        let removed = remove_site_in_dir(dir.path(), "/a/one").expect("remove").expect("found");
        remember_removed(removed);
        assert!(restore_last_removed_in_dir(dir.path()).expect("restore"));
        assert_eq!(load_recent_folder_paths(dir.path()), vec!["/a/one".to_string(), "/a/two".to_string()]);
        assert!(!restore_last_removed_in_dir(dir.path()).expect("second"), "an undo runs once");
    }

    #[test]
    fn one_bad_entry_does_not_lose_the_rest() {
        let dir = repo_local_temp();
        fs::write(
            dir.path().join("recent.json"),
            r#"{"folders":[{"path":"/a/one","lastOpened":"2026-06-02T00:00:00.000Z"},{"path":null},{"path":"/a/two","lastOpened":"2026-06-01T00:00:00.000Z"}]}"#,
        )
        .expect("write");
        assert_eq!(load_recent_folder_paths(dir.path()), vec!["/a/one".to_string(), "/a/two".to_string()]);
    }

    #[test]
    fn undo_keeps_the_newer_entry_when_the_site_was_reopened() {
        let dir = repo_local_temp();
        save_recent_entries(dir.path(), vec![entry("/a/one", "2026-06-01T00:00:00.000Z")]).expect("save");
        let removed = remove_site_in_dir(dir.path(), "/a/one").expect("remove").expect("found");
        record_in_dir(dir.path(), "/a/one", "2026-06-05T00:00:00.000Z").expect("reopen");
        restore_site_in_dir(dir.path(), removed).expect("restore");
        let entries = load_recent_entries(dir.path());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].last_opened, "2026-06-05T00:00:00.000Z");
    }

    #[test]
    fn a_second_listing_changes_nothing() {
        let dir = repo_local_temp();
        let kept = real_site(dir.path(), "kept");
        save_recent_entries(dir.path(), vec![entry(&kept, "2026-06-02T00:00:00.000Z")]).expect("save");
        list_sites_in_dir(dir.path(), &home(), |_| false);
        let (_, changed) = list_sites_in_dir(dir.path(), &home(), |_| false);
        assert!(!changed, "a list with nothing new to learn writes nothing");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_site_moved_to_the_trash_reads_missing() {
        let dir = repo_local_temp();
        let site = real_site(dir.path(), "blog");
        save_recent_entries(dir.path(), vec![entry(&site, "2026-06-01T00:00:00.000Z")]).expect("save");
        list_sites_in_dir(dir.path(), &home(), |_| false);
        let trash = dir.path().join(".Trash");
        fs::create_dir_all(&trash).unwrap();
        fs::rename(&site, trash.join("blog")).unwrap();
        let (rows, _) = list_sites_in_dir(dir.path(), &home(), |_| false);
        assert_eq!(rows[0].status, SiteStatus::Missing);
        assert_eq!(rows[0].path, site, "never followed into the Trash");
    }
}
