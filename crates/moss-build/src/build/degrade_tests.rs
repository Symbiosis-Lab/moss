use super::*;
use crate::build::manifest::{HashBucket, PendingManifest};
use crate::build::served_path::ServedPath;
use crate::types::content::SiteHashes;

#[test]
fn noop_when_nothing_is_unshippable() {
    let dir = tempfile::tempdir().unwrap();
    let html = r#"<picture><source srcset="a.webp" type="image/webp"><img src="a.jpg"></picture>"#;
    std::fs::write(dir.path().join("index.html"), html).unwrap();

    let mut pending = PendingManifest::new(SiteHashes::default());
    let sp = ServedPath::from_source("index.html").unwrap();
    pending.register(&sp, html.as_bytes(), HashBucket::Files);
    let mut sealed = pending.seal();
    let before_gen = sealed.generation_id().to_string();

    apply_to_staging(dir.path(), &mut sealed, &std::collections::HashSet::new());

    assert_eq!(sealed.generation_id(), before_gen);
    assert_eq!(std::fs::read_to_string(dir.path().join("index.html")).unwrap(), html);
}

// ── The whole tail, including the fourth unshippable source ──

/// Stage a page and a manifest, then run the seal tail through the one
/// function `build.rs` calls — so that dropping a pass out of it turns this
/// red, which composing the passes here by hand could never do.
///
/// The hole this closes has no reachable fixture through a real code path on
/// Linux — every image route to "this will not exist" now settles `Failed`,
/// and the routes that stay `Pending` need cloud eviction, which
/// `icloud::is_evicted` hardcodes to false off macOS. So the tail is driven
/// directly, as `video.rs`'s HLS stale-cleanup test drives its own seam,
/// rather than by adding a fault-injection seam to production code.
#[test]
fn the_tail_strips_a_source_whose_variant_has_no_manifest_entry() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(stage.join("assets")).unwrap();

    // `data-moss-preview` is the reason the hash below is of the SHIPPED
    // bytes: staging keeps it, the generation does not.
    let html = concat!(
        "<html><body data-moss-preview>\n",
        r#"<picture><source srcset="assets/gone.webp" type="image/webp">"#,
        r#"<img src="assets/gone.jpg"></picture>"#,
        "\n",
        r#"<picture><source srcset="assets/kept.webp" type="image/webp">"#,
        r#"<img src="assets/kept.jpg"></picture>"#,
        "\n",
        r#"<picture><source srcset="assets/evicted.webp" type="image/webp">"#,
        r#"<img src="assets/evicted.jpg"></picture>"#,
        "\n</body></html>\n"
    );
    std::fs::write(stage.join("index.html"), html).unwrap();
    // Registered AND on disk AND referenced — the control arm. Nothing in
    // this tail may touch it, or the pass is stripping live variants.
    std::fs::write(stage.join("assets/kept.webp"), b"kept webp bytes").unwrap();
    // On disk and registered, but referenced by no page: the orphan prune's
    // arm. Deleting the prune from the tail leaves this entry in the manifest.
    std::fs::write(stage.join("assets/orphan.webp"), b"orphan webp bytes").unwrap();
    // `assets/gone.webp` is deliberately never written and never registered:
    // only the unregistered-reference pass can see it.
    // `assets/evicted.webp` is registered but never written — the presence
    // pass's arm, and invisible to the unregistered-reference pass, which
    // requires the manifest entry to be gone already.

    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.register(
        &ServedPath::from_source("index.html").unwrap(),
        html.as_bytes(),
        HashBucket::Files,
    );
    pending.register(
        &ServedPath::from_source("assets/kept.webp").unwrap(),
        b"kept webp bytes",
        HashBucket::ImageVariants,
    );
    pending.register(
        &ServedPath::from_source("assets/orphan.webp").unwrap(),
        b"orphan webp bytes",
        HashBucket::ImageVariants,
    );
    pending.register(
        &ServedPath::from_source("assets/evicted.webp").unwrap(),
        b"evicted webp bytes",
        HashBucket::ImageVariants,
    );
    let mut sealed = pending.seal();

    let (_, rewritten, _) = repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());
    assert_eq!(rewritten, ["index.html"], "the page the preview is serving was rewritten, and the caller is told");

    let on_disk = std::fs::read_to_string(stage.join("index.html")).unwrap();
    assert!(
        !on_disk.contains("gone.webp"),
        "a <source> for a variant with no manifest entry ships a live 404 that \
         <picture> renders blank instead of falling back: {on_disk}"
    );
    assert!(
        on_disk.contains(r#"<img src="assets/gone.jpg""#),
        "the sibling <img> is the fallback the strip exists to reach: {on_disk}"
    );
    assert!(
        on_disk.contains("assets/kept.webp") && stage.join("assets/kept.webp").exists(),
        "a registered, present, referenced variant must survive the whole tail: {on_disk}"
    );
    assert!(
        !on_disk.contains("evicted.webp"),
        "a manifest entry with no bytes behind it leaves the site at the generation \
         swap, so the presence pass must condemn its <source> too: {on_disk}"
    );
    assert!(
        !sealed.files().contains_key("assets/orphan.webp"),
        "an unreferenced variant is the orphan prune's to drop from the manifest, \
         which is the whole of not shipping it — ship_phase copies sealed.files()"
    );
    assert!(
        stage.join("assets/orphan.webp").exists(),
        "and the bytes must stay: staging is what the preview server reads while \
         this tail runs, so unlinking here is a live 404. `pipeline::sweep_staging` \
         takes them at the next build's start"
    );

    // The manifest records the bytes the SITE serves, not staging's.
    // Hashing the staged bytes made deploy reject the entire upload, and a
    // hash mismatch is not a 404 — the parity gate cannot see it.
    let shipped = crate::build::ship::apply_transform(
        crate::build::ship::transform_for("index.html"), &Default::default(),
        on_disk.as_bytes(),
    );
    assert!(!String::from_utf8_lossy(&shipped).contains("data-moss-preview"));
    let expected = crate::build::assets::paths::compute_binary_hash(&shipped);
    assert_eq!(
        sealed.files().get("index.html").map(String::as_str),
        Some(format!("100644:{expected}").as_str()),
    );
}

