use super::*;

fn doc_of(markdown: &str) -> Document {
    crate::ast::parse(markdown)
}

fn sectioned_html(markdown: &str) -> String {
    let mut doc = doc_of(markdown);
    let closes_page = ends_in_hero(&doc);
    section_footer_blocks(&mut doc, closes_page);
    crate::ast::render_document(&doc, &crate::ast::DefaultHooks::new())
}

#[test]
fn a_footer_without_headings_is_unchanged() {
    let md = "Lead text\n\n- One\n";
    let plain = crate::ast::render_document(&doc_of(md), &crate::ast::DefaultHooks::new());
    assert_eq!(sectioned_html(md), plain);
}

#[test]
fn each_heading_starts_a_section_and_the_lead_is_its_own() {
    let out = sectioned_html("Lead\n\n## Site\n\n- A\n\n## Contact\n\nMail\n");
    assert_eq!(out.matches("<section>").count(), 3, "{out}");
    assert!(out.starts_with("<section>\n<p>Lead</p>\n</section>\n<section>\n<h2"), "{out}");
    assert!(out.ends_with("<p>Mail</p>\n</section>\n"), "{out}");
}

#[test]
fn an_empty_heading_starts_no_column() {
    let md = "Lead\n\n## \n\n- One\n";
    let out = sectioned_html(md);
    assert!(!out.contains("<section>") && !out.contains("<h2"), "{out}");
    assert_eq!(sectioned_html("## Site\n\nA\n\n## \n\nB\n").matches("<section>").count(), 1);
}

#[test]
fn a_deeper_heading_stays_in_its_section_and_a_higher_one_closes_it() {
    let out = sectioned_html("## A\n\n### A1\n\nx\n\n## B\n\n# C\n");
    assert_eq!(out.matches("<section>").count(), 3, "{out}");
    assert!(out.contains("</h3>\n<p>x</p>\n</section>"), "{out}");
}

#[test]
fn a_heading_inside_another_block_does_not_split() {
    let out = sectioned_html("- ## Item\n\n> ## Quoted\n\nx\n");
    assert!(!out.contains("<section>"), "{out}");
}

#[test]
fn a_thematic_break_ends_the_columns_and_starts_the_bottom_row() {
    let out = sectioned_html("## A\n\nx\n\n## B\n\ny\n\n---\n\nLegal text\n\nMore\n");
    assert_eq!(out.matches("<section>").count(), 2, "{out}");
    assert!(out.contains("</section>\n<div class=\"footer-bottom\">\n<p>Legal text</p>\n<p>More</p>\n</div>\n"), "{out}");
    assert!(!out.contains("<hr"), "{out}");
}

#[test]
fn a_break_without_headings_makes_the_top_one_section() {
    let out = sectioned_html("Top\n\n---\n\nBottom\n");
    assert_eq!(out, "<section>\n<p>Top</p>\n</section>\n<div class=\"footer-bottom\">\n<p>Bottom</p>\n</div>\n");
}

#[test]
fn a_trailing_break_leaves_no_empty_bottom_row() {
    assert!(!sectioned_html("## A\n\nx\n\n---\n").contains("footer-bottom"));
}

#[test]
fn raw_html_does_not_change_where_sections_split() {
    let md = "## One\n\n<script>for(var i=0;i<3;i++){}</script>\n\n## Two\n\n<ul><li>a<li>b</ul>\n\n## Three\n";
    assert_eq!(sectioned_html(md).matches("<section>").count(), 3);
}

#[test]
fn a_section_never_cuts_through_a_fenced_div() {
    let out = sectioned_html("::: {center}\n## Site\n\nAbout.\n\n## More\n\n---\n:::\n\n---\n\nLinks\n");
    assert_eq!(out.matches("<section>").count(), 1, "{out}");
    let section = &out[out.find("<section>").unwrap()..out.find("</section>").unwrap()];
    assert_eq!((section.matches("<div").count(), section.matches("</div>").count()), (1, 1), "{out}");
    assert!(out[out.find("</section>").unwrap()..].contains("class=\"footer-bottom\""), "{out}");
}

#[test]
fn an_unpaired_or_commented_div_changes_no_section() {
    for raw in [
        "<div class=\"x\">",
        "</div>",
        "<!-- <div> -->",
        "<!-- <div> -->\n\n<div>\n\n</div>",
    ] {
        let out = sectioned_html(&format!("## One\n\n{raw}\n\n## Two\n\n## Three\n\n---\n\nLinks\n"));
        assert_eq!(out.matches("<section>").count(), 3, "{raw}: {out}");
        assert!(out.contains("class=\"footer-bottom\""), "{raw}: {out}");
    }
}

#[test]
fn a_commented_out_div_keeps_the_headings_between_as_columns() {
    let out = sectioned_html("## One\n\n<!-- <div> -->\n\n## Two\n\n## Three\n\n<!-- </div> -->\n");
    assert_eq!(out.matches("<section>").count(), 3, "{out}");
}
