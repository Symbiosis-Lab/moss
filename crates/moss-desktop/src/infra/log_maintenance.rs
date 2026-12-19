//! Log file lifecycle management.
//!
//! Handles version-based log rotation: when the app version changes,
//! the current `moss.log` is renamed with a timestamp before the new
//! version starts writing to it. At startup the whole store is collected by
//! age and size, see [`cleanup_old_logs_from_dir`].

use std::path::{Path, PathBuf};
use chrono::Local;

// Every build logs under the shipped identifier's folder, in a subfolder named by `log_suffix`.
use crate::infra::app_config::SHIPPED_IDENTIFIER as BUNDLE_ID;
pub(crate) const LOG_FILENAME: &str = "moss.log";
const LAST_VERSION_FILE: &str = "last-version.txt";

/// Platform-specific BASE log directory for moss (shared across all instances).
fn log_base_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| h.join("Library/Logs").join(BUNDLE_ID))
    }
    #[cfg(target_os = "linux")]
    {
        dirs::data_local_dir().map(|d| d.join(BUNDLE_ID).join("logs"))
    }
    #[cfg(target_os = "windows")]
    {
        dirs::data_local_dir().map(|d| d.join(BUNDLE_ID).join("logs"))
    }
}

/// Sanitize a raw `MOSS_LOG_SUFFIX` value into a safe single path component.
/// Path separators become `_` so the suffix can never escape the base dir;
/// empty / `.` / `..` are rejected (→ `None`, i.e. fall back to the shared dir).
fn sanitize_suffix(raw: &str) -> Option<String> {
    let s = raw.trim().replace(['/', '\\'], "_");
    if s.is_empty() || s == "." || s == ".." {
        None
    } else {
        Some(s)
    }
}

/// The per-instance log subdirectory: `MOSS_LOG_SUFFIX` when set, else the
/// running identifier's tail past the shipped one, so a local build with its
/// own identifier never writes or rotates the shipped app's `moss.log`. The
/// shipped app gets `None`, the shared base dir.
pub fn log_suffix() -> Option<String> {
    suffix_for(std::env::var("MOSS_LOG_SUFFIX").ok().as_deref(), || {
        // `running()` is the seeded identifier's folder, so its name is the identifier.
        Some(moss_build::infra::app_data::AppRoots::running()?.local.file_name()?.to_str()?.to_owned())
    })
}

fn suffix_for(env: Option<&str>, identifier: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(s) = env.and_then(sanitize_suffix) {
        return Some(s);
    }
    let identifier = identifier()?;
    let tail = identifier.strip_prefix(BUNDLE_ID).unwrap_or(&identifier).trim_start_matches('.');
    sanitize_suffix(tail)
}

/// Append a per-instance suffix to the base log dir when present.
fn apply_suffix(base: PathBuf, suffix: Option<String>) -> PathBuf {
    match suffix {
        Some(s) => base.join(s),
        None => base,
    }
}

/// Returns the log directory THIS instance writes to: a subdirectory of the
/// base log dir named by [`log_suffix`], or the base dir for the shipped app. Every log consumer — the `tauri-plugin-log` file target
/// (`lib.rs`), version rotation (`main.rs`), and "Send Logs" (`log_report.rs`) —
/// resolves the directory through here so they always agree on one path.
pub fn get_log_dir() -> Option<PathBuf> {
    Some(apply_suffix(log_base_dir()?, log_suffix()))
}

/// Where tauri-plugin-log writes `moss.log`: always [`get_log_dir`], never the
/// running identifier's own `LogDir`, which Send Logs and rotation do not read.
pub fn file_target() -> tauri_plugin_log::TargetKind {
    // Without a home folder there is no log dir; a relative `logs` keeps the
    // app starting rather than writing somewhere Send Logs would miss silently.
    let path = get_log_dir().unwrap_or_else(|| PathBuf::from("logs"));
    tauri_plugin_log::TargetKind::Folder { path, file_name: LOG_FILENAME.strip_suffix(".log").map(str::to_owned) }
}

