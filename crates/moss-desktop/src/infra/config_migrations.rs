//! Running a `.moss/` migration **against the disk** — chiefly `config.toml`.
//!
//! # What is here
//!
//! The transforms themselves are a pure function of a `toml::Table` and live
//! in `moss_build::config::migrations`, where moss-cli can reach them.
//! What stays here is every byte that reaches the user's disk: the
//! `.bak-v{n}` backup, the format-preserving save, and the steps (v4→v5,
//! v5→v6) that rewrite a *different*, non-TOML file, `.moss/.gitignore`.
//!
//! # Reading never writes
//!
//! Opening, building, previewing and deploying read the config migrated in
//! memory (`moss_build`'s `ConfigFile::parse`) and touch nothing. Saving is
//! [`persist_migration`], called only by a writer that is about to edit the
//! file because its author asked for a change. The version it records is
//! [`stamp_for_save`], not the newest number this moss knows, so a moss that
//! merely touched a site cannot lock out the releases the client still runs.
//!
//! The `.gitignore` steps are tied to that save, not to builds: the number it
//! records is the project's record of "which one-time fixups have already
//! run", and a fixup that runs twice is a fixup that undoes a user's later
//! edit. Run at every build, the v5→v6 prune would do exactly that.

use std::fs;
use std::path::Path;

/// The migration transforms, re-exported so existing call sites keep their
/// name. `CURRENT_VERSION` in particular is read from a dozen test fixtures
/// across `plugins/` and `build/`.
pub use moss_build::config::migrations::{migrate_to_current, stamp_for_save, CURRENT_VERSION};

/// Bring `raw` to the current shape; answers the version it declared before.
fn migrate(raw: &mut toml::Table) -> Result<u32, String> {
    let declared = moss_build::config::migrations::declared_version(raw);
    migrate_to_current(raw).map_err(|e| match e {
        moss_build::config::migrations::MigrationError::VersionAhead(found) => format!(
            "config schema_version {found} is newer than this app supports (up to {}). \
             This site was saved by a newer version of moss — nothing was changed on disk. \
             Update moss to build, preview, or publish it.",
            moss_build::config::migrations::CURRENT_VERSION,
        ),
        other => format!(
            "config migration failed: {other}. Nothing was migrated or written to disk — \
             migration runs entirely in memory before anything is saved."
        ),
    })?;
    Ok(declared)
}

/// Save the migrated shape of `.moss/config.toml` — the one place that does,
/// for a writer about to edit the file at its author's request. A no-op when
/// the file already carries the version a save would record.
///
/// **The save is a surgical edit, not a re-serialization.** `config.toml` is a
/// file the user hand-writes; regenerating it from the value tree drops their
/// comments, blank lines and key order, including any explanation the author
/// wrote beside a key. Everything a migration did not
/// deliberately change is written back byte-for-byte — see
/// `infra::toml_rewrite`.
pub fn persist_migration(project_path: &str) -> Result<(), String> {
    let config_path = Path::new(project_path).join(".moss").join("config.toml");
    // Absence has to be proven, not stat'd: a cloud-evicted config reports
    // `exists() == false` on macOS 12-13.
    if crate::domain::config::read_managed_toml(&config_path)?.is_none() {
        return Ok(());
    }
    crate::domain::config::edit_config(Path::new(project_path), |root| {
        let mut raw = root.clone();
        let declared = migrate(&mut raw)?;
        let stamp = stamp_for_save(declared, &raw);
        if declared >= stamp {
            return Ok(());
        }

        // The gitignore step, run before the version stamp lands. Ordered that way
        // on purpose: if the process dies between the two writes, the stamp is
        // still absent and this runs again — and running it again on a file it
        // already fixed does nothing. The reverse order could lose the fixup.
        if declared < GITIGNORE_REWRITE_VERSION {
            let moss_dir = Path::new(project_path).join(".moss");
            match migrate_gitignore(&moss_dir, declared) {
                Ok(GitignoreFix::Rewritten) => {
                    log::info!(target: "build", ".moss/.gitignore migrated: re-includable `dir/*` form, stale moss lines pruned");
                }
                Ok(GitignoreFix::Unchanged) => {}
                Err(reason) => {
                    log::warn!(target: "build", ".moss/.gitignore left alone: {reason}");
                }
            }
        }

        // The backup stays: it is the only artefact that survives a migration that
        // was *wrong* rather than merely lossy, and it costs a few hundred bytes,
        // once per shape change.
        fs::copy(&config_path, config_path.with_extension(format!("toml.bak-v{declared}")))
            .map_err(|e| format!("Failed to write config backup: {}", e))?;
        raw.insert("schema_version".to_string(), toml::Value::Integer(stamp as i64));
        *root = raw;
        Ok(())
    })
}

