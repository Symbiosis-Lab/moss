use std::collections::HashMap;

use super::super::facts::{Facts, Icon, IconKind, NavEntry};
use super::super::{HomePage, HomeSheets};
use super::*;
use crate::infra::atomic_write::create_complete;
use crate::vault::import::scrape::fetch::{private_pair, Client};

const BASE: &str = "https://studio.example/";

fn note(title: &str) -> String {
    format!("---\ntitle: \"{title}\"\norigin: \"{BASE}\"\n---\n\nBody\n")
}

fn put(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

fn entry(label: &str, path: &str) -> NavEntry {
    NavEntry { label: label.to_string(), url: format!("{BASE}{path}") }
}

/// A folder holding the home note, `about`, `work` and a leaf `news`, as a
/// crawl would have left it, and the map the crawl hands the chrome pass.
fn folder() -> (tempfile::TempDir, HashMap<String, String>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut written = HashMap::new();
    for (path, rel, title) in [
        ("", "index.md", "Furniture"),
        ("about", "about.md", "About"),
        ("work", "work.md", "Work"),
        ("news", "news.md", "News"),
    ] {
        put(tmp.path(), rel, &note(title));
        written.insert(norm_url(&format!("{BASE}{path}")).unwrap(), rel.to_string());
    }
    (tmp, written)
}

async fn run(root: &Path, written: &HashMap<String, String>, facts: &Facts) -> ChromeSummary {
    run_as(root, written, facts, &Client::no_own_site()).await
}

async fn run_as(root: &Path, written: &HashMap<String, String>, facts: &Facts, client: &Client) -> ChromeSummary {
    let home = HomePage { url: BASE.to_string(), html: String::new(), is_start: true };
    let capture = Capture { out_dir: root, client, home: &home, sheets: &HomeSheets::default(), keep_title: false, assets: None, listed: None, post: None, written, menu: &[], newsletter: false };
    apply(&capture, facts, false, &mut HostPacer::default()).await.unwrap()
}

fn facts() -> Facts {
    Facts {
        site_name: Some("Studio Example".to_string()),
        nav: vec![entry("Home", ""), entry("About", "about"), entry("Work", "work")],
        footer: Some("(c) Studio Example\n".to_string()),
        ..Default::default()
    }
}

#[tokio::test]
async fn nav_goes_on_the_linked_pages_in_order_and_the_home_note_and_leaves_are_not_nav() {
    let (tmp, written) = folder();
    let summary = run(tmp.path(), &written, &facts()).await;

    assert_eq!((summary.nav, summary.nav_items), (ChromePart::Written, 2));
    assert!(read(tmp.path(), "about.md").contains("origin: \"https://studio.example/\"\nnav: true\norder: 1\n---\n"));
    assert!(read(tmp.path(), "work.md").contains("nav: true\norder: 2\n---\n"));
    assert!(!read(tmp.path(), "index.md").contains("nav:"), "the home note is not a nav item");
    assert_eq!(read(tmp.path(), "news.md"), note("News"), "a page the nav does not link is untouched");
}

#[tokio::test]
async fn a_second_pass_changes_nothing_and_an_authors_nav_choice_stands() {
    let (tmp, written) = folder();
    put(tmp.path(), "work.md", "---\ntitle: \"Work\"\nnav: false\n---\n\nBody\n");
    run(tmp.path(), &written, &facts()).await;
    let after_first: Vec<String> =
        ["index.md", "about.md", "work.md", "footer.md"].iter().map(|f| read(tmp.path(), f)).collect();
    assert_eq!(read(tmp.path(), "work.md"), "---\ntitle: \"Work\"\nnav: false\n---\n\nBody\n");

    let again = run(tmp.path(), &written, &facts()).await;
    let after_second: Vec<String> =
        ["index.md", "about.md", "work.md", "footer.md"].iter().map(|f| read(tmp.path(), f)).collect();
    assert_eq!(after_first, after_second);
    assert_eq!(again.nav, ChromePart::LeftUnchanged);
    assert_eq!(again.footer, ChromePart::LeftUnchanged);
}

#[tokio::test]
async fn one_linked_page_is_not_a_nav_bar() {
    let (tmp, written) = folder();
    let mut f = facts();
    f.nav = vec![entry("About", "about"), entry("Elsewhere", "not-written")];
    let summary = run(tmp.path(), &written, &f).await;
    assert_eq!(summary.nav, ChromePart::NotFound);
    assert_eq!(read(tmp.path(), "about.md"), note("About"));
}

#[tokio::test]
async fn the_site_name_becomes_the_title_and_the_old_title_the_description_only_when_absent() {
    let (tmp, written) = folder();
    run(tmp.path(), &written, &facts()).await;
    assert_eq!(
        read(tmp.path(), "index.md"),
        "---\ntitle: \"Studio Example\"\norigin: \"https://studio.example/\"\ndescription: \"Furniture\"\n---\n\nBody\n"
    );

    let (tmp, written) = folder();
    put(tmp.path(), "index.md", "---\ntitle: \"Furniture\"\ndescription: \"Mine\"\n---\n\nBody\n");
    run(tmp.path(), &written, &facts()).await;
    assert_eq!(
        read(tmp.path(), "index.md"),
        "---\ntitle: \"Studio Example\"\ndescription: \"Mine\"\n---\n\nBody\n"
    );
}

#[tokio::test]
async fn a_generic_old_title_is_not_moved_into_the_description() {
    for old in ["Welcome", "Home | Studio Example"] {
        let (tmp, written) = folder();
        put(tmp.path(), "index.md", &note(old));
        run(tmp.path(), &written, &facts()).await;
        let home = read(tmp.path(), "index.md");
        assert!(home.contains("title: \"Studio Example\""), "{home}");
        assert!(!home.contains("description:"), "{old}: {home}");
    }
}

#[tokio::test]
async fn a_page_with_its_own_order_is_left_byte_identical_and_the_order_stays_dense() {
    for key in ["order", "weight"] {
        let (tmp, written) = folder();
        let mine = format!("---\ntitle: \"About\"\n{key}: 9\n---\n\nBody\n");
        put(tmp.path(), "about.md", &mine);
        let mut f = facts();
        f.nav.push(entry("News", "news"));
        run(tmp.path(), &written, &f).await;
        assert_eq!(read(tmp.path(), "about.md"), mine, "{key}");
        assert!(read(tmp.path(), "work.md").contains("nav: true\norder: 1\n"), "{key}");
        assert!(read(tmp.path(), "news.md").contains("nav: true\norder: 2\n"), "{key}");
    }
}

#[tokio::test]
async fn an_existing_footer_and_favicon_are_left_alone() {
    let (tmp, written) = folder();
    put(tmp.path(), "footer.md", "mine\n");
    fs::create_dir_all(tmp.path().join("assets")).unwrap();
    fs::write(tmp.path().join("assets/favicon.png"), b"mine").unwrap();
    let mut f = facts();
    f.favicon = Some(Icon { url: format!("{BASE}f.svg"), kind: IconKind::Svg });

    let summary = run(tmp.path(), &written, &f).await;

    assert_eq!(read(tmp.path(), "footer.md"), "mine\n");
    assert_eq!(fs::read(tmp.path().join("assets/favicon.png")).unwrap(), b"mine");
    assert!(!tmp.path().join("assets/favicon.svg").exists());
    assert_eq!((summary.footer, summary.favicon), (ChromePart::Differs, ChromePart::LeftUnchanged));
    assert!(summary.line().unwrap().contains("footer left unchanged (this site's differs)"), "{:?}", summary.line());
}

#[tokio::test]
async fn a_logo_or_icon_on_loopback_is_never_requested() {
    let (tmp, written) = folder();
    let (loopback, hits) = crate::vault::import::scrape::fetch::unregistered_loopback_server();
    let mut f = facts();
    f.logo = Some(format!("{loopback}/logo.png"));
    f.favicon = Some(Icon { url: format!("{loopback}/icon.png"), kind: IconKind::Png });

    let summary = run(tmp.path(), &written, &f).await;

    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!((summary.logo, summary.favicon), (ChromePart::NotFound, ChromePart::NotFound));
}

#[tokio::test]
async fn a_logo_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let own = p.own.mock("GET", "/logo.png").with_header("content-type", "image/png").with_body([0x89, b'P', b'N', b'G', 13]).expect(1).create_async().await;
    let other = p.other.mock("GET", "/logo.png").with_header("content-type", "image/png").with_body("png").expect(0).create_async().await;
    let (tmp, written) = folder();
    let mut f = facts();
    f.logo = Some(format!("{}/logo.png", p.own.url()));
    fs::create_dir_all(tmp.path().join(ASSETS_SUBDIR)).unwrap();
    assert_eq!(run_as(tmp.path(), &written, &f, &p.client).await.logo, ChromePart::Written);
    f.logo = Some(format!("{}/logo.png", p.other.url()));
    let (tmp, written) = folder();
    assert_eq!(run_as(tmp.path(), &written, &f, &p.client).await.logo, ChromePart::NotFound);

    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {}/logo.png", p.other.url())]);
}

