//! A folder listing names the folder it lists on its `.moss-cards` wrapper,
//! as `data-list-folder`, in the form `body[data-path]` takes, so a theme
//! scopes a kind of listing by its folder on every page that embeds it.

use crate::site::Site;

fn attr(html: &str, css: &str, name: &str) -> Vec<String> {
    let doc = scraper::Html::parse_document(html);
    doc.select(&scraper::Selector::parse(css).unwrap()).map(|e| e.value().attr(name).unwrap_or("").to_string()).collect()
}

#[test]
fn a_listing_names_its_folder_where_it_lives_and_where_it_is_embedded() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\nchildren: false\n---\n\n![[reading/|style:summary]]\n\n:::grid 2\n[[older]]\n+++\n[[newer]]\n:::\n"),
        ("reading/index.md", "---\ntitle: Reading\n---\n"),
        ("reading/older.md", "---\ntitle: Older Essay\ndate: 2021-03-04\n---\n\nText.\n"),
        ("reading/newer.md", "---\ntitle: Newer Essay\ndate: 2024-05-06\n---\n\nText.\n"),
    ]);

    let own = site.html("reading/index.html");
    assert_eq!(attr(&own, ".moss-cards", "data-list-folder"), ["/reading/"]);
    assert_eq!(attr(&own, "body", "data-path"), ["/reading/"], "the same form as the folder's own address");

    let home = site.html("index.html");
    assert_eq!(attr(&home, ".moss-grid .moss-card", "data-source-file"), ["reading/older.md", "reading/newer.md"]);
    assert_eq!(attr(&home, "[data-list-folder]", "data-list-folder"), ["/reading/"], "only the embed names a folder, not the hand-picked grid");
}

#[test]
fn a_translated_listing_names_its_folder_as_body_data_path_does() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nText.\n"),
        ("de/index.md", "---\ntitle: Start\n---\n\nWillkommen.\n"),
        ("de/blog/index.md", "---\ntitle: Blog\n---\n"),
        ("de/blog/erster.md", "---\ntitle: Erster\ndate: 2026-10-15\n---\n\nText.\n"),
        ("de/blog/zweiter.md", "---\ntitle: Zweiter\ndate: 2026-10-16\n---\n\nText.\n"),
    ]);

    let blog = site.html("de/blog/index.html");
    assert_eq!(attr(&blog, "body", "data-path"), ["/de/blog/"]);
    assert_eq!(attr(&blog, ".moss-cards", "data-list-folder"), ["/de/blog/"]);
}

#[test]
fn every_listing_style_carries_the_folder() {
    for style in ["summary", "lead", "grid", "list"] {
        let site = Site::new(&[
            ("index.md", &format!("---\ntitle: Home\nchildren: false\n---\n\n![[reading/|style:{style}]]\n")),
            ("reading/index.md", "---\ntitle: Reading\nchildren: false\n---\n"),
            ("reading/older.md", "---\ntitle: Older Essay\ndate: 2021-03-04\n---\n\nText.\n"),
        ]);
        assert_eq!(attr(&site.html("index.html"), ".moss-cards", "data-list-folder"), ["/reading/"], "{style}");
    }
}

/// A gift guide lists its sections as a grid and then each section under its
/// heading: the section's card leads down the page, not away from it.
#[test]
fn a_folder_card_leads_to_its_own_listing_on_the_same_page() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Gifts\nchildren: false\n---\n\n![[Gifts/|style:grid]]\n\n## Books\n\n![[Gifts/Books/|style:summary]]\n\n## Tools\n\n![[Gifts/Tools/|style:summary]]\n"),
        ("Gifts/index.md", "---\ntitle: Gifts\n---\n"),
        ("Gifts/Books/index.md", "---\ntitle: Books\n---\n"),
        ("Gifts/Books/novel.md", "---\ntitle: A Novel\n---\n\nText.\n"),
        ("Gifts/Tickets/index.md", "---\ntitle: Tickets\n---\n"),
        ("Gifts/Tools/index.md", "---\ntitle: Tools\n---\n"),
        ("Gifts/Tickets/show.md", "---\ntitle: A Show\n---\n\nText.\n"),
    ]);
    let home = site.html("index.html");
    let grid = r#"[data-list-folder="/gifts/"] a.moss-card"#;
    let hrefs = attr(&home, grid, "href");
    assert!(hrefs.iter().any(|h| h == "#books"), "the Books card leads to its heading: {hrefs:?}");
    assert!(hrefs.iter().any(|h| h.contains("gifts/tickets")), "a section listed nowhere on the page keeps its own address: {hrefs:?}");
    assert!(hrefs.iter().any(|h| h.contains("gifts/tools")), "an empty section's heading is dropped, so its card keeps its own address: {hrefs:?}");
}
