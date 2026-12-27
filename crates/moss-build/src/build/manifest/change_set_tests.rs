use super::*;
use crate::build::manifest::PendingManifest;
use crate::build::served_path::ServedPath;
use crate::build::stat::FileStat;
use crate::build::types::SourceMetadata;
use crate::types::content::SiteHashes;

/// Build a sealed manifest from `(source, output, source_hash, output_bytes)`
/// rows plus any unmapped outputs, registering the source hash beside the
/// mapping the way the render phase does.
fn sealed(
    pages: &[(&str, &str, &str, &[u8])],
    unmapped: &[(&str, &[u8])],
) -> crate::build::manifest::SealedManifest {
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, out, hash, bytes) in pages {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
        pending.register_page_source_hash(
            src.to_string(),
            SourceMetadata { hash: hash.to_string(), stat: FileStat::whole_second(1, 1) },
        );
    }
    for (out, bytes) in unmapped {
        // `from_cached` admits the generated `_moss/` namespace `from_source` refuses.
        let sp = ServedPath::from_cached(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
    }
    pending.seal()
}

/// [`sealed`] plus folder-provided source files: each of `assets` is a source
/// path whose output is registered at the same path, with its hash in
/// `sources` and its address in `asset_outputs`.
fn sealed_with_assets(
    pages: &[(&str, &str, &str, &[u8])],
    unmapped: &[(&str, &[u8])],
    assets: &[&str],
    unshipped_sources: &[&str],
) -> crate::build::manifest::SealedManifest {
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, out, hash, bytes) in pages {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
        pending.register_page_source_hash(src.to_string(), meta(hash));
    }
    for (out, bytes) in unmapped {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
    }
    for src in assets {
        let sp = ServedPath::from_source(src).unwrap();
        pending.register(&sp, b"asset", crate::build::manifest::HashBucket::Files);
    }
    // What the asset walk hands over: each file's hash and where it was copied.
    let walked = || assets.iter().chain(unshipped_sources).map(|src| src.to_string());
    pending.replace_sources(walked().map(|src| (src, meta("h-asset"))).collect(), walked().map(|src| (src.clone(), src)).collect());
    pending.seal()
}

fn meta(hash: &str) -> SourceMetadata {
    SourceMetadata { hash: hash.to_string(), stat: FileStat::whole_second(1, 1) }
}

/// "The source exists" as this build saw it. The real caller asks the folder.
fn in_build(cur: &crate::build::manifest::SealedManifest) -> impl Fn(&str) -> bool + '_ {
    |src| cur.sources().contains_key(src) || cur.source_to_output().contains_key(src)
}

fn removed_of(prev: &PublishedSnapshot, cur: &crate::build::manifest::SealedManifest) -> Vec<(String, RemovalReason)> {
    removed_addresses(prev, cur.site_hashes_view(), in_build(cur)).into_iter().map(|r| (r.path, r.reason)).collect()
}

fn snapshot(m: &crate::build::manifest::SealedManifest) -> PublishedSnapshot {
    PublishedSnapshot::from_sealed(m, "moss:site-1", "2026-08-05T00:00:00Z".into())
}

fn verb_of(set: &ChangeSet, src: &str) -> Option<PageVerb> {
    set.pages.iter().find(|p| p.source_path == src).map(|p| p.verb)
}

#[test]
fn added_when_source_is_new() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[]));
    let cur = sealed(
        &[("a.md", "a/index.html", "h-a", b"A"), ("b.md", "b/index.html", "h-b", b"B")],
        &[],
    );

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.added, 1);
    assert_eq!(verb_of(&set, "b.md"), Some(PageVerb::Added));
    assert_eq!((set.edited, set.deleted, set.restyled), (0, 0, 0));
}

#[test]
fn deleted_when_source_gone_from_source_to_output() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h-a", b"A"), ("b.md", "b/index.html", "h-b", b"B")],
        &[],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.deleted, 1);
    assert_eq!(verb_of(&set, "b.md"), Some(PageVerb::Deleted));
    assert_eq!((set.added, set.edited, set.restyled), (0, 0, 0));
}

#[test]
fn edited_when_source_hash_moved() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "old", b"A")], &[]));
    let cur = sealed(&[("a.md", "a/index.html", "new", b"A2")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.edited, 1);
    assert_eq!(verb_of(&set, "a.md"), Some(PageVerb::Edited));
    assert_eq!(set.restyled, 0, "an edit is not also a restyle");
}

#[test]
fn restyled_when_source_hash_stable_but_output_moved() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h-a", b"<p>old theme</p>")], &[]));
    let cur = sealed(&[("a.md", "a/index.html", "h-a", b"<p>new theme</p>")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.restyled, 1);
    assert_eq!(verb_of(&set, "a.md"), Some(PageVerb::Restyled));
    assert_eq!((set.added, set.edited, set.deleted), (0, 0, 0));
}

#[test]
fn unchanged_page_appears_in_no_verb() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[]));
    let cur = sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert!(set.classified);
    assert!(set.pages.is_empty(), "an unchanged page is absent, not zero-weighted");
    assert!(set.is_empty());
}

/// No local record means no honest classification is possible — every verb is
/// zero and `classified` says so. This is the state EVERY site starts in, and
/// the state after publishing from another machine.
#[test]
fn absent_previous_snapshot_yields_classified_false_and_zero_verbs() {
    let cur = sealed(
        &[("a.md", "a/index.html", "h-a", b"A"), ("b.md", "b/index.html", "h-b", b"B")],
        &[("feed.xml", b"<rss/>")],
    );

    let set = classify(None, cur.site_hashes_view());

    assert!(!set.classified);
    assert_eq!((set.added, set.edited, set.deleted, set.restyled, set.assets), (0, 0, 0, 0, 0));
    assert!(set.pages.is_empty());

    // The degraded surface's numbers come from the server instead.
    let flat_set = flat(47, 3);
    assert!(!flat_set.classified);
    assert_eq!((flat_set.flat_upload, flat_set.flat_remove), (47, 3));
    assert_eq!(flat_set.added, 0, "degraded mode never invents a verb");
}

