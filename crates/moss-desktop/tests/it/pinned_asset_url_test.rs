//! One asset, one URL — no matter which page references it.
//!
//! Every URL moss emits for a resolved reference is the target's *pinned* URL:
//! root-absolute, spelled in the case the bytes actually land under, and the
//! same string from every referencing page. This test builds the exact shape
//! that kept breaking: a mixed-case folder (`MIRROR/`) holding a CJK-named
//! subfolder (`潮汐/`) and an asset whose filename is mixed-case
//! (`cover-IMG.png`), referenced from a note at the vault ROOT and from a note
//! TWO LEVELS DEEP.
//!
//! Historically the resolver returned a path relative to the referencing note
//! and five downstream consumers re-derived the canonical path from it. At the
//! root the relative path coincides with the canonical one, so every guess
//! worked; two folders down they all missed — a broken `src`, and (even where
//! the `src` survived) dimensions falling back to 800x600 with no LQIP because
//! the snapshot key never matched.
//!
//! Note on syntax coverage: both wrapped spellings are exercised —
//! `[![alt](img.png)](/url/)`, which pulldown-cmark parses natively, and
//! `[![[img.png]]](/url/)`, which it does not (it emits a literal `[` plus an
//! `<img>` pointing at the LINK's url). `crate::ast::linked_embed` lifts the
//! second onto the same `Link(Image)` shape as the first, and the point of
//! including it here is that "same shape" has to mean the same *pinned URL*
//! out of the real build, not just the same typed node.

use std::fs;
use std::path::{Path, PathBuf};
use moss_build::moss_paths::MossPaths;

/// 8x8 PNG. Real dimensions matter: 800x600 is the *fallback* the build emits
/// when it cannot find the asset's snapshot entry, so an 8x8 source lets the
/// assertions tell "found it" apart from "gave up".
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x02, 0x00, 0x00, 0x00, 0x4b, 0x6d, 0x29,
    0xdc, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8, 0xcf, 0xc0, 0x80,
    0x15, 0x31, 0x0c, 0x2d, 0x09, 0x00, 0x28, 0xff, 0x3f, 0xc1, 0xce, 0x77, 0xc8, 0x4f, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// The pinned URL for `MIRROR/潮汐/cover-IMG.png`: directory segments slugified
/// (`MIRROR` → `mirror`), leaf filename byte-preserved, encoded once.
const PINNED: &str = "/mirror/%E6%BD%AE%E6%B1%90/cover-IMG.png";

/// Five ways to reference the same asset: a bare wikilink embed, a bare
/// markdown image, a markdown image wrapped in an explicit link, a wikilink
/// embed wrapped in an explicit link, and an explicit full-path markdown
/// image. Byte-identical in both notes, so any difference in the output is a
/// difference the *referencing page* introduced.
// `cover: false`: the home lists the nested note, and its card would carry the
// note's first picture as a sixth image; this test is about the body's references.
const BODY: &str = "---\ntitle: T\ndate: 2026-01-01\ncover: false\n---\n\n\
wikilink embed:\n\n![[cover-IMG.png]]\n\n\
markdown image:\n\n![alt-md](cover-IMG.png)\n\n\
wrapped in an explicit link:\n\n[![alt-wrapped](cover-IMG.png)](/pinned/target/)\n\n\
wikilink embed wrapped in an explicit link:\n\n[![[cover-IMG.png]]](/pinned/target/)\n\n\
explicit full path:\n\n![alt-full](MIRROR/潮汐/cover-IMG.png)\n";

fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/pinned_asset_url")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// Every `src="…"` in document order.
fn img_srcs(html: &str) -> Vec<String> {
    html.split(r#"<img src=""#)
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap_or("").to_string())
        .collect()
}

/// Every `width="…" height="…"` pair in document order.
fn img_dims(html: &str) -> Vec<String> {
    html.split(r#"<img src=""#)
        .skip(1)
        .map(|rest| {
            let tag = rest.split('>').next().unwrap_or("");
            let w = tag.split(r#"width=""#).nth(1).unwrap_or("");
            let h = tag.split(r#"height=""#).nth(1).unwrap_or("");
            format!(
                "{}x{}",
                w.split('"').next().unwrap_or(""),
                h.split('"').next().unwrap_or("")
            )
        })
        .collect()
}

fn read_page(current: &Path, page: &str) -> String {
    let p = current.join(page);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

#[test]
fn the_same_asset_gets_the_same_url_from_every_referencing_depth() {
    let tmp = repo_local_temp("depth_parity");
    let dir = tmp.path();

    fs::create_dir_all(dir.join("MIRROR/潮汐")).expect("create MIRROR/潮汐");
    fs::write(dir.join("MIRROR/潮汐/cover-IMG.png"), TINY_PNG).expect("write asset");
    // Same body at the vault root and two folders down.
    fs::write(dir.join("index.md"), BODY).expect("write index.md");
    fs::write(dir.join("MIRROR/潮汐/note.md"), BODY).expect("write nested note");
    fs::write(
        dir.join("MIRROR/index.md"),
        b"---\ntitle: Mirror\ndate: 2026-01-02\n---\n\nFolder home.\n",
    )
    .expect("write folder home");

    moss::build_sync(&dir.to_string_lossy(), false).expect("build succeeds");
    let current = MossPaths::new(&dir).current_ptr();

    let root = read_page(&current, "index.html");
    let nested = read_page(&current, "mirror/潮汐/note/index.html");

    let root_srcs = img_srcs(&root);
    let nested_srcs = img_srcs(&nested);
    assert_eq!(root_srcs.len(), 5, "root page images: {root_srcs:?}");

    // The whole bug, in one assertion: the referencing page's depth is not an
    // input to the URL.
    assert_eq!(
        root_srcs, nested_srcs,
        "same references, different depth, different URLs"
    );

    // And the URL is the pinned one — mixed-case directory slugified, leaf
    // filename preserved, encoded once (never `%25` from a second pass).
    for src in &root_srcs {
        assert_eq!(src, PINNED, "not the pinned URL: {root_srcs:?}");
    }

    // The pinned URL is where the bytes actually are.
    assert!(
        current.join("mirror/潮汐/cover-IMG.png").is_file(),
        "no asset at the pinned URL's path"
    );

    // Real dimensions on both pages. 800x600 here means the snapshot lookup
    // missed and the build guessed — the silent half of the bug.
    for (page, html) in [("root", &root), ("nested", &nested)] {
        let dims = img_dims(html);
        assert!(
            dims.iter().all(|d| d == "8x8"),
            "{page} page lost real dimensions: {dims:?}"
        );
        assert!(
            html.contains("background-image:url(data:image/jpeg;base64,"),
            "{page} page lost its LQIP placeholder"
        );
    }

    // The explicit wrapping link keeps its own href; pinning the image inside
    // it does not rewrite the author's link target.
    assert!(
        nested.contains(r#"href="/pinned/target/""#),
        "wrapping link href was rewritten"
    );
}
