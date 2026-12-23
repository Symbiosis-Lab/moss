//! `moss doctor`'s simplify check over a built site: what the build did not
//! read, what is written more than once, and what restates a default.

use std::collections::BTreeMap;

use crate::site::Site;
use moss_build::cli::doctor::simplify::{audit, Kind};

fn said(site: &Site, kind: Kind) -> Vec<String> {
    audit(&site.root).into_iter().filter(|f| f.kind == kind).map(|f| format!("{}: {}", f.path, f.message)).collect()
}

#[test]
fn a_setting_the_build_did_not_read_is_named_and_a_read_one_is_not() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n"),
        ("a/index.md", "---\ntitle: A\nchildren_count: \"{n} x\"\n---\n"),
        ("a/b/index.md", "---\ntitle: B\n---\n"),
        ("a/b/c.md", "---\ntitle: C\ndate: 2026-03-01\n---\n"),
        ("lone.md", "---\ntitle: Lone\nchildren_count: \"{n} x\"\nsort: date\n---\n"),
    ]);
    assert_eq!(said(&site, Kind::NoEffect), [
        "lone.md: delete children_count; no listing on this page shows a count now.",
        "lone.md: delete sort; it changes nothing on a page.",
    ]);
}

#[test]
fn a_wording_written_twice_is_said_once_and_the_sites_own_is_a_default() {
    let terms = "\n[terms.towns]\nfields = [\"town\"]\ncount = \"{n} a|{n} as\"\n\n[terms.rivers]\nfields = [\"river\"]\ncount = \"{n} a|{n} as\"\n";
    let pages = [("index.md", "---\ntitle: Home\n---\n"), ("x.md", "---\ntitle: X\ntown: [T]\nriver: [R]\n---\n")];
    let repeated = said(&Site::with_config(terms, &pages), Kind::Repeated);
    assert_eq!(repeated.len(), 1, "{repeated:?}");
    assert!(repeated[0].contains("write it once as children_count under [site]"), "{repeated:?}");

    let site = Site::with_config(&format!("children_count = \"{{n}} a|{{n}} as\"\n{terms}"), &pages);
    let defaults = said(&site, Kind::Default);
    assert_eq!(defaults.len(), 2, "{defaults:?}");
    assert!(defaults[0].contains("delete count; children_count under [site] says the same."), "{defaults:?}");
}

#[test]
fn settings_equal_to_their_default_are_named() {
    let site = Site::with_config(
        "colophon = true\ncolor_scheme = \"dark\"\n\n[terms.towns]\nfields = [\"town\"]\nline = false\ncards = true\n",
        &[("index.md", "---\ntitle: Home\n---\n")],
    );
    assert_eq!(said(&site, Kind::Default), [
        ".moss/config.toml: delete colophon = true under [site]; it is the default.",
        ".moss/config.toml: delete line = false under [terms.towns]; it is the default for this kind.",
    ]);
}

#[test]
fn a_value_every_page_of_a_folder_sets_is_said_once_by_the_topmost_folder() {
    let pages: Vec<(String, String)> = (1..=3)
        .map(|n| (format!("docs/p{n}.md"), format!("---\ntitle: P{n}\nnav: false\n---\n")))
        .chain((1..=3).map(|n| (format!("docs/sub/q{n}.md"), format!("---\ntitle: Q{n}\nnav: false\n---\n"))))
        .collect();
    let mut all: Vec<(&str, &str)> = vec![("index.md", "---\ntitle: Home\n---\n"), ("docs/index.md", "---\ntitle: Docs\n---\n"), ("docs/sub/index.md", "---\ntitle: Sub\nnav: false\n---\n")];
    all.extend(pages.iter().map(|(p, f)| (p.as_str(), f.as_str())));
    assert_eq!(said(&Site::new(&all), Kind::Repeated), ["docs/index.md: all 7 pages under it set nav: false; write it once under its cascade:."]);
}

