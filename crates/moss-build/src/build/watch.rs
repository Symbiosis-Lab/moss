//! What a file change means: the decisions behind a live-development rebuild.
//!
//! This module answers one question — *should this batch of file-system events
//! rebuild the site, and did the rebuild change anything the preview must
//! reload?* It owns the predicates, the content-hash gate, rename pairing and
//! the output diff. It runs no watcher and holds no window: the debouncer, the
//! rebuild lock and every piece of managed state live in
//! [`crate::build_shell::watch`], which calls everything here and decides
//! nothing itself. The two files are one feature; read them together.
//!
//! The split is why this half names no tauri — it travels to `moss-build`,
//! and the other half cannot.
//!
//! ## The debouncer delays; it does not enforce a quiet period
//!
//! `notify-debouncer-full` stamps each raw event with its own arrival time
//! (`push_event`) and releases it `DEBOUNCE_MS` later, draining a path's queue
//! only up to the first event still too young (`debounced_events`). Nothing
//! resets. So it merges what lands inside one drain (tick = `timeout/4`) and
//! preserves the spacing of everything else: two events 300ms apart are two
//! rebuilds 300ms apart, and raising `DEBOUNCE_MS` only delays both. Measured
//! against 0.3.2 at a 250ms timeout: two writes 40ms apart gave two batches
//! 63ms apart; 80ms apart gave 126ms. Coalescing past one drain happens
//! downstream, in the worker's capacity-1 slot.
//!
//! The loop lives inside [`notify_debouncer_full::new_debouncer`]; our wrapper
//! forwards its batched callback onto `trigger_rebuild_with_lock`.
//!
//! ## Rename pairing (PATTERN 6 — INODE+FILE-ID PAIRING)
//!
//! Adopted from `notify-debouncer-full` (canonical inode-pair implementation)
//! and Spacedrive `crates/fs-watcher/src/platform/macos.rs`. The debouncer
//! stitches the platform-specific rename pair —
//!
//! - macOS: `Modify(Name(From))` + `Modify(Name(To))` (FSEvents)
//! - Linux: `Modify(Name(From))` + `Modify(Name(To))` (inotify cookie)
//! - Windows: `Modify(Name(From))` + `Modify(Name(To))`
//!   (`FILE_ACTION_RENAMED_OLD_NAME` + `_NEW_NAME`)
//!
//! — into a single `Modify(Name(Both))` event with `paths = [from, to]`,
//! using inode/file-id matching. This is the unified path for both in-app
//! and external (Finder/CLI/git) renames, replacing the previous
//! `RebuildState.pending_renames` queue.
//!
//! ## Rebuild Coordination
//!
//! When the debounce timer fires, `trigger_rebuild_with_lock()` ensures:
//! - No concurrent rebuilds (would cause "Directory not empty" errors)
//! - At most one pending rebuild queued
//! - A rebuild tells the preview what changed when it shows the render, and
//!   again from its seal tail for what the background wrote after
//!
//! ## Features
//! - Async file watching with tokio integration
//! - A fixed `DEBOUNCE_MS` per-event delay via `notify-debouncer-full` (not a quiet period)
//! - Cross-platform rename pair stitching (inode/file-id pairing)
//! - Rebuild locking to prevent concurrent directory operations
//! - Smart diff detection for efficient browser refresh

use crate::types::{content::SiteHashes, events::FileChangeEvent};
use notify::event::{ModifyKind, RenameMode};
use notify::EventKind;
use notify_debouncer_full::DebouncedEvent;
use std::path::{Path, PathBuf};

use crate::build::stat::FileStat;
use crate::build::types::SourceMetadata;

pub mod drift;
pub mod scope;
pub use scope::{
    any_path_passes_filter, any_path_watchable, path_is_watchable, path_passes_filter,
};
pub use scope::should_watch_moss_file;

use super::BuildTrigger;


/// Classify an actionable debounced batch.
///
/// `Structural` if ANY event in the batch changes which files exist — a
/// mixed batch (e.g. one content edit + one new file) cannot be salvaged as
/// `ContentOnly` by dropping the structural event, because the rebuild still
/// has to account for it. Paths are the same `path_passes_filter`-eligible
/// set the trigger log already computes; `Full` (no paths) should not occur
/// here since the caller already checked `actionable` is non-empty, but is the
/// safe fallback if a future caller passes an empty slice.
///
/// `baseline` reads the last build's manifest, when there is one; it is asked
/// only for a batch that creates, removes or renames something.
pub fn classify_trigger(root: &Path, events: &[&DebouncedEvent], baseline: impl FnOnce() -> Option<SiteHashes>) -> BuildTrigger {
    let mut paths = Vec::new();
    let mut structural = false;
    let mut baseline = Some(baseline);
    let mut known: Option<Option<SiteHashes>> = None;
    for ev in events {
        if names_files(ev) {
            let known = known.get_or_insert_with(|| baseline.take().and_then(|read| read()));
            structural |= reshapes_tree(root, ev, known.as_ref());
        }
        paths.extend(ev.paths.iter().filter(|p| path_passes_filter(root, p)).cloned());
    }
    if paths.is_empty() {
        BuildTrigger::Full
    } else if structural {
        BuildTrigger::Structural(paths)
    } else {
        BuildTrigger::ContentOnly(paths)
    }
}

/// A create, remove or rename changes which files exist, unless every watched
/// path it names is a source the last build knew and is still a file now. An
/// editor's atomic save (a temp file renamed over the page) reaches the
/// watcher as a rename or a create of that page, and macOS keeps reporting a
/// path's earlier create on later plain writes to it.
fn reshapes_tree(root: &Path, ev: &DebouncedEvent, baseline: Option<&SiteHashes>) -> bool {
    let Some(baseline) = baseline else { return true };
    !ev.paths.iter().filter(|p| path_passes_filter(root, p)).all(|p| {
        p.is_file() && path_to_relative_key(root, p).is_some_and(|key| baseline.sources.contains_key(&key))
    })
}

fn names_files(ev: &DebouncedEvent) -> bool {
    matches!(ev.kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)))
}

/// Pull `(from_rel, to_rel)` source-relative pairs out of stitched rename
/// events for downstream resolution to `(old_output, new_output)` pairs in
/// `FileChangeEvent.moved_output_paths`.
///
/// PATTERN 6 — INODE+FILE-ID PAIRING via notify-debouncer-full
///
/// The debouncer emits a stitched rename as
/// `EventKind::Modify(ModifyKind::Name(RenameMode::Both))` with `paths =
/// [from, to]`. Events without exactly two paths are skipped — that shape
/// is the crate's contract for a confirmed pair.
pub fn extract_rename_pairs(
    events: &[&DebouncedEvent],
    folder_path: &str,
) -> Vec<(String, String)> {
    let folder = Path::new(folder_path);
    events
        .iter()
        .filter_map(|e| {
            if !matches!(
                e.kind,
                EventKind::Modify(ModifyKind::Name(RenameMode::Both))
            ) {
                return None;
            }
            if e.paths.len() != 2 {
                return None;
            }
            let from = path_to_relative_key(folder, &e.paths[0])?;
            let to = path_to_relative_key(folder, &e.paths[1])?;
            Some((from, to))
        })
        .collect()
}



