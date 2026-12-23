//! `sections` and `block_width` set under `[site]` reach a built page, and
//! what moss adds after a page's own text stays outside its sections.

use crate::site;

use site::Site;

const SECTION: &str = r#"<section class="moss-section" data-width="screen">"#;

fn article(html: &str) -> &str {
    let start = html.find("<article").expect("an article");
    let end = html.find("</article>").expect("the article's end");
    html.get(start..end).unwrap()
}

#[test]
fn the_site_settings_frame_a_page_and_the_listing_stays_after_the_last_section() {
    let site = Site::with_config(
        "sections = true\nblock_width = \"wide\"\n",
        &[
            ("index.md", "---\ntitle: Hall\n---\n\nWelcome.\n"),
            ("rooms/index.md", "---\ntitle: Rooms\n---\n\nLead.\n\n## Sizes\n\n:::grid 2\nSmall\n+++\nLarge\n:::\n\n## Prices\n\nOn request.\n"),
            ("rooms/attic.md", "---\ntitle: Attic\ndate: 2026-01-02\n---\n\nUnder the roof.\n"),
        ],
    );
    let page = site.html("rooms/index.html");
    let body = article(&page);
    assert_eq!(body.matches(SECTION).count(), 3, "{body}");
    assert!(body.contains(r#"data-width="wide""#), "{body}");
    let last_close = body.rfind("</section>").expect("a closed section");
    let listing = body.find("Attic").expect("the folder's listing");
    assert!(listing > last_close, "the listing is inside a section: {body}");
    for rel in ["index.html", "rooms/index.html", "rooms/attic/index.html"] {
        assert!(!site.html(rel).contains("moss-sections-end"), "{rel}");
    }
}

#[test]
fn a_site_without_the_settings_has_no_sections_and_no_widened_grid() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Hall\n---\n\nWelcome.\n\n## Sizes\n\n:::grid 2\nSmall\n+++\nLarge\n:::\n"),
    ]);
    let page = site.html("index.html");
    assert!(!page.contains(SECTION), "{page}");
    assert!(!article(&page).contains("data-width"), "{page}");
}

/// `block_width` widens the author's grids and bands only: moss's own date row
/// and an open callout keep the column, as a folded callout does.
#[test]
fn block_width_leaves_the_date_row_and_an_open_callout_in_the_column() {
    let site = Site::with_config(
        "block_width = \"wide\"\n",
        &[
            ("index.md", "---\ntitle: Hall\n---\n\nWelcome.\n"),
            ("post.md", "---\ntitle: Post\ndate: 2026-03-04\n---\n\nLead.\n\n> [!note]\n> Open.\n\n::: {.band}\nA band.\n:::\n"),
        ],
    );
    let page = site.html("post/index.html");
    let body = article(&page);
    assert_eq!(body.matches("data-width").count(), 1, "{body}");
    assert!(body.contains(r#"<div class="band" data-width="wide">"#), "{body}");
    assert!(body.contains(r#"<div class="moss-date-line date-line">"#), "{body}");
    assert!(body.contains(r#"<div class="moss-callout callout" data-type="note""#), "{body}");
}
