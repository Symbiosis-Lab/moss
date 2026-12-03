//! Instant preview media — publish/deploy parity BY CONSTRUCTION.
//!
//! The instant-sharp-preview design keeps the image/video synthesizers 100%
//! MODE-INDEPENDENT: the on-disk HTML is ALWAYS publish-shape
//! (`<picture><source webp>` + inner `<img>` + LQIP blur-up), in every build
//! mode. Instant sharp preview is achieved ONLY in the preview SERVER (a
//! source passthrough that serves the full original for a not-yet-encoded
//! variant URL), which never touches the on-disk bytes.
//!
//! These integration tests lock six invariants:
//!
//! 1. `on_disk_image_markup_structurally_identical_across_build_modes` — the
//!    emitted `<picture><source webp><img>` SKELETON for a raster image is
//!    identical whether the build started a preview server (`auto_serve = true`)
//!    or not (`auto_serve = false`). A design that gated the *synthesizer*
//!    markup on `start_server` would fail this.
//!
//!    The one mode difference in the EMITTED bytes is the OPTIONAL LQIP
//!    placeholder `style="background-image:url(<lqip>);…"` on the inner `<img>`,
//!    and it is a COLD-BUILD ARTEFACT, not a mode guarantee. Preview mode defers
//!    colour/LQIP computation at scan (`scan.rs` `defer_this_image`) for an
//!    instant first paint, so a preview build that has never encoded this image
//!    emits no blur-up. But `convert_single_image` then enriches the SAME cached
//!    stat entry with the real LQIP, so the SECOND preview build of the same
//!    image — and every one after it — emits the style just like a publish build
//!    does. Both halves are pinned below, cold AND warm.
//!
//!    This is why the preview's blur-up suppression cannot live at render time:
//!    there is one pipeline, and the generation the preview serves is the
//!    generation a publish uploads. It lives in the preview server's response
//!    path instead (`preview::asset_rewriter::strip_inline_lqip`), so the bytes
//!    on disk keep the LQIP for the deploy and the author never sees one. The
//!    test normalizes the style attribute out before comparing structure.
//!
//! 2. `publish_build_emits_picture_and_webp_present_in_generation` — a publish
//!    build (`build_sync(dir, false)`) emits `<picture><source ... .webp>` AND
//!    the referenced `.webp` exists under the sealed `current/` generation
//!    (a chosen `<source>` never 404s, and deploy parity by construction: the seal awaits the background
//!    encode-drain barrier before sealing).
//!
//! Responsive-ladder rungs extend the same guarantees to `*.wNNN.webp`
//! rung URLs. These tests drive the REAL registration path — the production
//! `generate_blocking_content` with a live `AssetRegistry` in
//! `BuildServices.assets` (the same wiring `pipeline::run` gives a GUI build) —
//! and stop BEFORE the background encode worker runs, which leaves the registry
//! in the exact registered-but-unencoded state the preview server must never
//! 404 from. No rung is ever hand-registered here: deleting the rung
//! registration block from `build/render/blocking.rs` makes these tests fail.
//!
//! 3. `blocking_build_registers_every_emitted_rung_url` — every `*.wNNN.webp`
//!    srcset candidate emitted for a >800px raster is registered Pending with a
//!    source passthrough (the wiring pin).
//! 4. `registered_unencoded_rung_url_returns_retryable_fallback` — a Pending rung
//!    URL whose encode has not landed is intercepted by the preview server's
//!    residual `handle_asset_request` with a retryable 503 when the original
//!    cannot be served, never a successful substitute image or ServeDir 404.
//! 5. `vault_file_named_like_rung_wins_collision` — a REAL vault file literally
//!    named like a rung (`photo.w800.webp` beside `photo.jpg`) suppresses the
//!    rung's registration (the user's bytes win via source passthrough), while
//!    sibling rungs (`photo.w1600.webp`) register normally.
//! 6. `second_build_relands_rung_files_from_cache` — warm-rung path: a rebuild
//!    with unchanged images must re-land byte-identical rung files in the new
//!    sealed generation (from the transform cache or a deterministic
//!    re-encode — byte-equality doesn't prove provenance).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use moss::build::degrade;
use moss::build::manifest::{PendingManifest, SealedManifest};
use moss::build::render::{generate_blocking_content, SiteConfig};
use moss::preview::server::placeholder::handle_asset_request;
use moss::types::assets::{AssetRegistry, AssetState};
use moss::types::content::SiteHashes;
use moss::types::services::BuildServices;
use moss_build::moss_paths::MossPaths;

fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/instant_preview_media_parity")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// A minimal, valid, non-animated 8×8 RGB PNG (raster original → `<picture>` +
/// webp variant). Enough for `has_image_magic` + a dimension read + a real
/// webp encode (CRCs are valid, unlike a hand-crafted 1×1).
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x02, 0x00, 0x00, 0x00, 0x4b, 0x6d, 0x29,
    0xdc, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8, 0xcf, 0xc0, 0x80,
    0x15, 0x31, 0x0c, 0x2d, 0x09, 0x00, 0x28, 0xff, 0x3f, 0xc1, 0xce, 0x77, 0xc8, 0x4f, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Write a minimal single-page site that embeds a raster PNG in the body.
fn write_image_site(dir: &Path) {
    fs::write(dir.join("hero.png"), TINY_PNG).expect("write hero.png");
    fs::write(
        dir.join("index.md"),
        b"---\ntitle: Home\ndate: 2026-01-01\n---\n\nA photo:\n\n![a hero](hero.png)\n",
    )
    .expect("write index.md");
}

/// Extract the `<picture>...</picture>` block from an HTML string (the region
/// the mode-independence guard compares). Falls back to the first `<img ...>`
/// tag when there is no `<picture>` wrap.
fn picture_region(html: &str) -> String {
    if let Some(start) = html.find("<picture") {
        if let Some(end_rel) = html[start..].find("</picture>") {
            return html[start..start + end_rel + "</picture>".len()].to_string();
        }
    }
    // Fallback: first <img ...>
    if let Some(start) = html.find("<img") {
        if let Some(end_rel) = html[start..].find('>') {
            return html[start..start + end_rel + 1].to_string();
        }
    }
    String::new()
}