// ─── v4 → v5, v5 → v6: `.moss/.gitignore` fixups ─────────────────────────────

/// The schema version whose bump carries the `.gitignore` rewrite. Two bumps
/// have carried one so far — v5 rewrote `data/` to the re-includable `data/*`,
/// v6 prunes the `state.toml` and `deploy/` lines moss stopped emitting — and
/// one const covers both because the transform is idempotent and runs as a
/// whole: a pre-v5 file gets both fixups in one pass, a v5 file gets only the
/// prune (the rewrite finds nothing to do), and re-running on a fixed file
/// changes nothing.
const GITIGNORE_REWRITE_VERSION: u32 = 6;

/// What [`migrate_gitignore`] did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GitignoreFix {
    /// Nothing to do — already in the new form, or no such file.
    Unchanged,
    /// The file was backed up and rewritten.
    Rewritten,
}

/// Rewrite an existing `.moss/.gitignore` so a user can keep one file from an
/// otherwise-ignored directory in git.
///
/// **The idea.** `data/` and `data/*` ignore exactly the same *files*. They
/// differ in one respect: under `data/` git never descends into the directory,
/// and a file inside a directory git skipped can never be re-included — so
/// `!data/redirects.json` beneath a bare `data/` is silently dead. Under
/// `data/*` git descends, and the negation works. The rewrite therefore changes
/// nothing for a user who does not care, and unblocks the one who does.
///
/// **The mechanism.** For every [`MossPathRule`] flagged
/// `gitignore_negatable`, the line that excludes the whole directory is
/// rewritten **in place** to `dir/*`. In place, not appended: appending a
/// corrected line and leaving the stale one above it is the exact bug that
/// produced the files this migration exists to repair. A `!dir/` line — a
/// negation naming the *directory*, which git cannot act on once the rule is
/// `dir/*` — is dropped as inert; a negation naming a *file*
/// (`!data/redirects.json`) is the whole point and survives untouched, in
/// place. Non-negatable rules (`keys/`, `identity/`) are deliberately out of
/// scope: their bare `dir/` form is the one git cannot re-include through,
/// which is what a keystore needs.
///
/// Exclusion lines for rules moss no longer emits — [`STALE_MOSS_RULES`] — are
/// also dropped, so a vault's publish records and `state.toml` can reach git and
/// a fresh clone knows what is live.
///
/// **When it does not act.** Any line about a *negatable* directory that is
/// not one of the spellings [`moss_paths::excluded_dir`] parses means moss has
/// misread the file, so it returns `Err` with the offending line and writes
/// nothing. A file that is already correct, or absent, returns `Unchanged`
/// without writing a backup.
///
/// [`MossPathRule`]: moss_build::moss_paths::MossPathRule
/// [`moss_paths::excluded_dir`]: moss_build::moss_paths::excluded_dir
pub(crate) fn migrate_gitignore(moss_dir: &Path, pre_version: u32) -> Result<GitignoreFix, String> {
    let path = moss_dir.join(".gitignore");
    // Same read as `ensure_moss_gitignore`: this file lives in the synced
    // vault, and an evicted one reports NotFound on pre-Sonoma macOS. Treating
    // that as "absent" would be harmless here (we only rewrite what we read),
    // but a genuine read error must not be mistaken for "nothing to do".
    let existing = match crate::build::cloud_readiness::read_input_if_present(&path) {
        Ok(Some(existing)) => existing,
        Ok(None) => return Ok(GitignoreFix::Unchanged),
        Err(e) => return Err(format!("unreadable: {e}")),
    };

    let Some(rewritten) = rewrite_gitignore(&existing)? else {
        return Ok(GitignoreFix::Unchanged);
    };

    let backup = moss_dir.join(format!(".gitignore.bak-v{pre_version}"));
    fs::write(&backup, &existing)
        .map_err(|e| format!("failed to write {}: {e}", backup.display()))?;
    fs::write(&path, rewritten)
        .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok(GitignoreFix::Rewritten)
}

/// Rules moss itself once emitted into `.moss/.gitignore` and later stopped:
/// `state.toml` left when it became the record a cross-machine clone needs
/// (`domain::setup` tracks it deliberately), `deploy/` at v6 (an
/// ignored publish record means a re-cloned vault gets no resting change set
/// and no forwarding links). The v6 migration prunes them; only the exact
/// spellings [`moss_paths::excluded_dir`] recognizes go, so anything else
/// naming these paths is the user's and stays.
///
/// [`moss_paths::excluded_dir`]: moss_build::moss_paths::excluded_dir
const STALE_MOSS_RULES: &[&str] = &["state.toml", "deploy"];

