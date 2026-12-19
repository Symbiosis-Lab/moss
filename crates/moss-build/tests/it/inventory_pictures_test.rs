//! The inventory names each picture a page places in a frame, with the frame's
//! shape and the picture's own, so an editor can show an area as every frame would.

use crate::site::Site;
use moss_build::build::emit::inventory::{page_facts_for_source, read_rows};
use moss_core::media::FrameKind;
use moss_core::page::card_pictures::PagePicture;

fn picture(site: &Site, rel: &str) {
    let path = site.root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_fn(300, 100, |x, y| image::Rgb([(x % 200) as u8, (y % 200) as u8, 90])).save(path).unwrap();
}

fn pictures(site: &Site, source: &str) -> Vec<PagePicture> {
    let rows = read_rows(&site.root.join(".moss")).expect("the build wrote an inventory");
    rows.into_iter().find(|r| r.source_path.as_deref() == Some(source)).unwrap_or_else(|| panic!("no row for {source}")).pictures
}

fn frames_of(all: &[PagePicture], src: &str) -> Vec<(FrameKind, f64)> {
    let p = all.iter().find(|p| p.src == src).unwrap_or_else(|| panic!("{src} in {all:?}"));
    p.frames.iter().map(|f| (f.label, (f.ratio * 1000.0).round() / 1000.0)).collect()
}

#[test]
fn a_hero_a_grid_cell_and_a_lead_cover_are_listed_with_their_frames() {
    let site = Site::unbuilt(
        "en",
        "",
        &[
            ("index.md", "---\ntitle: Home\n---\n\n:::hero {image=\"pics/h.png\"}\n:::\n\n:::grid 2\n![[pics/c.png]]\n+++\nText.\n:::\n"),
            ("notes/index.md", "---\ntitle: Notes\n---\n\nNotes.\n"),
            ("notes/a.md", "---\ntitle: A\ncover: pics/l.png\n---\n\nText.\n"),
            ("notes/b.md", "---\ntitle: B\ncover: false\n---\n\n![x](pics/l.png)\n"),
        ],
    );
    for rel in ["pics/h.png", "pics/c.png", "notes/pics/l.png"] {
        picture(&site, rel);
    }
    site.rebuild();

    let home = pictures(&site, "index.md");
    let hero_ratio: f64 = 1.0 / 0.42;
    assert_eq!(
        frames_of(&home, "pics/h.png"),
        [
            (FrameKind::HeroDesktop, (hero_ratio * 1000.0).round() / 1000.0),
            (FrameKind::HeroPhone, 1.354),
            // The page has no `cover:`, so its hero is the picture its card shows.
            (FrameKind::ListingCard, 1.333),
            (FrameKind::ListingCardNarrow, 0.75),
            (FrameKind::ListingCardLead, 1.5),
        ],
        "a phone's hero is the picture's own shape down to the floor's"
    );
    assert_eq!(frames_of(&home, "pics/c.png"), [(FrameKind::GridCell, 1.0)]);
    assert!((home[0].image_ratio - 3.0).abs() < 0.01, "{home:?}");

    let lead = pictures(&site, "notes/a.md");
    assert_eq!(frames_of(&lead, "notes/pics/l.png"), [(FrameKind::ListingCard, 1.333), (FrameKind::ListingCardNarrow, 0.75), (FrameKind::ListingCardLead, 1.5)]);
    assert!(pictures(&site, "notes/b.md").is_empty(), "a page with no card cover leads with nothing");

    site.rebuild();
    assert_eq!(pictures(&site, "index.md"), home, "a page read from the parse cache lists the same pictures");
    assert_eq!(page_facts_for_source(&site.root, "notes/a.md").pictures, lead, "the editor's page facts carry them");
}

#[test]
fn a_picture_whose_name_holds_a_percent_is_listed_under_that_name() {
    let site = Site::unbuilt("en", "", &[("index.md", "---\ntitle: Home\n---\n\n:::hero {image=\"pics/a%2520b.png\"}\n:::\n")]);
    picture(&site, "pics/a%20b.png");
    site.rebuild();

    let home = pictures(&site, "index.md");
    assert_eq!(home.iter().map(|p| p.src.as_str()).collect::<Vec<_>>(), ["pics/a%20b.png"], "the path is decoded once, as the file is named");
}

#[test]
fn a_hero_names_its_picture_in_its_body_as_it_does_in_its_attribute() {
    let site = Site::unbuilt(
        "en",
        "",
        &[
            ("index.md", "---\ntitle: Home\n---\n\n:::hero\n![[images/dusk.png]]\n# Title\n:::\n\n:::gallery\n![[images/dusk.png]]\n![[images/dawn.png]]\n:::\n"),
            ("b.md", "---\ntitle: B\n---\n\n:::hero\n![alt](images/dusk.png)\n# Title\n:::\n\n:::gallery\n![[images/dusk.png]]\n:::\n"),
            ("c.md", "---\ntitle: C\n---\n\n:::hero {image=\"images/dusk.png\"}\n# Title\n:::\n\n:::gallery\n![[images/dusk.png]]\n:::\n"),
            ("d.md", "---\ntitle: D\n---\n\n:::hero\n![[images/dawn.png]]\n# Title\n:::\n"),
        ],
    );
    for rel in ["images/dusk.png", "images/dawn.png"] {
        picture(&site, rel);
    }
    site.rebuild();
    // Every spelling gives the hero the picture, and a picture the page also shows in a gallery is no less cut by the hero.
    for (source, src) in [("index.md", "images/dusk.png"), ("b.md", "images/dusk.png"), ("c.md", "images/dusk.png"), ("d.md", "images/dawn.png")] {
        let frames = frames_of(&pictures(&site, source), src);
        assert!(frames.iter().any(|f| f.0 == FrameKind::HeroDesktop), "{source}: {frames:?}");
        assert!(frames.iter().any(|f| f.0 == FrameKind::HeroPhone), "{source}: {frames:?}");
    }
}