/// The second degraded source: a published FILE SET, recovered
/// locally by `backfill` from the last deployed generation. Same arithmetic the
/// server's `need`/`remove` would produce, and the same refusal to name a verb.
#[test]
fn a_published_file_set_yields_flat_counts_and_still_no_verbs() {
    let previous = sealed(
        &[
            ("i.md", "index.html", "h-i", b"OLD"),
            ("s.md", "stays/index.html", "h-s", b"S"),
            ("g.md", "gone/index.html", "h-g", b"G"),
        ],
        &[],
    );
    let previous = previous.files().clone();
    let current = sealed(
        &[("i.md", "index.html", "h-i", b"changed"), ("s.md", "stays/index.html", "h-s", b"S")],
        &[("feed.xml", b"<rss/>")],
    );

    let set = flat_against(&previous, current.site_hashes_view());

    assert!(!set.classified, "a file set carries no authorship information");
    assert_eq!(set.flat_upload, 2, "the edited page and the never-published feed");
    assert_eq!(set.flat_remove, 1);
    assert_eq!((set.added, set.edited, set.deleted, set.restyled), (0, 0, 0, 0));
}

/// The dry run names what the flat counts only number: sorted, and exactly the
/// paths the current build stopped producing.
#[test]
fn a_published_file_set_names_the_files_it_no_longer_produces() {
    let previous = sealed(
        &[("g.md", "gone/index.html", "h-g", b"G"), ("s.md", "stays/index.html", "h-s", b"S")],
        &[("style.aaaa.css", b"old")],
    );
    let previous = PublishedSnapshot { files: previous.files().into_owned(), ..Default::default() };
    let current = sealed(&[("s.md", "stays/index.html", "h-s", b"S")], &[("style.bbbb.css", b"new")]);

    assert_eq!(removed_files(&previous.files, current.site_hashes_view()), vec!["gone/index.html", "style.aaaa.css"]);
    assert_eq!(upload_count(&previous, current.site_hashes_view()), 1);
}

/// Outputs with no page behind them are counted, not enumerated — and only
/// when they changed. Counting every unmapped output would report "1,847
/// assets" on a publish that changes nothing.
#[test]
fn unmapped_output_files_count_as_assets_not_pages() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h-a", b"A")],
        &[("feed.xml", b"<rss>1</rss>"), ("img/cover.webp", b"OLD"), ("sitemap.xml", b"<url/>")],
    ));
    let cur = sealed(
        &[("a.md", "a/index.html", "h-a", b"A")],
        &[
            ("feed.xml", b"<rss>1</rss>"),
            ("img/cover.webp", b"NEW"),
            ("sitemap.xml", b"<url/>"),
            ("img/new.webp", b"NEW2"),
        ],
    );

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.assets, 2, "one changed variant + one new variant, not all four outputs");
    assert!(set.pages.is_empty(), "assets are never pages");
}

/// The R1 safety valve. A page carried through a build without a source hash
/// (a cloud deferral, or a manifest predating page hashing) must not be
/// guessed at: on a watch-loop rebuild most of a large
/// site is skipped, so guessing "edited" or "deleted" would report most of the
/// site. It is classified by output alone.
#[test]
fn carried_page_missing_source_hash_is_never_edited_or_deleted() {
    let prev = snapshot(&sealed(
        &[
            ("stable.md", "stable/index.html", "h-s", b"S"),
            ("moved.md", "moved/index.html", "h-m", b"M"),
        ],
        &[],
    ));

    // Rebuild the manifest with the mappings but WITHOUT the source hashes —
    // exactly what a missing carry-forward leaves behind.
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, out, bytes) in [
        ("stable.md", "stable/index.html", &b"S"[..]),
        ("moved.md", "moved/index.html", &b"M-restyled"[..]),
    ] {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
    }
    let cur = pending.seal();
    assert!(cur.sources().is_empty(), "the gap this test is about");

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.edited, 0, "a hash gap must never read as an author edit");
    assert_eq!(set.deleted, 0, "a hash gap must never read as a deletion");
    assert_eq!(set.added, 0, "the page was published before; it is not new");
    assert_eq!(verb_of(&set, "stable.md"), None, "same output ⇒ no verb at all");
    assert_eq!(
        verb_of(&set, "moved.md"),
        Some(PageVerb::Restyled),
        "output moved ⇒ the honest verb is restyled"
    );
}

/// The reason the fourth verb exists. A one-key `config.toml` edit re-renders
/// every page while the author changed nothing; classified through the render
/// hash (`FacadeCache`), that reports "413 edited". Source hashes are stable
/// across it, so it must read as a restyle no matter how many pages move.
#[test]
fn config_change_is_restyled_not_edited() {
    let pages_before: Vec<(&str, &str, &str, &[u8])> = vec![
        ("a.md", "a/index.html", "h-a", b"<article class=\"narrow\">A</article>"),
        ("b.md", "b/index.html", "h-b", b"<article class=\"narrow\">B</article>"),
        ("c.md", "c/index.html", "h-c", b"<article class=\"narrow\">C</article>"),
    ];
    // Same source hashes; every output moved because the template did.
    let pages_after: Vec<(&str, &str, &str, &[u8])> = vec![
        ("a.md", "a/index.html", "h-a", b"<article class=\"wide\">A</article>"),
        ("b.md", "b/index.html", "h-b", b"<article class=\"wide\">B</article>"),
        // ...and one page the author really did edit, which must stay visible.
        ("c.md", "c/index.html", "h-c-EDITED", b"<article class=\"wide\">C rewritten</article>"),
    ];

    let prev = snapshot(&sealed(&pages_before, &[]));
    let set = classify(Some(&prev), sealed(&pages_after, &[]).site_hashes_view());

    assert_eq!(set.edited, 1, "only the page whose SOURCE moved is an edit");
    assert_eq!(verb_of(&set, "c.md"), Some(PageVerb::Edited));
    assert_eq!(set.restyled, 2, "the rest are restyles, however many there are");
    assert_eq!((set.added, set.deleted), (0, 0));
}