/// Remove the OPTIONAL deferred-LQIP / dominant-color placeholder style from an
/// `<img>` region. Preview mode defers LQIP computation (instant first paint),
/// so this attribute is present only in publish mode. Everything else in the
/// `<picture>`/`<img>` skeleton is synthesizer-emitted and mode-independent.
fn strip_placeholder_style(region: &str) -> String {
    let mut out = String::with_capacity(region.len());
    let mut rest = region;
    while let Some(idx) = rest.find(" style=\"background-") {
        out.push_str(&rest[..idx]);
        // Skip to the closing quote of the style attribute value.
        let after = &rest[idx + " style=\"".len()..];
        if let Some(q) = after.find('"') {
            rest = &after[q + 1..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn on_disk_image_markup_structurally_identical_across_build_modes() {
    // Build the SAME site twice into separate temp dirs — once with the preview
    // server on, once off — and assert the emitted `<picture>`/`<img>` SKELETON
    // is identical once the optional deferred-LQIP placeholder style is
    // normalized out. The synthesizer carries no preview/publish branch, so the
    // structural markup must not depend on `start_server`.
    let served = repo_local_temp("served");
    let headless = repo_local_temp("headless");
    write_image_site(served.path());
    write_image_site(headless.path());

    let r_served = moss::build_sync(&served.path().to_string_lossy(), true);
    assert!(r_served.is_ok(), "auto_serve build_sync should succeed: {:?}", r_served);
    let r_headless = moss::build_sync(&headless.path().to_string_lossy(), false);
    assert!(r_headless.is_ok(), "headless build_sync should succeed: {:?}", r_headless);

    let html_served = fs::read_to_string(
        MossPaths::new(&served.path()).current_ptr().join("index.html"),
    )
    .expect("read served index.html");
    let html_headless = fs::read_to_string(
        MossPaths::new(&headless.path()).current_ptr().join("index.html"),
    )
    .expect("read headless index.html");

    let region_served = picture_region(&html_served);
    let region_headless = picture_region(&html_headless);

    assert!(
        !region_served.is_empty(),
        "served build must emit a <picture>/<img> region; html:\n{}",
        &html_served[..html_served.len().min(2000)]
    );

    // Skeleton (everything but the optional deferred-LQIP placeholder style)
    // MUST be byte-identical across modes — locks "no start_server-gated
    // synthesizer markup".
    assert_eq!(
        strip_placeholder_style(&region_served),
        strip_placeholder_style(&region_headless),
        "on-disk <picture>/<img> SKELETON must be identical across build modes\n\
         served:   {region_served}\n headless: {region_headless}"
    );

    // Both modes must be publish-shape (<picture><source webp>) regardless.
    for (label, region) in [("served", &region_served), ("headless", &region_headless)] {
        assert!(
            region.contains("<picture")
                && region.contains("type=\"image/webp\"")
                && region.contains(".webp"),
            "{label} on-disk markup must be publish-shape (<picture><source webp>); got:\n{region}"
        );
    }

    // The LQIP placeholder style, COLD. Preview defers colour/LQIP at scan, so a
    // first-ever build of this image emits no blur-up; publish bakes one in.
    assert!(
        !region_served.contains("background-image:url(data:image/jpeg"),
        "a COLD preview build defers LQIP → no baked blur-up style; got:\n{region_served}"
    );
    assert!(
        region_headless.contains("background-image:url(data:image/jpeg"),
        "publish build bakes the LQIP blur-up placeholder; got:\n{region_headless}"
    );

    // ...and WARM, which is the state every build after the first is in, and the
    // only state an author is ever looking at. `convert_single_image` enriched
    // the cached stat entry with the real LQIP during the build above, so this
    // one emits the style. Asserting it is what stops this file from certifying
    // "preview never bakes an LQIP" — a claim that was false from build 2 on and
    // that a cold-only test cannot see.
    let r_warm = moss::build_sync(&served.path().to_string_lossy(), true);
    assert!(r_warm.is_ok(), "second auto_serve build_sync should succeed: {:?}", r_warm);
    let warm_html = std::fs::read_to_string(MossPaths::new(&served.path()).current_ptr().join("index.html"))
        .expect("warm preview build should have emitted index.html");
    let region_warm = picture_region(&warm_html);
    assert!(
        region_warm.contains("background-image:url(data:image/jpeg"),
        "a WARM preview build DOES bake the LQIP into the emitted HTML — that is \
         why it is stripped at serve time, not at render time; got:\n{region_warm}"
    );

    // And that is exactly what the preview server takes back off, so the author
    // is never shown a blur that resembles their own photo. The strip itself is
    // unit-tested in `preview::asset_rewriter`; this pins the two ends together —
    // the bytes this build really emitted are bytes that strip clean.
    assert!(
        !moss::preview::asset_rewriter::strip_inline_lqip(&region_warm)
            .contains("background-image"),
        "the serve-time strip must clear the real emitted markup; got:\n{region_warm}"
    );
}

#[test]
fn publish_build_emits_picture_and_webp_present_in_generation() {
    // A publish build seals a generation only AFTER draining the background
    // encode workers, so the sealed `current/` always contains the referenced
    // `.webp`. So a chosen <source> never 404s, by construction —
    // there is no defer/preview render that could seal a bare <img>.
    let tmp = repo_local_temp("publish_webp_present");
    let dir = tmp.path();
    write_image_site(dir);

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync should succeed: {:?}", result);

    let current = MossPaths::new(&dir).current_ptr();
    let html = fs::read_to_string(current.join("index.html")).expect("read index.html");

    // 1. The article HTML carries the publish-shape <picture><source webp>.
    assert!(
        html.contains("<picture") && html.contains("<source"),
        "publish HTML must contain <picture><source ...>; html:\n{}",
        &html[..html.len().min(2000)]
    );

    // 2. Locate the referenced .webp URL and assert the file exists on disk in
    //    the sealed generation (the seal awaited the background encode drain).
    let webp_url = extract_first_webp_url(&html)
        .unwrap_or_else(|| panic!("no .webp URL found in publish HTML:\n{}", &html[..html.len().min(2000)]));
    // Normalize to a path relative to the served root (strip leading `/`,
    // `./`, and any `../` prefixes — the page is at the site root here).
    let rel = webp_url
        .trim_start_matches('/')
        .trim_start_matches("./")
        .replace("../", "");
    let webp_path = current.join(&rel);
    assert!(
        webp_path.exists(),
        "referenced webp must exist in the sealed generation.\n\
         webp url: {webp_url}\n rel: {rel}\n resolved: {}\n current dir listing:\n{}",
        webp_path.display(),
        list_dir_recursive(&current),
    );
}

/// Pull the first `.webp` URL out of a `srcset="..."` or `src="..."` attribute.
fn extract_first_webp_url(html: &str) -> Option<String> {
    for attr in ["srcset=\"", "src=\""] {
        let mut search_from = 0;
        while let Some(rel) = html[search_from..].find(attr) {
            let val_start = search_from + rel + attr.len();
            if let Some(end_rel) = html[val_start..].find('"') {
                let val = &html[val_start..val_start + end_rel];
                // srcset may carry a descriptor ("x.webp 2x"); take the URL token.
                let url = val.split_whitespace().next().unwrap_or(val);
                if url.to_ascii_lowercase().ends_with(".webp") {
                    return Some(url.to_string());
                }
                search_from = val_start + end_rel;
            } else {
                break;
            }
        }
    }
    None
}

fn list_dir_recursive(dir: &Path) -> String {
    let mut out = String::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            out.push_str(&format!("  {}\n", p.display()));
            if p.is_dir() {
                out.push_str(&list_dir_recursive(&p));
            }
        }
    }
    out
}

// ═══════════════════════════════════════════════════════════════════════════
// Responsive-ladder rung parity
// ═══════════════════════════════════════════════════════════════════════════

/// Write a single-page site embedding a 2000×1500 raster (`image_name` picks
/// the extension: png or jpg). 2000px wide → `deployed_width` = 2000 (long
/// edge ≤ DEPLOY_MAX_EDGE 2400) → every ladder rung (800, 1200, 1600) exists below
/// the base. Solid color keeps the encode fast and the file tiny.
fn write_wide_image_site(dir: &Path, image_name: &str) {
    let img = image::RgbImage::from_pixel(2000, 1500, image::Rgb([90, 120, 160]));
    img.save(dir.join(image_name))
        .expect("write wide raster fixture");
    fs::write(
        dir.join("index.md"),
        format!("---\ntitle: Home\ndate: 2026-01-01\n---\n\nA photo:\n\n![a wide photo]({image_name})\n"),
    )
    .expect("write index.md");
}

/// The blocking phase of a real build, with a live `AssetRegistry` wired into
/// `BuildServices.assets` — the SAME production entry point `pipeline::run`
/// calls (pipeline.rs), with the same wiring a GUI build gets from Tauri
/// managed state. `build_sync` cannot serve as the harness here: headless
/// `BuildServices` carries `assets: None` (no test observed registrations
/// before this), and by the time `build_sync` returns, the background encode
/// worker has already drained and re-inserted every rung key via `set_ready`
/// — destroying the registered-but-UNENCODED window these tests pin. Stopping
/// after `generate_blocking_content` preserves that window for real: nothing
/// but the registration loop in blocking.rs has touched the registry.
struct BlockingBuild {
    registry: Arc<AssetRegistry>,
    staging: PathBuf,
    html: String,
    /// Sealed straight off the blocking-phase `PendingManifest` — lets a
    /// caller drive `degrade::apply_to_staging` without
    /// re-running the registration setup above.
    sealed: SealedManifest,
}

fn run_real_blocking_build(dir: &Path) -> BlockingBuild {
    let registry = Arc::new(AssetRegistry::new());
    let mut services = BuildServices::headless();
    services.assets = Some(registry.clone());

    let structure = moss::scan_folder(&dir.to_string_lossy()).expect("scan_folder should succeed");
    let staging = MossPaths::new(&dir).staging_dir();
    fs::create_dir_all(&staging).expect("create staging dir");
    let mut pending = PendingManifest::for_build(SiteHashes::default(), moss::build::cloud_ledger::InputEvidence::new(dir));
    generate_blocking_content(
        &moss::vault::paths::VaultRoot::resolve(dir),
        &structure,
        &staging,
        Some(&services),
        None,
        true,
        SiteConfig::default(),
        &mut pending,
    )
    .expect("generate_blocking_content should succeed");

    let html = fs::read_to_string(staging.join("index.html")).expect("read staging index.html");
    let sealed = pending.seal();
    BlockingBuild {
        registry,
        staging,
        html,
        sealed,
    }
}

/// `<stem>.w<digits>.webp` — the reserved rung URL shape.
fn is_rung_url(url: &str) -> bool {
    let Some(stem) = url.strip_suffix(".webp") else {
        return false;
    };
    let Some((_, w)) = stem.rsplit_once(".w") else {
        return false;
    };
    !w.is_empty() && w.chars().all(|c| c.is_ascii_digit())
}

/// Every rung URL appearing as a srcset candidate anywhere in `html`,
/// normalized to the bare registry-key form (no `./` or `/` prefix),
/// sorted + deduped.
fn extract_rung_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(rel) = html[search..].find("srcset=\"") {
        let start = search + rel + "srcset=\"".len();
        let Some(end) = html[start..].find('"') else {
            break;
        };
        for cand in html[start..start + end].split(',') {
            let url = cand.trim().split_whitespace().next().unwrap_or("");
            let bare = url.trim_start_matches("./").trim_start_matches('/');
            if is_rung_url(bare) {
                out.push(bare.to_string());
            }
        }
        search = start + end;
    }
    out.sort();
    out.dedup();
    out
}

/// Wiring pin: the rung URLs the synthesizer emits for a
/// >800px raster must be registered — Pending, with a source passthrough — by
/// the REAL registration loop in `generate_blocking_content`. Deleting the
/// rung-registration block from blocking.rs makes this fail (verified by
/// mutation check): nothing else touches the registry before the
/// background worker, and the worker never runs here.
#[test]
fn blocking_build_registers_every_emitted_rung_url() {
    let tmp = repo_local_temp("rung_registration");
    write_wide_image_site(tmp.path(), "hero.png");
    let b = run_real_blocking_build(tmp.path());

    let rungs = extract_rung_urls(&b.html);
    assert_eq!(
        rungs,
        vec!["hero.w1200.webp".to_string(), "hero.w1600.webp".to_string(), "hero.w800.webp".to_string()],
        "2000px-wide raster must emit exactly the 800, 1200 and 1600 rungs; html:\n{}",
        picture_region(&b.html)
    );

    for url in &rungs {
        assert!(
            b.registry.is_registered(url),
            "emitted rung srcset candidate {url} must be registered (never \
             emit a <source> candidate for an unregistered variant)"
        );
        assert!(
            matches!(b.registry.get(url), Some(AssetState::Pending(_))),
            "rung {url} must be Pending before the encode worker runs; got {:?}",
            b.registry.get(url)
        );
        let src = b.registry.source_passthrough(url).unwrap_or_else(|| {
            panic!("rung {url} must have a source passthrough (sharp first paint)")
        });
        assert!(
            src.is_file() && src.ends_with("hero.png"),
            "rung {url} passthrough must point at the readable original; got {}",
            src.display()
        );
    }
}

/// A promised rung uses its original through the router. If that original
/// cannot be served, the residual handler must leave image loading retryable
/// instead of claiming that an empty substitute successfully loaded.
#[test]
fn registered_unencoded_rung_url_returns_retryable_fallback() {
    let tmp = repo_local_temp("rung_pending_serving");
    write_wide_image_site(tmp.path(), "hero.png");
    let b = run_real_blocking_build(tmp.path());

    let url = "hero.w800.webp";
    assert!(
        !b.staging.join(url).exists(),
        "precondition: the rung encode must not have landed (blocking phase only)"
    );
    assert!(
        b.registry.is_registered(url),
        "precondition: the real registration path must have promised {url}"
    );

    // Residual placeholder path: what the preview server does when the
    // passthrough hand-off is unavailable. `None` would fall through to
    // ServeDir and 404; a successful substitute would suppress recovery.
    let resp = handle_asset_request(&format!("/{url}"), &b.registry, &b.staging)
        .expect("registered Pending rung must be intercepted, never fall through to a ServeDir 404");
    assert_eq!(resp.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(resp.headers().get("retry-after").unwrap(), "2");
    assert!(!resp.headers().contains_key("content-type"), "pending image must not claim substitute image bytes");

    // Primary sharp path: the router serves the FULL ORIGINAL via the
    // registered passthrough before the placeholder is consulted. The hand-off
    // contract is a pre-registered absolute path to a readable source.
    let src = b
        .registry
        .source_passthrough(url)
        .expect("Pending rung must carry a source passthrough for the sharp first paint");
    assert!(
        src.is_file(),
        "passthrough source for {url} must be a readable file; got {}",
        src.display()
    );
}

/// Collision guard: a REAL vault file literally named
/// like a rung must win. The collided rung URL is NOT registered (no promise
/// — the deploy serves the user's actual file), its passthrough points at the
/// USER'S bytes for the deferred window, and sibling rungs register normally.
#[test]
fn vault_file_named_like_rung_wins_collision() {
    let tmp = repo_local_temp("rung_collision");
    write_wide_image_site(tmp.path(), "photo.jpg");
    // Generate a valid tiny WebP rather than copying a placeholder byte stub.
    let collision = tmp.path().join("photo.w800.webp");
    image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]))
        .save(&collision).expect("write colliding vault file");
    let collision_bytes = fs::read(&collision).unwrap();
    let b = run_real_blocking_build(tmp.path());

    // The user's file suppresses the rung promise…
    assert!(
        !b.registry.is_registered("photo.w800.webp"),
        "a vault file named like a rung must suppress that rung's registration \
         (never clobber user content)"
    );
    // …so the placeholder path must NOT fabricate a stub over the user's URL.
    assert!(
        handle_asset_request("/photo.w800.webp", &b.registry, &b.staging).is_none(),
        "collided rung URL must fall through to ServeDir (the user's real file), \
         not serve a generated placeholder"
    );
    // Deferred-window guard: until asset copy lands the user's file in
    // staging, the preview serves it via source passthrough — the USER'S
    // bytes, not the >800px original the rung would have been derived from.
    let src = b
        .registry
        .source_passthrough("photo.w800.webp")
        .expect("collided rung must passthrough to the user's own file");
    assert_eq!(
        src.file_name().and_then(|n| n.to_str()),
        Some("photo.w800.webp"),
        "passthrough must point at the USER'S file, not the rung's source raster; got {}",
        src.display()
    );
    assert_eq!(
        fs::read(&src).expect("read passthrough source"),
        collision_bytes,
        "passthrough must serve the user's actual bytes"
    );

    // The sibling rung is unaffected: registered Pending with a passthrough
    // to the >800px original.
    assert!(
        matches!(
            b.registry.get("photo.w1600.webp"),
            Some(AssetState::Pending(_))
        ),
        "non-colliding sibling rung must register normally; got {:?}",
        b.registry.get("photo.w1600.webp")
    );

    // Render-side emission is NOT suppressed (deterministic-agreement: render
    // cannot see collisions) — the emitted candidate stays live because the
    // deploy serves the user's actual file at that URL.
    let rungs = extract_rung_urls(&b.html);
    assert!(
        rungs.contains(&"photo.w800.webp".to_string()),
        "srcset must still emit the collided rung URL (served by the user's file); got {rungs:?}"
    );
}

