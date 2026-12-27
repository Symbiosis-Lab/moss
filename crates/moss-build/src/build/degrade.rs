//! Post-seal, pre-publish HTML degradation pass.
//!
//! Glues the pure [`crate::build::markdown::html_post::degrade_failed_variants`]
//! filter to disk: for every HTML page the sealed manifest tracked as a
//! blocking artifact, read the staging bytes, run the filter, and if
//! anything changed, write the new bytes back to `stage_dir` and record the
//! new hash for [`SealedManifest::apply_post_seal_rewrites`].
//!
//! [`repair_staged_html`] is the ordered whole that pass is the last step of:
//! the removal passes live in `ship`, the repair lives here, and the sequence
//! is owned here because `degrade` already depends on `ship` and not the
//! reverse.

use crate::build::manifest::SealedManifest;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Everything that can remove a variant, then the HTML repair that must follow
/// it. The whole post-seal tail of `advertise_sealed`, in one synchronous call
/// so that dropping a pass from it is something a test can see.
///
/// `failed` is every variant URL the AssetRegistry already knows will not
/// exist (a terminally-failed encode); the caller owns registry
/// access, so this function needs no `BuildServices`. Returned is whether the
/// generation may ship at all.
///
/// Three sources can leave a `<source>` pointing at nothing: a failed encode,
/// the presence pass, and a reference with no manifest entry at all. The orphan
/// prune removes variants too, but only ones no scanned page names, so the
/// repair has none of its keys to strip. This is the only scope that sees all of
/// them, and the only one that can hand the prune and the last source ONE
/// reference scan, which their disjointness depends on: the prune acts on what
/// that scan did NOT see, the last source on what it did. Hoisting the scan
/// out of the prune also keeps that source alive under
/// `[build].prune_orphaned_images = false`, an opt-out about upload bytes.
///
/// The order is load-bearing. Every removal pass runs before
/// [`apply_to_staging`], which repairs the HTML LAST, after everything that can
/// remove a variant: until 2026-09-09 it ran first, so every removal shipped a
/// live 404 that `<picture>` renders blank instead of falling back. The caller
/// must in turn run this before it persists or materializes the generation,
/// which would otherwise advertise a manifest entry with no file behind it
/// (deploy refuses the whole upload over one).
///
/// "Remove" here means remove from the MANIFEST. The preview server is reading
/// `stage_dir` while this runs — the seal tail is detached, and nothing points
/// the server away from staging until the next build starts — so the only write
/// this whole sequence makes into it is [`apply_to_staging`]'s, which goes
/// through `io_utils::write_output` and is therefore a rename, never a window
/// where the page is absent. The staged bytes of an unshipped variant are
/// unlinked by `build::pipeline`'s pre-render sweep instead.
///
/// The ship verdict is decided after the presence pass and BEFORE the repair:
/// a generation withheld because its tree could not be read must not also
/// rewrite the HTML the preview is serving, from a strip set that unreadable
/// tree produced.
///
/// Also returns the staged pages the repair rewrote: they are bytes the
/// preview is already serving, so the caller tells it to read them again.
/// And the links of every page, for the link audit.
pub(crate) fn repair_staged_html(
    mp: &crate::moss_paths::MossPaths,
    stage_dir: &Path,
    sealed: &mut SealedManifest,
    failed: HashSet<String>,
) -> (crate::build::ship::ShipVerdict, Vec<String>, crate::build::media::orphan_prune::PageLinks) {
    let mut unshippable = failed;
    // Same object store `ship_phase` will read from, so a `staged_oid` entry
    // whose stage copy is transiently absent (evicted, mid-write, deleted by
    // something other than moss) is asked of its live CAS blob here too,
    // rather than being dropped from the manifest on the strength of a stage
    // path this generation was never going to read from anyway.
    let object_store = crate::build::cache::ObjectStore::for_seal(mp);
    let mut scan = shipped_references(stage_dir, sealed, &object_store, Some(&mp.memo_dir()));
    // Pruned keys are not stripped: no page this generation ships names one,
    // so a strip could only rewrite a newer build's staged page.
    crate::build::ship::prune_orphaned_webp_before_ship(mp, sealed, &scan);
    let entries = sealed.all_files().len();
    let lost = crate::build::ship::drop_absent_outputs(
        stage_dir,
        sealed,
        Some(&object_store),
        std::mem::take(&mut scan.ship_stats),
    );
    if let Err(e) = object_store.save_verified() {
        log::debug!("[CAS] verified-blob index not saved: {e}");
    }
    // A scan that could not read a file may have missed a picture a draft
    // shows, which would then publish: a site with drafts does not ship blind.
    if !sealed.site_hashes_view().preview_pages().is_empty() {
        for path in scan.unreadable.iter().take(3) {
            sealed.mark_unverified(path.display().to_string(), "unreadable, so the pictures only drafts show are unknown".into());
        }
    }
    let preview_media = scan.preview_only.iter().filter(|key| sealed.all_files().contains_key(*key)).cloned().collect();
    sealed.set_preview_media(preview_media);
    let verdict = crate::build::ship::ShipVerdict::after_presence_pass(sealed, entries, lost.len());
    unshippable.extend(lost);
    unshippable.extend(crate::build::ship::unregistered_referenced_variants(
        &scan, sealed, stage_dir,
    ));
    let rewritten = if verdict.repairs_staging() { apply_to_staging(stage_dir, sealed, &unshippable) } else { Vec::new() };
    // The scan read these pages before the repair rewrote them.
    for page in &rewritten {
        if let Ok(html) = std::fs::read_to_string(stage_dir.join(page)) {
            scan.page_links.insert(page.clone(), crate::build::manifest::link_audit::root_relative_urls(&html));
        }
    }
    (verdict, rewritten, std::mem::take(&mut scan.page_links))
}