// A source map can change without changing a single published byte.
fn changed_preview_files<'a>(current: &'a SiteHashes, previous: &'a SiteHashes) -> impl Iterator<Item = &'a String> {
    current.files.iter().filter_map(move |(path, hash)| {
        let changed = previous.files.get(path) != Some(hash)
            || previous.preview_pages.get(path) != current.preview_pages.get(path);
        (changed && !crate::build::served_path::ServedPath::is_search_asset(path)).then_some(path)
    })
}

/// Compare old and new site hashes to produce a `FileChangeEvent` for the frontend.
///
/// Returns `None` if there are no meaningful changes (suppresses refresh).
/// Returns `Some(event)` with the appropriate fields populated when changes exist.
///
/// This handles three categories of change:
/// - **Changed**: files present in both old and new with different hashes
/// - **New**: files present in new but not in old (e.g., after folder rename creates new paths)
/// - **Deleted**: files present in old but not in new (e.g., old paths after folder rename)
///
/// Without checking new/deleted files, folder renames would be treated as "no changes"
/// and the preview would never refresh, leaving the browser on a now-404 URL.
fn compute_rebuild_event(
    new_hashes: &SiteHashes,
    previous_hashes: &SiteHashes,
) -> Option<FileChangeEvent> {
    // Pagefind is excluded from all three diffs. Its shards are
    // content-addressed (`zh-hant_b02cc96.pf_index`), so a re-index renames
    // every file it touches and the diff reads it as a bulk create + delete —
    // 85 entries between two consecutive riverbend generations, none of them a
    // change to anything the open page renders. The search UI lazy-loads the
    // bundle at query time, so a stale index in an already-open tab costs at
    // most one stale result set until the next navigation; forcing a refresh
    // (and, when the morph declines, a full reload with a flash) to avoid that
    // is the worse trade. This is the PREVIEW-REFRESH decision only — the
    // manifest and the deploy diff still carry `_moss/pagefind/**` in full,
    // which is required (see `feeds/search_lane.rs`: an exemption there
    // would have the deploy read the bundle as removed and delete it live).
    let is_search = crate::build::served_path::ServedPath::is_search_asset;
    let changed_output_files: Vec<String> = changed_preview_files(new_hashes, previous_hashes).cloned().collect();
    let deleted_files: Vec<String> = new_hashes
        .get_deleted_files(previous_hashes)
        .into_iter()
        .filter(|p| !is_search(p))
        .collect();
    let new_files: Vec<String> = new_hashes
        .get_new_files(previous_hashes)
        .into_iter()
        .filter(|p| !is_search(p))
        .collect();

    let has_changes = !changed_output_files.is_empty()
        || !deleted_files.is_empty()
        || !new_files.is_empty();

    // [diag] preview-wait: this is the output diff vs the baseline content-stash.
    // If a new article's output was already folded into the baseline (by the
    // initial import build's re-scan), all counts are 0 → has_changes=false →
    // the refresh is SUPPRESSED even though the page is correct on disk. This log
    // shows whether the article reached the diff or was already in the baseline.
    log::info!(
        "[diag] preview-wait: output diff vs baseline — changed={} new={} deleted={} → {}",
        changed_output_files.len(),
        new_files.len(),
        deleted_files.len(),
        if has_changes { "REFRESH" } else { "SUPPRESS (no output changes)" }
    );

    if !has_changes {
        return None;
    }

    let mut event = FileChangeEvent::new();
    event.set_changed_output_files(changed_output_files);
    if !deleted_files.is_empty() {
        event.deleted_paths = Some(deleted_files);
    }
    Some(event)
}

/// Look up the output path that a markdown source file produced.
///
/// Primary: consult `hashes.source_to_output` — populated during the HTML
/// write phase from each `ParsedDocument.source_path → ParsedDocument.url_path`,
/// so this is the canonical mapping. Covers slug normalization
/// (`Hello World.md → hello-world/index.html`), language-suffix stripping
/// (`hello.zh.md → hello/index.html`), frontmatter `url:` overrides,
/// translation-home promotion via page_map, and duplicate-slug
/// dedup-with-suffix.
///
/// Fallback, only for a manifest whose `source_to_output` is empty (written
/// by moss versions before this field existed): try the two stem-based forms
/// `{stem}/index.html` and `{stem}.html` against `hashes.files`. This
/// heuristic only catches sources whose stem already matches the slug
/// (lowercase-kebab ASCII with no overrides), but provides a graceful
/// degradation until the next build heals the manifest. A manifest that has
/// the map never guesses: `files` can still list the output of a page that no
/// longer exists until the generation is sealed, so a guess could name a page
/// that is gone.
///
/// Returns `None` for non-`.md` sources, synthetic pages without a
/// `source_path`, or sources whose output isn't in this manifest at all.
fn find_output_for_source(source: &str, hashes: &SiteHashes) -> Option<String> {
    if let Some(out) = hashes.source_to_output.get(source) {
        return Some(out.clone());
    }
    if !hashes.source_to_output.is_empty() {
        return None;
    }
    if !moss_core::source_edit::policy::is_page_path(std::path::Path::new(source)) { return None; }
    let (stem, _) = source.rsplit_once('.')?;
    let pretty = format!("{}/index.html", stem);
    if hashes.files.contains_key(&pretty) {
        return Some(pretty);
    }
    let flat = format!("{}.html", stem);
    if hashes.files.contains_key(&flat) {
        return Some(flat);
    }
    None
}

/// Which source files this rebuild saw appear, disappear, or change in place.
/// Also the fallback for changes missed by watcher batches. Paths are project-root-
/// relative, the keys of `SiteHashes.source_to_output` / `sources`.
struct SourceChanges {
    creates: Vec<String>,
    deletes: Vec<String>,
    modified: Vec<String>,
}

