//! `data-share-cover` — the page tells the reader's share card which picture
//! is its cover, instead of the card guessing from markup.
//!
//! moss puts the attribute on `<article class="container">` when the page has
//! an author-chosen cover: its `:::hero` image first, its `cover:` frontmatter
//! second. A page with neither carries no attribute at all — in particular the
//! auto-generated 1200×630 og card is NOT a cover, and a card that shows it in
//! the cover strip is the regression this pins.
//!
//! These assertions need a real build because the point of the change is that
//! ONE value reaches the HTML from the same place the hero `<img src>` comes
//! from. Anything provable from the chooser alone lives in the unit tests
//! beside it (`build/page/cover.rs`).
//!
//! Directory-naming note: the build scan filters dot-prefixed directories, so
//! temp dirs are explicitly named under `target/test-tmp/` (same reason as
//! `comments_build_test.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use moss_build::moss_paths::MossPaths;

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");

/// A 1×1 transparent PNG. Small enough to be free, real enough that the scan
/// indexes it and the hero reference resolves against the content graph.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn named_temp_dir(scope: &str) -> (PathBuf, Cleanup) {
    let base = Path::new(MANIFEST).join("../../target/test-tmp").join(scope);
    fs::create_dir_all(&base).expect("create target/test-tmp base dir");
    let dir = base.join(format!("run-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create named temp dir");
    (dir.clone(), Cleanup(dir))
}

/// The `data-share-cover="…"` value on the page's `<article>`, if any.
fn share_cover(html: &str) -> Option<&str> {
    let i = html.find("data-share-cover=\"")? + "data-share-cover=\"".len();
    let rest = &html[i..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// The `src` of the first `<img>` inside the hoisted `<section class="moss-hero">`.
fn hero_img_src(html: &str) -> Option<&str> {
    let hero = &html[html.find("class=\"moss-hero\"")?..];
    let i = hero.find("<img ")?;
    let after = &hero[i..];
    let s = after.find("src=\"")? + "src=\"".len();
    let rest = &after[s..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

#[test]
fn share_cover_attribute_names_the_pages_own_cover() {
    let (dir, _cleanup) = named_temp_dir("share-cover");

    // Share, and the QR codes it carries, ship only when the site turns them on.
    fs::create_dir_all(dir.join(".moss")).expect("mkdir .moss");
    fs::write(dir.join(".moss/config.toml"), "[site]\nselection_tools = true\n").expect("write config.toml");
    fs::create_dir_all(dir.join("assets")).expect("mkdir assets");
    fs::write(dir.join("assets/hero.png"), TINY_PNG).expect("write hero.png");
    fs::write(dir.join("assets/cover.png"), TINY_PNG).expect("write cover.png");
    fs::write(dir.join("index.md"), "---\ntitle: Test Site\n---\n# Test Site\n")
        .expect("write index.md");

    // (a) hero image.
    fs::write(
        dir.join("with-hero.md"),
        "---\ndate: 2026-01-01\n---\n\n:::hero {image=assets/hero.png}\n# Headline\n:::\n\nBody.\n",
    )
    .expect("write with-hero.md");

    // (b) `cover:` frontmatter only.
    fs::write(
        dir.join("with-cover.md"),
        "---\ndate: 2026-01-02\ncover: assets/cover.png\n---\nBody.\n",
    )
    .expect("write with-cover.md");

    // (c) a video cover is not a picture the card can draw.
    fs::write(
        dir.join("video-cover.md"),
        "---\ndate: 2026-01-03\ncover: assets/clip.mp4\n---\nBody.\n",
    )
    .expect("write video-cover.md");

    // (d) nothing chosen — this page gets an auto-generated og card, which is
    //     emphatically not a cover.
    fs::write(
        dir.join("bare.md"),
        "---\ndate: 2026-01-04\n---\nBody with no cover of any kind.\n",
    )
    .expect("write bare.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let site = MossPaths::new(&dir).staging_dir();
    let read = |slug: &str| {
        fs::read_to_string(site.join(slug).join("index.html"))
            .unwrap_or_else(|e| panic!("read {slug}/index.html: {e}"))
    };

    // (a) The attribute carries EXACTLY the URL the hero image itself loads —
    //     one value, one source. A different URL would be a second guess.
    let hero_page = read("with-hero");
    let img_src = hero_img_src(&hero_page).expect("hero page must render a hero <img>");
    assert_eq!(
        share_cover(&hero_page),
        Some(img_src),
        "hero page's data-share-cover must be the hero <img src>"
    );
    assert!(
        img_src.ends_with("hero.png"),
        "expected the author's hero file, got {img_src}"
    );

    // (b) `cover:` frontmatter, resolved the same way the page resolves it.
    let cover_page = read("with-cover");
    assert_eq!(share_cover(&cover_page), Some("/assets/cover.png"));

    // (c) + (d) No picture the card can draw ⇒ no attribute at all.
    let video_page = read("video-cover");
    assert_eq!(
        share_cover(&video_page),
        None,
        "a video cover must not become a share-card cover"
    );

    let bare_page = read("bare");
    assert_eq!(
        share_cover(&bare_page),
        None,
        "a page whose only image is the generated og card has no cover"
    );
    // Proof that (d) is the interesting case and not just an empty page: the
    // og card IS there, and was still not used.
    assert!(
        bare_page.contains("og:image"),
        "the bare page should still carry a generated og:image — that is the \
         card the cover strip must never show"
    );
}
