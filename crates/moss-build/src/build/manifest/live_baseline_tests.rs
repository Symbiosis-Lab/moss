//! Tests for reading what is live out of the publish records.
//!
//! Two hazards, and every test here is about one of them.
//!
//! - **Absent must never be substituted for unreadable.** A build that cannot
//!   read the record and pretends nothing was published emits no forwarding
//!   stub for a page it renamed (a permanent 404) and rewrites a published
//!   note's identity on a coin flip (no undo). That is the uid-remint bug.
//! - **The pre-fix copy of the whole article map must leave** — but only
//!   once something else holds what it says.

use super::*;
use crate::build::manifest::published_record;

fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// A record as a landed publish writes it: which source went to which output,
/// and which note ID was serving there.
fn record(target: &str, pages: &[(&str, &str, &str)]) -> PublishedSnapshot {
    PublishedSnapshot {
        generation_id: "g1".into(),
        target: target.into(),
        published_at: "2026-08-20T00:00:00Z".into(),
        sources: pages.iter().map(|(src, _, _)| ((*src).into(), "h".into())).collect(),
        source_to_output: pages
            .iter()
            .map(|(src, out, _)| ((*src).into(), (*out).into()))
            .collect(),
        files: pages.iter().map(|(_, out, _)| ((*out).into(), "h".into())).collect(),
        uids: pages.iter().map(|(src, _, uid)| ((*src).into(), (*uid).into())).collect(),
        triples: None,
        asset_source_to_output: None,
        page_stubs: Default::default(),
        ..Default::default()
    }
}

/// A record as `record_landed` writes it since the triples migration: `triples` populated
/// directly from the same source `record`'s `uids`/`source_to_output` came
/// from, so there is nothing to join.
fn record_with_triples(target: &str, pages: &[(&str, &str, &str)]) -> PublishedSnapshot {
    let mut snap = record(target, pages);
    snap.triples = Some(
        pages
            .iter()
            .map(|(src, out, uid)| LiveEntry {
                uid: (*uid).into(),
                url: crate::build::scan::article_map::to_pretty_url(out),
                source_path: (*src).into(),
                title: String::new(),
            })
            .collect(),
    );
    snap
}

/// The pre-fix file: a serialized `ArticleMap`, keyed by pretty URL.
fn legacy_bytes(pages: &[(&str, &str, &str)]) -> String {
    let mut map = ArticleMap::default();
    for (url, source_path, uid) in pages {
        map.articles.insert(
            (*url).to_string(),
            crate::build::scan::article_map::ArticleInfo {
                source_path: (*source_path).to_string(),
                title: "t".into(),
                content: "the whole body".into(),
                html_content: None,
                frontmatter: HashMap::new(),
                url_path: (*url).to_string(),
                date: None,
                tags: vec![],
                uid: Some((*uid).to_string()),
                syndicate: None,
                untitled: false,
                hidden_from_search_engines: false,
            },
        );
    }
    serde_json::to_string(&map).unwrap()
}

// ── Reading ─────────────────────────────────────────────────────────────

/// A folder can publish to more than one host, and a redirect stub is emitted
/// into the one output tree they are all served from — so a URL live at either
/// is a URL someone can have linked to.
#[test]
fn every_targets_record_is_read_into_one_baseline() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    published_record::save(&paths, &record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]))
        .unwrap();
    published_record::save(
        &paths,
        &record("onionpress:abc.onion", &[("b.md", "b/index.html", "bbbb2222")]),
    )
    .unwrap();

    let Baseline::Present(live) = load(&paths) else { panic!("both records are readable") };
    let by_uid = live.urls_by_uid();
    assert_eq!(by_uid.get("aaaa1111"), Some(&"a/"));
    assert_eq!(by_uid.get("bbbb2222"), Some(&"b/"));
}

/// The corrupt-record shape: bytes that are there and do not parse. The caller must
/// be able to tell that apart from "nothing was ever published", because the
/// two license opposite actions.
#[test]
fn a_record_that_does_not_parse_is_unreadable_not_absent() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    std::fs::create_dir_all(paths.deploy_records_dir()).unwrap();
    std::fs::write(paths.deploy_records_dir().join("moss-deadbeef.json"), "not json").unwrap();

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Corrupt));
}