/// The pure text transform. `Ok(None)` means "already correct, leave it".
fn rewrite_gitignore(content: &str) -> Result<Option<String>, String> {
    // `split('\n')`, not `lines()`: the trailing element carries whether the
    // file ended with a newline, so a rejoin is byte-exact for untouched files.
    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    let mut changed = false;
    for rule in moss_build::moss_paths::MOSS_PATH_RULES {
        if !(rule.gitignore && rule.gitignore_negatable) {
            continue;
        }
        let dir = rule.rel.strip_prefix(".moss/").unwrap_or(rule.rel).trim_end_matches('/');
        changed |= rewrite_one_rule(&mut lines, dir)?;
    }
    for stale in STALE_MOSS_RULES {
        changed |= prune_stale_rule(&mut lines, stale);
    }
    Ok(changed.then(|| lines.join("\n")))
}

/// Drop every exclusion line naming a rule moss no longer emits. Negations and
/// unrecognized spellings pass through `excluded_dir` as `None` and survive —
/// pruning is conservative where the `data/` rewrite is strict, because here a
/// line moss cannot read is simply not moss's line.
fn prune_stale_rule(lines: &mut Vec<String>, stale: &str) -> bool {
    let before = lines.len();
    lines.retain(|raw| {
        moss_build::moss_paths::excluded_dir(raw.trim_end_matches('\r')) != Some(stale)
    });
    lines.len() != before
}

/// Rewrite the lines governing one directory. Returns whether anything moved.
fn rewrite_one_rule(lines: &mut Vec<String>, dir: &str) -> Result<bool, String> {
    let canonical = format!("{dir}/*");

    // Pass 1 — read the whole file before touching any of it, so an
    // unrecognized line 9 cannot leave line 2 already rewritten.
    let mut has_exclusion = false;
    for raw in lines.iter() {
        let body = raw.trim_end_matches('\r').trim();
        if body.is_empty() || body.starts_with('#') || !mentions_dir(body, dir) {
            continue;
        }
        if body.starts_with('!') {
            // Every negation is either inert (dropped below) or a re-inclusion
            // we leave exactly where it is. Either way, nothing to misread.
            continue;
        }
        // The emitter's own parser (`pub(crate)` for exactly this): a second
        // one would drift, and this migration rewrites the user's bytes.
        if moss_build::moss_paths::excluded_dir(body) == Some(dir) {
            has_exclusion = true;
            continue;
        }
        return Err(format!("unrecognized `{dir}` rule {body:?}; nothing rewritten"));
    }
    // No rule for this directory at all: `ensure_moss_gitignore` will add the
    // right one. Migrating a file that never had the old shape is not our job.
    if !has_exclusion {
        return Ok(false);
    }

    // Pass 2 — rewrite in place.
    let mut changed = false;
    let mut seen_canonical = false;
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for raw in lines.iter() {
        let cr = if raw.ends_with('\r') { "\r" } else { "" };
        let body = raw.trim_end_matches('\r').trim();
        if body.is_empty() || body.starts_with('#') || !mentions_dir(body, dir) {
            out.push(raw.clone());
            continue;
        }
        if let Some(negated) = body.strip_prefix('!') {
            if is_bare_dir(negated.trim(), dir) {
                // `!data/` cannot re-include a directory. Under `data/*` it is
                // a no-op, so dropping it is behaviour-preserving — and it is
                // only here because a previous moss forced `data/` back.
                changed = true;
                continue;
            }
            out.push(raw.clone());
            continue;
        }
        // An exclusion of the whole directory (`data/`, `/data/`, `data/**`, …).
        if seen_canonical {
            // A second one is redundant with the first, and if a negation sits
            // between them it is the line that defeats it. Drop it.
            changed = true;
            continue;
        }
        seen_canonical = true;
        let line = format!("{canonical}{cr}");
        changed |= line != *raw;
        out.push(line);
    }
    if changed {
        *lines = out;
    }
    Ok(changed)
}

/// Whether a line is about `dir` at all — the scope within which an
/// unrecognized spelling is a reason to stop. `database/` is not.
fn mentions_dir(body: &str, dir: &str) -> bool {
    let s = body.strip_prefix('!').unwrap_or(body).trim();
    let s = s.strip_prefix('/').unwrap_or(s);
    let Some(rest) = s.strip_prefix(dir) else { return false };
    rest.is_empty() || rest.starts_with('/') || rest.starts_with(['*', '?', '['])
}

/// Whether a negation names the directory itself (`data`, `data/`, `/data/`)
/// rather than something inside it.
fn is_bare_dir(pattern: &str, dir: &str) -> bool {
    let p = pattern.trim();
    let p = p.strip_prefix('/').unwrap_or(p);
    p.trim_end_matches('/') == dir
}

#[cfg(test)]
#[path = "config_migrations_tests.rs"]
mod tests;
