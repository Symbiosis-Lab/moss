//! A picture only a draft shows is the draft's: it is built for the preview
//! and left out of what a publish uploads, with every encode of it. Read
//! through the build a publish runs, whose seal decides what is withheld.

use crate::site;

use moss_build::build::manifest::change_set::PublishedSnapshot;
use moss_build::build::manifest::published_record;
use moss_build::build::manifest::SealedManifest;
use moss_build::moss_paths::MossPaths;
use moss_build::system::build_records::records;
use moss_build::vault_root::VaultRoot;
use site::Site;

fn svg(fill: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\" fill=\"{fill}\"/></svg>\n")
}

/// What a publish of `site` would upload, from the build a publish runs.
fn publish_build(site: &Site) -> SealedManifest {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(moss_build::deploy::one_shot::build_sealed_now(&VaultRoot::resolve(&site.root)))
        .unwrap()
}

#[test]
fn a_picture_only_a_draft_shows_is_not_published_and_leaves_with_a_withdrawn_page() {
    let (sun, moon, sea, unused) = (svg("orange"), svg("grey"), svg("blue"), svg("green"));
    let site = Site::new(&[
        ("index.md", "# Home\n\n![Moon](moon.svg)\n"),
        ("draft.md", "---\ndraft: true\n---\n\n![Sun](sun.svg)\n\n![Moon](moon.svg)\n"),
        ("trip.md", "# Trip\n\n![Sea](sea.svg)\n"),
        ("sun.svg", &sun),
        ("moon.svg", &moon),
        ("sea.svg", &sea),
        ("unused.svg", &unused),
    ]);
    let first = publish_build(&site);
    assert!(first.all_files().contains_key("sun.svg"), "the draft's preview keeps its picture");
    assert!(!first.files().contains_key("sun.svg"), "a picture only a draft shows was published");
    assert!(first.files().contains_key("moon.svg"), "a picture a published page shows too must publish");
    assert!(first.files().contains_key("sea.svg"));
    assert!(first.files().contains_key("unused.svg"), "a file no page names is the author's to publish");

    // Withdrawing a page takes off the pictures only it showed, and is not
    // refused as a removal the author did not make.
    let last = PublishedSnapshot::from_sealed(&first, "moss:example-hall", "2026-11-01T00:00:00+00:00".into());
    published_record::save(&MossPaths::new(&site.root), &last).unwrap();
    site.write("trip.md", "---\ndraft: true\n---\n\n# Trip\n\n![Sea](sea.svg)\n");
    site.rebuild();
    let refused: Vec<String> = records().pending_removals(&site.root.to_string_lossy()).into_iter().map(|r| r.path).collect();
    assert_eq!(refused, Vec::<String>::new());
    let withdrawn = publish_build(&site);
    assert!(!withdrawn.files().contains_key("sea.svg"), "a withdrawn page's only picture stays on the site");
    assert!(withdrawn.files().contains_key("moon.svg"));
}

#[test]
fn a_photo_only_a_draft_shows_is_withheld_with_its_variants() {
    let site = Site::unbuilt("en", "", &[
        ("index.md", "# Home\n"),
        ("draft.md", "---\ndraft: true\n---\n\n![Photo](photo.jpg)\n"),
    ]);
    // Over the size under which a picture is left unencoded.
    image::RgbImage::from_fn(2400, 1800, |x, y| image::Rgb([(x as u8).wrapping_add(y as u8), (x / 7 + y / 11) as u8, 50]))
        .save(site.root.join("photo.jpg"))
        .unwrap();
    // The second build finds the encodes and names them in `<picture>`.
    site.rebuild();
    site.rebuild();
    let sealed = publish_build(&site);
    let photo: Vec<_> = sealed.all_files().keys().filter(|k| k.starts_with("photo.")).cloned().collect();
    assert!(photo.iter().any(|k| k == "photo.jpg") && photo.iter().any(|k| k == "photo.webp") && photo.len() > 2, "the preview keeps the photo and its rungs: {photo:?}");
    let published: Vec<_> = sealed.files().keys().filter(|k| k.starts_with("photo.")).cloned().collect();
    assert!(published.is_empty(), "a photo only a draft shows was published: {published:?}");
}