/// Diff `previous_hashes.source_to_output` against `new_hashes.source_to_output`
/// to find which source files appeared (creates) and disappeared (deletes)
/// this rebuild, with rename pairs deduped from both sides; and the page
/// sources' byte hashes to find which changed in place (modified).
///
/// **Why dedup against `rename_pairs`:** a renamed file naturally appears as
/// "old path disappeared, new path appeared" in the per-key diff. The watcher's
/// inode pairing (via `notify-debouncer-full`) already identified the rename;
/// emitting it ALSO as a delete + create would force the EntryRegistry to
/// retire the EntryId (on the spurious delete) and mint a new one (on the
/// spurious create), losing identity across rename. The dedup keeps each
/// FS change in exactly one of the source-domain fields.
///
/// Order of preference: rename > create > delete. A pair in `rename_pairs`
/// occupies its source AND target paths uniquely.
///
/// **Modified is [`is_reload_tracked_source_key`]'s domain: pages, plus the
/// small closed set of vault-config/theme sources** (`.moss/config.toml`,
/// `.moss/places.toml`, `.moss/theme/style.css`, `.moss/theme/script.js`).
/// Those hashes are the
/// bytes this build read, or carried forward because it provably did not need
/// to; every other `sources` entry — images, and any other css/toml/yaml/json
/// the generic passthrough walk happens to hash — is refreshed by the
/// background asset walk AFTER this snapshot is taken, so including one would
/// surface a rebuild late.
fn compute_source_change_set(
    new_hashes: &SiteHashes,
    previous_hashes: &SiteHashes,
    rename_pairs: &[(String, String)],
) -> SourceChanges {
    let renamed_old: std::collections::HashSet<&str> =
        rename_pairs.iter().map(|(o, _)| o.as_str()).collect();
    let renamed_new: std::collections::HashSet<&str> =
        rename_pairs.iter().map(|(_, n)| n.as_str()).collect();

    let mut creates: Vec<String> = new_hashes
        .source_to_output
        .keys()
        .filter(|src| !previous_hashes.source_to_output.contains_key(src.as_str()))
        .filter(|src| !renamed_new.contains(src.as_str()))
        .cloned()
        .collect();
    creates.sort();

    let mut deletes: Vec<String> = previous_hashes
        .source_to_output
        .keys()
        .filter(|src| !new_hashes.source_to_output.contains_key(src.as_str()))
        .filter(|src| !renamed_old.contains(src.as_str()))
        .cloned()
        .collect();
    deletes.sort();

    // A page deleted in an earlier rebuild keeps its hash in the source cache,
    // so one recreated (or renamed onto) under the same name reads as moved:
    // it is a create or a rename, and already named there.
    let mut modified: Vec<String> = new_hashes
        .sources
        .iter()
        .filter(|(src, meta)| {
            crate::build::manifest::is_reload_tracked_source_key(src)
                && previous_hashes.sources.get(src.as_str()).is_some_and(|prev| prev.hash != meta.hash)
                && creates.binary_search(src).is_err()
                && !renamed_new.contains(src.as_str())
        })
        .map(|(src, _)| src.clone())
        .collect();
    modified.sort();

    SourceChanges { creates, deletes, modified }
}

/// A pair is stale when a markdown side is unknown to its manifest: the old side
/// to the previous one, or the new side to the new one. A side is unknown when
/// it is in neither the manifest's page map (`source_to_output`) nor its source
/// hashes, because a file that owns no output, such as a footer, is recorded
/// only in the source hashes and its rename must still be reported. A manifest
/// with an empty page map is a legacy one and makes no side stale.
fn pair_is_stale(old_src: &str, new_src: &str, new_hashes: &SiteHashes, previous_hashes: &SiteHashes) -> bool {
    use crate::build::manifest::is_page_source_key;
    let unknown = |src: &str, h: &SiteHashes| {
        !h.source_to_output.is_empty()
            && is_page_source_key(src)
            && !h.source_to_output.contains_key(src)
            && !h.sources.contains_key(src)
    };
    unknown(old_src, previous_hashes) || unknown(new_src, new_hashes)
}

/// Renames the watcher could not pair, recognised by identity: a page the
/// previous build served that is gone, and a page this build serves that is new,
/// carrying the same inode AND the same content hash. The inode alone is not
/// enough — Linux filesystems hand a freed inode number to the next new file —
/// and a rename that also changed the text stays a delete plus a create, which
/// is safe. Only a match unique on both sides pairs. Off unix no inode is
/// recorded, so nothing pairs there.
fn identity_pairs(
    new_hashes: &SiteHashes,
    previous_hashes: &SiteHashes,
    already: &[(String, String)],
) -> Vec<(String, String)> {
    let identity = |h: &SiteHashes, src: &str| {
        h.sources.get(src).and_then(|m| Some((m.stat.inode?, m.hash.clone())))
    };
    let paired_old: std::collections::HashSet<&str> = already.iter().map(|(o, _)| o.as_str()).collect();
    let paired_new: std::collections::HashSet<&str> = already.iter().map(|(_, n)| n.as_str()).collect();
    let mut gone: std::collections::HashMap<(u64, String), Vec<&String>> = std::collections::HashMap::new();
    for src in previous_hashes.source_to_output.keys() {
        if new_hashes.source_to_output.contains_key(src) || paired_old.contains(src.as_str()) {
            continue;
        }
        if let Some(id) = identity(previous_hashes, src) {
            gone.entry(id).or_default().push(src);
        }
    }
    let mut appeared: std::collections::HashMap<(u64, String), Vec<&String>> = std::collections::HashMap::new();
    for src in new_hashes.source_to_output.keys() {
        if previous_hashes.source_to_output.contains_key(src) || paired_new.contains(src.as_str()) {
            continue;
        }
        if let Some(id) = identity(new_hashes, src) {
            appeared.entry(id).or_default().push(src);
        }
    }
    let mut pairs: Vec<(String, String)> = gone
        .iter()
        .filter_map(|(id, olds)| match (olds.as_slice(), appeared.get(id).map(Vec::as_slice)) {
            ([old], Some([new])) => Some(((*old).clone(), (*new).clone())),
            _ => None,
        })
        .collect();
    pairs.sort();
    pairs
}

