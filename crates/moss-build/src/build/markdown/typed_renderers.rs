//! Hero rendering + the link-preview helpers shared with
//! `build::render::grid_cells`.
//!
//! Grid rendering is not done here. `Shortcode::Grid::cells` is `Vec<Vec<Block>>` (parsed
//! at extract time in `moss_core::ast::shortcode_extract::parse_grid`),
//! URLs are resolved by `resolve_shortcode_urls` in `pipeline.rs`, and
//! the AST-level `DefaultHooks::render_shortcode` Grid arm (called via
//! `PipelineHooks::render_shortcode` delegation) emits production HTML.
//! Compound-link cells flow through the typed `Block::LinkCard { url,
//! children }` variant.
//!
//! What remains here:
//! - [`render_hero_html_typed`] — Hero rendering. Called from the
//!   hoisting branch of `apply_typed_shortcodes`; the rendered HTML
//!   travels separately to the article template's hero slot.
//! - [`format_data_width`], [`format_class_attr`] — small byte-shape
//!   helpers `build::render::grid_cells` and the hero renderer share.
//!
//! An `<a href=…>`-matching regex (`LINK_RE`) used to live here for
//! `grid_post.rs`'s post-HTML scanning. That file was deleted: which
//! cells are links is read off the typed `Vec<Block>` the serializer
//! rendered from, so nothing re-matches emitted anchors.
//!
//! `extract_domain` and the link-preview renderer this file used to hold
//! were retired with the `.moss-grid-card.link-preview` shell: an external
//! grid-cell link is now a `.moss-card`, the same shape an internal page
//! card uses (`build::components::grid_card::render_external_card`), and
//! `extract_domain` moved to `moss_core::ast::link_card` so the pure
//! whole-cell renderer in `moss-core` can use it too.

use moss_core::render::image::Loading;

