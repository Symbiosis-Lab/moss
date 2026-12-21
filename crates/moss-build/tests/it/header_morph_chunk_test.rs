//! The row's turn back into the header ships as its own chunk, only on a site
//! that can show the row: the site's row, or a page with `contents: pictures`.

use crate::site;

use site::Site;

const PAGES: &[(&str, &str)] = &[
    ("index.md", "---\ntitle: River Notes\n---\n\nThe water came up past the second step.\n"),
    ("about.md", "---\ntitle: About\n---\n\nA small site about the river.\n"),
];

fn morph_chunks(site: &Site) -> usize {
    std::fs::read_dir(site.output("_moss/js"))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("header-morph."))
        .count()
}

#[test]
fn a_site_without_the_row_ships_no_morph() {
    let site = Site::with_config("domain = \"example.com\"\n", PAGES);
    let about = site.html("about/index.html");
    assert!(!about.contains("data-header-morph"), "{about}");
    assert_eq!(morph_chunks(&site), 0);
}

#[test]
fn a_site_with_the_row_points_every_page_at_the_morph() {
    let site = Site::with_config("domain = \"example.com\"\nfloating_nav = true\n", PAGES);
    for page in ["index.html", "about/index.html"] {
        let html = site.html(page);
        assert!(html.contains(r#"data-header-morph="/_moss/js/header-morph."#), "{page}:\n{html}");
    }
    assert_eq!(morph_chunks(&site), 1);
}

#[test]
fn a_page_asking_for_contents_pictures_brings_the_morph() {
    let pages = [PAGES[0], ("plates.md", "---\ntitle: Plates\ncontents: pictures\n---\n\n## One\n\nText.\n")];
    let site = Site::with_config("domain = \"example.com\"\n", &pages);
    assert!(site.html("plates/index.html").contains("data-header-morph="));
    assert_eq!(morph_chunks(&site), 1);
}
