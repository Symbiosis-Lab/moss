//! Image HTML synthesizer — the single entry point for emitting `<img>` /
//! `<picture>` markup in moss output.
//!
//! The architectural principle: structural HTML decisions are made at the
//! typed-data layer (pulldown-cmark events, shortcode AST, typed component
//! props), with all three call sites converging on the function in this
//! module. Regex post-passes are reserved for non-markdown-origin attribute
//! injection only.
//!
//! The byte-shape contract is captured by snapshot tests at the bottom of
//! this file; any change to attribute order, quoting, or whitespace must
//! update them deliberately. The synthesizer owns every `<picture>` wrap in
//! moss output; `add_image_placeholder_attributes` is only the
//! attribute-injection seam for the carve-outs below.
//!
//! # Carve-outs: bare `<img>` emitters not routed through the synthesizer
//!
//! Four emission paths land bare `<img>` HTML in the output stream that
//! does NOT flow through `synthesize_image_html`. They rely on the regex
//! post-pass (`build/media/placeholder.rs::add_image_placeholder_attributes`)
//! for attribute injection (dims/loading/decoding/LQIP). None of them
//! are bugs — each has a documented architectural reason to stay outside
//! the synthesizer:
//!
//! - **Site logo** (`build/components/nav.rs::render_logo`) — themed UI
//!   affordance, not content. The logo has its own CSS sizing
//!   (`.site-logo { height: 1.8em }`) and does not participate in
//!   LQIP/dims/WebP-variant rendering.
//! - **RSS read-tracking pixel** (`build/feeds/rss.rs`) — 1×1 `<img>` not
//!   rendered visibly; the synthesizer's dims fallback (800×600) and LQIP
//!   would be wrong for this case.
//! - **Email body images** (`infra/newsletter.rs`) — email clients (Gmail,
//!   Outlook, Apple Mail) do not consistently support `<picture>` or
//!   `data-placeholder-src`-driven hydration. Keep flat for cross-client
//!   degradation.
//! - **Raw HTML `<img>` in markdown source** — author-written
//!   `<img src="...">` literally embedded in `.md` files. pulldown-cmark
//!   emits these as `Event::Html` opaque pass-through, so they never reach
//!   `Tag::Image` and are not a moss-controlled emitter. Treated as user
//!   input, the markdown HTML is opaque to the synthesizer and gets only
//!   the additive attribute injection pass.
//!
//! Photography/video gallery thumbnails and the review colophon cover
//! (`build/features/review.rs::render_colophon`) go through the synthesizer
//! with `ImageContext::FolderCardCover` (container-bounded thumbnail
//! semantics).
//!
//! The four carve-outs above are flagged so future maintenance does not drop
//! their attribute injection: `add_image_placeholder_attributes` provides
//! additive attrs only, for these bare-img paths.

use crate::asset_paths::{
    deployed_width, is_heif_source_ext, is_ladder_source_ext, is_scroll_shape, is_webp_source_ext, offered_rungs,
    to_webp, to_webp_rung, PLAIN_SRC_MAX_WIDTH,
};
use crate::asset_snapshot::{AssetSnapshot, FALLBACK_HEIGHT, FALLBACK_WIDTH};
use crate::contract::sizes as ctx_sizes;
// Same XML-safe escaping used everywhere else in moss for attribute values.
use crate::media::html_escape;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Where the image lives in the document, which determines the wrapper
/// element and attribute set.
///
/// Step-1 implementation supports only `MarkdownInline` (the default emission
/// shape from pulldown-cmark's serializer plus the legacy regex pair's added
/// attributes). Other variants are scaffolded so the call sites in Steps 3-6
/// can pass them without breaking the byte-shape contract; the synthesizer
/// produces the same output for all variants until the wrapper-change step.
///
/// Step 8 (2026-05-17) made these contexts diverge structurally:
/// - `MarkdownStandalone { caption }` → `<figure class="moss-image">…[<figcaption>]…</figure>` wrapper
/// - `MarkdownInline` → bare `<img>` (or `<picture><img></picture>`)
/// - `Hero` → bare `<img>` (the hero shortcode wraps with `<header>`)
/// - `FolderCardCover` → bare `<img>` (`.moss-card-cover > ` wraps)
/// - `Favicon` → bare 16×16 `<img>` with no `<picture>`, no LQIP
///
/// Not `Copy` (the embedded `&str` caption would force a lifetime on
/// every consumer); cloning is cheap (borrow) and the call sites pass by
/// value through the synthesizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageContext<'a> {
    /// Image-only paragraph in markdown — emits `<figure class="moss-image">`
    /// around the synthesized `<picture>`/`<img>` output. Used by
    /// `transform_events`'s three caption-pattern branches:
    ///
    /// - **image+emphasis**: `![alt](src) *caption*` — `caption = Some(emphasis_text)`
    /// - **separate-emphasis**: image-only paragraph followed by emphasis-
    ///   only paragraph — `caption = Some(emphasis_text)`
    /// - **implicit figure**: image-only paragraph with non-empty alt and
    ///   `[site].implicit_figure = true` — `caption = Some(alt_text)`
    ///
    /// `caption = None` means "figure wrap but no `<figcaption>`" (reserved
    /// for future callers that want the wrapper structurally without prose).
    ///
    /// `width = Some("body|wide|page|screen")` emits `data-width="..."` on
    /// the outer `<figure>` element per spec § P9. `None` omits the
    /// attribute entirely so themes can target the absence via
    /// `:not([data-width])`. `full` aliases to `screen` upstream — values
    /// reaching this struct are already in canonical value-space.
    MarkdownStandalone {
        caption: Option<&'a str>,
        width: Option<&'a str>,
        /// Editorial runaround alignment, surfaced as a CSS class on the
        /// outer `<figure>`. The dispatcher
        /// passes `Some("moss-align-left")` / `Some("moss-align-right")`
        /// when the markdown image's title carries `moss:align=left|right`.
        /// `None` omits the class.
        align: Option<&'a str>,
        /// Arbitrary CSS class names from `moss:classes="foo bar"` title
        /// params. Each entry is appended to the figure's
        /// `class="moss-image …"` attribute, space-separated. Empty slice
        /// leaves the class list at its default (`moss-image`).
        class_names: &'a [String],
        /// Arbitrary `key="value"` HTML attributes from leftover
        /// `moss:` title params. The dispatcher passes
        /// every param that isn't a known field (kind/width/align/classes)
        /// through here so future params propagate without code changes.
        /// Keys are emitted in BTreeMap order for stable byte shape.
        /// Empty map emits no extra attributes.
        extra_attrs: &'a BTreeMap<String, String>,
    },
    /// Image inside prose, a list, a table cell, or a callout body.
    /// Always emits bare `<img>` or `<picture><img></picture>`.
    MarkdownInline,
    /// `:::hero` shortcode body image. The hero wrapper handles layout.
    ///
    /// `plate: true` is the `:::hero {.plate}` variant (2026-09-11): the
    /// image must render whole, never cropped, never upscaled past its
    /// delivered pixels — shown at up to its full deployed width rather
    /// than clamped to the viewport-derived default. `sizes=` has to say
    /// so or the srcset ladder starves it into a blurry upscale (see
    /// `ctx_sizes::SIZES_HERO_PLATE`). Detected from the shortcode's raw
    /// class list via `hero_is_plate` — a theme never spells `data-fit`
    /// itself, it just writes `{.plate}`.
    Hero { plate: bool },
    /// Folder-card cover or child-summary cover image.
    FolderCardCover,
    /// Favicon for a link-preview card. Bare 16×16 `<img>`, no `<picture>`,
    /// no LQIP, no responsive variants.
    Favicon,

    /// Site-header / nav logo.
    /// Bare `<img>` with `class="site-logo"`, no LQIP, no `<picture>`, no
    /// `loading="lazy"` (logo is above-the-fold). CSS handles sizing
    /// (`.site-logo { height: 1.8em }`).
    SiteLogo,
    /// RSS read-tracking pixel.
    /// 1×1 invisible `<img>`. No `loading="lazy"` (the pixel must fire on
    /// read for tracking). No LQIP, no `<picture>`.
    TrackingPixel,
    /// Newsletter email body
    /// image. Email-client-safe HTML subset: no `<picture>`, no `data-*`,
    /// inline `style="display:block;max-width:100%;height:auto"` for
    /// responsive email layouts. Explicit dims when known (callers pass
    /// `Option<u32>` for width/height; missing → omit per email-client
    /// tolerance).
    EmailBody {
        width: Option<u32>,
        height: Option<u32>,
    },

    /// `:::gallery` body image. Below-the-fold thumbnail (`loading="lazy"`); same `<picture>`/dims/LQIP byte
    /// shape as `MarkdownInline`. The outer `.moss-gallery-item` wrapper
    /// is owned by the gallery shortcode's `DefaultHooks` impl in
    /// `crates/moss-core/src/ast/hooks.rs`; this variant emits just the
    /// inner `<picture><img></picture>` / `<img>` shape so the wrapper
    /// can sit around it.
    ///
    /// Distinct from `MarkdownInline` so the gallery's per-item style
    /// passthrough (object-position from `MediaAttrs`) has a typed home
    /// to evolve into; today both contexts produce the same inner byte
    /// shape via `synthesize_inner`. `columns` is the gallery's author
    /// count, which decides its `sizes=` (`sizes_for_gallery`).
    GalleryThumb { columns: Option<u32> },

    /// Bare `<img>` emission with no `<picture>` wrap, no `<source>`, no LQIP, no width/height, no `loading` attr.
    /// Used by the hero typed-renderer fallback path
    /// (`typed_renderers.rs::render_hero_html_typed`) when no manifest
    /// (`MediaDimensionLookup`) is in scope — i.e. test / fragment-render
    /// paths where `AssetRegistry::set_pending` has NOT been called for
    /// the source's `.webp` companion.
    ///
    /// The asset-publish invariant (see `.claude/CLAUDE.md` § "Asset
    /// publish invariant") requires us to NEVER emit a
    /// `<source srcset="*.webp">` for an unregistered variant — the
    /// preview server cannot return placeholder bytes for an URL that
    /// AssetRegistry doesn't know about, and `<picture>` does not recover
    /// from a chosen-source 404. `HeroBare` is the explicit opt-out for
    /// code paths that run before set_pending.
    ///
    /// The byte shape mirrors the pre-Phase-2E fallback exactly:
    /// `<img src="X" alt="Y"[ STYLE] />` where `STYLE` is the inline
    /// style fragment (already escaped) threaded through
    /// [`ImageRenderOptions::extra_attrs`] by the caller. The `class` and
    /// `loading` options are ignored — the hero `<header>` wraps and CSS
    /// handles loading priority.
    HeroBare,
}