/// Moved to the outer folder, the value would lose to the nearer `cascade:`.
#[test]
fn a_value_a_nearer_cascade_would_override_stays_on_its_pages() {
    let page = "---\ntitle: P\nnav: false\n---\n";
    let pages = [
        ("index.md", "---\ntitle: Home\n---\n"),
        ("docs/index.md", "---\ntitle: Docs\n---\n"),
        ("docs/p.md", page),
        ("docs/sub/index.md", "---\ntitle: Sub\nnav: false\ncascade:\n  nav: true\n---\n"),
        ("docs/sub/q.md", page),
    ];
    let site = Site::new(&pages);
    assert_eq!(said(&site, Kind::Repeated), [] as [&str; 0]);
    let moved: Vec<(String, String)> = pages
        .iter()
        .map(|(p, t)| match *p {
            "docs/index.md" => (p.to_string(), t.replace("\n---\n", "\ncascade:\n  nav: false\n---\n")),
            p => (p.to_string(), t.replace("\nnav: false\n", "\n")),
        })
        .collect();
    assert!(output(&site) != output(&Site::new(&refs(&moved))), "moving the value changes nothing: this is a repeat after all");
}

#[test]
fn two_pages_or_differing_values_are_not_a_repeat() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n"),
        ("a/index.md", "---\ntitle: A\n---\n"),
        ("a/x.md", "---\ntitle: X\nnav: false\n---\n"),
        ("a/y.md", "---\ntitle: Y\nnav: false\n---\n"),
        ("b/index.md", "---\ntitle: B\n---\n"),
        ("b/x.md", "---\ntitle: X\nnav: false\n---\n"),
        ("b/y.md", "---\ntitle: Y\nnav: false\n---\n"),
        ("b/z.md", "---\ntitle: Z\nnav: true\n---\n"),
    ]);
    assert!(said(&site, Kind::Repeated).is_empty());
}

fn output(site: &Site) -> BTreeMap<String, Vec<u8>> {
    let root = site.output("");
    walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().strip_prefix(&root).unwrap().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect()
}

/// `pages` with `from` replaced by `to` in each, as the author would following a finding.
fn edited(pages: &[(&str, &str)], from: &str, to: &str) -> Vec<(String, String)> {
    pages.iter().map(|(p, t)| (p.to_string(), t.replace(from, to))).collect()
}

fn refs(pages: &[(String, String)]) -> Vec<(&str, &str)> {
    pages.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect()
}

#[test]
fn a_wording_is_moved_to_the_site_only_when_every_place_that_counts_writes_it() {
    let pages = [
        ("index.md", "---\ntitle: Home\nchildren: false\n---\n"),
        ("a/index.md", "---\ntitle: A\nchildren_count: \"{n} x\"\n---\n"),
        ("a/b/index.md", "---\ntitle: B\n---\n"),
        ("a/b/c.md", "---\ntitle: C\ndate: 2026-03-01\n---\n"),
        ("d/index.md", "---\ntitle: D\nchildren_count: \"{n} x\"\n---\n"),
        ("d/e/index.md", "---\ntitle: E\n---\n"),
        ("d/e/f.md", "---\ntitle: F\ndate: 2026-03-01\n---\n"),
    ];
    let site = Site::new(&pages);
    assert_eq!(said(&site, Kind::Repeated).len(), 1, "{:?}", said(&site, Kind::Repeated));
    let moved = edited(&pages, "children_count: \"{n} x\"\n", "");
    assert!(output(&site) == output(&Site::with_config("children_count = \"{n} x\"\n", &refs(&moved))), "following the advice changes the build");

    // A third listing without one, written or generated, would change.
    for third in [vec![("g/index.md", "---\ntitle: G\n---\n")], vec![]] {
        let mut more = pages.to_vec();
        more.extend(third);
        more.extend([("g/h/index.md", "---\ntitle: H\n---\n"), ("g/h/i.md", "---\ntitle: I\ndate: 2026-03-01\n---\n")]);
        assert!(said(&Site::new(&more), Kind::Repeated).is_empty());
    }
    // So would a kind's page, whose cards a kind with no `count` leaves to the site.
    let filed: Vec<(String, String)> = edited(&pages, "date: 2026-03-01\n", "date: 2026-03-01\ntown: [Elmford]\n");
    let site = Site::with_config("\n[terms.towns]\nfields = [\"town\"]\n", &refs(&filed));
    assert!(said(&site, Kind::Repeated).is_empty(), "{:?}", said(&site, Kind::Repeated));
}

