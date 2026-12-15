//! An area an author marks on a picture reaches the built page: the hero's picture
//! and a listing card's cover each carry the position written for their own frame.

use crate::site::{hero_of, Site};

fn picture(site: &Site, rel: &str) {
    let path = site.root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_fn(300, 100, |x, y| image::Rgb([(x % 200) as u8, (y % 200) as u8, 90])).save(path).unwrap();
}

#[test]
fn a_marked_area_is_written_for_the_hero_and_for_the_card_cover() {
    let site = Site::unbuilt(
        "en",
        "",
        &[
            ("index.md", "---\ntitle: Home\n---\n\n:::hero {image=\"pics/h.png|focus:10%,20%,30%,40%\"}\n:::\n"),
            ("notes/index.md", "---\ntitle: Notes\n---\n\nNotes.\n"),
            ("notes/a.md", "---\ntitle: A\ncover: pics/c.png|focus:10%,20%,30%,40%\n---\n\nText.\n"),
        ],
    );
    picture(&site, "pics/h.png");
    picture(&site, "notes/pics/c.png");
    site.rebuild();

    let hero = hero_of(&site.html("index.html"));
    assert!(hero.contains("--moss-at-hero:") && hero.contains("--moss-at-hero-phone:"), "{hero}");

    let listing = site.html("notes/index.html");
    let cover = &listing[listing.find("moss-card-cover").expect("a card cover")..];
    let cover = &cover[..cover.find("</a>").unwrap_or(cover.len())];
    assert!(cover.contains("--moss-at-card:"), "{cover}");
}

#[test]
fn a_closing_hero_is_framed_on_a_desktop_only_where_a_cap_crops_it() {
    let footer = |cap: &str| format!(":::hero {{image=\"pics/h.png|focus:10%,20%,30%,40%\" align=top{cap}}}\nWords.\n:::\n");
    let closing = |cap: &str| {
        let site = Site::unbuilt("en", "", &[("index.md", "---\ntitle: Home\n---\n\nText.\n"), ("footer.md", &footer(cap))]);
        picture(&site, "pics/h.png");
        site.rebuild();
        let html = site.html("index.html");
        html[html.find("moss-hero-closing").expect("a closing hero")..].to_string()
    };
    let (whole, capped) = (closing(""), closing(" max-height=18rem"));
    assert!(!whole.contains("--moss-at-hero:") && whole.contains("--moss-at-hero-phone:"), "{whole}");
    assert!(capped.contains("--moss-at-hero:") && capped.contains("--moss-at-hero-phone:"), "{capped}");
}

#[test]
fn a_grid_cell_is_framed_and_a_gallery_is_drawn_whole() {
    let area = "focus:10%,20%,30%,40%";
    let page = format!("---\ntitle: Home\n---\n\n:::gallery 2\n![[pics/g.png|{area}]]\n\n![[pics/a.png]]\n:::\n\n:::grid 2\n![[pics/c.png|{area}]]\n+++\n![Two|{area}](pics/d.png)\n:::\n");
    let site = Site::unbuilt("en", "", &[("index.md", &page)]);
    for name in ["g", "a", "c", "d"] {
        picture(&site, &format!("pics/{name}.png"));
    }
    site.rebuild();

    let html = site.html("index.html");
    let img = |name: &str| {
        let at = html.find(&format!("<img src=\"/pics/{name}.")).unwrap_or_else(|| panic!("{name} in {html}"));
        &html[at..at + html[at..].find("/>").unwrap()]
    };
    assert!(img("g").contains("--moss-at:") && !img("g").contains("--moss-at-"), "{}", img("g"));
    assert!(!img("a").contains("--moss-at"), "{}", img("a"));
    for name in ["c", "d"] {
        assert!(img(name).contains("--moss-at-cell:"), "{}", img(name));
    }
}

#[test]
fn every_slide_of_a_hero_is_framed_like_the_first() {
    let page = "---\ntitle: Home\n---\n\n:::hero\n![[pics/a.png|focus:10%,20%,30%,40%]]\n![[pics/b.png]]\n# Words\n:::\n";
    let site = Site::unbuilt("en", "", &[("index.md", page)]);
    picture(&site, "pics/a.png");
    picture(&site, "pics/b.png");
    site.rebuild();

    let hero = hero_of(&site.html("index.html"));
    let slides: Vec<&str> = hero.split("class=\"moss-hero-slide\"").skip(1).collect();
    assert_eq!(slides.len(), 2, "{hero}");
    for slide in slides {
        assert!(slide.contains("--moss-at-hero:") && slide.contains("--moss-at-hero-phone:"), "{slide}");
    }
}