/// The presence pass asks every CAS-backed entry of its blob, and a blob is
/// hashed unless something vouches for it at its current stat. Each build is a
/// new process with a new store, so only the index the last seal saved can.
#[test]
fn the_next_seal_reads_no_blob_the_last_one_verified() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let oid = crate::build::cache::ObjectStore::for_site(&mp)
        .store_bytes(b"stable bytes")
        .unwrap();
    let seal = || {
        let mut pending = PendingManifest::new(SiteHashes::default());
        pending.apply_message("asset.bin".to_string(), "cafefacecafeface", HashBucket::Files, Some(oid.clone()));
        pending.seal()
    };
    let reads = || crate::build::cache::blob_residency::HASH_READS.with(|count| count.get());

    let before = reads();
    repair_staged_html(&mp, &stage, &mut seal(), HashSet::new());
    assert_eq!(reads() - before, 1, "the first seal checks the blob");

    let mut sealed = seal();
    repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());
    assert_eq!(reads() - before, 1, "the second seal trusts the first one's check");
    assert!(sealed.files().contains_key("asset.bin"));
}

/// The tail runs detached, so an overlapping build can render over the stage
/// before it: here the stage's page names `b.webp` while the page this
/// generation sealed, held in the CAS, names `a.webp`. The prune must judge
/// `a.webp` by the page this generation ships, or the page it ships names a
/// variant its own generation dropped.
#[test]
fn the_prune_reads_the_page_this_generation_ships_not_the_stage() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(stage.join("assets")).unwrap();

    let sealed_page = r#"<picture><img src="assets/a.jpg" srcset="assets/a.webp"></picture>"#;
    let oid = crate::build::cache::ObjectStore::for_site(&mp)
        .store_bytes(sealed_page.as_bytes())
        .unwrap();
    std::fs::write(stage.join("assets/a.webp"), b"a webp bytes").unwrap();

    let mut pending = PendingManifest::new(SiteHashes::default());
    let hash = crate::build::assets::paths::compute_binary_hash(sealed_page.as_bytes());
    pending.apply_message("index.html".to_string(), &hash, HashBucket::Files, Some(oid));
    pending.register(&ServedPath::from_source("assets/a.webp").unwrap(), b"a webp bytes", HashBucket::ImageVariants);
    let mut sealed = pending.seal();

    // The overlapping build's render, after this one sealed.
    std::fs::write(stage.join("index.html"), r#"<picture><img src="assets/b.jpg" srcset="assets/b.webp"></picture>"#).unwrap();

    repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());

    assert!(
        sealed.files().contains_key("assets/a.webp"),
        "the sealed page names assets/a.webp, so the generation must ship it: {:?}",
        sealed.files().keys().collect::<Vec<_>>()
    );
}

