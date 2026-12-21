//! A hero's picture is written three ways, `image=` on the fence, a wiki embed
//! or a standard embed first in the body, and the page is the same HTML.

use crate::ffmpeg_source::{ffmpeg_or_skip, make_source};
use crate::site::Site;

fn picture(site: &Site, rel: &str) {
    let path = site.root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_fn(300, 100, |x, y| image::Rgb([(x % 200) as u8, (y % 200) as u8, 90])).save(path).unwrap();
}

/// The built home page with the editor's source-position attributes removed.
fn built(page: &str, files: &[&str], video: Option<&str>) -> String {
    let site = Site::unbuilt("en", "", &[("index.md", &format!("---\ntitle: Home\n---\n\n{page}\n"))]);
    for f in files {
        picture(&site, f);
    }
    if let Some(v) = video {
        make_source(std::process::Command::new("ffmpeg").args([
            "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=320x180:r=15:d=1",
            "-c:v", "libx264", "-pix_fmt", "yuv420p",
        ]).arg(site.root.join(v)));
    }
    site.rebuild();
    let html = site.html("index.html");
    regex::Regex::new(r#" data-source-[a-z-]+="[^"]*""#).unwrap().replace_all(&html, "").into_owned()
}

#[test]
fn the_three_spellings_of_a_hero_picture_build_the_same_page() {
    // (fence settings, words) around the picture, then each spelling of the picture.
    let cases: [(&str, &str, [&str; 3]); 5] = [
        ("", "# Title\nSubtitle", ["image=p.png", "![[p.png]]", "![](p.png)"]),
        ("mobile=overlay header=over", "# Title", ["image=p.png", "![[p.png]]", "![](p.png)"]),
        ("", "# Title", ["image=\"p.png|focus:50%,72%\"", "![[p.png|focus:50%,72%]]", "![](p.png|focus:50%,72%)"]),
        ("alt=\"Two herons\"", "# Title", ["image=p.png", "![[p.png]]", "![](p.png)"]),
        ("dark=q.png caption=\"A credit.\"", "# Title", ["image=p.png", "![[p.png]]", "![](p.png)"]),
    ];
    for (fence, words, spellings) in cases {
        let pages: Vec<String> = spellings
            .iter()
            .map(|sp| match sp.strip_prefix("image=") {
                Some(_) => built(&format!(":::hero {{{sp} {fence}}}\n{words}\n:::"), &["p.png", "q.png"], None),
                None => {
                    let fence = if fence.is_empty() { String::new() } else { format!(" {{{fence}}}") };
                    built(&format!(":::hero{fence}\n{sp}\n{words}\n:::"), &["p.png", "q.png"], None)
                }
            })
            .collect();
        assert!(pages[0].contains("moss-hero"), "{}", pages[0]);
        assert_eq!(pages[0], pages[1], "image= and the wiki embed differ for {fence:?} {spellings:?}");
        assert_eq!(pages[0], pages[2], "image= and the standard embed differ for {fence:?} {spellings:?}");
    }
}

#[test]
fn the_spellings_agree_for_a_video() {
    if ffmpeg_or_skip().is_none() {
        return;
    }
    let pages = [
        built(":::hero {image=clip.mp4}\n# Title\n:::", &[], Some("clip.mp4")),
        built(":::hero\n![[clip.mp4]]\n# Title\n:::", &[], Some("clip.mp4")),
        built(":::hero\n![](clip.mp4)\n# Title\n:::", &[], Some("clip.mp4")),
    ];
    assert!(pages[0].contains("<video"), "{}", pages[0]);
    assert_eq!(pages[0], pages[1]);
    assert_eq!(pages[0], pages[2]);
}

#[test]
fn a_hero_drawn_from_a_listing_keeps_its_fallback_picture_in_either_spelling() {
    let page = |hero: &str| {
        let site = Site::unbuilt(
            "en",
            "",
            &[
                ("index.md", &format!("---\ntitle: Home\n---\n\n{hero}\n")),
                ("work/index.md", "---\ntitle: Work\n---\n\nWork.\n"),
            ],
        );
        picture(&site, "p.png");
        site.rebuild();
        let html = site.html("index.html");
        regex::Regex::new(r#" data-source-[a-z-]+="[^"]*""#).unwrap().replace_all(&html, "").into_owned()
    };
    let attr = page(":::hero {from=\"work/|when:upcoming\" image=p.png mobile=overlay}\n# Between seasons\n:::");
    let embed = page(":::hero {from=\"work/|when:upcoming\" mobile=overlay}\n![](p.png)\n# Between seasons\n:::");
    assert!(attr.contains("moss-hero"), "{attr}");
    assert_eq!(attr, embed);
}

#[test]
fn settings_in_the_brackets_build_the_page_the_settings_after_the_path_build() {
    // The first line is what the editor writes when a focus point is set on a hero's picture.
    let hero = |line: &str| built(&format!(":::hero\n{line}\n# Title\n:::"), &["p.png"], None);
    let inside = hero("![Two herons|focus:20%,62%](p.png)");
    assert!(inside.contains("moss-hero"), "{inside}");
    assert!(inside.contains("Two herons"), "{inside}");
    assert!(inside.contains("20% 62%"), "the focus point is lost: {inside}");
    assert_eq!(inside, hero("![Two herons](p.png|focus:20%,62%)"));
    assert_eq!(hero("![|cover top](p.png)"), hero("![](p.png|cover top)"));
    // Both at once: the settings after the path win and the brackets are the alt text alone.
    assert_eq!(hero("![A|contain](p.png|cover top)"), hero("![A](p.png|cover top)"));
}

#[test]
fn a_word_the_brackets_do_not_know_stays_in_the_alt_text() {
    let hero = |line: &str| built(&format!(":::hero\n{line}\n# Title\n:::"), &["p.png"], None);
    let typo = hero("![a|cover tpo](p.png)");
    assert!(typo.contains("a|cover tpo"), "{typo}");
    assert!(!typo.contains("<figcaption"), "{typo}");
}

#[test]
fn a_body_that_starts_with_words_keeps_its_picture_in_the_words() {
    // Only the leading media lines are the hero's picture: after a heading or text, an embed is part of the words.
    let files = ["p.png"];
    let heading_first = built(":::hero\n# Title\n![](p.png)\n:::", &files, None);
    let text_first = built(":::hero\nWords first.\n![[p.png]]\n:::", &files, None);
    let words = r#"<section class="moss-hero" data-overlay><div class="moss-hero-content">"#;
    assert!(heading_first.contains(&format!("{words}<h1 id=\"title\">Title</h1><p><picture>")), "{heading_first}");
    assert!(text_first.contains(&format!("{words}<p>Words first.<br />")), "{text_first}");
    assert!(text_first.contains("<picture>"), "{text_first}");
}
