//! Migration runner for legacy email-channel paths.
//!
//! The legacy layout stored subscribers at `.moss/data/subscribers.csv` (two
//! columns: `email,subscribed_at`) and tracked Buttondown syndication state at
//! `.moss/build.nosync/cache/email-syndicated.json`. The current layout lives
//! under `.moss/data/email/` with an extended subscriber schema
//! (`email,scope,status,subscribedAt,legacyPreScope`) and no Buttondown
//! syndication tracking.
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
//! it does is email: it renames a CSV, rewrites a header row and deletes a
//! stale cache file. It never reads the email config and never sends
//! anything.
//!
//! The migration only touches files that exist; a brand-new project with no
//! legacy data and no Buttondown cache returns `Ok(())` without doing
//! anything.

use anyhow::Result;
use std::path::Path;

/// Migrate legacy email-channel paths under `project_root` to the current
/// layout.
///
/// - Moves `.moss/data/subscribers.csv` to
///   `.moss/data/email/subscribers.csv`, expanding the header from
///   `email,subscribed_at` to `email,scope,status,subscribedAt,legacyPreScope`
///   and backfilling `scope = ""` (empty — these rows pre-date the scope
///   wire format), `status = "confirmed"`, and `legacyPreScope = true` for
///   each existing row. The new column header is camelCase to match the
///   `Subscriber` serde wire shape (and seta's `/subscribers` payload).
///   The resolver falls through these legacy rows to every scope-tagged
///   send so existing readers don't go silent during the migration window.
/// - Deletes `.moss/build.nosync/cache/email-syndicated.json` (legacy Buttondown
///   syndication tracking) if it exists.
///
/// Idempotent. If the target CSV already exists the legacy CSV is left
/// untouched (the operator may have hand-edited the new file); if neither
/// exists the function is a no-op.
pub fn migrate_legacy_paths(project_root: &Path) -> Result<()> {
    use crate::build::cloud_readiness::read_input_if_present;

    let legacy_csv = project_root.join(".moss/data/subscribers.csv");
    let target_csv = project_root.join(".moss/data/email/subscribers.csv");

    // `exists()` is the wrong question for both of these, and it is the
    // erase-vs-merge shape. Both files live in the synced
    // vault, so an evicted one answers `false` on pre-Sonoma macOS. On the
    // TARGET that is subscriber loss: a false "no target yet" re-runs a
    // migration that already ran, overwriting the live list — which by then
    // holds everyone who subscribed since — with one rebuilt from the stale
    // legacy file, and then deletes the legacy file too. Proven-absent is the
    // only answer that may proceed; unreadable means wait for the next build,
    // which costs nothing because this runs on every one.
    //
    // Not unit-testable here, and worth saying so rather than faking it: the
    // failing case is `exists()` answering FALSE for a file that is present,
    // which only an evicted iCloud file does. A directory or a permissions
    // error — the usual stand-ins — answer `true`, so a test built on one
    // passes against the broken code too. The proof is `read_input_if_present`
    // itself, whose absent-vs-offline classification is tested where it lives
    // (`build::cloud_readiness`); what this file owes is to call it.
    let target = match read_input_if_present(&target_csv) {
        Ok(t) => t,
        Err(e) => {
            log::warn!(
                "email path migration deferred: {} is present but unreadable ({e}) —                  not rewriting it from the legacy file",
                target_csv.display()
            );
            return Ok(());
        }
    };
    let legacy = match read_input_if_present(&legacy_csv) {
        Ok(l) => l,
        Err(e) => {
            log::warn!(
                "email path migration deferred: {} is present but unreadable ({e})",
                legacy_csv.display()
            );
            return Ok(());
        }
    };

    if let (Some(legacy_text), None) = (legacy, target) {
        if let Some(parent) = target_csv.parent() {
            std::fs::create_dir_all(parent)?;
        }
        upgrade_csv(&legacy_text, &target_csv)?;
        // Only after the new file is on disk. A failed write above returns
        // early, so the legacy file is still the one copy of the data.
        std::fs::remove_file(&legacy_csv)?;
    }

    let buttondown_cache = project_root.join(".moss/build.nosync/cache/email-syndicated.json");
    if buttondown_cache.exists() {
        std::fs::remove_file(&buttondown_cache)?;
    }

    Ok(())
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
    std::fs::write(to, out)?;
    Ok(())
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

        // Legacy file is gone.
        assert!(!legacy.exists(), "legacy CSV should have been removed");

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
        assert!(!legacy.exists(), "legacy CSV must remain absent on second run");

        // Third run on a brand-new tree (no files at all) is also a no-op.
        let tmp2 = TempDir::new().unwrap();
        migrate_legacy_paths(tmp2.path()).unwrap();
        assert!(
            !tmp2.path().join(".moss/data/email/subscribers.csv").exists(),
            "no-op on empty tree must not create files"
        );
    }

    #[test]
    fn deletes_buttondown_syndication_cache() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let cache = root.join(".moss/build.nosync/cache/email-syndicated.json");
        write(&cache, "{\"sent\":[\"post-1\",\"post-2\"]}");

        migrate_legacy_paths(root).unwrap();
        assert!(!cache.exists(), "buttondown syndication cache should be deleted");

        // Second run on the (now-deleted) cache is a no-op.
        migrate_legacy_paths(root).unwrap();
        assert!(!cache.exists());
    }
}