/// This generation stopped showing `a.webp`; the overlapping build put it
/// back. The prune drops it from this generation, and must not strip it from
/// the newer build's staged page: a pruned key is one no page of this
/// generation names, so stripping it only ever rewrites another generation's
/// page, which this generation would then ship as its own.
#[test]
fn a_pruned_variant_is_not_stripped_from_the_next_builds_page() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(stage.join("assets")).unwrap();

    let sealed_page = r#"<p>no picture</p>"#;
    let oid = crate::build::cache::ObjectStore::for_site(&mp)
        .store_bytes(sealed_page.as_bytes())
        .unwrap();
    std::fs::write(stage.join("assets/a.webp"), b"a webp bytes").unwrap();

    let mut pending = PendingManifest::new(SiteHashes::default());
    let hash = crate::build::assets::paths::compute_binary_hash(sealed_page.as_bytes());
    pending.apply_message("index.html".to_string(), &hash, HashBucket::Files, Some(oid));
    pending.register(&ServedPath::from_source("assets/a.webp").unwrap(), b"a webp bytes", HashBucket::ImageVariants);
    let mut sealed = pending.seal();
    let sealed_entry = sealed.files().get("index.html").cloned();

    let next_page = r#"<picture><img src="assets/a.jpg" srcset="assets/a.webp"></picture>"#;
    std::fs::write(stage.join("index.html"), next_page).unwrap();

    repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());

    assert!(!sealed.files().contains_key("assets/a.webp"), "no page this generation ships names it");
    assert_eq!(std::fs::read_to_string(stage.join("index.html")).unwrap(), next_page, "the next build's page is its own");
    assert_eq!(sealed.files().get("index.html").cloned(), sealed_entry, "this generation ships the page it sealed");
}

/// The tail's scan reads an unchanged page once, whatever the stage walk read
/// in between: each remembers its own files, or every build would read the
/// whole site twice. Two pages with the same bytes ship one CAS blob, and each
/// is remembered under its own address.
#[test]
fn the_tail_scan_rereads_no_unchanged_page() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(stage.join("twin")).unwrap();
    let page = r#"<img src="assets/a.jpg">"#;
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let oid = store.store_bytes(page.as_bytes()).unwrap();
    let hash = crate::build::assets::paths::compute_binary_hash(page.as_bytes());
    let mut pending = PendingManifest::new(SiteHashes::default());
    for key in ["index.html", "twin/index.html"] {
        std::fs::write(stage.join(key), page).unwrap();
        pending.apply_message(key.to_string(), &hash, HashBucket::Files, Some(oid.clone()));
    }
    let sealed = pending.seal();
    let reads = || crate::build::media::orphan_prune::FILES_READ.with(|n| n.get());

    let scan = shipped_references(&stage, &sealed, &store, None);
    assert!(scan.resolved.contains("assets/a.jpg") && scan.resolved.contains("twin/assets/a.jpg"));
    crate::build::media::orphan_prune::scan_stage(&stage, None);
    let before = reads();
    let scan = shipped_references(&stage, &sealed, &store, None);
    assert_eq!(reads() - before, 0, "both pages are unchanged since the tail last read them");
    assert!(scan.resolved.contains("assets/a.jpg") && scan.resolved.contains("twin/assets/a.jpg"), "remembered pages still count their references");
}

