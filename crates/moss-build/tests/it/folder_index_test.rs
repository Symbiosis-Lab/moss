//! `/_moss/folders.json`, what a word in the path opens: the folder's own page,
//! then the rows its listing draws, in the order it draws them.

use std::collections::BTreeMap;

use crate::site;

use site::Site;

type Folders = BTreeMap<String, Vec<(String, String)>>;

fn folders(site: &Site) -> Folders {
    serde_json::from_str(&site.html("_moss/folders.json")).unwrap()
}

fn addresses(rows: &[(String, String)]) -> Vec<&str> {
    rows.iter().map(|(url, _)| url.as_str()).collect()
}

/// The addresses the page's body links to, in order, each once.
fn drawn(site: &Site, page: &str) -> Vec<String> {
    let html = site.html(page);
    let main = &html[html.find("<main").unwrap()..html.find("</main>").unwrap()];
    let mut seen = Vec::new();
    for href in site::hrefs_in(main) {
        if href.starts_with('/') && !seen.iter().any(|s| s == href) {
            seen.push(href.to_string());
        }
    }
    seen
}

#[test]
fn a_folders_rows_are_its_own_page_and_then_its_drawn_listing() {
    let site = Site::with_config("floating_nav = true\n", &[
        ("index.md", "---\ntitle: Harbour\n---\n\nHome.\n"),
        ("docs/index.md", "---\ntitle: Get started\nnav_label: Docs\nsort: order\n---\n"),
        ("docs/write/index.md", "---\ntitle: Write\norder: 1\nsort: title\n---\n"),
        ("docs/write/zebra.md", "---\ntitle: Zebra\n---\n"),
        ("docs/write/apple.md", "---\ntitle: Apple\n---\n"),
        ("docs/share.md", "---\ntitle: Share\norder: 2\n---\n"),
        ("docs/ask.md", "---\ntitle: Ask\norder: 3\n---\n"),
        ("docs/gone.md", "---\ntitle: Gone\nlisted: false\n---\n"),
        ("docs/wip.md", "---\ntitle: Wip\ndraft: true\n---\n"),
        ("docs/quiet.md", "---\ntitle: Quiet\nsearch_engines: false\n---\n"),
        ("docs/forum.md", "---\ntitle: Forum\npartial: true\nlisted: true\norder: 4\nexternal_url: https://example.org/forum\n---\n"),
        ("docs/nowhere.md", "---\ntitle: Nowhere\npartial: true\nlisted: true\norder: 5\n---\n"),
        // No page of its own: moss generates one.
        ("log/old.md", "---\ntitle: Old\ndate: 2024-05-01\n---\n"),
        ("log/new.md", "---\ntitle: New\ndate: 2026-05-01\n---\n"),
        ("log/middle.md", "---\ntitle: Middle\ndate: 2025-05-01\n---\n"),
        ("empty/index.md", "---\ntitle: Empty\n---\n"),
        ("hidden/index.md", "---\ntitle: Hidden\nsearch_engines: false\n---\n"),
        ("hidden/a.md", "---\ntitle: A\n---\n"),
    ]);
    let folders = folders(&site);
    assert_eq!(folders.keys().collect::<Vec<_>>(), ["/docs/", "/docs/write/", "/log/"]);
    let names: Vec<&str> = folders["/docs/"].iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["Get started", "Write", "Share", "Ask", "Forum"]);
    assert_eq!(addresses(&folders["/docs/"])[4], "https://example.org/forum");
    for (key, page) in [("/docs/write/", "docs/write/index.html"), ("/log/", "log/index.html")] {
        assert_eq!(addresses(&folders[key])[1..], drawn(&site, page), "{key}");
    }
    assert_eq!(addresses(&folders["/log/"]), ["/log/", "/log/new/", "/log/middle/", "/log/old/"]);
}

#[test]
fn a_page_with_a_path_asks_for_the_menu_only_under_floating_nav() {
    let pages: &[(&str, &str)] = &[
        ("index.md", "---\ntitle: Harbour\n---\n\nHome.\n"),
        ("docs/index.md", "---\ntitle: Docs\n---\n"),
        ("docs/one.md", "---\ntitle: One\n---\n"),
        ("docs/alone.md", "---\ntitle: Alone\nbreadcrumb: false\n---\n"),
        ("docs/bare.md", "---\ntitle: Bare\nchrome: none\n---\n"),
    ];
    let asks = |site: &Site, page: &str| site.html(page).contains(" data-path-menu");
    let on = Site::with_config("floating_nav = true\n", pages);
    assert!(asks(&on, "docs/one/index.html") && asks(&on, "docs/index.html"));
    for page in ["index.html", "docs/alone/index.html", "docs/bare/index.html"] {
        assert!(!asks(&on, page), "{page} draws no trail");
    }
    let links = Site::with_config("floating_nav = true\nheader = \"nav\"\n", pages);
    assert!(!asks(&links, "docs/one/index.html"));
    let off = Site::with_config("", pages);
    assert!(!asks(&off, "docs/one/index.html"));
    assert!(!off.output("_moss/folders.json").exists());
}
