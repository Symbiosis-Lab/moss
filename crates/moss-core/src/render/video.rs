//! Video embed synthesizer.
//!
//! Receives a [`TitleParams`] (already parsed from the wikilink pothole), the
//! source URL, and an [`AssetSnapshot`]. Emits final `<video>` HTML at the
//! typed-data boundary, including every placeholder attribute.
//!
//! # Authoritative byte shape
//!
//! ```html
//! <video class="moss-embed moss-embed-video" src="URL.mp4"
//!        data-placeholder-src="URL.original" poster="URL.thumb.jpg"
//!        data-thumb-src="URL.thumb.jpg" controls playsinline preload="metadata"
//!        { width="W"}?{ height="H"}?></video>
//! ```
//!
//! - Single `src=` attribute on `<video>` (no nested `<source>` child) —
//!   load-bearing for the `add_video_placeholder_attributes` regex pass,
//!   whose skip guard triggers on `data-placeholder-src`, making the
//!   post-pass a no-op for synthesizer-emitted videos.
//! - `controls playsinline preload="metadata"` emitted on the **default**
//!   branch. `playsinline` keeps playback in the page on iOS instead of
//!   handing the video to the fullscreen AVKit player; both branches carry
//!   it, so the attribute is not what distinguishes them. The ambient loop
//!   branch (`![[clip.mp4|loop]]`) instead emits
//!   `muted loop playsinline preload="none"` with no `controls` and no
//!   `autoplay`, and adds `data-loop` for JS/CSS targeting: the site script
//!   plays it while it is on screen. A hero's film keeps
//!   `autoplay ... preload="metadata"`. See `AMBIENT_PLAYBACK_ATTRS`.
//! - Width/height priority: (1) `TitleParams` `|WxH` sizing alias wins
//!   when present (with units like `640px`). (2) `AssetSnapshot.dimensions`
//!   lookup as fallback, emitted unitless (e.g. `width="1920"`). (3) Both
//!   attributes omitted when the snapshot dims are `(0, 0)` — that is the
//!   sentinel for "unknown," NOT a real dimension. Both omitted when no
//!   entry is in the snapshot.
//! - `data-placeholder-src` is the ORIGINAL src (e.g. `clip.mov`). The
//!   iframe-bridge swaps `src` to the `.mp4` payload once the transcode
//!   completes (moss-build's iframe bridge).
//! - `poster` and `data-thumb-src` both reference `to_thumb(original_src)`.
//!   The iframe-bridge listens for `moss-asset-ready` and swaps `poster`
//!   in when the thumbnail lands.
//! - A hero's video (the ambient loop, a rotation's video slide, every slide of
//!   a sequence) swaps `poster` alone for `to_poster(original_src)`, the same
//!   frame at the video's own size, once the build has that file; until then
//!   it keeps the thumbnail. `data-thumb-src` is unchanged.
//!
//! # `.mov` → `.mp4` source-extension swap
//!
//! moss converts `.mov` source files to `.mp4` during build, so a raw
//! `.mov` reference in the rendered HTML would 404. The synthesizer is the
//! single source of truth for the URL that ends up in `<video src=>`.
//!
//! # Multi-source HLS form
//!
//! This synthesizer emits `<video><source>…</video>` when — and only when —
//! the snapshot says an HLS ladder is registered for the source. There is
//! deliberately no second emitter: `synthesize_image_html` already owns both the bare `<img>` and the
//! multi-source `<picture>` form and picks between them on the same snapshot,
//! and a second video emitter would mean two owners of `poster`, the sizing
//! rules, the ambient-loop branch and the `.mov` swap — four things that have
//! to agree and that nothing would force to.
//!
//! The two forms are exclusive by HTML's own rule: a `<video>` carrying `src`
//! ignores its `<source>` children, so the ladder form drops `src` entirely.
//! That is what makes the snapshot flag load-bearing rather than cosmetic.
//!
//! Consequences, both intended:
//!
//! - The surviving `add_video_placeholder_attributes` regex requires `src="…"`
//!   on `<video>` and so no-ops on the ladder form. It was already a no-op for
//!   synthesizer-emitted videos — its skip guard triggers on
//!   `data-placeholder-src`, which this emits on both branches — so nothing is
//!   lost that was being used.
//! - The iframe-bridge's transcode-pending hydration swaps `src`, and the
//!   ladder form has no `src` to swap. So the ladder form is emitted only once
//!   the ladder is already **built and registered** — never merely planned.
//!   moss renders HTML before the video worker runs, so a render that precedes
//!   the encode ships the single-src form with live hydration, and the ladder
//!   appears in the render that follows it: the watch loop's re-render when
//!   the media settles, or, for `moss build` and `moss publish`, the second pass
//!   the build runs itself before it exits. That ordering is also what keeps
//!   the never-404 rule. A `<video>` does advance past a failed
//!   `<source>` (that is what the MP4 last-resort below relies on), but only
//!   before `readyState` reaches HAVE_METADATA; after that the resource is
//!   chosen for good, and a 404 inside a chosen ladder plays nothing. So a
//!   `.m3u8` URL is only offered when its bytes exist.
//!
//! The progressive MP4 is always the last `<source>`, so a browser that
//! understands neither HLS natively nor hls.js still plays the video.

