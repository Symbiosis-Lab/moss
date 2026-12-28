//! Migration runner for legacy email-channel paths.
//!
//! The legacy layout stored subscribers at `.moss/data/subscribers.csv` (two
//! columns: `email,subscribed_at`). The current layout lives under
//! `.moss/data/email/` with an extended subscriber schema
//! (`email,scope,status,subscribedAt,legacyPreScope`).
//!
//! The `subscribedAt` column name (camelCase) matches the wire format on
//! the server's `/subscribers` endpoint, which the CSV is a direct mirror of
//! (the `Subscriber` Rust struct uses `#[serde(rename = "subscribedAt")]`).
//!
//! Desktop runs this on vault open. Standalone builds leave the files alone.
//!
//! It removes nothing. In a folder shared between computers a removal reaches
//! all of them, and one that has not updated still reads the old files.

use crate::build::{cloud_readiness, icloud};
use anyhow::{ensure, Result};
use std::io::{ErrorKind, Write};
use std::path::Path;
use tempfile::NamedTempFile;

// Older desktop versions check only for existence. Even a pending marker must
// prevent a recopy: the missing target could have been deliberately deleted.
const MIGRATED_MARK: &str = "legacy-subscribers-migrated";
const MARK_TEXT: &str = "moss will not import the legacy subscriber list again.\n";
const PENDING: &str = "Subscriber import interrupted. Check current consent before recovering the list.\n";

