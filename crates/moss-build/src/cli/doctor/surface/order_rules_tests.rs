use super::super::{audit, render_text, to_json};
use super::*;

/// A built page: a title, a line, a section and a list in the article, and
/// a line with its buttons in the footer.
const PAGE: &str = "<html><body><main><article class=\"container\"><h1 class=\"moss-article-title\">T</h1><p>Lead</p><h2>A</h2><ul><li>a</li><li>b</li></ul></article></main><footer class=\"container\"><p>Line</p><div class=\"moss-buttons\"></div></footer></body></html>";

fn built(dir: &Path) {
    let page = crate::moss_paths::MossPaths::new(dir).staging_dir().join("index.html");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(page, PAGE).unwrap();
}

fn rules(css: &str) -> Vec<(String, Option<usize>, bool)> {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path());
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
               article > .missing:first-child { color: red }\n\
               article p:has(> b:last-of-type) { color: red }\n\
               footer.container > p:has(+ .moss-buttons) { flex: 1 }\n\
               div :not(:hover) + p { color: red }\n";
    assert_eq!(rules(css), vec![
        ("article :is(h2, p:first-of-type) + h2".to_string(), Some(1), false),
        (".moss-article-title + p".to_string(), Some(1), false),
        ("article > .missing:first-child".to_string(), Some(0), true),
        ("footer.container > p:has(+ .moss-buttons)".to_string(), Some(1), true),
        ("div :not(:hover) + p".to_string(), None, false),
    ]);
}

/// The build warns on a strict subset of what this reports: each rule the
/// selector alone settles, in moss's own sheets and in a theme of the shapes
/// that break when content moves.
#[test]
fn every_rule_the_build_warns_on_is_a_finding() {
    let theme = "article.container > p:nth-of-type(-n+5) { grid-column: 1 }\narticle > ul:first-of-type { grid-row: 1 }\narticle > p:first-of-type { font-size: 2rem }\n";
    let core = crate::cli::describe::css_query::sheets().into_iter().map(|(_, css)| css.to_string());
    for css in core.chain([theme.to_string()]) {
        let warned: Vec<String> = style_rules(&css).iter().flat_map(hits).filter(|h| h.certain).map(|h| h.selector).collect();
        let found = rules(&css);
        for selector in warned {
            assert!(found.iter().any(|(s, _, _)| *s == selector), "{selector} is warned on but not reported");
        }
    }
}

#[test]
fn the_report_lists_each_finding_and_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss/theme")).unwrap();
    std::fs::write(dir.path().join(".moss/theme/style.css"), "/* lead */\narticle > p:first-of-type { font-size: 2rem }\nul > li:last-child { color: red }\n").unwrap();
    built(dir.path());
    let report = audit(dir.path());
    let text = render_text(&report);
    assert!(text.contains("Theme rules that style a block by its place among the page's blocks"), "{text}");
    assert!(text.contains(".moss/theme/style.css:2  article > p:first-of-type  (1 page)"), "{text}");
    assert!(!text.contains("li:last-child"), "{text}");
    assert_eq!(to_json(&report)["order_rules"]["rules"][0]["line"], 2);
    assert!(report.finding_kinds() > 0);
}