use crate::asset_paths::{to_hls_master, to_mp4, to_poster, to_thumb};
use crate::asset_snapshot::AssetSnapshot;
use crate::media::Placement;
use crate::render::placement::placement_attrs;
use crate::resolve::embed_renderer::html_escape_attr;
use crate::resolve::title_params::TitleParams;
use std::path::PathBuf;

/// Core playback attributes shared by the ambient loop branch and cover.rs.
///
/// The loop branch prepends `autoplay` to this. cover.rs intentionally omits
/// `autoplay` (covers are hover-played, not auto) — if cover.rs can't import
/// this const directly, keep its literal with:
/// `// keep in sync with render::video::AMBIENT_PLAYBACK_ATTRS (covers omit autoplay)`
pub const AMBIENT_PLAYBACK_ATTRS: &str = r#"muted loop playsinline preload="metadata""#;

/// The master playlist's type. Apple's `application/vnd.apple.mpegurl` rather
/// than the `application/x-mpegURL` seen in older examples: Safari accepts both
/// and the former is the registered one.
const HLS_MIME: &str = "application/vnd.apple.mpegurl";

/// Synthesize video embed HTML for `Tag::Link` with `moss:kind=video` title.
///
/// Owns the `.mov` → `.mp4` source-extension swap at the typed-data
/// boundary (moved from `placeholder.rs` per the unified-emission
/// migration). Emits the full attribute set the surviving regex pass
/// would have injected — `data-placeholder-src`, `poster`,
/// `data-thumb-src`, and snapshot-derived `width`/`height` — so the
/// post-pass becomes a no-op for synthesizer-emitted videos. See module
/// docs for the authoritative byte-shape contract.
pub fn synthesize_video_html(
    params: &TitleParams,
    placement: &Placement,
    src: &str,
    assets: &AssetSnapshot,
) -> String {
    video_embed(params, placement, src, assets, None, false)
}

/// Synthesize a hero's looping background video: the ambient loop of
/// `![[clip.mp4|loop]]`, with the hero's poster (see [`video_embed`]).
///
/// Its own entry point rather than a flag the caller sets on
/// [`synthesize_video_html`]: an inline loop in an article is the same markup
/// and must keep the 800-pixel thumbnail, so only a hero call site says "hero".
pub fn synthesize_hero_video_html(
    placement: &Placement,
    src: &str,
    assets: &AssetSnapshot,
) -> String {
    let mut params = TitleParams::default();
    params.params.insert("loop".to_string(), "1".to_string());
    video_embed(&params, placement, src, assets, None, true)
}

/// Synthesize one slide of an all-video hero sequence.
///
/// The slide plays once: no `loop`, no `data-loop`, so `ended` fires and the
/// hero can move on. Only the first slide autoplays; the others wait with
/// `preload="none"` until the hero starts them. A progressive ladder adds a
/// 640-wide rung for phones when the source is at least that wide.
pub fn synthesize_sequence_video_html(
    placement: &Placement,
    src: &str,
    assets: &AssetSnapshot,
    first: bool,
) -> String {
    video_embed(&TitleParams::default(), placement, src, assets, Some(first), true)
}