/// Whether a `:::hero`'s raw class list (`HeroShortcode::classes` /
/// `HeroArgs::classes`, space-separated, exactly what the author wrote in
/// `{.foo .bar}`) names the `plate` variant. The sole place that
/// interprets the token — callers pass the result into `ImageContext::Hero
/// { plate }` and into the `data-fit="plate"` attribute, so `.plate`
/// itself never has to appear in emitted HTML or theme CSS.
pub fn hero_is_plate(classes: &str) -> bool {
    classes.split_ascii_whitespace().any(|t| t == "plate")
}

/// When the browser fetches a picture.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Loading {
    /// `loading="lazy"`: as it nears the viewport.
    #[default]
    Lazy,
    /// `loading="eager"`: with the page, for a picture likely on the first screen.
    Eager,
    /// `loading="eager" fetchpriority="high"`: the page's one most important picture.
    Priority,
}

impl Loading {
    /// The `loading` attribute, and `fetchpriority` for the priority picture, with a leading space.
    pub fn attrs(self) -> &'static str {
        match self {
            Loading::Lazy => r#" loading="lazy""#,
            Loading::Eager => r#" loading="eager""#,
            Loading::Priority => r#" loading="eager" fetchpriority="high""#,
        }
    }
}

/// Optional rendering attributes a caller may pass. The defaults give a lazy
/// picture with no extra style or classes.
#[derive(Debug, Default, Clone)]
pub struct ImageRenderOptions<'a> {
    pub loading: Loading,
    /// CSS classes to add to the inner `<img>`. Used by link-preview
    /// favicons (`link-preview-favicon`) and similar UI affordances.
    pub class: Option<&'a str>,
    /// Raw extra HTML attribute fragment appended after the standard
    /// attribute block (a `title`, a `data-*` annotation), never a `style`:
    /// that is [`Self::display`]'s. The caller HTML-escapes the values.
    pub extra_attrs: Option<&'a str>,
    /// How the picture fills its frame. Its declarations share the one `style`
    /// attribute with the placeholder; its fit is also published as `data-fit`
    /// for a stylesheet to key on.
    pub display: crate::media::ImageDisplay,
    /// A percent width (`40%`), declared after the display words.
    pub percent: Option<&'a str>,
    /// The frames that crop this picture, each with the shape the build itself wrote where
    /// it is not the stylesheet's own: a marked area is placed for each one.
    pub frames: &'a [(crate::media::FrameKind, Option<f64>)],
    /// Inputs to the `sizes=` table (`sizes_for`) for a body image: the
    /// enclosing grid cell's scope ([`crate::contract::sizes::sizes_for_grid_cell`]),
    /// the figure's raw `data-width` token (for `MarkdownInline`; a
    /// `MarkdownStandalone` carries its own), and whether the page is vertical.
    pub grid_cell_sizes: Option<&'a str>,
    pub data_width: Option<&'a str>,
    pub vertical: bool,
    /// Whether to tag an extreme-aspect source `data-aspect="scroll"`
    /// (`asset_paths::is_scroll_shape`) for the default handscroll/hanging-
    /// scroll presentation in site.css / vertical.css. Set by body-image
    /// caller (`MarkdownInline`) only, and ignored
    /// inside a grid card (`grid_cell_sizes` set) — Hero,
    /// GalleryThumb and FolderCardCover already have their own dedicated
    /// extreme-aspect handling (`data-fit="plate"`, fixed crop boxes) and
    /// must not also pick up the body-image default.
    pub scroll_shape: bool,
    /// The size the author wrote (`![Org|120](logo.svg)`): it replaces the
    /// intrinsic `width`/`height`, and a sized picture is never a scroll.
    pub pixels: Option<crate::media::Pixels>,
}

