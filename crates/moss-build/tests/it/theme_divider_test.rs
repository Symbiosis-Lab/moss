//! A `---` is drawn as moss's three dots until the theme styles `hr`; then the
//! theme draws its own divider and the dots are not shipped at all.

use crate::site::Site;

const PAGE: &str = "---\ntitle: Notes\n---\n\nOne.\n\n---\n\nTwo.\n";

fn ships_the_dots(site: &Site) -> bool {
    let css = std::fs::read_dir(site.output("_moss"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("style."))
        .unwrap();
    std::fs::read_to_string(css).unwrap().contains("background-repeat-x")
}

/// A theme rule that only spaces the divider still takes it over, and an edit
/// to the theme turns the dots off and on again on the next build.
#[test]
fn a_theme_that_styles_hr_draws_its_own_divider() {
    let site = Site::new(&[("index.md", PAGE), (".moss/theme/style.css", "body { color: #222; }\n")]);
    assert!(ships_the_dots(&site), "a theme with no hr rule keeps moss's divider");

    site.write(".moss/theme/style.css", "body { color: #222; }\n/* hr { color: red } */\narticle > hr { margin-block: 3rem; }\n");
    site.rebuild();
    assert!(!ships_the_dots(&site), "an hr rule, even margin alone, makes the divider the theme's");

    site.write(".moss/theme/style.css", "body { color: #222; }\n.hr { margin-block: 3rem; }\n");
    site.rebuild();
    assert!(ships_the_dots(&site), "a class named hr is not the element");
}
