//! A page with no `description:` or `byline:` shows its opening on every card:
//! a hand-picked `[[page]]` grid cell and a folder listing alike.

use crate::site::Site;

const OPENING: &str = "An interactive map of summer heat.";

fn site() -> Site {
    Site::new(&[
        ("index.md", "---\ntitle: Example Lab\n---\n\n:::grid 2\n[[Heat Map]]\n+++\n[[Air Data]]\n:::\n"),
        ("tools/index.md", "---\ntitle: Tools\nchildren_style: grid\n---\n"),
        ("tools/Heat Map.md", &format!("---\ntitle: Heat Map\n---\n\n{OPENING}\n\nA second paragraph no card shows.\n")),
        ("tools/Air Data.md", "---\ntitle: Air Data\ndescription: Hourly readings.\n---\n\nThe body opens here.\n"),
    ])
}

#[test]
fn a_hand_picked_card_and_a_grid_listing_show_the_pages_opening() {
    let site = site();
    for page in ["index.html", "tools/index.html"] {
        let html = site.html(page);
        assert!(html.contains(OPENING), "{page} has no opening on its card: {html}");
        assert!(!html.contains("A second paragraph"), "{page} shows more than the opening");
        assert!(html.contains("Hourly readings.") && !html.contains("The body opens here."), "{page}: a description wins over the opening");
    }
}