/// A page that was mapped WITHOUT a source hash at the last publish, then
/// deleted. `from_sealed` drops such a page from `sources`, so a deletion loop
/// walking `sources` cannot see it: the publish removes the page from the live
/// site while the change set reports nothing being deleted. Under-reporting is
/// the direction the author cannot correct, so this is the one that matters.
#[test]
fn deletion_is_reported_even_when_the_page_was_never_hashed() {
    // Previous publish: two pages mapped, NEITHER hashed — a manifest written
    // before page hashing existed, or a rebuild whose carry-forward found
    // nothing.
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, out, bytes) in
        [("keep.md", "keep/index.html", &b"K"[..]), ("gone.md", "gone/index.html", &b"G"[..])]
    {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
    }
    let prev = snapshot(&pending.seal());
    assert!(prev.sources.is_empty(), "the precondition this test is about");
    assert_eq!(prev.source_to_output.len(), 2, "but both pages ARE mapped");

    // The author deletes gone.md.
    let cur = sealed(&[("keep.md", "keep/index.html", "h-k", b"K")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!(set.deleted, 1, "the removed page must be reported");
    assert_eq!(verb_of(&set, "gone.md"), Some(PageVerb::Deleted));
    assert!(!set.is_empty(), "a publish that removes a page is not empty");
}

/// An output that was live and is gone, with no page behind it — a dropped
/// image variant, a removed rendition, an orphaned card. `assets` walks the
/// CURRENT files and is structurally blind to it, so without a separate count
/// a publish whose only effect is removal reported itself as empty.
#[test]
fn removed_assets_are_counted_so_a_removal_only_publish_is_not_empty() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h-a", b"A")],
        &[("img/old.webp", &b"OLD"[..]), ("feed.xml", &b"F"[..])],
    ));
    // Same page, byte-identical; the variant is gone.
    let cur = sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[("feed.xml", &b"F"[..])]);

    let set = classify(Some(&prev), cur.site_hashes_view());

    assert_eq!((set.added, set.edited, set.deleted, set.restyled), (0, 0, 0, 0));
    assert_eq!(set.assets, 0, "nothing in the current output changed");
    assert_eq!(set.removed_assets, 1, "but one output will be removed");
    assert!(!set.is_empty(), "a publish that removes a file is not 'nothing'");
}

/// Degraded mode knows nothing, which is not the same as knowing nothing will
/// change. `is_empty()` must not turn an absence of data into a claim.
#[test]
fn an_unclassified_change_set_is_unknown_not_empty() {
    let set = classify(None, sealed(&[("a.md", "a/index.html", "h-a", b"A")], &[]).site_hashes_view());

    assert!(!set.classified);
    assert!(!set.is_empty(), "unclassified is unknown, never 'nothing will change'");
}

// ── diff_hashes: the plain-map core classify and deploy::history share ────

#[test]
fn diff_hashes_reports_added_edited_and_deleted_over_plain_maps() {
    let previous = HashMap::from([
        ("stable.md".to_string(), "h-stable".to_string()),
        ("old.md".to_string(), "h-old".to_string()),
    ]);
    let current = HashMap::from([
        ("stable.md".to_string(), "h-stable".to_string()),
        ("new.md".to_string(), "h-new".to_string()),
    ]);

    let mut changed = diff_hashes(&previous, &current);
    changed.sort_by(|a, b| a.source_path.cmp(&b.source_path));

    assert_eq!(
        changed,
        vec![
            ChangedPage { source_path: "new.md".to_string(), verb: PageVerb::Added },
            ChangedPage { source_path: "old.md".to_string(), verb: PageVerb::Deleted },
        ]
    );
}

#[test]
fn diff_hashes_reports_edited_when_the_hash_moves() {
    let previous = HashMap::from([("a.md".to_string(), "old".to_string())]);
    let current = HashMap::from([("a.md".to_string(), "new".to_string())]);

    let changed = diff_hashes(&previous, &current);

    assert_eq!(changed, vec![ChangedPage { source_path: "a.md".to_string(), verb: PageVerb::Edited }]);
}

#[test]
fn diff_hashes_is_silent_about_an_unchanged_path() {
    let previous = HashMap::from([("a.md".to_string(), "h".to_string())]);
    let current = HashMap::from([("a.md".to_string(), "h".to_string())]);

    assert!(diff_hashes(&previous, &current).is_empty());
}

// ── Removed public addresses ──

/// Files moss generates (a feed, calendar files, QR codes) that this build no
/// longer produces are not pages the author wrote: none is a removed address.
#[test]
fn a_generated_file_no_longer_produced_is_not_a_removed_address() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A")],
        &[("feed.xml", &b"F"[..]), ("a/event.ics", &b"E"[..]), ("calendar.ics", &b"C"[..]), ("qr/a.svg", &b"Q"[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    assert_eq!(removed_of(&prev, &cur), []);
}

#[test]
fn a_page_whose_source_was_deleted_is_author_removed() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A"), ("b.md", "b/index.html", "h", b"B")],
        &[],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    assert_eq!(removed_of(&prev, &cur), [("b/index.html".to_string(), RemovalReason::AuthorRemoved)]);
}

/// The source is still there but its address moved and nothing answers at the
/// old one: the author did not ask for that 404.
#[test]
fn a_moved_page_with_no_stub_is_unexplained_and_with_a_stub_is_not_removed() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h", b"A")], &[]));

    let bare = sealed(&[("a.md", "b/index.html", "h", b"A")], &[]);
    assert_eq!(removed_of(&prev, &bare), [("a/index.html".to_string(), RemovalReason::Unexplained)]);

    let stubbed = sealed(&[("a.md", "b/index.html", "h", b"A")], &[("a/index.html", &b"redirect"[..])]);
    assert!(removed_of(&prev, &stubbed).is_empty(), "an old address the build still serves is not removed");
}

