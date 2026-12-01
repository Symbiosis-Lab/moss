use super::Reach::{Children, Itself};
use super::*;
use crate::build::theme_lint::{strip_comments, style_rules};

fn found(css: &str) -> Vec<(String, Reach, bool)> {
    style_rules(css).iter().flat_map(hits).map(|h| (h.prefix(), h.reach, h.certain)).collect()
}

#[test]
fn a_selector_splits_into_compounds_outside_brackets_and_strings() {
    let parts = compounds("article.container > p:nth-child(2n + 1) ~ ul:has(> li + li)  a[title=\"a > b\"]");
    let shape: Vec<(Option<char>, &str)> = parts.iter().map(|c| (c.combinator, c.text)).collect();
    assert_eq!(shape, vec![
        (None, "article.container"),
        (Some('>'), "p:nth-child(2n + 1)"),
        (Some('~'), "ul:has(> li + li)"),
        (Some(' '), "a[title=\"a > b\"]"),
    ]);
    assert_eq!(compounds("> h1 + p").iter().map(|c| c.combinator).collect::<Vec<_>>(), vec![Some('>'), Some('+')]);
}

#[test]
fn a_rule_reads_a_body_block_s_position_or_order_inside_one_block() {
    let cases: &[(&str, &[(&str, Reach, bool)])] = &[
        ("article.container > p:nth-of-type(-n+5) { grid-column: 1 }", &[("article.container > p:nth-of-type(-n+5)", Itself, true)]),
        ("article > ul:first-of-type { grid-column: 2; grid-row: 1 }", &[("article > ul:first-of-type", Itself, true)]),
        ("body[data-page] article > p:first-of-type { font-size: 2rem }", &[("body[data-page] article > p:first-of-type", Itself, true)]),
        ("footer.container > p + .moss-buttons { color: red }", &[("footer.container > p + .moss-buttons", Itself, true)]),
        ("footer.container:has(> p + .moss-buttons) { display: flex }", &[("footer.container:has(> p + .moss-buttons)", Children, true)]),
        ("main > article:is(:has(> h1:first-child), .x) { color: red }", &[("main > article:is(:has(> h1:first-child), .x)", Children, true)]),
        ("article > .moss-article-title:has(+ figure) { display: none }", &[("article > .moss-article-title:has(+ figure)", Itself, true)]),
        // A descendant combinator leaves the parent unknown: doctor decides on built pages.
        ("article :is(h2, p:first-of-type) + h2 { color: red }", &[("article :is(h2, p:first-of-type)", Itself, false)]),
        (".moss-article-title + p { font-size: 2rem }", &[(".moss-article-title + p", Itself, false)]),
        ("ul > li:last-child { color: red }", &[("ul > li:last-child", Itself, false)]),
        ("article ul:has(> li svg) svg { grid-row: 2 }", &[("article ul:has(> li svg) svg", Itself, false)]),
        // Order inside one child, and no order at all.
        ("article ul:has(> li > a:first-child) { color: red }", &[]),
        ("article > ul:not(.x) li { color: red }", &[]),
        ("a, p > b { color: red }", &[]),
    ];
    for (css, want) in cases {
        let want: Vec<(String, Reach, bool)> = want.iter().map(|(s, r, c)| (s.to_string(), *r, *c)).collect();
        assert_eq!(found(css), want, "{css}");
    }
}

#[test]
fn a_rule_setting_only_the_seam_may_read_a_neighbour() {
    for seam in ["article > p + p { margin-top: 1em }", "article > h2 + h3 { margin-block-start: 0; border-top: 0 }", "footer.container > p + .moss-buttons { margin-block: 0 }"] {
        assert!(found(seam).is_empty(), "{seam}");
    }
    for not_seam in ["article > h2 + h3 { padding-top: 0 }", "article > h2 + h3 { padding: 0; border-top: 0 }", "article > h2 + h3 { padding-top: 0; border-bottom: 0 }", "article > p + p { margin: 0 }", "article > p + p { border: 0 }", "article > p + p { margin-top: 0; color: red }"] {
        assert_eq!(found(not_seam).len(), 1, "{not_seam}");
    }
}

#[test]
fn padding_is_seam_only_beside_the_same_side_s_border_set_to_nothing() {
    for seam in [
        "article > h2 + h3 { margin-block-start: 48px; padding-top: 0; border-top: 0 }",
        "article > h2 + h3 { padding-block-start: 0; border-block-start-style: none }",
        "article > h2 + h3 { padding-bottom: 0; border-bottom-width: 0 }",
    ] {
        assert!(found(seam).is_empty(), "{seam}");
    }
    assert_eq!(found("article > h2 + h3 { padding-top: 0 }").len(), 1);
    assert_eq!(found("article > h2 + h3 { padding: 0; border-top: 0 }").len(), 1);
    assert_eq!(found("article > h2 + h3 { padding-top: 0; border-top: 1px solid }").len(), 1);
}

