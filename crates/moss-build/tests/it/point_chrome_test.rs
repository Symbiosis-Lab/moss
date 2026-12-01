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

/// A jump lands on the line the editor holds: the body after the frontmatter,
/// counted from its first line. Each marker paragraph sits below a construct
/// that rewrites or expands lines before the parse.
#[test]
fn a_target_line_is_the_line_in_the_editors_body() {
    let body = [
        "", "P1 first", "", "%% a comment", "over two lines %%", "", "P2 after the comment", "",
        "![[note]]", "", "P3 after the embed", "", "<!-- raw", "comment -->", "", "P4 after the html comment", "",
        ":::grid 2", "left", "+++", "right", ":::", "", "P5 after the grid", "",
    ];
    let text = format!("---\ntitle: Lines\n---\n{}", body.join("\n"));
    let site = Site::new(&[
        ("index.md", "---\ntitle: Harbour\n---\n\nHome.\n"),
        ("lines.md", &text),
        ("note.md", "---\ntitle: Note\n---\n\nn1\n\nn2\n\nn3\n"),
    ]);
    let html = site.html("lines/index.html");
    let wrong: Vec<String> = body.iter().enumerate().filter(|(_, l)| l.starts_with('P')).filter_map(|(i, line)| {
        let marker = line.split(' ').next().unwrap();
        let drawn = html.split(&format!(">{marker} ")).next().unwrap().rsplit("data-source-line=\"").next().unwrap().split('"').next().unwrap();
        (drawn != (i + 1).to_string()).then(|| format!("{marker} is on body line {} of the editor, the page says {drawn}", i + 1))
    }).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}
