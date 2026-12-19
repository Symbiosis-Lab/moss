//! Every image-variant URL in staged HTML must be in the shipped manifest.
//!
//! The manifest is the site — a key absent from it is removed from the live
//! site at the generation swap — so an orphan pruner that reads a live
//! `<source srcset>` reference as an orphan makes images 404 with no other
//! guard noticing.
//!
//! The invariant is set containment, checked against artifacts the real
//! pipeline produced:
//!
//!   { variant URLs in `.moss/build.nosync/staging/**/*.html` } ⊆ { manifest keys }
//!
//! Both sides come from a real `build_sync` over a real vault — the HTML from
//! the real emitter, the manifest from `.moss/build.nosync/hashes.json` AFTER
//! `prune_orphaned_webp_before_ship` has run. A count check would not fire;
//! containment does, and it names the URLs so the failure is diagnosable.
//!
//! ## Why these filenames
//!
//! The fixture is deliberately hostile in the two exact shapes that broke:
//!
//! - **Non-ASCII** (`選集/封面.jpg`) — the emitter percent-encodes the URL, so
//!   an ASCII-only character class cannot span the raw bytes and the
//!   reference reads as absent.
//! - **A literal comma** (`photos/hillside,at-dusk.jpg`) — `srcset` is a
//!   comma-delimited list, so a comma in a URL mis-splits every consumer that
//!   parses it, the pruner's reference scan included.
//! - **`&` and `'`** (`photos/Grandma's-House&Co.jpg`) — both are legal in a
//!   filename and both are deliberately left alone by the percent-encoder, so
//!   the emitter's HTML escaping is what puts them in the attribute as
//!   `&amp;`/`&#39;`. A consumer that reads the attribute without decoding
//!   entities derives a key no manifest ever holds.
//!
//! The file also carries the second half of the invariant: the ONE production
//! normalizer that every pass deriving an asset key from emitted HTML calls
//! (`decode_html_reference_path` — the srcset repair pass and the orphan pruner
//! both go through it) must agree, URL for URL, with this file's independent
//! decoder. Agreement between those two passes is by construction once they
//! share an owner; what is not free is that the shared owner still inverts what
//! the emitter actually writes, and that is what the assertion below checks
//! against real emitted bytes.
//!
//! Nothing here hand-writes HTML: a test author's belief about what moss emits
//! can be wrong, so the fixture is markdown plus real JPEG bytes and the
//! emitter produces the rest.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::incremental_build as support;
use support::{create_test_dir, env_lock, stage_dir};
use moss_build::moss_paths::MossPaths;

/// A vault whose every image reference is one of the two shapes that broke.
///
/// Both images are referenced from markdown bodies and one is also a
/// frontmatter `cover:`, so the reference travels through more than one
/// emitter. Both are large enough to produce a multi-rung srcset ladder —
/// a one-rung page would check one URL shape and call it proof.
fn write_site(dir: &Path) {
    let cjk_dir = dir.join("選集");
    let photos = dir.join("photos");
    fs::create_dir_all(&cjk_dir).unwrap();
    fs::create_dir_all(&photos).unwrap();

    // Real JPEG bytes: the pipeline probes dimensions and encodes variants, so
    // a stub file yields no ladder and no manifest entries to compare.
    image::RgbImage::from_pixel(2400, 1600, image::Rgb([90, 120, 160]))
        .save(cjk_dir.join("封面.jpg"))
        .expect("write non-ASCII raster fixture");
    image::RgbImage::from_pixel(2000, 1500, image::Rgb([160, 120, 90]))
        .save(photos.join("hillside,at-dusk.jpg"))
        .expect("write comma-named raster fixture");
    image::RgbImage::from_pixel(1900, 1400, image::Rgb([120, 160, 90]))
        .save(photos.join("Grandma's-House&Co.jpg"))
        .expect("write entity-escaped raster fixture");

    fs::write(
        dir.join("index.md"),
        "---\ntitle: Home\n---\n\nWelcome.\n\n![cover](選集/封面.jpg)\n",
    )
    .unwrap();
    fs::write(
        dir.join("post.md"),
        "---\ntitle: A Post\ndate: 2026-01-01\ncover: 選集/封面.jpg\n---\n\n\
         A body with both hostile shapes.\n\n\
         ![a non-ASCII path](選集/封面.jpg)\n\n\
         ![a comma in the name](photos/hillside,at-dusk.jpg)\n\n\
         ![an ampersand and an apostrophe](<photos/Grandma's-House&Co.jpg>)\n",
    )
    .unwrap();
}