/// Synthesize the HTML for an image reference.
///
/// `src` is the resolved URL as it should appear in `<img src=>` (already
/// passed through the link resolver and dir_overrides for CJK sites).
///
/// `alt` is the accessible name. Empty string is permitted for decorative
/// images; callers in WCAG-sensitive contexts should pass meaningful text.
///
/// `assets` is the [`AssetSnapshot`] holding pre-fetched per-path dimensions,
/// LQIP data URIs, dominant colors, and registered variant kinds (WebP/AVIF).
/// Callers that don't have a populated snapshot (test/fragment-render paths)
/// pass `&AssetSnapshot::new()`; the synthesizer then emits fallback dims
/// (800×600) and no LQIP/color style.
///
/// `context` and `options` describe the call site. `Favicon` short-circuits
/// to a 16×16 bare `<img>` (no manifest, no LQIP, no `<picture>`).
///
/// Byte-shape contract:
///
/// - With no `<picture>` wrap (non-raster):
///   `<img src="X" width="W" height="H" loading="lazy" style="…" alt="Y" />`
/// - Raster originals (png/jpg/jpeg):
///   `<picture><source srcset="X.webp" type="image/webp"><img src="X" width="W" height="H" loading="lazy" style="…" alt="Y" /></picture>`
/// - Inline style is `background-image:url(LQIP);background-size:cover` when
///   the snapshot has LQIP; `background-color:#RRGGBB` when only dominant
///   color is available; absent when neither.
/// - [`ImageRenderOptions::loading`] sets `loading=` and `fetchpriority=`.
pub fn synthesize_image_html(
    src: &str,
    alt: &str,
    assets: &AssetSnapshot,
    context: ImageContext<'_>,
    options: &ImageRenderOptions<'_>,
) -> String {
    // Favicon short-circuit: hardcoded 16×16, no snapshot lookup, no <picture>.
    // `assets` is intentionally unused — favicons are UI affordances that
    // never participate in the variant manifest.
    if matches!(context, ImageContext::Favicon) {
        let class_attr = options
            .class
            .map(|c| format!(r#" class="{}""#, html_escape(c)))
            .unwrap_or_default();
        return format!(
            r#"<img{} src="{}" width="16" height="16" alt="{}">"#,
            class_attr,
            html_escape(src),
            html_escape(alt),
        );
    }

    // The site logo short-circuits before synthesize_inner (which assumes the
    // standard <picture>/LQIP/dims pipeline): bare `<img>` with
    // `class="site-logo"`, no `<picture>`, no LQIP, no `loading="lazy"` —
    // the logo is above-the-fold; CSS handles sizing
    // (`.site-logo { height: 1.8em }`). Attribute order
    // (`class`, `src`, `alt`, `aria-hidden`) is part of the byte shape, with
    // `width`/`height` between `src` and `alt` when the snapshot knows the
    // logo's size, so the header does not move when the image arrives.
    if matches!(context, ImageContext::SiteLogo) {
        // `extra_attrs` rides directly after `class` (the editor preview's
        // `data-source-fm="logo"` annotation); `None` keeps the byte shape.
        let extra = options
            .extra_attrs
            .map(|a| format!(" {a}"))
            .unwrap_or_default();
        let dim_attrs = lookup_dims(assets, src)
            .map(|(w, h)| format!(r#" width="{w}" height="{h}""#))
            .unwrap_or_default();
        return format!(
            r#"<img class="site-logo"{} src="{}"{} alt="{}" aria-hidden="true">"#,
            extra,
            html_escape(src),
            dim_attrs,
            html_escape(alt),
        );
    }
    if matches!(context, ImageContext::TrackingPixel) {
        // Phase 2C: RSS read-tracking pixel. 1×1 invisible <img>.
        // NO loading="lazy" — the pixel must fire on read for tracking.
        // NO LQIP, NO <picture>, NO alt text (empty alt for invisible
        // decoration). Self-closing form because this commonly lands in
        // RSS feed XML (CDATA-wrapped <description>).
        return format!(
            r#"<img src="{}" alt="" width="1" height="1" />"#,
            html_escape(src),
        );
    }
    if matches!(context, ImageContext::HeroBare) {
        // No-snapshot hero fallback. Byte shape:
        // `<img src="X" alt="Y"[ STYLE] />`. `assets` is intentionally
        // unused (the caller passes an empty snapshot via the no-
        // manifest branch); the snapshot is part of the signature only
        // for symmetry with the other contexts. `options.class` and
        // `options.loading` are ignored — hero chrome (CSS / `<header>`)
        // handles styling and loading priority.
        //
        // The inline `style=` fragment is threaded through
        // `options.extra_attrs` (the caller pre-escapes the value and
        // omits the leading space, matching the extra_attrs contract —
        // the synthesizer prepends a single space).
        let extra = options
            .extra_attrs
            .map(|s| format!(" {}", s))
            .unwrap_or_default();
        return format!(
            r#"<img src="{}" alt="{}"{}{} />"#,
            html_escape(src),
            html_escape(alt),
            display_attrs(None, options.display, options.percent, Vec::new()),
            extra,
        );
    }
    if let ImageContext::EmailBody { width, height } = context {
        // Phase 2D (2026-05-25): email-client-safe <img> for newsletter body
        // images. Email clients do NOT support <picture>, do NOT support
        // data-* attributes, and frequently strip <style> blocks — inline
        // `style=` on <img> plus explicit width/height attrs is the
        // cross-client minimum for responsive layouts. width/height are
        // Option<u32>: omitted when unknown (e.g. remote URLs that aren't in
        // AssetSnapshot). Email clients tolerate missing dims at the cost of
        // a small layout shift.
        let mut dims = String::new();
        if let Some(w) = width {
            dims.push_str(&format!(r#" width="{}""#, w));
        }
        if let Some(h) = height {
            dims.push_str(&format!(r#" height="{}""#, h));
        }
        return format!(
            r#"<img src="{}" alt="{}"{} style="display:block;max-width:100%;height:auto;" />"#,
            html_escape(src),
            html_escape(alt),
            dims,
        );
    }

    // Step 8: the inner `<img>` / `<picture>` is shape-equivalent across
    // every non-favicon context. The wrapping `<figure class="moss-image">`
    // and optional `<figcaption>` are the only context-dependent
    // structure. Compute the inner first, then wrap if requested.
    // The scroll decision is made once, here, and handed to both the `sizes=`
    // table and the inner emitter, so the `<img>`'s `data-aspect`, its
    // container and its `sizes=` cannot disagree about the same source.
    let scroll = scroll_treatment(src, assets, options);
    let sizes_value = sizes_for(src, assets, &context, options, scroll);
    // `auto` binds only on a lazy image, and Chromium reads an eager image's
    // `auto,` lead as `100vw` instead of skipping to the next entry.
    let sizes_value = match sizes_value.strip_prefix("auto, ") {
        Some(rest) if options.loading != Loading::Lazy => std::borrow::Cow::Owned(rest.to_owned()),
        _ => sizes_value,
    };
    let inner = synthesize_inner(src, alt, assets, options, &sizes_value, scroll);

    match context {
        ImageContext::MarkdownStandalone {
            caption,
            width,
            align,
            class_names,
            extra_attrs,
        } => wrap_in_figure_full(&inner, caption, width, align, class_names, extra_attrs),
        // All other variants are "no outer wrapper" — caller-owned chrome
        // (hero `<header>`, folder card container, link preview anchor)
        // surrounds the bare img/picture output.
        _ => inner,
    }
}

/// Wrap an already-shaped image fragment in the standalone-image
/// figure container.
///
/// `inner_html` is either:
/// - The output of `synthesize_inner` (markdown `Tag::Image` flowing
///   through `synthesize_image_html`), or
/// - A resolve-phase `<img …>` / `<video …>` HTML string emitted by
///   moss-core's wikilink-lowering (`![[file|display-params]]`).
///
/// Output shape:
///
/// - `caption = Some(text)`, `width = None`:
///   ```html
///   <figure class="moss-image"><picture>…<img …></picture>
///   <figcaption>text</figcaption></figure>
///   ```
/// - `caption = None`, `width = Some("screen")`:
///   ```html
///   <figure class="moss-image" data-width="screen"><picture>…<img …></picture></figure>
///   ```
/// - `width = None` omits the attribute entirely so themes can target
///   the absence via `:not([data-width])`. Per spec § P9, `data-width`
///   sits on the wrapper element (here, `<figure>`) rather than the
///   inner `<img>`.
///
/// Caption text is HTML-escaped at the boundary. Future work: allow
/// markdown formatting inside the caption via an explicit
/// `CaptionMarkdown` variant on `ImageContext`.
///
/// `pub(super)` so `build/markdown/pipeline.rs` can call this directly
/// for the raw-HTML media branch of `emit_standalone_figure_image`
/// without duplicating the wrapper byte shape. The synthesizer is the
/// single source of truth for `<figure class="moss-image">` — when the
/// wrapper class evolves, only this function changes.
pub fn wrap_in_figure(
    inner_html: &str,
    caption: Option<&str>,
    width: Option<&str>,
) -> String {
    // 3-arg shorthand for the raw-HTML media branch in
    // pipeline.rs::emit_standalone_figure_image (wikilink display-keyword
    // images with no align / extra classes / extra attrs). Delegates to the
    // canonical wrapper so the byte shape is defined in one place.
    let empty_classes: &[String] = &[];
    let empty_attrs: BTreeMap<String, String> = BTreeMap::new();
    wrap_in_figure_full(inner_html, caption, width, None, empty_classes, &empty_attrs)
}

/// The attribute that marks one picture of a light/dark pair, `light` or
/// `dark`. A hero's `dark=` and a picture's `dark:` word both write it, and
/// one rule in the stylesheet hides the picture the theme does not show.
pub fn theme_variant_attr(variant: &str) -> String {
    format!(r#"data-hero-variant="{variant}""#)
}

/// Canonical `<figure>`-wrapping function consumed by both `synthesize_image_html`
/// for `MarkdownStandalone` and the 3-arg compatibility shim `wrap_in_figure`.
///
/// Class list assembly: `class="moss-image{ align_class?}{ class_names…}"`.
/// Extra attrs render as `key="escaped_value"` in BTreeMap order, after
/// `data-width=` and before the inner content.
pub(super) fn wrap_in_figure_full(
    inner_html: &str,
    caption: Option<&str>,
    width: Option<&str>,
    align: Option<&str>,
    class_names: &[String],
    extra_attrs: &BTreeMap<String, String>,
) -> String {
    // `width` here is a closed-set &'static str from `match_width_token`
    // ("body" | "wide" | "page" | "screen"). The `html_escape` call is
    // defensive belt-and-braces — it never actually substitutes — and is
    // kept for symmetry with the embed-renderer side's `html_escape_attr`.
    let width_attr = width
        .map(|w| format!(r#" data-width="{}""#, html_escape(w)))
        .unwrap_or_default();

    // Compose the class attribute: `moss-image` first (the structural
    // hook), then the optional align class, then any author-supplied
    // class names. Single space separator keeps the byte shape stable
    // across the empty / align-only / class-only / both permutations.
    let mut class_value = String::from("moss-image");
    if let Some(a) = align {
        class_value.push(' ');
        class_value.push_str(a);
    }
    for cn in class_names {
        if cn.is_empty() {
            continue;
        }
        class_value.push(' ');
        class_value.push_str(cn);
    }
    let class_attr = format!(r#" class="{}""#, html_escape(&class_value));

    // Extra attrs are emitted in BTreeMap order (deterministic byte shape).
    let mut extra = String::new();
    for (k, v) in extra_attrs {
        extra.push(' ');
        extra.push_str(k);
        extra.push_str(r#"=""#);
        extra.push_str(&html_escape(v));
        extra.push('"');
    }

    match caption {
        Some(text) => format!(
            r#"<figure{class}{w}{extra}>{inner}<figcaption>{cap}</figcaption></figure>"#,
            class = class_attr,
            w = width_attr,
            extra = extra,
            inner = inner_html,
            cap = html_escape(text),
        ),
        None => format!(
            r#"<figure{class}{w}{extra}>{inner}</figure>"#,
            class = class_attr,
            w = width_attr,
            extra = extra,
            inner = inner_html,
        ),
    }
}

/// Synthesize the inner `<img>` (or `<picture><img></picture>`) without
/// the standalone-figure wrapper. Shared by every non-favicon context.
///
/// `sizes_value` is the context-resolved `sizes=` attribute value
/// (`contract::sizes`); it is only emitted when the source is wide enough
/// to have ladder rungs — narrow/unknown-dims sources keep the legacy
/// single-URL `<source>` byte shape.
fn synthesize_inner(
    src: &str,
    alt: &str,
    assets: &AssetSnapshot,
    options: &ImageRenderOptions<'_>,
    sizes_value: &str,
    scroll: bool,
) -> String {
    // Phase B (Task 12): a webp SOURCE is already webp — to_webp(src) == src, so
    // a `<picture><source srcset=to_webp(src)>` would emit a `<source>` byte-
    // identical to the inner `<img>` (pointless). Instead, emit the responsive
    // ladder DIRECTLY on the `<img>` via `srcset`+`sizes`. This branch MUST run
    // BEFORE `is_raster_original` — which now also matches webp (webp joined
    // `is_ladder_source_ext` in Phase B) — so webp never falls into the
    // `<picture>` conversion path below.
    //
    // Animated webp gets NO ladder: `assets.is_animated(src)` (scan-derived,
    // Task 9/10) → empty ladder → the base `<img>` is byte-identical to today's
    // bare webp emission. Small / unknown-dims webp is likewise byte-identical.
    // This is the ONLY census site that passes a non-`false` animated flag; the
    // pipeline sites keep `false` (canonical rationale + the EXIF-orientation
    // agreement live on `asset_paths::ladder_rungs`). base_url == src: the served
    // base webp IS the source (`to_webp(src) == src`).
    // `scroll` arrives from the caller, decided once (`scroll_treatment`), so
    // the `<img>`'s own `data-aspect` and its container's cannot disagree.

    // A HEIF draws only in Safari, so its page names its webp encodes alone:
    // the base and rungs in `srcset`, and in `src`, which feeds and email keep,
    // the widest rung up to `PLAIN_SRC_MAX_WIDTH`. When an encode fails, the
    // build's repair falls `src` back to the original.
    if is_heif_source(src) {
        let base = to_webp(src);
        let img_tag = match resolve_ladder(assets, src, false) {
            None => render_img_at(src, &base, alt, assets, options, None, scroll),
            Some((rungs, base_w)) => {
                let srcset = build_srcset(src, &base, &rungs, base_w);
                let plain = if base_w <= PLAIN_SRC_MAX_WIDTH {
                    base
                } else {
                    rungs.iter().rev().find(|&&w| w <= PLAIN_SRC_MAX_WIDTH).map_or(base, |&w| to_webp_rung(src, w))
                };
                render_img_at(src, &plain, alt, assets, options, Some((&srcset, sizes_value)), scroll)
            }
        };
        return wrap_scroll_container(img_tag, scroll, options.vertical);
    }

    if is_webp_source(src) {
        let img_tag = match resolve_ladder(assets, src, lookup_animated(assets, src)) {
            None => render_img_tag(src, alt, assets, options, None, scroll),
            Some((rungs, base_w)) => {
                let srcset = build_srcset(src, src, &rungs, base_w);
                render_img_tag(src, alt, assets, options, Some((&srcset, sizes_value)), scroll)
            }
        };
        return wrap_scroll_container(img_tag, scroll, options.vertical);
    }

    let img_tag = render_img_tag(src, alt, assets, options, None, scroll);

    // `data-aspect="scroll"` lands on the outer `<picture>` too (not just
    // the inner `<img>` render_img_tag already tagged) because horizontal
    // typesetting's CSS needs an element with real DOM containment to make
    // scrollable — an `<img>` has no child content a browser can scroll to
    // reveal, only a container with the (wider) `<img>` as its child does.
    // `tabindex="0"` (keyboard-scrollable, same affordance as
    // `.moss-table-scroll`) is skipped under vertical typesetting: there the
    // image sits in the page's own horizontal scroll with no nested
    // scroller, so a second tab stop would be a pointless one.
    let picture_scroll_attr = scroll_picture_attrs(scroll, options.vertical);

    // For raster originals, always emit <picture><source srcset=X.webp>.
    // This markup is MODE-INDEPENDENT — the on-disk HTML is identical in
    // preview and publish. The webp is encoded in the BACKGROUND for ALL modes
    // (blocking.rs registers the variant Pending; a BackgroundHandle worker
    // runs the encode). Two mechanisms keep the webp URL live without a 404:
    //   • Preview: the server serves the FULL ORIGINAL source bytes (source
    //     passthrough, preview/server/router.rs) for the not-yet-encoded
    //     variant URL, so the first paint is sharp; a Failed encode instead
    //     surfaces a warning SVG (preview/server/placeholder.rs).
    //   • Publish: the seal/persist task AWAITS the background drain barrier
    //     before sealing, so the sealed/deployed generation always contains the
    //     encoded .webp on disk (by construction).
    // So the URL is always live in both modes.
    //
    // We must never emit a <source> that might 404 because a chosen <source>
    // 404 is non-recoverable inside <picture> per HTML spec §
    // "update-the-source-set" + § "update-the-image-data": browser commits to
    // the chosen URL, fetch fails, image state goes to broken, error fires —
    // browser does NOT walk back to the inner <img>.
    //
    // For non-raster sources (svg, favicons via Favicon context), no variant
    // exists; emit the bare <img>.
    //
    // Pattern: explicit promise model.
    if is_raster_original(src) {
        // to_webp(src) inherits the dir_overrides + relative-prefix already
        // applied to `src` by the upstream renderer. Swapping the extension
        // on `src` keeps the emitted URL aligned with the AssetRegistry's
        // registered key (blocking.rs's set_pending uses the same to_webp
        // derivation). It is the `<picture>` base descriptor URL here.
        let srcset_path = to_webp(src);
        // `false`: png/jpg/jpeg are never animated through this path (animated
        // gif/webp never reach `is_raster_original`; APNG is flattened by the
        // base+rung encodes alike). Canonical agreement rationale + the
        // EXIF-orientation agreement: `asset_paths::ladder_rungs` census doc.
        // `resolve_ladder` is `Some` only when rungs exist; unknown dims →
        // `None` → the legacy single-URL `<source>` shape.
        match resolve_ladder(assets, src, false) {
            None => format!(
                r#"<picture{}><source srcset="{}" type="image/webp">{}</picture>"#,
                picture_scroll_attr,
                html_escape(&encode_srcset_url(&srcset_path)),
                img_tag,
            ),
            Some((rungs, base_w)) => {
                let srcset = build_srcset(src, &srcset_path, &rungs, base_w);
                format!(
                    r#"<picture{}><source srcset="{}" type="image/webp" sizes="{}">{}</picture>"#,
                    picture_scroll_attr,
                    html_escape(&srcset),
                    html_escape(sizes_value),
                    img_tag,
                )
            }
        }
    } else {
        // Non-raster (svg, favicons via Favicon context): no `<picture>` of
        // its own, same as the webp-source branch above — wrap it under the
        // same rule if it's scroll-shaped.
        wrap_scroll_container(img_tag, scroll, options.vertical)
    }
}

/// `data-aspect="scroll"` (plus `tabindex="0"` unless `vertical`) for the
/// `<picture>` that IS the scroll container — shared by every call site that
/// needs to decide the outer wrapper's attributes from an already-computed
/// `scroll` bool, so the `is_scroll_shape` dims lookup itself happens in
/// exactly one place ([`synthesize_inner`]'s own `scroll` binding).
fn scroll_picture_attrs(scroll: bool, vertical: bool) -> &'static str {
    if !scroll {
        ""
    } else if vertical {
        r#" data-aspect="scroll""#
    } else {
        r#" data-aspect="scroll" tabindex="0""#
    }
}

/// Wrap a bare `<img>` — a webp source or a non-raster original, neither of
/// which gets a `<picture>` of its own otherwise — in one that exists ONLY
/// to be horizontal typesetting's scroll container (site.css's
/// `data-aspect="scroll"` rule): an `<img>` alone has no child content a
/// browser can scroll to reveal, only a container with the (wider) `<img>`
/// as its child does. Never wraps under vertical typesetting: vertical.css
/// sizes the bare `<img>` directly as part of the page's own scroll, no
/// container needed, so wrapping would only add an inert element. Either
/// way `img_tag` already carries its own `data-aspect` from `render_img_tag`
/// — this only ever adds the container around it.
fn wrap_scroll_container(img_tag: String, scroll: bool, vertical: bool) -> String {
    if scroll && !vertical {
        format!("<picture{}>{}</picture>", scroll_picture_attrs(true, false), img_tag)
    } else {
        img_tag
    }
}

/// Returns true when `src` is a raster original that always gets a webp
/// variant from moss's image pipeline. EMISSION side of the shared ladder
/// gate: extracts `src`'s extension and delegates membership to
/// [`is_ladder_source_ext`] — the ONE predicate the pipeline census sites
/// (registration/encode/sweep/heal) also consume.
///
/// After Phase B (Task 12) this also matches webp, so `synthesize_inner`
/// checks [`is_webp_source`] FIRST and routes webp to the `<img srcset>`
/// branch — a webp reaching THIS predicate's `<picture>` branch would emit a
/// useless `<source>` identical to the inner `<img>`. Reaching here therefore
/// means png/jpg/jpeg in practice (the webp branch already returned).
///
/// Note: this check is extension-only. `collect_images_for_conversion` applies
/// additional content-based filters (e.g. `SkipReason::NotAnImage` for files
/// whose magic bytes don't match the declared format). A file that passes
/// `is_raster_original` here but is filtered by `NotAnImage` will NOT have
/// `set_pending` called for it — the synthesizer still emits a `<picture>`, but
/// its `<source>` webp URL is unregistered, so the preview server falls through
/// to ServeDir and the variant 404s. It does NOT serve the LQIP placeholder —
/// that path is reserved for `set_pending` (Pending) entries. Benign in
/// practice: this only occurs for genuinely corrupt files (e.g. an HTML 404
/// page saved as .png) that are not referenced from content.
fn is_raster_original(src: &str) -> bool {
    src.rsplit_once('.')
        .is_some_and(|(_, ext)| is_ladder_source_ext(ext))
}

fn is_heif_source(src: &str) -> bool {
    src.rsplit_once('.').is_some_and(|(_, ext)| is_heif_source_ext(ext))
}

/// Returns true when `src` is a webp SOURCE (extension `.webp`, case-
/// insensitive). EMISSION side of the webp-vs-conversion split: a webp source
/// carries the responsive ladder directly on `<img srcset>` (no `<picture>`),
/// so `synthesize_inner` tests this before [`is_raster_original`]. Delegates
/// to [`is_webp_source_ext`] — the single extension gate in `asset_paths`.
fn is_webp_source(src: &str) -> bool {
    src.rsplit_once('.')
        .is_some_and(|(_, ext)| is_webp_source_ext(ext))
}

/// Whether a body image gets the handscroll/hanging-scroll treatment: the one
/// decision behind both its `data-aspect="scroll"` tag and its `sizes=` value.
/// A grid card is a small fixed slot where the image should simply be fitted,
/// so an image inside one (`grid_cell_sizes` set) never scrolls.
fn scroll_treatment(src: &str, assets: &AssetSnapshot, options: &ImageRenderOptions<'_>) -> bool {
    options.scroll_shape
        && options.pixels.is_none()
        && options.grid_cell_sizes.is_none()
        && lookup_dims(assets, src).is_some_and(|(w, h)| is_scroll_shape(w, h))
}

/// The `sizes=` value for the srcset ladder — the one place it is decided.
/// Non-body contexts are fixed. A body image takes, on a vertical page, its
/// grid cell's scope (a definite box) else the column height × its aspect —
/// `data-width` is inert there; on a horizontal page, its `data-width` escape
/// band → its grid cell's scope → the content column.
fn sizes_for<'s>(
    src: &str,
    assets: &AssetSnapshot,
    context: &ImageContext<'_>,
    options: &ImageRenderOptions<'s>,
    scroll: bool,
) -> std::borrow::Cow<'s, str> {
    use std::borrow::Cow;
    // A body image tagged `data-aspect="scroll"` renders at up to its own
    // delivered resolution in BOTH writing modes (site.css / vertical.css),
    // never fit to the viewport-derived column `SIZES_BODY`/
    // `sizes_vertical_body` assume below — checked before either context
    // or the vertical branch decides, for the same reason `SIZES_HERO_PLATE`
    // is checked before `SIZES_FULL_BLEED`'s own viewport-relative value.
    if scroll {
        return Cow::Borrowed(ctx_sizes::SIZES_SCROLL);
    }
    let data_width = match context {
        ImageContext::MarkdownStandalone { width, .. } => *width,
        ImageContext::MarkdownInline => options.data_width,
        ImageContext::Hero { plate: true } => return Cow::Borrowed(ctx_sizes::SIZES_HERO_PLATE),
        ImageContext::Hero { plate: false } => return Cow::Borrowed(ctx_sizes::SIZES_FULL_BLEED),
        ImageContext::FolderCardCover => return Cow::Borrowed(options.grid_cell_sizes.unwrap_or(ctx_sizes::SIZES_CARD)),
        ImageContext::GalleryThumb { columns } => return Cow::Borrowed(ctx_sizes::sizes_for_gallery(*columns)),
        _ => return Cow::Borrowed(ctx_sizes::SIZES_BODY),
    };
    if options.vertical {
        if let Some(cell) = options.grid_cell_sizes {
            return Cow::Borrowed(cell);
        }
        return match lookup_dims(assets, src) {
            Some((w, h)) => Cow::Owned(ctx_sizes::sizes_vertical_body(w, h)),
            None => Cow::Borrowed(ctx_sizes::SIZES_BODY),
        };
    }
    match data_width.and_then(ctx_sizes::sizes_for_data_width) {
        Some(band) => Cow::Borrowed(band),
        None => Cow::Borrowed(options.grid_cell_sizes.unwrap_or(ctx_sizes::SIZES_BODY)),
    }
}

/// Try several path normalizations against `AssetSnapshot.dimensions` so the
/// synthesizer matches the same set of input forms the prior
/// `MediaDimensionLookup::get` handled. `src` may arrive as the resolved URL
/// with a leading `/` (review colophon covers, cover.rs absolute paths) or
/// with a `./` / `../` relative prefix (CJK dir_overrides); scan stores keys
/// in plain relative form. The probe order mirrors the lookup's:
///
/// 1. exact match
/// 2. leading-`/` stripped (absolute-to-relative)
/// 3. leading `./` / `../` stripped (relative normalization)
///
/// Returns `None` when none of the variants is in the snapshot. The caller
/// supplies the fallback (800×600 for dims, no style for LQIP / color).
pub fn lookup_dims(assets: &AssetSnapshot, src: &str) -> Option<(u32, u32)> {
    probe_paths(src, |p| assets.dims(&p))
}

/// Whether `src` is a scan-flagged animated source. Probes the SAME path
/// normalizations as [`lookup_dims`] against `AssetSnapshot.animated` (keyed
/// identically to `dimensions`, both populated per-source in
/// `build_asset_snapshot`), so a webp found for dims is found for animation
/// too. Missing everywhere → `false` (test/fragment-render paths with an empty
/// snapshot treat sources as non-animated). Only the webp ladder branch
/// consults this — png/jpg/jpeg are never animated through the `<picture>`
/// path (see `asset_paths::ladder_rungs` census doc).
fn lookup_animated(assets: &AssetSnapshot, src: &str) -> bool {
    probe_paths(src, |p| assets.animated.get(&p).copied()).unwrap_or(false)
}

/// Resolve the responsive ladder for `src`: the rung widths (strictly below the
/// deployed base) and the deployed base WIDTH — or `None` when dims are unknown
/// (snapshot miss) or the ladder is empty (small/animated source). Shared by
/// BOTH emission paths (webp `<img srcset>` and png/jpg `<picture><source>`) so
/// the `dims → offered_rungs → is_empty → deployed_width` derivation
/// CANNOT drift between them — and it must agree with registration/encode,
/// which call the identical `offered_rungs`/`deployed_width` (see the
/// deterministic-agreement contract on [`crate::asset_paths::ladder_rungs`],
/// including its EXIF-orientation agreement).
fn resolve_ladder(
    assets: &AssetSnapshot,
    src: &str,
    is_animated: bool,
) -> Option<(Vec<u32>, u32)> {
    // The kept widths are read under the key that found the dims, so one
    // picture's record entry never answers for another spelling's.
    let hit = probe_paths(src, |p| assets.dims(&p).map(|dims| (dims, assets.kept_rungs.get(&p))));
    hit.and_then(|((w, h), kept)| {
        let rungs = offered_rungs(w, h, is_animated, kept.map(Vec::as_slice));
        if rungs.is_empty() {
            None
        } else {
            Some((rungs, deployed_width(w, h)))
        }
    })
}

/// Assemble a `srcset` value: one `to_webp_rung(src, w) {w}w` candidate per
/// rung, then the base descriptor `{base_url} {base_w}w`. Shared by BOTH
/// emission paths so the rung-URL derivation and descriptor shape cannot drift
/// between them (and must agree with what registration/encode name). The ONLY
/// difference is `base_url`: a webp SOURCE passes `src` itself (the served base
/// IS the source — `to_webp(src) == src`); a png/jpg/jpeg source passes
/// `to_webp(src)` (the converted `<picture>` base). Rung URLs derive from `src`
/// in both cases. Caller HTML-escapes the returned value.
fn build_srcset(src: &str, base_url: &str, rungs: &[u32], base_w: u32) -> String {
    let mut parts: Vec<String> = rungs
        .iter()
        .map(|w| format!("{} {}w", encode_srcset_url(&to_webp_rung(src, *w)), w))
        .collect();
    parts.push(format!("{} {}w", encode_srcset_url(base_url), base_w));
    parts.join(", ")
}

/// Percent-encode literal commas (`,` → `%2C`) in one `srcset` candidate URL.
///
/// `srcset` is a comma-delimited candidate list, so a literal comma inside a
/// URL — which a comma-named source (`a,b.jpg`) produces, since
/// `percent_encode_path_segments` keeps `,` literal by design — would mis-split
/// the list in browsers AND in `html_post`'s `rewrite_srcset_candidates`.
/// Comma is the ONLY char touched (`src` was already encoded upstream and never
/// carries a `%2C`, so no double-encode); applied ONLY to `srcset` candidates —
/// the base `<img src>` keeps its single, unambiguous literal comma. The
/// deployed file has a literal comma on disk; a static server decodes `%2C` → `,`
/// when resolving (verified for the preview server in `router.rs`'s `%2C` test).
fn encode_srcset_url(url: &str) -> String {
    url.replace(',', "%2C")
}

fn lookup_lqip<'a>(assets: &'a AssetSnapshot, src: &str) -> Option<&'a str> {
    probe_paths(src, |p| assets.lqip(&p))
}

fn lookup_color<'a>(assets: &'a AssetSnapshot, src: &str) -> Option<&'a String> {
    probe_paths(src, |p| assets.dominant_color.get(&p))
}

fn probe_paths<T>(src: &str, mut probe: impl FnMut(PathBuf) -> Option<T>) -> Option<T> {
    if let Some(v) = probe_normalized(src, &mut probe) {
        return Some(v);
    }
    // BUG 6.2 (belt-and-suspenders): body/wikilink images arrive percent-encoded
    // (`Europe%20-%20A%20Prophecy`), but snapshot keys are the RAW source path.
    // Decode `%XX` and re-probe so the encoded URL reverses to the source key.
    // Pure + zero-I/O; on invalid/lone `%` `percent_decode` returns the input
    // unchanged, so we only re-probe when decoding actually changed something.
    let decoded = percent_decode(src);
    if decoded != src {
        if let Some(v) = probe_normalized(&decoded, &mut probe) {
            return Some(v);
        }
    }
    None
}

/// Probe `src` plus its leading-`/` and leading-`./`/`../`-stripped forms.
fn probe_normalized<T>(src: &str, probe: &mut impl FnMut(PathBuf) -> Option<T>) -> Option<T> {
    if let Some(v) = probe(PathBuf::from(src)) {
        return Some(v);
    }
    let stripped = src.strip_prefix('/').unwrap_or(src);
    if stripped != src {
        if let Some(v) = probe(PathBuf::from(stripped)) {
            return Some(v);
        }
    }
    let mut s: &str = src;
    while let Some(rest) = s.strip_prefix("./").or_else(|| s.strip_prefix("../")) {
        s = rest;
    }
    if s != src {
        if let Some(v) = probe(PathBuf::from(s)) {
            return Some(v);
        }
    }
    None
}

/// Percent-decode `%XX` byte sequences in a URL path (pure, zero-I/O).
/// The single implementation lives next to the encoder it inverts; see
/// [`crate::resolve::fuzzy_path::percent_decode_path`].
fn percent_decode(path: &str) -> String {
    crate::resolve::fuzzy_path::percent_decode_path(path)
}

/// Emit just the `<img>` tag with all attributes. Internal helper for
/// `synthesize_image_html` — exposed as `pub(crate)` only for snapshot tests
/// that want to assert against the bare img output without the optional
/// `<picture>` wrapper.
///
/// `srcset_sizes` is `Some((srcset, sizes))` ONLY for the Phase-B webp ladder
/// (Task 12), which carries the responsive candidates on the `<img>` itself
/// rather than a `<source>`. When `Some`, ` srcset="…" sizes="…"` is emitted
/// immediately after `src=` (both values HTML-escaped, matching the
/// `<picture>` path's escaping). When `None` — every other caller and every
/// non-laddered webp — the output is BYTE-IDENTICAL to the pre-Task-12 shape.
pub(crate) fn render_img_tag(
    src: &str,
    alt: &str,
    assets: &AssetSnapshot,
    options: &ImageRenderOptions<'_>,
    srcset_sizes: Option<(&str, &str)>,
    is_scroll: bool,
) -> String {
    render_img_at(src, src, alt, assets, options, srcset_sizes, is_scroll)
}

/// [`render_img_tag`] for a source whose `<img src>` names another file
/// (`shown`): its size and placeholder are still looked up under `src`.
fn render_img_at(
    src: &str,
    shown: &str,
    alt: &str,
    assets: &AssetSnapshot,
    options: &ImageRenderOptions<'_>,
    srcset_sizes: Option<(&str, &str)>,
    is_scroll: bool,
) -> String {
    // AssetSnapshot's `dims` is keyed by PathBuf; the src arrives as the
    // resolved URL the upstream renderer baked (potentially absolute, e.g.
    // `/image/cover.jpg`). Scan stores relative keys (`image/cover.jpg`),
    // so the synthesizer probes both forms via `lookup_dims`. Snapshot
    // lookups absent → fall back to 800×600. There is no stem fallback
    // for an extension mismatch (e.g. `.mov` vs `.mp4`): AssetSnapshot
    // exposes only exact-path access, and that case likely only arises for
    // video posters, which are out of this Tag::Image path.
    let intrinsic = lookup_dims(assets, src);
    let dim_attrs = match options.pixels {
        Some(px) => pixel_attrs(px, intrinsic),
        None => {
            let (w, h) = intrinsic.unwrap_or((FALLBACK_WIDTH, FALLBACK_HEIGHT));
            format!(r#" width="{w}" height="{h}""#)
        }
    };

    let class_attr = options
        .class
        .map(|c| format!(r#" class="{}""#, html_escape(c)))
        .unwrap_or_default();

    let placeholder = match lookup_lqip(assets, src) {
        // An empty LQIP is the scan's "transparent" marker: no placeholder at
        // all, not even the colour below, which would show through the clear
        // pixels as a box.
        Some(lqip) if lqip.is_empty() => None,
        Some(lqip) => Some(format!("background-image:url({});background-size:cover", lqip)),
        // A picture shown whole sits on the stylesheet's ground, not on a band of its own colour.
        None if options.display.fit == Some(crate::media::Fit::Contain) => None,
        None => lookup_color(assets, src).map(|color| format!("background-color:{}", color)),
    };
    debug_assert!(
        !options.extra_attrs.is_some_and(|s| s.starts_with("style=\"") || s.contains(" style=\"")),
        "a style rides in ImageRenderOptions::display, never in extra_attrs"
    );
    let frame_props = match (intrinsic, options.display.area()) {
        (Some((w, h)), Some(area)) => crate::media::frame::declarations(options.frames, area, f64::from(w) / f64::from(h.max(1))),
        _ => Vec::new(),
    };
    let style_attr = display_attrs(placeholder, options.display, options.percent, frame_props);
    let extra = options
        .extra_attrs
        .map(|s| format!(" {}", s))
        .unwrap_or_default();

    // Phase B webp ladder (Task 12): responsive candidates ride the `<img>`
    // itself. Emitted right after `src=` and before `width=`. Empty for every
    // other caller, keeping the byte shape identical to the pre-Task-12 tag.
    let srcset_attr = match srcset_sizes {
        Some((srcset, sizes)) => format!(
            r#" srcset="{}" sizes="{}""#,
            html_escape(srcset),
            html_escape(sizes),
        ),
        None => String::new(),
    };

    // `data-aspect="scroll"` (body images only, `options.scroll_shape`):
    // the default handscroll/hanging-scroll presentation, `asset_paths::
    // is_scroll_shape`'s threshold. Read on the real dims looked up above,
    // not the 800×600 fallback (an unknown-dims source never qualifies).
    // Computed once by the caller (`synthesize_inner`) and threaded here —
    // not re-derived from `width`/`height` above, which is the FALLBACK-
    // substituted pair for an unknown-dims source, not necessarily the same
    // lookup the caller made for its own picture-wrapping decision.
    let scroll_attr = if is_scroll { r#" data-aspect="scroll""# } else { "" };

    // `data-placeholder-src` removed 2026-05-20: the iframe-bridge handler
    // now matches by URL substring against `src` / `srcset` (see
    // moss-build's iframe bridge, moss-asset-ready branch). The
    // AssetRegistry's promise model + the preview server's URL-keyed lookup
    // make the attribute redundant.
    //
    // Inline LQIP via `background-image: url(data:image/jpeg;base64,…)` is
    // kept — legitimate production technique (cf. Vercel `blurDataURL`,
    // nextjs.org/docs/app/api-reference/components/image). Shows a blurred
    // preview instantly while the actual bytes are being decoded.
    format!(
        r#"<img{class_attr} src="{src_esc}"{srcset}{dims}{loading}{style}{scroll} alt="{alt}"{extra} />"#,
        class_attr = class_attr,
        src_esc = html_escape(shown),
        srcset = srcset_attr,
        dims = dim_attrs,
        loading = options.loading.attrs(),
        style = style_attr,
        scroll = scroll_attr,
        alt = html_escape(alt),
        extra = extra,
    )
}

/// The `width`/`height` attributes of a picture the author sized: both as
/// written, or the width with a height kept to the intrinsic ratio, none when
/// the ratio is unknown.
pub(crate) fn pixel_attrs(px: crate::media::Pixels, intrinsic: Option<(u32, u32)>) -> String {
    let ratio_height = || intrinsic.filter(|(w, _)| *w > 0).map(|(w, h)| (f64::from(px.width) * f64::from(h) / f64::from(w)).round() as u32);
    match px.height.or_else(ratio_height) {
        Some(h) => format!(r#" width="{}" height="{h}""#, px.width),
        None => format!(r#" width="{}""#, px.width),
    }
}

/// The one `style` attribute (a placeholder's declarations, then the display
/// words', a percent width, then the frames' properties) and the `data-fit`
/// hook, each omitted when empty.
pub(crate) fn display_attrs(placeholder: Option<String>, display: crate::media::ImageDisplay, percent: Option<&str>, frame_props: Vec<String>) -> String {
    let width = percent.map(|p| format!("width:{}", html_escape(p)));
    let decls: Vec<String> = placeholder.into_iter().chain(display.to_inline_style()).chain(width).chain(frame_props).collect();
    let mut out = String::new();
    if !decls.is_empty() {
        out.push_str(&format!(r#" style="{}""#, decls.join(";")));
    }
    if let Some(fit) = display.fit {
        out.push_str(&format!(r#" data-fit="{}""#, fit.to_css_value()));
    }
    out
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