/// A record written before moss recorded note IDs answers nothing, and the file
/// that used to answer is gone. That is not absence — a publish HAS happened —
/// and guessing here is what rewrites a live note's identity.
#[test]
fn a_record_without_note_ids_is_not_absence() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut old = record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]);
    old.uids.clear();
    published_record::save(&paths, &old).unwrap();

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::PredatesUids));
}

/// A site with no pages of its own to track (a lone home page) publishes a
/// record whose `triples` are empty. That record is a baseline saying nothing
/// is tracked, not a missing one: reading it as "predates note IDs" made every
/// later build of such a site report a record the publish had already written.
#[test]
fn a_record_whose_triples_are_empty_is_a_baseline_not_a_missing_one() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let published = record_with_triples("moss:site-1", &[]);
    published_record::save(&paths, &published).unwrap();

    assert_eq!(load(&paths), Baseline::Present(LiveBaseline::default()));
}

/// The ordinary state of a folder nobody has published: provably nothing, which
/// is the one state where the heuristics are allowed to run.
#[test]
fn a_folder_that_never_published_reads_as_absent() {
    let dir = tmp();
    assert_eq!(load(&MossPaths::new(dir.path())), Baseline::Absent);
}

/// A legacy (no-`triples`) record whose `uids` names a source path with no
/// matching `source_to_output` entry is the half-updated shape.
/// Joining it anyway would drop that uid — source path and all — out of the
/// baseline entirely, which is exactly what lets a later duplicate-uid
/// collision fall through to the heuristic and mint a fresh uid (the
/// uid-remint bug, reopened). Since the triples migration, the record defers
/// instead, and the OTHER record's
/// entries do not paper over it — an inconsistent record is unusable for
/// everyone, the same rule `read_legacy`'s `Unreadable` already applies.
#[test]
fn a_half_updated_legacy_record_defers_instead_of_dropping() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut rec = record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]);
    rec.uids.insert("ghost.md".into(), "cccc3333".into());
    published_record::save(&paths, &rec).unwrap();

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Inconsistent));
}

/// A record with `triples` needs no join at all — not even when its legacy
/// `uids`/`source_to_output` pair, if it were consulted, would be incomplete.
/// `triples` is the sole source once it is present; the legacy pair is not
/// read.
#[test]
fn a_record_with_triples_needs_no_join() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut rec = record_with_triples("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]);
    // Deliberately make the legacy pair incomplete — proves it is never
    // consulted once `triples` is `Some`.
    rec.uids.insert("ghost.md".into(), "cccc3333".into());
    published_record::save(&paths, &rec).unwrap();

    let Baseline::Present(live) = load(&paths) else {
        panic!("triples answer directly, with no join to fail")
    };
    assert_eq!(live.entries.len(), 1);
    assert_eq!(live.urls_by_uid().get("aaaa1111"), Some(&"a/"));
}

/// Write triples, read them back: no loss, and the value that comes back out
/// is exactly what was written in.
#[test]
fn triples_round_trip_through_the_record() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let rec = record_with_triples(
        "moss:site-1",
        &[("a.md", "a/index.html", "aaaa1111"), ("b.md", "b/index.html", "bbbb2222")],
    );
    published_record::save(&paths, &rec).unwrap();

    let reloaded = published_record::load_for(&paths, Some("moss:site-1")).unwrap();
    assert_eq!(reloaded.triples, rec.triples);

    let Baseline::Present(live) = load(&paths) else { panic!("readable") };
    let by_uid = live.urls_by_uid();
    assert_eq!(by_uid.get("aaaa1111"), Some(&"a/"));
    assert_eq!(by_uid.get("bbbb2222"), Some(&"b/"));
}

