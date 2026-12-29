use super::super::{audit, render_text, to_json};
use super::*;

/// A built page: a title, a line, a section and a list in the article, and
/// a line with its buttons in the footer.
const PAGE: &str = "<html><body><main><article class=\"container\"><h1 class=\"moss-article-title\">T</h1><p>Lead</p><h2>A</h2><ul><li>a</li><li>b</li></ul></article></main><footer class=\"container\"><p>Line</p><div class=\"moss-buttons\"></div></footer></body></html>";

/// A page with a title above an opening band, a margin note and a right wrap
/// picture before a heading, a stream of two items (each an
/// `<article>` that is not the page body), and three footers with the shapes
/// moss's own sheets pair. Vertical, since one of those rules is.
const STREAM_PAGE: &str = "<html><body data-typesetting=\"vertical\"><main><article class=\"container\"><h1 class=\"moss-article-title\">T</h1><div data-width=\"screen\" data-header=\"over\"></div><p>Lead<span class=\"moss-sidenote\">n</span></p><p class=\"moss-align-right\"></p><h2>B</h2><ul><li>a</li></ul><div class=\"moss-stream\"><article class=\"moss-stream-item h-entry\"><h3>One</h3><p>a</p></article><article class=\"moss-stream-item h-entry\"><h3>Two</h3><p>b</p></article></div></article></main><footer class=\"container\"><p>Line</p><div class=\"moss-buttons\"></div><div class=\"moss-colophon\"></div></footer><footer class=\"container\"><p>Line</p><div class=\"moss-colophon\"><a></a></div></footer><footer class=\"container\"><section><div data-text-align=\"center\"><div class=\"moss-subscribe\"></div></div></section><div class=\"footer-bottom\"></div></footer></body></html>";

fn built(dir: &Path, html: &str) {
    let page = crate::moss_paths::MossPaths::new(dir).staging_dir().join("index.html");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(page, html).unwrap();
}

fn rules(css: &str) -> Vec<(String, Option<usize>, bool)> {
    rules_on(PAGE, css)
}

fn rules_on(html: &str, css: &str) -> Vec<(String, Option<usize>, bool)> {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path(), html);
    let site = crate::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
    let found = check(&[("style.css".to_string(), css.to_string())], &site);
    assert_eq!(found.pages, 1);
    found.rules.into_iter().map(|r| (r.selector, r.pages, r.certain)).collect()
}

#[test]
fn a_rule_is_a_finding_where_the_position_it_reads_is_a_body_block_s() {
    let css = "article :is(h2, p:first-of-type) + h2 { color: red }\n\
               ul > li:last-child { color: red }\n\
               .moss-article-title + p { font-size: 2rem }\n\
               article.container > .missing:first-child { color: red }\n\
               article p:has(> b:last-of-type) { color: red }\n\
               footer.container > p:has(+ .moss-buttons) { flex: 1 }\n\
               div :not(:hover) + p { color: red }\n";
    assert_eq!(rules(css), vec![
        ("article :is(h2, p:first-of-type) + h2".to_string(), Some(1), false),
        (".moss-article-title + p".to_string(), Some(1), false),
        ("footer.container > p:has(+ .moss-buttons)".to_string(), Some(1), false),
        ("div :not(:hover) + p".to_string(), None, false),
    ]);
}

/// The build warns on a strict subset of what this reports: each rule the
/// selector alone settles, in moss's own sheets and in a theme of the shapes
/// that break when content moves.
#[test]
fn every_rule_the_build_warns_on_is_a_finding() {
    let theme = "article.container > p:nth-of-type(-n+5) { grid-column: 1 }\narticle.container > ul:first-of-type { grid-row: 1 }\narticle > h3:first-child { color: red }\n";
    let core = crate::cli::describe::css_query::sheets().into_iter().map(|(_, css)| css.to_string());
    for css in core.chain([theme.to_string()]) {
        let warned: Vec<String> = style_rules(&css).iter().flat_map(hits).filter(|h| h.certain).map(|h| h.selector).collect();
        let found = rules_on(STREAM_PAGE, &css);
        for selector in warned {
            assert!(found.iter().any(|(s, _, _)| *s == selector), "{selector} is warned on but not reported");
        }
    }
}

/// Order inside one stream item moves with the item: neither the build nor
/// the report flags it, though moss writes each item as an `<article>`.
#[test]
fn a_stream_item_is_not_the_page_body() {
    let css = "article > h3:first-child { color: red }\n";
    let mut warnings = Vec::new();
    crate::build::theme_lint::order::lint(css, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(rules_on(STREAM_PAGE, css).is_empty());
}

#[test]
fn the_report_lists_each_finding_and_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss/theme")).unwrap();
    std::fs::write(dir.path().join(".moss/theme/style.css"), "/* lead */\narticle > p:first-of-type { font-size: 2rem }\nul > li:last-child { color: red }\n").unwrap();
    built(dir.path(), PAGE);
    let report = audit(dir.path());
    let text = render_text(&report);
    assert!(text.contains("Theme rules that style a block by its place among the page's blocks"), "{text}");
    assert!(text.contains(".moss/theme/style.css:2  article > p:first-of-type  (1 page)"), "{text}");
    assert!(!text.contains("li:last-child"), "{text}");
    assert_eq!(to_json(&report)["order_rules"]["rules"][0]["line"], 2);
    assert!(report.finding_kinds() > 0);
}
