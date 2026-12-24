//! `<img>` contract test (regex safety net replacement).
//!
//! # Invariant
//!
//! Every `<img>` tag in moss-emitted HTML output must be one of four things:
//!
//! 1. **Synth-emitted** — born from `crate::render::image::synthesize_image_html`
//!    in moss-core. The structural fingerprint is `loading="lazy"` or
//!    `loading="eager"` on the inner `<img>` (with associated `width`/`height`
//!    dims and the standard `<picture>` wrap for raster originals) — every
//!    standard-path synth emission carries it; every carve-out explicitly
//!    omits it.
//!
//! 2. **Known structural exception** — the exact empty, hidden
//!    `.lightbox-image` UI slot inside a hidden `#lightbox > .lightbox-content`.
//!    `fullscreen.js` fills this slot after opening the viewer; it is not a
//!    content image and has no source to synthesize.
//!
//! 3. **Known carve-out** — one of the five non-standard `ImageContext`
//!    variants that intentionally short-circuit before the standard pipeline:
//!    - `ImageContext::Favicon` (16x16, no loading attr)
//!    - `ImageContext::SiteLogo` (`class="site-logo"`, no loading attr)
//!    - `ImageContext::TrackingPixel` (1x1, no loading attr, empty alt)
//!    - `ImageContext::EmailBody` (inline `style="display:block;…"`)
//!    - `ImageContext::HeroBare` (inside `<section class="moss-hero">`)
//!
//! 4. **Raw HTML in markdown source** — an author hand-typed `<img>` tag in
//!    their `.md` file. The `raw_img_warning` scanner detects these and
//!    emits a build-time warning. We allowlist the rendered `<img>` by
//!    looking up its `src=` value in the set of raw `<img>` src values
//!    found in the source markdown.
//!
//! Anything else is a **bare-img violation** — a bare `<img>` emitted by some code
//! path outside the synthesizer. Before the regex post-pass was retired such tags were
//! silently patched up by `placeholder.rs`; with it
//! gone, this test is the regression detector: any new bare-`<img>` emitter
//! fails it loudly with a precise file + tag for investigation.
//!
//! # Why this is fast
//!
//! Snapshot tests already build every fixture in CI; we don't repeat that
//! work. This test walks the `expected/` HTML in each fixture directory —
//! the canonical build output, byte-identical to what snapshot tests would
//! re-generate. ~22 fixtures, ~1k HTML files total, regex-light. Aim ≤ 1s.
//!
//! # Failure mode
//!
//! If this test fails, the message names the offending file + img tag.
//! The fix path is one of:
//!
//! - Route the emitter through `synthesize_image_html` with the appropriate
//!   `ImageContext`. This is the structurally correct answer for any new
//!   img emission inside moss's pipeline.
//! - Add a new `ImageContext::*` carve-out variant if the new shape is a
//!   legitimate exception (rare; the five existing carve-outs were each
//!   designed against a specific spec constraint — email-client compat,
//!   SVG favicon, etc.).
//!
//! **Do NOT relax this test to make it pass.** The test's purpose is to
//! surface bare-img emission. A passing test with a broadened predicate
//! defeats its job — the regex post-pass was deleted precisely because a regex post-pass
//! that "fixes" unknown emitters is too permissive.
//!
//! # Title serialization regression guard
//!
//! `no_moss_prefix_titles_in_rendered_html` walks every rendered `<img>` and
//! asserts no `title="moss:…"` survives — titles are carried in-process via
//! `TitleParams` and never re-stringified onto output. This test catches any
//! future code path that revives the retired channel, either by re-emitting
//! `moss:kind=…` titles directly or by leaving stale `moss:` titles in older
//! fixtures.
//!
//! `crates/moss-desktop/src` constructs no pulldown-cmark walker of its own, so the
//! companion `Parser::new_ext`/`ENABLE_WIKILINKS` scan has no desktop
//! subject; moss-core's and moss-build's own copies
//! (`crates/{moss-core,moss-build}/tests/img_contract_test.rs`) cover
//! it.

