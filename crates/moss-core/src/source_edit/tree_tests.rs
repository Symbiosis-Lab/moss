use super::tree::*;

fn page(path: &str, frontmatter: &str, modified: f64) -> ListingEntry {
    serde_json::from_value(serde_json::json!({"path": path, "is_dir": false, "modified": modified, "frontmatter": frontmatter})).unwrap()
}

fn dir(path: &str) -> ListingEntry {
    serde_json::from_value(serde_json::json!({"path": path, "is_dir": true})).unwrap()
}

fn names(entries: &[ListingEntry], folder: &str) -> Vec<String> {
    let options = TreeOptions { root_name: "Site".into(), directory: folder.into(), ..Default::default() };
    build_tree(entries, &options).into_iter().map(|n| n.name).collect()
}

#[test]
fn a_folder_sorted_by_title_lists_by_title_not_by_recency() {
    let entries = [
        dir("docs"),
        page("docs/index.md", "---
sort: title
---
", 1.0),
        page("docs/zebra.md", "---
title: Zebra
---
", 300.0),
        page("docs/apple.md", "---
title: Apple
---
", 100.0),
        page("docs/mango.md", "---
title: Mango
---
", 200.0),
    ];
    assert_eq!(names(&entries, "docs"), ["index.md", "apple.md", "mango.md", "zebra.md"]);
}

#[test]
fn a_folder_with_orders_lists_by_order() {
    let entries = [
        dir("docs"),
        page("docs/index.md", "", 1.0),
        page("docs/a.md", "---
order: 2
---
", 300.0),
        page("docs/b.md", "---
order: 1
---
", 100.0),
        page("docs/c.md", "", 900.0),
    ];
    assert_eq!(names(&entries, "docs"), ["index.md", "b.md", "a.md", "c.md"]);
}

#[test]
fn an_explicit_sort_list_orders_the_folder() {
    let entries = [
        dir("docs"),
        page("docs/index.md", "---
sort: [two, one]
---
", 1.0),
        page("docs/one.md", "---
date: 2025-02-01
---
", 1.0),
        page("docs/two.md", "---
date: 2025-01-01
---
", 1.0),
    ];
    assert_eq!(names(&entries, "docs"), ["index.md", "two.md", "one.md"]);
}

#[test]
fn a_file_mtime_is_not_a_date() {
    let entries = [
        dir("docs"),
        page("docs/index.md", "", 1.0),
        page("docs/old.md", "---\ndate: 2020-01-01\n---\n", 1.0),
        page("docs/fresh.md", "", 4_000_000_000.0),
    ];
    let options = TreeOptions { root_name: "Site".into(), directory: "docs".into(), ..Default::default() };
    let tree = build_tree(&entries, &options);
    assert_eq!(tree.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["index.md", "old.md", "fresh.md"]);
    assert_eq!((tree[2].publish_date.as_deref(), tree[2].date_source), (None, DateSource::None));
}

#[test]
fn subfolders_sit_among_pages_by_their_home_pages_date() {
    let entries = [
        dir("docs"),
        dir("docs/sub"),
        page("docs/index.md", "", 1.0),
        page("docs/new.md", "---
date: 2025-05-01
---
", 1.0),
        page("docs/old.md", "---
date: 2023-05-01
---
", 1.0),
        page("docs/sub/index.md", "---
date: 2024-05-01
---
", 1.0),
    ];
    assert_eq!(names(&entries, "docs"), ["index.md", "new.md", "sub", "old.md"]);
}

#[test]
fn the_home_leads_drafts_follow_the_rule_and_other_files_trail() {
    let entries = [
        page("chosen.md", "---
home: true
---
", 1.0),
        page("2025-03-01-draft.md", "---
draft: true
---
", 1.0),
        page("2025-06-01-post.md", "", 1.0),
        page("zebra.png", "", 9.0),
        page("apple.png", "", 1.0),
    ];
    assert_eq!(names(&entries, ""), ["chosen.md", "2025-06-01-post.md", "2025-03-01-draft.md", "apple.png", "zebra.png"]);
}

#[test]
fn a_date_past_the_frontmatter_window_is_no_date() {
    let late = format!("---
padding: {}
date: 2099-01-01
---
", "x".repeat(FRONTMATTER_PREFIX_BYTES));
    let entries = [dir("d"), page("d/index.md", "", 1.0), page("d/a.md", &late, 1.0), page("d/b.md", "---
date: 2020-01-01
---
", 1.0)];
    assert_eq!(names(&entries, "d"), ["index.md", "b.md", "a.md"]);
}

#[test]
fn flat_listing_preserves_visibility_election_dates_and_recency() {
    let entries: Vec<ListingEntry> = serde_json::from_value(serde_json::json!([
        {"path":".secret", "is_dir":false},
        {"path":".moss", "is_dir":true},
        {"path":".moss/cache", "is_dir":true},
        {"path":".moss/config.toml", "is_dir":false},
        {"path":".moss/theme", "is_dir":true},
        {"path":".moss/theme/site.css", "is_dir":false},
        {"path":"notes", "is_dir":true},
        {"path":"notes/.draft.md", "is_dir":false},
        {"path":"notes/Thumbs.db", "is_dir":false},
        {"path":"notes/dated.md", "is_dir":false, "frontmatter":"date: 2025-12-01\n---\nBody"},
        {"path":"photo.png", "is_dir":false, "modified":2000000000.0},
        {"path":"index.md", "is_dir":false},
        {"path":"chosen.md", "is_dir":false, "frontmatter":"---\nhome: true\n---\nBody"},
        {"path":"2025-01-01-post.md", "is_dir":false},
        {"path":"undated.md", "is_dir":false, "modified":100.0},
        {"path":"node_modules", "is_dir":true},
        {"path":"target", "is_dir":true}
    ])).unwrap();
    let options = TreeOptions { root_name: "Site".into(), ..Default::default() };
    let forest = build_tree(&entries, &options);
    assert_eq!(forest.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["chosen.md", "notes", "2025-01-01-post.md", "index.md", "undated.md", "photo.png"]);
    let notes = forest.iter().find(|n| n.name == "notes").unwrap();
    // Desktop historically hides root dotfiles, but retains nested dotfiles.
    assert!(notes.children.as_ref().unwrap().iter().any(|n| n.name == ".draft.md"));
    assert_eq!(notes.children.as_ref().unwrap().len(), 2);
    let with_internal = build_tree(&entries, &TreeOptions { show_internal: true, ..options });
    let moss = with_internal.iter().find(|n| n.name == ".moss").unwrap();
    assert_eq!(moss.hidden, 1);
    assert_eq!(moss.children.as_ref().unwrap().len(), 2);
}

#[test]
fn frontmatter_prefix_ignores_late_closers_and_split_utf8() {
    let header = "---\ndate: 2099-01-01\nhome: true\npadding: ";
    let long = format!("{header}{}\n---\nBody", "x".repeat(FRONTMATTER_PREFIX_BYTES));
    let split = format!("{header}{}河\n---\nBody", "x".repeat(FRONTMATTER_PREFIX_BYTES - header.len() - 1));
    assert!(!split.is_char_boundary(FRONTMATTER_PREFIX_BYTES));
    for text in [long, split] {
        let full = crate::frontmatter::frontmatter_map(&text);
        assert_eq!(full["date"].as_str(), Some("2099-01-01"));
        assert_eq!(full["home"].as_bool(), Some(true));
        let prefix = &text.as_bytes()[..FRONTMATTER_PREFIX_BYTES];
        assert!(frontmatter_from_prefix(text.as_bytes()).is_empty());
        assert_eq!(frontmatter_from_prefix(text.as_bytes()), frontmatter_from_prefix(prefix));
    }
    let short = b"---\ndate: 2099-01-01\nhome: true\n---\nBody";
    assert_eq!(frontmatter_from_prefix(short)["home"].as_bool(), Some(true));
}

/// The names of a folder's pages and subfolders, home aside, in the order the
/// build's own listing sort gives them.
fn built_order(site: &[crate::page::site_page::PageFacts], folder: &str) -> Vec<String> {
    let home_url = if folder.is_empty() { "index.html".to_string() } else { format!("{folder}/index.html") };
    let (_, resolved, _) = crate::sort::direct_children_sorts(site).into_iter().find(|(i, _, _)| site[*i].url_path == home_url).unwrap();
    let prefix = home_url.trim_end_matches("index.html");
    let children: Vec<&crate::page::site_page::PageFacts> = site.iter().filter(|p| {
        p.url_path != home_url && p.url_path.strip_prefix(prefix).is_some_and(|rem| {
            let name = rem.trim_end_matches("/index.html").trim_end_matches('/');
            !name.is_empty() && !name.contains('/')
        })
    }).collect();
    crate::sort::sort_by_resolved(&children, &resolved).into_iter().map(|p| crate::sort::SortableDoc::order_match_name(p).to_string()).collect()
}

fn tree_order(texts: &[(&str, &str)], folder: &str) -> Vec<String> {
    let mut entries: Vec<ListingEntry> = texts.iter().map(|(p, t)| page(p, t, 0.0)).collect();
    for (p, _) in texts {
        let mut parent = *p;
        while let Some((d, _)) = parent.rsplit_once('/') {
            if !entries.iter().any(|e| e.is_dir && e.path == d) { entries.push(dir(d)); }
            parent = d;
        }
    }
    let options = TreeOptions { root_name: "site".into(), directory: folder.into(), ..Default::default() };
    build_tree(&entries, &options).into_iter().filter(|n| !n.is_home).map(|n| {
        if n.is_dir { n.name } else { crate::i18n::clean_stem_only(n.name.rsplit_once('.').map_or(&n.name, |(s, _)| s)) }
    }).collect()
}

#[test]
fn the_tree_orders_a_folder_as_the_build_does() {
    use crate::page::site_page::site_pages;
    let texts = [
        ("index.md", "---\nsort: [zebra, sub]\n---\n# Home\n"),
        ("zebra.zh.md", "# Zebra\n"),
        ("alpha.md", "# Alpha\n"),
        ("zeta.md", "# Zeta\n"),
        ("sub/index.md", "# Sub\n"),
        ("sub/x.md", "# X\n"),
        ("notes/index.md", "---\nsort: title\n---\n# Notes\n"),
        ("notes/2025-01-02.md", "Between the two\n"),
        ("notes/mid.md", "# Mid\n"),
        ("notes/aaa.md", "# Aaa\n"),
    ];
    let map: std::collections::HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = map.keys().cloned().collect();
    files.sort();
    let site = site_pages(&map, &crate::page::SiteBundle { files, lang: "en".into(), ..Default::default() }, "site").pages;
    for folder in ["", "notes"] {
        assert_eq!(tree_order(&texts, folder), built_order(&site, folder), "folder {folder:?}");
    }
    // The page named in `sort:` by its clean stem and the subfolder lead; a stamped page with no title sorts by its opening words.
    assert_eq!(built_order(&site, "")[..2], ["zebra", "sub"]);
    assert_eq!(built_order(&site, "notes"), ["aaa", "2025-01-02", "mid"]);
}

#[test]
fn an_ordered_subfolder_leads_pages_that_carry_no_order_in_the_tree_and_the_build() {
    use crate::page::site_page::site_pages;
    let texts = [
        ("index.md", "# Home\n"),
        ("alpha.md", "# Alpha\n"),
        ("beta.md", "# Beta\n"),
        ("guide/index.md", "---\norder: 1\n---\n# Guide\n"),
    ];
    let map: std::collections::HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = map.keys().cloned().collect();
    files.sort();
    let site = site_pages(&map, &crate::page::SiteBundle { files, lang: "en".into(), ..Default::default() }, "site").pages;
    assert_eq!(built_order(&site, ""), ["guide", "alpha", "beta"]);
    assert_eq!(tree_order(&texts, ""), ["guide", "alpha", "beta"]);
}