/// Warm-rung path: rung files must land in the sealed generation on the FIRST
/// build (the rung mirror of `publish_build_emits_picture_and_webp_present_in_
/// generation`) AND re-land byte-identical in the NEW generation a
/// content-only rebuild seals — from the transform cache or an equivalent
/// deterministic re-encode (byte-equality can't distinguish the two; the
/// invariant pinned here is presence + identical bytes, not provenance). A
/// warm path that forgot to re-link rungs would seal a deploy whose
/// `<source>` candidates 404.
#[test]
fn second_build_relands_rung_files_from_cache() {
    let tmp = repo_local_temp("warm_rungs");
    write_wide_image_site(tmp.path(), "hero.png");
    let dir = tmp.path().to_string_lossy().to_string();

    let r1 = moss::build_sync(&dir, false);
    assert!(r1.is_ok(), "first build_sync should succeed: {r1:?}");
    let current = MossPaths::new(tmp.path()).current_ptr();
    let w800 = current.join("hero.w800.webp");
    let w1600 = current.join("hero.w1600.webp");
    assert!(
        w800.exists() && w1600.exists(),
        "first build must land BOTH rung files in the sealed generation \
         (by construction); current listing:\n{}",
        list_dir_recursive(&current)
    );
    let first_w800 = fs::read(&w800).expect("read first-build w800 rung");

    // Touch content only — images unchanged → the image worker takes the
    // warm (cache) path, and the rebuild seals a NEW generation.
    let mut md = fs::read_to_string(tmp.path().join("index.md")).expect("read index.md");
    md.push_str("\nSecond paragraph.\n");
    fs::write(tmp.path().join("index.md"), md).expect("touch index.md");

    let r2 = moss::build_sync(&dir, false);
    assert!(r2.is_ok(), "second build_sync should succeed: {r2:?}");
    let html =
        fs::read_to_string(current.join("index.html")).expect("read second-build index.html");
    assert!(
        html.contains("Second paragraph"),
        "second build must have sealed a fresh generation with the new content"
    );
    assert!(
        w800.exists() && w1600.exists(),
        "warm rebuild must re-land rung files in the new sealed generation; current listing:\n{}",
        list_dir_recursive(&current)
    );
    assert_eq!(
        fs::read(&w800).expect("read second-build w800 rung"),
        first_w800,
        "warm-rebuild rung must byte-match the first encode (cache relink or deterministic re-encode)"
    );
}

