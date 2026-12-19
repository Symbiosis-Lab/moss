//! Pointing at the page picks what a click would open. The footer is drawn
//! from `footer.md` (or from pages that say `footer: true`), so in the
//! preview it must name that file; today it is marked as chrome with no source.

use crate::site::Site;

fn footer_open_tag(html: &str) -> String {
    let at = html.find("<footer").unwrap_or_else(|| panic!("no footer: {html}"));
    html[at..].split('>').next().unwrap().to_string()
}

#[test]
fn the_footer_names_the_file_that_fills_it() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Harbour\n---\n\nHome text.\n"),
        ("about.md", "---\ntitle: About\n---\n\nWho we are.\n"),
        ("footer.md", "## Contact\n\nWrite to us.\n"),
    ]);
    let tag = footer_open_tag(&site.html("index.html"));
    assert!(tag.contains(r#"data-source-file="footer.md""#), "the footer is picked as footer.md: {tag}");
    assert!(!tag.contains("data-source-none"), "chrome with no source cannot be picked: {tag}");
}

#[test]
fn a_footer_of_page_links_names_each_page() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Harbour\n---\n\nHome text.\n"),
        ("privacy.md", "---\ntitle: Privacy\nfooter: true\n---\n\nWords.\n"),
    ]);
    let html = site.html("index.html");
    let link = html.split("footer-link").nth(1).unwrap_or_else(|| panic!("no footer link: {html}"));
    assert!(link.contains(r#"data-source-file="privacy.md""#), "the link is picked as the page it lists: {link}");
}