/// A kind with words of its own keeps them under `[site]`, so it does not hide the repeat of the others.
#[test]
fn a_wording_five_kinds_repeat_is_said_once_beside_a_kind_with_its_own() {
    let kinds = ["towns", "rivers", "topics", "stages", "regions"];
    let mut config: String = kinds.iter().map(|k| format!("\n[terms.{k}]\nfields = [\"{k}\"]\ncount = \"{{n}} entry|{{n}} entries\"\n")).collect();
    config.push_str("\n[terms.sources]\nfields = [\"sources\"]\ncount = \"{n} source|{n} sources\"\n");
    let fields: String = kinds.iter().chain(["sources"].iter()).map(|k| format!("{k}: [A]\n")).collect();
    let page = format!("---\ntitle: X\n{fields}---\n");
    let pages = [("index.md", "---\ntitle: Home\n---\n"), ("x.md", page.as_str())];
    let site = Site::with_config(&config, &pages);
    let repeated = said(&site, Kind::Repeated);
    assert_eq!(repeated.len(), 1, "{repeated:?}");
    assert!(repeated[0].contains("write the count wording \"{n} entry|{n} entries\"; write it once as children_count under [site]."), "{repeated:?}");
    assert_eq!(kinds.iter().filter(|k| repeated[0].contains(&format!("[terms.{k}]"))).count(), 5, "{repeated:?}");

    let moved = format!("children_count = \"{{n}} entry|{{n}} entries\"\n{}", config.replace("count = \"{n} entry|{n} entries\"\n", ""));
    assert!(output(&site) == output(&Site::with_config(&moved, &pages)), "following the advice changes the build");
}

/// Kinds that restate the site's own wording leave `[site]` where it is: moving
/// another kind's wording there would change theirs once they are deleted.
#[test]
fn a_wording_most_kinds_repeat_stays_put_while_others_restate_the_sites() {
    let own = ["rivers", "towns"];
    let kinds = ["topics", "stages", "regions"];
    let mut config = String::from("children_count = \"{n} source|{n} sources\"\n");
    config.extend(own.iter().map(|k| format!("\n[terms.{k}]\nfields = [\"{k}\"]\ncount = \"{{n}} source|{{n}} sources\"\n")));
    config.extend(kinds.iter().map(|k| format!("\n[terms.{k}]\nfields = [\"{k}\"]\ncount = \"{{n}} entry|{{n}} entries\"\n")));
    let fields: String = own.iter().chain(kinds.iter()).map(|k| format!("{k}: [A]\n")).collect();
    let page = format!("---\ntitle: X\n{fields}---\n");
    let pages = [("index.md", "---\ntitle: Home\n---\n"), ("x.md", page.as_str())];
    let site = Site::with_config(&config, &pages);
    assert_eq!(said(&site, Kind::Repeated), Vec::<String>::new());
    let restated: Vec<String> = said(&site, Kind::Default).into_iter().filter(|f| f.contains("children_count under [site]")).collect();
    assert_eq!(restated, own.map(|k| format!(".moss/config.toml [terms.{k}]: delete count; children_count under [site] says the same.")));

    let deleted = config.replace("fields = [\"towns\"]\ncount = \"{n} source|{n} sources\"\n", "fields = [\"towns\"]\n").replace("fields = [\"rivers\"]\ncount = \"{n} source|{n} sources\"\n", "fields = [\"rivers\"]\n");
    assert!(output(&site) == output(&Site::with_config(&deleted, &pages)), "following the advice changes the build");
}

#[test]
fn a_repeated_value_goes_to_the_home_the_folder_has() {
    let page = "---\ntitle: P\nnav: false\n---\n";
    let edition = "---\ntitle: P\nnav: false\nlang: de\n---\n";
    let pages = [
        ("index.md", "---\ntitle: Home\n---\n"),
        ("docs/docs.md", "---\ntitle: Docs\n---\n"),
        ("docs/p.md", page), ("docs/q.md", page), ("docs/r.md", page),
        ("loose/p.md", page), ("loose/q.md", page), ("loose/r.md", page),
        ("de/index.md", "---\ntitle: Start\n---\n"),
        ("de/docs/docs.md", "---\ntitle: Doku\n---\n"),
        ("de/docs/p.md", edition), ("de/docs/q.md", edition), ("de/docs/r.md", edition),
    ];
    let site = Site::new(&pages);
    let found = said(&site, Kind::Repeated);
    assert_eq!(found, [
        "de/docs/docs.md: all 3 pages under it set nav: false; write it once under its cascade:.",
        "docs/docs.md: all 3 pages under it set nav: false; write it once under its cascade:.",
    ]);
    let moved: Vec<(String, String)> = pages
        .iter()
        .map(|(p, t)| match *p {
            "docs/docs.md" | "de/docs/docs.md" => (p.to_string(), t.replace("\n---\n", "\ncascade:\n  nav: false\n---\n")),
            p if p.contains("docs/") => (p.to_string(), t.replace("nav: false\n", "")),
            p => (p.to_string(), t.to_string()),
        })
        .collect();
    assert!(output(&site) == output(&Site::new(&refs(&moved))), "following the advice changes the build");
}

