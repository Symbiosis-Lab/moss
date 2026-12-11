use std::collections::HashMap;

use super::{keep, select, KeepFilter, ListingScope, ListingSite, Where};
use crate::page::site_page::{site_pages, PageFacts};
use crate::page::SiteBundle;

const NOW: &str = "2026-11-26T12:00";

fn pages(texts: &[(&str, &str)]) -> Vec<PageFacts> {
    let texts: HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = texts.keys().cloned().collect();
    files.sort();
    site_pages(&texts, &SiteBundle { files, lang: "en".into(), ..Default::default() }, "site").pages
}

fn sources<'a>(picked: &[&'a PageFacts]) -> Vec<&'a str> {
    picked.iter().map(|p| p.source_path.as_deref().unwrap_or(&p.url_path)).collect()
}

#[test]
fn a_when_filter_keeps_events_by_whether_they_have_ended() {
    let site = pages(&[
        ("events/index.md", "# Events\n"),
        ("events/soon.md", "---\nstart: 2030-01-01\n---\n# Soon\n"),
        ("events/over.md", "---\nstart: 2020-01-01\n---\n# Over\n"),
        ("events/undated.md", "---\nstart:\n---\n# Undated\n"),
        ("events/notes.md", "# Notes\n"),
    ]);
    let picked = select(&ListingScope { folder: "events", ..Default::default() }, &site, ListingSite::default());
    let kept = |when| {
        let mut got = sources(&keep(picked.clone(), None, KeepFilter { when, ..Default::default() }, NOW, |_| false, |_, _| Vec::new()));
        got.sort();
        got
    };
    assert_eq!(kept(Some("upcoming")), ["events/soon.md"]);
    // An empty `start:` is an event waiting for its date: not yet past.
    assert_eq!(kept(Some("past")), ["events/notes.md", "events/over.md"]);
    assert_eq!(kept(None), ["events/notes.md", "events/over.md", "events/soon.md", "events/undated.md"]);
}

#[test]
fn where_keeps_pages_whose_field_holds_the_value_one_item_of_a_list_enough() {
    let site = pages(&[("p/index.md", "# P\n"), ("p/a.md", "# A\n"), ("p/b.md", "# B\n"), ("p/c.md", "# C\n")]);
    let picked = select(&ListingScope { folder: "p", ..Default::default() }, &site, ListingSite::default());
    let values = |p: &PageFacts, field: &str| -> Vec<String> {
        let src = p.source_path.as_deref().unwrap_or("");
        let list: &[&str] = match (src, field) {
            ("p/a.md", "status") => &["Funded"],
            ("p/a.md", "region") => &["North", "East"],
            ("p/b.md", "status") => &[" Funded "],
            ("p/b.md", "region") => &["West"],
            ("p/c.md", "status") => &["Open"],
            _ => &[],
        };
        list.iter().map(|s| s.to_string()).collect()
    };
    let kept = |wheres: &[Where]| {
        let mut got = sources(&keep(picked.clone(), None, KeepFilter { wheres, ..Default::default() }, NOW, |_| false, values));
        got.sort();
        got
    };
    let w = |t: &str| Where::parse(t).unwrap();
    assert_eq!(kept(&[w("status=Funded")]), ["p/a.md", "p/b.md"]);
    assert_eq!(kept(&[w("region=East")]), ["p/a.md"]);
    assert_eq!(kept(&[w("status=Funded"), w("region=West")]), ["p/b.md"]);
    assert_eq!(kept(&[w("status=funded")]), ["p/a.md", "p/b.md"], "case is ignored, as in term names");
    assert!(kept(&[w("status=Fund")]).is_empty(), "a value matches whole, not by prefix");
    assert_eq!(Where::parse("status"), None);
    assert_eq!(Where::parse("=x"), None);
}

#[test]
fn a_listing_across_editions_shows_a_translated_page_once_in_the_hosts_edition() {
    let mut site = pages(&[("notes/index.md", "# Notes\n"), ("notes/a.md", "# A\n"), ("notes/a-zh.md", "# A\n"), ("notes/b.md", "# B\n")]);
    let url = |site: &[PageFacts], src: &str| site.iter().find(|p| p.source_path.as_deref() == Some(src)).unwrap().url_path.clone();
    let (a, a_zh) = (url(&site, "notes/a.md"), url(&site, "notes/a-zh.md"));
    for page in &mut site {
        if page.url_path == a {
            page.translations = vec![a_zh.clone()];
        } else if page.url_path == a_zh {
            page.edition = "zh".into();
            page.translations = vec![a.clone()];
        }
    }
    let listed = |edition| {
        let mut got = sources(&select(&ListingScope { folder: "notes", edition, ..Default::default() }, &site, ListingSite::default()));
        got.sort();
        got
    };
    assert_eq!(listed("zh"), ["notes/a-zh.md", "notes/b.md"]);
    assert_eq!(listed(""), ["notes/a.md", "notes/b.md"]);
}