/// An author's HTML file is a page they wrote; a PDF beside it is a download.
#[test]
fn a_deleted_html_file_is_author_removed_and_a_deleted_download_is_not_named() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["docs/a.html", "docs/a.pdf"], &[]));
    let cur = sealed_with_assets(&[], &[], &[], &[]);

    assert_eq!(removed_of(&prev, &cur), [("docs/a.html".to_string(), RemovalReason::AuthorRemoved)]);
}

#[test]
fn an_html_file_that_still_exists_but_is_not_shipped_is_unexplained() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["docs/a.html"], &[]));
    let cur = sealed_with_assets(&[], &[], &[], &["docs/a.html"]);

    assert_eq!(removed_of(&prev, &cur), [("docs/a.html".to_string(), RemovalReason::Unexplained)]);
}

/// A record from before `asset_source_to_output` cannot say an HTML file was
/// the author's, so its removal goes unnamed until the next publish records it.
#[test]
fn a_record_that_predates_asset_sources_names_no_html_file() {
    let mut prev = snapshot(&sealed_with_assets(&[("a.md", "a/index.html", "h", b"A")], &[], &["docs/a.html"], &[]));
    prev.asset_source_to_output = None;
    let cur = sealed_with_assets(&[("a.md", "a/index.html", "h", b"A")], &[], &[], &[]);

    assert_eq!(removed_of(&prev, &cur), []);
}

/// A prebuilt upload's record has no sources at all: every HTML file it
/// served counts as a page, and nothing can explain losing one.
#[test]
fn a_prebuilt_records_html_files_count_as_pages_with_no_explanation() {
    let mut prev = snapshot(&sealed_with_assets(&[], &[("old.html", b"O"), ("old.css", b"C")], &[], &[]));
    prev.asset_source_to_output = None;
    let cur = sealed_with_assets(&[], &[], &[], &[]);

    assert_eq!(removed_of(&prev, &cur), [("old.html".to_string(), RemovalReason::Unexplained)]);
}

/// An alias the build skips (its target is outside the folder) is still in
/// the folder at the address a record with no sources served it at.
#[test]
fn a_skipped_file_at_its_old_address_is_still_in_the_folder_against_a_record_without_sources() {
    let mut prev = snapshot(&sealed_with_assets(&[], &[("scales.html", b"S"), ("old.html", b"O")], &[], &[]));
    prev.asset_source_to_output = None;
    let cur = sealed_with_assets(&[], &[], &[], &["scales.html"]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));
    let causes: Vec<(String, RemovalCause)> = pending_removals(&removed, None).into_iter().map(|p| (p.path, p.cause)).collect();
    assert_eq!(
        causes,
        [
            ("old.html".to_string(), RemovalCause::Generated),
            ("scales.html".to_string(), RemovalCause::StillInFolder { source: "scales.html".to_string() }),
        ]
    );
}

#[test]
fn internal_files_are_never_public_addresses_and_the_list_is_sorted() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A"), ("z.md", "z/index.html", "h", b"Z"), ("b.md", "b/index.html", "h", b"B")],
        &[("_moss/og/card.png", &b"x"[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    assert_eq!(
        removed_of(&prev, &cur),
        [("b/index.html".to_string(), RemovalReason::AuthorRemoved), ("z/index.html".to_string(), RemovalReason::AuthorRemoved)]
    );
}

/// An older build copied a digest sidecar into a generated asset directory.
/// Nobody links to it, so losing it must not stop a publish.
#[test]
fn a_vanished_internal_sidecar_never_refuses_the_publish() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A")],
        &[("jupyter/.moss-archive-sha256", &b"0"[..]), (".moss-build-stamp", &b"1"[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));
    assert!(pending_removals(&removed, None).is_empty(), "{removed:?}");
    assert_eq!(removed_public_paths(&prev, &cur.files()), Vec::<String>::new());
    assert_eq!(classify(Some(&prev), cur.site_hashes_view()).removed_assets, 2, "still counted as removed output");
}

#[test]
fn a_vanished_page_still_refuses_beside_an_internal_sidecar_and_a_dotfile() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A"), ("b.md", "jupyter/index.html", "h", b"B")],
        &[("jupyter/.moss-archive-sha256", &b"0"[..]), (".well-known/security.txt", &b"s"[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    let pending: Vec<String> = pending_removals(&removed_addresses(&prev, cur.site_hashes_view(), |_| true), None)
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert_eq!(pending, ["jupyter/index.html"]);
}

/// `removed_assets` is what the desktop app has always read: every vanished
/// non-page output including `_moss/`, from the own-target record, never a
/// page. It is not derived from the address list.
#[test]
fn removed_assets_counts_every_vanished_non_page_output_including_internal_ones() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A"), ("b.md", "b/index.html", "h", b"B")],
        &[("feed.xml", &b"F"[..]), ("_moss/og/c.png", &b"I"[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view()).with_removed(removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur)));

    assert_eq!(set.removed_assets, 2, "the removed page is a Deleted verb; the internal card still counts");
    assert_eq!(set.removed.len(), 1, "the list holds the page only");
}

#[test]
fn a_publish_removing_only_internal_files_is_not_empty() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h", b"A")], &[("_moss/og/c.png", &b"I"[..])]));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    let set = classify(Some(&prev), cur.site_hashes_view()).with_removed(removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur)));

    assert!(set.removed.is_empty());
    assert!(!set.is_empty(), "a deleted file is still something to publish");
}

#[test]
fn a_set_with_only_removed_addresses_is_not_empty() {
    let set = ChangeSet {
        classified: true,
        removed: vec![RemovedAddress { path: "old/index.html".into(), reason: RemovalReason::Unexplained, moved_to: None, source: None }],
        ..ChangeSet::default()
    };
    assert!(!set.is_empty());
}

/// Removed addresses are attached to whatever set results, including the
/// unclassified one a missing own-target record yields.
#[test]
fn removed_addresses_ride_on_an_unclassified_set_too() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h", b"A")], &[]));
    let cur = sealed(&[], &[]);

    let set = classify(None, cur.site_hashes_view()).with_removed(removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur)));

    assert!(!set.classified);
    assert_eq!(set.removed.len(), 1);
    assert_eq!(set.removed_assets, 0, "an unclassified set shows no count from another target's record");
}