/// A new process's tail scan starts from the one the last process kept in the
/// folder's memo directory, so a one-shot build reads no unchanged page.
#[test]
fn a_new_process_tail_scan_reads_no_unchanged_page() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let page = r#"<img src="assets/a.jpg">"#;
    std::fs::write(stage.join("index.html"), page).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let oid = store.store_bytes(page.as_bytes()).unwrap();
    let hash = crate::build::assets::paths::compute_binary_hash(page.as_bytes());
    let sealed = || {
        let mut pending = PendingManifest::new(SiteHashes::default());
        pending.apply_message("index.html".to_string(), &hash, HashBucket::Files, Some(oid.clone()));
        pending.seal()
    };
    let reads = || crate::build::media::orphan_prune::FILES_READ.with(|n| n.get());

    let before = reads();
    repair_staged_html(&mp, &stage, &mut sealed(), HashSet::new());
    assert_eq!(reads() - before, 1, "the first process reads the page");
    crate::build::media::orphan_prune::new_process(&stage);
    let before = reads();
    repair_staged_html(&mp, &stage, &mut sealed(), HashSet::new());
    assert_eq!(reads() - before, 0, "the next process starts from the kept scan");
}

/// A sealed manifest of `key -> bytes`, each stored as a CAS blob.
fn blob_sealed(store: &crate::build::cache::ObjectStore, entries: &[(&str, &[u8])]) -> (crate::build::manifest::SealedManifest, Vec<String>) {
    let mut pending = PendingManifest::new(SiteHashes::default());
    let oids = entries
        .iter()
        .map(|(key, bytes)| {
            let oid = store.store_bytes(bytes).unwrap();
            pending.apply_message(key.to_string(), "cafefacecafeface", HashBucket::Files, Some(oid.clone()));
            oid
        })
        .collect();
    (pending.seal(), oids)
}

/// The scan's stat table is what the presence pass reads: a page whose blob
/// the store has lost and whose stage copy is gone is dropped.
#[test]
fn an_evicted_scanned_page_is_dropped_from_the_scans_stat_table() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let (mut sealed, oids) = blob_sealed(&store, &[("index.html", b"<p>hi</p>")]);
    std::fs::remove_file(store.blob_path(&oids[0])).unwrap();

    let mut scan = shipped_references(&stage, &sealed, &store, None);
    assert!(scan.ship_stats["index.html"].1.is_err(), "the scan recorded the absence");
    let dropped = crate::build::ship::drop_absent_outputs(&stage, &mut sealed, Some(&store), std::mem::take(&mut scan.ship_stats));

    assert!(dropped.contains("index.html"), "{dropped:?}");
}

