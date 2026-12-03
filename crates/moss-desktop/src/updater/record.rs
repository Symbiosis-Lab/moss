//! What the updater has to remember across launches, in `update-state.json`
//! beside `app-config.json`: the version whose offer was already shown, so
//! it is shown once per version rather than once per launch, and how long the
//! checks have been failing, so a long run of failures is said once in
//! settings instead of never.
//!
//! Kept out of `AppConfig`: that file holds the person's choices and is
//! round-tripped by the settings form; this is the updater's own bookkeeping.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Failed checks spanning this long are worth a line in settings.
const FAILING_SPAN_SECS: u64 = 3 * 24 * 60 * 60;

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
pub struct UpdateRecord {
    /// The last version whose offer was shown.
    #[serde(default)]
    announced: Option<String>,
    /// Unix seconds of the first failed check since the last good one.
    #[serde(default)]
    failing_since: Option<u64>,
    /// Unix seconds of the latest failed check.
    #[serde(default)]
    last_failure: Option<u64>,
}

impl UpdateRecord {
    /// Note a check that reached the update server (`ok`) or did not.
    pub fn note_check(&mut self, ok: bool, now: u64) {
        if ok {
            self.failing_since = None;
            self.last_failure = None;
        } else {
            self.failing_since.get_or_insert(now);
            self.last_failure = Some(now);
        }
    }

    /// Whether the checks since the last good one have all failed, over at
    /// least three days.
    pub fn check_failing(&self) -> bool {
        match (self.failing_since, self.last_failure) {
            (Some(first), Some(last)) => last.saturating_sub(first) >= FAILING_SPAN_SECS,
            _ => false,
        }
    }

    /// Mark `version`'s offer as shown. True the first time for that version.
    pub fn announce(&mut self, version: &str) -> bool {
        if self.announced.as_deref() == Some(version) {
            return false;
        }
        self.announced = Some(version.to_string());
        true
    }
}

fn load(path: &Path) -> UpdateRecord {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// One writer at a time, so a check and an announcement cannot write over
/// each other.
static LOCK: Mutex<()> = Mutex::new(());

/// Read the record, let `change` edit it, and write it back if it changed.
/// With no file to keep it in, `change` runs on an empty record.
pub fn update_at<T>(path: Option<&Path>, change: impl FnOnce(&mut UpdateRecord) -> T) -> T {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = path else {
        return change(&mut UpdateRecord::default());
    };
    let mut record = load(path);
    let before = record.clone();
    let out = change(&mut record);
    if record != before {
        if let Err(e) = crate::infra::atomic_write::write_json_atomic(path, &record) {
            log::warn!("[Update] Could not save {}: {e}", path.display());
        }
    }
    out
}

pub fn path(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path().app_data_dir().ok().map(|dir| dir.join("update-state.json"))
}

pub fn update<T>(app: &tauri::AppHandle, change: impl FnOnce(&mut UpdateRecord) -> T) -> T {
    update_at(path(app).as_deref(), change)
}

pub fn read(app: &tauri::AppHandle) -> UpdateRecord {
    update(app, |record| record.clone())
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    #[test]
    fn failures_spanning_three_days_are_failing() {
        let mut record = UpdateRecord::default();
        record.note_check(false, 0);
        assert!(!record.check_failing(), "one failed check");
        record.note_check(false, 2 * DAY);
        assert!(!record.check_failing(), "two days of failures");
        record.note_check(false, 3 * DAY);
        assert!(record.check_failing());
        record.note_check(true, 3 * DAY + 1);
        assert!(!record.check_failing(), "a good check clears it");
        record.note_check(false, 4 * DAY);
        assert!(!record.check_failing(), "the count starts again");
    }

    #[test]
    fn an_offer_is_announced_once_per_version() {
        let mut record = UpdateRecord::default();
        assert!(record.announce("0.15.19"));
        assert!(!record.announce("0.15.19"));
        assert!(record.announce("0.15.20"));
    }

    #[test]
    fn the_record_outlives_the_process() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update-state.json");
        assert!(update_at(Some(&path), |r| r.announce("1.0.0")));
        update_at(Some(&path), |r| r.note_check(false, 10));
        assert!(!update_at(Some(&path), |r| r.announce("1.0.0")), "read back from the file");
        assert_eq!(update_at(Some(&path), |r| r.failing_since), Some(10));
    }

    #[test]
    fn an_unreadable_file_reads_as_nothing_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update-state.json");
        std::fs::write(&path, "not json").unwrap();
        assert!(update_at(Some(&path), |r| r.announce("1.0.0")));
    }
}