#[test]
fn removed_addresses_serialize_snake_case_and_omit_an_absent_moved_to() {
    let bare = RemovedAddress { path: "a".into(), reason: RemovalReason::AuthorRemoved, moved_to: None, source: None };
    assert_eq!(serde_json::to_value(bare).unwrap(), serde_json::json!({"path": "a", "reason": "author_removed"}));
    let moved = RemovedAddress { path: "a/".into(), reason: RemovalReason::Unexplained, moved_to: Some("b/".into()), source: None };
    assert_eq!(
        serde_json::to_value(moved).unwrap(),
        serde_json::json!({"path": "a/", "reason": "unexplained", "moved_to": "b/"})
    );
}

/// The page is still in the folder and now publishes elsewhere with nothing
/// at the old address: unexplained, and the removal says where it went.
#[test]
fn a_moved_page_with_no_stub_records_where_it_went() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h", b"A")], &[]));
    let cur = sealed(&[("a.md", "b/index.html", "h", b"A")], &[]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));

    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].moved_to.as_deref(), Some("b/index.html"));
    assert_eq!(removed[0].reason, RemovalReason::Unexplained);
}

/// A note renamed on disk keeps its address through a redirect stub, so
/// nothing is removed at all.
#[test]
fn a_renamed_source_with_a_stub_at_the_old_address_is_not_removed() {
    let prev = snapshot(&sealed(&[("old-name.md", "old/index.html", "h", b"A")], &[]));
    let cur = sealed(
        &[("new-name.md", "new/index.html", "h", b"A")],
        &[("old/index.html", &b"redirect"[..])],
    );

    assert!(removed_of(&prev, &cur).is_empty());
}

/// The recorded source rides on the removal, so a consumer can say "still in
/// your folder".
#[test]
fn a_removal_carries_the_recorded_source() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["docs/a.html"], &[]));
    let cur = sealed_with_assets(&[], &[], &[], &["docs/a.html"]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].source.as_deref(), Some("docs/a.html"));
}

/// A video that used to ship an adaptive ladder and now ships none (its own
/// bitrate is too low for the widest rung its size allows): the ladder files
/// are generated renditions with no recorded source, while the video and its
/// source are both still there. Pins what the removal gate is told.
#[test]
fn a_ladder_dropped_from_a_video_that_is_still_published_is_not_an_unexplained_removal() {
    let prev = snapshot(&sealed_with_assets(
        &[],
        &[("clips/demo.hls/master.m3u8", &b"M"[..]), ("clips/demo.hls/v0.m4s", &b"V"[..])],
        &["clips/demo.mp4"],
        &[],
    ));
    let cur = sealed_with_assets(&[], &[], &["clips/demo.mp4"], &[]);

    assert_eq!(removed_of(&prev, &cur), []);
}

/// A video served under another extension keeps `<stem>.hls` as its ladder
/// directory, so its dropped ladder is just as much a rendition.
#[test]
fn a_webm_video_that_loses_its_ladder_is_not_a_removal() {
    let prev = snapshot(&sealed_with_assets(&[], &[("clips/demo.hls/master.m3u8", &b"M"[..])], &["clips/demo.webm"], &[]));
    let cur = sealed_with_assets(&[], &[], &["clips/demo.webm"], &[]);

    assert_eq!(removed_of(&prev, &cur), []);
}

/// A ladder that loses one rung is as much a regenerated rendition as one
/// that vanished whole, so the master staying published changes nothing.
#[test]
fn a_ladder_that_loses_only_its_top_rung_is_not_a_removal() {
    let prev = snapshot(&sealed_with_assets(
        &[],
        &[
            ("clips/demo.hls/master.m3u8", &b"M"[..]),
            ("clips/demo.hls/v1.m3u8", &b"P"[..]),
            ("clips/demo.hls/v1.m4s", &b"S"[..]),
        ],
        &["clips/demo.mp4"],
        &[],
    ));
    let cur = sealed_with_assets(&[], &[("clips/demo.hls/master.m3u8", &b"M"[..])], &["clips/demo.mp4"], &[]);

    assert_eq!(removed_of(&prev, &cur), []);
}

fn files_of(m: &crate::build::manifest::SealedManifest) -> HashMap<String, String> {
    m.files().into_owned()
}