/// Percent-decode `%XX` sequences. A lone or invalid `%` passes through, and a
/// non-UTF-8 result falls back to the input — the same tolerance the emitter's
/// own decoder has, so this cannot be stricter than what moss round-trips.
fn percent_decode(url: &str) -> String {
    if !url.contains('%') {
        return url.to_string();
    }
    fn hex(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = url.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| url.to_string())
}

/// One emitted URL → the site-root-relative key the manifest would hold, and
/// the check that production derives the same one.
///
/// Undoes exactly what the emission path does: HTML entity escaping, then
/// percent-encoding (including the `,` → `%2C` that `encode_srcset_url` adds
/// for srcset candidates), then query/fragment and leading-`./`/`/` trimming.
///
/// This decoder stays hand-rolled ON PURPOSE — it is the independent oracle the
/// production normalizer is held against. Deriving both sides from
/// `decode_html_reference_path` would make the assertion below a tautology.
fn to_manifest_key(url: &str) -> String {
    let unescaped = url
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    // Split BEFORE percent-decoding, or a filename whose literal `?` was
    // encoded as `%3F` gets cut there as if it were a query separator. No
    // fixture below carries one yet; the order is what keeps this oracle from
    // blaming production for its own truncation when one arrives.
    let trimmed = percent_decode(unescaped.split(['?', '#']).next().unwrap_or(""))
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_string();

    // The invariant: every pass that derives an
    // asset key from emitted HTML — the orphan pruner's reference scan and the
    // post-seal srcset repair — goes through this one function, so if it does
    // not land on the key the manifest holds, one of them silently misses and
    // ships either a deleted variant or an unencoded one.
    let production = moss_core::resolve::fuzzy_path::decode_html_reference_path(url)
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_string();
    assert_eq!(
        production, trimmed,
        "the shared HTML-reference normalizer and this file's independent \
         decoder disagree about the key for the emitted URL `{url}`"
    );

    trimmed
}

/// Every `.webp` variant URL one HTML document promises.
///
/// Adapted from `incremental_parse_cache.rs`'s `promised_webp_urls`, widened
/// from `srcset=` alone to `src=` as well: a variant reachable only from an
/// `<img src>` (the webp-source branch emits exactly that) is just as prunable
/// in error, and browsers request both.
///
/// Splitting srcset on `,` is safe *because* the emitter encodes literal
/// commas as `%2C` — and if it ever stops, this extractor yields a truncated
/// tail that is not a manifest key, so the test fires rather than going quiet.
fn promised_variant_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["srcset=\"", "src=\""] {
        let mut search = 0;
        while let Some(rel) = html[search..].find(attr) {
            let start = search + rel + attr.len();
            let Some(end) = html[start..].find('"') else {
                break;
            };
            for cand in html[start..start + end].split(',') {
                let url = cand.split_whitespace().next().unwrap_or("");
                if url.contains("://") || url.starts_with("data:") {
                    continue;
                }
                let key = to_manifest_key(url);
                if key.ends_with(".webp") {
                    out.push(key);
                }
            }
            search = start + end;
        }
    }
    out
}

/// Walk the staged site and collect every `.html` file's path and bytes.
fn staged_html(root: &Path) -> Vec<(PathBuf, String)> {
    let dir = stage_dir(root);
    walkdir::WalkDir::new(&dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|x| x == "html"))
        .filter_map(|e| {
            let rel = e.path().strip_prefix(&dir).ok()?.to_path_buf();
            Some((rel, fs::read_to_string(e.path()).ok()?))
        })
        .collect()
}