/// Format a CSS class attribute with a base class and optional extra classes.
///
/// - `("moss-grid", "profiles featured")` → `class="moss-grid profiles featured"`
/// - `("moss-grid", "")` → `class="moss-grid"`
fn format_class_attr(base: &str, extra: &str) -> String {
    if extra.is_empty() {
        format!(r#"class="{}""#, base)
    } else {
        format!(r#"class="{} {}""#, base, extra)
    }
}

/// Format the spec § P9 `data-width` attribute fragment (with leading space)
/// or the empty string when the author did not set a width.
///
/// `None` → `""` so the wrapper's HTML stays sparse and themes can target
/// the absence (`.moss-hero:not([data-width])`).
/// `Some("screen")` → ` data-width="screen"`.
///
/// The value is trusted (already canonicalized to one of body | wide | page
/// | screen by `match_width_token` in the attrs parser). The function does
/// not validate or escape — feeding an unsanitized value here would be a
/// programming error.
pub(crate) fn format_data_width(width: Option<&str>) -> String {
    match width {
        Some(w) => format!(r#" data-width="{}""#, w),
        None => String::new(),
    }
}

/// Whether a hero media href names a video (the parser's media grammar
/// accepts video extensions; a video background renders as an ambient
/// loop — `autoplay muted loop playsinline`, no controls — through the
/// same synthesizer as `![[clip.mp4|loop]]`).
fn hero_href_is_video(href: &str) -> bool {
    let ext = href.rsplit('.').next().unwrap_or("");
    matches!(
        moss_core::resolve::ext_kind::reference_kind_for_ext(ext),
        moss_core::resolve::ext_kind::ExtKind::Video
    )
}

/// The frames a hero's picture is cropped by, its desktop shape read at a 1440px window:
/// an opening box's height share, held down by the author's cap; a closing box's cap.
/// An uncapped closing picture is drawn whole on a desktop.
pub(crate) fn hero_frames(closing: bool, cap: Option<&moss_core::media::MaxHeight>) -> Vec<(moss_core::media::FrameKind, Option<f64>)> {
    use moss_core::media::{frame::HERO_BOX_HEIGHT_RATIO, FrameKind};
    const REFERENCE_WIDTH: f32 = 1440.0;
    let cap = cap.map(|c| f64::from(c.px(REFERENCE_WIDTH)));
    let box_height = f64::from(REFERENCE_WIDTH) * HERO_BOX_HEIGHT_RATIO;
    let height = if closing { cap } else { Some(cap.map_or(box_height, |c| box_height.min(c))) };
    let desktop = height.map(|h| (FrameKind::HeroDesktop, Some(f64::from(REFERENCE_WIDTH) / h.max(1.0))));
    desktop.into_iter().chain([(FrameKind::HeroPhone, None)]).collect()
}

/// One hero picture through the image synthesizer. With a snapshot the
/// `<picture>`/dims/LQIP shape is available; without one only the bare `<img>`
/// is, since a `.webp` companion nothing registered would 404 in preview.
/// `extra` is attribute text joined after `alt`; `display` is the hero's fit
/// and position, which share the picture's one style attribute.
fn hero_picture_html(
    href: &str,
    alt: &str,
    loading: Loading,
    extra: &str,
    display: &moss_core::media::MediaAttrs,
    assets: Option<&moss_core::asset_snapshot::AssetSnapshot>,
    plate: bool,
    frames: &[(moss_core::media::FrameKind, Option<f64>)],
) -> String {
    let opts = moss_core::render::image::ImageRenderOptions {
        loading,
        extra_attrs: (!extra.is_empty()).then_some(extra),
        display: display.display(),
        frames,
        ..Default::default()
    };
    let empty = moss_core::asset_snapshot::AssetSnapshot::new();
    let (assets, ctx) = match assets {
        Some(a) => (a, moss_core::render::image::ImageContext::Hero { plate }),
        None => (&empty, moss_core::render::image::ImageContext::HeroBare),
    };
    moss_core::render::image::synthesize_image_html(href, alt, assets, ctx, &opts)
}

/// Render the typed [`HeroShortcode`] AST node to HTML.
///
/// The picture a hero's header ink is read from and the dark theme's picture
/// that pairs with it: a video or a slideshow has no pair (the parser warns).
fn hero_pair(args: &moss_core::ast::HeroShortcode) -> (Option<&str>, Option<&str>) {
    let Some(moss_core::ast::Url::Resolved(light)) = &args.image else { return (None, None) };
    let dark = match &args.dark {
        Some(moss_core::ast::Url::Resolved(dark))
            if args.extra_images.is_empty() && !hero_href_is_video(&light.href) && !hero_href_is_video(&dark.href) =>
        {
            Some(dark.href.as_str())
        }
        _ => None,
    };
    (Some(light.href.as_str()), dark)
}

/// What the page's header takes when this hero opens the page with `header=over`.
pub(crate) fn hero_header_over(
    args: &moss_core::ast::HeroShortcode,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
) -> Option<crate::build::markdown::hero_ink::HeaderOver> {
    use crate::build::markdown::hero_ink::{ink_over_hero, Frame, HeaderOver};
    if args.header.as_deref() != Some("over") {
        return None;
    }
    let closing = args.classes.split_whitespace().any(|c| c == "moss-hero-closing");
    Some(match hero_pair(args) {
        (Some(light), dark) if !hero_href_is_video(light) => ink_over_hero(media_lookup, light, dark, Frame::of(args, closing)),
        _ => HeaderOver::default(),
    })
}

/// Mirrors [`render_hero_html`] but reads from the typed-AST representation
/// (post-[`crate::build::markdown::pipeline::resolve_shortcode_urls`] —
/// `image` is `Url::Resolved`). Used by `apply_typed_shortcodes` for the
/// :::hero block once Step 2 of the unified-grammar migration moves Hero
/// into the typed AST.
///
/// Click-to-source: with `source_line` `Some(n)`, the outermost `<section>`
/// carries `data-source-range="n-m"` (opening through closing fence). `None`
/// for callers without a source position.
pub(crate) fn render_hero_html_typed(
    args: &moss_core::ast::HeroShortcode,
    // When `Some`, the hero's picture is synthesized (`ImageContext::Hero`),
    // at high priority; `None` (tests, fragments) emits a bare `<img>`.
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
    // Click-to-source: when `Some(n)`, the hero's outermost `<section>`
    // carries `data-source-range="n-m"` so the editor bridge's
    // `resolveSourceTarget` routes clicks back to the `:::hero` block.
    // `None` for callers that don't carry source positions.
    source_line: Option<usize>,
    dominant_color: Option<&str>,
    lang: crate::i18n::Language,
    passages: Option<&moss_core::i18n::passage::PassageMarks>,
) -> String {
    use crate::build::media::cover::html_escape;

    let resolved_image: Option<String> = match &args.image {
        Some(moss_core::ast::Url::Resolved(r)) => Some(r.href.clone()),
        Some(moss_core::ast::Url::Unresolved(s)) => {
            debug_assert!(
                false,
                "Url::Unresolved({s:?}) reached render_hero_html_typed \
                 — visit_urls_mut missing for Hero"
            );
            Some(s.clone())
        }
        None => None,
    };

    let attrs = moss_core::media::parse_media_attrs(&args.attrs);
    let class_attr = format_class_attr("moss-hero", &args.classes);
    let width_attr = format_data_width(args.width.as_deref());
    // `:::hero {.plate}` (2026-09-11): whole-image, never-upscaled variant.
    // Detected from the raw class list so authors never spell `data-fit`
    // themselves; see `moss_core::render::image::hero_is_plate`.
    let is_plate = moss_core::render::image::hero_is_plate(&args.classes);
    let plate_attr = if is_plate {
        r#" data-fit="plate""#
    } else {
        ""
    };
    // A closing picture measures its picture for the words' ink, and sets its
    // caption inside the picture as a credit along the foot.
    let closing = args.classes.split_whitespace().any(|c| c == "moss-hero-closing");
    // A hero with words lays them over its picture, and a closing picture
    // lays out the same with none, since its credit and colophon sit on it.
    let laid_over = closing || !args.overlay.is_empty();
    // Not on a plate, which is never cropped or covered: the stylesheet's
    // grow-to-fit overlay layout keys on this.
    let overlay_attr = if is_plate { "" } else { " data-overlay" };
    let source_range_attr = match source_line {
        Some(n) => format!(r#" data-source-range="{}""#, args.source.range_from(n)),
        None => String::new(),
    };
    let mobile_attr = if args.mobile.as_deref() == Some("overlay") {
        r#" data-mobile="overlay""#.to_string()
    } else {
        String::new()
    };
    let align_attr = match args.align.as_deref() {
        Some(v @ ("top" | "end" | "center")) if laid_over => format!(r#" data-align="{v}""#),
        _ => String::new(),
    };
    // `:::hero {header=over}`: the CSS lays the site header over this hero,
    // selected as `header:has(+ .moss-hero[data-header="over"])`.
    let header_attr = if args.header.as_deref() == Some("over") {
        r#" data-header="over""#
    } else {
        ""
    };
    // A pale hero photo needs a stronger legibility scrim than a mid-tone or
    // dark one — the same gradient that carries white type over a dusk photo
    // washes out over a watercolour. Classify from the scan-cached dominant
    // colour so CSS can pick the right ramp. Only heroes laid over their
    // picture get the attribute: those with words, whose scrim is gated on it,
    // and a closing picture, whose credit takes the same tone.
    //
    // A multi-slide hero is classified from its primary image alone: the
    // attribute sits on the <section>, so one ramp covers every crossfaded
    // slide. Deliberate — per-slide scrims would need the ::before split into
    // per-slide layers, and a mixed-tone slideshow is rare enough that the
    // first slide is the honest proxy.
    let raw_hero_color: Option<String> = if !laid_over {
        None
    } else {
        resolved_image
            .as_deref()
            .zip(media_lookup)
            .and_then(|(href, lookup)| lookup.get_dominant_color(href))
    };
    let is_light_tone = raw_hero_color
        .as_deref()
        .and_then(crate::build::components::color_extract::is_light_cover)
        .unwrap_or(false);
    let tone_attr = if is_light_tone {
        r#" data-hero-tone="light""#.to_string()
    } else {
        String::new()
    };
    // Overlay text needs something between it and the photo wherever a
    // drawn line, lettering or a face falls under it — no crop fixes that
    // for an image with no calm ground in the text's corner. The panel is
    // tinted from the image's own dominant colour so it reads as part of
    // the picture, not a grey box; `panel_background` engineers its
    // lightness so even the worst-case blend with the photo beneath (the
    // panel is translucent, so its EFFECTIVE colour drifts toward
    // whatever is behind it) still clears WCAG AA against the overlay
    // text colour. `is_light_tone` picks which text colour that is: white
    // by default, dark when `data-hero-tone="light"` just flipped it.
    let panel_style_attr = raw_hero_color
        .as_deref()
        .and_then(|raw| {
            crate::build::components::color_extract::panel_background(raw, !is_light_tone)
        })
        .map(|c| format!(r#" style="--item-hero-panel-bg: {}""#, html_escape(&c)))
        .unwrap_or_default();
    // The section's one `style`: the stacked phone layout's cover colour, the
    // closing picture's shape and the author's `max-height=`, each when set.
    let mut section_style: Vec<String> = Vec::new();
    let cover_attr = match dominant_color.filter(|_| args.mobile.as_deref() != Some("overlay")) {
        Some(c) => {
            section_style.push(format!("--item-cover-color: {}", html_escape(c)));
            " data-cover-color"
        }
        None => "",
    };
    // Written from its parsed parts, so only the grammar reaches the stylesheet.
    if let Some(cap) = args.max_height {
        section_style.push(format!("--moss-hero-max-height: {cap}"));
    }

    // Build the asset snapshot once when a media lookup is available. Both the
    // image synthesizer (img_part) and the overlay renderer need it; building
    // once avoids iterating the full media manifest twice per hero render.
    let media_assets = media_lookup
        // BUG 6: index under the lookup's real `dir_overrides` so a hero image
        // under an overridden dir resolves to its output-URL key and gets real
        // dims instead of the 800x600 fallback.
        .map(|lookup| lookup.asset_snapshot());

    // Resolve the extra slides (multi-image hero). Ambient rotation is
    // capped at 6 slides — the CSS timing table covers 2..=6, and a hero
    // carrying more is beyond "interchangeable mood".
    let mut extra_hrefs: Vec<String> = Vec::new();
    for image in &args.extra_images {
        match image {
            moss_core::ast::Url::Resolved(r) => extra_hrefs.push(r.href.clone()),
            moss_core::ast::Url::Unresolved(u) => {
                debug_assert!(
                    false,
                    "Url::Unresolved({u:?}) reached render_hero_html_typed \
                     — visit_urls_mut missing for Hero extra_images"
                );
                extra_hrefs.push(u.clone());
            }
        }
    }
    if extra_hrefs.len() > 5 {
        log::warn!(
            "hero: {} background slides — ambient crossfade caps at 6, dropping the rest",
            extra_hrefs.len() + 1
        );
        extra_hrefs.truncate(5);
    }

    // An all-video hero is a sequence: each slide plays once (see
    // `synthesize_sequence_video_html`), and nothing rotates on a timer.
    let sequence = !extra_hrefs.is_empty()
        && resolved_image.as_deref().is_some_and(hero_href_is_video)
        && extra_hrefs.iter().all(|h| hero_href_is_video(h));

    let dark_href = hero_pair(args).1;
    let frame = crate::build::markdown::hero_ink::Frame::of(args, closing);
    let fade_attr = if frame.faded { r#" data-fade="top""# } else { "" };
    let ink_attrs = match (&resolved_image, is_plate || !laid_over) {
        (Some(light), false) if !hero_href_is_video(light) => crate::build::markdown::hero_ink::ink_attributes(
            media_lookup,
            light,
            dark_href,
            crate::build::markdown::hero_ink::InkRequest {
                align: args.align.as_deref(),
                backing: crate::build::markdown::hero_ink::Backing::of(args.panel.as_deref(), closing),
                frame,
                credit: !args.caption.is_empty(),
                ground: media_lookup.map(|l| l.page_ground()).unwrap_or_default(),
            },
        ),
        _ => String::new(),
    };
    // The picture's height as a share of its width, for the phone layout's
    // reserved band (`--item-hero-ratio`).
    if let (true, Some(href), Some(lookup)) = (closing, &resolved_image, media_lookup) {
        let (w, h) = lookup.get(href);
        section_style.push(format!("--item-hero-ratio: {:.4}", h as f32 / w.max(1) as f32));
    }
    let style_attr = if section_style.is_empty() {
        cover_attr.to_string()
    } else {
        format!(r#"{cover_attr} style="{}""#, section_style.join("; "))
    };
    // `header=over` lays the site header on the picture, so the header's ink is
    // measured whether or not the hero has words.
    let header_attr = format!("{header_attr}{}", hero_header_over(args, media_lookup).map(|h| h.ink_attrs()).unwrap_or_default());
    let panel_attr = if args.panel.as_deref() == Some("none") { r#" data-panel="none""# } else { "" };
    let overlay_attr = if laid_over { format!("{overlay_attr}{fade_attr}{panel_attr}{ink_attrs}") } else { String::new() };
    let pair_attr = |v: &str| if dark_href.is_some() { format!(" {}", moss_core::render::image::theme_variant_attr(v)) } else { String::new() };

    let hero_frames = hero_frames(closing, args.max_height.as_ref());
    let img_part = match (&resolved_image, media_lookup) {
        (Some(href), _) if hero_href_is_video(href) => {
            let empty_snapshot = moss_core::asset_snapshot::AssetSnapshot::new();
            let assets = media_assets.unwrap_or(&empty_snapshot);
            if sequence {
                moss_core::render::video::synthesize_sequence_video_html(
                    &moss_core::media::Placement::default(),
                    href,
                    assets,
                    true,
                )
            } else {
                moss_core::render::video::synthesize_hero_video_html(
                    &moss_core::media::Placement::default(),
                    href,
                    assets,
                )
            }
        }
        (Some(href), _) => hero_picture_html(
            href,
            &args.image_alt,
            // The closing picture is the last thing on the page.
            if closing { Loading::Lazy } else { Loading::Priority },
            pair_attr("light").trim_start(),
            &attrs,
            media_assets,
            is_plate,
            &hero_frames,
        ),
        (None, _) => String::new(),
    };

    // `dark=`: the stylesheet shows one of the pair by theme. The dark one is
    // lazy: it is only needed once the theme is dark.
    let img_part = match dark_href {
        Some(dark) => format!(
            "{img_part}{}",
            hero_picture_html(dark, "", Loading::Lazy, pair_attr("dark").trim_start(), &attrs, media_assets, is_plate, &hero_frames)
        ),
        None => img_part,
    };

    // Multi-image hero: wrap every slide (primary first) and mark the
    // section with data-slides so site.css drives the crossfade. A single
    // image keeps today's exact byte shape. An all-video hero is a sequence
    // instead: no timed rotation, and a script advances it as each video ends.
    let slide_count = 1 + extra_hrefs.len();
    let captions: Vec<(usize, &Vec<moss_core::ast::Inline>)> = args
        .slide_captions
        .iter()
        .take(slide_count)
        .enumerate()
        .filter(|(_, c)| !c.is_empty())
        .collect();
    // Slide indices are emitted only when something addresses a slide by
    // index (a sequence, or a caption), so other heroes keep their bytes.
    let indexed = sequence || !captions.is_empty();
    // A sequence shows the slide (and caption) marked `data-current`; slide 0
    // starts marked so the page works before, or without, the script.
    let current_attr = |i: usize| if sequence && i == 0 { " data-current" } else { "" };
    let slide_attr = |i: usize| {
        if indexed {
            format!(r#" data-slide="{i}"{}"#, current_attr(i))
        } else {
            String::new()
        }
    };
    let (img_part, slides_attr) = if extra_hrefs.is_empty() || resolved_image.is_none() {
        (img_part, String::new())
    } else {
        // The slides wrapper is the positioning context: absolute slides
        // fill IT (the image box), never the whole section — which is what
        // keeps the mobile stacked layout's text below the image safe.
        let mut slides = format!(
            r#"<div class="moss-hero-slides"><div class="moss-hero-slide"{}>{img_part}</div>"#,
            slide_attr(0)
        );
        // The primary's frame-level style (object-fit/position pipe attrs)
        // applies to every IMAGE slide so the crossfade set renders
        // uniformly; the video synthesizer has no extra-attrs channel, so
        // video slides keep the CSS default (cover).
        for (i, href) in extra_hrefs.iter().enumerate() {
            if hero_href_is_video(href) {
                let empty_snapshot = moss_core::asset_snapshot::AssetSnapshot::new();
                let assets = media_assets.unwrap_or(&empty_snapshot);
                let synth = if sequence {
                    moss_core::render::video::synthesize_sequence_video_html(
                        &moss_core::media::Placement::default(),
                        href,
                        assets,
                        false,
                    )
                } else {
                    moss_core::render::video::synthesize_hero_video_html(
                        &moss_core::media::Placement::default(),
                        href,
                        assets,
                    )
                };
                slides.push_str(&format!(
                    r#"<div class="moss-hero-slide"{}>{synth}</div>"#,
                    slide_attr(i + 1)
                ));
                continue;
            }
            let opts = moss_core::render::image::ImageRenderOptions {
                display: attrs.display(),
                frames: &hero_frames,
                ..Default::default()
            };
            let synth = match media_lookup {
                Some(_) => {
                    let assets =
                        media_assets.expect("media_lookup is Some so assets is Some");
                    moss_core::render::image::synthesize_image_html(
                        href,
                        "",
                        assets,
                        moss_core::render::image::ImageContext::Hero { plate: is_plate },
                        &opts,
                    )
                }
                None => {
                    let empty_snapshot = moss_core::asset_snapshot::AssetSnapshot::new();
                    moss_core::render::image::synthesize_image_html(
                        href,
                        "",
                        &empty_snapshot,
                        moss_core::render::image::ImageContext::HeroBare,
                        &opts,
                    )
                }
            };
            slides.push_str(&format!(
                r#"<div class="moss-hero-slide"{}>{synth}</div>"#,
                slide_attr(i + 1)
            ));
        }
        slides.push_str("</div>");
        // Moving content needs a pause control (WCAG 2.2.2). A checkbox
        // keeps it script-free for a rotation: site.css reads `:checked` to
        // stop the slides. A sequence has no timer for CSS to stop; its script
        // listens to the same checkbox's `change` and holds the current video.
        slides.push_str(&format!(
            r#"<label class="moss-hero-pause"><input type="checkbox" aria-label="{}"><span aria-hidden="true"></span></label>"#,
            html_escape(crate::i18n::t(lang, "hero_pause"))
        ));
        let slides_attr = if sequence {
            " data-sequence".to_string()
        } else {
            format!(r#" data-slides="{}""#, extra_hrefs.len() + 1)
        };
        (slides, slides_attr)
    };

    // Captions render with the overlay's hooks: they are inline markdown from
    // the same document, so their links and images take the body's path.
    let caption_hooks = moss_core::ast::DefaultHooks::without_heading_anchors(media_assets);
    // Slide captions sit after the slides, one per slide that has one. The
    // container is shared, so the stylesheet can stack them in one grid cell.
    let captions_html = if captions.is_empty() {
        String::new()
    } else {
        let items: String = captions
            .iter()
            .map(|(i, text)| {
                format!(
                    r#"<p class="moss-hero-caption" data-slide="{i}"{}>{}</p>"#,
                    current_attr(*i),
                    moss_core::ast::render::render_inlines_html(&caption_hooks, text)
                )
            })
            .collect();
        format!(r#"<div class="moss-hero-captions" aria-live="polite">{items}</div>"#)
    };
    let img_part = format!("{img_part}{captions_html}");

    // A caption goes BELOW the hero, as a sibling of the `<section>`, never
    // inside it. Two reasons, both structural rather than stylistic. The
    // section is a fixed-height cropping frame (`max-height` + `overflow:
    // hidden`), so anything laid out in its flow is liable to be cut off; and
    // `.moss-hero ~ main` in site.css reaches past the hero to the article, a
    // general-sibling selector that keeps working with a caption between them
    // but would not if the hero were wrapped.
    //
    // `data-captioned` on the section is the hook for the other half of the
    // promise: a hero that names its subject must not crop the subject out.
    // See the `[data-captioned]` rules in site.css.
    let credit_html = if closing && !args.caption.is_empty() {
        format!(
            r#"<p class="moss-hero-credit"{}>{}</p>"#,
            panel_style_attr,
            moss_core::ast::render::render_inlines_html(&caption_hooks, &args.caption)
        )
    } else {
        String::new()
    };
    let (caption_attr, caption_html) = if args.caption.is_empty() || closing {
        (String::new(), String::new())
    } else {
        (
            " data-captioned".to_string(),
            format!(
                r#"<p class="moss-hero-caption">{}</p>"#,
                moss_core::ast::render::render_inlines_html(&caption_hooks, &args.caption)
            ),
        )
    };

    let content_html = if args.overlay.is_empty() {
        String::new()
    } else {
        // Overlay URLs were already resolved by `resolve_shortcode_urls`, and
        // the snapshot hooks route inline images through the synthesizer.
        let mut html_content = String::new();
        // A picture among an opening hero's words is on the first screen and often its
        // largest paint (a background filling the viewport is not a candidate), so it
        // loads with priority beside the background; each of several such pictures does.
        let hooks = moss_core::ast::DefaultHooks::hero_words(media_assets)
            .eager_image(!closing)
            .with_strings(crate::i18n::hook_strings(lang))
            .with_passages(passages);
        moss_core::ast::render::render_blocks_with_meta(
            &hooks,
            &mut html_content,
            &args.overlay,
            args.source.fragments.first().map_or(&[], |f| f.blocks.as_slice()),
        );
        // Collapse tag-adjacent newlines to match production push_html
        // byte shape (no `>\n<`). Inside text content, embedded newlines
        // are preserved.
        let collapsed = moss_core::ast::hooks::collapse_tag_adjacent_newlines(&html_content);
        format!(r#"<div class="moss-hero-content"{panel_style_attr}>{}</div>"#, collapsed.trim())
    };
    format!(
        "<section {class_attr}{slides_attr}{width_attr}{source_range_attr}{mobile_attr}{align_attr}{style_attr}{tone_attr}{plate_attr}{caption_attr}{header_attr}{overlay_attr}>{img_part}{content_html}{credit_html}</section>{caption_html}"
    )
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A caption as the parser hands it to the renderer: one paragraph of inlines.
    fn caption_inlines(md: &str) -> Vec<moss_core::ast::Inline> {
        match moss_core::ast::parse(md).blocks.as_slice() {
            [moss_core::ast::Block::Paragraph(children)] => children.clone(),
            other => panic!("a caption is one paragraph, got {other:?}"),
        }
    }

    /// A cover credit has to survive as text below the picture. Printing it
    /// over the photograph — the only thing the overlay could do with it —
    /// makes it unreadable and, for a photographer's name, wrong. So the
    /// caption is a sibling of the section, after it, and the section is
    /// marked so the stylesheet can stop cropping the subject out.
    #[test]
    fn hero_caption_renders_below_the_image_not_over_it() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("cover.jpg", moss_core::ast::UrlKind::Asset)),
            caption: caption_inlines("封面：河灣渡口老市場清晨開市前的剪影（拍攝：陳遠山）"),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            html.contains(r#"</section><p class="moss-hero-caption">封面：河灣渡口老市場清晨開市前的剪影（拍攝：陳遠山）</p>"#),
            "caption must follow the section, outside it: {html}"
        );
        assert!(html.contains(" data-captioned>"), "got: {html}");
        assert!(
            !html.contains("moss-hero-content"),
            "a caption is not an overlay: {html}"
        );
    }

    #[test]
    fn max_height_reaches_the_section_in_one_style_attribute() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("cover.jpg", moss_core::ast::UrlKind::Asset)),
            max_height: moss_core::media::MaxHeight::parse("clamp(420px,50vw,680px)"),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, Some("#334455"), crate::i18n::Language::En, None);
        assert!(
            html.contains(r#" data-cover-color style="--item-cover-color: #334455; --moss-hero-max-height: clamp(420px, 50vw, 680px)""#),
            "one style attribute: {html}"
        );
    }

    /// A caption is a credit line, and credits carry links — the same reason
    /// `byline:` / `colophon:` rows render as inline markdown. It shares that
    /// renderer rather than getting a second one.
    #[test]
    fn hero_caption_renders_inline_markdown() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("cover.jpg", moss_core::ast::UrlKind::Asset)),
            // Resolved here, as the URL pass would have done before rendering.
            caption: vec![
                moss_core::ast::Inline::Text("Photo by ".to_string()),
                moss_core::ast::Inline::Link {
                    url: moss_core::ast::Url::resolved("https://example.com", moss_core::ast::UrlKind::External),
                    title: None,
                    children: vec![moss_core::ast::Inline::Text("A. Photographer".to_string())],
                    is_wikilink: false,
                    has_pothole: false,
                },
            ],
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            html.contains(
                r#"<p class="moss-hero-caption">Photo by <a target="_blank" rel="noopener" href="https://example.com">A. Photographer</a></p>"#
            ),
            "got: {html}"
        );
    }

    #[test]
    fn hero_multi_image_emits_slides_and_data_slides() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![
                moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset),
                moss_core::ast::Url::resolved("c.jpg", moss_core::ast::UrlKind::Asset),
            ],
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-slides="3""#), "got: {html}");
        assert_eq!(html.matches(r#"<div class="moss-hero-slides">"#).count(), 1, "got: {html}");
        assert_eq!(html.matches(r#"<div class="moss-hero-slide">"#).count(), 3, "got: {html}");
        assert!(html.contains(r#"src="a.jpg""#) && html.contains(r#"src="c.jpg""#), "got: {html}");
    }

    #[test]
    fn hero_slide_captions_render_per_slide_with_its_index() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![
                moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset),
                moss_core::ast::Url::resolved("c.jpg", moss_core::ast::UrlKind::Asset),
            ],
            slide_captions: vec![caption_inlines("*Title* · Studio · 2024"), Vec::new(), caption_inlines("Second")],
            header: None,
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            html.contains(r#"<div class="moss-hero-captions" aria-live="polite"><p class="moss-hero-caption" data-slide="0"><em>Title</em> · Studio · 2024</p><p class="moss-hero-caption" data-slide="2">Second</p></div>"#),
            "got: {html}"
        );
        assert!(!html.contains(r#"<p class="moss-hero-caption" data-slide="1">"#), "got: {html}");
        assert!(html.contains(r#"<div class="moss-hero-slide" data-slide="2">"#), "got: {html}");
        assert!(!html.contains(r#"data-sequence"#), "got: {html}");
    }

    #[test]
    fn hero_without_slide_captions_is_unchanged() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset)],
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("moss-hero-captions"), "got: {html}");
        assert!(!html.contains("data-slide="), "got: {html}");
        assert!(html.contains(r#"<div class="moss-hero-slide">"#), "got: {html}");
    }

    #[test]
    fn a_hero_with_words_over_a_picture_is_marked_data_overlay_but_a_plate_is_not() {
        let overlay = vec![moss_core::ast::Block::Paragraph(vec![moss_core::ast::Inline::Text("Words".to_string())])];
        let render = |classes: &str| {
            let args = moss_core::ast::HeroShortcode {
                image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
                overlay: overlay.clone(),
                classes: classes.to_string(),
                ..Default::default()
            };
            render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None)
        };
        assert!(render("").contains(" data-overlay"));
        assert!(!render("plate").contains("data-overlay"));
    }

    #[test]
    fn all_video_hero_is_a_sequence_with_no_rotation() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.mp4", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![moss_core::ast::Url::resolved("b.mp4", moss_core::ast::UrlKind::Asset)],
            slide_captions: vec![caption_inlines("One"), caption_inlines("Two")],
            header: None,
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(" data-sequence>"), "got: {html}");
        assert!(!html.contains("data-slides"), "got: {html}");
        assert!(!html.contains("animation"), "got: {html}");
        assert_eq!(html.matches("moss-hero-pause").count(), 1, "a sequence has one pause control: {html}");
        assert!(html.contains(r#"<div class="moss-hero-slide" data-slide="1">"#), "got: {html}");
        assert!(html.contains(r#"data-slide="1">Two</p>"#), "got: {html}");
        // Slide 0 and its caption start as the current ones, so the page works without the script.
        assert!(html.contains(r#"<div class="moss-hero-slide" data-slide="0" data-current>"#), "got: {html}");
        assert!(html.contains(r#"<p class="moss-hero-caption" data-slide="0" data-current>One</p>"#), "got: {html}");
        assert_eq!(html.matches("data-current").count(), 2, "got: {html}");
    }

    #[test]
    fn sequence_videos_play_once_and_only_the_first_autoplays() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.mp4", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![moss_core::ast::Url::resolved("b.mp4", moss_core::ast::UrlKind::Asset)],
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("loop"), "got: {html}");
        assert_eq!(html.matches(" autoplay").count(), 1, "got: {html}");
        assert!(html.contains(r#"muted playsinline preload="none""#), "got: {html}");
    }

    #[test]
    fn image_rotation_captions_share_their_slides_index() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![
                moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset),
                moss_core::ast::Url::resolved("c.jpg", moss_core::ast::UrlKind::Asset),
            ],
            slide_captions: vec![caption_inlines("One"), Vec::new(), caption_inlines("Three")],
            header: None,
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#" data-slides="3""#), "got: {html}");
        assert!(html.contains(r#"<div class="moss-hero-slide" data-slide="0">"#), "got: {html}");
        assert!(html.contains(r#"<p class="moss-hero-caption" data-slide="2">Three</p>"#), "got: {html}");
    }

    #[test]
    fn rotating_hero_carries_a_labelled_pause_control_and_a_single_image_does_not() {
        let multi = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset)],
            ..Default::default()
        };
        let render = |args, lang| render_hero_html_typed(args, None, None, None, lang, None);
        let html = render(&multi, crate::i18n::Language::En);
        assert!(
            html.contains(r#"<label class="moss-hero-pause"><input type="checkbox" aria-label="Pause the changing pictures">"#),
            "got: {html}"
        );
        assert!(render(&multi, crate::i18n::Language::ZhHant).contains(r#"aria-label="暫停圖片輪播""#));
        let single = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            ..Default::default()
        };
        assert!(!render(&single, crate::i18n::Language::En).contains("moss-hero-pause"));
    }

    #[test]
    fn hero_video_sources_render_as_ambient_loops() {
        // A video hero source — primary or slide — synthesizes the same
        // ambient loop as `![[clip.mp4|loop]]`: autoplay muted loop, no
        // controls, never a broken `<img src="x.mp4">`.
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("intro.mp4", moss_core::ast::UrlKind::Asset)),
            extra_images: vec![
                moss_core::ast::Url::resolved("b.jpg", moss_core::ast::UrlKind::Asset),
                moss_core::ast::Url::resolved("sea.webm", moss_core::ast::UrlKind::Asset),
            ],
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-slides="3""#), "got: {html}");
        assert_eq!(html.matches("<video").count(), 2, "got: {html}");
        assert_eq!(html.matches("autoplay muted loop playsinline").count(), 2, "got: {html}");
        assert!(!html.contains(r#"<img src="intro.mp4""#), "got: {html}");
        assert!(html.contains(r#"src="b.jpg""#), "image slide intact: {html}");
    }

    /// A plain one-image hero emits none of the optional machinery — no slide
    /// wrapper, no caption, no attribute either of them would add. Every
    /// feature the hero grows has to leave this shape byte-identical.
    #[test]
    fn hero_single_image_markup_stays_bare() {
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::resolved("a.jpg", moss_core::ast::UrlKind::Asset)),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-slides"), "got: {html}");
        assert!(!html.contains("moss-hero-slide"), "got: {html}");
        assert!(!html.contains("data-captioned"), "got: {html}");
        assert!(!html.contains("moss-hero-caption"), "got: {html}");
        assert!(html.trim_end().ends_with("</section>"), "got: {html}");
    }

    #[test]
    fn format_data_width_none_yields_empty_string() {
        assert_eq!(format_data_width(None), "");
    }

    #[test]
    fn format_data_width_some_yields_leading_space() {
        // Leading space is critical: the caller splices this fragment
        // directly between two attributes (`class="..."` + `>`); without
        // the space the result would collide with the preceding attr.
        assert_eq!(
            format_data_width(Some("screen")),
            r#" data-width="screen""#
        );
    }

    #[test]
    fn render_hero_html_typed_with_width_screen_emits_data_width() {
        let args = moss_core::ast::HeroShortcode {
            width: Some("screen".to_string()),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            html.contains(r#"data-width="screen""#),
            "got: {html}"
        );
        assert!(html.contains(r#"class="moss-hero""#), "got: {html}");
    }

    #[test]
    fn render_hero_html_typed_default_omits_data_width() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            !html.contains("data-width"),
            "default should omit data-width, got: {html}"
        );
    }

    #[test]
    fn render_hero_html_typed_plate_class_emits_data_fit() {
        // `:::hero {.plate}` — the author writes the class, moss reads it
        // and emits the canonical `data-fit="plate"` attribute so the
        // theme never has to know the internal trigger.
        let args = moss_core::ast::HeroShortcode {
            classes: "plate".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-fit="plate""#), "got: {html}");
    }

    #[test]
    fn render_hero_html_typed_default_omits_data_fit() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-fit"), "got: {html}");
    }

    #[test]
    fn render_hero_html_typed_plate_among_other_classes_still_detected() {
        // The trigger is a token match, not equality — `.plate` combined
        // with a site-specific class must still be detected.
        let args = moss_core::ast::HeroShortcode {
            classes: "landing plate".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-fit="plate""#), "got: {html}");
        assert!(html.contains("landing"), "raw class list still passes through: {html}");
    }

    // Grid renders via `PipelineHooks::render_shortcode` → DefaultHooks
    // Grid arm in `crates/moss-core/src/ast/hooks.rs`. Test coverage
    // for the AST-level Grid shape lives in `moss-core` lib tests.

    /// A hero over `header.png` whose words are one picture, `photo.jpg`, with its
    /// dimensions known so it takes the synth path.
    fn hero_with_a_photo_in_its_words(
        classes: &str,
    ) -> (crate::build::media::dimensions::MediaDimensionLookup, moss_core::ast::HeroShortcode) {
        use crate::build::media::dimensions::MediaDimensionLookup;
        use moss_core::ast::{Block, HeroShortcode, Inline, ResolvedUrl, Url, UrlKind};
        let meta = crate::types::content::MediaMetadata {
            is_animated: false,
            path: "photo.jpg".to_string(),
            file_type: "jpg".to_string(),
            size: 0,
            modified: None,
            // Wide enough to produce srcset rungs, so the ladder (and its
            // `sizes=`) is exercised rather than the single-URL shape.
            dimensions: Some((2400, 1200)),
            dominant_color: Some("#123456".to_string()),
            lqip_data_uri: Some("data:image/jpeg;base64,zzz".to_string()),
        };
        let lookup = MediaDimensionLookup::new(&[meta], &[], &std::collections::HashMap::new(), None, &Default::default());
        let args = HeroShortcode {
            overlay: vec![Block::Figure {
                image: Inline::Image {
                    src: Url::Resolved(ResolvedUrl::new("photo.jpg", UrlKind::Asset)),
                    alt: String::new(),
                    title: None,
                    is_wikilink: true,
                    wikilink_pothole: None,
                    size: None,
                },
                caption: None,
                width: None,
                align: None,
                class_names: Vec::new(),
                display: moss_core::media::parse_media_attrs("cover left").display(),
                italic_caption: false,
                link: None,
            }],
            image: Some(Url::Resolved(ResolvedUrl::new("header.png", UrlKind::Asset))),
            classes: classes.to_string(),
            ..Default::default()
        };
        (lookup, args)
    }

    /// A picture among an opening hero's words is on the first screen; loaded lazily it
    /// paints late, after the web fonts. A closing hero's is at the foot of the page.
    #[test]
    fn a_picture_in_an_opening_heros_words_loads_with_priority() {
        let (lookup, args) = hero_with_a_photo_in_its_words("");
        let html = render_hero_html_typed(&args, Some(&lookup), None, None, crate::i18n::Language::En, None);
        let words = &html[html.find("moss-hero-content").expect("the hero has words")..];
        assert!(words.contains(r#"loading="eager" fetchpriority="high""#), "got: {words}");

        let (lookup, args) = hero_with_a_photo_in_its_words("moss-hero-closing");
        let html = render_hero_html_typed(&args, Some(&lookup), None, None, crate::i18n::Language::En, None);
        let words = &html[html.find("moss-hero-content").expect("the hero has words")..];
        assert!(words.contains(r#"loading="lazy""#), "got: {words}");
        assert!(!html.contains("fetchpriority"), "got: {html}");
    }

    /// The overlay is rendered by `render_hero_html_typed` with a PRIMED
    /// snapshot, so the embed's fit/position must survive the synth path
    /// (`ImageRenderOptions.extra_attrs`) and not just the bare-`<img>`
    /// fallback — the two are different code.
    #[test]
    fn hero_overlay_embed_keeps_display_words_through_the_synth_path() {
        let (lookup, args) = hero_with_a_photo_in_its_words("");
        let html = render_hero_html_typed(&args, Some(&lookup), None, None, crate::i18n::Language::En, None);
        assert!(
            html.contains("<picture"),
            "a primed snapshot must take the synth path, not the bare fallback; got: {html}"
        );
        assert!(
            html.contains("object-fit:cover;object-position:left"),
            "hero overlay embed must keep its sizing style on the synth path; got: {html}"
        );
        // The synthesizer suppresses its own LQIP `style=` when the embed
        // supplies one, so the two declarations cannot collide.
        assert_eq!(
            html.matches(" style=").count(),
            1,
            "exactly one style= on the overlay image; got: {html}"
        );
    }

    #[test]
    fn hero_overlay_heading_has_no_permalink_anchor() {
        // Headings inside :::hero are visual titles; the moss-heading-anchor
        // permalink link must not appear (a real site's main.md regression).
        use moss_core::ast::{parse, HeroShortcode, Url};
        let overlay_md = "# Understanding climate extremes\n\nSubtitle prose.";
        let parsed = parse(overlay_md);
        let args = HeroShortcode {
            overlay: parsed.blocks,
            image: Some(Url::Resolved(moss_core::ast::ResolvedUrl {
                href: "header.png".to_string(),
                kind: moss_core::ast::UrlKind::Asset,
            })),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            !html.contains("moss-heading-anchor"),
            "hero heading must not carry a permalink anchor; got: {html}"
        );
        assert!(
            html.contains(r#"id="understanding-climate-extremes""#),
            "hero heading must still carry its id for anchor links; got: {html}"
        );
    }

    #[test]
    fn only_a_paragraph_of_links_is_the_heros_row_of_buttons() {
        use moss_core::ast::{parse, HeroShortcode};
        let overlay = "[Notes](/notes/) runs on into a sentence.\n\n[Visit](/visit/)\n[Write](/write/)";
        let mut doc = parse(overlay);
        moss_core::ast::visit_urls_mut(&mut doc, |u| {
            if let moss_core::ast::Url::Unresolved(s) = u {
                *u = moss_core::ast::Url::resolved(s.clone(), moss_core::ast::UrlKind::External);
            }
        });
        let args = HeroShortcode { overlay: doc.blocks, ..Default::default() };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert_eq!(html.matches(r#"<p class="moss-hero-actions">"#).count(), 1, "{html}");
        let row = &html[html.find("moss-hero-actions").unwrap()..];
        assert!(row.contains("Visit") && row.contains("Write") && !row.contains("Notes"), "{html}");
    }

    #[test]
    fn render_hero_html_typed_emits_source_range_when_source_line_given() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, Some(5), None, crate::i18n::Language::En, None);
        assert!(
            html.contains(r#"data-source-range="5-5""#),
            "hero with source_line=Some(5) and no fence length should emit a point range, got: {html}"
        );
        let args = moss_core::ast::HeroShortcode {
            source: moss_core::ast::ShortcodeSource { extra_lines: 5, fragments: vec![] },
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, Some(2), None, crate::i18n::Language::En, None);
        assert!(
            html.contains(r#"data-source-range="2-7""#),
            "hero range runs from the opening fence to the closing fence, got: {html}"
        );
    }

    #[test]
    fn render_hero_html_typed_omits_source_range_when_none() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(
            !html.contains("data-source-range"),
            "hero with source_line=None should not emit data-source-range, got: {html}"
        );
    }

    #[test]
    fn render_hero_emits_cover_color_css_var_when_dominant_color_provided() {
        let args = moss_core::ast::HeroShortcode {
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, Some("hsla(212, 14%, 29%, 1)"), crate::i18n::Language::En, None);
        assert!(html.contains("data-cover-color"), "section must carry data-cover-color, got: {html}");
        assert!(
            html.contains("--item-cover-color: hsla(212, 14%, 29%, 1)"),
            "section must carry --item-cover-color with the dominant color, got: {html}"
        );
        assert!(!html.contains("--moss-hero-mobile-bg"), "must not emit old var, got: {html}");
        assert!(!html.contains("--moss-hero-mobile-color"), "must not emit old companion var, got: {html}");
    }

    #[test]
    fn render_hero_no_css_vars_when_no_dominant_color() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("--item-cover-color"), "got: {html}");
        assert!(!html.contains("data-cover-color"), "got: {html}");
    }

    #[test]
    fn render_hero_tags_a_pale_image_for_a_stronger_scrim() {
        // A near-white hero photo leaves white overlay text far under AA with
        // the default scrim; CSS keys the stronger ramp off this attribute.
        let html = hero_html_with_cover_color("#EDF6F4");
        assert!(
            html.contains(r#"data-hero-tone="light""#),
            "pale hero must be tagged light, got: {html}"
        );
    }

    #[test]
    fn render_hero_leaves_a_dark_image_untagged() {
        // The default scrim already carries white type here, and tagging would
        // darken two-thirds of an image that needed no help.
        let html = hero_html_with_cover_color("#1B2A38");
        assert!(
            !html.contains("data-hero-tone"),
            "dark hero must keep the default scrim, got: {html}"
        );
    }

    #[test]
    fn render_hero_image_only_is_never_tone_tagged() {
        // No overlay text means no scrim at all, so tone is meaningless.
        let lookup = lookup_with_color("/img.png", "#EDF6F4");
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::Resolved(moss_core::ast::ResolvedUrl {
                href: "/img.png".to_string(),
                kind: moss_core::ast::UrlKind::Asset,
            })),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, Some(&lookup), None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-hero-tone"), "got: {html}");
    }

    fn lookup_with_color(
        href: &str,
        raw: &str,
    ) -> crate::build::media::dimensions::MediaDimensionLookup {
        let img = crate::types::content::MediaMetadata {
            path: href.trim_start_matches('/').to_string(),
            file_type: "png".to_string(),
            dominant_color: Some(raw.to_string()),
            ..Default::default()
        };
        crate::build::media::dimensions::MediaDimensionLookup::new(
            &[img],
            &[],
            &std::collections::HashMap::new(),
            None,
            &Default::default(),
        )
    }

    fn hero_html_with_cover_color(raw: &str) -> String {
        let lookup = lookup_with_color("/img.png", raw);
        let args = moss_core::ast::HeroShortcode {
            image: Some(moss_core::ast::Url::Resolved(moss_core::ast::ResolvedUrl {
                href: "/img.png".to_string(),
                kind: moss_core::ast::UrlKind::Asset,
            })),
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        render_hero_html_typed(&args, Some(&lookup), None, None, crate::i18n::Language::En, None)
    }

    #[test]
    fn render_hero_overlay_mode_emits_data_mobile() {
        let args = moss_core::ast::HeroShortcode {
            mobile: Some("overlay".to_string()),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-mobile="overlay""#), "got: {html}");
    }

    #[test]
    fn render_hero_overlay_mode_suppresses_cover_color_even_with_color() {
        let args = moss_core::ast::HeroShortcode {
            mobile: Some("overlay".to_string()),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, Some("hsla(0, 50%, 20%, 1)"), crate::i18n::Language::En, None);
        assert!(!html.contains("--item-cover-color"), "overlay must suppress cover color var, got: {html}");
        assert!(!html.contains("data-cover-color"), "overlay must suppress data attr, got: {html}");
    }

    #[test]
    fn render_hero_default_omits_data_mobile() {
        let args = moss_core::ast::HeroShortcode::default();
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-mobile"), "got: {html}");
    }

    #[test]
    fn render_hero_header_over_emits_data_header() {
        let args = moss_core::ast::HeroShortcode {
            header: Some("over".to_string()),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-header="over""#), "got: {html}");
    }

    #[test]
    fn render_hero_align_end_emits_data_align() {
        let args = moss_core::ast::HeroShortcode {
            align: Some("end".to_string()),
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-align="end""#), "got: {html}");
    }

    #[test]
    fn render_hero_default_omits_data_align() {
        let args = moss_core::ast::HeroShortcode {
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-align"), "got: {html}");
    }

    #[test]
    fn render_hero_align_center_emits_data_align() {
        let args = moss_core::ast::HeroShortcode {
            align: Some("center".to_string()),
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(html.contains(r#"data-align="center""#), "got: {html}");
    }

    #[test]
    fn render_hero_unknown_align_omits_data_align() {
        let args = moss_core::ast::HeroShortcode {
            align: Some("middle".to_string()),
            overlay: vec![moss_core::ast::Block::Paragraph(vec![
                moss_core::ast::Inline::Text("Text".to_string()),
            ])],
            overlay_text: "Text".to_string(),
            ..Default::default()
        };
        let html = render_hero_html_typed(&args, None, None, None, crate::i18n::Language::En, None);
        assert!(!html.contains("data-align"), "got: {html}");
    }

    /// A lookup whose registry holds `clip.poster.jpg`, as it does once an
    /// earlier build cut the still.
    fn lookup_with_poster(registry: &crate::types::assets::AssetRegistry) -> crate::build::media::dimensions::MediaDimensionLookup {
        registry.set_pending("clip.poster.jpg".to_string(), None, None);
        registry.set_ready("clip.poster.jpg".to_string());
        crate::build::media::dimensions::MediaDimensionLookup::new(&[], &[], &std::collections::HashMap::new(), Some(registry), &Default::default())
    }

    fn hero_html(args: &moss_core::ast::HeroShortcode, lookup: &crate::build::media::dimensions::MediaDimensionLookup) -> String {
        render_hero_html_typed(args, Some(lookup), None, None, crate::i18n::Language::En, None)
    }

    fn media(href: &str) -> moss_core::ast::Url {
        moss_core::ast::Url::resolved(href, moss_core::ast::UrlKind::Asset)
    }

    #[test]
    fn a_hero_ambient_video_takes_the_full_size_poster() {
        let registry = crate::types::assets::AssetRegistry::new();
        let lookup = lookup_with_poster(&registry);
        let args = moss_core::ast::HeroShortcode { image: Some(media("clip.mp4")), ..Default::default() };
        let html = hero_html(&args, &lookup);
        assert!(html.contains(r#"poster="clip.poster.jpg""#), "got: {html}");
        assert!(!html.contains(r#"poster="clip.thumb.jpg""#), "got: {html}");
    }

    #[test]
    fn a_hero_rotations_video_slide_takes_the_full_size_poster() {
        let registry = crate::types::assets::AssetRegistry::new();
        let lookup = lookup_with_poster(&registry);
        let args = moss_core::ast::HeroShortcode {
            image: Some(media("a.jpg")),
            extra_images: vec![media("clip.mp4")],
            ..Default::default()
        };
        let html = hero_html(&args, &lookup);
        assert!(html.contains(r#"poster="clip.poster.jpg""#), "got: {html}");
    }

    #[test]
    fn every_slide_of_a_hero_sequence_takes_the_full_size_poster() {
        let registry = crate::types::assets::AssetRegistry::new();
        let lookup = lookup_with_poster(&registry);
        // The same clip twice: the first slide is the primary, the second an
        // extra, and the two are rendered by different call sites.
        let args = moss_core::ast::HeroShortcode {
            image: Some(media("clip.mp4")),
            extra_images: vec![media("clip.mp4")],
            ..Default::default()
        };
        let html = hero_html(&args, &lookup);
        assert!(html.contains("data-sequence"), "got: {html}");
        assert_eq!(html.matches(r#"poster="clip.poster.jpg""#).count(), 2, "got: {html}");
    }

    #[test]
    fn a_hero_names_no_poster_the_build_has_not_cut() {
        let registry = crate::types::assets::AssetRegistry::new();
        let lookup = crate::build::media::dimensions::MediaDimensionLookup::new(&[], &[], &std::collections::HashMap::new(), Some(&registry), &Default::default());
        let args = moss_core::ast::HeroShortcode { image: Some(media("clip.mp4")), ..Default::default() };
        let html = hero_html(&args, &lookup);
        assert!(html.contains(r#"poster="clip.thumb.jpg""#), "got: {html}");
        assert!(!html.contains("poster.jpg"), "got: {html}");
    }

    #[test]
    fn format_class_attr_without_extra() {
        assert_eq!(format_class_attr("moss-grid", ""), r#"class="moss-grid""#);
    }

    #[test]
    fn format_class_attr_with_extra() {
        assert_eq!(
            format_class_attr("moss-grid", "profiles featured"),
            r#"class="moss-grid profiles featured""#
        );
    }
}
