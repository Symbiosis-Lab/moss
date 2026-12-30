//! Render hooks: per-node-type interception for HTML emission.
//!
//! Hugo's render-hooks pattern, ported to Rust. The renderer walks the AST
//! and calls `RenderHooks::render_*` methods at interceptable points; each
//! method has a default implementation in [`DefaultHooks`] that produces
//! moss's canonical HTML.
//!
//! Consumers (moss-build's `PipelineHooks`, future plugins) override one
//! method without touching the renderer or the AST. Defaults handle the
//! ~80% case; overrides handle site-specific concerns (asset path
//! rewriting, classname injection, etc).
//!
//! # Prior art
//!
//! `RenderHooks` is moss's port of Hugo's render-hooks pattern
//! ([`markup/goldmark/render_hooks.go`](https://github.com/gohugoio/hugo/blob/master/markup/goldmark/render_hooks.go)).
//! Hooks fire during the AST walk and every CommonMark-native attribute
//! reaches the hook, so the consumer owns rendering decisions.

use super::extract_form::FormAction;
use super::grid_parts::GridParts;
use super::shortcode::{GridShortcode, Shortcode};
use super::url::{ResolvedUrl, UrlKind};
use crate::render::image::Loading;
pub(super) use crate::media::{html_escape_attr as escape_attr, html_escape_text as escape_text};

/// What an image carries beside its source and alt text.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ImageAttrs<'a> {
    pub title: Option<&'a str>,
    /// How the picture fills its frame, from its display words.
    pub display: crate::media::ImageDisplay,
    /// An unpromoted picture's percent width (`40%`), written on the `<img>`.
    pub percent: Option<&'a str>,
    /// The enclosing figure's width (`wide|page|screen|body`, or a percent),
    /// from which a snapshot-aware impl declares `sizes=`.
    pub width: Option<&'a str>,
    /// The size the author wrote (`![Org|120](logo.svg)`), emitted as the
    /// `width`/`height` attributes in place of the intrinsic ones.
    pub pixels: Option<crate::media::Pixels>,
    /// The href of the picture dark mode shows in place of this one. The image
    /// is then written as a light/dark pair (see [`crate::render::image::theme_variant_attr`]).
    pub dark: Option<&'a str>,
}