/// Compose a `FileChangeEvent` from the output-hash diff plus the watcher's
/// stitched rename pairs. Wraps [`compute_rebuild_event`] with these
/// behaviors:
///
/// PATTERN 6 — INODE+FILE-ID PAIRING via notify-debouncer-full
///
/// 1. For each `(old_source_path, new_source_path)` pair from the watcher's
///    stitched rename events, looks up the OLD output path in
///    `previous_hashes` and the NEW output path in `new_hashes`. Emits
///    `(old_output, new_output)` pairs in `moved_output_paths` so they match
///    the iframe's `currentPath` (which is itself an output path after
///    `extractPathFromUrl` normalization).
/// 2. Additionally pairs **source-stable URL changes** by walking
///    `previous_hashes.source_to_output` and looking up each source in
///    `new_hashes.source_to_output`. When a source key is present in both
///    manifests with different output paths, the source filename didn't
///    change but its slug did — e.g., the user removed frontmatter `title:`
///    so the slug falls back from title-derived to filename-derived. These
///    pairs are merged into `moved_output_paths` so the frontend takes the
///    `update-url` branch instead of redirecting home. Note: this pass
///    consults the manifest's `source_to_output` map directly, so legacy
///    manifests written before that field existed get no slug-change
///    protection until the next build heals — same graceful-degradation
///    posture as `find_output_for_source`'s fallback path.
/// 3. Removes the looked-up old output paths from `deleted_paths`. The
///    frontend's deletion-priority check (preview-actions.ts:54-71) would
///    otherwise direct-match the old output path and redirect home,
///    shadowing the rename signal.
///
/// A pair that cannot resolve to both an old and a new output path (the source
/// produces no output, such as an asset rename or a footer) still counts as a
/// rename: it only contributes nothing to `moved_output_paths`, and is reported
/// in `source_renames`.
///
/// A pair is first dropped as stale when a markdown side is known to neither
/// the page map nor the source hashes of its manifest (see [`pair_is_stale`]).
pub fn build_rebuild_event_with_renames(
    new_hashes: &SiteHashes,
    previous_hashes: &SiteHashes,
    rename_pairs: &[(String, String)],
) -> Option<FileChangeEvent> {
    let mut rename_pairs: Vec<(String, String)> = rename_pairs
        .iter()
        .filter(|(old_src, new_src)| !pair_is_stale(old_src, new_src, new_hashes, previous_hashes))
        .cloned()
        .collect();
    let by_identity = identity_pairs(new_hashes, previous_hashes, &rename_pairs);
    rename_pairs.extend(by_identity);
    let rename_pairs = rename_pairs.as_slice();

    // Resolve each source-domain pair to output-domain paths via the manifest.
    // A pair that can't resolve to BOTH old and new outputs adds nothing here;
    // it is still reported as a source rename below.
    let mut output_pairs: Vec<(String, String)> = rename_pairs
        .iter()
        .filter_map(|(old_src, new_src)| {
            let old_out = find_output_for_source(old_src, previous_hashes)?;
            let new_out = find_output_for_source(new_src, new_hashes)?;
            Some((old_out, new_out))
        })
        .collect();

    // Pair source-stable URL changes (same source filename, different output URL).
    // When the user edits data the slug rule reads — e.g., removes frontmatter
    // `title:` so slug falls back from title-derived to filename-derived — the
    // source filename is unchanged but its output URL moves. The frontend's
    // deletion-priority check (preview-actions.ts:54-71) would otherwise see the
    // old output in deleted_paths and redirect to home, snapping the editor and
    // file tree to the home page via the preview→editor sync. Pairing them as
    // renames lets the frontend take the update-url branch and preserves context.
    let existing_old_outs: std::collections::HashSet<String> = output_pairs
        .iter()
        .map(|(o, _)| o.clone())
        .collect();
    for (source, old_out) in &previous_hashes.source_to_output {
        if let Some(new_out) = new_hashes.source_to_output.get(source) {
            if new_out != old_out && !existing_old_outs.contains(old_out) {
                output_pairs.push((old_out.clone(), new_out.clone()));
            }
        }
    }

    // Source-domain change set, computed from the in-memory `source_to_output`
    // map — which is cleared and re-populated every build, so it reflects THIS
    // build's renders. This is the race-free deletion signal: a page not
    // rendered this build is absent from `new.source_to_output` even though its
    // OUTPUT may still linger in `new.files` (carry-forward from the previous
    // manifest, not pruned until `seal`), which is why the `files`-set
    // `get_deleted_files` diff inside `compute_rebuild_event` cannot see a
    // deletion under the in-memory-hash path. Computed before the diff so its
    // mapped output deletions are merged into `deleted_paths` *before* the
    // rename-suppression pass below.
    let SourceChanges { creates, deletes, modified } =
        compute_source_change_set(new_hashes, previous_hashes, rename_pairs);

    // Map source-domain deletions to OUTPUT-domain paths via the PREVIOUS
    // manifest (which still holds the deleted page's source→output mapping) so
    // they reach `deleted_paths` and the frontend redirects the preview home.
    let mapped_deletes: Vec<String> = deletes
        .iter()
        .filter_map(|src| find_output_for_source(src, previous_hashes))
        .collect();

    let mut event = compute_rebuild_event(new_hashes, previous_hashes);

    if !mapped_deletes.is_empty() {
        let mut e = event.unwrap_or_else(FileChangeEvent::new);
        let dp = e.deleted_paths.get_or_insert_with(Vec::new);
        for d in mapped_deletes {
            if !dp.contains(&d) {
                dp.push(d);
            }
        }
        event = Some(e);
    }

    if !output_pairs.is_empty() {
        let mut e = event.unwrap_or_else(FileChangeEvent::new);

        // Suppress the matched old output paths from deleted_paths so the
        // frontend's deletion-priority check doesn't shadow the rename.
        if let Some(deleted) = e.deleted_paths.as_mut() {
            let suppress: std::collections::HashSet<&str> =
                output_pairs.iter().map(|(o, _)| o.as_str()).collect();
            deleted.retain(|d| !suppress.contains(d.as_str()));
            if deleted.is_empty() {
                e.deleted_paths = None;
            }
        }

        e.moved_output_paths = Some(output_pairs);
        event = Some(e);
    }

    // Source-domain fields: surface the per-source changes that
    // compute_rebuild_event/output_pairs collapse to output-domain. The file
    // registry consumes creates/deletes/renames; the editor reloads an open
    // file named in `modified_paths`. A modification alone emits even when no
    // output changed — the editor needs it when the preview has nothing to do.
    let source_changes_present = !creates.is_empty()
        || !deletes.is_empty()
        || !modified.is_empty()
        || !rename_pairs.is_empty();

    if source_changes_present {
        let mut e = event.unwrap_or_else(FileChangeEvent::new);
        let non_empty = |v: Vec<String>| (!v.is_empty()).then_some(v);
        e.source_creates = non_empty(creates);
        e.source_deletes = non_empty(deletes);
        e.modified_paths = non_empty(modified);
        if !rename_pairs.is_empty() {
            e.source_renames = Some(rename_pairs.to_vec());
        }
        event = Some(e);
    }

    event
}

/// The port a build tells the preview on, and the renames its watch batch saw.
pub(crate) struct RefreshRequest {
    pub(crate) rename_pairs: Vec<(String, String)>,
    pub(crate) events: crate::build::ProgressSink,
}

/// What a build needs to tell the preview, at the moment it shows its render,
/// what that render changed: the output the preview showed before it, the
/// renames its batch saw, and the port the preview listens on.
///
/// Made right after the build takes the folder lock, while the stash still
/// holds the render on screen. Prior art for carrying a version in memory
/// rather than re-reading a file a background task rewrites: Vite HMR's
/// per-module timestamps <https://vite.dev/guide/api-hmr> and webpack's
/// `currentHash`/`lastHash` <https://webpack.js.org/concepts/hot-module-replacement/>.
pub(crate) struct RefreshPlan {
    baseline: Baseline,
    asked: RefreshRequest,
}

/// The output the preview showed before this build.
enum Baseline {
    /// The stash of the render on screen. Preferred over `hashes.json`, which
    /// a detached seal task writes during the next build, so the file can
    /// already hold this build's hashes and read the edited page as unchanged.
    Shown(SiteHashes),
    /// No render stashed in this process: the build's own read of `hashes.json`.
    Disk,
    /// No staging dir: an outside process removed the output, so every file
    /// is new to the preview.
    Gone,
}

/// What `RefreshPlan::announce` reads as `on_stage`: the file is in `stage_dir`
/// and this build did not find it stale.
pub(crate) fn still_served<'a>(stage_dir: &'a std::path::Path, stale: &'a std::collections::HashSet<String>) -> impl Fn(&str) -> bool + 'a {
    move |key| !stale.contains(key) && stage_dir.join(key).exists()
}

impl RefreshPlan {
    pub(crate) fn before_build(folder_path: &str, paths: &crate::moss_paths::MossPaths, asked: RefreshRequest) -> Self {
        let baseline = match crate::system::build_records::records().content_hashes(folder_path) {
            Some(stash) => Baseline::Shown(stash),
            None if paths.staging_dir().exists() => Baseline::Disk,
            None => Baseline::Gone,
        };
        Self { baseline, asked }
    }