/// The scan checks entries in parallel and notes them one at a time: on a site
/// that mixes stored, staged, lost and unscanned entries, each entry's links
/// and stat must still be its own.
#[test]
fn every_entry_of_a_large_mixed_site_keeps_its_own_links_and_stat() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let page = |n: usize| format!("<a href=\"/to-{n}/\">x</a>");
    let mut pending = PendingManifest::new(SiteHashes::default());
    for n in 0..400 {
        let html = page(n);
        let (key, oid) = match n % 4 {
            0 => (format!("stored-{n}.html"), Some(store.store_bytes(html.as_bytes()).unwrap())),
            1 => (format!("staged-{n}.html"), None),
            2 => (format!("lost-{n}.html"), None),
            _ => (format!("asset-{n}.bin"), None),
        };
        if matches!(n % 4, 1 | 3) {
            std::fs::write(stage.join(&key), &html).unwrap();
        }
        pending.apply_message(key, "cafefacecafeface", HashBucket::Files, oid);
    }
    let sealed = pending.seal();

    let scan = shipped_references(&stage, &sealed, &store, None);

    assert!(scan.unreadable.is_empty(), "a file that is gone is not blindness: {:?}", scan.unreadable);
    for n in 0..400 {
        let link = vec![format!("/to-{n}/")];
        let stat = |key: &str| scan.ship_stats.get(key).map(|(path, md)| (path == &stage.join(key), md.as_ref().ok().map(|md| md.len())));
        let len = Some(page(n).len() as u64);
        match n % 4 {
            0 => {
                let key = format!("stored-{n}.html");
                assert_eq!((scan.page_links.get(&key), stat(&key)), (Some(&link), None), "{key}: read from its blob, which the store vouches for");
            }
            1 => {
                let key = format!("staged-{n}.html");
                assert_eq!((scan.page_links.get(&key), stat(&key)), (Some(&link), Some((true, len))), "{key}");
            }
            2 => {
                let key = format!("lost-{n}.html");
                assert_eq!((scan.page_links.get(&key), stat(&key)), (None, Some((true, None))), "{key}: its absence is on record");
            }
            _ => {
                let key = format!("asset-{n}.bin");
                assert_eq!((scan.page_links.get(&key), stat(&key)), (None, Some((true, len))), "{key}");
            }
        }
    }
}

/// The lookups run side by side: on two threads, two entries are in hand at
/// once. Each waits for the other, so one-at-a-time lookups time out.
#[test]
fn the_scans_lookups_run_side_by_side() {
    use rayon::iter::ParallelIterator;
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let mut pending = PendingManifest::new(SiteHashes::default());
    for key in ["a.html", "b.html"] {
        std::fs::write(stage.join(key), "x").unwrap();
        pending.apply_message(key.to_string(), "cafefacecafeface", HashBucket::Files, None);
    }
    let sealed = pending.seal();

    let (in_hand, both) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
    let met = |_| {
        let mut n = in_hand.lock().unwrap();
        *n += 1;
        both.notify_all();
        !both.wait_timeout_while(n, std::time::Duration::from_secs(20), |n| *n < 2).unwrap().1.timed_out()
    };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    let all_met = pool.install(|| super::checked_entries(&stage, &sealed, &store).map(met).collect::<Vec<bool>>());

    assert_eq!(all_met, [true, true]);
}

/// An entry the scan does not read still gets a stat in the table, and a
/// missing table entry is statted afresh, never called present.
#[test]
fn an_absent_unscanned_asset_is_dropped_and_in_the_stat_table() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.register_hashed(&ServedPath::from_source("photo.bin").unwrap(), &crate::types::content::file_entry("aaaa"), HashBucket::Files);
    let mut sealed = pending.seal();

    let mut scan = shipped_references(&stage, &sealed, &store, None);
    assert!(scan.ship_stats["photo.bin"].1.is_err(), "unscanned entries are statted too");
    let dropped = crate::build::ship::drop_absent_outputs(&stage, &mut sealed, Some(&store), std::mem::take(&mut scan.ship_stats));
    assert!(dropped.contains("photo.bin"), "{dropped:?}");

    let mut sealed = {
        let mut pending = PendingManifest::new(SiteHashes::default());
        pending.register_hashed(&ServedPath::from_source("photo.bin").unwrap(), &crate::types::content::file_entry("aaaa"), HashBucket::Files);
        pending.seal()
    };
    let dropped = crate::build::ship::drop_absent_outputs(&stage, &mut sealed, Some(&store), Default::default());
    assert!(dropped.contains("photo.bin"), "an entry missing from the table is statted afresh: {dropped:?}");
}