/// What the reference scan found for one shipped entry before noting it.
enum Checked<'a> {
    /// A link to a folder, read whole through the link.
    Tree,
    Held(&'a [u8]),
    /// Neither read here nor presence-checked: the object store vouches for it.
    Vouched,
    File { path: std::path::PathBuf, is_stage: bool, md: std::io::Result<std::fs::Metadata> },
}

/// Every entry of `sealed` in manifest order, as `(key, stage path, whether
/// its links are read, what was found)`. A parallel iterator by type: the
/// lookups are one disk check per file of the site.
fn checked_entries<'a>(
    stage_dir: &'a Path,
    sealed: &'a SealedManifest,
    object_store: &'a crate::build::cache::ObjectStore,
) -> impl rayon::iter::IndexedParallelIterator<Item = (&'a String, std::path::PathBuf, bool, Checked<'a>)> + 'a {
    use crate::build::ship::{resolve_ship_source, ShipRead};
    use rayon::prelude::*;
    let entries: Vec<_> = sealed.all_files().iter().collect();
    entries.into_par_iter().map(move |(key, entry)| {
        let stage_path = stage_dir.join(key);
        let scanned = crate::build::media::orphan_prune::is_scanned(&stage_path);
        let (mode, _) = crate::types::content::parse_entry(entry);
        if mode == crate::types::content::MODE_SYMLINK && stage_path.is_dir() {
            return (key, stage_path, scanned, Checked::Tree);
        }
        let found = match resolve_ship_source(key, &stage_path, sealed, Some(object_store)) {
            ShipRead::Held(bytes) => Checked::Held(bytes),
            ShipRead::Blob(path) | ShipRead::Path(path) => {
                let is_stage = path == stage_path;
                if scanned || is_stage {
                    let md = std::fs::symlink_metadata(&path);
                    Checked::File { path, is_stage, md }
                } else {
                    Checked::Vouched
                }
            }
        };
        (key, stage_path, scanned, found)
    })
}

/// The references in what this generation ships: each scannable entry read
/// where `ship_phase` will read it (`ship::resolve_ship_source`), not from the
/// stage. The tail runs detached, so an overlapping build may already have
/// rendered over the stage; read from there, its pages would decide which of
/// this generation's variants count as referenced, and a variant this
/// generation's own pages name would be pruned from under them.
///
/// A symlink entry ships a passthrough subtree, read through the link. An
/// entry whose bytes are positively gone ships nothing, so it says nothing;
/// any other read failure is blindness the prune fails closed on.
pub(crate) fn shipped_references(
    stage_dir: &Path,
    sealed: &SealedManifest,
    object_store: &crate::build::cache::ObjectStore,
    memo_dir: Option<&Path>,
) -> crate::build::media::orphan_prune::ReferenceScan {
    use crate::build::media::orphan_prune::Rescan;
    use rayon::prelude::*;
    let previews = sealed.site_hashes_view().preview_pages().into_iter().map(str::to_owned).collect();
    let mut rescan = Rescan::shipped(stage_dir, memo_dir, previews);
    // Only finding each entry's bytes and their stat runs in parallel; what is
    // noted from them is noted below, one entry at a time.
    let checked: Vec<_> = checked_entries(stage_dir, sealed, object_store).collect();
    for (key, stage_path, scanned, found) in checked {
        match found {
            Checked::Tree => {
                let md = std::fs::symlink_metadata(&stage_path);
                rescan.record_ship_stat(key, stage_path.clone(), md);
                rescan.read_tree(&stage_path);
            }
            Checked::Held(bytes) => {
                if scanned {
                    rescan.read_bytes(Some(key), bytes);
                }
            }
            Checked::Vouched => {}
            Checked::File { path, is_stage, md } => {
                if scanned {
                    match rescan.read_file_stat(&path, Some(key), md.as_ref().ok()) {
                        Err(e) if !crate::build::icloud::is_definitely_absent(&path, &e) => rescan.blind(path.clone()),
                        _ => {}
                    }
                }
                if is_stage {
                    rescan.record_ship_stat(key, path, md);
                }
            }
        }
    }
    rescan.finish()
}

