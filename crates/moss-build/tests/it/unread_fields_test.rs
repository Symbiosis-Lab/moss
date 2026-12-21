//! The inventory names the fields a page sets that changed nothing in the
//! build, read from a built site: a listing that counts folder cards reads
//! `children_count`, a page with no listing does not.

use crate::site::Site;
use moss_build::build::emit::inventory::read_rows;

fn unread(site: &Site, source: &str) -> Vec<String> {
    let rows = read_rows(&site.root.join(".moss")).expect("the build wrote an inventory");
    rows.into_iter().find(|r| r.source_path.as_deref() == Some(source)).unwrap_or_else(|| panic!("no row for {source}")).unread
}

#[test]
fn a_build_records_which_pages_read_their_count_wording() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\nchildren_count: \"{n} entry|{n} entries\"\n---\n\n![[entries/|style:grid]]\n"),
        ("entries/index.md", "---\ntitle: Entries\nchildren_count: \"{n} entry|{n} entries\"\n---\n"),
        ("entries/north/index.md", "---\ntitle: North\n---\n"),
        ("entries/north/mill.md", "---\ntitle: Mill\ndate: 2026-03-01\nchildren_count: \"{n} entry|{n} entries\"\nsort: date\n---\n"),
        ("lone/index.md", "---\ntitle: Lone\nchildren_count: \"{n} entry|{n} entries\"\n---\n"),
    ]);
    assert!(unread(&site, "index.md").is_empty(), "the home draws a folder card in its wording");
    assert!(unread(&site, "entries/index.md").is_empty(), "the folder lists its subfolder");
    assert_eq!(unread(&site, "entries/north/mill.md"), ["children_count", "sort"], "an article lists nothing and cannot sort");
    assert_eq!(unread(&site, "lone/index.md"), ["children_count"], "a folder with no subfolder counts no card");
}