/// The one INFO line every session opens its log with — carrying enough to
/// tell apart two things a shared, interleaved `moss.log` otherwise mixes
/// together: which BINARY wrote a later line (official `tauri://` release vs.
/// a `pnpm run dev` session at `http://localhost:1420`) and which PROCESS
/// (`pid`) did, since `MOSS_LOG_SUFFIX` is opt-in and unset sessions still
/// share one file. `[date][target][LEVEL]` framing alone answers neither
/// question — the upload header's `git_sha` describes only the uploading
/// process, not whichever session actually wrote a given line.
///
/// Pure and unit-tested directly; the `log::info!` call site in `lib.rs`
/// needs a live `AppHandle` tauri-plugin-log owns, which `cargo test` can't
/// construct (see `diagnostics.rs`'s dispatch-path test doc for the same
/// constraint on this crate's other log call sites).
pub(crate) fn session_start_line(
    version: &str,
    os: &str,
    git_sha: &str,
    is_official_build: bool,
    pid: u32,
) -> String {
    format!(
        "=== moss v{version} | {os} | git={git_sha} | {} | pid={pid} | session start ===",
        if is_official_build { "official" } else { "dev" },
    )
}

/// Rotate the log file if the app version has changed since last run.
///
/// Called from `main()` when it starts the app, after the identifier is seeded:
/// a CLI verb never rotates, since it would rename a log a running app holds.
pub fn rotate_log_on_update() {
    if let Some(log_dir) = get_log_dir() {
        rotate_log_on_update_from_dirs(&log_dir, env!("CARGO_PKG_VERSION"));
    }
}

/// Testable core logic for version-based log rotation.
///
/// - Reads `last-version.txt` from `log_dir` — the marker lives BESIDE the log it
///   guards, never in a shared data dir. Every `moss` invocation rotates at
///   startup, so a global marker let a differently-versioned instance (a dev
///   build beside the installed app) flip it and make the next start rename a
///   log its own version never changed — out from under a live writer.
/// - If version differs (and file existed), renames `moss.log` to a timestamped name
/// - Always writes current version to `last-version.txt`
pub(crate) fn rotate_log_on_update_from_dirs(log_dir: &Path, current_version: &str) {
    let version_file = log_dir.join(LAST_VERSION_FILE);
    let log_file = log_dir.join(LOG_FILENAME);

    // Read the previous version (if any)
    // allow:raw_read app log dir, outside any vault — never cloud-synced
    let previous_version = std::fs::read_to_string(&version_file).ok();

    // Determine if we should rotate
    let should_rotate = match &previous_version {
        Some(prev) => prev.trim() != current_version,
        None => false, // First run: no rotation
    };

    if should_rotate && log_file.exists() {
        let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let rotated_name = format!("moss_{}.log", timestamp);
        let rotated_path = log_dir.join(rotated_name);
        // Best-effort rename; if it fails, we still update the version file
        let _ = std::fs::rename(&log_file, &rotated_path);
    }

    // Ensure log_dir exists before writing
    let _ = std::fs::create_dir_all(log_dir);

    // Always write current version
    let _ = std::fs::write(&version_file, current_version);
}

/// Find the most recently modified `moss_*.log` file in the given directory.
/// Returns None if no rotated log files exist.
pub(crate) fn find_most_recent_rotated_log(log_dir: &Path) -> Option<PathBuf> {
    let entries = match std::fs::read_dir(log_dir) {
        Ok(entries) => entries,
        Err(_) => return None,
    };

    let mut newest: Option<(PathBuf, std::time::SystemTime)> = None;

    for entry in entries.filter_map(|e| e.ok()) {
        let file_name = entry.file_name().to_string_lossy().to_string();

        // Only consider rotated log files: moss_*.log (never moss.log)
        if file_name == LOG_FILENAME {
            continue;
        }
        if !file_name.starts_with("moss_") || !file_name.ends_with(".log") {
            continue;
        }

        let metadata = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let modified = match metadata.modified() {
            Ok(t) => t,
            Err(_) => continue,
        };

        match &newest {
            Some((_, newest_time)) if modified > *newest_time => {
                newest = Some((entry.path(), modified));
            }
            None => {
                newest = Some((entry.path(), modified));
            }
            _ => {}
        }
    }

    newest.map(|(path, _)| path)
}