#[test]
fn scoped_listing_uses_the_target_not_the_host_and_order_opts_out() {
    let mut site = pages(&[
        ("index.md", "---\nchildren_source: notes\nchildren_depth: all\n---\n# Home\n"),
        ("notes/index.md", "# Notes\n"),
        ("notes/local.md", "---\ndate: 2024-01-01\norder: 1\n---\n# Local\n"),
        ("notes/a.md", "---\ndate: 2025-02-01\n---\n# A\n"),
        ("notes/deep/z.md", "---\ndate: 2025-02-01\norder: -2\n---\n# Nested\n"),
        ("other/guest.md", "---\ndate: 2026-01-01\norder: -1\nalso_in: [notes]\n---\n# Guest\n"),
    ]);
    let listing_order = |site: &[PageFacts]| {
        let host = site.iter().find(|p| p.url_path == "index.html").unwrap();
        let ordered = super::host_listing(host, site, ListingSite::default(), NOW, |_| false, |_| false).unwrap();
        assert_eq!(ordered.folder, "notes");
        sources(&ordered.limited).into_iter().map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(listing_order(&site), ["notes/local.md", "other/guest.md", "notes/a.md", "notes/deep/z.md"]);

    let declare = |site: &mut [PageFacts], axis| {
        let target = site.iter_mut().find(|p| p.url_path == "notes/index.html").unwrap();
        target.declared_sort = Some(crate::sort::SortField::Axis(axis));
        target.direct_children_sort = None;
    };
    declare(&mut site, crate::sort::SortAxis::Date);
    assert_eq!(listing_order(&site), ["other/guest.md", "notes/a.md", "notes/deep/z.md", "notes/local.md"]);
    declare(&mut site, crate::sort::SortAxis::Order);
    assert_eq!(listing_order(&site), ["notes/deep/z.md", "other/guest.md", "notes/local.md", "notes/a.md"]);
}

#[test]
fn scoped_listing_sorts_the_remainder_on_its_own_before_cutting() {
    let site = pages(&[
        ("index.md", "---\nchildren_limit: 4\n---\n# Home\n"),
        ("first.md", "---\norder: -5\n---\n# First\n"),
        ("second.md", "---\norder: 10\n---\n# Second\n"),
        ("a-older.md", "---\ndate: 2024-01-01\n---\n# Older\n"),
        ("z-newest.md", "---\ndate: 2025-01-01\n---\n# Newest\n"),
        ("x.md", "# Undated X\n"),
        ("y.md", "# Undated Y\n"),
    ]);
    let host = site.iter().find(|p| p.url_path == "index.html").unwrap();
    let listed = |site: &[PageFacts]| {
        let ordered = super::host_listing(host, site, ListingSite::default(), NOW, |_| false, |_| false).unwrap();
        assert!(ordered.truncated);
        sources(&ordered.limited).into_iter().map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(listed(&site), ["first.md", "second.md", "z-newest.md", "a-older.md"]);

    let mut fewer_dates = site.clone();
    fewer_dates.iter_mut().find(|p| p.source_path.as_deref() == Some("a-older.md")).unwrap().date = None;
    // Give the only dated page the last title so title order and date order differ.
    fewer_dates.iter_mut().find(|p| p.source_path.as_deref() == Some("z-newest.md")).unwrap().label = "Zebra".into();
    assert_eq!(listed(&fewer_dates), ["first.md", "second.md", "a-older.md", "x.md"]);
}

#[test]
fn also_in_reads_a_relative_address_from_the_pages_own_folder() {
    let site = pages(&[
        ("works/index.md", "# Works\n"),
        ("works/a.md", "# A\n"),
        ("works/2026/deep.md", "# Deep\n"),
        ("works/notes/index.md", "# Notes\n"),
        ("works/notes/n2.md", "---\nalso_in: [../../works]\n---\n# N2\n"),
        ("notes/n3.md", "---\nalso_in: [../works]\n---\n# N3\n"),
    ]);
    let listed = |flatten| {
        let mut got = sources(&select(&ListingScope { folder: "works", flatten, ..Default::default() }, &site, ListingSite::default()));
        got.sort();
        got
    };
    assert!(listed(false).contains(&"notes/n3.md"), "{:?}", listed(false));
    let all = listed(true);
    for page in ["notes/n3.md", "works/2026/deep.md", "works/notes/n2.md"] {
        assert!(all.contains(&page), "{page} in {all:?}");
    }
}
