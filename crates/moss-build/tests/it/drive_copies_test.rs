//! A cloud drive keeps both versions of a page two people edited, the copy
//! beside the original under the drive's own naming. The copy is held back from
//! the site and the original keeps its uid; a page honestly named `Chapter 2`
//! is published.

use crate::site::Site;
use moss_build::build::scan::article_map::ArticleMap;

const ABOUT: &str = "---\ntitle: About\nuid: a1b2c3d4\ndate: 2026-11-01\n---\n\nWho we are.\n";
const ABOUT_EDITED: &str = "---\ntitle: About\nuid: a1b2c3d4\ndate: 2026-11-01\n---\n\nWho we are, edited on the other computer.\n";

/// Source path → uid, for every page the build published.
fn published(site: &Site) -> std::collections::BTreeMap<String, Option<String>> {
    let map = ArticleMap::load(&site.root.join(".moss")).unwrap();
    map.articles.values().map(|a| (a.source_path.clone(), a.uid.clone())).collect()
}

fn assert_held(copies: &[&str]) {
    let mut files = vec![("index.md", "---\ntitle: Home\n---\n"), ("About.md", ABOUT)];
    files.extend(copies.iter().map(|c| (*c, ABOUT_EDITED)));
    let site = Site::new(&files);
    let pages = published(&site);
    assert_eq!(pages.get("About.md"), Some(&Some("a1b2c3d4".to_string())), "the original keeps its uid: {pages:?}");
    for copy in copies {
        assert!(!pages.contains_key(*copy), "{copy} is held back: {pages:?}");
        assert!(site.root.join(copy).is_file(), "{copy} stays on disk");
    }
}

#[test]
fn icloud_drive_copy_is_held_back() {
    assert_held(&["About 2.md"]);
}

#[test]
fn google_drive_copy_is_held_back() {
    assert_held(&["About (1).md"]);
}

#[test]
fn dropbox_copies_are_held_back() {
    assert_held(&["About (conflicted copy 2026-12-03).md", "About (Sam's conflicted copy 2026-12-03).md", "About (1).md"]);
}

#[test]
fn nextcloud_copy_is_held_back() {
    assert_held(&["About (conflicted copy 2026-12-03 101010).md"]);
}

/// The reported case: four copies beside `About`, all with its uid and date.
/// `About (1).md` sorts before `About.md`, which gave it the uid.
#[test]
fn the_reported_folder_keeps_the_uid_on_about() {
    assert_held(&["About 2.md", "About (1).md", "About (conflicted copy 2026-12-03).md", "About (conflicted copy 2026-12-03 101010).md"]);
}

#[test]
fn honest_titles_ending_in_a_number_are_published() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n"),
        ("alone/Chapter 2.md", "---\ntitle: Chapter 2\n---\n\nTwo.\n"),
        ("pair/Chapter 1.md", "One.\n"),
        ("pair/Chapter 2.md", "Two.\n"),
        ("book/Chapter.md", "---\ntitle: Prologue\n---\n\nBefore.\n"),
        ("book/Chapter 2.md", "---\ntitle: The road\n---\n\nAfter.\n"),
        ("own/Chapter.md", "---\nuid: 11111111\n---\n\nFirst.\n"),
        ("own/Chapter 2.md", "---\nuid: 22222222\n---\n\nSecond.\n"),
    ]);
    let pages = published(&site);
    for page in ["alone/Chapter 2.md", "pair/Chapter 1.md", "pair/Chapter 2.md", "book/Chapter.md", "book/Chapter 2.md", "own/Chapter.md", "own/Chapter 2.md"] {
        assert!(pages.contains_key(page), "{page} is published: {pages:?}");
    }
}

/// The reported history: the last publish served `About (1).md` as a page.
/// Holding it now takes that address offline as the drive's copy, not as an
/// unexplained loss.
#[test]
fn a_published_copy_now_held_is_gone_as_a_held_copy() {
    use moss_build::build::manifest::change_set::{PublishedSnapshot, RemovalReason};
    let site = Site::new(&[("index.md", "---\ntitle: Home\n---\n"), ("About.md", ABOUT), ("About (1).md", ABOUT_EDITED)]);
    let snapshot = PublishedSnapshot {
        target: "moss:test".into(),
        published_at: "2026-11-01T00:00:00Z".into(),
        files: [("index.html", "h"), ("about-1/index.html", "h")].map(|(k, v)| (k.to_string(), v.to_string())).into(),
        source_to_output: [("About (1).md".to_string(), "about-1/index.html".to_string())].into(),
        ..Default::default()
    };
    moss_build::build::manifest::published_record::save(&moss_build::moss_paths::MossPaths::new(&site.root), &snapshot).unwrap();
    site.rebuild();
    let removed = moss_build::system::build_records::records().removed_addresses(&site.root.to_string_lossy()).unwrap();
    let copy = removed.iter().find(|r| r.path == "about-1/index.html").unwrap_or_else(|| panic!("{removed:?}"));
    assert_eq!(copy.reason, RemovalReason::HeldCopy);
}