use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .to_path_buf()
}

fn fixtures_dir() -> PathBuf {
    repo_root().join("apps/desktop/tests/fixtures")
}

/// Every fixture site with recorded pages: the app's own and the engine's.
fn fixture_sites() -> Vec<PathBuf> {
    [fixtures_dir(), repo_root().join("crates/moss-build/tests/fixtures/snapshot-sites")]
        .iter()
        .flat_map(|dir| fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")))
        .map(|entry| entry.expect("fixture entry readable").path())
        .filter(|p| p.is_dir())
        .collect()
}

/// One `<img>` occurrence in a rendered HTML file.
struct ImgOccurrence {
    file: PathBuf,
    /// The full tag text, e.g. `<img src="..." width="800" .../>`.
    tag: String,
    /// Byte offset of the `<` in the rendered HTML.
    offset: usize,
}

/// Match `<img …>` open tags. Stops at the first `>` not inside a
/// double-quoted attribute value. Excludes `<image>` (rare SVG inside HTML).
fn img_tag_regex() -> &'static Regex {
    use std::sync::OnceLock;
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"<img\b[^>]*>"#).expect("img regex compiles"))
}

/// Extract every `<img …>` from `html`.
fn find_img_tags(file: &Path, html: &str) -> Vec<ImgOccurrence> {
    img_tag_regex()
        .find_iter(html)
        .map(|m| ImgOccurrence {
            file: file.to_path_buf(),
            tag: m.as_str().to_string(),
            offset: m.start(),
        })
        .collect()
}