/// The ladder's 640x360-box file as a phone-only `<source>`, or nothing.
///
/// The file's frame follows the source's own shape (a 4:3 clip gets 480x360).
/// Only sequence slides get one, never for a portrait source (its frame in
/// that box is a narrow strip, 202x360 for a 9:16 clip, that a phone would
/// enlarge), and only when that box is a rung below the source's own size: a
/// source close to 640 wide has no such rung, and its full-size file is what
/// a phone would get anyway. The ladder names its rungs by position
/// (`v{i}.m4s`), and the rows below the top are the table's first rows, so
/// the box's index in the table is its file's. A missing file would fall
/// through to the next `<source>`, so a rung the size budget dropped costs
/// nothing but the lighter file.
fn phone_rung_source(src: &str, source_key: &PathBuf, assets: &AssetSnapshot, sequence: bool) -> String {
    if !sequence {
        return String::new();
    }
    let display = match assets.dims(source_key) {
        Some((w, h)) if w >= h => (w, h),
        _ => return String::new(),
    };
    let rungs = crate::asset_paths::video_ladder_rungs(display);
    let below_top = &rungs[..rungs.len() - 1];
    let Some(idx) = below_top.iter().position(|r| r.width == 640) else {
        return String::new();
    };
    let master = crate::asset_paths::to_hls_master(src);
    let Some(dir) = master.strip_suffix(crate::asset_paths::HLS_MASTER_NAME) else {
        return String::new();
    };
    format!(
        r#"<source media="(max-width: 600px)" src="{}" type="video/mp4">"#,
        html_escape_attr(&format!("{dir}v{idx}.m4s"))
    )
}

