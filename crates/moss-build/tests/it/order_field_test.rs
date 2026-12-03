//! `order:` places a page among its siblings, in its folder's listing and in
//! the nav bar. `weight:` is the older spelling and is still read; where a page
//! sets both, `order:` wins.

use crate::site::{LoggedSite, Site};

/// The titles in the order `html` draws them.
fn drawn(html: &str, titles: &[&str]) -> Vec<String> {
    let mut at: Vec<(usize, String)> = titles
        .iter()
        .map(|t| (html.find(&format!(">{t}<")).unwrap_or_else(|| panic!("{t} not drawn:\n{html}")), t.to_string()))
        .collect();
    at.sort();
    at.into_iter().map(|(_, t)| t).collect()
}

fn page(title: &str, extra: &str) -> String {
    format!("---\ntitle: {title}\n{extra}---\n\nBody.\n")
}

fn listing(files: &[(&str, &str)]) -> Vec<String> {
    let mut all = vec![("index.md", "---\ntitle: Home\n---\n\nHi.\n"), ("notes/index.md", "---\ntitle: Notes\n---\n")];
    all.extend_from_slice(files);
    let site = Site::new(&all);
    drawn(&site.html("notes/index.html"), &["Alpha", "Bravo", "Charlie"])
}

#[test]
fn order_places_pages_in_their_folder_listing() {
    let a = page("Alpha", "order: 3\n");
    let b = page("Bravo", "order: 1\n");
    let c = page("Charlie", "order: 2\n");
    assert_eq!(listing(&[("notes/a.md", &a), ("notes/b.md", &b), ("notes/c.md", &c)]), ["Bravo", "Charlie", "Alpha"]);
}

#[test]
fn order_places_pages_in_the_nav_bar() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("alpha.md", &page("Alpha", "nav: true\norder: 3\n")),
        ("bravo.md", &page("Bravo", "nav: true\norder: 1\n")),
        ("charlie.md", &page("Charlie", "nav: true\norder: 2\n")),
    ]);
    let html = site.html("index.html");
    let nav = &html[html.find("<nav").expect("a nav bar")..];
    assert_eq!(drawn(nav, &["Alpha", "Bravo", "Charlie"]), ["Bravo", "Charlie", "Alpha"]);
}

#[test]
fn weight_is_still_read_and_order_wins_over_it() {
    let a = page("Alpha", "weight: 3\n");
    let b = page("Bravo", "weight: 1\n");
    let c = page("Charlie", "order: 9\nweight: 2\n");
    assert_eq!(listing(&[("notes/a.md", &a), ("notes/b.md", &b), ("notes/c.md", &c)]), ["Bravo", "Alpha", "Charlie"]);
}

#[test]
fn sort_order_and_the_older_sort_weight_order_by_hand() {
    for axis in ["order", "weight"] {
        let index = format!("---\ntitle: Notes\nsort: {axis}\n---\n");
        let site = Site::new(&[
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("notes/index.md", &index),
            ("notes/a.md", &page("Alpha", "order: 2\n")),
            ("notes/b.md", &page("Bravo", "order: 1\n")),
            ("notes/c.md", &page("Charlie", "")),
        ]);
        assert_eq!(drawn(&site.html("notes/index.html"), &["Alpha", "Bravo", "Charlie"]), ["Bravo", "Alpha", "Charlie"], "sort: {axis}");
    }
}

#[test]
fn an_order_list_on_a_folder_home_still_orders_its_pages() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\norder: [c, a, b]\n---\n"),
        ("notes/a.md", &page("Alpha", "")),
        ("notes/b.md", &page("Bravo", "")),
        ("notes/c.md", &page("Charlie", "")),
    ]);
    assert_eq!(drawn(&site.html("notes/index.html"), &["Alpha", "Bravo", "Charlie"]), ["Charlie", "Alpha", "Bravo"]);
}

#[test]
fn a_page_without_dashes_is_ordered_too() {
    let a = page("Alpha", "order: 2\n");
    let b = "title: Bravo\norder: 1\n---\n\nBody.\n".to_string();
    let c = page("Charlie", "order: 3\n");
    assert_eq!(listing(&[("notes/a.md", &a), ("notes/b.md", &b), ("notes/c.md", &c)]), ["Bravo", "Alpha", "Charlie"]);
}

#[test]
fn an_order_that_is_not_a_whole_number_warns_and_is_ignored() {
    let site = LoggedSite::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\n---\n"),
        ("notes/a.md", &page("Alpha", "order: 2.5\n")),
    ]);
    assert!(site.problems.iter().any(|p| p.contains("order")), "{:?}", site.problems);
}

#[test]
fn an_order_word_that_names_no_sort_warns_on_order_and_is_not_moved() {
    let site = LoggedSite::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\n---\n"),
        ("notes/a.md", &page("Alpha", "order: first\n")),
    ]);
    assert!(site.problems.iter().any(|p| p.contains("order") && !p.contains("sort")), "{:?}", site.problems);
    assert!(!site.notes.iter().any(|n| n.contains("older spelling")), "{:?}", site.notes);
}

#[test]
fn both_spellings_on_one_page_warn_that_weight_was_ignored() {
    let problems = |extra: &str| {
        LoggedSite::new(&[("index.md", "---\ntitle: Home\n---\n\nHi.\n"), ("a.md", &page("Alpha", extra))]).cli_problems
    };
    assert_eq!(problems("order: 2\nweight: 1\n"), problems("order: 2\n") + 1);
}

#[test]
fn the_build_says_a_migration_renames_weight() {
    let site = LoggedSite::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("a.md", &page("Alpha", "weight: 2\n")),
        ("b.md", &page("Bravo", "weight: 1\n")),
    ]);
    let note = site.notes.iter().find(|n| n.contains("moss migrate")).unwrap_or_else(|| panic!("{:?}", site.notes));
    assert!(note.contains("2 pages") && note.contains("order"), "{note}");
}