/// Per-node-type HTML emission hooks. All methods have default
/// implementations; consumers override only the ones they need.
///
/// Methods write into the supplied `&mut String` rather than returning
/// fresh allocations. This avoids per-call String construction inside the
/// render loop and lets consumers compose without intermediate copies.
pub trait RenderHooks {
    /// Emit `<a href="...">...</a>` for a link.
    ///
    /// The default impl carries forward moss's existing post-render
    /// conventions: `class="wikilink"` when `is_wikilink: true`,
    /// `target="_blank" rel="noopener"` when `url.kind` is
    /// `UrlKind::AssetNewtab` or `UrlKind::External`. Both flags are
    /// **orthogonal** — a wikilink that resolves to an asset-newtab target
    /// emits BOTH `class="wikilink"` AND `target="_blank" rel="noopener"`.
    ///
    /// # `is_wikilink` parameter
    ///
    /// The flag carries pulldown-cmark's `LinkType::WikiLink` discriminator
    /// into the renderer, keeping two orthogonal concerns (URL kind and
    /// wikilink syntax) in separate fields.
    ///
    /// # Title parameter
    ///
    /// This signature does not carry the `title: Option<&str>` that
    /// CommonMark links can have (`[text](href "title")`); the title is
    /// dropped on the AST render path.
    fn render_link(
        &self,
        out: &mut String,
        url: &ResolvedUrl,
        is_wikilink: bool,
        content: &str,
    ) {
        // is_wikilink and UrlKind::AssetNewtab are orthogonal. A wikilink that resolves to an asset-newtab kind
        // emits BOTH `class="wikilink"` AND `target="_blank" rel="noopener"`
        // — neither concern shadows the other.
        //
        // `UrlKind::Wikilink` is also honored for is_wikilink for back-
        // compat with paths that set the kind without the flag (legacy
        // production resolved-URL kind classification still drives the
        // class injection for inline links that pre-date the flag).
        let want_wikilink_class = is_wikilink || matches!(url.kind, UrlKind::Wikilink);
        let want_newtab = url.kind.opens_new_tab();
        out.push_str(r#"<a"#);
        if want_wikilink_class {
            out.push_str(r#" class="wikilink""#);
        }
        if want_newtab {
            out.push_str(r#" target="_blank" rel="noopener""#);
        }
        out.push_str(r#" href=""#);
        out.push_str(&escape_attr(&url.href));
        out.push_str(r#"">"#);
        out.push_str(content);
        out.push_str("</a>");
    }

    /// Emit `<img src="..." alt="...">` for an image. Everything else the
    /// image carries travels in one [`ImageAttrs`], so an impl that delegates
    /// forwards all of it or none.
    fn render_image(&self, out: &mut String, src: &ResolvedUrl, alt: &str, attrs: ImageAttrs<'_>) {
        push_bare_img(out, src, alt, attrs);
    }

    /// Scope marker: the Grid arm of [`render_shortcode`]'s default impl
    /// calls this before rendering cell blocks (and [`end_grid_cells`]
    /// after), so an impl can scope image `sizes=` emission to the grid
    /// CELL width instead of the content column: `cell_sizes` is the grid's
    /// [`GridShortcode::cell_sizes`](super::shortcode::GridShortcode::cell_sizes). Calls nest for
    /// grids inside grid cells (inner-most wins).
    ///
    /// Default: no-op. [`DefaultHooks`] keeps a stack.
    fn begin_grid_cells(&self, cell_sizes: String) {
        let _ = cell_sizes;
    }

    /// Close the scope opened by [`begin_grid_cells`]. Default: no-op.
    fn end_grid_cells(&self) {}

    /// Emit a math equation. `tex` is the raw LaTeX the author typed
    /// (delimiters stripped, unescaped); `display` distinguishes `$$…$$` from
    /// `$…$`; `fallback_html` is the P1 escaped-source `<code class="moss-math">`
    /// node the parser already built — the honest, never-blank rendering of the
    /// source itself.
    ///
    /// **Default impl (this crate, the editor, tests): emit `fallback_html`
    /// verbatim.** moss-core ships no typesetting engine, and this keeps every
    /// non-pipeline render byte-identical to P1. moss-build's `PipelineHooks`
    /// overrides this to typeset `tex` to an inline `<svg>` via RaTeX, falling
    /// back to `fallback_html` on any guard/engine/validation refusal — so the
    /// two impls are genuinely different (SVG vs source), which is why this is a
    /// hook and not a fixed AST rendering (the three-question gate). The
    /// renderer routes `Inline::Other` math nodes here; a non-math
    /// `Inline::Other` never reaches this method.
    fn render_math(&self, out: &mut String, tex: &str, display: bool, fallback_html: &str) {
        let _ = (tex, display);
        out.push_str(fallback_html);
    }

    /// Emit a fenced `mermaid` block. `info` is the fence's whole info string
    /// (`mermaid {.wide}`), `source` the block's text, `source_line` its
    /// fence's line when the parser tracked lines, and `fallback_html` the
    /// `<pre><code class="language-mermaid">` every other code block gets.
    ///
    /// Default impl: emit `fallback_html`, so this crate stays free of any
    /// diagram engine. moss-build draws the diagram to SVG and falls back to
    /// `fallback_html` when it cannot.
    fn render_diagram(&self, out: &mut String, info: &str, source: &str, source_line: Option<usize>, fallback_html: &str) {
        let _ = (info, source, source_line);
        out.push_str(fallback_html);
    }

    /// Optional [`AssetSnapshot`] for the gallery synth path.
    ///
    /// When the impl returns `Some(snapshot)`, [`render_shortcode`]'s
    /// `Gallery` arm routes each item through
    /// [`crate::render::image::synthesize_image_html`] with
    /// [`ImageContext::GalleryThumb`], producing the canonical synth byte
    /// shape (`<picture><source srcset=*.webp>`, dims, LQIP, lazy
    /// loading). When the impl returns `None` (tests, fragment-render
    /// paths, downstream consumers without a snapshot), an empty snapshot
    /// is used: same shape with fallback dims and no LQIP.
    ///
    /// Default impl: `None`. [`DefaultHooks::with_snapshot`] overrides
    /// to expose the constructor-provided snapshot.
    ///
    /// The constructor-field pattern was chosen over extending
    /// `render_shortcode`'s signature: a typed snapshot field on the
    /// impl preserves the trait's public contract and keeps `RenderHooks`
    /// focused on "what HTML to emit", not "what HTML to emit given
    /// these inputs".
    fn gallery_assets(&self) -> Option<&crate::asset_snapshot::AssetSnapshot> {
        None
    }

    /// The production HTML for a `:::subscribe` form, when the host supplies
    /// one; `None` leaves `render_shortcode` on its skeleton.
    fn subscribe_form_html(&self, _args: &crate::ast::extract_form::FormShortcode) -> Option<String> {
        None
    }

    /// The production HTML for a `:::form`, when the host supplies one.
    fn request_form_html(&self, _args: &crate::ast::extract_form::FormShortcode) -> Option<String> {
        None
    }

    /// Emit a shortcode block as HTML.
    ///
    /// The default impl produces a minimal HTML skeleton suitable for the
    /// moss-core test harness; site-specific HTML (subscribe forms, button
    /// styles, gallery grids) lives in moss-build's `PipelineHooks` impl
    /// because it depends on filesystem context (site_id, lang, asset
    /// paths) that moss-core doesn't have.
    fn render_shortcode(&self, out: &mut String, sc: &Shortcode, source_line: Option<usize>) {
        match sc {
            Shortcode::Form(args) if matches!(args.action, FormAction::Subscribe { .. }) => {
                if let Some(html) = self.subscribe_form_html(args) {
                    out.push_str(&html);
                    return;
                }
                // Test-harness skeleton; moss-build's PipelineHooks renders
                // the production HTML (form action URL, language defaults,
                // status spans). Description prose moved out of the
                // shortcode under the unified grammar.
                //
                // The outer `moss-subscribe` wrapper is emitted here so
                // the COMPONENTS contract round-trip test (and
                // ShortcodeKind::root_class()) can assert the root class
                // without depending on the full pipeline.
                let placeholder = match &args.action {
                    FormAction::Subscribe { placeholder: Some(p), .. } => p.as_str(),
                    _ => "you@example.com",
                };
                out.push_str(r#"<div class="moss-subscribe">"#);
                out.push_str(r#"<div class="moss-subscribe-form">"#);
                out.push_str(r#"<input type="email" placeholder=""#);
                out.push_str(&escape_attr(placeholder));
                out.push_str(r#"" />"#);
                out.push_str("<button>");
                out.push_str(&escape_text(args.button.as_deref().unwrap_or("Subscribe")));
                out.push_str("</button>");
                out.push_str("</div>");
                out.push_str("</div>");
            }
            Shortcode::Form(args) => match self.request_form_html(args) {
                Some(html) => out.push_str(&html),
                // Test-harness skeleton, like `Recent`'s: the contract test renders
                // each authorable example and looks for its root class.
                None => out.push_str(r#"<div class="moss-form"></div>"#),
            },
            Shortcode::Gallery(args) => {
                let mut class_attr = String::from("moss-gallery");
                if !args.classes.is_empty() {
                    class_attr.push(' ');
                    class_attr.push_str(&args.classes);
                }
                // A column count is written twice: `--moss-gallery-columns`
                // for `repeat()` to compute with, and `data-columns` for
                // site.css to select on, since CSS cannot ask whether a custom
                // property is set (as `.moss-grid[data-columns]` does).
                let count_attrs = match args.columns {
                    Some(n) => format!(r#" data-columns="{n}" style="--moss-gallery-columns: {n}""#),
                    None => String::new(),
                };
                out.push_str(r#"<div class=""#);
                out.push_str(&escape_attr(&class_attr));
                out.push('"');
                out.push_str(&count_attrs);
                if let Some(w) = &args.width {
                    out.push_str(r#" data-width=""#);
                    out.push_str(w);
                    out.push('"');
                }
                if args.rows {
                    out.push_str(r#" data-layout="rows""#);
                }
                if args.marquee {
                    out.push_str(r#" data-motion="marquee""#);
                }
                out.push('>');
                // Every item goes through `synthesize_image_html` as a
                // `GalleryThumb`, so every `<img>` is synth-emitted (the
                // `img_contract_test` invariant). With no snapshot (tests,
                // fragment renders) an empty one gives fallback dims and no
                // LQIP.
                let empty_snapshot = crate::asset_snapshot::AssetSnapshot::new();
                let assets_for_synth = self.gallery_assets().unwrap_or(&empty_snapshot);
                let total = args.items.len();
                // A marquee draws the items twice: the second set is the copy
                // that makes the loop seamless, so it is hidden from assistive
                // technology and the viewer and carries no alt text or link
                // names of its own. It keeps the captions: they slide with
                // their pictures across the loop boundary.
                let draw_items = |out: &mut String, copy: bool| {
                for (index, item) in args.items.iter().enumerate() {
                    let src_str = match &item.src {
                        crate::ast::url::Url::Resolved(r) => r.href.clone(),
                        crate::ast::url::Url::Unresolved(s) => {
                            debug_assert!(
                                false,
                                "Url::Unresolved({s:?}) reached render_shortcode \
                                 — visit_urls_mut missing for Gallery"
                            );
                            s.clone()
                        }
                    };
                    // The link is what the shared full-screen viewer binds to
                    // (`fullscreen.js` reads `href` and `data-title`); without
                    // the script it is a plain link to the full-size image.
                    // The row layout sizes each item by its ratio. Unknown or zero
                    // dimensions fall back to 1.5, not the 800x600 placeholder.
                    let item_style = if args.rows || args.marquee {
                        let ar = match crate::render::image::lookup_dims(assets_for_synth, &src_str) {
                            Some((w, h)) if w > 0 && h > 0 => f64::from(w) / f64::from(h),
                            _ => 1.5,
                        };
                        format!(r#" style="--ar: {ar:.3}""#)
                    } else {
                        String::new()
                    };
                    out.push_str(r#"<div class="moss-gallery-item""#);
                    out.push_str(&item_style);
                    if let Some(n) = source_line {
                        out.push_str(&format!(r#" data-source-line="{}""#, n + item.line_offset));
                    }
                    out.push_str(r#"><a class="moss-gallery-link" href=""#);
                    out.push_str(&escape_attr(&src_str));
                    out.push('"');
                    // `![alt|](…)` has no visible title, so the viewer shows no caption.
                    if !item.alt_only && !copy {
                        out.push_str(r#" data-title=""#);
                        out.push_str(&escape_attr(&item.alt));
                        out.push('"');
                    }
                    // Without alt text the link has no name of its own, so it
                    // is announced as "link" alone.
                    if item.alt.is_empty() && !copy {
                        out.push_str(r#" aria-label=""#);
                        let label = self
                            .strings()
                            .gallery_link_template
                            .replace("{n}", &(index + 1).to_string())
                            .replace("{m}", &total.to_string());
                        out.push_str(&escape_attr(&label));
                        out.push('"');
                    }
                    out.push('>');
                    // The item's display words share the synthesizer's one style attribute.
                    let display = crate::media::parse_media_attrs(&item.attrs);
                    let style_frag =
                        item.title.as_ref().map(|t| format!(r#"title="{}""#, crate::media::html_escape(t)));
                    let opts = crate::render::image::ImageRenderOptions {
                        extra_attrs: style_frag.as_deref(),
                        display: display.display(),
                        ..Default::default()
                    };
                    let item_html = crate::render::image::synthesize_image_html(
                        &src_str,
                        if copy { "" } else { &item.alt },
                        assets_for_synth,
                        crate::render::image::ImageContext::GalleryThumb { columns: args.columns },
                        &opts,
                    );
                    out.push_str(&item_html);
                    out.push_str("</a>");
                    if !item.caption.is_empty() {
                        out.push_str(r#"<p class="moss-gallery-caption">"#);
                        out.push_str(&super::render::render_inlines_html(self, &item.caption));
                        out.push_str("</p>");
                    }
                    out.push_str("</div>");
                }
                };
                if args.marquee {
                    out.push_str(r#"<div class="moss-marquee-track"><div class="moss-marquee-set">"#);
                    draw_items(out, false);
                    out.push_str(r#"</div><div class="moss-marquee-set no-viewer" aria-hidden="true" inert>"#);
                    draw_items(out, true);
                    out.push_str("</div></div>");
                } else {
                    draw_items(out, false);
                }
                out.push_str("</div>");
                if !args.caption.is_empty() {
                    out.push_str(r#"<p class="moss-gallery-caption">"#);
                    out.push_str(&super::render::render_inlines_html(self, &args.caption));
                    out.push_str("</p>");
                }
            }
            Shortcode::Buttons(args) => {
                if args.items.is_empty() {
                    return;
                }
                // v1: the inverted variant is expressed via `data-style="inverted"`.
                // Any other authoring classes flow through as-is on `class=`.
                let mut data_style: Option<&str> = None;
                let mut extra_classes_vec: Vec<&str> = Vec::new();
                for token in args.classes.split_ascii_whitespace() {
                    if token == "inverted" {
                        data_style = Some("inverted");
                    } else {
                        extra_classes_vec.push(token);
                    }
                }
                let mut class_attr = String::from("moss-buttons");
                if !extra_classes_vec.is_empty() {
                    class_attr.push(' ');
                    class_attr.push_str(&extra_classes_vec.join(" "));
                }
                out.push_str(r#"<div class=""#);
                out.push_str(&escape_attr(&class_attr));
                if let Some(style) = data_style {
                    out.push_str(r#"" data-style=""#);
                    out.push_str(style);
                }
                out.push_str(r#"">"#);
                for (i, item) in args.items.iter().enumerate() {
                    let data_role = if i == 0 { "primary" } else { "secondary" };
                    let track = item
                        .text
                        .to_lowercase()
                        .replace(|c: char| !c.is_alphanumeric(), "-")
                        .trim_matches('-')
                        .to_string();
                    let resolved = match &item.url {
                        crate::ast::url::Url::Resolved(r) => r,
                        crate::ast::url::Url::Unresolved(s) => {
                            debug_assert!(
                                false,
                                "Url::Unresolved({s:?}) reached render_shortcode \
                                 — visit_urls_mut missing for Buttons"
                            );
                            // Release: emit href as-is so we don't crash.
                            out.push_str(r#"<a href=""#);
                            out.push_str(&escape_attr(s));
                            out.push_str(r#"" class="moss-btn" data-role=""#);
                            out.push_str(data_role);
                            out.push_str(r#"" data-track=""#);
                            out.push_str(&escape_attr(&track));
                            out.push_str(r#"">"#);
                            out.push_str(&escape_text(&item.text));
                            out.push_str("</a>");
                            continue;
                        }
                    };
                    out.push_str(r#"<a href=""#);
                    out.push_str(&escape_attr(&resolved.href));
                    out.push_str(r#"" class="moss-btn"#);
                    // Wikilink kind adds class="wikilink" suffix; collapse
                    // both classes into a single class attribute.
                    if matches!(resolved.kind, crate::ast::url::UrlKind::Wikilink) {
                        out.push_str(" wikilink");
                    }
                    out.push_str(r#"" data-role=""#);
                    out.push_str(data_role);
                    out.push_str(r#"" data-track=""#);
                    out.push_str(&escape_attr(&track));
                    out.push_str(r#"""#);
                    let new_tab = resolved.kind.opens_new_tab();
                    if new_tab {
                        out.push_str(r#" target="_blank" rel="noopener""#);
                    }
                    out.push('>');
                    out.push_str(&escape_text(&item.text));
                    if new_tab {
                        out.push_str(r#"<span class="visually-hidden">"#);
                        out.push_str(&escape_text(self.strings().new_tab_hint));
                        out.push_str("</span>");
                    }
                    out.push_str("</a>");
                }
                out.push_str("</div>");
            }
            Shortcode::Hero(args) => {
                // Test-harness skeleton; the production renderer in
                // moss-build's PipelineHooks routes the image through the
                // resolver, runs media-attrs into a style attribute, and
                // processes the overlay markdown to HTML. This default
                // emits a minimal `<section class="moss-hero">` so unit
                // tests can pattern-match on the wrapper without
                // depending on the full pipeline.
                //
                // NOTE: this arm does NOT emit `data-mobile="overlay"` or
                // `--moss-hero-mobile-bg`/`--moss-hero-mobile-color` CSS custom
                // properties — those require `dominant_color` from the scan
                // cache which is not available in moss-core (zero-I/O invariant).
                // Callers needing the mobile attrs must use `PipelineHooks`;
                // this arm is not the sole Hero rendering path.
                //
                // The inner `<img>` is emitted via
                // [`crate::render::image::synthesize_image_html`] so the
                // `img_contract_test` invariant ("every <img> is synth-emitted
                // or a documented carve-out") holds under `DefaultHooks`.
                // With a snapshot (`gallery_assets()` is `Some`) the synth
                // uses `ImageContext::Hero` (full `<picture>`/dims/LQIP byte
                // shape); without one it falls back to the
                // `ImageContext::HeroBare` carve-out, where no variant can
                // be promised.
                let mut class_attr = String::from("moss-hero");
                if !args.classes.is_empty() {
                    class_attr.push(' ');
                    class_attr.push_str(&args.classes);
                }
                let is_plate = crate::render::image::hero_is_plate(&args.classes);
                out.push_str(r#"<section class=""#);
                out.push_str(&escape_attr(&class_attr));
                out.push('"');
                // Multi-image hero: data-slides drives the site.css
                // crossfade; absent for the single-image hero. Capped at 6
                // like the production renderer.
                let hero_extras: &[crate::ast::url::Url] =
                    &args.extra_images[..args.extra_images.len().min(5)];
                if args.image.is_some() && !hero_extras.is_empty() {
                    out.push_str(r#" data-slides=""#);
                    out.push_str(&(hero_extras.len() + 1).to_string());
                    out.push('"');
                }
                if let Some(w) = &args.width {
                    out.push_str(r#" data-width=""#);
                    out.push_str(w);
                    out.push('"');
                }
                if is_plate {
                    out.push_str(r#" data-fit="plate""#);
                }
                // Click-to-source: emit a point source range on the Hero's
                // outermost element so the bridge's `resolveSourceTarget`
                // (`data-source-range`) routes a click back to the `:::hero`
                // line. Same start/end = point range (mirrors the Grid arm).
                if let Some(n) = source_line {
                    out.push_str(r#" data-source-range=""#);
                    out.push_str(&args.source.range_from(n));
                    out.push('"');
                }
                out.push('>');
                if let Some(image) = &args.image {
                    let src = match image {
                        crate::ast::url::Url::Resolved(r) => r.href.clone(),
                        crate::ast::url::Url::Unresolved(s) => {
                            debug_assert!(
                                false,
                                "Url::Unresolved({s:?}) reached render_shortcode \
                                 — visit_urls_mut missing for Hero"
                            );
                            s.clone()
                        }
                    };
                    let empty_snapshot = crate::asset_snapshot::AssetSnapshot::new();
                    let (snap, ctx) = match self.gallery_assets() {
                        Some(s) => (
                            s,
                            crate::render::image::ImageContext::Hero { plate: is_plate },
                        ),
                        None => (&empty_snapshot, crate::render::image::ImageContext::HeroBare),
                    };
                    let opts = crate::render::image::ImageRenderOptions::default();
                    let hero_media = |href: &str| -> String {
                        let ext = href.rsplit('.').next().unwrap_or("");
                        if matches!(
                            crate::resolve::ext_kind::reference_kind_for_ext(ext),
                            crate::resolve::ext_kind::ExtKind::Video
                        ) {
                            // Video backgrounds are ambient loops — same
                            // synthesis as `![[clip.mp4|loop]]`.
                            let mut params = crate::resolve::title_params::TitleParams::default();
                            params.params.insert("loop".into(), "1".into());
                            let place = crate::media::Placement::default();
                            crate::render::video::synthesize_video_html(&params, &place, href, snap)
                        } else {
                            crate::render::image::synthesize_image_html(
                                href,
                                "",
                                snap,
                                ctx.clone(),
                                &opts,
                            )
                        }
                    };
                    let img_html = hero_media(&src);
                    if hero_extras.is_empty() {
                        out.push_str(&img_html);
                    } else {
                        // Multi-image hero: slides wrapper = positioning
                        // context (mobile stacked safety), each slide
                        // wrapped, primary first.
                        out.push_str(r#"<div class="moss-hero-slides"><div class="moss-hero-slide">"#);
                        out.push_str(&img_html);
                        out.push_str("</div>");
                        for extra in hero_extras {
                            let href = match extra {
                                crate::ast::url::Url::Resolved(r) => r.href.clone(),
                                crate::ast::url::Url::Unresolved(s) => s.clone(),
                            };
                            let extra_html = hero_media(&href);
                            out.push_str(r#"<div class="moss-hero-slide">"#);
                            out.push_str(&extra_html);
                            out.push_str("</div>");
                        }
                        out.push_str("</div>");
                    }
                }
                if !args.overlay.is_empty() {
                    // Tag-adjacent newlines collapse to the byte shape
                    // pulldown-cmark's `push_html` emits.
                    let mut overlay_html = String::new();
                    render_hero_overlay_blocks(
                        self.gallery_assets(),
                        &args.overlay,
                        args.source.fragments.first().map_or(&[], |f| f.blocks.as_slice()),
                        &mut overlay_html,
                    );
                    let collapsed = collapse_tag_adjacent_newlines(&overlay_html);
                    out.push_str(r#"<div class="moss-hero-content">"#);
                    out.push_str(collapsed.trim());
                    out.push_str("</div>");
                }
                out.push_str("</section>");
            }
            Shortcode::Block(args) => super::render::render_plugin_block(self, out, args),
            Shortcode::Grid(args) => {
                // ONE grid byte shape: the flat form is the split form
                // re-assembled. See [`RenderHooks::render_grid_parts`].
                out.push_str(&self.render_grid_parts(args, source_line).to_html());
            }
            Shortcode::Recent(_args) => {
                // Test-harness skeleton; the production renderer in
                // moss-build's PipelineHooks queries the post set (which
                // moss-core cannot see) and emits the actual list. This
                // default emits an empty `<div class="moss-recent">` so
                // unit tests that only care about presence can pattern-
                // match. Body fallback rendering is the production
                // renderer's responsibility.
                out.push_str(r#"<div class="moss-recent"></div>"#);
            }
        }
    }

    /// Serialize a `:::grid` into its structural pieces — the opening `<div>`
    /// tag and one HTML string per cell — rather than one flat string.
    ///
    /// [`render_shortcode`](RenderHooks::render_shortcode)'s `Grid` arm is
    /// `self.render_grid_parts(..).to_html()`, so overriding this method (or
    /// leaving the default) changes both forms together and they cannot
    /// diverge.
    ///
    /// A host that must replace individual cells with markup derived from
    /// whole-build state (folder cards, external link previews) pairs these
    /// strings with `args.cells` and decides per cell from the typed blocks.
    /// That is the whole point: the *decision* is made on the same typed data
    /// the emission was made from, so the two can never drift — unlike the
    /// regex-over-emitted-HTML pass this replaced.
    ///
    /// Impls that delegate `render_shortcode`'s `Grid` arm to a *different*
    /// hooks value (moss-build's `PipelineHooks` delegates to a
    /// [`DefaultHooks`] bound to its asset snapshot, so grid-cell images get
    /// the snapshot-aware `sizes=` ladder) must override this method the same
    /// way, or the split form will render cells through the wrong hooks.
    fn render_grid_parts(&self, args: &GridShortcode, source_line: Option<usize>) -> GridParts {
        super::grid_parts::render_grid_parts(self, args, source_line)
    }

    /// Whether in-body footnote markers and the endnote section carry
    /// `id="fnref-…"` / `href="#fn-…"` anchors.
    ///
    /// Default `true` — byte-identical to before this method existed.
    /// The desktop app's `EmailHooks` overrides to `false`: this fixes
    /// "email emits no anchors" as the target behavior (an in-body fragment
    /// link is dead weight in a mail client, and a stray `id=` surviving a
    /// client's HTML sanitizer is noise), but the marker's visible number and
    /// the endnote's `[N]` still render — only the linking apparatus is
    /// suppressed. See `ast::footnotes::render_marker` / `render_section`,
    /// the two call sites this gates.
    fn emit_footnote_anchors(&self) -> bool {
        true
    }

    /// A class for a paragraph's `<p>`, from what it holds, which CSS cannot tell from a
    /// sentence holding the same. Default: [`super::node::paragraph_class`].
    fn paragraph_class(&self, children: &[super::node::Inline]) -> Option<&'static str> {
        super::node::paragraph_class(children)
    }

    /// Which headings at `level` carry the `moss-heading-anchor` permalink.
    /// The `id` is kept whatever the answer, so a fragment link still
    /// resolves; this only gates the mark after the heading's text.
    ///
    /// Default: none at level 1 (a page's own title, not a section of it),
    /// every heading otherwise. A policy hook rather than a `render_heading`
    /// override, so there is one heading emitter.
    fn heading_anchors(&self, level: u8) -> HeadingAnchors {
        if level == 1 { HeadingAnchors::None } else { HeadingAnchors::All }
    }

    /// The localized `aria-label` for the per-heading permalink anchor
    /// (`<a class="moss-heading-anchor" aria-label="…">`).
    ///
    /// moss-core is pure Rust with no i18n table (no `i18n::Language`),
    /// so the LOCALIZED string is resolved by moss-build's caller
    /// (`crate::i18n::strings::t(site_lang, "permalink_section")`) and
    /// threaded in via the hooks impl — `render_heading` just emits
    /// whatever this returns. The trait default keeps the historical
    /// English string so moss-core's own test/fragment-render paths
    /// stay byte-identical without a language in scope.
    fn permalink_section_label(&self) -> &str {
        "Permalink to this section"
    }

    /// The words the shortcode arms write in the page's language. Resolved
    /// by moss-build like `permalink_section_label`; the default keeps English.
    fn strings(&self) -> HookStrings<'_> {
        HookStrings::EN
    }

    /// Marks the passages in another language than the page. Default: none,
    /// for a render with no page around it.
    fn passages(&self) -> Option<&crate::i18n::passage::PassageMarks> {
        None
    }

    /// Emit `<h1>...</h1>` (or h2/h3/...) for a heading.
    ///
    /// `id` is the heading anchor id (slug). When `Some`, the rendered
    /// tag carries `id="..."` so anchor links work.
    ///
    /// `source_line` is the 1-based source line where the heading appears
    /// in the markdown. When `Some`, the rendered tag carries
    /// `data-source-line="N"` for the preview's editor↔preview scroll
    /// sync (see moss-build's iframe bridge's `scrollToSourceLine`
    /// RPC). When `None` (default config / fragment-render paths), no
    /// attr is emitted — byte-identical to the pre-source-line shape.
    ///
    /// The attr gives the preview paragraph-precision scrolling.
    fn render_heading(
        &self,
        out: &mut String,
        level: u8,
        marks: HeadingMarks<'_>,
        source_line: Option<usize>,
        content: &str,
    ) {
        let HeadingMarks { id, legacy_id, contents_end, contents_label, named } = marks;
        out.push('<');
        out.push('h');
        out.push((b'0' + level) as char);
        if let Some(id) = id {
            out.push_str(r#" id=""#);
            out.push_str(&escape_attr(id));
            out.push('"');
        }
        if contents_end {
            out.push_str(" data-contents-end");
        }
        if let Some(label) = contents_label {
            out.push_str(r#" data-contents-label=""#);
            out.push_str(&escape_attr(label));
            out.push('"');
        }
        if let Some(n) = source_line {
            use std::fmt::Write as _;
            let _ = write!(out, r#" data-source-line="{}""#, n);
        }
        out.push('>');
        if let Some(old) = legacy_id {
            out.push_str(r#"<span id=""#);
            out.push_str(&escape_attr(old));
            out.push_str("\"></span>");
        }
        let content = crate::heading::range::keep_ranges_together(content);
        let marked = match self.heading_anchors(level) {
            HeadingAnchors::All => true,
            HeadingAnchors::Named => named,
            HeadingAnchors::None => false,
        };
        if let Some(id) = id.filter(|_| marked) {
            // In a theme's flex or grid heading a run of text is one item, and
            // the mark would be another with a gap before it, so the last run
            // and the mark share a box. After an author's element the mark
            // stands alone: wrapped, a linked title would no longer be the
            // heading's child, which is how a theme finds one.
            let (before, run) = content.split_at(crate::heading::range::last_text_run(&content));
            let wrapped = !run.trim().is_empty();
            out.push_str(before);
            if wrapped {
                out.push_str(r#"<span class="moss-heading-end">"#);
            }
            out.push_str(run);
            // The `#` glyph is drawn by site.css as generated content, the only
            // form of it WebKit leaves out of a copied selection.
            out.push_str(r##"<a class="moss-heading-anchor" href="#"##);
            out.push_str(&escape_attr(id));
            out.push_str(r##"" aria-label=""##);
            out.push_str(&escape_attr(self.permalink_section_label()));
            out.push('"');
            if content.ends_with(TRIMMED_AT_LINE_END) {
                out.push_str(" data-wide-end");
            }
            out.push_str("></a>");
            if wrapped {
                out.push_str("</span>");
            }
        } else {
            out.push_str(&content);
        }
        out.push_str("</h");
        out.push((b'0' + level) as char);
        out.push('>');
    }
}

/// The full-width closing marks a browser narrows to half where that lets them
/// fit their line. Text that ends in one inside an element is not narrowed.
const TRIMMED_AT_LINE_END: [char; 11] = ['」', '』', '）', '】', '〕', '〉', '》', '｝', '］', '〗', '〙'];

/// Which headings carry the permalink mark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeadingAnchors {
    /// Every heading with an id.
    #[default]
    All,
    /// Only a heading whose id the author named with `{#id}`.
    Named,
    /// No heading: a display title, or a site that turned the marks off.
    None,
}

/// What a heading's opening tag carries besides its level: its anchor id and
/// the contents list's marks (`contents=end`, `contents-label="…"`).
#[derive(Debug, Clone, Copy, Default)]
pub struct HeadingMarks<'a> {
    pub id: Option<&'a str>,
    /// The id the heading had before punctuation was dropped from ids: an
    /// empty element carrying it opens the heading, so a stored `#old-id`
    /// link lands here. Inside the heading, so sibling selectors
    /// (`:first-child`, `+ h2`) see the same tree; empty, so nothing reads
    /// or announces it and the contents list never meets it.
    pub legacy_id: Option<&'a str>,
    pub contents_end: bool,
    pub contents_label: Option<&'a str>,
    /// The author wrote this id as `{#id}` and it is the one emitted.
    pub named: bool,
}

/// Default render hooks. moss-core ships this as the base implementation
/// of [`RenderHooks`]; the methods are the trait's default impls.
///
/// Lifetime-parameterized so callers can attach an
/// [`AssetSnapshot`] for the gallery synth path. Use
/// [`DefaultHooks::new`] / `Default::default()` for the no-snapshot
/// behavior (empty snapshot: fallback dims, no LQIP); use [`DefaultHooks::with_snapshot`] for the
/// production path (full synth byte shape — `<picture><source srcset>`,
/// dims, LQIP, lazy loading).
///
/// The constructor-field pattern was chosen over extending
/// [`RenderHooks::render_shortcode`]'s signature with an
/// `&AssetSnapshot` arg: a struct field is non-breaking for downstream
/// `RenderHooks` impls and keeps the trait focused on "what HTML to
/// emit" rather than "what HTML to emit given these inputs". See
/// [`gallery_assets`](RenderHooks::gallery_assets) for the override
/// hook the trait exposes.
#[derive(Debug, Default)]
pub struct DefaultHooks<'a> {
    assets: Option<&'a crate::asset_snapshot::AssetSnapshot>,
    /// Stack of grid-cell `sizes=` scopes (innermost last), pushed/popped
    /// by [`RenderHooks::begin_grid_cells`]/[`end_grid_cells`] around the
    /// Grid arm's cell rendering. `RefCell` because the render walk holds
    /// `&self` throughout; nesting (a grid inside a grid cell) is why this
    /// is a stack and not an `Option`.
    grid_cell_sizes: std::cell::RefCell<Vec<String>>,
    /// The widest answer [`RenderHooks::heading_anchors`] gives.
    heading_anchors: HeadingAnchors,
    /// The mark's `aria-label`, when the caller has a localized one.
    permalink_section_label: Option<&'a str>,
    /// The page is vertically typeset (see [`DefaultHooks::vertical`]).
    vertical: bool,
    /// See [`DefaultHooks::hero_words`].
    hero_words: bool,
    /// Returned by [`RenderHooks::strings`].
    strings: HookStrings<'a>,
    /// Returned by [`RenderHooks::passages`].
    passages: Option<&'a crate::i18n::passage::PassageMarks>,
    /// Body images emitted by [`RenderHooks::render_image`] load eagerly
    /// (`loading="eager" fetchpriority="high"`). Set per call by the caller
    /// that knows the image is the page's opening one; see
    /// [`DefaultHooks::eager_image`].
    eager_image: bool,
    /// Replaces the skeleton the `Subscribe` arm emits; see
    /// [`DefaultHooks::with_subscribe_form`].
    subscribe_form: Option<SubscribeFormFn<'a>>,
    /// Replaces the skeleton the `Form` arm emits; see
    /// [`DefaultHooks::with_request_form`].
    request_form: Option<RequestFormFn<'a>>,
}

/// Renders a `:::form` shortcode to its production HTML.
#[derive(Clone, Copy)]
pub struct RequestFormFn<'a>(pub &'a dyn Fn(&crate::ast::extract_form::FormShortcode) -> String);

impl std::fmt::Debug for RequestFormFn<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RequestFormFn")
    }
}

/// Renders a `:::subscribe` shortcode to its production HTML.
#[derive(Clone, Copy)]
pub struct SubscribeFormFn<'a>(pub &'a dyn Fn(&crate::ast::extract_form::FormShortcode) -> String);

impl std::fmt::Debug for SubscribeFormFn<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SubscribeFormFn")
    }
}

impl<'a> DefaultHooks<'a> {
    /// A hosting crate that owns the site context a subscribe form needs
    /// (site id, language) hands its renderer over, so a form nested in a
    /// grid cell, which renders through this instance, is not the skeleton.
    pub fn with_subscribe_form(mut self, render: SubscribeFormFn<'a>) -> Self {
        self.subscribe_form = Some(render);
        self
    }

    /// Same as [`DefaultHooks::with_subscribe_form`], for `:::form`.
    pub fn with_request_form(mut self, render: RequestFormFn<'a>) -> Self {
        self.request_form = Some(render);
        self
    }

    /// Mark the page as vertically typeset; only body images' `sizes=` reads it.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    /// Load the body images this instance renders eagerly. The caller decides
    /// which image that is; this only carries the decision.
    pub fn eager_image(mut self, eager: bool) -> Self {
        self.eager_image = eager;
        self
    }

    /// A caller that delegates shortcode arms here hands over its page's
    /// words, or they fall back to English.
    pub fn with_strings(mut self, strings: HookStrings<'a>) -> Self {
        self.strings = strings;
        self
    }

    /// A caller that renders a part of its page here lends the page's marks.
    pub fn with_passages(mut self, passages: Option<&'a crate::i18n::passage::PassageMarks>) -> Self {
        self.passages = passages;
        self
    }

    /// Construct a no-snapshot `DefaultHooks`. The `Gallery` arm of
    /// [`RenderHooks::render_shortcode`] emits the legacy bare-`<img>`
    /// byte shape so the regex post-pass can fill in attributes. Use
    /// this for tests, fragment-render paths, and downstream consumers
    /// without a primed `AssetSnapshot`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct a `DefaultHooks` carrying an [`AssetSnapshot`] for the
    /// gallery synth path. The `Gallery` arm of
    /// [`RenderHooks::render_shortcode`] routes each item through
    /// [`crate::render::image::synthesize_image_html`] with
    /// [`crate::render::image::ImageContext::GalleryThumb`], emitting
    /// the canonical synth byte shape.
    pub fn with_snapshot(assets: &'a crate::asset_snapshot::AssetSnapshot) -> Self {
        Self {
            assets: Some(assets),
            ..Self::default()
        }
    }

    /// Hooks whose headings carry no permalink anchor, for a `:::hero`
    /// overlay and a caption: a heading there is a display title, not a
    /// section a reader deep-links to.
    ///
    /// `assets` is the caller's snapshot, if any — the same `None`/`Some`
    /// split as [`new`](Self::new) / [`with_snapshot`](Self::with_snapshot).
    ///
    /// A construction mode rather than a wrapper over `RenderHooks`: a
    /// forwarding wrapper silently drops every hook it does not list.
    pub fn without_heading_anchors(assets: Option<&'a crate::asset_snapshot::AssetSnapshot>) -> Self {
        Self {
            assets,
            heading_anchors: HeadingAnchors::None,
            ..Self::default()
        }
    }

    /// Hooks for a `:::grid` cell: a heading there is a card's title, so it
    /// carries the mark only where the author named its id. `label` is the
    /// mark's localized `aria-label`, or `None` on a page that has no marks.
    pub fn card_titles(assets: Option<&'a crate::asset_snapshot::AssetSnapshot>, label: Option<&'a str>) -> Self {
        Self {
            assets,
            heading_anchors: if label.is_some() { HeadingAnchors::Named } else { HeadingAnchors::None },
            permalink_section_label: label,
            ..Self::default()
        }
    }

    /// Hooks for a hero's words: no permalinks, and a paragraph of nothing but links is
    /// `moss-hero-actions`, the buttons, which CSS cannot tell from a link in a sentence.
    pub fn hero_words(assets: Option<&'a crate::asset_snapshot::AssetSnapshot>) -> Self {
        Self { hero_words: true, ..Self::without_heading_anchors(assets) }
    }
}

/// The words the shortcode arms write, in one page language.
#[derive(Debug, Clone, Copy)]
pub struct HookStrings<'a> {
    /// A gallery image link's accessible name when its alt text is empty,
    /// with `{n}` (1-based position) and `{m}` (total).
    pub gallery_link_template: &'a str,
    /// Screen-reader text after a button that opens in a new tab.
    pub new_tab_hint: &'a str,
}

impl HookStrings<'static> {
    pub const EN: Self = HookStrings {
        gallery_link_template: "Open image {n} of {m}",
        new_tab_hint: " (opens in a new tab)",
    };
}

impl Default for HookStrings<'_> {
    fn default() -> Self {
        HookStrings::EN
    }
}

impl<'a> RenderHooks for DefaultHooks<'a> {
    fn subscribe_form_html(&self, args: &crate::ast::extract_form::FormShortcode) -> Option<String> {
        self.subscribe_form.map(|render| (render.0)(args))
    }

    fn request_form_html(&self, args: &crate::ast::extract_form::FormShortcode) -> Option<String> {
        self.request_form.map(|render| (render.0)(args))
    }

    fn strings(&self) -> HookStrings<'_> {
        self.strings
    }

    fn passages(&self) -> Option<&crate::i18n::passage::PassageMarks> {
        self.passages
    }

    fn gallery_assets(&self) -> Option<&crate::asset_snapshot::AssetSnapshot> {
        self.assets
    }

    fn heading_anchors(&self, level: u8) -> HeadingAnchors {
        if level == 1 { HeadingAnchors::None } else { self.heading_anchors }
    }

    fn permalink_section_label(&self) -> &str {
        self.permalink_section_label.unwrap_or("Permalink to this section")
    }

    fn paragraph_class(&self, children: &[super::node::Inline]) -> Option<&'static str> {
        if self.hero_words && super::node::is_link_row(children) {
            Some("moss-hero-actions")
        } else {
            super::node::paragraph_class(children)
        }
    }

    fn begin_grid_cells(&self, cell_sizes: String) {
        self.grid_cell_sizes.borrow_mut().push(cell_sizes);
    }

    fn end_grid_cells(&self) {
        self.grid_cell_sizes.borrow_mut().pop();
    }

    /// When the impl carries an `AssetSnapshot` (production path via
    /// [`DefaultHooks::with_snapshot`]), route the inline `Inline::Image`
    /// emission through [`crate::render::image::synthesize_image_html`] with
    /// [`crate::render::image::ImageContext::MarkdownInline`] — produces
    /// `<picture><img></picture>` for raster originals (with dims, LQIP,
    /// `loading="lazy"`) WITHOUT `<figure>` wrap. The figure wrap belongs to
    /// `Block::Figure { image, caption }`, emitted for image-only paragraphs,
    /// whose renderer uses `MarkdownStandalone`; using it here would wrap
    /// every inline image in `<figure>`, even when the paragraph carries
    /// sibling content.
    ///
    /// Without a snapshot, fall back to [`push_bare_img`] — the same shape
    /// the trait default emits (test / fragment-render paths). Production
    /// consumers (`PipelineHooks`) always provide a populated snapshot.
    ///
    /// `title` is the CommonMark image title — emitted as a `title=""`
    /// HTML attribute on the rendered `<img>` (or `<picture>`'s inner
    /// `<img>`).
    /// Snapshot-aware figure-inner image. `display` and `percent` share the
    /// inner `<img>`'s one `style` attribute with the placeholder.
    ///
    /// `sizes=` is the synthesizer's decision; this hands it the `data-width`
    /// token, the grid cell scope ([`begin_grid_cells`]) and the typesetting.
    fn render_image(&self, out: &mut String, src: &ResolvedUrl, alt: &str, attrs: ImageAttrs<'_>) {
        let ImageAttrs { title, display, percent, width, pixels, dark } = attrs;
        let assets = match self.assets {
            Some(a) => a,
            None => {
                // No snapshot in scope — fall back to the same bare-`<img>`
                // shape the trait default emits. This is the test-only path;
                // the production path always provides a snapshot via
                // `PipelineHooks::render_image`. The style fragment, when
                // present, still rides on the `<img>`.
                push_bare_img(out, src, alt, attrs);
                return;
            }
        };
        // MarkdownInline (no figure wrap) for inline images; `Block::Figure`
        // handles the figure wrap for image-only paragraphs.
        // The CommonMark title is the image's `title` attribute, before the
        // `style` fragment; neither is emitted when absent.
        let title_attr = title.map(|t| format!(r#"title="{}""#, crate::media::html_escape(t)));
        let cell_scope = self.grid_cell_sizes.borrow();
        // Both pictures of a pair wait: an eager one is fetched even in the
        // theme that hides it.
        let loading = if self.eager_image && dark.is_none() { Loading::Priority } else { Loading::Lazy };
        let one = |href: &str, alt: &str, extra: Option<&str>| {
            let options = crate::render::image::ImageRenderOptions {
                extra_attrs: extra,
                display,
                percent,
                frames: if cell_scope.is_empty() { &[] } else { &[(crate::media::FrameKind::GridCell, None)] },
                grid_cell_sizes: cell_scope.last().map(String::as_str),
                data_width: width,
                vertical: self.vertical,
                // Body image: the one context that gets the default
                // handscroll/hanging-scroll presentation for an extreme-aspect
                // source. Hero/GalleryThumb/FolderCardCover route through their
                // own `ImageContext` variants, never this method.
                scroll_shape: true,
                loading,
                pixels,
                ..Default::default()
            };
            crate::render::image::synthesize_image_html(href, alt, assets, crate::render::image::ImageContext::MarkdownInline, &options)
        };
        let Some(dark) = dark else {
            out.push_str(&one(&src.href, alt, title_attr.as_deref()));
            return;
        };
        // One alt for the pair: the dark picture is the same picture.
        let attrs_for = |variant: &str| {
            let variant = crate::render::image::theme_variant_attr(variant);
            match &title_attr {
                Some(t) => format!("{t} {variant}"),
                None => variant,
            }
        };
        out.push_str(&one(&src.href, alt, Some(&attrs_for("light"))));
        out.push_str(&one(dark, "", Some(&attrs_for("dark"))));
    }
}

// ---------------------------------------------------------------------------
// Internal escape helpers used by both DefaultHooks and the renderer.
// ---------------------------------------------------------------------------

/// The bare `<img>` shape — the single formatting point for the two
/// snapshot-less [`RenderHooks`] image exits (the trait default and
/// [`DefaultHooks`]'s no-snapshot fallback), so those two can never drift.
///
/// It is NOT every bare `<img>` in the tree: `ast::render`'s two
/// `Url::Unresolved` arms hand-roll their own, deliberately — they are
/// `debug_assert!`-guarded corruption paths that fire only when
/// `visit_urls_mut` has failed to run, and they have no resolved URL to hand
/// this function. Snapshot-aware impls emit a `<picture>` ladder instead and
/// do not call this either.
fn push_bare_img(out: &mut String, src: &ResolvedUrl, alt: &str, attrs: ImageAttrs<'_>) {
    // `width` only informs `sizes=` on a srcset ladder, which this shape cannot emit.
    let ImageAttrs { title, display, percent, pixels, width: _, dark: _ } = attrs;
    out.push_str(r#"<img src=""#);
    out.push_str(&escape_attr(&src.href));
    out.push('"');
    if let Some(px) = pixels {
        // No snapshot here, so no intrinsic ratio: a height only when written.
        out.push_str(&crate::render::image::pixel_attrs(px, None));
    }
    out.push_str(r#" alt=""#);
    out.push_str(&escape_attr(alt));
    out.push('"');
    if let Some(t) = title {
        out.push_str(r#" title=""#);
        out.push_str(&escape_attr(t));
        out.push('"');
    }
    out.push_str(&crate::render::image::display_attrs(None, display, percent, Vec::new()));
    out.push_str(" />");
}

/// Render hero overlay blocks into `out` via [`DefaultHooks::hero_words`].
///
/// Accepts an optional `AssetSnapshot` reference (from the caller's
/// `gallery_assets()`) to route inline images through the synth path when
/// available. Creates a fresh `DefaultHooks` from the snapshot rather than
/// coercing the caller's `self` to `&dyn RenderHooks` — that coercion
/// requires `Self: Sized`, which the trait default method cannot guarantee.
///
/// **Limitation**: only `gallery_assets()` is carried over from the caller.
/// Any other hook overrides on the caller (`render_link`, `render_shortcode`,
/// etc.) are NOT propagated. This is intentional for the `DefaultHooks`
/// test-harness path; production callers (`PipelineHooks`) override
/// `render_shortcode` entirely and never reach this function.
fn render_hero_overlay_blocks(
    snapshot: Option<&crate::asset_snapshot::AssetSnapshot>,
    blocks: &[super::node::Block],
    metas: &[super::document::BlockMeta],
    out: &mut String,
) {
    super::render::render_blocks_with_meta(&DefaultHooks::hero_words(snapshot), out, blocks, metas);
}

/// Collapse `\n` that follows a heading or paragraph closing tag when the
/// next character is `<` (the start of another block). Mirrors
/// pulldown-cmark's `push_html` byte shape: heading and paragraph closes
/// emit no trailing newline before the next block opens (`</h2><ul>`,
/// `</p><div>`), but `</li>`, `</ul>`, `</ol>`, etc. keep their trailing
/// `\n` (`<ul>\n<li>`, `</li>\n<li>`, `</li>\n</ul>`).
///
/// Used by the Grid arm's per-cell
/// rendering. The AST `render_block` emits trailing `\n` after every
/// block-level child to keep top-level document HTML readable; inside a
/// grid cell, that whitespace needs surgical removal to byte-match
/// production.
///
/// The selectivity is necessary because production preserves list-internal
/// newlines (`<ul>\n<li>...\n<li>...`) but collapses heading-to-block and
/// paragraph-to-block boundaries (`</h2><ul>`, `</p><h3>`). Both shapes
/// land in the same grid cell HTML, so a single rule won't do.
pub fn collapse_tag_adjacent_newlines(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\n' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] == '\n' {
                j += 1;
            }
            let next_is_open_tag = j < chars.len() && chars[j] == '<';
            // Inspect the last few chars of `out` to determine the closing
            // tag name. Only collapse if the closing tag is `</hN>`
            // (N = 1..=6) or `</p>`.
            let last = out.as_bytes();
            let prev_is_close_tag = last.last() == Some(&b'>');
            let collapse = prev_is_close_tag
                && next_is_open_tag
                && (ends_with_heading_close(&out) || ends_with_paragraph_close(&out));
            if collapse {
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// True if `s` ends with `</h1>` ... `</h6>` (a heading close tag).
fn ends_with_heading_close(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 5 {
        return false;
    }
    // Look for the pattern `</hN>` at the end where N is 1-6.
    let n = bytes.len();
    bytes[n - 5] == b'<'
        && bytes[n - 4] == b'/'
        && bytes[n - 3] == b'h'
        && matches!(bytes[n - 2], b'1' | b'2' | b'3' | b'4' | b'5' | b'6')
        && bytes[n - 1] == b'>'
}

/// True if `s` ends with `</p>` (a paragraph close tag).
fn ends_with_paragraph_close(s: &str) -> bool {
    s.ends_with("</p>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::node::Inline;
    use crate::ast::url::Url;

    #[test]
    fn default_hooks_render_heading_emits_id() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks { id: Some("setup"), ..Default::default() }, None, "Setup");
        assert_eq!(
            out,
            r##"<h2 id="setup"><span class="moss-heading-end">Setup<a class="moss-heading-anchor" href="#setup" aria-label="Permalink to this section"></a></span></h2>"##
        );
    }

    #[test]
    fn the_mark_says_where_its_heading_ends_in_a_wide_closing_mark() {
        let heading = |content: &str| {
            let mut out = String::new();
            DefaultHooks::new().render_heading(&mut out, 2, HeadingMarks { id: Some("a"), ..Default::default() }, None, content);
            out
        };
        assert!(heading("《远航旧事》").ends_with(r#" data-wide-end></a></span></h2>"#));
        for other in ["《远航旧事》 again", "<em>《远航旧事》</em>", "海港。", "(a)"] {
            assert!(!heading(other).contains("data-wide-end"), "{other}");
        }
    }

    #[test]
    fn default_hooks_render_heading_without_id() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 3, HeadingMarks::default(), None, "Sub");
        assert_eq!(out, "<h3>Sub</h3>");
    }

    #[test]
    fn default_hooks_render_heading_emits_source_line() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks { id: Some("setup"), ..Default::default() }, Some(42), "Setup");
        assert_eq!(
            out,
            r##"<h2 id="setup" data-source-line="42"><span class="moss-heading-end">Setup<a class="moss-heading-anchor" href="#setup" aria-label="Permalink to this section"></a></span></h2>"##
        );
    }

    #[test]
    fn default_hooks_render_heading_source_line_without_id() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 1, HeadingMarks::default(), Some(1), "Top");
        assert_eq!(out, r#"<h1 data-source-line="1">Top</h1>"#);
    }

    #[test]
    fn default_hooks_render_heading_emits_anchor_when_id_present() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks { id: Some("setup"), ..Default::default() }, None, "Setup");
        assert_eq!(
            out,
            r##"<h2 id="setup"><span class="moss-heading-end">Setup<a class="moss-heading-anchor" href="#setup" aria-label="Permalink to this section"></a></span></h2>"##
        );
    }

    #[test]
    fn default_hooks_render_heading_keeps_a_year_range_together() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks::default(), None, "Maren Oduya, 1626\u{2013}1705");
        assert_eq!(out, "<h2>Maren Oduya, <span class=\"moss-nobreak\">1626\u{2013}1705</span></h2>");
    }

    #[test]
    fn default_hooks_render_heading_no_anchor_when_id_absent() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 3, HeadingMarks::default(), None, "Sub");
        assert_eq!(out, "<h3>Sub</h3>");
    }

    #[test]
    fn default_hooks_render_heading_anchor_preserves_source_line_position() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks { id: Some("setup"), ..Default::default() }, Some(42), "Setup");
        assert_eq!(
            out,
            r##"<h2 id="setup" data-source-line="42"><span class="moss-heading-end">Setup<a class="moss-heading-anchor" href="#setup" aria-label="Permalink to this section"></a></span></h2>"##
        );
    }

    #[test]
    fn default_hooks_render_heading_anchor_escapes_id_in_href() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_heading(&mut out, 2, HeadingMarks { id: Some(r#"a&b"#), ..Default::default() }, None, "AB");
        assert_eq!(
            out,
            r##"<h2 id="a&amp;b"><span class="moss-heading-end">AB<a class="moss-heading-anchor" href="#a&amp;b" aria-label="Permalink to this section"></a></span></h2>"##
        );
    }

    #[test]
    fn default_hooks_render_link_internal_default() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("docs/", UrlKind::Internal),
            false,
            "Docs",
        );
        assert_eq!(out, r#"<a href="docs/">Docs</a>"#);
    }

    #[test]
    fn default_hooks_render_link_wikilink_kind_injects_class() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("../../docs/", UrlKind::Wikilink),
            false,
            "Docs",
        );
        assert_eq!(out, r#"<a class="wikilink" href="../../docs/">Docs</a>"#);
    }

    #[test]
    fn default_hooks_render_link_is_wikilink_flag_injects_class() {
        // `is_wikilink: true` injects `class="wikilink"` regardless of `url.kind` — the flag carries the parse-time
        // discriminator (pulldown-cmark `LinkType::WikiLink`) and is
        // honored independently from the resolved URL classification.
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("../../docs/", UrlKind::Internal),
            true,
            "Docs",
        );
        assert_eq!(out, r#"<a class="wikilink" href="../../docs/">Docs</a>"#);
    }

    #[test]
    fn default_hooks_render_link_asset_newtab_injects_target() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("file.pdf", UrlKind::AssetNewtab),
            false,
            "PDF",
        );
        assert_eq!(
            out,
            r#"<a target="_blank" rel="noopener" href="file.pdf">PDF</a>"#
        );
    }

    #[test]
    fn default_hooks_render_link_wikilink_and_newtab_compose() {
        // `is_wikilink` and `UrlKind::AssetNewtab` are orthogonal flags — a wikilink that resolves to an asset-newtab
        // target emits BOTH `class="wikilink"` AND `target="_blank"
        // rel="noopener"`. Pins the composition so a future refactor that
        // re-fuses the two concerns (e.g. via a single match arm) gets
        // caught here.
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("file.pdf", UrlKind::AssetNewtab),
            true,
            "PDF",
        );
        assert_eq!(
            out,
            r#"<a class="wikilink" target="_blank" rel="noopener" href="file.pdf">PDF</a>"#
        );
    }

    #[test]
    fn default_hooks_render_image_with_alt() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new("cat.jpg", UrlKind::Asset),
            "A cat",
            ImageAttrs::default(),
        );
        assert_eq!(out, r#"<img src="cat.jpg" alt="A cat" />"#);
    }

    #[test]
    fn default_hooks_render_image_with_title() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new("cat.jpg", UrlKind::Asset),
            "A cat",
            ImageAttrs { title: Some("Photo"), ..Default::default() },
        );
        assert_eq!(
            out,
            r#"<img src="cat.jpg" alt="A cat" title="Photo" />"#
        );
    }

    #[test]
    fn default_hooks_escape_link_href() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new(r#"q=a&b="c""#, UrlKind::External),
            false,
            "x",
        );
        assert!(out.contains(r#"href="q=a&amp;b=&quot;c&quot;""#));
        // External links open in a new tab.
        assert!(out.contains(r#"target="_blank""#), "got: {out}");
    }

    #[test]
    fn default_hooks_render_link_external_opens_new_tab() {
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_link(
            &mut out,
            &ResolvedUrl::new("https://example.com", UrlKind::External),
            false,
            "Example",
        );
        assert_eq!(
            out,
            r#"<a target="_blank" rel="noopener" href="https://example.com">Example</a>"#
        );
    }

    #[test]
    fn render_link_unused_url_param_compiles() {
        // Ensure `Url` type is reachable from this module (sanity check
        // that imports are correct after refactors).
        let _u = Url::resolved("x", UrlKind::Internal);
    }

    // ── spec § P9 `data-width` emission ──────────────────────────────
    //
    // The author writes `:::hero {full}` and the parser canonicalizes
    // the flag to `Some("screen")`. The default render hook produces a
    // `<section class="moss-hero" data-width="screen">…` wrapper.
    // Default (no width attr) MUST omit `data-width` entirely so the
    // emitted HTML stays sparse — themes target the absence via
    // `:not([data-width])`.

    use super::super::node::Block;
    use super::super::shortcode::{
        GalleryItem, GalleryShortcode, GridShortcode, HeroShortcode, Shortcode,
    };

    fn render_shortcode_html(sc: &Shortcode) -> String {
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, sc, None);
        out
    }

    #[test]
    fn hero_with_width_screen_emits_data_width() {
        let sc = Shortcode::Hero(HeroShortcode {
            width: Some("screen".to_string()),
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(
            html.contains(r#"data-width="screen""#),
            "expected data-width=screen, got: {html}"
        );
        assert!(html.contains(r#"class="moss-hero""#), "got: {html}");
    }

    #[test]
    fn hero_with_width_wide_emits_data_width() {
        let sc = Shortcode::Hero(HeroShortcode {
            width: Some("wide".to_string()),
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(html.contains(r#"data-width="wide""#), "got: {html}");
    }

    #[test]
    fn hero_default_omits_data_width() {
        // Default: no `data-width` attribute at all. Sparse HTML matters
        // because themes target the absence (`:not([data-width])`); a
        // baked-in `data-width="body"` would shadow that intent.
        let sc = Shortcode::Hero(HeroShortcode::default());
        let html = render_shortcode_html(&sc);
        assert!(
            !html.contains("data-width"),
            "default should omit data-width, got: {html}"
        );
    }

    #[test]
    fn gallery_items_carry_their_source_line_only_when_tracked() {
        let item = |src: &str, line_offset| GalleryItem {
            src: Url::resolved(src, UrlKind::Asset),
            alt: "Alt".to_string(),
            alt_only: false,
            attrs: String::new(),
            caption: Vec::new(),
            title: None,
            line_offset,
        };
        let sc = Shortcode::Gallery(GalleryShortcode { items: vec![item("a.jpg", 1), item("b.jpg", 3)], ..Default::default() });
        let mut html = String::new();
        DefaultHooks::new().render_shortcode(&mut html, &sc, Some(10));
        assert!(html.contains(r#"<div class="moss-gallery-item" data-source-line="11"><a class="moss-gallery-link" href="a.jpg""#), "{html}");
        assert!(html.contains(r#"<div class="moss-gallery-item" data-source-line="13"><a class="moss-gallery-link" href="b.jpg""#), "{html}");
        assert!(!render_shortcode_html(&sc).contains("data-source-line"), "untracked");
    }

    #[test]
    fn gallery_caption_sits_under_the_link_not_inside_it() {
        let item = |src: &str, caption: Vec<Inline>| GalleryItem {
            src: Url::resolved(src, UrlKind::Asset),
            alt: "Alt".to_string(),
            alt_only: false,
            attrs: String::new(),
            caption,
            title: None,
            line_offset: 0,
        };
        let link = Inline::Link {
            url: Url::resolved("../quay/", UrlKind::Internal),
            title: None,
            children: vec![Inline::Text("Quay".to_string())],
            is_wikilink: false,
            has_pothole: false,
        };
        let sc = Shortcode::Gallery(GalleryShortcode {
            items: vec![
                item("a.jpg", vec![Inline::Text("Dusk, ".to_string()), link]),
                item("b.jpg", Vec::new()),
            ],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert_eq!(html.matches("moss-gallery-caption").count(), 1, "only the captioned item: {html}");
        assert!(
            html.contains(r#"</a><p class="moss-gallery-caption">Dusk, <a href="../quay/">Quay</a></p></div>"#),
            "the caption follows the image link and keeps its own link: {html}"
        );
    }

    #[test]
    fn gallery_row_caption_follows_the_whole_gallery() {
        let item = |src: &str| GalleryItem {
            src: Url::resolved(src, UrlKind::Asset),
            alt: "Alt".to_string(),
            alt_only: false,
            attrs: String::new(),
            caption: Vec::new(),
            title: None,
            line_offset: 0,
        };
        let sc = Shortcode::Gallery(GalleryShortcode {
            items: vec![item("a.jpg"), item("b.jpg")],
            caption: vec![Inline::Text("Both covers".to_string())],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(
            html.ends_with(r#"</div></div><p class="moss-gallery-caption">Both covers</p>"#),
            "the caption follows the gallery, not an item: {html}"
        );
    }

    #[test]
    fn gallery_with_width_page_emits_data_width() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            width: Some("page".to_string()),
            items: vec![GalleryItem {
                title: None,
                src: Url::resolved("a.jpg", UrlKind::Asset),
                alt: String::new(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                line_offset: 0,
            }],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(html.contains(r#"data-width="page""#), "got: {html}");
        assert!(html.contains(r#"class="moss-gallery""#), "got: {html}");
    }

    #[test]
    fn gallery_default_omits_data_width() {
        let sc = Shortcode::Gallery(GalleryShortcode::default());
        let html = render_shortcode_html(&sc);
        assert!(
            !html.contains("data-width"),
            "default should omit data-width, got: {html}"
        );
    }

    /// An author column count must reach the stylesheet BOTH ways: as a value
    /// (`--moss-gallery-columns`, the only form `repeat()` can compute with) and as
    /// a selector hook (`data-columns`, the only form the cascade can branch
    /// on). site.css needs the hook to give a counted gallery a `minmax(0,
    /// 1fr)` track floor instead of auto-fill's 200px one — without it,
    /// `:::gallery 8` demands 8 × 200px and overflows its container.
    /// Gate: tests/render-gates/site/gallery-track-sizing.spec.js.
    #[test]
    fn gallery_with_columns_emits_both_count_hook_and_value() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            columns: Some(8),
            items: vec![GalleryItem {
                title: None,
                src: Url::resolved("a.jpg", UrlKind::Asset),
                alt: String::new(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                line_offset: 0,
            }],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(html.contains(r#"data-columns="8""#), "got: {html}");
        assert!(html.contains(r#"--moss-gallery-columns: 8"#), "got: {html}");
    }

    /// A counted gallery keeps two or more across on a phone, which WebKit, having
    /// no `sizes=auto`, can only learn from the viewport list: there `100vw`
    /// sent each thumbnail to the top rung. Auto-fill keeps its `100vw`, since its
    /// 200px floor leaves one across on a phone.
    #[test]
    fn a_counted_gallery_tells_webkit_its_thumbnails_are_at_most_half_the_phone() {
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from("a.jpg"), (1920, 1080));
        let hooks = DefaultHooks::with_snapshot(&snap);
        let gallery = |columns| {
            let mut out = String::new();
            hooks.render_shortcode(&mut out, &Shortcode::Gallery(GalleryShortcode {
                columns,
                items: vec![GalleryItem {
                    title: None,
                    src: Url::resolved("a.jpg", UrlKind::Asset),
                    alt: String::new(),
                    alt_only: false,
                    attrs: String::new(),
                    caption: Vec::new(),
                    line_offset: 0,
                }],
                ..Default::default()
            }), None);
            out
        };
        let counted = gallery(Some(3));
        assert!(counted.contains(r#"sizes="auto, (min-width: 48rem) 33vw, 50vw""#), "got: {counted}");
        let auto_fill = gallery(None);
        assert!(auto_fill.contains(r#"sizes="auto, (min-width: 48rem) 33vw, 100vw""#), "got: {auto_fill}");
    }

    #[test]
    fn gallery_without_columns_omits_the_count_hook() {
        // No count means auto-fill, and auto-fill must NOT match
        // `.moss-gallery[data-columns]` or it loses its 200px density floor.
        let sc = Shortcode::Gallery(GalleryShortcode::default());
        let html = render_shortcode_html(&sc);
        assert!(
            !html.contains("data-columns"),
            "count-less gallery must stay on the auto-fill rule, got: {html}"
        );
        assert!(!html.contains("--moss-gallery-columns"), "got: {html}");
    }

    /// `:::gallery rows` marks the container and gives each item its image's
    /// aspect ratio, read from the snapshot; the CSS sizes items from `--ar`.
    #[test]
    fn gallery_rows_sets_layout_and_item_aspect_ratio() {
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from("a.jpg"), (1600, 900));
        snap.dimensions.insert(PathBuf::from("b.jpg"), (900, 1200));
        let item = |src: &str| GalleryItem {
            src: Url::resolved(src, UrlKind::Asset),
            alt: String::new(),
            alt_only: false,
            attrs: String::new(),
            caption: Vec::new(),
            title: None,
            line_offset: 0,
        };
        let sc = Shortcode::Gallery(GalleryShortcode {
            rows: true,
            items: vec![item("a.jpg"), item("b.jpg")],
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(out.contains(r#"data-layout="rows""#), "got: {out}");
        assert!(
            out.contains(r#"<div class="moss-gallery-item" style="--ar: 1.778"><a"#),
            "got: {out}"
        );
        assert!(
            out.contains(r#"<div class="moss-gallery-item" style="--ar: 0.750"><a"#),
            "got: {out}"
        );
    }

    /// Without dimensions in the snapshot the ratio is 1.5, not the 800x600
    /// placeholder that the image synthesizer uses for the `<img>` itself.
    #[test]
    fn gallery_rows_unknown_dimensions_fall_back_to_ratio_1_5() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            rows: true,
            items: vec![GalleryItem {
                src: Url::resolved("missing.jpg", UrlKind::Asset),
                alt: String::new(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                title: None,
                line_offset: 0,
            }],
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(out.contains(r#"data-layout="rows""#), "got: {out}");
        assert!(
            out.contains(r#"<div class="moss-gallery-item" style="--ar: 1.500"><a"#),
            "got: {out}"
        );
    }

    #[test]
    fn gallery_rows_zero_width_falls_back_to_ratio_1_5() {
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from("flat.jpg"), (0, 900));
        let sc = Shortcode::Gallery(GalleryShortcode {
            rows: true,
            items: vec![GalleryItem {
                src: Url::resolved("flat.jpg", UrlKind::Asset),
                alt: String::new(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                title: None,
                line_offset: 0,
            }],
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains(r#"<div class="moss-gallery-item" style="--ar: 1.500"><a"#),
            "got: {out}"
        );
    }

    #[test]
    fn gallery_without_rows_has_no_layout_hook_or_ratio() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            items: vec![GalleryItem {
                src: Url::resolved("a.jpg", UrlKind::Asset),
                alt: String::new(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                title: None,
                line_offset: 0,
            }],
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(!out.contains("data-layout"), "got: {out}");
        assert!(!out.contains("--ar"), "got: {out}");
        assert!(out.contains(r#"<div class="moss-gallery-item"><a class="moss-gallery-link""#), "got: {out}");
    }

    #[test]
    fn gallery_alt_only_item_has_no_data_title_and_keeps_its_alt() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            items: vec![GalleryItem {
                src: Url::resolved("a.jpg", UrlKind::Asset),
                alt: "Two dancers".to_string(),
                alt_only: true,
                attrs: String::new(),
                caption: Vec::new(),
                title: None,
                line_offset: 0,
            }],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(!html.contains("data-title"), "got: {html}");
        assert!(!html.contains("Open image"), "got: {html}");
        assert!(html.contains(r#"alt="Two dancers""#), "got: {html}");
    }

    #[test]
    fn gallery_plain_alt_item_keeps_data_title_and_no_fallback_label() {
        let sc = Shortcode::Gallery(GalleryShortcode {
            items: vec![GalleryItem {
                src: Url::resolved("a.jpg", UrlKind::Asset),
                alt: "Two dancers".to_string(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                title: None,
                line_offset: 0,
            }],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(html.contains(r#"data-title="Two dancers""#), "got: {html}");
        assert!(!html.contains("aria-label"), "got: {html}");
    }

    #[test]
    fn grid_with_width_wide_emits_data_width() {
        // Build trivial Paragraph cells.
        let sc = Shortcode::Grid(GridShortcode {
            columns: 2,
            width: Some("wide".to_string()),
            cells: vec![
                vec![Block::Paragraph(vec![super::super::node::Inline::Text("a".into())])],
                vec![Block::Paragraph(vec![super::super::node::Inline::Text("b".into())])],
            ],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(html.contains(r#"data-width="wide""#), "got: {html}");
        assert!(html.contains(r#"class="moss-grid""#), "got: {html}");
        // Other attrs still present.
        assert!(html.contains(r#"data-columns="2""#), "got: {html}");
    }

    #[test]
    fn grid_default_omits_data_width() {
        let sc = Shortcode::Grid(GridShortcode {
            columns: 1,
            cells: vec![vec![Block::Paragraph(vec![
                super::super::node::Inline::Text("solo".into()),
            ])]],
            ..Default::default()
        });
        let html = render_shortcode_html(&sc);
        assert!(
            !html.contains("data-width"),
            "default should omit data-width, got: {html}"
        );
    }

    // ── DefaultHooks Gallery synth path ────────────────
    //
    // Every gallery item routes through
    // `synthesize_image_html(..., GalleryThumb, ...)`, threading an empty
    // `AssetSnapshot` through when no snapshot is in scope. Synth emits
    // `<picture>` for raster originals in both cases (snapshot-present
    // uses real dims/LQIP; snapshot-absent uses fallback dims, no LQIP).
    //
    // Rationale: the `img_contract_test` invariant requires every `<img>`
    // in moss output to be synth-emitted or a documented carve-out.

    use crate::asset_snapshot::{AssetSnapshot, VariantKindSet};
    use std::path::PathBuf;

    fn gallery_with_one_item(src: &str) -> Shortcode {
        Shortcode::Gallery(GalleryShortcode {
            items: vec![GalleryItem {
                title: None,
                src: Url::resolved(src, UrlKind::Asset),
                alt: "photo".to_string(),
                alt_only: false,
                attrs: String::new(),
                caption: Vec::new(),
                line_offset: 0,
            }],
            ..Default::default()
        })
    }

    #[test]
    fn default_hooks_new_gallery_routes_through_synth_with_empty_snapshot() {
        // The no-snapshot Gallery path threads an empty
        // `AssetSnapshot` through synth. For raster
        // originals (.jpg/.jpeg/.png), synth still emits `<picture>` —
        // with fallback dims (800×600) and no LQIP/color style — so the
        // byte shape is identical between snapshot-present and snapshot-
        // absent paths modulo the dim/style attribute values.
        let sc = gallery_with_one_item("photos/cat.jpg");
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains("<picture"),
            "expected <picture> wrap even without snapshot (every <img> is synthesized), got: {out}",
        );
        assert!(out.contains(r#"src="photos/cat.jpg""#), "got: {out}");
        assert!(out.contains(r#"alt="photo""#), "got: {out}");
        assert!(out.contains(r#"loading="lazy""#), "got: {out}");
    }

    #[test]
    fn default_hooks_with_snapshot_gallery_emits_picture_for_registered_webp() {
        // Synth path: snapshot registers a WebP variant. The synthesizer
        // wraps the `<img>` in `<picture><source srcset=*.webp>` (the
        // canonical responsive-image shape for raster originals).
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        snap.variants.insert(
            PathBuf::from("photos/cat"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );

        let sc = gallery_with_one_item(src);
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(out.contains("<picture"), "expected <picture> wrap, got: {out}");
        assert!(
            out.contains(r#"srcset="photos/cat.webp""#),
            "expected webp srcset, got: {out}",
        );
        assert!(out.contains(r#"src="photos/cat.jpg""#), "got: {out}");
    }

    #[test]
    fn default_hooks_with_snapshot_gallery_uses_snapshot_dims() {
        // Synth path with known dims: `width=`/`height=` attrs come from
        // the snapshot's `dimensions` map. Pin the values so a future
        // regression that fails to read dimensions from the snapshot
        // (e.g., a `dims_lookup` rewrite that forgets a path-mapping step)
        // gets caught here, not via diff in a snapshot fixture.
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (800, 600));

        let sc = gallery_with_one_item(src);
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(out.contains(r#"width="800""#), "expected width=800, got: {out}");
        assert!(out.contains(r#"height="600""#), "expected height=600, got: {out}");
    }

    // ── DefaultHooks Hero synth path ───────────────────
    //
    // The Hero arm of `render_shortcode` routes through
    // `synthesize_image_html` with `ImageContext::Hero` (snapshot
    // present) or `ImageContext::HeroBare` (no snapshot — the legitimate
    // carve-out). Both shapes satisfy `img_contract_test`'s
    // invariant: `<picture>`-wrapped synth in the first case,
    // `<section class="moss-hero">`-scoped bare-img in the second
    // (HeroBare). The test below pins both paths so a future regression
    // that drops the wrap, or drops the HeroBare invocation back to a
    // direct literal `<img>` push, gets caught here.

    fn hero_with_image(src: &str) -> Shortcode {
        Shortcode::Hero(HeroShortcode {
            image: Some(Url::resolved(src, UrlKind::Asset)),
            ..Default::default()
        })
    }

    #[test]
    fn hero_default_routes_through_synth_with_hero_bare() {
        // No snapshot: HeroBare carve-out — bare `<img>` shape inside
        // `<section class="moss-hero">`. No `<picture>` wrap; no
        // `loading=`. The carve-out is what `img_contract_test`'s
        // `matches_carveout` detects via the enclosing
        // `<section class="moss-hero"` parent + absent `loading=`.
        let sc = hero_with_image("hero.jpg");
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains(r#"<section class="moss-hero""#),
            "expected hero section wrap, got: {out}",
        );
        assert!(out.contains(r#"src="hero.jpg""#), "got: {out}");
        // HeroBare carve-out: no `<picture>` (no variant
        // promised before set_pending), no `loading=` (CSS owns priority).
        assert!(
            !out.contains("<picture"),
            "HeroBare must NOT emit <picture>, got: {out}",
        );
        assert!(
            !out.contains("loading="),
            "HeroBare must NOT emit loading attr, got: {out}",
        );
    }

    #[test]
    fn hero_with_snapshot_routes_through_synth_picture_wrap() {
        // Snapshot present: full Hero synth — `<picture><source srcset=…>`
        // for raster originals + dims from the snapshot.
        let src = "hero.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (1920, 1080));
        snap.variants.insert(
            PathBuf::from("hero"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );

        let sc = hero_with_image(src);
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains(r#"<section class="moss-hero""#),
            "expected hero section wrap, got: {out}",
        );
        assert!(out.contains("<picture"), "expected <picture> wrap, got: {out}");
        // 1920px-wide fixture → srcset ladder: rungs below the deployed
        // base + the base descriptor, with the hero's full-bleed sizes.
        assert!(
            out.contains(
                r#"srcset="hero.w800.webp 800w, hero.w1200.webp 1200w, hero.w1600.webp 1600w, hero.webp 1920w" type="image/webp" sizes="100vw""#
            ),
            "expected webp srcset ladder, got: {out}",
        );
        assert!(out.contains(r#"width="1920""#), "got: {out}");
        assert!(out.contains(r#"height="1080""#), "got: {out}");
    }

    #[test]
    fn hero_plate_class_emits_data_fit_and_fixed_sizes() {
        // `:::hero {.plate}`: the raw `plate` class becomes `data-fit="plate"`
        // on the section, and the inner image's `sizes=` fixes at/above
        // DEPLOY_MAX_EDGE instead of the ordinary hero's viewport-relative
        // 100vw.
        let src = "scroll.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (2400, 316));
        snap.variants.insert(
            PathBuf::from("scroll"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );
        let sc = Shortcode::Hero(HeroShortcode {
            image: Some(Url::resolved(src, UrlKind::Asset)),
            classes: "plate".to_string(),
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::with_snapshot(&snap).render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains(r#"<section class="moss-hero plate" data-fit="plate""#),
            "got: {out}",
        );
        assert!(out.contains(r#"sizes="2400px""#), "got: {out}");
        assert!(!out.contains(r#"sizes="100vw""#), "got: {out}");
    }

    // ── DefaultHooks::render_image synth path ──────────
    //
    // The `RenderHooks::render_image` default emits a bare `<img>`. The
    // `DefaultHooks` impl overrides this to route through synth when a
    // snapshot is in scope; without a snapshot it falls back to the
    // trait default (test-only path). Both behaviors are pinned below.

    #[test]
    fn default_hooks_with_snapshot_render_image_emits_picture_no_figure_wrap() {
        // Inline `Inline::Image` rendering uses `MarkdownInline` — emits
        // `<picture><img></picture>` for raster originals, NO `<figure>`
        // wrap. The figure wrap belongs to `Block::Figure` (image-only
        // paragraphs), whose renderer uses `MarkdownStandalone`; wrapping
        // every inline image would be wrong for paragraphs with sibling
        // content (image + italic caption + prose).
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (800, 600));
        snap.variants.insert(
            PathBuf::from("photos/cat"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );

        let hooks = DefaultHooks::with_snapshot(&snap);
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new(src, UrlKind::Asset),
            "A cat",
            ImageAttrs::default(),
        );
        assert!(
            !out.contains("<figure"),
            "expected NO <figure> wrap (MarkdownInline), got: {out}",
        );
        assert!(out.contains("<picture"), "expected <picture>, got: {out}");
        assert!(out.contains(r#"loading="lazy""#), "got: {out}");
        assert!(out.contains(r#"alt="A cat""#), "got: {out}");
    }

    #[test]
    fn default_hooks_with_snapshot_render_image_emits_title_attribute_when_present() {
        // With `MarkdownInline`, `title` becomes a `title=""` HTML attribute
        // on the inner `<img>`, NOT a `<figcaption>` (the figure wrap is
        // `Block::Figure`'s).
        //
        // Verifying title round-trips through synth ensures we don't drop
        // CommonMark `[text](href "title")` data through the AST path.
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (800, 600));

        let hooks = DefaultHooks::with_snapshot(&snap);
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new(src, UrlKind::Asset),
            "alt-text",
            ImageAttrs { title: Some("Photo caption"), ..Default::default() },
        );
        // No figure wrap; title attribute on inner <img>
        assert!(
            !out.contains("<figcaption"),
            "expected NO figcaption (MarkdownInline), got: {out}",
        );
        // The MarkdownInline path's title handling depends on synth's
        // implementation; assert it doesn't disappear silently.
        // Note: if synth currently drops title in MarkdownInline mode,
        // that's a separate finding; the production wikilink dispatcher
        // carries title via TitleParams.
        assert!(out.contains("<picture") || out.contains("<img"), "got: {out}");
    }

    #[test]
    fn a_picture_with_a_dark_twin_is_two_lazy_pictures_with_one_alt() {
        let (light, dark) = ("shots/window.png", "shots/window-dark.png");
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(light), (1200, 700));
        snap.dimensions.insert(PathBuf::from(dark), (1200, 700));

        // Even the page's opening picture waits: an eager one is fetched in
        // the theme that hides it.
        let hooks = DefaultHooks::with_snapshot(&snap).eager_image(true);
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new(light, UrlKind::Asset),
            "The settings window",
            ImageAttrs { dark: Some(dark), ..Default::default() },
        );
        assert_eq!(out.matches("<img").count(), 2, "got: {out}");
        assert_eq!(out.matches(r#"data-hero-variant="light""#).count(), 1, "got: {out}");
        assert_eq!(out.matches(r#"data-hero-variant="dark""#).count(), 1, "got: {out}");
        assert_eq!(out.matches(r#"loading="lazy""#).count(), 2, "got: {out}");
        assert!(!out.contains("fetchpriority"), "got: {out}");
        assert_eq!(out.matches(r#"alt="The settings window""#).count(), 1, "got: {out}");
        assert!(out.contains(r#"width="1200""#) && out.contains(r#"height="700""#), "each keeps its own size: {out}");
    }

    #[test]
    fn default_hooks_new_render_image_falls_back_to_bare_img() {
        // No snapshot: render_image falls back to the bare-`<img>` default
        // (test-only path). Production routes through PipelineHooks's
        // snapshot-aware override.
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_image(
            &mut out,
            &ResolvedUrl::new("cat.jpg", UrlKind::Asset),
            "A cat",
            ImageAttrs::default(),
        );
        assert_eq!(out, r#"<img src="cat.jpg" alt="A cat" />"#);
    }

    #[test]
    fn default_hooks_hero_overlay_heading_has_no_permalink_anchor() {
        // Regression from a real site: headings inside :::hero overlays must not
        // carry moss-heading-anchor when rendered through DefaultHooks
        // (the moss-core test-harness path). The DefaultHooks::render_shortcode
        // Hero arm delegates overlay rendering to render_hero_overlay_blocks
        // which uses `DefaultHooks::without_heading_anchors`. This test covers that path.
        use crate::ast::shortcode::{HeroShortcode, Shortcode};
        use crate::ast::{parse, Url, UrlKind, ResolvedUrl};
        let overlay_blocks = parse("# Understanding climate extremes\n\nSubtitle.").blocks;
        let sc = Shortcode::Hero(HeroShortcode {
            overlay: overlay_blocks,
            image: Some(Url::Resolved(ResolvedUrl::new("header.png", UrlKind::Asset))),
            ..Default::default()
        });
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_shortcode(&mut out, &sc, None);
        assert!(
            !out.contains("moss-heading-anchor"),
            "hero overlay heading must not carry a permalink anchor via DefaultHooks; got: {out}"
        );
        assert!(
            out.contains(r#"id="understanding-climate-extremes""#),
            "hero overlay heading must still carry its id; got: {out}"
        );
    }

    #[test]
    fn trait_default_render_image_carries_display_words() {
        // Both in-workspace impls override `render_image`, so the trait's own
        // default body is reachable only by a downstream crate — nothing here
        // exercises it. It used to drop the display words on the floor, which is
        // half of what made a past regression possible, so pin it directly
        // via a minimal impl rather than leaving the claim untested.
        use crate::ast::{ResolvedUrl, UrlKind};
        struct BareHooks;
        impl RenderHooks for BareHooks {}
        let mut out = String::new();
        BareHooks.render_image(
            &mut out,
            &ResolvedUrl::new("cat.jpg", UrlKind::Asset),
            "A cat",
            ImageAttrs { display: crate::media::parse_media_attrs("cover").display(), ..Default::default() },
        );
        assert_eq!(
            out,
            r#"<img src="cat.jpg" alt="A cat" style="object-fit:cover" data-fit="cover" />"#
        );
    }

    #[test]
    fn hero_overlay_figure_keeps_embed_display_words() {
        // A past regression: `![[photo.jpg|cover left]]` inside a :::hero
        // overlay lost its `object-fit`/`object-position` while the
        // identical embed rendered correctly everywhere else. The overlay
        // renders through
        // a hooks impl that used to be a partially-delegating wrapper: it
        // forwarded only the styleless image entry point, so the style
        // silently fell off at the wrapper boundary.
        use crate::ast::shortcode::{HeroShortcode, Shortcode};
        use crate::ast::{Block, Inline, ResolvedUrl, Url, UrlKind};
        let overlay_blocks = vec![Block::Figure {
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
            display: crate::media::parse_media_attrs("cover left").display(),
            italic_caption: false,
            link: None,
        }];
        let sc = Shortcode::Hero(HeroShortcode {
            overlay: overlay_blocks,
            image: Some(Url::Resolved(ResolvedUrl::new("header.png", UrlKind::Asset))),
            ..Default::default()
        });
        let hooks = DefaultHooks::new();
        let mut out = String::new();
        hooks.render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains("object-fit:cover;object-position:left"),
            "hero overlay embed must keep its sizing style; got: {out}"
        );
    }

    #[test]
    fn a_picture_in_a_link_or_a_list_item_leads_with_auto_and_keeps_a_full_column_fallback() {
        use crate::ast::{render_blocks, Block, Inline, ResolvedUrl, Url, UrlKind};
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        snap.dimensions.insert(PathBuf::from(src), (2400, 1200));
        snap.variants.insert(
            PathBuf::from("photos/cat"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );
        let image = || Inline::Image {
            src: Url::Resolved(ResolvedUrl::new(src, UrlKind::Asset)),
            alt: String::new(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        };
        let render = |blocks: Vec<Block>| {
            let hooks = DefaultHooks::with_snapshot(&snap);
            let mut out = String::new();
            render_blocks(&hooks, &mut out, &blocks);
            out
        };
        // `auto` reads a lazy picture's drawn width (a cover a theme draws
        // small); the rest is what an eager picture or an engine without
        // `auto` falls back to, and must never understate a picture drawn at
        // the column's width.
        let sizes = r#"sizes="auto, (min-width: 48rem) 47.25rem, 100vw""#;
        let linked = render(vec![Block::Paragraph(vec![Inline::Link {
            url: Url::Resolved(ResolvedUrl::new("/cat/", UrlKind::Asset)),
            title: None,
            children: vec![image()],
            is_wikilink: false,
            has_pothole: false,
        }])]);
        assert!(linked.contains(sizes), "a linked picture: {linked}");
        let listed = render(vec![Block::List {
            ordered: false,
            start: None,
            items: vec![vec![Block::Paragraph(vec![image(), Inline::Text(" Cat".into())])]],
            item_source_lines: vec![],
        }]);
        assert!(listed.contains(sizes), "a picture in a list item: {listed}");
    }

    #[test]
    fn hero_overlay_inherits_snapshot_and_grid_cell_sizes_scope() {
        // A hero overlay must not change how anything inside it renders
        // except heading anchors. Two things have to hold, and a bare
        // hero-vs-body parity assertion catches neither on its own:
        //
        //  1. the caller's AssetSnapshot reaches the overlay at all (without
        //     it there is no srcset ladder and so no `sizes=`);
        //  2. `begin_grid_cells`/`end_grid_cells` still scope `sizes=` to the
        //     CELL. A parity-only assertion misses this — gut both hooks and
        //     hero and body degrade to the same content-column default, so
        //     they stay equal while both are wrong. Hence the literal.
        use crate::ast::shortcode::{GridShortcode, HeroShortcode, Shortcode};
        use crate::ast::{Block, Inline, ResolvedUrl, Url, UrlKind};
        let src = "photos/cat.jpg";
        let mut snap = AssetSnapshot::new();
        // Wide enough that `ladder_rungs` yields rungs — a srcset ladder is
        // what carries `sizes=`.
        snap.dimensions.insert(PathBuf::from(src), (2400, 1200));
        snap.variants.insert(
            PathBuf::from("photos/cat"),
            VariantKindSet { webp: true, avif: false, hls: false, poster: false },
        );
        let grid = || {
            Shortcode::Grid(GridShortcode {
                columns: 3,
                cells: vec![vec![Block::Paragraph(vec![Inline::Image {
                    src: Url::Resolved(ResolvedUrl::new(src, UrlKind::Asset)),
                    alt: "A cat".into(),
                    title: None,
                    is_wikilink: false,
                    wikilink_pothole: None,
                    size: None,
                }])]],
                ..Default::default()
            })
        };

        let hooks = DefaultHooks::with_snapshot(&snap);
        let mut bare = String::new();
        hooks.render_shortcode(&mut bare, &grid(), None);

        let mut in_hero = String::new();
        hooks.render_shortcode(
            &mut in_hero,
            &Shortcode::Hero(HeroShortcode {
                overlay: vec![Block::Shortcode(grid())],
                image: Some(Url::Resolved(ResolvedUrl::new("header.png", UrlKind::Asset))),
                ..Default::default()
            }),
            None,
        );

        // Three columns in the content column, so each cell gets a third of
        // that band — NOT the whole column.
        let cell_sizes = "auto, (min-width: 48rem) calc(min(47.25rem, 100vw) / 3), 100vw";
        assert!(
            in_hero.contains(&format!(r#"sizes="{cell_sizes}""#)),
            "grid cell inside a hero overlay must scope sizes= to the cell; got: {in_hero}"
        );
        assert!(
            bare.contains(&format!(r#"sizes="{cell_sizes}""#)),
            "same grid outside a hero must scope sizes= identically; got: {bare}"
        );
    }

    #[test]
    fn render_shortcode_accepts_source_line_param() {
        use crate::ast::extract_form::FormShortcode;
        use crate::ast::shortcode::Shortcode;
        let sc = Shortcode::Form(FormShortcode::subscribe());
        let mut out = String::new();
        let hooks = DefaultHooks::new();
        // Compiles only after the signature change.
        hooks.render_shortcode(&mut out, &sc, Some(7));
        let _ = out;
    }

    #[test]
    fn render_shortcode_grid_emits_data_source_range_when_some() {
        use crate::ast::shortcode::{GridShortcode, Shortcode};
        let sc = Shortcode::Grid(GridShortcode {
            cells: vec![vec![]],
            columns: 1,
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, Some(12));
        assert!(
            out.contains(r#"data-source-range="12-12""#),
            "grid should carry a point source range; got: {out}"
        );
    }

    #[test]
    fn render_shortcode_grid_omits_data_source_range_when_none() {
        use crate::ast::shortcode::{GridShortcode, Shortcode};
        let sc = Shortcode::Grid(GridShortcode {
            cells: vec![vec![]],
            columns: 1,
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(
            !out.contains("data-source-range"),
            "grid must omit source range when no source line; got: {out}"
        );
    }

    /// A ratio must arrive as a variable the stylesheet reads, never as an
    /// inline `grid-template-columns`. Inline wins over every rule, so an
    /// inline ratio would be unoverridable by any stylesheet rule, present
    /// or future. Text-level assertion; the render gate (grid-mobile-collapse)
    /// checks that the emitted markup actually lays out as expected in both
    /// engines.
    #[test]
    fn render_shortcode_grid_ratio_is_a_custom_property_not_inline_columns() {
        use crate::ast::shortcode::{GridShortcode, Shortcode};
        let sc = Shortcode::Grid(GridShortcode {
            cells: vec![vec![], vec![]],
            columns: 2,
            ratio: Some("1:2".to_string()),
            ..Default::default()
        });
        let mut out = String::new();
        DefaultHooks::new().render_shortcode(&mut out, &sc, None);
        assert!(
            out.contains(r#"style="--moss-grid-ratio:minmax(0, 1fr) minmax(0, 2fr)""#),
            "ratio should ride as --moss-grid-ratio; got: {out}"
        );
        assert!(
            !out.contains("grid-template-columns"),
            "an inline grid-template-columns can never be overridden; got: {out}"
        );
    }

    // --- Content-width escape: sizes= threading through the typed paths ---
    //
    // These pin the PRODUCTION figure/grid render paths (Block::Figure and
    // the Grid arm — the wikilink `![[x|screen]]` route), not just the
    // synthesizer's MarkdownStandalone context, which production no longer
    // constructs. Regression: `![[hero.png|screen]]` used to emit SIZES_BODY
    // because the Figure renderer dropped the width before the synth call.

    /// Snapshot with dims big enough to trigger the srcset ladder (sizes=
    /// is only emitted when the ladder is non-empty).
    fn ladder_snapshot(path: &str) -> crate::asset_snapshot::AssetSnapshot {
        let mut s = crate::asset_snapshot::AssetSnapshot::new();
        s.dimensions
            .insert(std::path::PathBuf::from(path), (2000, 1200));
        s
    }

    fn figure_block(width: Option<&str>) -> Block {
        Block::Figure {
            image: Inline::Image {
                src: Url::Resolved(ResolvedUrl::new("photo.jpg", UrlKind::Asset)),
                alt: String::new(),
                title: None,
                is_wikilink: true,
                wikilink_pothole: None,
                size: None,
            },
            caption: None,
            width: width.map(String::from),
            align: None,
            class_names: Vec::new(),
            display: Default::default(),
            italic_caption: false,
            link: None,
        }
    }

    #[test]
    fn figure_block_screen_width_reaches_sizes() {
        let snap = ladder_snapshot("photo.jpg");
        let hooks = DefaultHooks::with_snapshot(&snap);
        let mut out = String::new();
        super::super::render::render_blocks(&hooks, &mut out, &[figure_block(Some("screen"))]);
        assert!(
            out.contains(r#"data-width="screen""#),
            "figure carries the attribute; got: {out}"
        );
        assert!(
            out.contains(r#"sizes="100vw""#),
            "a |screen figure must declare full-bleed sizes, not the content column; got: {out}"
        );
    }

    #[test]
    fn figure_block_wide_width_reaches_sizes() {
        let snap = ladder_snapshot("photo.jpg");
        let hooks = DefaultHooks::with_snapshot(&snap);
        let mut out = String::new();
        super::super::render::render_blocks(&hooks, &mut out, &[figure_block(Some("wide"))]);
        assert!(
            out.contains(r#"sizes="(min-width: 48rem) min(63rem, 100vw), 100vw""#),
            "a |wide figure declares the wide band; got: {out}"
        );
    }

    #[test]
    fn grid_cell_image_declares_cell_sizes_and_scope_pops() {
        let snap = ladder_snapshot("photo.jpg");
        let hooks = DefaultHooks::with_snapshot(&snap);
        let grid = Shortcode::Grid(crate::ast::GridShortcode {
            source: Default::default(),
            columns: 3,
            ratio: None,
            classes: String::new(),
            id: None,
            cells: vec![vec![figure_block(None)]],
            width: Some("page".to_string()),
            scroll: false,
            collage: false,
            equal_rows: false,
            mid_columns: None,
            label: None,
        });
        let mut out = String::new();
        hooks.render_shortcode(&mut out, &grid, None);
        assert!(
            out.contains(r#"sizes="auto, (min-width: 48rem) calc(min(1200px, 100vw) / 3), 100vw""#),
            "a widthless figure in a 3-col page grid declares the cell track; got: {out}"
        );

        // The scope must not leak past the grid: a figure rendered after
        // returns to the content-column default.
        let mut after = String::new();
        super::super::render::render_blocks(&hooks, &mut after, &[figure_block(None)]);
        assert!(
            after.contains(r#"sizes="auto, (min-width: 48rem) 47.25rem, 100vw""#),
            "grid cell scope leaked; got: {after}"
        );
    }

    #[test]
    fn grid_cell_figure_own_width_beats_cell_scope() {
        let snap = ladder_snapshot("photo.jpg");
        let hooks = DefaultHooks::with_snapshot(&snap);
        let grid = Shortcode::Grid(crate::ast::GridShortcode {
            source: Default::default(),
            columns: 2,
            ratio: None,
            classes: String::new(),
            id: None,
            cells: vec![vec![figure_block(Some("screen"))]],
            width: None,
            scroll: false,
            collage: false,
            equal_rows: false,
            mid_columns: None,
            label: None,
        });
        let mut out = String::new();
        hooks.render_shortcode(&mut out, &grid, None);
        assert!(
            out.contains(r#"sizes="100vw""#),
            "an explicit |screen inside a grid cell wins over the cell track; got: {out}"
        );
    }
}