#[tokio::test]
async fn a_favicon_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"M0 0h8v8z\"/></svg>";
    let mut p = private_pair().await;
    let own = p.own.mock("GET", "/icon.svg").with_header("content-type", "image/svg+xml").with_body(svg).expect(1).create_async().await;
    let other = p.other.mock("GET", "/icon.svg").with_header("content-type", "image/svg+xml").with_body(svg).expect(0).create_async().await;
    let (tmp, written) = folder();
    let mut f = facts();
    f.favicon = Some(Icon { url: format!("{}/icon.svg", p.own.url()), kind: IconKind::Svg });
    assert_eq!(run_as(tmp.path(), &written, &f, &p.client).await.favicon, ChromePart::Written);
    f.favicon = Some(Icon { url: format!("{}/icon.svg", p.other.url()), kind: IconKind::Svg });
    let (tmp, written) = folder();
    assert_eq!(run_as(tmp.path(), &written, &f, &p.client).await.favicon, ChromePart::NotFound);

    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {}/icon.svg", p.other.url())]);
}

#[tokio::test]
async fn footer_links_to_written_pages_become_note_links() {
    let (tmp, written) = folder();
    let mut f = facts();
    f.footer = Some(format!("[About us]({BASE}about)\n"));
    run(tmp.path(), &written, &f).await;
    assert_eq!(read(tmp.path(), "footer.md"), "[About us](./about.md)\n");
}