/// Rewrite every sealed HTML page in `stage_dir` to drop references to image
/// variants that will not exist on the published site, then fold the
/// resulting hash changes into `sealed` (updating `generation_id`).
///
/// `failed` is every site-root-relative URL that must not survive in HTML,
/// whatever removed it. This function does not care which — a `<picture>`
/// cannot fall back from a chosen-source 404 regardless of who deleted the
/// file, so every source feeds one strip set.
/// Taking a set rather than the `AssetRegistry` is what lets the removal
/// passes downstream of the encoder participate at all.
///
/// Returns the pages it rewrote. No-op, with no filesystem access, when
/// `failed` is empty (the common case).
/// [`repair_staged_html`] is what assembles the set and owns the ordering this
/// pass depends on.
pub fn apply_to_staging(
    stage_dir: &Path,
    sealed: &mut SealedManifest,
    failed: &std::collections::HashSet<String>,
) -> Vec<String> {
    if failed.is_empty() {
        return Vec::new();
    }
    let mut rewrites: HashMap<String, String> = HashMap::new();
    let mount = sealed.mount();
    let originals = crate::build::markdown::html_post::failed_variant_originals(failed, |key| sealed.preview_original(key));

    for path in sealed.blocking_keys() {
        if !path.ends_with(".html") {
            continue;
        }
        let full = stage_dir.join(path);
        let bytes = match std::fs::read(&full) {
            Ok(b) => b,
            Err(e) => {
                log::info!("degrade_failed_variants: failed to read {}: {}", full.display(), e);
                continue;
            }
        };
        let html = match std::str::from_utf8(&bytes) {
            Ok(s) => s,
            Err(_) => continue, // never expected for moss-generated HTML; skip defensively
        };
        let rewritten =
            match crate::build::markdown::html_post::degrade_failed_variants(html, path, failed, &originals) {
                Ok(r) => r,
                Err(e) => {
                    log::info!("degrade_failed_variants: rewrite failed for {}: {}", path, e);
                    continue;
                }
            };
        if let std::borrow::Cow::Owned(new_html) = rewritten {
            if let Err(e) = crate::build::io_utils::write_output(&full, new_html.as_bytes()) {
                log::info!("degrade_failed_variants: failed to write {}: {}", full.display(), e);
                continue;
            }
            // The manifest records the bytes the SITE will serve, not the
            // staged ones: staging keeps the preview annotations that
            // `ship::apply_transform` strips on the way into the generation.
            // Hashing the staged bytes here made the manifest describe a file
            // that would never exist, and deploy's integrity check then
            // rejected the whole upload — every page this pass rewrote, on any
            // vault holding a CMYK image (its variants settle as `Failed`, so
            // this pass runs at all). Same computation as `enhance.rs`'s
            // registration site, and for the same reason.
            let hash = crate::build::ship::shipped_hash(path, &mount, new_html.as_bytes());
            rewrites.insert(path.clone(), hash);
        }
    }

    if !rewrites.is_empty() {
        log::info!(
            "degrade_failed_variants: rewrote {} page(s) to drop failed image variant(s)",
            rewrites.len()
        );
        let rewritten_keys: HashSet<String> = rewrites.keys().cloned().collect();
        sealed.apply_post_seal_rewrites(rewrites);
        // This just wrote NEW bytes straight to `stage_dir`, bypassing the CAS
        // entirely — any `Cas` ship source recorded before now names the
        // PRE-rewrite bytes and must not survive to ship-by-OID: a
        // page repaired to drop a failed image variant must not have that
        // variant resurrected by shipping the object that predates the
        // repair. `stamp_ship_fingerprints` both clears it and re-stamps
        // with the bytes THIS rewrite just wrote, in one transition — a
        // separate clear-then-stamp pair could drift apart, and a
        // `ShipSource::Cas` entry left un-cleared here (e.g. by a future
        // reordering) would resurrect the failed variant it was meant to
        // strip, or, cleared without a fresh stamp, would compare the next
        // ship against a fingerprint from before this ordinary,
        // non-concurrent rewrite and flag every repaired page as if a race
        // had touched it.
        sealed.stamp_ship_fingerprints(stage_dir, rewritten_keys.iter().map(|s| s.as_str()));
        return rewritten_keys.into_iter().collect();
    }
    Vec::new()
}

#[cfg(test)]
#[path = "degrade_tests.rs"]
mod tests;