pub fn migrate_legacy_paths(project_root: &Path) -> Result<()> {
    let moss = project_root.join(".moss");
    let data = moss.join("data");
    let dir = data.join("email");
    let target = dir.join("subscribers.csv");
    let mark = dir.join(MIGRATED_MARK);
    let source = data.join("subscribers.csv");
    for path in [&moss, &data, &dir, &mark] {
        match path.symlink_metadata() {
            Ok(meta) if meta.is_symlink() => return Ok(()),
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    if icloud::is_still_in_the_cloud(&mark) {
        return Ok(());
    }
    let pending = match read_or_defer(&mark) {
        Some(Some(text)) if text == PENDING => true,
        Some(None) => false,
        _ => return Ok(()),
    };
    // A local list, even an empty one, outranks a legacy file that might
    // arrive later. Check readability without loading either list.
    match target.symlink_metadata() {
        Ok(meta) if meta.is_file() && cloud_readiness::is_locally_readable(&target) => {
            if pending {
                return finish(&mark);
            }
            install(stage(&dir, MARK_TEXT.as_bytes())?, &mark)?;
            return Ok(());
        }
        Err(e) if icloud::is_definitely_absent(&target, &e) => {}
        _ => return Ok(()),
    }
    ensure!(!pending, "{PENDING}");
    let Some(legacy) = read_legacy(&source) else { return Ok(()) };
    let bytes = upgrade_csv(&legacy)?;
    std::fs::create_dir_all(&dir)?;
    let list = stage(&dir, &bytes)?;
    commit(&dir, list, &source, &legacy)
}

fn read_legacy(source: &Path) -> Option<String> {
    if !source.symlink_metadata().ok()?.is_file() || icloud::is_still_in_the_cloud(source) {
        return None;
    }
    read_or_defer(source).flatten()
}

fn finish(mark: &Path) -> Result<()> {
    crate::infra::atomic_write::write_atomic(mark, MARK_TEXT).map_err(anyhow::Error::msg)
}

fn commit(dir: &Path, list: NamedTempFile, source: &Path, legacy: &str) -> Result<()> {
    let mark = dir.join(MIGRATED_MARK);
    if install(stage(dir, PENDING.as_bytes())?, &mark)? {
        #[cfg(unix)]
        // allow:raw_read This directory handle only flushes the marker entry before the list becomes visible.
        std::fs::File::open(dir)?.sync_all()?;
        ensure!(read_legacy(source).as_deref() == Some(legacy), "{PENDING}");
        return complete_claim(dir, list);
    }
    Ok(())
}

fn complete_claim(dir: &Path, list: NamedTempFile) -> Result<()> {
    let mark = dir.join(MIGRATED_MARK);
    let target = dir.join("subscribers.csv");
    // Another opener may have sealed a newer list while we read the
    // source. Its later deletion must stand. A cloud stub also owns the name.
    let Err(e) = target.symlink_metadata() else { return Ok(()) };
    if !icloud::is_definitely_absent(&target, &e)
        || !mark.symlink_metadata().is_ok_and(|meta| meta.is_file())
        || icloud::is_still_in_the_cloud(&mark)
        || read_or_defer(&mark).flatten().as_deref() != Some(PENDING)
    {
        return Ok(());
    }
    install(list, &target)?;
    finish(&mark)
}

fn stage(dir: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

// A racing writer owns its file. Replacing even an empty list could revive
// recipients, and only the writer that claimed the marker may install a list.
fn install(file: NamedTempFile, path: &Path) -> Result<bool> {
    match file.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e.error.into()),
    }
}

/// The file's text, `Some(None)` when it is proven absent, or `None` when it
/// is present but unreadable. An evicted file is unreadable, not absent, so
/// the migration waits for a later run rather than write over a list.
fn read_or_defer(path: &Path) -> Option<Option<String>> {
    cloud_readiness::read_input_if_present(path)
        .inspect_err(|e| log::warn!("email path migration deferred: {:?}", e.kind()))
        .ok()
}

/// Only the two-column legacy schema implies confirmation across scopes.
fn upgrade_csv(content: &str) -> Result<Vec<u8>> {
    let mut input = csv::Reader::from_reader(content.as_bytes());
    ensure!(input.headers()?.iter().eq(["email", "subscribed_at"]), "unexpected legacy subscriber header");
    let mut out = csv::Writer::from_writer(Vec::new());
    out.write_record(["email", "scope", "status", "subscribedAt", "legacyPreScope"])?;
    for record in input.records() {
        let row = record?;
        ensure!(!row[0].trim().is_empty() && !row[1].trim().is_empty(), "incomplete legacy subscriber");
        out.write_record([&row[0], "", "confirmed", &row[1], "true"])?;
    }
    Ok(out.into_inner()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }

    #[test]
    fn migrates_legacy_subscribers_csv() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let legacy = root.join(".moss/data/subscribers.csv");
        write(
            &legacy,
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\nbob@example.com,2025-02-02T00:00:00Z\n",
        );

        migrate_legacy_paths(root).unwrap();

        // A computer that has not updated still reads it.
        assert!(legacy.exists(), "legacy CSV stays in the folder");

        // The `subscribedAt` column name matches the serde-renamed field on
        // the `Subscriber` struct so csv::Reader::deserialize accepts it.
        // `legacyPreScope = true` marks pre-scope rows; the resolver falls
        // through them to every scope-tagged send.
        let migrated = std::fs::read_to_string(root.join(".moss/data/email/subscribers.csv"))
            .expect("migrated CSV should exist");
        let expected = "email,scope,status,subscribedAt,legacyPreScope\n\
                        alice@example.com,,confirmed,2025-01-01T00:00:00Z,true\n\
                        bob@example.com,,confirmed,2025-02-02T00:00:00Z,true\n";
        assert_eq!(migrated, expected);
    }

    #[test]
    fn second_run_is_idempotent() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let legacy = root.join(".moss/data/subscribers.csv");
        write(
            &legacy,
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\n",
        );

        // First run migrates.
        migrate_legacy_paths(root).unwrap();
        let migrated_path = root.join(".moss/data/email/subscribers.csv");
        let after_first = std::fs::read_to_string(&migrated_path).unwrap();

        // Second run is a no-op.
        migrate_legacy_paths(root).unwrap();
        let after_second = std::fs::read_to_string(&migrated_path).unwrap();
        assert_eq!(after_first, after_second, "second run must not modify the migrated CSV");
        assert!(legacy.exists(), "legacy CSV stays on the second run");

        // A tree with no files at all is left without any.
        let tmp2 = TempDir::new().unwrap();
        migrate_legacy_paths(tmp2.path()).unwrap();
        assert!(
            !tmp2.path().join(".moss/data/email/subscribers.csv").exists(),
            "no-op on empty tree must not create files"
        );
    }

    #[test]
    fn a_list_deleted_after_the_migration_is_not_rebuilt() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        write(
            &root.join(".moss/data/subscribers.csv"),
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\n",
        );
        migrate_legacy_paths(root).unwrap();
        let list = root.join(".moss/data/email/subscribers.csv");
        std::fs::remove_file(&list).unwrap();

        migrate_legacy_paths(root).unwrap();
        assert!(!list.exists(), "the legacy file must not refill a list the person deleted");
    }

    #[test]
    fn the_list_migrates_when_a_publish_made_the_email_folder_first() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        write(
            &root.join(".moss/data/subscribers.csv"),
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\n",
        );
        write(&root.join(".moss/data/email/events.jsonl"), "{}\n");

        migrate_legacy_paths(root).unwrap();
        let list = std::fs::read_to_string(root.join(".moss/data/email/subscribers.csv"))
            .expect("the legacy list is migrated");
        assert!(list.contains("alice@example.com"));
    }

    #[test]
    fn a_list_already_there_is_not_overwritten() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        write(
            &root.join(".moss/data/subscribers.csv"),
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\n",
        );
        let list = root.join(".moss/data/email/subscribers.csv");
        let current = "email,scope,status,subscribedAt,legacyPreScope\n\
                       carol@example.com,,confirmed,2026-01-01T00:00:00Z,false\n";
        write(&list, current);

        migrate_legacy_paths(root).unwrap();
        assert_eq!(std::fs::read_to_string(&list).unwrap(), current);
    }

    const LEGACY: &str = "email,subscribed_at\nrevoked@example.invalid,2025-01-01\n";

    #[test]
    fn reopening_an_unmarked_list_seals_it_before_a_later_deletion() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let data = root.join(".moss/data");
        let list = data.join("email/subscribers.csv");
        write(&data.join("subscribers.csv"), LEGACY);
        let empty = "email,scope,status,subscribedAt,legacyPreScope\n";
        write(&list, empty);
        migrate_legacy_paths(root).unwrap();
        assert_eq!(std::fs::read_to_string(&list).unwrap(), empty);
        std::fs::remove_file(&list).unwrap();
        for _ in 0..2 {
            migrate_legacy_paths(root).unwrap();
            assert!(!list.exists());
        }
    }

    #[test]
    fn an_empty_current_list_is_sealed_before_a_delayed_or_unreadable_source_returns() {
        for unreadable in [false, true] {
            let tmp = TempDir::new().unwrap();
            let data = tmp.path().join(".moss/data");
            let list = data.join("email/subscribers.csv");
            let source = data.join("subscribers.csv");
            write(&list, "");
            if unreadable {
                std::fs::write(&source, [0xff]).unwrap();
            }
            migrate_legacy_paths(tmp.path()).unwrap();
            assert_eq!(std::fs::metadata(&list).unwrap().len(), 0);
            std::fs::remove_file(&list).unwrap();
            write(&source, LEGACY);
            migrate_legacy_paths(tmp.path()).unwrap();
            assert!(!list.exists());
        }
    }

    #[test]
    fn only_an_interrupted_import_warns_and_neither_marker_allows_recopy() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        let source = data.join("subscribers.csv");
        let mark = data.join("email").join(MIGRATED_MARK);
        write(&source, LEGACY);
        for text in [PENDING, "earlier completed marker", MARK_TEXT] {
            write(&mark, text);
            let result = migrate_legacy_paths(tmp.path());
            if text == PENDING {
                let warning = result.unwrap_err().to_string();
                assert!(warning.contains("consent") && !warning.contains('@'));
            } else {
                result.unwrap();
            }
            assert!(!data.join("email/subscribers.csv").exists());
            assert_eq!(std::fs::read_to_string(&source).unwrap(), LEGACY);
            assert_eq!(std::fs::read_to_string(&mark).unwrap(), text);
        }
    }

    #[test]
    fn a_competing_opener_finished_the_claim_before_the_current_list_was_deleted() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        let dir = data.join("email");
        let target = dir.join("subscribers.csv");
        write(&data.join("subscribers.csv"), LEGACY);
        std::fs::create_dir(&dir).unwrap();
        let staged = stage(&dir, &upgrade_csv(LEGACY).unwrap()).unwrap();
        write(&dir.join(MIGRATED_MARK), PENDING);
        write(&target, "current");
        migrate_legacy_paths(tmp.path()).unwrap();
        std::fs::remove_file(&target).unwrap();
        complete_claim(&dir, staged).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn a_source_changed_after_staging_is_never_installed() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        let dir = data.join("email");
        let source = data.join("subscribers.csv");
        write(&source, LEGACY);
        std::fs::create_dir(&dir).unwrap();
        let list = stage(&dir, &upgrade_csv(LEGACY).unwrap()).unwrap();
        write(&source, "email,subscribed_at\n");
        assert!(commit(&dir, list, &source, LEGACY).is_err());
        assert!(migrate_legacy_paths(tmp.path()).is_err());
        assert!(!dir.join("subscribers.csv").exists());
    }

    #[test]
    fn a_pending_marker_with_a_current_list_finishes_without_recopy() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join(".moss/data/email");
        let list = dir.join("subscribers.csv");
        write(&dir.join(MIGRATED_MARK), PENDING);
        write(&list, "current");
        migrate_legacy_paths(tmp.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "current");
        std::fs::remove_file(&list).unwrap();
        migrate_legacy_paths(tmp.path()).unwrap();
        assert!(!list.exists());
    }

    #[test]
    fn losing_the_staged_copy_leaves_an_actionable_marker() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        let dir = data.join("email");
        write(&data.join("subscribers.csv"), LEGACY);
        std::fs::create_dir(&dir).unwrap();
        let list = stage(&dir, &upgrade_csv(LEGACY).unwrap()).unwrap();
        std::fs::remove_file(list.path()).unwrap();
        assert!(commit(&dir, list, &data.join("subscribers.csv"), LEGACY).is_err());
        let warning = migrate_legacy_paths(tmp.path()).unwrap_err().to_string();
        assert!(warning.contains("consent"));
        assert!(!dir.join("subscribers.csv").exists());
    }

    #[test]
    fn a_failed_marker_or_another_writer_blocks_the_staged_copy() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path();
        let mark = dir.join(MIGRATED_MARK);
        let list = dir.join("subscribers.csv");
        let source = dir.join("legacy.csv");
        write(&source, LEGACY);
        let pending = || stage(dir, &upgrade_csv(LEGACY).unwrap()).unwrap();
        std::fs::create_dir(&mark).unwrap();
        let _ = commit(dir, pending(), &source, LEGACY);
        assert!(!list.exists());
        std::fs::remove_dir(&mark).unwrap();
        let first = pending();
        let second = pending();
        write(&list, "newer data");
        commit(dir, first, &source, LEGACY).unwrap();
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "newer data");
        std::fs::remove_file(&list).unwrap();
        commit(dir, second, &source, LEGACY).unwrap();
        assert!(!list.exists());
    }

    #[test]
    fn a_different_schema_cannot_grant_confirmation() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        write(&data.join("subscribers.csv"), "email,status\nrevoked@example.invalid,unsubscribed\n");
        assert!(migrate_legacy_paths(tmp.path()).is_err());
        assert!(!data.join("email").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_email_directory_is_left_alone() {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join(".moss/data");
        write(&data.join("subscribers.csv"), LEGACY);
        let elsewhere = TempDir::new().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), data.join("email")).unwrap();
        migrate_legacy_paths(tmp.path()).unwrap();
        assert_eq!(elsewhere.path().read_dir().unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_list_defers_the_migration() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        write(
            &root.join(".moss/data/subscribers.csv"),
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\n",
        );
        let list = root.join(".moss/data/email/subscribers.csv");
        let current = "email,scope,status,subscribedAt,legacyPreScope\n";
        write(&list, current);
        std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o000)).unwrap();

        migrate_legacy_paths(root).unwrap();
        std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(std::fs::read_to_string(&list).unwrap(), current);
        assert!(!root.join(".moss/data/email").join(MIGRATED_MARK).exists());
    }

    #[test]
    fn leaves_the_old_buttondown_record() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let cache = root.join(".moss/build.nosync/cache/email-syndicated.json");
        write(&cache, "{\"sent\":[\"post-1\",\"post-2\"]}");

        migrate_legacy_paths(root).unwrap();
        assert!(cache.exists(), "the old buttondown record stays in the folder");
    }
}
