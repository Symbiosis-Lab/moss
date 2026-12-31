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
        ("article.container > ul:first-of-type { grid-column: 2; grid-row: 1 }", &[("article.container > ul:first-of-type", Itself, true)]),
        ("body[data-page] article.container > p:first-of-type { font-size: 2rem }", &[("body[data-page] article.container > p:first-of-type", Itself, true)]),
        ("footer.container > p + .moss-buttons { color: red }", &[("footer.container > p + .moss-buttons", Itself, true)]),
        ("footer.container:has(> p + .moss-buttons) { display: flex }", &[("footer.container:has(> p + .moss-buttons)", Children, true)]),
        ("main > article.container:is(:has(> h1:first-child), .x) { color: red }", &[("main > article.container:is(:has(> h1:first-child), .x)", Children, true)]),
        ("article.container > .moss-article-title:has(+ figure) { display: none }", &[("article.container > .moss-article-title:has(+ figure)", Itself, true)]),
        // A body inside a leading `:is()` or `:where()` is the body, whatever narrows it after the closing parenthesis.
        (":is(article.container, :where(article.container > section.moss-section)) > p:first-of-type { color: red }", &[(":is(article.container, :where(article.container > section.moss-section)) > p:first-of-type", Itself, true)]),
        (":is(article.container):not(.y) > p:first-of-type { color: red }", &[(":is(article.container):not(.y) > p:first-of-type", Itself, true)]),
        (":is(footer.container)[data-x] > p:first-of-type { color: red }", &[(":is(footer.container)[data-x] > p:first-of-type", Itself, true)]),
        // A list that names no body is not one, with or without a tail.
        (":is(x.container):not(.y) > p:first-of-type { color: red }", &[(":is(x.container):not(.y) > p:first-of-type", Itself, false)]),
        (":is(p, li) > p:first-of-type { color: red }", &[(":is(p, li) > p:first-of-type", Itself, false)]),
        (":is(.a, footer):not(.y) > p:first-of-type { color: red }", &[(":is(.a, footer):not(.y) > p:first-of-type", Itself, false)]),
        // moss also writes `<article>` for one item of a stream: not certain the page body.
        ("article > h3:first-child { color: red }", &[("article > h3:first-child", Itself, false)]),
        // A descendant combinator leaves the parent unknown: doctor decides on built pages.
        ("article :is(h2, p:first-of-type) + h2 { color: red }", &[("article :is(h2, p:first-of-type)", Itself, false)]),
        (".moss-article-title + p { font-size: 2rem }", &[(".moss-article-title + p", Itself, false)]),
        ("ul > li:last-child { color: red }", &[("ul > li:last-child", Itself, false)]),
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
fn placing_a_block_by_number_is_fine_when_the_selector_names_what_it_is() {
    for css in [
        "article:has(> .moss-facts) { & [data-term=\"stand\"] { order: 1 } & [data-field=\"date\"] { order: 2 } }",
        "article > figure { grid-column: 2; grid-row: 1 }",
        "article > .moss-grid-card { grid-area: 2 / 1 }",
    ] {
        assert!(found(css).is_empty(), "{css}");
    }
    assert_eq!(found("article > figure:first-of-type { grid-column: 2 }").len(), 1);
}

/// moss's own sheets read a body block's position only in these selectors,
/// each a deliberate exception, and the test fails both ways: a new hit and
/// an entry that no longer hits. The page title hides above an opening band; on
/// a page with margin notes a heading clears a right wrap picture before it,
/// which no selector on the heading alone can say; the footer pairs its line
/// with its buttons, and sets moss's mark on the line of words it closes on.
/// A centred sign-up asks whether the footer has one section: a count, which
/// reordering its blocks does not change.
const CORE_EXCEPTIONS: &[&str] = &[
    ":is(article.container, :where(article.container > section.moss-section)) > .moss-article-title:has(+ [data-width=\"screen\"][data-header=\"over\"])",
    ":is(article.container:has(.moss-sidenote), :where(article.container:has(.moss-sidenote) > section.moss-section)) > .moss-align-right ~ :is(h2, h3, hr)",
    "body[data-typesetting=\"vertical\"] footer.container:has(> p + .moss-colophon > a:first-child) > .moss-colophon a",
    "footer.container > p:has(+ .moss-buttons)",
    "footer.container > section:only-of-type:has(> [data-text-align=\"center\"] > .moss-subscribe)",
    "footer.container:has(> p + .moss-buttons)",
    "footer.container:has(> p + .moss-buttons) > :not(p:has(+ .moss-buttons), p + .moss-buttons, .moss-subscribe, :has(+ .moss-subscribe))",
    "footer.container:has(> p + .moss-buttons)::before",
    "footer.container:has(> p + .moss-colophon > a:first-child)",
    "footer.container:has(> p + .moss-colophon > a:first-child) > *",
    "footer.container:has(> p + .moss-colophon > a:first-child) > .moss-colophon",
    "footer.container:has(> p + .moss-colophon > a:first-child) > .moss-colophon .moss-colophon-label",
    "footer.container:has(> p + .moss-colophon > a:first-child) > .moss-colophon a",
    "footer.container:has(> p + .moss-colophon > a:first-child) > p:has(+ .moss-colophon)",
    "footer.container:has(> p + .moss-colophon > a:first-child)::before",
    "footer.container:has(> section:only-of-type > [data-text-align=\"center\"] > .moss-subscribe) > .footer-bottom",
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