/// [`backfill_triples`] freezes a legacy record's join into `triples`, once,
/// when the pair is decidably complete — so a later read never has to re-join
/// this record.
#[test]
fn a_decidably_complete_legacy_record_is_backfilled_once() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    published_record::save(
        &paths,
        &record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]),
    )
    .unwrap();

    migrate(&paths);

    let backfilled = published_record::load_for(&paths, Some("moss:site-1")).unwrap();
    assert_eq!(
        backfilled.triples,
        Some(vec![LiveEntry {
            uid: "aaaa1111".into(),
            url: "a/".into(),
            source_path: "a.md".into(),
            title: String::new(),
        }]),
        "the join's result is frozen into triples, not left to re-derive every load"
    );
}

/// The other half of that rule: a legacy record whose pair is NOT decidably
/// complete is never backfilled — there is nothing safe to freeze, and
/// persisting the lossy join would make a guess permanent.
#[test]
fn an_inconsistent_legacy_record_is_never_backfilled() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut rec = record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]);
    rec.uids.insert("ghost.md".into(), "cccc3333".into());
    published_record::save(&paths, &rec).unwrap();

    migrate(&paths);

    let still = published_record::load_for(&paths, Some("moss:site-1")).unwrap();
    assert!(still.triples.is_none(), "nothing here was safe to freeze");
    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Inconsistent));
}

/// `paths_by_uid` keeps every claim rather than picking one: two targets that
/// disagree are ambiguity, and `uid_dedup` treats ambiguity as no signal at all
/// rather than as a reason to rewrite a note's identity.
#[test]
fn two_targets_disagreeing_about_a_note_yield_both_paths() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    published_record::save(&paths, &record("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]))
        .unwrap();
    published_record::save(
        &paths,
        &record("onionpress:abc.onion", &[("moved.md", "a/index.html", "aaaa1111")]),
    )
    .unwrap();

    let Baseline::Present(live) = load(&paths) else { panic!("readable") };
    let claims = live.paths_by_uid();
    assert_eq!(claims["aaaa1111"].len(), 2);
}

/// Two targets whose records name different uids for one page (a stamp that
/// failed after one publish) agree on the earliest-landed one, whichever
/// record the folder lists first.
#[test]
fn the_earliest_landed_record_names_a_pages_uid() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut later = record_with_triples("moss:site-1", &[("a.md", "a/index.html", "bbbb2222")]);
    later.published_at = "2026-09-02T00:00:00-04:00".into();
    let mut earlier = record_with_triples("onionpress:abc.onion", &[("a.md", "a/index.html", "aaaa1111"), ("b.md", "b/index.html", "cccc3333")]);
    earlier.published_at = "2026-09-02T03:00:00Z".into();
    published_record::save(&paths, &later).unwrap();
    published_record::save(&paths, &earlier).unwrap();

    let Baseline::Present(live) = load(&paths) else { panic!("readable") };
    let uids = live.uid_by_path();
    assert_eq!(uids["a.md"], "aaaa1111");
    assert_eq!(uids["b.md"], "cccc3333");
}

/// A page published by one record and republished with other bytes by a later
/// one: both versions count as published from that path.
#[test]
fn every_records_bytes_for_a_page_are_kept() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut earlier = record_with_triples("onionpress:abc.onion", &[("a.md", "a/index.html", "aaaa1111")]);
    earlier.published_at = "2026-09-01T00:00:00Z".into();
    let mut later = record_with_triples("moss:site-1", &[("a.md", "a/index.html", "aaaa1111")]);
    later.published_at = "2026-09-02T00:00:00Z".into();
    later.sources.insert("a.md".into(), "h-edited".into());
    published_record::save(&paths, &earlier).unwrap();
    published_record::save(&paths, &later).unwrap();

    let Baseline::Present(live) = load(&paths) else { panic!("readable") };
    assert_eq!(live.hashes["a.md"], ["h".to_string(), "h-edited".to_string()].into_iter().collect());
}

