//! The render gate's harness (`playwright/fixtures/nav-island/live-css.html`)
//! holds a copy of the nav-island markup, because a static page cannot ask
//! Rust to render one. A copy maintained by eye rots, so this test re-runs
//! the emitter over the harness's own trail and requires the result to
//! appear in the file verbatim. Change the emitter and this is what tells
//! you the gate is now testing markup moss no longer produces.

use moss_build::build::components::nav::NavigationBuilder;
use moss_build::build::types::ParsedDocument;
use moss_build::i18n::Language;
use moss_core::page::nav::BreadcrumbSegment;

#[test]
fn nav_island_harness_matches_the_emitter() {
    let documents: Vec<ParsedDocument> = vec![];
    let segments = vec![
        BreadcrumbSegment { title: "示例 · 報導站".into(), url: "/".into(), is_current: false },
        BreadcrumbSegment { title: "分類".into(), url: "/annals/".into(), is_current: false },
        BreadcrumbSegment { title: "子分類".into(), url: "/annals/walking/".into(), is_current: false },
        BreadcrumbSegment { title: "示例組".into(), url: "/annals/walking/s1/".into(), is_current: false },
        BreadcrumbSegment {
            title: "地方誌調查報導範例標題".into(),
            url: String::new(),
            is_current: true,
        },
    ];
    let builder = NavigationBuilder::new(
        &documents,
        "示例 · 報導站",
        Some("annals/walking/s1/story/index.html"),
        Language::En,
        true,
    )
    .with_breadcrumb(segments, false);
    let island = builder.generate_nav_island();

    // The harness also carries the MASTHEAD trail, and it is load-bearing in
    // its own right: both bars fold through one module, the panel is placed
    // off `.nav-left`, and `masthead-fold.ts` refuses to run unless the fold
    // controls and `data-trail-crumb` are present. Without them the gate would
    // assert the JS-off fallback, so it is pinned to the emitter too.
    let nav = builder.generate_navigation();
    let start = nav.find(r#"<div class="nav-left">"#).expect("nav-left in generated nav");
    let end = start + nav[start..].find("</div>").expect("nav-left closes") + "</div>".len();
    let masthead = &nav[start..end];

    let harness = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../playwright/fixtures/nav-island/live-css.html");
    let html = std::fs::read_to_string(&harness)
        .unwrap_or_else(|e| panic!("read {}: {e}", harness.display()));

    assert!(
        html.contains(&island),
        "the nav-island render-gate harness is out of date. Replace its island \
         markup with:\n\n{island}\n\n(in {})",
        harness.display()
    );
    assert!(
        html.contains(masthead),
        "the render-gate harness's MASTHEAD trail is out of date. Replace it \
         with:\n\n{masthead}\n\n(in {})",
        harness.display()
    );
}