    /// Send `FileChanged` for `render`: what changed against the baseline
    /// (`on_disk` is the build's read of `hashes.json`), with its output list
    /// cut to the keys `written` says are already in staging. A key whose
    /// bytes the background writes later is the seal tail's to announce, and
    /// one still `on_stage` is still served, so it is not named deleted.
    /// `on_stage` must leave out a page this build found stale: with no sweep
    /// licensed it stays in staging though it is dead, and only this show can
    /// say so ([`still_served`]).
    /// Sends nothing when nothing is left to say. Returns whether the preview
    /// reloads: a save that renders identically still sends its source change.
    pub(crate) fn announce(&self, new_hashes: &SiteHashes, on_disk: &SiteHashes, written: impl Fn(&str) -> bool, on_stage: impl Fn(&str) -> bool, render: u64, restored: Option<String>) -> bool {
        let nothing = SiteHashes::default();
        let (baseline, from) = match &self.baseline {
            Baseline::Shown(stash) => (stash, "the shown render"),
            Baseline::Disk => (on_disk, "hashes.json"),
            Baseline::Gone => (&nothing, "nothing (no staging dir)"),
        };
        let mut event = build_rebuild_event_with_renames(new_hashes, baseline, &self.asked.rename_pairs)
            .unwrap_or_else(FileChangeEvent::new);
        let mut files = event.changed_output_files.take().unwrap_or_default();
        if let Some(page) = restored.filter(|key| !files.contains(key)) { files.push(page); }
        files.retain(|key| written(key));
        event.set_changed_output_files(files);
        event.deleted_paths = event.deleted_paths.take().map(|keys| keys.into_iter().filter(|key| !on_stage(key)).collect::<Vec<_>>()).filter(|keys| !keys.is_empty());
        if event.is_empty() {
            log::info!("Rebuild shown with no output changes against {from} (suppressing refresh)");
            return false;
        }
        event.render_seq = Some(render);
        let reloads = event.changes_output();
        self.asked.events.report(&crate::build::progress::PipelineEvent::FileChanged(event));
        reloads
    }
}

/// The keys a render's seal tail announces: what changed since the last
/// sealed build and since the show (`late` says which keys were written or
/// rewritten after the show, every key for a render the show did not
/// announce), plus the pages the repair rewrote under the preview. Diffing
/// against the last seal rather than the show keeps the late bytes of a
/// render whose own tail left to a newer one. Search shards are left out, as
/// in the show's diff (see `compute_rebuild_event`). A first build (`previous`
/// empty) leaves out the image and video outputs too, which `AssetsSettled`
/// swaps in place: naming them would reload the page just opened.
pub(crate) fn changed_after_show(
    sealed: &SiteHashes,
    previous: &SiteHashes,
    late: impl Fn(&str) -> bool,
    mut rewritten: Vec<String>,
) -> Vec<String> {
    let first = previous.files.is_empty();
    let swapped = |key: &String| first && (sealed.image_outputs.contains(key) || sealed.video_outputs.contains(key));
    rewritten.extend(changed_preview_files(sealed, previous).filter(|key| !swapped(key) && late(key)).cloned());
    rewritten.sort();
    rewritten.dedup();
    rewritten
}

// ---------------------------------------------------------------------------
// Content-hash gate: suppress watcher events when the files they reference are
// byte-identical to the prior build's source manifest. Breaks the runaway
// rebuild loop induced by cloud-sync providers (Dropbox, iCloud) that re-emit
// metadata events for files moss just read.
// ---------------------------------------------------------------------------

/// Outcome of comparing a watcher event's file against the stored source manifest.
#[derive(Debug, PartialEq)]
pub(crate) enum SourceCheck {
    /// Fast path (size+mtime match) or slow path (content hash matches) — suppress.
    Unchanged,
    /// File's current bytes differ from the manifest — rebuild.
    Changed,
    /// File does not exist OR metadata/read/hash I/O failed — caller treats as rebuild (fail open).
    Unknown,
}

/// Compare a file on disk against its previous `SourceMetadata`.
///
/// 1. If size differs → `Changed` (short-circuit; avoid hashing huge files).
/// 2. If the recorded stat still vouches for the file
///    ([`FileStat::vouches_for`]) → `Unchanged` (fast path). With no capture
///    clock here, that takes a non-zero sub-second mtime on BOTH sides that
///    agrees: a missing mtime anywhere, a manifest with only whole-second
///    precision, or an exact-zero reading falls through to hashing — a
///    whole-second match cannot rule out a same-size rewrite in the same
///    second, and a size-only match must never suppress.
/// 3. Otherwise → read and hash; compare to `meta.hash`.
///    - Hash match → `Unchanged`.
///    - Hash mismatch → `Changed`.
/// 4. Any I/O error while reading metadata or bytes → `Unknown` (fail open).
#[cfg(test)]
pub(crate) fn source_metadata_matches(meta: &SourceMetadata, fs_path: &Path) -> SourceCheck {
    source_metadata_matches_at(meta, fs_path, None)
}

/// [`source_metadata_matches`] against the manifest's capture clock,
/// [`SiteHashes::captured_at`](crate::types::content::SiteHashes::captured_at):
/// the racy-write window ([`mtime_is_racy`](crate::build::stat::mtime_is_racy)) arms, and an exact-zero sub-second
/// mtime comfortably older than the capture can fast-path (see
/// [`FileStat::vouches_for`]). The window only ever routes to the hash tier —
/// it can never suppress, so a false positive costs one hash and self-absorbs.
pub(crate) fn source_metadata_matches_at(
    meta: &SourceMetadata,
    fs_path: &Path,
    captured_at: Option<u64>,
) -> SourceCheck {
    let md = match std::fs::metadata(fs_path) {
        Ok(m) => m,
        Err(_) => return SourceCheck::Unknown,
    };
    match source_metadata_verdict(meta, &md, fs_path, captured_at) {
        SourceVerdict::Changed => SourceCheck::Changed,
        SourceVerdict::Unchanged { .. } => SourceCheck::Unchanged,
        SourceVerdict::Unknown => SourceCheck::Unknown,
    }
}

/// [`SourceCheck`], plus what the hash tier learned when it had to run.
///
/// `Unchanged { refreshed: Some(_) }` means the bytes provably match but the
/// stat record does not — a provider re-materialization (evict → identical
/// re-download) rewrites ctime and inode without changing content. Callers
/// that hold the baseline (the sweep) write the refreshed record back so the
/// hash is paid ONCE; without the write-back every subsequent pass re-hashes
/// the same file forever, because no build ever runs to absorb the new
/// identity into the manifest.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SourceVerdict {
    Changed,
    Unchanged {
        /// The stat record to store so the next look fast-paths. `None` when
        /// the fast path already matched (nothing to absorb).
        refreshed: Option<SourceMetadata>,
    },
    Unknown,
}