/// Cascade carries only a boolean `children`, which makes no article a listing.
#[test]
fn an_article_s_listing_keys_change_nothing_under_a_cascaded_children() {
    let pages = |keys: &str| {
        Site::new(&[
            ("index.md", "---\ntitle: Home\n---\n"),
            ("docs/index.md", "---\ntitle: Docs\ncascade:\n  children: true\n---\n"),
            ("docs/page.md", &format!("---\ntitle: Page\n{keys}---\n\nText.\n")),
            ("docs/other.md", "---\ntitle: Other\n---\n\nText.\n"),
        ])
    };
    let set = pages("sort: title\nchildren_style: grid\n");
    let found = said(&set, Kind::NoEffect);
    assert!(found.iter().any(|f| f.contains("sort")) && found.iter().any(|f| f.contains("children_style")), "{found:?}");
    assert_eq!(output(&set), output(&pages("")));
}

/// `children: [[docs]]` makes an article a listing, ordered by the folder's own `sort`.
#[test]
fn an_article_that_lists_a_folder_reads_its_style_and_not_its_sort() {
    let pages = |keys: &str| {
        Site::new(&[
            ("index.md", "---\ntitle: Home\n---\n"),
            ("docs/index.md", "---\ntitle: Docs\n---\n"),
            ("docs/a.md", "---\ntitle: A\ndate: 2026-01-01\n---\n\nText.\n"),
            ("docs/b.md", "---\ntitle: B\ndate: 2026-02-01\n---\n\nText.\n"),
            ("list.md", &format!("---\ntitle: List\nchildren: \"[[docs]]\"\n{keys}---\n")),
        ])
    };
    let sorted = pages("sort: title\nchildren_style: grid\n");
    let found = said(&sorted, Kind::NoEffect);
    assert!(found.iter().any(|f| f.contains("sort")) && !found.iter().any(|f| f.contains("children_style")), "{found:?}");
    let styled = output(&pages("children_style: grid\n"));
    assert_eq!(output(&sorted), styled);
    assert_ne!(styled, output(&pages("")));
}

/// A `[site]` key set to the default the settings table names builds what the
/// key left out builds, so a finding that says "delete it" is true.
#[test]
fn every_site_default_builds_what_leaving_the_key_out_builds() {
    let pages = [
        ("index.md", "---\ntitle: Home\n---\n\n# Home\n\nText with a hard\nbreak.\n"),
        ("a/index.md", "---\ntitle: A\n---\n\n![[b]]\n"),
        ("a/b.md", "---\ntitle: B\n---\n\nText.\n"),
    ];
    let without = output(&Site::new(&pages));
    let describe = moss_build::config::site_settings::SITE_SETTINGS;
    let differ: Vec<&str> = describe
        .iter()
        .filter_map(|s| Some((s.name, s.default?, s.r#type)))
        .filter(|(name, default, kind)| {
            let line = if *kind == "bool" { format!("{name} = {default}\n") } else { format!("{name} = \"{default}\"\n") };
            output(&Site::with_config(&line, &pages)) != without
        })
        .map(|(name, ..)| name)
        .collect();
    assert!(differ.is_empty(), "set to its default, these keys change the build: {differ:?}");
}

#[test]
fn a_simplify_finding_alone_makes_doctor_report_a_problem() {
    let problem = |site: &Site| {
        let only_simplify = moss_build::cli::doctor::Checks { math: false, surface: false, simplify: true, templates: false };
        moss_build::cli::doctor::report(&site.root, only_simplify, false).1
    };
    assert!(!problem(&Site::new(&[("index.md", "---\ntitle: Home\n---\n")])));
    assert!(problem(&Site::new(&[("index.md", "---\ntitle: Home\n---\n"), ("lone.md", "---\ntitle: Lone\nsort: date\n---\n")])));
}
