//! Update-relaunch restore state (ex `system/utils.rs`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tauri::Manager;

/// File name for the restore state JSON
const RESTORE_STATE_FILE: &str = "restore-state.json";

/// Maximum age in seconds for a restore state to be considered valid (5 minutes)
const RESTORE_STATE_MAX_AGE_SECS: u64 = 300;

/// State saved before an update relaunch so the preview can be restored on startup.
#[derive(Serialize, Deserialize, Debug)]
pub struct RestoreState {
    pub folder_path: String,
    pub saved_at: u64,
}

/// Write restore state to a directory. Pure function for testability.
pub fn write_restore_state_to_dir(data_dir: &Path, folder_path: &str) -> Result<(), String> {
    fs::create_dir_all(data_dir)
        .map_err(|e| format!("Failed to create data directory: {}", e))?;

    let state = RestoreState {
        folder_path: folder_path.to_string(),
        saved_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    };

    let json = serde_json::to_string(&state)
        .map_err(|e| format!("Failed to serialize restore state: {}", e))?;

    let file_path = data_dir.join(RESTORE_STATE_FILE);
    fs::write(&file_path, json)
        .map_err(|e| format!("Failed to write restore state: {}", e))
}

/// Consume restore state from a directory: read, validate, and delete.
/// Returns Some(RestoreState) only if the file exists, is valid JSON,
/// is not stale (< 5 minutes old), and the folder still exists as a directory.
/// Always deletes the file after reading.
pub fn consume_restore_state_from_dir(data_dir: &Path) -> Option<RestoreState> {
    let file_path = data_dir.join(RESTORE_STATE_FILE);

    // Read and always delete
    let content = fs::read_to_string(&file_path).ok()?;
    let _ = fs::remove_file(&file_path);

    // Parse JSON
    let state: RestoreState = serde_json::from_str(&content).ok()?;

    // Check staleness
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    if now.saturating_sub(state.saved_at) > RESTORE_STATE_MAX_AGE_SECS {
        return None;
    }

    // Check folder still exists and is a directory
    let path = Path::new(&state.folder_path);
    if !path.is_dir() {
        return None;
    }

    Some(state)
}

/// Write restore state using Tauri's app data directory.
/// Thin wrapper around `write_restore_state_to_dir` for Tauri integration.
pub fn write_restore_state(app: &tauri::AppHandle, folder_path: &str) -> Result<(), String> {
    let data_dir = app.path().app_data_dir()
        .map_err(|e| format!("Failed to get app data directory: {}", e))?;
    write_restore_state_to_dir(&data_dir, folder_path)
}

/// Consume restore state using Tauri's app data directory.
/// Thin wrapper around `consume_restore_state_from_dir` for Tauri integration.
pub fn consume_restore_state(app: &tauri::AppHandle) -> Option<RestoreState> {
    let data_dir = app.path().app_data_dir().ok()?;
    consume_restore_state_from_dir(&data_dir)
}

#[cfg(test)]
mod restore_state_tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_write_and_consume_restore_state_round_trip() {
        let data_dir = tempdir().unwrap();
        let folder_dir = tempdir().unwrap();
        let folder_path = folder_dir.path().to_str().unwrap();

        // Write restore state
        let result = write_restore_state_to_dir(data_dir.path(), folder_path);
        assert!(result.is_ok(), "write_restore_state_to_dir should succeed");

        // File should exist
        let file_path = data_dir.path().join("restore-state.json");
        assert!(file_path.exists(), "restore-state.json should exist after write");

        // Consume should return the state
        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_some(), "consume should return Some for valid state");
        assert_eq!(restored.unwrap().folder_path, folder_path);

        // File should be deleted after consume
        assert!(!file_path.exists(), "restore-state.json should be deleted after consume");
    }

    #[test]
    fn test_consume_returns_none_when_no_file() {
        let data_dir = tempdir().unwrap();
        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_none(), "consume should return None when no file exists");
    }

    #[test]
    fn test_consume_deletes_file_with_invalid_json() {
        let data_dir = tempdir().unwrap();
        let file_path = data_dir.path().join("restore-state.json");
        fs::write(&file_path, "not valid json").unwrap();

        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_none(), "consume should return None for invalid JSON");
        assert!(!file_path.exists(), "file should be deleted even with invalid JSON");
    }

    #[test]
    fn test_consume_returns_none_for_stale_state() {
        let data_dir = tempdir().unwrap();
        let folder_dir = tempdir().unwrap();
        let folder_path = folder_dir.path().to_str().unwrap();

        // Write a restore state with a timestamp 10 minutes in the past
        let stale_state = RestoreState {
            folder_path: folder_path.to_string(),
            saved_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
                - 600, // 10 minutes ago
        };
        let file_path = data_dir.path().join("restore-state.json");
        fs::write(&file_path, serde_json::to_string(&stale_state).unwrap()).unwrap();

        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_none(), "consume should return None for stale state (>5 min)");
        assert!(!file_path.exists(), "file should be deleted even when stale");
    }

    #[test]
    fn test_consume_returns_none_when_folder_deleted() {
        let data_dir = tempdir().unwrap();
        let folder_dir = tempdir().unwrap();
        let folder_path = folder_dir.path().to_str().unwrap().to_string();

        // Write restore state, then delete the folder
        write_restore_state_to_dir(data_dir.path(), &folder_path).unwrap();
        drop(folder_dir); // deletes the temp dir

        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_none(), "consume should return None when folder no longer exists");
    }

    #[test]
    fn test_consume_returns_none_when_path_is_file() {
        let data_dir = tempdir().unwrap();
        let temp_file = data_dir.path().join("not-a-dir.txt");
        fs::write(&temp_file, "test").unwrap();

        write_restore_state_to_dir(data_dir.path(), temp_file.to_str().unwrap()).unwrap();

        let restored = consume_restore_state_from_dir(data_dir.path());
        assert!(restored.is_none(), "consume should return None when path is a file, not directory");
    }
}