/// Until the migration has run, the old file is the only baseline a folder
/// published by an earlier moss has — and ignoring it would miss every rename
/// made since, which 404s for good rather than recovering on the next build.
#[test]
fn the_pre_1079_snapshot_answers_while_it_is_still_the_only_baseline() {
    for which in ["deploy", "data"] {
        let dir = tmp();
        let paths = MossPaths::new(dir.path());
        let at = dir
            .path()
            .join(".moss")
            .join(which)
            .join("deployed-article-map.json");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, legacy_bytes(&[("old/page/", "old.md", "aaaa1111")])).unwrap();

        let Baseline::Present(live) = load(&paths) else {
            panic!("the legacy snapshot under .moss/{which}/ must answer")
        };
        assert_eq!(live.urls_by_uid().get("aaaa1111"), Some(&"old/page/"));
    }
}

/// The projection a publish records: each published page under the uid its
/// generation built it with, and nothing for a draft, which never goes live,
/// or a page the seal names no uid for.
#[test]
fn the_recorded_projection_is_the_generations_published_note_ids() {
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;
    use crate::types::content::PageMeta;
    let mut pending = PendingManifest::new(crate::types::content::SiteHashes::default());
    for (src, uid, draft) in [("a.md", Some("aaaa1111"), false), ("d.md", Some("dddd1111"), true), ("n.md", None, false)] {
        let out = ServedPath::from_source(&format!("{}/index.html", src.trim_end_matches(".md"))).unwrap();
        pending.register(&out, src.as_bytes(), HashBucket::Files);
        pending.register_source_mapping(src.into(), &out);
        pending.register_page_meta(src.into(), PageMeta { title: "T".into(), draft, uid: uid.map(Into::into), ..Default::default() });
    }

    let live = from_sealed(&pending.seal());

    assert_eq!(live.entries.len(), 1, "{:?}", live.entries);
    assert_eq!(live.urls_by_uid().get("aaaa1111"), Some(&"a/"));
    assert_eq!(live.entries[0].source_path, "a.md");
    assert_eq!(live.entries[0].title, "T");
}

// ── Migration ───────────────────────────────────────────────────────────

/// While it is the only baseline, one that cannot be read answers "unknown",
/// never "nothing published"; the next build imports it if it arrives.
#[test]
fn an_unreadable_snapshot_is_unknown_while_it_is_the_only_baseline() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    std::fs::create_dir_all(paths.deploy_dir()).unwrap();
    std::fs::write(paths.deployed_article_map(), "not json").unwrap();

    migrate(&paths);

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Corrupt));
}

/// A folder published by a moss that wrote records but no note IDs: they move
/// into every record, and from then on the records answer without the old file.
#[test]
fn note_ids_move_into_the_record() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut old = record("moss:site-1", &[("old.md", "old/page/index.html", "unused")]);
    old.uids.clear();
    published_record::save(&paths, &old).unwrap();
    std::fs::create_dir_all(paths.deploy_dir()).unwrap();
    std::fs::write(
        paths.deployed_article_map(),
        legacy_bytes(&[("old/page/", "old.md", "aaaa1111")]),
    )
    .unwrap();

    migrate(&paths);
    migrate(&paths);

    assert!(paths.deployed_article_map().exists(), "the old file stays for a computer that has not updated");
    std::fs::write(paths.deployed_article_map(), "not json").unwrap();
    let Baseline::Present(live) = load(&paths) else { panic!("the record now answers") };
    assert_eq!(live.urls_by_uid().get("aaaa1111"), Some(&"old/page/"));
}

/// Nothing to import INTO. The snapshot is still the whole baseline, and `load`
/// reads it directly.
#[test]
fn with_no_record_at_all_the_snapshot_answers() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    std::fs::create_dir_all(paths.deploy_dir()).unwrap();
    std::fs::write(
        paths.deployed_article_map(),
        legacy_bytes(&[("old/page/", "old.md", "aaaa1111")]),
    )
    .unwrap();

    migrate(&paths);

    let Baseline::Present(live) = load(&paths) else { panic!("it still answers") };
    assert_eq!(live.urls_by_uid().get("aaaa1111"), Some(&"old/page/"));
}