/// The verdict core, over a caller-supplied stat. The three-tier compare
/// itself: size, then the stat record ([`FileStat::vouches_for`]: mtime to the
/// sub-second, ctime/inode disagreement, racy-write window), then hash. Every
/// way the stat tier declines only routes to the hash tier — it can never
/// suppress, so a false positive costs one hash and, via `refreshed`, absorbs
/// itself.
///
/// Taking `md` as a parameter is what lets the sweep reuse the stat its walk
/// already paid for instead of stat'ing every file a second time per pass.
pub(crate) fn source_metadata_verdict(
    meta: &SourceMetadata,
    md: &std::fs::Metadata,
    fs_path: &Path,
    captured_at: Option<u64>,
) -> SourceVerdict {
    // Size differs: content definitely changed. Don't hash (file may be huge).
    if md.len() != meta.stat.size {
        return SourceVerdict::Changed;
    }

    // The racy window on top of the shared rule, for a real sub-second mtime
    // too. Records are stat'd before their bytes are read, so an equal stamp
    // is the same write wherever the sub-second field is as fine as it looks;
    // some filesystems store it coarser but non-zero (exFAT in 10ms steps,
    // NTFS over SMB in 100ns), where two writes in one step read the same.
    // The window sends an mtime near the capture to the hash tier, which
    // catches such a pair when the read was close to the capture.
    let current = FileStat::of(md);
    if meta.vouches_for(&current, captured_at) {
        return SourceVerdict::Unchanged { refreshed: None };
    }

    // No trustworthy mtime match: hash to disambiguate.
    use sha2::{Digest, Sha256};
    let bytes = match std::fs::read(fs_path) {
        Ok(b) => b,
        Err(_) => return SourceVerdict::Unknown,
    };
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let computed = format!("{:x}", hasher.finalize());

    if computed == meta.hash {
        SourceVerdict::Unchanged { refreshed: Some(SourceMetadata::from_stat(meta.hash.clone(), current)) }
    } else {
        SourceVerdict::Changed
    }
}

/// Normalize an absolute event path into the forward-slash, folder-relative key
/// used by `SiteHashes.sources`.
///
/// Returns `None` if the path is not under `folder`. On macOS, `notify` may
/// report `/private/var/...` while `folder` was opened as `/var/...` (symlink);
/// we `canonicalize` both sides before comparing to avoid false negatives.
///
/// A path that no longer exists (a rename's old name, a deletion, a cloud
/// placeholder's real name, a file in a renamed folder) is canonicalized
/// through its nearest existing ancestor, with the missing tail joined back as
/// written. A path stays raw only when no ancestor exists. If a raw path then
/// mismatches the folder's prefix, we return `None` and the gate fails open —
/// `Remove` events never reach this function today (`should_gate_modify_event`
/// filters them), but keep the behavior in mind if the gate's scope is widened.
pub fn path_to_relative_key(folder: &Path, abs: &Path) -> Option<String> {
    let folder_canon = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let abs_canon = canonical_through_missing(abs);
    relative_key(abs_canon.strip_prefix(&folder_canon).ok()?)
}

/// The manifest key of a path already relative to the folder: plain names
/// only, forward slashes, composed Unicode. A caller whose path is its own
/// walk under the folder, through no link, needs no realpath first.
pub(crate) fn relative_key(rel: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        use std::path::Component;
        match comp {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    Some(crate::build::scan::path_collision::logical_path(parts.join("/")))
}

/// `abs` canonicalized as far as it exists: the nearest existing ancestor,
/// canonicalized, with the missing tail joined back. Without it a folder
/// reached through a symlink never strips from a path that is gone.
fn canonical_through_missing(abs: &Path) -> std::path::PathBuf {
    let mut tail = Vec::new();
    let mut existing = abs;
    loop {
        if let Ok(canon) = std::fs::canonicalize(existing) {
            return tail.iter().rev().fold(canon, |path, name| path.join(name));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name);
                existing = parent;
            }
            _ => return abs.to_path_buf(),
        }
    }
}

/// Decide whether a watcher event with the given paths should trigger a rebuild.
///
/// Consults `SiteHashes.sources` from `baseline` when given — the caller's
/// race-free in-memory stash of the LAST build's hashes — falling back to the on-disk manifest
/// only when no stash exists (first rebuild after launch, CLI/headless).
/// The disk file is written by a DETACHED seal task minutes after the build
/// renders, so during that tail it still describes the build BEFORE last:
/// an edit-then-undo lands the file back on the stale manifest's bytes, the
/// disk-based gate calls it `Unchanged`, and the revert never renders. Same
/// race [`RefreshPlan`] closes for the refresh diff; this closes it
/// for the gate.
///
/// Returns `true` (caller must proceed with rebuild) if any of:
///   - the manifest is missing/corrupt (first build, or write-crash),
///   - any path is not in the manifest (new file, or outside the asset pipeline),
///     unless it is definitely absent too, as a moved page's old name is,
///   - any path's current bytes differ from the stored `SourceMetadata`,
///   - any I/O error or path-outside-folder issue (fail open).
///
/// Returns `false` (suppress) only when every path mapped to an `Unchanged`
/// manifest entry. Callers MUST only consult this for `Modify` events — see
/// `should_gate_modify_event`. `Create`/`Remove` must always trigger a rebuild
/// because the manifest cannot represent a file that didn't exist last build.
pub fn should_rebuild_for_paths(
    folder_path: &str,
    event_paths: &[PathBuf],
    baseline: Option<&SiteHashes>,
) -> bool {
    let folder = Path::new(folder_path);
    let loaded;
    let hashes = match baseline {
        Some(h) => h,
        None => {
            loaded = super::pipeline::load_previous_hashes(folder_path);
            &loaded
        }
    };
    // load_previous_hashes returns SiteHashes::default() on missing/corrupt
    // manifest. That default has an empty `sources` map, so the first path
    // lookup below returns None and we fail open — correct behavior.

    for abs in event_paths {
        let rel = match path_to_relative_key(folder, abs) {
            Some(r) => r,
            None => return true, // outside folder or non-normal component → fail open
        };
        let meta = match hashes.source_metadata_for(&rel) {
            Some(m) => m,
            // Not built and definitely gone, as a moved page's old name is.
            None if abs.symlink_metadata().is_err_and(|e| crate::build::icloud::is_definitely_absent(abs, &e)) => continue,
            None => return true, // unknown to manifest → fail open
        };
        // Only a metadata-only event brings a non-page path here (see
        // `pump_gate`), and its record may describe the build before last, so
        // it is never hashed against: only the untouched inode suppresses.
        if !crate::build::scan::classify::is_page_path(abs) {
            if metadata_untouched(meta, abs, hashes.captured_at) {
                continue;
            }
            return true;
        }
        match source_metadata_matches_at(meta, abs, hashes.captured_at) {
            SourceCheck::Unchanged => continue,
            SourceCheck::Changed | SourceCheck::Unknown => return true,
        }
    }
    false
}

/// Whether `abs` is still the inode and write `meta` recorded, by stat alone.
fn metadata_untouched(meta: &SourceMetadata, abs: &Path, captured_at: Option<u64>) -> bool {
    let Ok(md) = std::fs::metadata(abs) else { return false };
    !crate::build::stat::mtime_is_racy(meta.stat.mtime, captured_at)
        && meta.stat.same_inode_and_write(&FileStat::of(&md), captured_at)
}