#[test]
fn the_icon_kind_comes_from_the_bytes_not_the_link() {
    assert_eq!(sniff(b"<?xml version='1.0'?>\n<!-- c --><svg xmlns='x'/>"), Some(Sniffed::Icon(IconKind::Svg)));
    assert_eq!(sniff("\u{FEFF}  <svg/>".as_bytes()), Some(Sniffed::Icon(IconKind::Svg)));
    assert_eq!(sniff(&[0x89, b'P', b'N', b'G', 13]), Some(Sniffed::Icon(IconKind::Png)));
    assert_eq!(sniff(&[0, 0, 1, 0, 1]), Some(Sniffed::Icon(IconKind::Ico)));
    assert_eq!(sniff(b"<html><body><svg></svg></body></html>"), None);
    assert_eq!(sniff(b"<html>Not found</html>"), None);
    let late = format!("{}<svg/>", " ".repeat(2000));
    assert_eq!(sniff(late.as_bytes()), None, "beyond the first KB is not a document start");
}

fn encoded(format: image::ImageFormat, img: &image::DynamicImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn two_by_two() -> image::DynamicImage {
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 30, 30, 255])))
}

/// The same 2x2 picture as WebP, JPEG and GIF bytes, in that order.
fn rasters() -> [Vec<u8>; 3] {
    let rgba = two_by_two();
    [
        encoded(image::ImageFormat::WebP, &rgba),
        encoded(image::ImageFormat::Jpeg, &image::DynamicImage::ImageRgb8(rgba.to_rgb8())),
        encoded(image::ImageFormat::Gif, &rgba),
    ]
}

