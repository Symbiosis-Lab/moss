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
//! `migrate_legacy_paths()` runs from `HostStore::run_vault_migrations`, which
//! is the one point both the GUI and `moss build` pass through, so a site is
//! upgraded in place whoever opens it. It is idempotent — a second invocation
//! is a no-op.
//!
//! It lives in `infra/` rather than beside the email channel because nothing
//! it does is email: it copies a CSV into the new layout with a new header
//! row. It never reads the email config and never sends anything.
//!
//! It removes nothing. In a folder shared between computers a removal reaches
//! all of them, and one that has not updated still reads the old files.

use anyhow::Result;
use std::path::Path;

/// Written once the legacy list has been copied, and never removed by moss.
/// It outlives the list, so a list the person later deletes is not rebuilt
/// from the legacy file, which would subscribe again everyone who has left
/// since. The `.moss/data/email/` folder cannot stand in for it: the build
/// writes other files there first.
const MIGRATED_MARK: &str = "legacy-subscribers-migrated";
const MARK_TEXT: &str = "moss copied .moss/data/subscribers.csv into subscribers.csv here once, and will not copy it again.\n";

/// Migrate legacy email-channel paths under `project_root` to the current
/// layout.
///
/// - Copies `.moss/data/subscribers.csv` to
///   `.moss/data/email/subscribers.csv`, expanding the header from
///   `email,subscribed_at` to `email,scope,status,subscribedAt,legacyPreScope`
///   and backfilling `scope = ""` (empty — these rows pre-date the scope
///   wire format), `status = "confirmed"`, and `legacyPreScope = true` for
///   each existing row. The new column header is camelCase to match the
///   `Subscriber` serde wire shape (and seta's `/subscribers` payload).
///   The resolver falls through these legacy rows to every scope-tagged
///   send so existing readers don't go silent during the migration window.
pub fn migrate_legacy_paths(project_root: &Path) -> Result<()> {
    let email_dir = project_root.join(".moss/data/email");
    let target_csv = email_dir.join("subscribers.csv");
    let mark = email_dir.join(MIGRATED_MARK);
    for done in [&target_csv, &mark] {
        if read_or_defer(done) != Some(None) {
            return Ok(());
        }
    }
    let Some(Some(legacy_text)) = read_or_defer(&project_root.join(".moss/data/subscribers.csv")) else {
        return Ok(());
    };
    upgrade_csv(&legacy_text, &target_csv)?;
    crate::infra::atomic_write::write_atomic(&mark, MARK_TEXT).map_err(anyhow::Error::msg)
}

/// The file's text, `Some(None)` when it is proven absent, or `None` when it
/// is present but unreadable. An evicted file is unreadable, not absent, so
/// the migration waits for a later run rather than write over a list.
fn read_or_defer(path: &Path) -> Option<Option<String>> {
    crate::build::cloud_readiness::read_input_if_present(path)
        .inspect_err(|e| {
            log::warn!("email path migration deferred: {} is present but unreadable ({e})", path.display())
        })
        .ok()
}

/// Rewrite legacy two-column CSV text (`email,subscribed_at`) into the
/// five-column form (`email,scope,status,subscribedAt,legacyPreScope`) to
/// `to`, backfilling missing columns. The `subscribedAt` column matches the
/// serde-renamed field on `Subscriber`, so `csv::Reader::deserialize`
/// accepts it directly. `legacyPreScope = true` marks the row so the
/// audience resolver can fall through to every scope-tagged send.
fn upgrade_csv(content: &str, to: &Path) -> Result<()> {
    let mut out = String::from("email,scope,status,subscribedAt,legacyPreScope\n");
    for (i, line) in content.lines().enumerate() {
        if i == 0 {
            // legacy header — discard, we wrote our own above
            continue;
        }
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 2 {
            // malformed / empty — skip silently rather than abort the migration
            continue;
        }
        out.push_str(&format!(
            "{},,confirmed,{},true\n",
            parts[0], parts[1]
        ));
    }
    crate::infra::atomic_write::write_atomic(to, out).map_err(anyhow::Error::msg)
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
        // The legacy on-disk header (written by newsletter.rs) was
        // `email,subscribed_at`. The upgrade function discards the legacy
        // header line and writes its own (`email,scope,status,subscribedAt,legacyPreScope`),
        // so the exact column name in the legacy file doesn't matter — but
        // we use the historically-accurate one here.
        write(
            &legacy,
            "email,subscribed_at\nalice@example.com,2025-01-01T00:00:00Z\nbob@example.com,2025-02-02T00:00:00Z\n",
        );

        migrate_legacy_paths(root).unwrap();

        // A computer that has not updated still reads it.
        assert!(legacy.exists(), "legacy CSV stays in the folder");

        // New file exists with extended header + backfilled rows.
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