/// Predicate: tag carries `loading="lazy"` or `loading="eager"` — the
/// structural fingerprint of `synthesize_image_html`'s standard pipeline.
/// The synth always emits one of these on standard MarkdownInline /
/// MarkdownStandalone / hero / gallery / grid / card / link-preview /
/// folder-cover etc. img output. Carve-outs deliberately omit `loading=`.
fn looks_like_synth(tag: &str) -> bool {
    tag.contains(r#"loading="lazy""#) || tag.contains(r#"loading="eager""#)
}

/// Predicate: tag matches one of the documented structural exceptions or
/// five `ImageContext` carve-out shapes.
///
/// Each branch is keyed off a structural attribute the synthesizer emits
/// for that specific `ImageContext`. The patterns mirror the format!()
/// templates in `crates/moss-core/src/render/image.rs` — keep in sync if
/// those templates change.
fn matches_carveout(tag: &str, context_html: &str, tag_offset: usize) -> Option<&'static str> {
    // The gallery viewer owns one empty image node as UI scaffolding. The
    // source must match exactly, and the parsed node must be under the hidden
    // viewer's content container; this cannot exempt author/content images.
    if tag == r#"<img class="lightbox-image" alt="" hidden />"#
        && is_hidden_lightbox_placeholder(context_html, tag_offset, tag)
    {
        return Some("LightboxPlaceholder");
    }

    // ImageContext::SiteLogo — `class="site-logo"` is unique to this carve-out.
    if tag.contains(r#"class="site-logo""#) {
        return Some("SiteLogo");
    }
    // ImageContext::EmailBody — distinctive inline style fragment.
    if tag.contains(r#"style="display:block;max-width:100%;height:auto;""#) {
        return Some("EmailBody");
    }
    // ImageContext::Favicon — 16×16 + no <picture> wrap + no loading.
    if tag.contains(r#"width="16""#) && tag.contains(r#"height="16""#) && !tag.contains("loading=") {
        return Some("Favicon");
    }
    // ImageContext::TrackingPixel — 1×1 + empty alt + no loading.
    if tag.contains(r#"width="1""#)
        && tag.contains(r#"height="1""#)
        && tag.contains(r#"alt="""#)
        && !tag.contains("loading=")
    {
        return Some("TrackingPixel");
    }
    // ImageContext::HeroBare — emitted inside `<section class="moss-hero">`,
    // no loading attr. The hero overlay chrome owns sizing/priority.
    // Detect via parent context: scan backward up to ~400 bytes for an
    // unclosed `<section class="moss-hero"`.
    if !tag.contains("loading=") {
        let window_start = tag_offset.saturating_sub(400);
        let window = &context_html[window_start..tag_offset];
        if let Some(hero_idx) = window.rfind(r#"<section class="moss-hero""#) {
            // Confirm the hero section hasn't closed before the img.
            let after_hero = &window[hero_idx..];
            if !after_hero.contains("</section>") {
                return Some("HeroBare");
            }
        }
    }
    None
}

fn is_hidden_lightbox_placeholder(context_html: &str, tag_offset: usize, tag: &str) -> bool {
    let Some(tag_end) = tag_offset.checked_add(tag.len()) else {
        return false;
    };
    if context_html.get(tag_offset..tag_end) != Some(tag) {
        return false;
    }
    let document = scraper::Html::parse_document(&context_html[..tag_end]);
    let image_selector = scraper::Selector::parse("img").expect("valid img selector");
    let Some(image) = document.select(&image_selector).last() else {
        return false;
    };
    let placeholder_selector = scraper::Selector::parse(
        r#"div#lightbox.lightbox[hidden] > div.lightbox-content > img.lightbox-image:not([src])[alt=""][hidden]"#,
    )
    .expect("valid lightbox placeholder selector");
    placeholder_selector.matches(&image)
}

/// Extract `src=` attribute value from a tag, if present.
fn src_attr(tag: &str) -> Option<&str> {
    let start = tag.find(r#"src=""#)? + 5;
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Collect every `src=` value of raw-HTML `<img>` tags in the markdown
/// source files of a fixture. These are author-typed and pass through
/// pulldown-cmark verbatim — the synth never sees them.
///
/// Uses `raw_media_tags`, the one scanner behind both the build-time warning
/// and the publish's missing-file check, so the test stays in sync with
/// whatever moss considers "raw."
fn collect_raw_html_img_srcs(fixture_input: &Path) -> HashSet<String> {
    use moss_core::resolve::authored_assets::raw_media_tags;

    let mut srcs = HashSet::new();
    if !fixture_input.exists() {
        return srcs;
    }
    let walker = WalkDir::new(fixture_input).into_iter().filter_map(|e| e.ok());
    for entry in walker {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext != "md" {
            continue;
        }
        let Ok(text) = fs::read_to_string(p) else { continue };
        for tag in raw_media_tags(&text) {
            if let (true, Some(src)) = (tag.tag == "img", tag.src) {
                srcs.insert(text[src].to_string());
            }
        }
    }
    srcs
}

/// Check whether a rendered `<img>` originated from a raw-HTML img in
/// the markdown source. Match is by `src=` value — exact string equality.
/// Rendered HTML may transform URLs (e.g. extension swaps), but the
/// raw-HTML path is fully opaque (pass-through), so the rendered
/// src should equal the source src byte-for-byte.
fn matches_raw_html_source(tag: &str, raw_srcs: &HashSet<String>) -> bool {
    let Some(src) = src_attr(tag) else { return false };
    raw_srcs.contains(src)
}

/// Walk every `.html` file under `dir`.
fn html_files(dir: &Path) -> Vec<PathBuf> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("html"))
        .map(|e| e.path().to_path_buf())
        .collect()
}

#[test]
fn lightbox_placeholder_exception_is_exact_and_scoped_to_hidden_viewer() {
    let fixture = fixtures_dir().join("shortcodes-site/expected/gallery/index.html");
    let html = fs::read_to_string(&fixture).expect("generated gallery snapshot readable");
    let placeholder = r#"<img class="lightbox-image" alt="" hidden />"#;
    let occurrence = find_img_tags(&fixture, &html)
        .into_iter()
        .find(|image| image.tag == placeholder)
        .expect("generated gallery has the empty lightbox UI slot");
    assert_eq!(
        matches_carveout(&occurrence.tag, &html, occurrence.offset),
        Some("LightboxPlaceholder")
    );

    let assert_rejected = |mutated: String, target_tag: &str| {
        assert_ne!(mutated, html, "the mutation no longer matches the viewer's markup");
        let image = find_img_tags(&fixture, &mutated)
            .into_iter()
            .filter(|image| image.tag == target_tag)
            .last()
            .expect("mutated fixture still has the target image");
        assert_eq!(matches_carveout(&image.tag, &mutated, image.offset), None);
    };
    assert_rejected(
        html.replacen(
            placeholder,
            r#"<img class="lightbox-image" src="/assets/photo.jpg" alt="" hidden />"#,
            1,
        ),
        r#"<img class="lightbox-image" src="/assets/photo.jpg" alt="" hidden />"#,
    );
    assert_rejected(
        html.replacen(
            "aria-label=\"Image viewer\" hidden",
            "aria-label=\"Image viewer\"",
            1,
        ),
        placeholder,
    );
    assert_rejected(
        html.replacen(
            placeholder,
            r#"<img class="lightbox-image" alt="" />"#,
            1,
        ),
        r#"<img class="lightbox-image" alt="" />"#,
    );
    assert_rejected(
        html.replacen(
            "id=\"lightbox\" class=\"lightbox\"",
            "id=\"other\" class=\"lightbox\"",
            1,
        ),
        placeholder,
    );
    assert_rejected(
        html.replacen(placeholder, r#"<img alt="" hidden />"#, 1),
        r#"<img alt="" hidden />"#,
    );
    assert_rejected(format!("{html}{placeholder}"), placeholder);
}

#[test]
fn img_contract_holds_across_all_fixtures() {
    let root = repo_root();
    let mut violations: Vec<String> = Vec::new();
    let mut total_imgs = 0usize;
    let mut synth_imgs = 0usize;
    let mut carveout_counts: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();
    let mut raw_html_imgs = 0usize;

    let fixture_dirs = fixture_sites();

    for fixture in &fixture_dirs {
        let expected = fixture.join("expected");
        if !expected.exists() {
            continue;
        }
        let input = fixture.join("input");
        let raw_srcs = collect_raw_html_img_srcs(&input);

        for html_file in html_files(&expected) {
            let Ok(html) = fs::read_to_string(&html_file) else { continue };
            let imgs = find_img_tags(&html_file, &html);

            for img in imgs {
                total_imgs += 1;

                // Rule 1: synth-emitted (loading= marker).
                if looks_like_synth(&img.tag) {
                    synth_imgs += 1;
                    continue;
                }
                // Rule 2: carve-out shape.
                if let Some(kind) = matches_carveout(&img.tag, &html, img.offset) {
                    *carveout_counts.entry(kind).or_insert(0) += 1;
                    continue;
                }
                // Rule 3: raw-HTML pass-through from markdown source.
                if matches_raw_html_source(&img.tag, &raw_srcs) {
                    raw_html_imgs += 1;
                    continue;
                }

                let rel = img
                    .file
                    .strip_prefix(&root)
                    .unwrap_or(&img.file)
                    .to_path_buf();
                violations.push(format!(
                    "  {} (offset {}): {}",
                    rel.display(),
                    img.offset,
                    img.tag
                ));
            }
        }
    }

    // Always print the inventory so a passing run shows we ARE checking imgs.
    eprintln!(
        "img contract: {} total imgs across {} fixtures — {} synth, {:?} carve-outs, {} raw-HTML, {} violations",
        total_imgs,
        fixture_dirs.len(),
        synth_imgs,
        carveout_counts,
        raw_html_imgs,
        violations.len()
    );

    assert!(
        violations.is_empty(),
        "Bare-img violations — bare <img> tags emitted outside the synthesizer.\n\
         Each tag below escaped the old regex safety net and must be \
         routed through `synthesize_image_html` with the appropriate \
         `ImageContext`, OR added to the carve-out allowlist with documented \
         rationale. DO NOT relax this test to make it pass.\n\n{}",
        violations.join("\n")
    );

    // Sanity: if no imgs at all were inventoried, the test is silently no-op.
    assert!(
        total_imgs > 0,
        "img contract test inventoried 0 <img> tags across {} fixtures — \
         the test is silently no-op, fixtures regressed, or the walker is broken",
        fixture_dirs.len()
    );
}

/// Extract `title=` attribute value from a tag, if present.
fn title_attr(tag: &str) -> Option<&str> {
    let start = tag.find(r#"title=""#)? + 7;
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Guards against revival of the retired `moss:` title channel.
///
/// The serializer was deleted that wrote `moss:kind=…`
/// titles onto `<img>` output; titles are now carried in-process via
/// `TitleParams` and never re-stringified. This test walks every rendered
/// `<img>` in every fixture's `expected/` directory and fails if any tag
/// has a `title="moss:…"` attribute.
///
/// Why it matters: the `moss:` title channel was a hack for cross-pipeline
/// communication that leaked into final HTML. Reviving it — accidentally or
/// otherwise — would re-introduce a brittle stringly-typed channel that
/// fights the typed `TitleParams` design and surfaces internal state to
/// site readers. If this test fires, locate the emitter and route the
/// information through `TitleParams` instead. **Do NOT relax this test.**
#[test]
fn no_moss_prefix_titles_in_rendered_html() {
    let root = repo_root();
    let mut violations: Vec<String> = Vec::new();
    let mut total_imgs = 0usize;
    let mut imgs_with_title = 0usize;

    let fixture_dirs = fixture_sites();

    for fixture in &fixture_dirs {
        let expected = fixture.join("expected");
        if !expected.exists() {
            continue;
        }
        for html_file in html_files(&expected) {
            let Ok(html) = fs::read_to_string(&html_file) else { continue };
            for img in find_img_tags(&html_file, &html) {
                total_imgs += 1;
                let Some(title) = title_attr(&img.tag) else { continue };
                imgs_with_title += 1;
                if title.starts_with("moss:") {
                    let rel = img
                        .file
                        .strip_prefix(&root)
                        .unwrap_or(&img.file)
                        .to_path_buf();
                    violations.push(format!(
                        "  {} (offset {}): title={:?} — tag: {}",
                        rel.display(),
                        img.offset,
                        title,
                        img.tag
                    ));
                }
            }
        }
    }

    eprintln!(
        "moss: title guard: scanned {} <img> tags across {} fixtures — \
         {} carried title=, {} violations",
        total_imgs,
        fixture_dirs.len(),
        imgs_with_title,
        violations.len()
    );

    assert!(
        violations.is_empty(),
        "Bare-img violations — rendered <img> tags carry `title=\"moss:…\"`.\n\
         The `moss:` title channel was retired. \
         Titles flow in-process via `TitleParams`; nothing should serialize \
         `moss:kind=…` onto output HTML. Locate the emitter and route the \
         information through `TitleParams` instead. DO NOT relax this test.\n\n{}",
        violations.join("\n")
    );

    // Sanity: ensure we actually walked rendered HTML (mirrors the primary
    // test's no-op guard). The `imgs_with_title` count is allowed to be 0
    // (no fixture currently uses markdown titles on images), but we want
    // the walker itself to have seen <img> tags.
    assert!(
        total_imgs > 0,
        "moss: title guard inventoried 0 <img> tags across {} fixtures — \
         the test is silently no-op, fixtures regressed, or the walker is broken",
        fixture_dirs.len()
    );
}

// `all_parser_new_ext_sites_enable_wikilinks` and
// `shared_parser_options_grants_wikilinks` are deleted here: `crates/moss-desktop/src`
// constructs no `Parser::new_ext(` walker of its own (all pulldown-cmark
// parsing now lives in moss-core/moss-build), so once the open/ roots are
// dropped this scan has no desktop subject and no honest non-zero floor to
// assert. moss-core's and moss-build's own copies
// (crates/{moss-core,moss-build}/tests/img_contract_test.rs) cover both
// tests over their own `src`.