#[test]
fn the_build_warns_on_the_selectors_that_read_a_body_block_s_position() {
    let css = "article.container > p:nth-of-type(-n+5) { grid-column: 1 }\n.moss-article-title + p { font-size: 2rem }\narticle > p + p { margin-top: 1em }\n";
    let warnings: Vec<String> = crate::build::theme_lint::lint_theme_css(css, crate::build::page::color_scheme::ColorScheme::Light).into_iter().filter(|w| w.contains("place among")).collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("article.container > p:nth-of-type(-n+5)"), "{warnings:?}");
}

#[test]
fn a_grid_line_number_or_an_order_places_a_block_by_number() {
    for (declaration, placed) in [
        ("grid-column: 2", true), ("grid-row: 1 / 3", true), ("grid-area: 2 / 1", true), ("order: -1", true),
        ("grid-column: 1 / -1", false), ("grid-column: span 2", false), ("grid-row: span 2 / auto", false), ("grid-area: main", false), ("order: 0", false),
    ] {
        assert_eq!(found(&format!("article > figure {{ {declaration} }}")).len(), usize::from(placed), "{declaration}");
    }
}

/// moss's own sheets read a body block's position only in these selectors,
/// each a deliberate exception, and the test fails both ways: a new hit and
/// an entry that no longer hits. The page title hides above an opening band;
/// the title keeps room for the floating controls; the footer pairs its line
/// with its buttons, and its edition with its colophon (it should become a
/// footer `:::grid`).
const CORE_EXCEPTIONS: &[&str] = &[
    "article.container > .moss-article-title:has(+ [data-width=\"screen\"][data-header=\"over\"])",
    "body:has(> .nav-icons) main > article:is(:has(> h1:not(.visually-hidden):first-child), :has(> :is(p, a):first-child + h1:not(.visually-hidden)))::before",
    "body[data-typesetting=\"vertical\"]:has(> .nav-icons) main > article:is(:has(> h1:not(.visually-hidden):first-child), :has(> :is(p, a):first-child + h1:not(.visually-hidden)))::before",
    "footer.container > .moss-edition + .moss-colophon",
    "footer.container > .moss-edition:has(+ .moss-colophon)",
    "footer.container > p:has(+ .moss-buttons)",
    "footer.container:has(> .moss-edition + .moss-colophon):not(:has(> section, > .footer-bottom, > .moss-subscribe))",
    "footer.container:has(> .moss-edition + .moss-colophon):not(:has(> section, > .footer-bottom, > .moss-subscribe)) > :not(.moss-edition, .moss-colophon)",
    "footer.container:has(> .moss-edition + .moss-colophon):not(:has(> section, > .footer-bottom, > .moss-subscribe))::before",
    "footer.container:has(> p + .moss-buttons)",
    "footer.container:has(> p + .moss-buttons) > :not(p:has(+ .moss-buttons), p + .moss-buttons, .moss-subscribe, :has(+ .moss-subscribe))",
    "footer.container:has(> p + .moss-buttons)::before",
];

#[test]
fn moss_s_own_sheets_read_a_body_block_s_position_only_in_the_named_exceptions() {
    let mut certain: Vec<String> = Vec::new();
    for (_, css) in crate::cli::describe::css_query::sheets() {
        let stripped = strip_comments(css);
        certain.extend(style_rules(&stripped).iter().flat_map(hits).filter(|h| h.certain).map(|h| h.selector));
    }
    certain.sort();
    certain.dedup();
    assert_eq!(certain, CORE_EXCEPTIONS, "a new rule in moss's sheets reads a body block's position");
}

#[test]
fn moss_s_own_seam_rules_pass() {
    let mut all: Vec<String> = Vec::new();
    for (_, css) in crate::cli::describe::css_query::sheets() {
        all.extend(style_rules(&strip_comments(css)).iter().flat_map(hits).map(|h| h.selector));
    }
    for seam in [
        "article p + p", "p + p", "footer.container > :first-child", "footer.container > p + .moss-buttons",
        "article.container > .moss-place-locator:has(+ blockquote)", "article .moss-image + .moss-image",
    ] {
        assert!(!all.iter().any(|s| s == seam), "{seam}");
    }
}