/// Whether the platform watcher told us it lost events and we must re-scan.
pub fn watcher_lost_events(events: &[DebouncedEvent]) -> bool {
    events.iter().any(|ev| ev.need_rescan())
}

/// Decide whether a notify event should kick off a rebuild.
///
/// Most metadata events (permissions, ownership, extended attrs) are filtered
/// to avoid iCloud Drive sync noise. WriteTime is kept because editors like
/// Obsidian use atomic saves (write temp → rename), which macOS FSEvents may
/// report as metadata-only on iCloud paths. The `Metadata(Any)` branch is the
/// permissive catch-all for atomic-save variants we cannot enumerate.
///
/// However, `Metadata(Any)` on a **directory** is the iCloud materialization
/// signal: when iCloud downloads an evicted file inside a folder, FSEvents
/// emits a directory metadata event. Reacting to those triggers a rebuild,
/// which reads more files, which materializes more files, which fires more
/// directory metadata events — a self-sustaining loop. The directory case is
/// safe to drop because folder add/remove/rename arrive as separate event
/// kinds (`Create`, `Remove`, `Modify(Name)`), not as `Metadata(Any)`.
pub fn should_recompile_for_event(
    kind: notify::EventKind,
    paths: &[std::path::PathBuf],
) -> bool {
    should_recompile_for_event_with(kind, paths, |p| p.is_dir())
}

/// Same as `should_recompile_for_event` but with the directory check injected.
/// Pure function — no I/O — so the directory rule can be exercised in tests
/// without touching the filesystem.
pub(crate) fn should_recompile_for_event_with(
    kind: notify::EventKind,
    paths: &[std::path::PathBuf],
    is_dir: impl Fn(&std::path::Path) -> bool,
) -> bool {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    match kind {
        EventKind::Create(_) | EventKind::Remove(_) => true,
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::WriteTime)) => true,
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)) => {
            // Suppress only if every referenced path is a directory.
            // Mixed batches (file + dir) keep the file's signal. Empty path
            // lists fall through as accept — preserves the prior behavior
            // when notify reports a kind without a path.
            paths.is_empty() || !paths.iter().all(|p| is_dir(p))
        }
        EventKind::Modify(ModifyKind::Metadata(_)) => false,
        EventKind::Modify(_) => true,
        _ => false,
    }
}

/// Whether the content-hash gate should be consulted for this event kind.
///
/// Only `Modify` events are gate-eligible. `Create` and `Remove` must always
/// trigger a rebuild because the source manifest cannot represent a file that
/// didn't exist during the prior build.
pub(crate) fn should_gate_modify_event(kind: notify::EventKind) -> bool {
    matches!(kind, notify::EventKind::Modify(_))
}

/// What the pump may decide about one event WITHOUT touching file contents.
///
/// The pump … never touches the disk — the content-hash gate's stat+SHA-256
/// moves to the build worker: the event loop applies only the cheap
/// verdicts here; the hash tier (`should_rebuild_for_paths`) runs at the
/// worker's admission, where a wedged read costs one parked build instead of
/// the whole event loop.
#[derive(Debug, PartialEq)]
pub enum PumpGate {
    /// Drop the event on the pump — every path is a root agent-instruction
    /// file, which the scan skips and which moss itself writes. The watcher's
    /// whole per-event verdict (`ops::watch::event_gate`) also answers it for
    /// an event its filters drop.
    Suppress,
    /// Rebuild unconditionally — the event kind is one the hash gate can
    /// never vouch for (`Create`/`Remove`), or a file it does not gate.
    Proceed,
    /// Gate-eligible `Modify`: enqueue, and let the worker run the
    /// stat+SHA-256 check (`should_rebuild_for_paths`) at admission.
    DeferHashCheck,
}

/// The pump's half of the old `evaluate_gate`: everything that needs no file
/// I/O. The hash half stays [`should_rebuild_for_paths`], now called by the
/// rebuild worker at admission with the paths this verdict deferred.
///
/// (`is_root_agent_config` canonicalizes, but only after a pure file-NAME
/// match, so the common event costs the pump nothing.)
pub fn pump_gate(kind: notify::EventKind, folder_path: &str, paths: &[PathBuf]) -> PumpGate {
    // See `classify::is_root_agent_config`.
    let root = Path::new(folder_path);
    use crate::build::scan::classify::is_root_agent_config;
    if !paths.is_empty() && paths.iter().all(|p| is_root_agent_config(root, p)) {
        return PumpGate::Suppress;
    }
    if !should_gate_modify_event(kind) {
        return PumpGate::Proceed;
    }
    // Only markdown source metadata is final when `run_pipeline` records the
    // in-memory gate baseline. Passthrough and media files are copied by the
    // background coordinator after that stash, so their entries can still
    // describe the previous build. Gating one of those modifies can therefore
    // discard an edit or undo while staging serves different bytes.
    // A bare inode-metadata change is the exception: cloud providers set flags
    // on files they have just synced, and admission lets one through only when
    // the inode and its write are the ones last recorded, never on a hash.
    let all_markdown = paths.iter().all(|path| crate::build::scan::classify::is_page_path(path));
    let metadata_only = matches!(kind, EventKind::Modify(ModifyKind::Metadata(notify::event::MetadataKind::Any)));
    if paths.is_empty() || !(all_markdown || metadata_only) {
        return PumpGate::Proceed;
    }
    PumpGate::DeferHashCheck
}

// ── SourceAssetChanged helpers ─────────────────────────────────────────────

/// Image extensions whose changes should notify the editor via `SourceAssetChanged`.
pub const IMAGE_EXTENSIONS: &[&str] = &[
    // Kept aligned with the editor's image MIME map (asset_resolver::mime_for_path):
    // every extension that maps to `image/*` there must notify the editor here.
    "jpg", "jpeg", "png", "gif", "webp", "svg", "avif", "bmp", "heic", "heif", "tiff", "tif",
    "ico",
];

/// The project-relative keys of the files whose bytes one watcher event says
/// changed: a create, a write, and the destination of an atomic-save rename
/// (a rename reported per path, as FSEvents does, counts too). A rename's
/// source, a removal and a metadata change other than a write time are not
/// changes of content; moss's own output and anything outside the watch scope
/// are left out.
pub(crate) fn changed_source_keys(root: &Path, kind: EventKind, paths: &[PathBuf]) -> Vec<String> {
    use notify::event::MetadataKind;
    let paths = match kind {
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => return Vec::new(),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if paths.len() == 2 => &paths[1..],
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => return Vec::new(),
        EventKind::Modify(ModifyKind::Metadata(m)) if !matches!(m, MetadataKind::Any | MetadataKind::WriteTime) => return Vec::new(),
        EventKind::Create(_) | EventKind::Modify(_) => paths,
        _ => return Vec::new(),
    };
    paths.iter()
        .filter(|path| scope::path_is_watchable(root, path)
            && !scope::all_paths_moss_written(root, std::slice::from_ref(*path))
            && !path.is_dir())
        .filter_map(|path| path_to_relative_key(root, path))
        .collect()
}

