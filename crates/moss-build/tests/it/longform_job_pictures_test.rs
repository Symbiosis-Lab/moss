//! A long-form copy of a page written the way an Obsidian vault writes it: the
//! cover a wikilink from two folders down, each picture an embed with its alt
//! and an empty last field. Every one must reach the job at an address the
//! site serves, or the editor it goes to gets none.

use crate::site::Site;

use moss_build::build::scan::article_map::ArticleMap;
use moss_build::syndication::channel::{ChannelSpec, Form};
use moss_build::syndication::pictures::Block;
use moss_build::syndication::shape::{shape_with, ShapeOptions};

const SITE: &str = "https://example.org";

#[test]
fn a_vault_article_brings_its_wikilink_cover_and_every_embedded_picture() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n"),
        (
            "en/writing/The strange case.md",
            "---\ntitle: The strange case\ndate: 2026-11-13\ncover: \"[[../../assets/timeline.jpg]]\"\n---\nFirst words.\n\n![[timeline.jpg|Timeline of publishing|]]\n\nBetween.\n\n![[slide-06.jpg|Every way to your own site|]]\n\nLast words.\n",
        ),
        ("assets/timeline.jpg", "not decoded"),
        ("assets/slide-06.jpg", "not decoded"),
    ]);
    let map = ArticleMap::load(&site.root.join(".moss")).unwrap();
    let post = map.articles.values().find(|a| a.source_path.ends_with("The strange case.md")).expect("the article is in the map");
    let channel = ChannelSpec { forms: vec![Form::Long], ..Default::default() };
    let article = shape_with(&map.body_of(post).unwrap().of(post), &channel, SITE, &ShapeOptions::default()).unwrap().article.expect("a long-form copy");

    assert_eq!(article.cover.as_deref(), Some("https://example.org/assets/timeline.jpg"));
    let pictures: Vec<_> = article.blocks.iter().filter_map(|b| match b { Block::Picture { picture } => Some(picture), _ => None }).collect();
    let urls: Vec<&str> = pictures.iter().map(|p| p.url.as_str()).collect();
    assert_eq!(urls, ["https://example.org/assets/timeline.jpg", "https://example.org/assets/slide-06.jpg"]);
    assert_eq!(pictures[0].alt, "Timeline of publishing");
    for url in urls {
        let served = url.trim_start_matches(SITE).trim_start_matches('/');
        assert!(site.output(served).is_file(), "{served} is not in the built site");
    }
}