/// The scan saw an unscanned asset present and it was gone before the
/// presence pass, which trusts the scan's stat and keeps the entry. Ship
/// counts the missing source a fault, so no generation naming it is promoted.
#[test]
fn an_unscanned_asset_gone_after_the_scan_is_not_promoted() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(stage.join("photo.bin"), b"bytes").unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.register_hashed(&ServedPath::from_source("photo.bin").unwrap(), &crate::types::content::file_entry("aaaa"), HashBucket::Files);
    let mut sealed = pending.seal();

    let mut scan = shipped_references(&stage, &sealed, &store, None);
    assert!(scan.ship_stats["photo.bin"].1.is_ok(), "premise: present at the scan");
    std::fs::remove_file(stage.join("photo.bin")).unwrap();
    let dropped = crate::build::ship::drop_absent_outputs(&stage, &mut sealed, Some(&store), std::mem::take(&mut scan.ship_stats));
    assert!(dropped.is_empty(), "the presence pass answers from the scan's stat: {dropped:?}");

    let promotion = crate::build::ship::materialize_and_promote(&sealed, &mp, &stage, crate::build::ship::next_promotion_epoch(), None, crate::build::ship::ShipVerdict::Ship, None);
    assert!(promotion.is_err(), "a generation short of a file its manifest names was promoted: {promotion:?}");
    assert!(!mp.current_ptr().exists(), "current names a broken generation");
}

/// A tail can run after an overlapping build rendered over the stage: the audit
/// reads the page from what ships, as the reference scan does.
#[test]
fn the_link_audit_reads_the_ship_source_not_the_stage_copy() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let shipped = r#"<a href="/gone-from-ship/">x</a>"#;
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let oid = store.store_bytes(shipped.as_bytes()).unwrap();
    let hash = crate::build::assets::paths::compute_binary_hash(shipped.as_bytes());
    let mut pending = PendingManifest::new(SiteHashes::default());
    pending.apply_message("index.html".to_string(), &hash, HashBucket::Files, Some(oid));
    let mut sealed = pending.seal();
    std::fs::write(stage.join("index.html"), r#"<a href="/gone-from-stage/">x</a>"#).unwrap();

    let (_, _, links) = repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());
    let dead = crate::build::manifest::link_audit::audit(&stage, &sealed, &links);
    assert_eq!(dead.iter().map(|d| d.href.as_str()).collect::<Vec<_>>(), vec!["/gone-from-ship/"]);
}

/// A kept scan written before pages carried their links reads as none, so the
/// page is read again and its dead link is still found.
#[test]
fn a_kept_scan_without_page_links_is_read_again_and_the_audit_still_finds_the_link() {
    let vault = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    let stage = mp.staging_dir();
    std::fs::create_dir_all(&stage).unwrap();
    let page = r#"<a href="/gone/">x</a>"#;
    std::fs::write(stage.join("index.html"), page).unwrap();
    let store = crate::build::cache::ObjectStore::for_site(&mp);
    let oid = store.store_bytes(page.as_bytes()).unwrap();
    let hash = crate::build::assets::paths::compute_binary_hash(page.as_bytes());
    let sealed = || {
        let mut pending = PendingManifest::new(SiteHashes::default());
        pending.apply_message("index.html".to_string(), &hash, HashBucket::Files, Some(oid.clone()));
        pending.seal()
    };
    repair_staged_html(&mp, &stage, &mut sealed(), HashSet::new());
    let kept = mp.memo_dir().join("references-shipped.json");
    let text = std::fs::read_to_string(&kept).unwrap();
    assert!(text.starts_with("moss-memo references-shipped 2 "), "{text}");
    std::fs::write(&kept, text.replacen("references-shipped 2 ", "references-shipped 1 ", 1)).unwrap();
    crate::build::media::orphan_prune::new_process(&stage);

    let before = crate::build::media::orphan_prune::FILES_READ.with(|n| n.get());
    let mut sealed = sealed();
    let (_, _, links) = repair_staged_html(&mp, &stage, &mut sealed, HashSet::new());
    assert_eq!(crate::build::media::orphan_prune::FILES_READ.with(|n| n.get()) - before, 1);
    let dead = crate::build::manifest::link_audit::audit(&stage, &sealed, &links);
    assert_eq!(dead.iter().map(|d| d.href.as_str()).collect::<Vec<_>>(), vec!["/gone/"]);
}
