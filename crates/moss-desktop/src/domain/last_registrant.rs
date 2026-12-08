//! Last-registrant contact cache for the domain purchase flow.
//!
//! Stores the most recent Name + Phone submitted during a successful domain
//! registration so subsequent purchases can prefill those fields. Email is
//! deliberately omitted — it comes from the verified-email state. Address
//! fields are deliberately omitted — Stripe collects those each time.
//!
//! # Storage
//!
//! Persisted to `<appDataDir>/last-registrant.json`. A missing or malformed
//! file yields `None`; callers treat that as "no prefill available". Writes
//! use the same temp-file-then-rename pattern as [`crate::app_config`] for
//! atomicity on POSIX.

use serde::{Deserialize, Serialize};
use tauri::Manager;

/// Cached registrant contact from the last successful domain purchase.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, specta::Type)]
pub struct LastRegistrant {
    pub full_name: String,
    pub phone: String,
    /// ISO-8601 timestamp of when this record was written.
    pub last_updated: String,
}

fn cache_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data directory: {}", e))?;
    Ok(data_dir.join("last-registrant.json"))
}

/// Read the cached registrant, returning `None` when missing or malformed.
fn read_cache(path: &std::path::Path) -> Option<LastRegistrant> {
    if !path.exists() {
        return None;
    }
    // allow:raw_read app-data dir, outside any vault — never cloud-synced
    let contents = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<LastRegistrant>(&contents).ok()
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

/// Read the last registrant contact used for a domain purchase.
///
/// Returns `None` when the cache file is missing or malformed. Never errors
/// — a missing/bad cache is a recoverable, expected state.
#[tauri::command]
#[specta::specta]
pub fn get_last_registrant(
    app: tauri::AppHandle,
) -> Result<Option<LastRegistrant>, String> {
    let path = cache_path(&app)?;
    Ok(read_cache(&path))
}

/// Save the registrant contact after a successful purchase.
///
/// Called best-effort from the frontend; errors are swallowed there.
#[tauri::command]
#[specta::specta]
pub fn save_last_registrant(
    app: tauri::AppHandle,
    full_name: String,
    phone: String,
) -> Result<(), String> {
    let path = cache_path(&app)?;
    let record = LastRegistrant {
        full_name,
        phone,
        last_updated: chrono::Utc::now().to_rfc3339(),
    };
    crate::infra::atomic_write::write_json_atomic(&path, &record)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn roundtrip_save_then_read_returns_same_values() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("last-registrant.json");

        let record = LastRegistrant {
            full_name: "Alice Alpha".to_string(),
            phone: "+15550100".to_string(),
            last_updated: "2026-04-20T12:00:00Z".to_string(),
        };
        crate::infra::atomic_write::write_json_atomic(&path, &record).unwrap();

        let restored = read_cache(&path).expect("cache should be readable");
        assert_eq!(restored, record);
    }

    #[test]
    fn missing_file_returns_none() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("does-not-exist.json");
        assert!(read_cache(&path).is_none());
    }

    #[test]
    fn malformed_file_returns_none() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("bad.json");
        std::fs::write(&path, "{not valid json at all").unwrap();
        assert!(read_cache(&path).is_none());
    }

    #[test]
    fn overwrites_existing_cache() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("last-registrant.json");

        let first = LastRegistrant {
            full_name: "Bob Beta".to_string(),
            phone: "+15550101".to_string(),
            last_updated: "2026-04-19T12:00:00Z".to_string(),
        };
        crate::infra::atomic_write::write_json_atomic(&path, &first).unwrap();

        let second = LastRegistrant {
            full_name: "Carol Gamma".to_string(),
            phone: "+15550102".to_string(),
            last_updated: "2026-04-20T12:00:00Z".to_string(),
        };
        crate::infra::atomic_write::write_json_atomic(&path, &second).unwrap();

        let restored = read_cache(&path).expect("cache should be readable");
        assert_eq!(restored, second);
    }
}
