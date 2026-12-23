//! `scroll-row.js` acts only on a scroll row in the page's own body, so only a
//! page with one links it, however many pages the site has.

use crate::site::Site;

const PAGES: &[(&str, &str)] = &[
    ("index.md", "---\ntitle: River Notes\n---\n\nThe water came up past the second step.\n"),
    ("related.md", "---\ntitle: Related\n---\n\n:::grid 3 {scroll label=\"Related\"}\n[About](/about/)\n+++\n[Elsewhere](https://example.org/)\n+++\n[Spring](/spring/)\n:::\n"),
    ("about.md", "---\ntitle: About\n---\n\nA small site about the river.\n"),
];

fn links_scroll_row(html: &str) -> bool {
    html.contains(r#"<script src="/_moss/js/scroll-row."#)
}

#[test]
fn only_the_page_with_a_scroll_row_links_its_script() {
    let site = Site::with_config("domain = \"example.com\"\n", PAGES);
    assert!(links_scroll_row(&site.html("related/index.html")), "the page with the row needs it");
    for page in ["index.html", "about/index.html"] {
        assert!(!links_scroll_row(&site.html(page)), "{page} has no scroll row but links scroll-row.js");
    }
}