/// The manifest the build shipped: every key in `.moss/build.nosync/hashes.json`'s
/// `files` map.
///
/// `files` — not `image_outputs` — is the set deploy uploads and the set the
/// generation swap makes live, so it is the only side of the containment that
/// answers "will this URL 404 for a reader?".
fn shipped_manifest_keys(root: &Path) -> HashSet<String> {
    let path = MossPaths::new(&root).hashes();
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("no shipped manifest at {}: {e}", path.display()));
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("hashes.json is JSON");
    parsed["files"]
        .as_object()
        .expect("hashes.json has a `files` object")
        .keys()
        .cloned()
        .collect()
}

/// THE test. Build a real site, then hold the emitted HTML and the shipped
/// manifest against each other.
///
/// The orphan pruner runs inside this build — `build_sync` takes the
/// `exits_after_build` arm, which calls `prune_orphaned_webp_before_ship`
/// before both `write_to_disk` and `materialize_and_promote`. So a pruner that
/// disagrees with the emitter about what "referenced" means is visible here as
/// a missing key, which is exactly how the production bug presented.
#[test]
fn every_variant_url_in_staged_html_is_in_the_shipped_manifest() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("staged_html_manifest_parity");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    moss::build_sync(&root_str, false).expect("build");

    let pages = staged_html(&root);
    assert!(
        !pages.is_empty(),
        "fixture check: the build staged no HTML at all"
    );
    let manifest = shipped_manifest_keys(&root);

    // Every promised URL, with the page that promised it — a missing key is
    // useless to diagnose without knowing who asked for it.
    let mut promised: BTreeSet<(String, String)> = BTreeSet::new();
    for (page, html) in &pages {
        for url in promised_variant_urls(html) {
            promised.insert((url, page.to_string_lossy().to_string()));
        }
    }

    // Anti-vacuity, part 1: the containment below is trivially true over an
    // empty left side, and an extractor that silently matches nothing is the
    // failure mode this whole file exists to prevent. Both hostile shapes must
    // be present by name.
    assert!(
        promised.len() >= 4,
        "fixture check: expected a multi-rung ladder for two images, found {} \
         variant URL(s): {promised:?}",
        promised.len()
    );
    // The entity shapes only test anything if the emitter really escaped them;
    // an unescaped `&` in the attribute would make the decode step a no-op.
    assert!(
        pages
            .iter()
            .any(|(_, html)| html.contains("Grandma&#39;s-House&amp;Co")),
        "fixture check: no staged page carries the entity-escaped filename — \
         the emitter's escaping is what this shape exists to exercise"
    );
    for shape in ["選集/封面", "hillside,at-dusk", "Grandma's-House&Co"] {
        assert!(
            promised.iter().any(|(url, _)| url.contains(shape)),
            "fixture check: no variant URL carries `{shape}` — the extractor \
             is not seeing the shape this test exists to check. Found: {:?}",
            promised.iter().map(|(u, _)| u).collect::<Vec<_>>()
        );
    }

    // The invariant.
    let missing: Vec<String> = promised
        .iter()
        .filter(|(url, _)| !manifest.contains(url))
        .map(|(url, page)| format!("  {url}  (promised by {page})"))
        .collect();
    assert!(
        missing.is_empty(),
        "{} of {} image-variant URL(s) in staged HTML are ABSENT from the \
         shipped manifest — every one of these is a 404 on the live site the \
         moment this generation is published:\n{}\n\nThe manifest holds {} \
         key(s); {} of them are .webp.",
        missing.len(),
        promised.len(),
        missing.join("\n"),
        manifest.len(),
        manifest.iter().filter(|k| k.ends_with(".webp")).count(),

    );

    // Anti-vacuity, part 2: containment also holds when the pruner deleted the
    // file and the emitter never mentioned it. The promised variants must
    // really exist as bytes under staging, or "in the manifest" is a claim
    // about a map with nothing behind it.
    let stage = stage_dir(&root);
    let unwritten: Vec<&String> = promised
        .iter()
        .map(|(url, _)| url)
        .filter(|url| !stage.join(url).exists())
        .collect();
    assert!(
        unwritten.is_empty(),
        "these variant URLs are in the manifest but have no bytes under \
         staging: {unwritten:?}"
    );
}