#[test]
fn a_webp_jpeg_or_gif_icon_is_sniffed_as_a_raster() {
    for (bytes, ext) in rasters().iter().zip(["webp", "jpg", "gif"]) {
        assert_eq!(sniff(bytes), Some(Sniffed::Raster(ext)));
    }
}

#[test]
fn a_webp_jpeg_or_gif_icon_is_written_as_a_png_of_the_same_size() {
    for bytes in rasters() {
        let (png, kind) = icon_to_write(bytes).unwrap();
        assert_eq!(kind, IconKind::Png);
        assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G']);
        let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((back.width(), back.height()), (2, 2));
    }
    let (png, _) = icon_to_write(rasters()[0].clone()).unwrap();
    let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
    assert!(back.color().has_alpha(), "a WebP icon's alpha survives the conversion");
}

#[test]
fn a_png_icon_is_written_unchanged() {
    let png = encoded(image::ImageFormat::Png, &two_by_two());
    assert_eq!(icon_to_write(png.clone()), Some((png, IconKind::Png)));
}

#[test]
fn bytes_that_are_no_image_or_a_raster_that_does_not_decode_are_not_written() {
    assert_eq!(icon_to_write(vec![7, 200, 3, 9, 0xFF, 0x10]), None);
    assert_eq!(icon_to_write(b"RIFF\0\0\0\0WEBPjunk".to_vec()), None);
}

#[tokio::test]
async fn a_favicon_written_as_a_data_url_is_decoded_and_never_requested() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"M0 0h8v8z\"/></svg>";
    use base64::Engine;
    for url in [
        format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg)),
        format!("data:image/svg+xml,{}", urlencoding::encode(svg)),
    ] {
        let (tmp, written) = folder();
        let mut f = facts();
        f.favicon = Some(Icon { url: url.clone(), kind: IconKind::Svg });

        assert_eq!(run(tmp.path(), &written, &f).await.favicon, ChromePart::Written, "{url}");
        assert_eq!(read(tmp.path(), "assets/favicon.svg"), svg, "{url}");
    }
}

#[tokio::test]
async fn home_changes_during_logo_download_survive() {
    for replacement in [Some("Edited by hand"), None] {
        let (tmp, written) = folder();
        let home = tmp.path().join("index.md");
        let mut p = private_pair().await;
        let mut f = facts();
        f.logo = Some(format!("{}/logo.png", p.own.url()));
        let logo = p.own.mock("GET", "/logo.png").with_body_from_request(move |_| {
            match replacement {
                Some(edit) => fs::write(&home, edit).unwrap(),
                None => fs::remove_file(&home).unwrap(),
            }
            b"\x89PNG\r\n\x1a\nimage".to_vec()
        }).expect(1).create_async().await;

        let summary = run_as(tmp.path(), &written, &f, &p.client).await;

        logo.assert_async().await;
        assert_eq!(summary.logo, ChromePart::LeftUnchanged);
        assert_eq!(fs::read_to_string(tmp.path().join("index.md")).ok().as_deref(), replacement);
    }
}

#[test]
fn ghost_failed_asset_write_is_never_reused_as_a_finished_file() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("logo.png");
    let failed = create_complete(&path, |file| {
        file.write_all(b"partial")?;
        Err(io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    create_file(&path, b"complete").unwrap();
    assert_eq!(create_file(&path, b"other").unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(path).unwrap(), b"complete");
}

#[tokio::test]
async fn the_written_footer_keeps_a_sign_up_only_when_the_readers_come_to_moss() {
    let html = "<footer><form data-members-form><input type=\"email\"></form></footer>";
    let home = HomePage { url: BASE.to_string(), html: html.to_string(), is_start: true };
    for newsletter in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let capture = Capture { out_dir: tmp.path(), client: &Client::no_own_site(), home: &home, sheets: &HomeSheets::default(), keep_title: false, assets: None, listed: None, post: None, written: &HashMap::new(), menu: &[], newsletter };
        super::super::capture_site_chrome(&capture, &mut HostPacer::default()).await.unwrap();
        let footer = fs::read_to_string(tmp.path().join("footer.md")).unwrap_or_default();
        assert_eq!(footer.contains(":::subscribe"), newsletter, "{footer}");
    }
}
