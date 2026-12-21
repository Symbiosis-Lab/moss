//! A passthrough folder's pictures are published as they are, at any size.

use crate::site::Site;
use image::{ImageFormat, Rgb, RgbImage};
use std::fs;

fn photo(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        let noise = ((x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) & 0x0f) as u8;
        Rgb([(x * 240 / w) as u8 + noise, (y * 240 / h) as u8 + noise, ((x + y) * 240 / (w + h)) as u8 + noise])
    })
}

#[test]
fn a_passthrough_folders_pictures_are_published_byte_for_byte() {
    let site = Site::unbuilt("en", "\n[build]\npassthrough = [\"named\"]\n", &[
        ("index.md", "---\ntitle: Home\n---\n\nText.\n"),
        ("app/index.html", "<!doctype html><title>App</title><img src=\"pictures/wide.jpg\">"),
        ("named/app.js", "console.log(1)"),
        ("plain/First.md", "---\ntitle: First\n---\n\nText.\n"),
    ]);
    let folders = ["app/pictures", "named", "plain"];
    for folder in folders {
        fs::create_dir_all(site.root.join(folder)).unwrap();
        photo(1500, 1000).save_with_format(site.root.join(folder).join("wide.jpg"), ImageFormat::Jpeg).unwrap();
        photo(800, 600).save_with_format(site.root.join(folder).join("small.png"), ImageFormat::Png).unwrap();
    }
    site.rebuild();

    let unchanged = |folder: &str, name: &str| {
        let rel = format!("{folder}/{name}");
        fs::read(site.output(&rel)).unwrap() == fs::read(site.root.join(&rel)).unwrap()
    };
    let published: Vec<(&str, bool, bool)> =
        folders.iter().map(|f| (*f, unchanged(f, "wide.jpg"), unchanged(f, "small.png"))).collect();
    // The ordinary folder shows that both pictures are ones moss re-encodes.
    assert_eq!(published, [("app/pictures", true, true), ("named", true, true), ("plain", false, false)]);
}