fn video_embed(
    params: &TitleParams,
    placement: &Placement,
    src: &str,
    assets: &AssetSnapshot,
    sequence: Option<bool>,
    hero: bool,
) -> String {
    let place = placement_attrs(placement);
    let align = place.align_suffix();
    // .mov → .mp4 source-extension swap (idempotent for .mp4 / .webm).
    // The typed-data layer is the single source of truth for the served URL.
    let converted_src = to_mp4(src);

    // The build records what it made for a video under the video's file
    // path, and `src` is a root-relative URL: `/new%20folder.mp4` for
    // `new folder.mp4`. Every lookup below goes by the path; every URL
    // written keeps `src`.
    let source_key = crate::asset_snapshot::variant_key(crate::resolve::fuzzy_path::percent_decode_path(src));

    // Thumbnail path — used for both `poster` (initial frame before
    // transcode lands) and `data-thumb-src` (iframe-bridge swap target
    // when `moss-asset-ready` fires). Mirrors the regex behaviour at
    // `placeholder.rs:444-446`.
    let thumb = to_thumb(src);

    // `poster` is the still shown until the first frame plays. A hero fills the
    // window, so it takes the full-size still when the build has one on disk
    // (`has_poster_for_source`), and the thumbnail otherwise: a URL for a file
    // that is not there would be a broken image under the playing video.
    // `data-thumb-src` stays the thumbnail either way; it is the preview
    // bridge's swap target, not a display choice.
    let poster = if hero && assets.has_poster_for_source(&source_key) {
        to_poster(src)
    } else {
        thumb.clone()
    };

    // Width/height priority:
    //   (1) TitleParams alias (e.g. `|640x360` → `width="640px" height="360px"`)
    //   (2) AssetSnapshot.dimensions lookup (unitless ints)
    //   (3) omit both
    // `(0, 0)` from the snapshot is a sentinel for unknown — omit both
    // when we see it, per the Phase 2E design (the regex emits `width="0"`
    // in that case; the synthesizer corrects that long-standing bug).
    let (width_attr, height_attr) = if let (Some(w), Some(h)) = (params.get("width"), params.get("height")) {
        (
            format!(r#" width="{}""#, html_escape_attr(w)),
            format!(r#" height="{}""#, html_escape_attr(h)),
        )
    } else if let Some(w) = params.get("width") {
        // Width-only alias is unusual but historically supported.
        (
            format!(r#" width="{}""#, html_escape_attr(w)),
            String::new(),
        )
    } else {
        match assets.dims(&source_key) {
            Some((w, h)) if w > 0 && h > 0 => (
                format!(r#" width="{}""#, w),
                format!(r#" height="{}""#, h),
            ),
            _ => (String::new(), String::new()),
        }
    };

    // Ambient loop branch: `![[clip.mp4|loop]]` → autoplay + ambient set,
    // no controls, data-loop JS/CSS hook. Default branch keeps controls.
    let is_loop = params.get("loop").is_some();
    let (playback, data_loop) = match sequence {
        Some(true) => (r#"autoplay muted playsinline preload="metadata""#.to_string(), ""),
        Some(false) => (r#"muted playsinline preload="none""#.to_string(), ""),
        // The hero's film is on screen when the page opens, so it starts at
        // once. A clip in the text is started by the site script when it
        // comes near, and until then (or without the script) is its poster.
        None if is_loop && hero => (
            format!("autoplay {}", AMBIENT_PLAYBACK_ATTRS),
            r#" data-loop"#,
        ),
        None if is_loop => (
            r#"muted loop playsinline preload="none""#.to_string(),
            r#" data-loop"#,
        ),
        None => (r#"controls playsinline preload="metadata""#.to_string(), ""),
    };

    let label = params.label_attr("aria-label");

    if assets.has_hls_for_source(&source_key) {
        // Ladder form. `src` is deliberately absent — a <video> carrying it
        // ignores its <source> children — and the progressive MP4 is last so a
        // browser with neither native HLS nor hls.js still plays something.
        let phone = phone_rung_source(src, &source_key, assets, sequence.is_some());
        return format!(
            r#"<video class="moss-embed moss-embed-video{align}" data-type="video"{dw}{data_loop}{label} data-placeholder-src="{orig}" poster="{poster}" data-thumb-src="{thumb}" {playback}{w}{h}{size}><source src="{hls}" type="{HLS_MIME}">{phone}<source src="{src}" type="video/mp4"></video>"#,
            align = align,
            phone = phone,
            dw = place.data_width_attr,
            size = place.size_style_attr,
            data_loop = data_loop,
            label = label,
            hls = html_escape_attr(&to_hls_master(src)),
            src = html_escape_attr(&converted_src),
            orig = html_escape_attr(src),
            thumb = html_escape_attr(&thumb),
            poster = html_escape_attr(&poster),
            playback = playback,
            w = width_attr,
            h = height_attr,
        );
    }

    format!(
        r#"<video class="moss-embed moss-embed-video{align}" data-type="video"{dw}{data_loop}{label} src="{src}" data-placeholder-src="{orig}" poster="{poster}" data-thumb-src="{thumb}" {playback}{w}{h}{size}></video>"#,
        align = align,
        dw = place.data_width_attr,
        size = place.size_style_attr,
        data_loop = data_loop,
        label = label,
        src = html_escape_attr(&converted_src),
        orig = html_escape_attr(src),
        thumb = html_escape_attr(&thumb),
        poster = html_escape_attr(&poster),
        playback = playback,
        w = width_attr,
        h = height_attr,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::params_with;

    fn empty_snapshot() -> AssetSnapshot {
        AssetSnapshot::new()
    }

    // --- byte shape ---

    #[test]
    fn video_basic_shape() {
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains("<video"), "got: {}", out);
        assert!(out.contains(r#"src="clip.mp4""#), "got: {}", out);
    }

    #[test]
    fn video_emits_moss_embed_classes() {
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(
            out.contains(r#"class="moss-embed moss-embed-video""#),
            "got: {}",
            out
        );
    }

    #[test]
    fn video_emits_closing_tag() {
        // The output ends with `</video>` (not self-closing).
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.ends_with("</video>"), "got: {}", out);
    }

    #[test]
    fn video_emits_controls_and_playsinline_on_default_path() {
        // The default wikilink `![[clip.mp4]]` (no `loop` param) emits
        // `controls playsinline preload="metadata"`. The loop branch is the one
        // exception on `controls` (it emits the ambient set instead), but it
        // carries `playsinline` too — without it iOS hands playback to the
        // fullscreen AVKit player instead of playing in the page.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(" controls"), "default path must emit controls, got: {}", out);
        assert!(out.contains(" playsinline"), "default path must emit playsinline, got: {}", out);
    }

    #[test]
    fn video_emits_preload_metadata() {
        // `preload="metadata"` is the historical default: browser fetches
        // duration/dimensions but defers the full payload until play.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"preload="metadata""#), "got: {}", out);
    }

    #[test]
    fn video_single_src_no_nested_source() {
        // Single src= on <video>, NOT a nested <source> child, whenever no HLS
        // ladder is registered — which is every preview render and every video
        // too narrow for a ladder. Load-bearing: the surviving
        // add_video_placeholder_attributes regex matches `<video\s+[^>]*?src="…">`,
        // and the iframe-bridge's transcode-pending hydration swaps that `src`.
        // With a nested <source> and no `src`, both silently drop. See the
        // module doc's "Authoritative byte shape" section above.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(!out.contains("<source"), "must not emit <source>: {}", out);
    }

    fn hls_snapshot(stem: &str) -> AssetSnapshot {
        let mut s = AssetSnapshot::new();
        s.variants.insert(
            PathBuf::from(stem),
            crate::asset_snapshot::VariantKindSet {
                webp: false,
                avif: false,
                hls: true,
                poster: false,
            },
        );
        s
    }

    #[test]
    fn video_with_a_registered_ladder_emits_sources_and_drops_src() {
        // The two forms are exclusive by HTML's own rule: a <video> carrying
        // `src` ignores its <source> children, so emitting both would silently
        // serve the progressive MP4 to everyone and make the ladder dead bytes.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &hls_snapshot("clip"));
        assert!(
            !out.contains(r#"<video class="moss-embed moss-embed-video" data-type="video" src="#),
            "the ladder form must not carry src on <video>: {out}"
        );
        assert!(
            out.contains(
                r#"<source src="clip.hls/master.m3u8" type="application/vnd.apple.mpegurl">"#
            ),
            "got: {out}"
        );
    }

    #[test]
    fn the_progressive_mp4_is_the_last_source() {
        // A browser with neither native HLS nor hls.js picks the last source it
        // understands. If the MP4 were first, every Safari would take it and
        // the ladder would never be used.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &hls_snapshot("clip"));
        let hls_at = out.find("clip.hls/master.m3u8").expect("hls source");
        let mp4_at = out.find(r#"<source src="clip.mp4""#).expect("mp4 source");
        assert!(hls_at < mp4_at, "MP4 must come last: {out}");
    }

    #[test]
    fn the_ladder_form_keeps_the_poster() {
        // The poster is what a viewer sees during the seconds before the
        // first segment lands; losing it would make the slow case look
        // broken rather than slow.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &hls_snapshot("clip"));
        assert!(out.contains(r#"poster="clip.thumb.jpg""#), "got: {out}");
    }

    #[test]
    fn the_ladder_form_emits_no_download_link() {
        // The ladder form used to append a `<p class="moss-embed-video-download">`
        // link after the player. It was never part of the design — only the
        // progressive MP4 as the last <source> was — and it printed a
        // hard-coded English label regardless of the site's language.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &hls_snapshot("clip"));
        assert!(
            !out.contains("moss-embed-video-download"),
            "ladder form must not emit a download link: {out}"
        );
        assert!(!out.contains("download>"), "ladder form must not emit a download link: {out}");
        assert!(out.ends_with("</video>"), "got: {out}");
    }

    #[test]
    fn a_ladder_registered_for_another_video_does_not_leak() {
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "other.mp4", &hls_snapshot("clip"));
        assert!(!out.contains("<source"), "got: {out}");
    }

    // --- .mov → .mp4 source-extension swap ---

    #[test]
    fn video_mov_extension_swaps_to_mp4() {
        // moss transcodes .mov source files to .mp4 during build; the
        // emitted URL must reference the .mp4 output. The synthesizer owns
        // this swap at the typed-data boundary.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &empty_snapshot());
        assert!(
            out.contains(r#"src="clip.mp4""#),
            "expected .mov swapped to .mp4, got: {}",
            out
        );
        // The `src=` attribute (preceded by space, not `-src=` from
        // data-placeholder-src) must point at the .mp4. Using a leading
        // space disambiguates `src=` from `data-placeholder-src=`, where
        // `.mov` legitimately survives as the original-src attribute that
        // the iframe-bridge listens to (`iframe-bridge.ts:666`).
        assert!(
            !out.contains(r#" src="clip.mov""#),
            "raw .mov must not appear in src= after swap, got: {}",
            out
        );
    }

    #[test]
    fn video_uppercase_mov_extension_swaps_to_mp4() {
        // .MOV (uppercase) is the macOS QuickTime export default and must
        // also swap. Mirrors the to_mp4 helper's case-insensitive contract.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.MOV", &empty_snapshot());
        assert!(
            out.contains(r#"src="clip.mp4""#),
            "expected .MOV swapped to .mp4, got: {}",
            out
        );
    }

    #[test]
    fn video_mp4_extension_pass_through() {
        // .mp4 is the served form; pass through unchanged.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "../assets/clip.mp4", &empty_snapshot());
        assert!(
            out.contains(r#"src="../assets/clip.mp4""#),
            "got: {}",
            out
        );
    }

    #[test]
    fn video_webm_extension_pass_through() {
        // .webm is not transcoded; pass through.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.webm", &empty_snapshot());
        assert!(out.contains(r#"src="clip.webm""#), "got: {}", out);
    }

    // --- width/height from TitleParams (the |WxH alias) ---

    #[test]
    fn video_emits_width_param_when_present() {
        let p = params_with(&[("kind", "video"), ("width", "640px")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"width="640px""#), "got: {}", out);
    }

    #[test]
    fn video_emits_height_param_when_present() {
        let p = params_with(&[("kind", "video"), ("width", "640px"), ("height", "360px")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"width="640px""#), "got: {}", out);
        assert!(out.contains(r#"height="360px""#), "got: {}", out);
    }

    #[test]
    fn video_no_width_or_height_attrs_when_snapshot_empty() {
        // Phase 2E: width/height priority is (1) TitleParams alias, then
        // (2) AssetSnapshot.dims lookup, then (3) omit. With no alias and
        // no snapshot entry, the synthesizer omits both — matching the
        // "no fallback dims" decision in the Phase 2E design (the regex's
        // 800x600 fallback was a long-standing band-aid; Phase 2E drops it).
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(!out.contains("width="), "got: {}", out);
        assert!(!out.contains("height="), "got: {}", out);
    }

    // --- HTML-escape contract ---

    #[test]
    fn video_src_is_html_escaped() {
        // & must escape to &amp; in attribute values. The URL Q&A is
        // contrived but exercises the html_escape pass.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "q&a.mp4", &empty_snapshot());
        assert!(out.contains(r#"src="q&amp;a.mp4""#), "got: {}", out);
    }

    // --- Phase 2E: regex-parity emission ---

    #[test]
    fn synth_video_mov_to_mp4() {
        // `![[clip.mov]]` → `src="clip.mp4"` (transcoded payload) plus
        // `data-placeholder-src="clip.mov"` (original src — what the
        // iframe-bridge listens to when transcode-ready fires). Mirrors
        // the regex contract at `placeholder.rs:440-490` so the post-pass
        // becomes a no-op for synthesizer output.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &empty_snapshot());
        assert!(
            out.contains(r#"src="clip.mp4""#),
            "expected src= to point at transcoded mp4, got: {}",
            out
        );
        assert!(
            out.contains(r#"data-placeholder-src="clip.mov""#),
            "expected data-placeholder-src= to point at original mov, got: {}",
            out
        );
    }

    #[test]
    fn synth_video_poster_and_thumb() {
        // `poster` carries the thumbnail URL so the first frame paints
        // immediately; `data-thumb-src` is the iframe-bridge's swap-target
        // when `moss-asset-ready` fires (covers the case where the thumb
        // arrives after the page renders). Both reference `to_thumb(src)`,
        // mirroring `placeholder.rs:444-446`.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &empty_snapshot());
        assert!(
            out.contains(r#"poster="clip.thumb.jpg""#),
            "expected poster= from to_thumb(src), got: {}",
            out
        );
        assert!(
            out.contains(r#"data-thumb-src="clip.thumb.jpg""#),
            "expected data-thumb-src= from to_thumb(src), got: {}",
            out
        );
    }

    #[test]
    fn synth_video_dims_from_snapshot() {
        // When TitleParams has no |WxH alias but the AssetSnapshot has
        // (w, h) for the source path, the synthesizer emits unitless
        // width/height. Matches the regex's `lookup.get(original_src)`
        // behaviour (placeholder.rs:449).
        let p = params_with(&[("kind", "video")]);
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from("clip.mov"), (1920, 1080));
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &snap);
        assert!(out.contains(r#"width="1920""#), "got: {}", out);
        assert!(out.contains(r#"height="1080""#), "got: {}", out);
    }

    #[test]
    fn synth_video_omits_zero_dims() {
        // `(0, 0)` in AssetSnapshot.dimensions is a sentinel for "unknown"
        // (e.g. probe failed). The regex emits `width="0" height="0"`
        // which is invalid; the synthesizer corrects that by omitting both.
        let p = params_with(&[("kind", "video")]);
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from("clip.mov"), (0, 0));
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mov", &snap);
        assert!(
            !out.contains("width="),
            "(0, 0) sentinel must NOT produce width=, got: {}",
            out
        );
        assert!(
            !out.contains("height="),
            "(0, 0) sentinel must NOT produce height=, got: {}",
            out
        );
    }

    // The video synthesizer in this module is the sole emitter of width /
    // height / poster / data-thumb-src / .mov→.mp4 src rewriting for
    // moss-emitted <video> tags.

    // --- |loop ambient-video attribute (spec §3.6) -----------------------

    #[test]
    fn loop_keyword_emits_muted_loop_playsinline_without_autoplay_or_controls() {
        // `![[clip.mp4|loop]]` must emit the ambient playback set and must
        // NOT emit `controls` (the chrome-free ambient branch has no control bar).
        let p = params_with(&[("kind", "video"), ("loop", "1")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(!out.contains("autoplay"), "a clip in the text starts when it is near, got: {}", out);
        assert!(out.contains(r#"preload="none""#), "nothing is fetched before then, got: {}", out);
        assert!(out.contains(r#"poster=""#), "the still shows meanwhile, got: {}", out);
        assert!(out.contains(" muted"), "missing muted, got: {}", out);
        assert!(out.contains(" loop"), "missing loop, got: {}", out);
        assert!(out.contains(" playsinline"), "missing playsinline, got: {}", out);
        assert!(!out.contains(" controls"), "controls must be absent on loop branch, got: {}", out);
    }

    #[test]
    fn loop_keyword_emits_data_type_and_data_loop() {
        // data-type="video" (drift fix) and data-loop (JS/CSS hook) must both
        // be present on the loop branch.
        let p = params_with(&[("kind", "video"), ("loop", "1")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"data-type="video""#), "missing data-type=video, got: {}", out);
        assert!(out.contains(" data-loop"), "missing data-loop attribute, got: {}", out);
    }

    #[test]
    fn loop_with_size_emits_width_height_and_loop_set() {
        // `![[clip.mp4|640x360 loop]]` must set width AND height AND the loop
        // ambient attribute set. The parser arm is tested end-to-end here via
        // the synthesizer (width/height come from TitleParams the parser sets).
        let p = params_with(&[("kind", "video"), ("loop", "1"), ("width", "640px"), ("height", "360px")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"width="640px""#), "missing width, got: {}", out);
        assert!(out.contains(r#"height="360px""#), "missing height, got: {}", out);
        assert!(!out.contains("autoplay"), "got: {}", out);
        assert!(out.contains(" loop"), "missing loop, got: {}", out);
        assert!(!out.contains(" controls"), "controls must be absent on loop branch, got: {}", out);
    }

    #[test]
    fn a_heros_film_keeps_autoplay() {
        let out = synthesize_hero_video_html(&Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(" autoplay"), "got: {}", out);
        assert!(out.contains(" data-loop"), "got: {}", out);
    }

    #[test]
    fn data_type_video_emitted_on_default_branch() {
        // data-type="video" must be on the default (non-loop) branch too — this
        // is the drift fix bundled with the loop feature.
        let p = params_with(&[("kind", "video")]);
        let out = synthesize_video_html(&p, &Placement::default(), "clip.mp4", &empty_snapshot());
        assert!(out.contains(r#"data-type="video""#), "missing data-type=video on default branch, got: {}", out);
    }
}

#[cfg(test)]
mod phone_rung_tests {
    use super::*;
    use crate::asset_snapshot::VariantKindSet;

    fn snapshot(width: u32, hls: bool) -> AssetSnapshot {
        let mut s = AssetSnapshot::new();
        s.dimensions.insert("clip.mp4".into(), (width, 720));
        if hls {
            s.variants.insert("clip".into(), VariantKindSet { webp: false, avif: false, hls: true, poster: false });
        }
        s
    }

    #[test]
    fn sequence_slide_gets_the_640_phone_rung_before_the_progressive_file() {
        let html = synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &snapshot(1280, true), false);
        assert!(
            html.contains(r#"<source media="(max-width: 600px)" src="clip.hls/v2.m4s" type="video/mp4"><source src="clip.mp4" type="video/mp4"></video>"#),
            "got: {html}"
        );
    }

    #[test]
    fn plain_video_embed_gets_no_phone_rung() {
        let html = synthesize_video_html(&TitleParams::default(), &Placement::default(), "clip.mp4", &snapshot(1280, true));
        assert!(!html.contains("max-width: 600px"), "got: {html}");
    }

    #[test]
    fn sequence_slide_from_a_source_narrower_than_640_gets_no_phone_rung() {
        let html = synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &snapshot(320, true), true);
        assert!(!html.contains("max-width"), "got: {html}");
    }

    #[test]
    fn sequence_slide_from_a_640_wide_source_gets_no_phone_rung() {
        // A 640x360 source's top rung is the 640 row itself: v2 is its
        // full-size file, not a lighter one for phones.
        let mut s = snapshot(640, true);
        s.dimensions.insert("clip.mp4".into(), (640, 360));
        let html = synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &s, false);
        assert!(!html.contains("max-width"), "got: {html}");
    }

    #[test]
    fn sequence_slide_from_a_portrait_source_gets_no_phone_rung() {
        let mut s = snapshot(1080, true);
        s.dimensions.insert("clip.mp4".into(), (1080, 1920));
        let html = synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &s, false);
        assert!(!html.contains("max-width"), "its row-3 frame is a 360px-tall strip: {html}");
    }
}

#[cfg(test)]
mod encoded_name_tests {
    use super::*;
    use crate::asset_snapshot::VariantKindSet;

    /// An embed's `src` arrives URL-encoded (`new%20folder.mp4`) while the
    /// build records a video's ladder, poster and size under its file name
    /// (`new folder`). Looked up by the encoded form, a video whose name has
    /// a space or any non-ASCII character never got its ladder or its size.
    #[test]
    fn a_video_whose_name_has_a_space_finds_its_ladder_poster_and_size() {
        let mut s = AssetSnapshot::new();
        s.dimensions.insert("new folder.mp4".into(), (1280, 720));
        s.variants.insert("new folder".into(), VariantKindSet { webp: false, avif: false, hls: true, poster: true });
        // Root-relative, as a page's embed arrives.
        let html = synthesize_sequence_video_html(&Placement::default(), "/new%20folder.mp4", &s, true);
        assert!(html.contains(r#"<source src="/new%20folder.hls/master.m3u8""#), "{html}");
        assert!(html.contains(r#"poster="/new%20folder.poster.jpg""#), "{html}");
        assert!(html.contains(r#"src="/new%20folder.hls/v2.m4s""#), "the phone file: {html}");
        assert!(html.contains(r#"width="1280""#), "{html}");
    }
}

#[cfg(test)]
mod hero_poster_tests {
    use super::*;
    use crate::asset_snapshot::VariantKindSet;

    fn snapshot(poster: bool) -> AssetSnapshot {
        let mut s = AssetSnapshot::new();
        s.variants.insert("clip".into(), VariantKindSet { poster, ..Default::default() });
        s
    }

    fn loop_params() -> TitleParams {
        let mut p = TitleParams::default();
        p.params.insert("loop".to_string(), "1".to_string());
        p
    }

    #[test]
    fn a_hero_loop_and_every_sequence_slide_take_the_full_size_poster() {
        let s = snapshot(true);
        for html in [
            synthesize_hero_video_html(&Placement::default(), "clip.mp4", &s),
            synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &s, true),
            synthesize_sequence_video_html(&Placement::default(), "clip.mp4", &s, false),
        ] {
            assert!(html.contains(r#"poster="clip.poster.jpg""#), "got: {html}");
            assert!(html.contains(r#"data-thumb-src="clip.thumb.jpg""#), "the swap target stays the thumbnail: {html}");
        }
    }

    #[test]
    fn a_video_outside_a_hero_keeps_the_thumbnail_even_when_a_poster_exists() {
        // An inline `|loop` is the same markup as a hero's loop; only the hero
        // call site changes the poster.
        let s = snapshot(true);
        let inline_loop = synthesize_video_html(&loop_params(), &Placement::default(), "clip.mp4", &s);
        let plain = synthesize_video_html(&TitleParams::default(), &Placement::default(), "clip.mp4", &s);
        for html in [inline_loop, plain] {
            assert!(html.contains(r#"poster="clip.thumb.jpg""#), "got: {html}");
            assert!(!html.contains("poster.jpg"), "got: {html}");
        }
    }

    #[test]
    fn a_hero_without_a_poster_on_disk_falls_back_to_the_thumbnail() {
        for s in [snapshot(false), AssetSnapshot::new()] {
            let html = synthesize_hero_video_html(&Placement::default(), "clip.mp4", &s);
            assert!(html.contains(r#"poster="clip.thumb.jpg""#), "got: {html}");
            assert!(!html.contains("poster.jpg"), "a dead URL is worse than a small poster: {html}");
        }
    }
}