/// A record file the platform hands back as an error rather than as bytes —
/// the withheld case, which `Corrupt` does not stand in for: waiting ends one
/// and never the other, and the two say different things to the user.
#[test]
fn a_record_that_cannot_be_opened_is_withheld_not_absent() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    // A directory where a record should be: the read fails without the file
    // being missing, which is the shape an evicted file arrives in.
    std::fs::create_dir_all(paths.deploy_records_dir().join("moss-abc.json")).unwrap();

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Withheld));
}

/// Records without a note ID, and a snapshot that cannot be read: nothing is
/// imported, and what is live stays unknown.
#[test]
fn an_unreadable_snapshot_is_not_imported() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut old = record("moss:site-1", &[("a.md", "a/index.html", "unused")]);
    old.uids.clear();
    published_record::save(&paths, &old).unwrap();
    std::fs::write(paths.deployed_article_map(), "not json").unwrap();

    migrate(&paths);

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Corrupt));
}

/// A page the records' own output map has never placed is imported with the
/// address the snapshot gives it.
#[test]
fn a_page_no_record_can_place_keeps_its_address() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut old = record("moss:site-1", &[("a.md", "a/index.html", "unused")]);
    old.uids.clear();
    published_record::save(&paths, &old).unwrap();
    std::fs::create_dir_all(paths.deploy_dir()).unwrap();
    std::fs::write(
        paths.deployed_article_map(),
        legacy_bytes(&[("a/", "a.md", "aaaa1111"), ("gone/", "gone.md", "bbbb2222")]),
    )
    .unwrap();

    migrate(&paths);

    let Baseline::Present(live) = load(&paths) else { panic!("the record answers") };
    let by_uid = live.urls_by_uid();
    assert_eq!(by_uid.get("aaaa1111"), Some(&"a/"));
    assert_eq!(by_uid.get("bbbb2222"), Some(&"gone/"));
}

/// Both copies are read before either is imported: they are written by different
/// moss versions, and once the records carry note IDs neither is read again.
#[test]
fn an_unreadable_second_copy_holds_the_import() {
    let dir = tmp();
    let paths = MossPaths::new(dir.path());
    let mut old = record("moss:site-1", &[("old.md", "old/page/index.html", "unused")]);
    old.uids.clear();
    published_record::save(&paths, &old).unwrap();
    std::fs::create_dir_all(paths.deploy_dir()).unwrap();
    std::fs::create_dir_all(paths.data_dir()).unwrap();
    std::fs::write(
        paths.deployed_article_map(),
        legacy_bytes(&[("old/page/", "old.md", "aaaa1111")]),
    )
    .unwrap();
    let other = paths.data_dir().join("deployed-article-map.json");
    std::fs::write(&other, "not json").unwrap();

    migrate(&paths);

    assert_eq!(load(&paths), Baseline::Unreadable(Unreadable::Corrupt));
    std::fs::write(&other, legacy_bytes(&[("second/", "second.md", "bbbb2222")])).unwrap();
    migrate(&paths);
    let Baseline::Present(live) = load(&paths) else { panic!("both are readable") };
    assert_eq!(live.urls_by_uid().len(), 2);
}

// ── From the article map ────────────────────────────────────────────────

/// `from_article_map` is the baseline `redirects::detect_renames` diffs
/// against, and step 4's change-record rows need every entry's title, not
/// just its uid/url/source_path — confirm it carries the title through
/// rather than dropping it on the floor.
#[test]
fn from_article_map_carries_the_title_through() {
    let mut map = ArticleMap::default();
    map.articles.insert(
        "a/".to_string(),
        crate::build::scan::article_map::ArticleInfo {
            source_path: "a.md".into(),
            title: "My Page".into(),
            content: String::new(),
            html_content: None,
            frontmatter: HashMap::new(),
            url_path: "a/".into(),
            date: None,
            tags: vec![],
            uid: Some("aaaa1111".into()),
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    let baseline = from_article_map(&map);

    assert_eq!(baseline.entries.len(), 1);
    assert_eq!(baseline.entries[0].title, "My Page");
}
