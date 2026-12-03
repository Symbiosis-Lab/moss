//! Remediation: removing moss's own data from an accidental root — delete a
//! pristine `.moss`, set aside anything else — without ever destroying an
//! identity.

use std::path::{Path, PathBuf};

/// How an accidental root was repaired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemediationOutcome {
    /// The `.moss` was pristine — deleted outright.
    Deleted,
    /// Something irreplaceable was inside — set aside, recoverable.
    RenamedTo(PathBuf),
    /// The root is a published site; its `.moss` was left as it was.
    KeptPublished,
}

/// Is this root's `.moss` safe to delete outright?
///
/// A WHITELIST, not a blacklist: pristine means every top-level entry of
/// `.moss/` is something moss can regenerate or something provably untouched.
/// Anything unrecognized — a future version's directory, the user's own file,
/// a `deploy/` full of publish records — makes the whole dir non-pristine, so
/// new state is rename-safe by default rather than delete-safe by omission.
///
/// Every error path answers NOT pristine: an unreadable `.moss/` is never
/// "safe to delete", it is "moss cannot tell" — the recoverable rename.
pub(crate) fn moss_dir_is_pristine(root: &Path) -> bool {
    let moss = root.join(".moss");
    let entries = match std::fs::read_dir(&moss) {
        Ok(entries) => entries,
        Err(_) => return false,
    };
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { return false };
        let entry_pristine = match name {
            // Legacy pre-generations output root, plus OS/tool artifacts —
            // neither is in moss_paths' table (moss no longer writes them),
            // but a leftover is still inert.
            "site" | ".gitignore" | ".DS_Store" => true,
            // Regenerable output and the content-addressed store, whatever
            // they hold: derived from moss_paths::MOSS_PATH_RULES's
            // CloudPolicy rather than hardcoded, so a future rename (like
            // `build` -> `build.nosync`) can't turn a pristine `.moss` into a
            // false "dirty".
            _ if is_regenerable_top_level_entry(name) => true,
            // The user's (or a publish's) to fill — untouched means empty.
            "theme" | "plugins" | "data" | "assets" | "identity" | "keys" | "agents" => {
                dir_is_empty(&entry.path())
            }
            "config.toml" => file_is_blank(&entry.path()),
            // Bookkeeping is regenerable; a recorded publish half is not.
            "state.toml" => state_records_no_publish(root),
            // `deploy/` exists once a publish wrote records there, and an
            // entry this list has never heard of is not moss's to delete.
            _ => false,
        };
        if !entry_pristine {
            return false;
        }
    }
    true
}

/// Is `name` a top-level `.moss/` entry that `moss_paths::rule_for` marks
/// regenerable (anything but `CloudPolicy::Synced`)?
///
/// Reads the canonical lookup instead of a second hardcoded name list, so the
/// two can't drift apart when a directory is renamed (`build` -> `build.nosync`).
fn is_regenerable_top_level_entry(name: &str) -> bool {
    moss_build::moss_paths::rule_for(&format!(".moss/{name}"))
        .is_some_and(|rule| rule.cloud != moss_build::moss_paths::CloudPolicy::Synced)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The regenerable-lookup half of the "whatever it holds" whitelist must
    /// stay exactly `build.nosync` and `cache` — the two top-level names
    /// `moss_paths::MOSS_PATH_RULES` currently marks non-`Synced`. Paired
    /// with the literal arm's `"site" | ".gitignore" | ".DS_Store"` (not
    /// table-derived: moss no longer writes any of the three), the full
    /// content-independent set is exactly five names. A future rename or a
    /// new regenerable row changes this test before it can silently widen
    /// what `remediate_accidental_root` deletes outright.
    #[test]
    fn is_regenerable_top_level_entry_matches_exactly_the_split_output_dirs() {
        for name in ["build.nosync", "cache"] {
            assert!(is_regenerable_top_level_entry(name), "{name} must be regenerable");
        }
        for name in [
            "theme", "plugins", "data", "assets", "identity", "keys", "agents", "deploy",
            "history", "config.toml", "state.toml", "site", ".gitignore", ".DS_Store", "build",
            "foo",
        ] {
            assert!(!is_regenerable_top_level_entry(name), "{name} must NOT be regenerable");
        }
    }
}

/// Empty means provably empty; a read failure (permissions, or a FILE where a
/// directory was expected) is "cannot tell", which is not pristine.
fn dir_is_empty(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => false,
    }
}

fn file_is_blank(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => text.trim().is_empty(),
        Err(_) => false,
    }
}

/// A `state.toml` is pristine only when it neither names a publish target
/// nor holds any target's record. `publish_target()` composes from the
/// derived selector (`[hooks] deploy` + `site_id`) — so a hooks-selected-
/// but-never-published folder reads as non-pristine, which fails toward
/// rename, the safe direction. The raw state is checked too, not just the
/// flat view: a record filed under an inactive slot — or a legacy record
/// that no longer names one — is still proof a publish happened.
fn state_records_no_publish(root: &Path) -> bool {
    let project = root.to_string_lossy();
    let Ok(cfg) = crate::domain::config::get_domain_config(&project) else { return false };
    let Ok(state) = crate::build::site_config::read_deployment_state(&project) else {
        return false;
    };
    cfg.publish_target().is_none() && !state.records_publish_evidence()
}

/// Remove moss's data from an accidental root: delete a pristine `.moss`,
/// otherwise rename it to `.moss.removed-<yyyymmdd>` (never destructive of
/// identity). Either way,
/// `VaultRoot::find_containing` immediately stops resolving descendants to
/// this folder, which is the repair that matters.
///
/// Rename-FIRST, always: the un-vaulting itself is one atomic `rename(2)`.
/// The pristine verdict is taken before any mutation, and the delete (when
/// pristine) runs on the already-renamed dir — so a crash or a failed
/// `remove_dir_all` (evicted cloud entries, permissions) can never leave a
/// half-deleted `.moss` that still marks the folder as a vault; the worst
/// case is a fully recoverable `.moss.removed-*` left behind.
///
/// A root whose state records a publish is never touched: its `.moss` is the
/// site's identity on every machine the folder syncs to, so setting it aside
/// takes the site down everywhere. State that cannot be read counts as a
/// publish.
pub fn remediate_accidental_root(root: &Path) -> Result<RemediationOutcome, String> {
    let moss = root.join(".moss");
    if !moss.is_dir() {
        return Err(format!("no .moss directory at {}", root.display()));
    }
    if !state_records_no_publish(root) {
        return Ok(RemediationOutcome::KeptPublished);
    }
    let pristine = moss_dir_is_pristine(root);
    let stamp = chrono::Local::now().format("%Y%m%d");
    let mut target = root.join(format!(".moss.removed-{stamp}"));
    let mut n = 1;
    while target.exists() {
        target = root.join(format!(".moss.removed-{stamp}-{n}"));
        n += 1;
    }
    std::fs::rename(&moss, &target).map_err(|e| {
        format!("failed to set aside {} as {}: {e}", moss.display(), target.display())
    })?;
    if pristine {
        if let Err(e) = std::fs::remove_dir_all(&target) {
            // Un-vaulted either way; report what is actually on disk.
            log::warn!(
                "[nested_site_guard] pristine .moss renamed but not deleted ({e}); \
                 leaving {}",
                crate::types::runtime::redact_home_dir(&target.to_string_lossy()),
            );
            return Ok(RemediationOutcome::RenamedTo(target));
        }
        return Ok(RemediationOutcome::Deleted);
    }
    Ok(RemediationOutcome::RenamedTo(target))
}