/// A picture embedded on a page gets a `.webp` derivative; a redesign stops
/// embedding it, the picture stays in the folder and stays served.
#[test]
fn a_derivative_whose_source_is_still_served_is_kept() {
    let prev = snapshot(&sealed_with_assets(&[], &[("photo-2.webp", b"W"), ("photo-2.w800.webp", b"R")], &["photo-2.jpg"], &[]));
    let cur = sealed_with_assets(&[], &[], &["photo-2.jpg"], &[]);

    assert_eq!(
        crate::build::feeds::kept_addresses::kept_derivatives(&prev, &files_of(&cur)),
        [
            ("photo-2.w800.webp".to_string(), "photo-2.jpg".to_string()),
            ("photo-2.webp".to_string(), "photo-2.jpg".to_string()),
        ]
    );
}

#[test]
fn a_derivative_this_build_still_produces_is_not_kept() {
    let prev = snapshot(&sealed_with_assets(&[], &[("photo-2.webp", b"W")], &["photo-2.jpg"], &[]));
    let cur = sealed_with_assets(&[], &[("photo-2.webp", b"W")], &["photo-2.jpg"], &[]);
    assert!(crate::build::feeds::kept_addresses::kept_derivatives(&prev, &files_of(&cur)).is_empty());
}

/// Nothing is left to redirect to, and the author deleted the picture: the
/// derivative goes with it, and neither is a page.
#[test]
fn a_derivative_of_a_deleted_picture_is_not_kept_or_named() {
    let prev = snapshot(&sealed_with_assets(&[], &[("photo-2.webp", b"W")], &["photo-2.jpg"], &[]));
    let cur = sealed_with_assets(&[], &[], &[], &[]);

    assert!(crate::build::feeds::kept_addresses::kept_derivatives(&prev, &files_of(&cur)).is_empty());
    assert_eq!(removed_of(&prev, &cur), []);
}

/// A webp that is not cut from any recorded picture is a generated file.
#[test]
fn a_webp_with_no_picture_behind_it_is_not_kept() {
    let prev = snapshot(&sealed_with_assets(&[], &[("cover.webp", b"W")], &[], &[]));
    let cur = sealed_with_assets(&[], &[], &[], &[]);
    assert!(crate::build::feeds::kept_addresses::kept_derivatives(&prev, &files_of(&cur)).is_empty());
    assert_eq!(removed_of(&prev, &cur), []);
}

/// An HTML file moved with its bytes loses its recorded source, which reads
/// as a deletion. The same bytes served at an address the last publish did
/// not serve are that file, moved: the publish asks for the redirect.
#[test]
fn a_moved_html_file_is_a_move_not_a_deletion() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["review/old/plan.html"], &[]));
    let cur = sealed_with_assets(&[], &[], &["review/client/old/plan.html"], &[]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));
    assert_eq!(removed_of(&prev, &cur), [("review/old/plan.html".to_string(), RemovalReason::Unexplained)]);
    let pending = pending_removals(&removed, None);
    assert_eq!(pending[0].cause, RemovalCause::Moved { to: "/review/client/old/plan.html".to_string() });
    let line = crate::deploy::removal_gate::pending_line(&pending[0]);
    assert!(line.contains(r#"add "/review/old/plan.html" = "/review/client/old/plan.html" under [redirects]"#), "{line}");
}

/// Bytes the last publish already served elsewhere are not a new home.
#[test]
fn a_deleted_file_whose_bytes_were_already_served_elsewhere_stays_a_deletion() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["a.html", "b.html"], &[]));
    let cur = sealed_with_assets(&[], &[], &["b.html"], &[]);

    assert_eq!(removed_of(&prev, &cur), [("a.html".to_string(), RemovalReason::AuthorRemoved)]);
}

/// When the bytes arrive at several addresses, the one with the same name wins.
#[test]
fn a_move_prefers_the_arrival_with_the_same_name() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["old/plan.html"], &[]));
    let cur = sealed_with_assets(&[], &[], &["new/copy.html", "new/plan.html"], &[]);

    let moved: Vec<_> = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur)).into_iter().map(|r| r.moved_to).collect();
    assert_eq!(moved, [Some("new/plan.html".to_string())]);
}

/// A move is the same bytes, not the same name.
#[test]
fn a_new_file_with_other_bytes_is_not_where_a_deleted_one_went() {
    let prev = snapshot(&sealed_with_assets(&[], &[], &["old/plan.html"], &[]));
    let cur = sealed_with_assets(&[], &[("new/plan.html", b"other")], &[], &[]);

    assert_eq!(removed_of(&prev, &cur), [("old/plan.html".to_string(), RemovalReason::AuthorRemoved)]);
}

/// A page's rendered bytes are not its identity: its uid is, and a page whose
/// source is gone stays the author's removal even if a new page renders alike.
#[test]
fn a_deleted_page_is_not_moved_by_a_new_page_that_renders_alike() {
    let prev = snapshot(&sealed(&[("a.md", "a/index.html", "h1", b"same")], &[]));
    let cur = sealed(&[("b.md", "b/index.html", "h2", b"same")], &[]);

    assert_eq!(removed_of(&prev, &cur), [("a/index.html".to_string(), RemovalReason::AuthorRemoved)]);
}

