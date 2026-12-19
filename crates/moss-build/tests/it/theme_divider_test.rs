//! A moss decoration ships until the theme styles its element: a `---` is
//! drawn as three dots until the theme styles `hr`, and a cover tile has its
//! tinted band, the fill under it and the hover lift until the theme styles
//! `.moss-card`.

use crate::site::Site;

const PAGE: &str = "---\ntitle: Notes\n---\n\nOne.\n\n---\n\nTwo.\n";

fn stylesheet(site: &Site) -> String {
    let css = std::fs::read_dir(site.output("_moss"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("style."))
        .unwrap();
    std::fs::read_to_string(css).unwrap()
}

fn ships_the_dots(site: &Site) -> bool {
    stylesheet(site).contains("background-repeat-x")
}

fn ships_the_band(site: &Site) -> bool {
    let css = stylesheet(site);
    let band = css.contains("background:var(--moss-cover-color,var(--item-cover-color))");
    assert_eq!(band, css.contains("translateY(-2px)"), "the band and the lift ship together");
    assert_eq!(band, ships_the_tile_fill(&css), "the band and the fill under it ship together");
    band
}

/// The tile's plain fill, which the band paints over; left alone it shows
/// through wherever a theme turned the band off.
fn ships_the_tile_fill(css: &str) -> bool {
    css.split('}').filter_map(|rule| rule.rsplit_once('{')).any(|(head, body)| {
        let selector = head.rsplit_once('{').map_or(head, |(_, s)| s);
        selector.ends_with(":where(.moss-card[data-shape=\"grid\"]) .moss-card-body") && body.contains("background:var(--moss-color-surface)")
    })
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

/// A theme rule on the card, whatever container it is scoped by, takes the
/// band and the lift with it; a rule on one of the card's parts does not.
#[test]
fn a_theme_that_styles_the_card_draws_its_own_card() {
    let site = Site::new(&[("index.md", PAGE), (".moss/theme/style.css", ".moss-card-title { font-weight: 600; }\n")]);
    assert!(ships_the_band(&site), "a rule on the title leaves the card to moss");

    site.write(".moss/theme/style.css", ".moss-cards[data-layout=\"grid\"] .moss-card:hover { outline: 1px solid; }\n");
    site.rebuild();
    assert!(!ships_the_band(&site), "a rule on the card makes it the theme's");
}