const MAX_LOG_AGE_DAYS: u64 = 14;

/// What the rotated logs of every instance may take together. The file
/// target rotates at 5 MB and keeps every file, so this is the only cap.
const MAX_ROTATED_BYTES: u64 = 50 * 1024 * 1024;

/// Collect the log store at startup, across the shared directory and every
/// per-instance one `MOSS_LOG_SUFFIX` made.
pub fn cleanup_old_logs() {
    if let Some(base) = log_base_dir() {
        cleanup_old_logs_from_dir(&base);
    }
}

/// A rotated log, including the `.log.bak` an older moss left.
fn is_rotated(name: &str) -> bool {
    name.starts_with("moss_") && (name.ends_with(".log") || name.ends_with(".log.bak"))
}

/// Over `base` and each subdirectory one level down:
///
/// - a rotated log older than `MAX_LOG_AGE_DAYS` goes;
/// - a subdirectory with no file written in that time belongs to an instance
///   that is gone: its logs and version marker go, then the directory if
///   nothing else is in it;
/// - then the oldest rotated logs go until the rest fit `MAX_ROTATED_BYTES`.
///
/// A live directory's `moss.log` is never removed. Best-effort throughout.
pub(crate) fn cleanup_old_logs_from_dir(base: &Path) {
    let cutoff = std::time::SystemTime::now()
        - std::time::Duration::from_secs(MAX_LOG_AGE_DAYS * 24 * 3600);
    let old = |modified: std::time::SystemTime| modified < cutoff;

    let mut dirs = vec![base.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(base) {
        dirs.extend(entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }

    let mut kept: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    for (index, dir) in dirs.iter().enumerate() {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut files = Vec::new();
        let mut idle = true;
        for entry in entries.flatten() {
            let Some(modified) = entry.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok().map(|t| (t, m.len()))) else {
                idle = false;
                continue;
            };
            idle &= old(modified.0);
            files.push((entry.file_name().to_string_lossy().into_owned(), modified, entry.path()));
        }
        let gone = index > 0 && idle;
        for (name, (modified, len), path) in files {
            if is_rotated(&name) {
                if gone || old(modified) {
                    let _ = std::fs::remove_file(&path);
                } else {
                    kept.push((modified, len, path));
                }
            } else if gone && (name == LOG_FILENAME || name == LAST_VERSION_FILE) {
                let _ = std::fs::remove_file(&path);
            }
        }
        if gone {
            let _ = std::fs::remove_dir(dir);
        }
    }

    kept.sort_by_key(|(modified, _, _)| std::cmp::Reverse(*modified));
    let mut total = 0u64;
    for (_, len, path) in kept {
        total = total.saturating_add(len);
        if total > MAX_ROTATED_BYTES {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_build_with_its_own_identifier_logs_in_its_own_folder() {
        let session = || Some(format!("{BUNDLE_ID}.channelsignin5"));
        assert_eq!(suffix_for(None, || Some(BUNDLE_ID.into())), None);
        assert_eq!(suffix_for(None, session), Some("channelsignin5".into()));
        assert_eq!(suffix_for(Some("wt-main-abc"), session), Some("wt-main-abc".into()));
        assert_eq!(suffix_for(Some(" "), || Some(BUNDLE_ID.into())), None);
    }

    #[test]
    fn a_build_with_its_own_product_name_still_writes_the_moss_log_send_logs_reads() {
        // Left unnamed, the plugin names the file after productName, so a build
        // with another productName wrote a log Send Logs never read.
        match file_target() {
            tauri_plugin_log::TargetKind::Folder { path, file_name } => {
                assert_eq!(Some(path), get_log_dir());
                assert_eq!(file_name.map(|stem| format!("{stem}.log")).as_deref(), Some(LOG_FILENAME));
            }
            _ => panic!("moss.log is not written to get_log_dir()"),
        }
    }

    #[test]
    fn sanitize_suffix_keeps_safe_values_and_rejects_traversal() {
        assert_eq!(sanitize_suffix("wt-customization-ssot-abc123"), Some("wt-customization-ssot-abc123".to_string()));
        assert_eq!(sanitize_suffix("  main  "), Some("main".to_string()));
        // path separators can never escape the base dir (slashes → `_`, so the
        // result is always a single, safe path component)
        assert_eq!(sanitize_suffix("../../etc"), Some(".._.._etc".to_string()));
        assert_eq!(sanitize_suffix("a/b"), Some("a_b".to_string()));
        // empty / dot-only → no suffix (fall back to shared dir)
        assert_eq!(sanitize_suffix(""), None);
        assert_eq!(sanitize_suffix("   "), None);
        assert_eq!(sanitize_suffix(".."), None);
        assert_eq!(sanitize_suffix("."), None);
    }

    #[test]
    fn session_start_line_carries_all_five_tokens_in_order() {
        let line = session_start_line("0.13.4", "macos", "abc1234", true, 4242);
        // Order matters: a human or a grep reading the log tail should find
        // version, then provenance (which binary/build), then process
        // identity, in one glance — not scattered.
        let version_at = line.find("0.13.4").unwrap();
        let os_at = line.find("macos").unwrap();
        let sha_at = line.find("abc1234").unwrap();
        let official_at = line.find("official").unwrap();
        let pid_at = line.find("pid=4242").unwrap();
        assert!(version_at < os_at, "{line}");
        assert!(os_at < sha_at, "{line}");
        assert!(sha_at < official_at, "{line}");
        assert!(official_at < pid_at, "{line}");
    }

    #[test]
    fn session_start_line_names_a_dev_build() {
        let line = session_start_line("0.13.4", "macos", "abc1234", false, 1);
        assert!(line.contains("dev"), "{line}");
        assert!(!line.contains("official"), "{line}");
    }

    #[test]
    fn apply_suffix_appends_only_when_present() {
        let base = PathBuf::from("/Library/Logs").join(BUNDLE_ID);
        assert_eq!(apply_suffix(base.clone(), None), base);
        assert_eq!(
            apply_suffix(base.clone(), Some("wt-foo".to_string())),
            base.join("wt-foo")
        );
    }

    #[test]
    fn test_version_changed_rotates_log() {
        let log_dir = tempdir().unwrap();

        // Setup: last-version.txt says "0.3.39", moss.log exists
        std::fs::write(log_dir.path().join(LAST_VERSION_FILE), "0.3.39").unwrap();
        std::fs::write(log_dir.path().join(LOG_FILENAME), "old log content").unwrap();

        // Action: update to 0.3.40
        rotate_log_on_update_from_dirs(log_dir.path(), "0.3.40");

        // Assert: moss.log should be gone (renamed)
        assert!(
            !log_dir.path().join(LOG_FILENAME).exists(),
            "moss.log should have been renamed"
        );

        // Assert: a timestamped log file should exist
        let rotated: Vec<_> = std::fs::read_dir(log_dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("moss_") && name.ends_with(".log")
            })
            .collect();
        assert_eq!(rotated.len(), 1, "exactly one rotated log file should exist");

        // Assert: last-version.txt updated
        let version = std::fs::read_to_string(log_dir.path().join(LAST_VERSION_FILE)).unwrap();
        assert_eq!(version, "0.3.40");
    }

    #[test]
    fn test_version_unchanged_no_rotation() {
        let log_dir = tempdir().unwrap();

        // Setup: version matches, moss.log exists
        std::fs::write(log_dir.path().join(LAST_VERSION_FILE), "0.3.40").unwrap();
        std::fs::write(log_dir.path().join(LOG_FILENAME), "current log").unwrap();

        // Action: same version
        rotate_log_on_update_from_dirs(log_dir.path(), "0.3.40");

        // Assert: moss.log still exists
        assert!(
            log_dir.path().join(LOG_FILENAME).exists(),
            "moss.log should still exist when version is unchanged"
        );

        // Assert: no rotated log files
        let rotated: Vec<_> = std::fs::read_dir(log_dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("moss_") && name.ends_with(".log")
            })
            .collect();
        assert_eq!(rotated.len(), 0, "no rotated log should exist");

        // Assert: last-version.txt still correct
        let version = std::fs::read_to_string(log_dir.path().join(LAST_VERSION_FILE)).unwrap();
        assert_eq!(version, "0.3.40");
    }

    #[test]
    fn test_first_run_no_rotation() {
        let log_dir = tempdir().unwrap();

        // Setup: no last-version.txt, moss.log exists
        std::fs::write(log_dir.path().join(LOG_FILENAME), "first run log").unwrap();

        // Action: first run with version 0.3.40
        rotate_log_on_update_from_dirs(log_dir.path(), "0.3.40");

        // Assert: moss.log still exists (no rotation on first run)
        assert!(
            log_dir.path().join(LOG_FILENAME).exists(),
            "moss.log should still exist on first run"
        );

        // Assert: no rotated log files
        let rotated: Vec<_> = std::fs::read_dir(log_dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("moss_") && name.ends_with(".log")
            })
            .collect();
        assert_eq!(rotated.len(), 0, "no rotated log should exist on first run");

        // Assert: last-version.txt created with current version
        let version = std::fs::read_to_string(log_dir.path().join(LAST_VERSION_FILE)).unwrap();
        assert_eq!(version, "0.3.40");
    }

    #[test]
    fn test_no_log_file_no_error() {
        let log_dir = tempdir().unwrap();

        // Setup: last-version.txt="0.3.39", but NO moss.log
        std::fs::write(log_dir.path().join(LAST_VERSION_FILE), "0.3.39").unwrap();

        // Action: should not panic even though log file is missing
        rotate_log_on_update_from_dirs(log_dir.path(), "0.3.40");

        // Assert: last-version.txt updated
        let version = std::fs::read_to_string(log_dir.path().join(LAST_VERSION_FILE)).unwrap();
        assert_eq!(version, "0.3.40");

        // Assert: no log file conjured (only the version marker, which now lives
        // beside the log it guards)
        let files: Vec<_> = std::fs::read_dir(log_dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(files, vec![LAST_VERSION_FILE.to_string()]);
    }

    /// The version marker must describe the log dir it
    /// guards, not the machine. Every `moss` invocation runs rotation at startup
    /// (main.rs), so when the marker was global a second instance at a different
    /// version — a dev/worktree build beside the installed app — flipped it, and
    /// the next start of EITHER rotated a log its own version never changed.
    /// Renaming a log out from under a running writer is what made "Send logs"
    /// come back empty: the writer's fd follows the inode.
    #[test]
    fn test_version_marker_is_per_log_dir_not_global() {
        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        std::fs::write(dir_a.path().join(LOG_FILENAME), "instance A log").unwrap();
        std::fs::write(dir_b.path().join(LOG_FILENAME), "instance B log").unwrap();

        // Instance A (0.7.19) starts, then instance B (0.7.20) — a differently
        // versioned build writing to its OWN log dir.
        rotate_log_on_update_from_dirs(dir_a.path(), "0.7.19");
        rotate_log_on_update_from_dirs(dir_b.path(), "0.7.20");
        assert!(
            dir_b.path().join(LOG_FILENAME).exists(),
            "B's first run must not rotate: B's own log dir has no prior version"
        );

        // A starts again at its unchanged version. Nothing about A's log changed.
        rotate_log_on_update_from_dirs(dir_a.path(), "0.7.19");
        assert!(
            dir_a.path().join(LOG_FILENAME).exists(),
            "A's log must survive: A's version never changed, only B's marker did"
        );
    }

    #[test]
    fn test_empty_version_file_triggers_rotation() {
        let log_dir = tempdir().unwrap();

        // Setup: empty last-version.txt (corrupt/truncated), moss.log exists
        std::fs::write(log_dir.path().join(LAST_VERSION_FILE), "").unwrap();
        std::fs::write(log_dir.path().join(LOG_FILENAME), "log content").unwrap();

        // Action: empty string trims to "", which differs from "0.3.40"
        rotate_log_on_update_from_dirs(log_dir.path(), "0.3.40");

        // Assert: rotation happens (empty string != "0.3.40")
        assert!(
            !log_dir.path().join(LOG_FILENAME).exists(),
            "moss.log should be rotated when version file is empty"
        );

        // Assert: version file updated
        let version = std::fs::read_to_string(log_dir.path().join(LAST_VERSION_FILE)).unwrap();
        assert_eq!(version, "0.3.40");
    }

    // --- TTL cleanup tests ---

    use filetime::{FileTime, set_file_mtime};

    /// Helper: set a file's mtime to `days_ago` days in the past.
    fn set_mtime_days_ago(path: &std::path::Path, days_ago: u64) {
        let past = std::time::SystemTime::now()
            - std::time::Duration::from_secs(days_ago * 24 * 3600);
        let secs = past
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        set_file_mtime(path, FileTime::from_unix_time(secs, 0)).unwrap();
    }

    #[test]
    fn test_cleanup_deletes_old_rotated_logs() {
        let log_dir = tempdir().unwrap();

        // Setup: moss_old.log with mtime 20 days ago
        let old_file = log_dir.path().join("moss_old.log");
        std::fs::write(&old_file, "old rotated log").unwrap();
        set_mtime_days_ago(&old_file, 20);

        // Setup: moss_recent.log with mtime 3 days ago
        let recent_file = log_dir.path().join("moss_recent.log");
        std::fs::write(&recent_file, "recent rotated log").unwrap();
        set_mtime_days_ago(&recent_file, 3);

        // Action
        cleanup_old_logs_from_dir(log_dir.path());

        // Assert: old file deleted, recent file kept
        assert!(
            !old_file.exists(),
            "moss_old.log (20 days old) should have been deleted"
        );
        assert!(
            recent_file.exists(),
            "moss_recent.log (3 days old) should still exist"
        );
    }

    #[test]
    fn test_cleanup_never_deletes_active_log() {
        let log_dir = tempdir().unwrap();

        // Setup: moss.log with mtime 30 days ago (very old but active)
        let active_log = log_dir.path().join(LOG_FILENAME);
        std::fs::write(&active_log, "active log content").unwrap();
        set_mtime_days_ago(&active_log, 30);

        // Action
        cleanup_old_logs_from_dir(log_dir.path());

        // Assert: moss.log still exists
        assert!(
            active_log.exists(),
            "moss.log should never be deleted, even if old"
        );
    }

    #[test]
    fn test_cleanup_ignores_non_matching_files() {
        let log_dir = tempdir().unwrap();

        // Setup: other.log with mtime 30 days ago
        let other_log = log_dir.path().join("other.log");
        std::fs::write(&other_log, "some other log").unwrap();
        set_mtime_days_ago(&other_log, 30);

        // Setup: some.txt with mtime 30 days ago
        let some_txt = log_dir.path().join("some.txt");
        std::fs::write(&some_txt, "some text file").unwrap();
        set_mtime_days_ago(&some_txt, 30);

        // Action
        cleanup_old_logs_from_dir(log_dir.path());

        // Assert: both files still exist
        assert!(
            other_log.exists(),
            "other.log should not be deleted (doesn't match moss_*.log)"
        );
        assert!(
            some_txt.exists(),
            "some.txt should not be deleted (doesn't match moss_*.log)"
        );
    }

    #[test]
    fn test_cleanup_empty_dir_no_error() {
        let log_dir = tempdir().unwrap();

        // Action: should not panic on empty directory
        cleanup_old_logs_from_dir(log_dir.path());

        // Assert: directory is still empty, no error
        let files: Vec<_> = std::fs::read_dir(log_dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(files.len(), 0, "directory should still be empty");
    }

    #[test]
    fn test_cleanup_removes_a_gone_instance_directory_and_keeps_a_live_one() {
        let base = tempdir().unwrap();
        let gone = base.path().join("wt-gone");
        let live = base.path().join("wt-live");
        for dir in [&gone, &live] {
            std::fs::create_dir(dir).unwrap();
            for name in [LOG_FILENAME, LAST_VERSION_FILE, "moss_2026-01-01_00-00-00.log"] {
                std::fs::write(dir.join(name), "x").unwrap();
                set_mtime_days_ago(&dir.join(name), 20);
            }
        }
        set_mtime_days_ago(&live.join(LOG_FILENAME), 0);

        cleanup_old_logs_from_dir(base.path());

        assert!(!gone.exists(), "an instance with no write in 14 days leaves no directory");
        assert!(live.join(LOG_FILENAME).exists(), "a live instance keeps its log");
        assert!(!live.join("moss_2026-01-01_00-00-00.log").exists(), "its old rotated logs still go");
    }

    #[test]
    fn test_cleanup_removes_old_bak_logs() {
        let base = tempdir().unwrap();
        let bak = base.path().join("moss_2026-05-05_22-19-13.log.bak");
        std::fs::write(&bak, "x").unwrap();
        set_mtime_days_ago(&bak, 30);

        cleanup_old_logs_from_dir(base.path());

        assert!(!bak.exists());
    }

    #[test]
    fn test_cleanup_caps_rotated_logs_across_instances_oldest_first() {
        let base = tempdir().unwrap();
        let instance = base.path().join("wt-bench");
        std::fs::create_dir(&instance).unwrap();
        std::fs::write(instance.join(LOG_FILENAME), "x").unwrap();
        let five_mb = vec![b'x'; 5 * 1024 * 1024];
        let mut files = Vec::new();
        for i in 0..12u64 {
            let dir = if i % 2 == 0 { base.path() } else { instance.as_path() };
            let file = dir.join(format!("moss_{i:02}.log"));
            std::fs::write(&file, &five_mb).unwrap();
            set_mtime_secs_ago(&file, (12 - i) * 3600);
            files.push(file);
        }

        cleanup_old_logs_from_dir(base.path());

        let left: Vec<_> = files.iter().map(|f| f.exists()).collect();
        assert_eq!(left, [false, false, true, true, true, true, true, true, true, true, true, true], "the ten newest 5 MB logs fit 50 MB");
    }

    // --- find_most_recent_rotated_log tests ---

    /// Helper: set a file's mtime to `secs_ago` seconds in the past.
    fn set_mtime_secs_ago(path: &std::path::Path, secs_ago: u64) {
        let past = std::time::SystemTime::now()
            - std::time::Duration::from_secs(secs_ago);
        let unix_secs = past
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        set_file_mtime(path, FileTime::from_unix_time(unix_secs, 0)).unwrap();
    }

    #[test]
    fn test_find_most_recent_returns_newest() {
        let log_dir = tempdir().unwrap();

        // Setup: moss_old.log (3 days ago) and moss_new.log (1 hour ago)
        let old_file = log_dir.path().join("moss_old.log");
        std::fs::write(&old_file, "old rotated content").unwrap();
        set_mtime_days_ago(&old_file, 3);

        let new_file = log_dir.path().join("moss_new.log");
        std::fs::write(&new_file, "new rotated content").unwrap();
        set_mtime_secs_ago(&new_file, 3600); // 1 hour ago

        // Action
        let result = find_most_recent_rotated_log(log_dir.path());

        // Assert: returns moss_new.log path
        assert_eq!(result, Some(new_file));
    }

    #[test]
    fn test_find_most_recent_ignores_active_log() {
        let log_dir = tempdir().unwrap();

        // Setup: only moss.log exists (no rotated files)
        let active_log = log_dir.path().join("moss.log");
        std::fs::write(&active_log, "active log content").unwrap();

        // Action
        let result = find_most_recent_rotated_log(log_dir.path());

        // Assert: returns None (active log is not a rotated log)
        assert_eq!(result, None);
    }

    #[test]
    fn test_find_most_recent_empty_dir() {
        let log_dir = tempdir().unwrap();

        // Action
        let result = find_most_recent_rotated_log(log_dir.path());

        // Assert: returns None
        assert_eq!(result, None);
    }
}