/// Removing the last form stops `/_moss/commerce.json` being written when the
/// site has no `[services.forms]` either; the publish must not be refused for it.
#[test]
fn a_vanished_form_description_never_refuses_the_publish() {
    let prev = snapshot(&sealed(
        &[("a.md", "a/index.html", "h", b"A")],
        &[("_moss/commerce.json", &br#"{"forms":{}}"#[..])],
    ));
    let cur = sealed(&[("a.md", "a/index.html", "h", b"A")], &[]);

    let removed = removed_addresses(&prev, cur.site_hashes_view(), in_build(&cur));
    assert!(removed.is_empty(), "{removed:?}");
    assert!(pending_removals(&removed, None).is_empty());
    assert_eq!(removed_public_paths(&prev, &cur.files()), Vec::<String>::new());
}

/// An asset the last publish served under its disk's decomposed spelling and
/// this build serves composed is the same file at its one address now, not a
/// removal the publish must refuse.
#[test]
fn a_decomposed_address_now_served_composed_is_not_a_removal() {
    let cur = sealed_with_assets(&[("a.md", "a/index.html", "h-a", b"A")], &[], &["images/cre\u{300}me.png"], &[]);
    assert!(cur.files().contains_key("images/cr\u{e8}me.png"));
    let mut prev = snapshot(&cur);
    let bytes = prev.files.remove("images/cr\u{e8}me.png").unwrap();
    prev.files.insert("images/cre\u{300}me.png".into(), bytes);
    assert_eq!(removed_of(&prev, &cur), vec![]);
}

/// A file that becomes members-only keeps answering at its address, so it is
/// not a removed address; one that was members-only and is now served to
/// everyone is reported as opened, which refuses the publish.
#[test]
fn becoming_members_only_is_not_a_removal_and_becoming_public_is_opened() {
    let page = ("a.md", "a/index.html", "h", &b"A"[..]);
    let open = sealed(&[page], &[("map/rows.csv", &b"rows"[..])]);
    let gated = sealed(&[page], &[("_gated/map/rows.csv", &b"rows"[..]), ("_gated/a/index.html", &b"A whole"[..])]);

    assert_eq!(removed_of(&snapshot(&open), &gated), []);
    assert_eq!(
        removed_of(&snapshot(&gated), &open),
        [("a/index.html".to_string(), RemovalReason::Opened), ("map/rows.csv".to_string(), RemovalReason::Opened)]
    );
    assert_eq!(pending_removals(&removed_addresses(&snapshot(&gated), open.site_hashes_view(), |_| true), None).len(), 2);
    assert_eq!(removed_of(&snapshot(&gated), &gated), []);
}

fn rendition_files(entries: &[(&str, &str)]) -> HashMap<String, String> {
    entries.iter().map(|(p, e)| (p.to_string(), e.to_string())).collect()
}

fn published_rendition(path: &str, entry: &str, key: &str) -> PublishedSnapshot {
    PublishedSnapshot {
        files: rendition_files(&[(path, entry)]),
        derivations: rendition_files(&[(path, key)]),
        ..Default::default()
    }
}

#[test]
fn a_re_encode_under_the_published_key_keeps_the_served_entry() {
    let published = published_rendition("v.mp4", "100644:old", "k1");
    let mut files = rendition_files(&[("v.mp4", "100644:new"), ("index.html", "100644:page")]);
    let kept = keep_published_renditions(&mut files, &rendition_files(&[("v.mp4", "k1")]), Some(&published));
    assert_eq!(files["v.mp4"], "100644:old");
    assert_eq!(files["index.html"], "100644:page");
    assert_eq!(kept, rendition_files(&[("v.mp4", "100644:new")]));
}

#[test]
fn a_changed_key_or_no_record_sends_the_new_rendition() {
    let published = published_rendition("v.mp4", "100644:old", "k1");
    for (derivations, record) in [(rendition_files(&[("v.mp4", "k2")]), Some(&published)), (rendition_files(&[("v.mp4", "k1")]), None)] {
        let mut files = rendition_files(&[("v.mp4", "100644:new")]);
        assert!(keep_published_renditions(&mut files, &derivations, record).is_empty());
        assert_eq!(files["v.mp4"], "100644:new");
    }
}

#[test]
fn a_rendition_the_host_lacks_one_file_of_is_sent_whole() {
    let ladder = [("v.mp4", "k1"), ("v.hls/master.m3u8", "k1"), ("v.hls/720/seg0.ts", "k1"), ("w.mp4", "k2")];
    let derivations = rendition_files(&ladder);
    let mut files: HashMap<String, String> = ladder.iter().map(|(p, _)| (p.to_string(), format!("100644:old-{p}"))).collect();
    let mut kept: HashMap<String, String> = ladder.iter().map(|(p, _)| (p.to_string(), format!("100644:new-{p}"))).collect();

    assert!(restore_needed(&mut files, &mut kept, &derivations, ["v.hls/720/seg0.ts", "index.html"]));
    for (path, _) in &ladder[..3] {
        assert_eq!(files[*path], format!("100644:new-{path}"), "{path} goes with the rest of its rendition");
    }
    assert_eq!(files["w.mp4"], "100644:old-w.mp4");
    assert_eq!(kept, rendition_files(&[("w.mp4", "100644:new-w.mp4")]));
    assert!(!restore_needed(&mut files, &mut kept, &derivations, ["index.html"]));
}

/// The dry run counts what the publish sends: a rendition encoded again under
/// the key the last publish served is not an upload.
#[test]
fn the_upload_count_leaves_out_a_kept_rendition() {
    use crate::build::coordinator::{apply, EmitMessage};
    use crate::build::manifest::HashBucket;
    let mut pending = PendingManifest::new(SiteHashes::default());
    apply(&mut pending, EmitMessage::File { rel_path: "v.mp4".into(), hash: "bbbb".into(), bucket: HashBucket::VideoOutputs, oid: None });
    apply(&mut pending, EmitMessage::Derived { rel_path: "v.mp4".into(), key: "k1".into() });
    let current = pending.seal();

    assert_eq!(upload_count(&published_rendition("v.mp4", "100644:aaaa", "k1"), current.site_hashes_view()), 0);
    assert_eq!(upload_count(&published_rendition("v.mp4", "100644:aaaa", "k0"), current.site_hashes_view()), 1);
}

#[test]
fn a_derivation_key_follows_the_bytes_it_was_bound_to() {
    use crate::build::coordinator::{apply, EmitMessage};
    use crate::build::manifest::HashBucket;
    let file = |hash: &str| EmitMessage::File { rel_path: "v.mp4".into(), hash: hash.into(), bucket: HashBucket::VideoOutputs, oid: None };
    let derived = |path: &str| EmitMessage::Derived { rel_path: path.into(), key: "k1".into() };

    let mut first = PendingManifest::new(SiteHashes::default());
    apply(&mut first, derived("v.mp4"));
    apply(&mut first, file("aaaa"));
    assert!(first.seal().derivations().is_empty(), "a key sent before its bytes binds to nothing");

    let mut first = PendingManifest::new(SiteHashes::default());
    apply(&mut first, file("aaaa"));
    apply(&mut first, derived("v.mp4"));
    let first = first.seal();
    assert_eq!(first.derivations(), &rendition_files(&[("v.mp4", "k1")]));

    // The next build registers the same bytes without a key: the key stays.
    let mut same = PendingManifest::new(first.site_hashes_view().clone());
    apply(&mut same, file("aaaa"));
    let same = same.seal();
    assert_eq!(same.derivations(), &rendition_files(&[("v.mp4", "k1")]));

    // Other bytes at the path, with no key of their own: the key goes.
    let mut other = PendingManifest::new(same.site_hashes_view().clone());
    apply(&mut other, file("bbbb"));
    assert!(other.seal().derivations().is_empty());
}

#[test]
fn the_publish_record_keeps_the_sealed_derivations() {
    use crate::build::coordinator::{apply, EmitMessage};
    let mut pending = PendingManifest::new(SiteHashes::default());
    apply(&mut pending, EmitMessage::File { rel_path: "v.mp4".into(), hash: "aaaa".into(), bucket: crate::build::manifest::HashBucket::VideoOutputs, oid: None });
    apply(&mut pending, EmitMessage::Derived { rel_path: "v.mp4".into(), key: "k1".into() });
    let record = PublishedSnapshot::from_sealed(&pending.seal(), "moss:test", "2026-01-01T00:00:00Z".into());
    assert_eq!(record.derivations, rendition_files(&[("v.mp4", "k1")]));
}

/// Only a page this build held back as a drive's copy is gone for that reason.
/// `Chapter 2.md` beside `Chapter.md` is a page of its own: losing its output
/// is unexplained, and the gate refuses it.
#[test]
fn a_page_is_gone_as_a_held_copy_only_when_the_build_held_it() {
    let rows = [("Chapter.md", "chapter/index.html", "h", &b"C"[..]), ("Chapter 2.md", "chapter-2/index.html", "h", &b"D"[..]), ("About 2.md", "about-2/index.html", "h", &b"A"[..])];
    let prev = snapshot(&sealed(&rows, &[]));
    let mut pending = PendingManifest::new(SiteHashes::default());
    let sp = ServedPath::from_source("chapter/index.html").unwrap();
    pending.register(&sp, b"C", crate::build::manifest::HashBucket::Files);
    pending.register_source_mapping("Chapter.md".into(), &sp);
    pending.register_held_copies(["About 2.md".to_string()]);
    let cur = pending.seal();

    let mut removed: Vec<(String, RemovalReason)> =
        removed_addresses(&prev, cur.site_hashes_view(), |_| true).into_iter().map(|r| (r.path, r.reason)).collect();
    removed.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        removed,
        [("about-2/index.html".to_string(), RemovalReason::HeldCopy), ("chapter-2/index.html".to_string(), RemovalReason::Unexplained)]
    );
}

/// The settings a site publishes for its host and its scripts, each changed alone.
#[test]
fn a_changed_published_setting_is_something_to_publish() {
    for path in ["_moss/members.json", "_moss/commerce.json", "_moss/comments.json", "_moss/extensions/booking.json"] {
        let before = snapshot(&sealed(&[], &[(path, b"{}")]));
        let same = classify(Some(&before), sealed(&[], &[(path, b"{}")]).site_hashes_view());
        assert!(same.is_empty(), "{path}: {same:?}");
        let changed = classify(Some(&before), sealed(&[], &[(path, b"{\"a\":1}")]).site_hashes_view());
        assert_eq!((changed.assets, changed.is_empty()), (1, false), "{path}");
    }
}

/// The publish keeps the served encode, so the same video encoded again is
/// nothing to publish, however often the folder is built.
#[test]
fn a_re_encode_under_the_published_key_is_nothing_to_publish() {
    let published = published_rendition("v.mp4", "100644:old", "k1");
    let current = |key: &str| SiteHashes {
        files: rendition_files(&[("v.mp4", "100644:new")]),
        derivations: rendition_files(&[("v.mp4", key)]),
        ..Default::default()
    };
    assert!(classify(Some(&published), &current("k1")).is_empty());
    assert_eq!(classify(Some(&published), &current("k2")).assets, 1);
}

/// A file only moss's service is sent counts when it is new, changed or gone.
/// A record that never kept them is no evidence of a change.
#[test]
fn a_file_only_the_service_is_sent_counts_when_it_differs() {
    let sent = |entries: &[(&str, &str)]| Some(rendition_files(entries));
    let count = |before: Option<HashMap<String, String>>, now: Option<HashMap<String, String>>| {
        let record = PublishedSnapshot { service_entries: before, ..Default::default() };
        classify(Some(&record), &SiteHashes { service_entries: now, ..Default::default() }).assets
    };
    let sender = ".moss-email/sender.json";
    assert_eq!(count(sent(&[]), sent(&[(sender, "a")])), 1);
    assert_eq!(count(sent(&[(sender, "a")]), sent(&[(sender, "b")])), 1);
    assert_eq!(count(sent(&[(sender, "a")]), sent(&[])), 1);
    assert_eq!(count(sent(&[(sender, "a")]), sent(&[(sender, "a")])), 0);
    assert_eq!(count(None, sent(&[(sender, "a")])), 0);
}
