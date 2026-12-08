//! The design-system page is the reference render for every component moss
//! styles, so it has to link every CSS partial — a real build ships them
//! conditionally, this page unconditionally.
//!
//! Its own HTML comment already said so, and `search.css` was missing
//! anyway. That is what a comment gets you: the next partial would have been
//! missing too, and the symptom is a card that renders unstyled on the one
//! page whose job is to show what styled looks like.
//!
//! It is an app test because the page belongs to the app.

use moss_build::build::emit::stylesheet::CSS_PARTIALS;

#[test]
fn the_design_system_page_links_every_partial() {
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/design-system/index.html");
    let html = std::fs::read_to_string(&page).expect("design-system page must exist");
    let missing: Vec<&str> = CSS_PARTIALS
        .iter()
        .map(|p| p.name)
        .filter(|name| !html.contains(&format!("/{name}.css\"")))
        .collect();
    assert!(
        missing.is_empty(),
        "apps/desktop/design-system/index.html does not link {missing:?}; \
         their components render unstyled on the reference page"
    );
    let dir = page.parent().unwrap();
    let broken: Vec<&str> = html
        .split("href=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|href| href.ends_with(".css") && !dir.join(href).exists())
        .collect();
    assert!(broken.is_empty(), "apps/desktop/design-system/index.html links missing stylesheets {broken:?}");
}