/// Which `SourceAssetChanged` emissions one debounced event owes the editor.
///
/// Per-path policy (the editor's reference resolver revalidates its whole
/// cache on ANY `SourceAssetChanged`, so the only cost of an emission is one
/// debounced re-resolve batch):
///
/// - **image extension** — structural (create/remove/rename) AND in-place
///   content modifies, because the editor also busts the `?_t=` token so the
///   inline `<img>` repaints fresh source bytes. This is the pre-existing
///   source-image behavior, unchanged.
/// - **other registered asset extension** (pdf/video/audio/model/… from the
///   `moss_core` asset registry, minus markdown) — structural events only.
///   Resolution is path-keyed, so a move/delete/create changes the answer; an
///   in-place edit does not.
/// - **no extension, or an unregistered extension naming a live directory** —
///   structural events only. This is the Finder FOLDER move/rename case: the
///   event's paths are the directory, so no per-child event ever carries an
///   asset extension, yet every asset under it just changed location. A
///   directory that no longer exists (remove / rename-from) can't be probed;
///   the extension-less heuristic covers the common folder name, and a stitched
///   rename's to-side still probes true.
/// - **markdown** — never. Page edits/renames are the rebuild's job
///   (`FileChanged`), and emitting here would re-resolve on every save.
pub fn source_asset_request_paths(
    root: &Path,
    kind: EventKind,
    paths: &[PathBuf],
) -> Vec<String> {
    let structural = matches!(
        kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    let content_modify = matches!(
        kind,
        EventKind::Modify(mk) if !matches!(mk, ModifyKind::Metadata(_) | ModifyKind::Name(_))
    );

    let mut out = Vec::new();
    for abs in paths {
        let ext = abs
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase());
        let eligible = match ext.as_deref() {
            Some(e) if IMAGE_EXTENSIONS.contains(&e) => structural || content_modify,
            Some(e) if crate::build::scan::classify::is_page_source(e) => false,
            Some(e) => {
                structural
                    && (moss_core::resolve::asset_registry::asset_info(e).is_some()
                        || abs.is_dir())
            }
            None => structural,
        };
        if !eligible {
            continue;
        }
        if let Some(rp) = request_path_under_root(root, abs) {
            out.push(rp);
        }
    }
    out
}

/// Project-root-relative `/`-prefixed request path for `abs` under `root`,
/// else None. Shared normalization for the source-asset pass — extension
/// policy lives in the callers.
fn request_path_under_root(root: &Path, abs: &Path) -> Option<String> {
    let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());

    // Try canonicalize on the abs path first (works if the file exists).
    let rel = if let Ok(abs_canon) = std::fs::canonicalize(abs) {
        abs_canon.strip_prefix(&root_canon).ok()?.to_path_buf()
    } else {
        // File is gone (delete/rename-away). Fall back to lexical strip.
        abs.strip_prefix(&root_canon).ok()?.to_path_buf()
    };

    // Only Normal components allowed (no "..", ".", prefix roots).
    // Also exclude any component that matches is_excluded_dir_name (e.g. `.moss`,
    // `node_modules`, `.git`) so build-output images written under `.moss/build.nosync/`
    // never flood the editor with SourceAssetChanged events.
    let mut parts: Vec<String> = Vec::new();
    for comp in rel.components() {
        use std::path::Component;
        match comp {
            Component::Normal(s) => {
                let s_str = s.to_string_lossy();
                if crate::build::scan::classify::is_excluded_dir_name(&s_str) {
                    return None;
                }
                parts.push(moss_core::slug::normalize_separators(&s_str));
            }
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    // Project-root-relative SOURCE path for the editor's SourceAssetChanged / moss-source://
    // refresh (e.g. `/图片/摄影/X.jpeg`), not a deployed/served site URL — so it does not
    // route through ServedPath. Marker must stay on the format! line (lint is same-line only).
    Some(format!("/{}", parts.join("/"))) // allow:served-path-url-construct
}

/// Collect project-root-relative keys for all RAW file-create events in a batch.
///
/// Used by the RAW CREATE PASS to emit `RawFileCreated` before the rebuild-eligibility
/// gate, so the editor can flash the deepest visible ancestor folder even for files that
/// don't trigger a rebuild (e.g. a newly downloaded Matters article during import).
///
/// `is_dir` is injected so macOS `CreateKind::Any` folder events can be excluded without
/// a real `Path::is_dir()` call in tests. In production, pass `|p| p.is_dir()`.
pub fn collect_raw_create_keys(
    events: &[DebouncedEvent],
    root: &Path,
    is_dir: impl Fn(&Path) -> bool,
) -> Vec<String> {
    let mut keys = std::collections::HashSet::new();
    for ev in events {
        if !matches!(ev.kind, EventKind::Create(_)) { continue; }
        for abs in &ev.paths {
            if is_dir(abs) { continue; }                 // exclude folder creates
            if let Some(key) = raw_create_key(root, abs) { keys.insert(key); }
        }
    }
    let mut out: Vec<String> = keys.into_iter().collect();
    out.sort();
    out
}

/// Convert an absolute path into the project-root-relative forward-slash key used by
/// `RawFileCreated` (no leading slash, nothing the file tree hides, no non-Normal components).
///
/// The only consumer of this event flashes the file's row in the editor tree, so a key
/// naming something the tree does not show is a promise about a row that does not exist.
/// The filter therefore defers to `scan::classify::is_hidden` — the same predicate
/// `list_tree` filters with — rather than keeping a second list in step by hand.
pub(crate) fn raw_create_key(root: &Path, abs: &Path) -> Option<String> {
    // path_is_watchable rejects dot-dirs (e.g. `.git`), `node_modules` and nested sites
    // ANYWHERE in the path, and a dotfile that is not a page (`.secret.jpg`). It is still needed alongside `is_hidden`, which only
    // applies its dotfile rule at the project root. It does NOT exclude all `.moss/`
    // subdirs — it explicitly allows `.moss/theme/`, `.moss/data/social/`,
    // `.moss/assets/`, `config.toml` (see `should_watch_moss_file`); the component loop
    // BELOW is the authoritative `.moss/` exclusion here. Do NOT remove either as
    // redundant.
    if !path_is_watchable(root, abs) { return None; }    // rejects dotfiles + node_modules
    let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let abs_canon = std::fs::canonicalize(abs).unwrap_or_else(|_| abs.to_path_buf());
    let rel = abs_canon.strip_prefix(&root_canon).ok()?;
    let mut parts: Vec<String> = Vec::new();
    for comp in rel.components() {
        match comp {
            std::path::Component::Normal(s) => {
                let s_str = moss_core::slug::slashed(std::path::Path::new(s));
                // `parent_relative` is exactly what `list_tree` passes when it filters
                // this entry: "" at the project root, else the accumulated prefix.
                // `show_internal: false` because the flash targets the default tree.
                if crate::build::scan::classify::is_hidden(&s_str, &parts.join("/"), false) {
                    return None; // .moss/, .git/, node_modules/, target/
                }
                parts.push(s_str);
            }
            _ => return None,
        }
    }
    if parts.is_empty() { return None; }
    Some(parts.join("/"))                                 // NO leading slash
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