/// Honest degradation: reproduces a real wide-raster
/// failure shape end-to-end. A real blocking build emits
/// `<picture><source srcset=...>` for a wide raster (base + both ladder
/// rungs all get registered Pending); every one of those keys is then forced
/// `Failed` — exactly what `media/image.rs`'s error arm leaves behind when
/// the base webp encode fails outright (it fails the base AND every
/// registered rung together, never a partial subset). `degrade::apply_to_staging`
/// must then rewrite the sealed staging HTML so the dead `<source>` is
/// dropped and the plain `<img>` (a straight file copy, never
/// registry-tracked) survives.
#[test]
fn sealed_html_drops_source_when_background_encode_terminally_fails() {
    let tmp = repo_local_temp("degrade_terminal_failure");
    write_wide_image_site(tmp.path(), "photo.jpg");
    let mut b = run_real_blocking_build(tmp.path());

    assert!(
        b.html.contains("<source"),
        "sanity: picture/source must be present pre-degrade: {}",
        b.html
    );

    let pending_keys = b.registry.pending_keys();
    assert!(
        !pending_keys.is_empty(),
        "blocking phase must have registered photo.jpg's variants"
    );
    for key in &pending_keys {
        b.registry.set_failed(key.clone(), moss::types::assets::Failure::encode("forced failure for test"));
    }

    degrade::apply_to_staging(&b.staging, &mut b.sealed, &b.registry.failed_keys());

    let html_after =
        fs::read_to_string(b.staging.join("index.html")).expect("read post-degrade index.html");
    assert!(
        !html_after.contains("<source"),
        "every failed source must be dropped: {html_after}"
    );
    assert!(
        html_after.contains("photo.jpg"),
        "the original <img> must survive: {html_after}"
    );
}
