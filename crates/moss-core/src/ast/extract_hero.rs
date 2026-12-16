//! Pre-render Hero extraction.
//!
//! Walks the top-level [`Document::blocks`] looking for the first
//! `Block::Shortcode(Shortcode::Hero(_))`, removes it from the document,
//! and returns the rendered hero HTML plus the OG-fallback fields the
//! cover/description chains consume.
//!
//! # Why extract-at-caller
//!
//! The first `:::hero` block renders into the article template's hero slot,
//! separate from the body. Letting the body renderer handle a Hero shortcode
//! itself would either duplicate the rendering (hero in both the template
//! slot and the body) or force the hooks to emit nothing for Hero —
//! indistinguishable from a real empty emission.
//!
//! Extract-at-caller avoids both: the pipeline calls
//! `extract_hero(&mut doc, &hooks)` before `render_document(&doc, &hooks)`,
//! which finds the first Hero block, renders it via the hooks, removes it
//! from `doc.blocks`, and returns the rendered HTML plus captured OG fields.
//! `render_document` then walks a hero-free block sequence; no special Hero
//! arm is needed in the renderer or hooks.
//!
//! # Why top-level only
//!
//! `:::hero` blocks only appear at the document top level (or as the only
//! block in the document); the extractor doesn't descend into shortcode
//! bodies. If a future document nests Hero inside Grid cells, this function
//! will not extract it — the caller must decide what to do then (probably
//! error or render inline).

use super::document::Document;
use super::hooks::RenderHooks;
use super::node::{Block, Inline};
use super::parser::{parse_fragment_with_config, ParseConfig};
use crate::resolve::md_extract::{AssetPathSpan, MediaLineSpan, PathContainer};
use super::shortcode::{HeroShortcode, Shortcode};
use super::shortcode::ShortcodeSource;
use super::shortcode_extract::{config_at_body_line, fragment_parts, source_fragment, Diagnostics};
use super::url::Url;
use crate::asset_snapshot::AssetSnapshot;

/// Captured Hero data after extraction.
///
/// The pipeline threads these into `ParsedDocument`:
/// - `html` — rendered `<section class="moss-hero">…</section>` lands in
///   the template hero slot.
/// - `image_url` — drives the homepage-hero rung of the cover chain.
/// - `overlay_text` — drives the homepage-hero rung of the description
///   chain (first-paragraph text extraction).
#[derive(Debug, Default, Clone)]
pub struct HeroExtraction {
    pub html: String,
    /// The hero as written, for what the page takes from it besides the markup.
    pub shortcode: HeroShortcode,
    pub image_url: Option<String>,
    pub overlay_text: Option<String>,
    /// The hero as it will be rendered, kept when it names a listing to draw
    /// from (`from=`), so the build can render it again once the listing is
    /// known. `html` and the two fields above are then the fallback.
    pub drawn_from: Option<HeroDrawnFrom>,
}

/// A `from=` hero kept for a second render: the shortcode that was rendered
/// (with `header=` already cleared where it does not open the page) and its
/// source line.
#[derive(Debug, Clone)]
pub struct HeroDrawnFrom {
    pub shortcode: HeroShortcode,
    pub source_line: Option<usize>,
}

/// Extract the page's opening hero: a top-level Hero with nothing but
/// comments before it.
///
/// Returns `Some(HeroExtraction)` with the hero removed from `doc.blocks`, or
/// `None` when the page does not open with a hero. A hero written after other
/// content stays in the body, where the author put it.
///
/// The Hero is rendered via `hooks.render_shortcode(&mut out, sc)` — the
/// caller's `RenderHooks` impl decides the exact byte shape (production
/// uses `PipelineHooks::render_shortcode` with the Hero arm calling
/// `render_hero_html_typed`).
pub fn extract_hero(doc: &mut Document, hooks: &dyn RenderHooks) -> Option<HeroExtraction> {
    let opening = doc.blocks.iter().position(|b| !is_comment(b))
        .filter(|&i| matches!(doc.blocks[i], Block::Shortcode(Shortcode::Hero(_))));
    // `header=over` lays the header over the opening hero only, so every hero
    // left in the body keeps the header band.
    for (i, block) in doc.blocks.iter_mut().enumerate() {
        if let Block::Shortcode(Shortcode::Hero(other)) = block {
            if Some(i) != opening {
                other.header = None;
            }
        }
    }
    let hero_idx = opening?;

    // Pop the block from the document. Keep `block_meta` in sync — both
    // vecs must remain the same length per the Document invariant
    // asserted in `render_document`.
    // Capture source_line before removing meta so the hero template slot
    // can carry data-source-range for click-to-source in the preview.
    let hero_source_line = doc.block_meta.get(hero_idx).and_then(|m| m.source_line);
    let hero_block = doc.blocks.remove(hero_idx);
    if hero_idx < doc.block_meta.len() {
        doc.block_meta.remove(hero_idx);
    }

    // Pattern-match again to access the typed HeroShortcode for OG-fallback
    // field capture.
    let hero_shortcode = match &hero_block {
        Block::Shortcode(sc) => sc,
        _ => return None,
    };
    let hero_args = match hero_shortcode {
        Shortcode::Hero(args) => args,
        _ => return None,
    };

    // OG-fallback fields, read from the typed AST after `resolve_urls`.
    let image_url = match &hero_args.image {
        Some(Url::Resolved(r)) => Some(r.href.clone()),
        Some(Url::Unresolved(s)) => {
            // Defensive: visit_urls_mut / resolve_urls should have
            // classified this; if not, return raw so the cover chain
            // still gets a value (silent None would erase the hero rung).
            debug_assert!(
                false,
                "Url::Unresolved({s:?}) reached extract_hero — \
                 resolve_urls missing for Hero (image)"
            );
            Some(s.clone())
        }
        None => None,
    };

    // overlay_text is the description chain's feed, so it is always plain
    // text from the typed overlay, never a slice of its Markdown source.
    let walked = first_text_plain(&hero_args.overlay);
    let overlay_text = (!walked.trim().is_empty()).then_some(walked);

    // Render via the hooks' Hero arm. Production's `PipelineHooks`
    // dispatches to `render_hero_html_typed` which produces the full
    // section+slot+overlay HTML.
    let mut html = String::new();
    // Hero is hoisted out of the body to the article template's hero slot.
    // The slot IS in the preview DOM and clickable, so we pass source_line
    // so the rendered section carries data-source-range for click-to-source.
    hooks.render_shortcode(&mut html, hero_shortcode, hero_source_line);

    let drawn_from = match hero_shortcode {
        Shortcode::Hero(args) if args.from.is_some() => {
            Some(HeroDrawnFrom { shortcode: args.clone(), source_line: hero_source_line })
        }
        _ => None,
    };

    Some(HeroExtraction {
        html,
        shortcode: hero_args.clone(),
        image_url,
        overlay_text,
        drawn_from,
    })
}

/// Plain text of the first paragraph in a typed block sequence, or, when the
/// sequence has none, of its first heading (a hero that is only a headline).
/// Empty when there is neither.
///
/// The walk is deliberately SHALLOW — it never descends into a container,
/// `Block::FootnoteDefinition` included. Endnote prose is not the overlay's
/// opening line, and a footnote body reached by recursion would land in
/// `<meta name="description">`.
fn first_text_plain(blocks: &[Block]) -> String {
    let mut heading = None;
    for block in blocks {
        match block {
            Block::Paragraph(inlines) => return crate::ast::plain_text::inlines_to_plain_text(inlines),
            Block::Heading { children, .. } if heading.is_none() => heading = Some(children),
            _ => {}
        }
    }
    heading.map(|c| crate::ast::plain_text::heading_text(c)).unwrap_or_default()
}

// ── Source parsing: `:::hero` block → HeroShortcode ─────────────────────
//
// Moved here from `shortcode_extract` (2026-08-03): the hero concern gets
// one owner. `shortcode_extract` still routes the `:::hero` name to
// `parse_hero`; everything that decides what a hero's image IS lives here.

/// Split a hero directive line's args into the positional path (before any
/// `{`) and the parsed attribute block. Shared by [`parse_hero`] and
/// [`hero_body_has_overlay_content`] so the two can't drift on where the
/// image path lives — both need this split to find the `image=` and fence-path forms' image
/// source before falling back to the body.
fn split_hero_directive_args(args: &str) -> (&str, crate::ast::attrs::AttrBlock) {
    let trimmed_args = args.trim();
    let (positional, attr_block): (&str, &str) = if let Some(pos) = trimmed_args.find('{') {
        // char-aligned: pos points to ASCII '{' from str::find — safe to slice.
        #[allow(clippy::string_slice)]
        (trimmed_args[..pos].trim(), &trimmed_args[pos..])
    } else {
        (trimmed_args, "")
    };
    let parsed = if attr_block.is_empty() {
        Default::default()
    } else {
        crate::ast::attrs::parse_attrs(attr_block).unwrap_or_default()
    };
    (positional, parsed)
}

/// Whether a `:::hero` block's body carries any overlay text of its own,
/// once the image source is accounted for — used by
/// [`crate::heading::hero_at_top_owns_title`] to decide whether the hero
/// owns the page's title slot.
///
/// Mirrors [`parse_hero`]'s image-source priority rather than a bare
/// "any non-blank line" check: when the image comes from the `image=`
/// attribute or a directive-line path, every body line is overlay text.
/// But the common shape is the body picture
/// (e.g. `:::hero {.plate}` / `![cover](cover.jpg)` / `:::`) — there the
/// leading run of media lines IS the image, not a title, and treating it
/// as "content" drops the page title, the fault `hero_at_top_owns_title`
/// exists to prevent.
pub(crate) fn hero_body_has_overlay_content(args: &str, body: &str) -> bool {
    let (positional, parsed) = split_hero_directive_args(args);
    let has_image_attr = parsed.get("image").is_some();

    if has_image_attr || !positional.is_empty() {
        // The image is named on the directive line, so the
        // body is pure overlay.
        return body.lines().any(|line| !line.trim().is_empty());
    }

    // The leading run of media lines are slides, not overlay.
    let lines: Vec<&str> = body.lines().collect();
    let run = hero_media_run(&lines);
    run.overlay.iter().any(|&k| !lines[k].trim().is_empty())
}

/// The narrowest picture that opens a page as its banner. A narrower one, or
/// one taller than wide (a logo, a portrait), stays in the column.
pub const BANNER_MIN_WIDTH: u32 = 1200;

/// Make the opening picture of a page body its banner when the body opens
/// with one by shape ([`crate::heading::state::banner_line`]) above its only
/// level-1 heading and the picture
/// is wide: wider than tall and at least [`BANNER_MIN_WIDTH`] pixels. The
/// banner is the hero `:::hero` around the picture parses to, with the
/// picture's resolved address, so it is lifted, drawn and shared like the
/// fenced one. Runs after URL resolution, which the size lookup needs; a
/// picture of unknown size stays where it is. Returns where the promoted
/// picture's line sits in `markdown`, for the title rules to read past.
pub fn promote_wide_banner(doc: &mut Document, markdown: &str, config: &ParseConfig, assets: &AssetSnapshot) -> Option<std::ops::Range<usize>> {
    let range = crate::heading::state::banner_line(markdown)?;
    let mut titles = 0;
    super::visit::visit_blocks(doc, |b| {
        titles += usize::from(matches!(b, Block::Heading { level: 1, .. }));
        true
    });
    if titles != 1 {
        return None;
    }
    let start = doc.blocks.iter().position(|b| !is_comment(b))?;
    let [picture, Block::Heading { level: 1, .. }, ..] = &mut doc.blocks[start..] else { return None };
    let src = match picture {
        Block::Figure { image: Inline::Image { src, .. }, .. } => src,
        Block::Paragraph(inlines) => match inlines.as_mut_slice() {
            [Inline::Image { src, .. }] => src,
            _ => return None,
        },
        _ => return None,
    };
    let Url::Resolved(resolved) = src else { return None };
    let (w, h) = crate::render::image::lookup_dims(assets, &resolved.href)?;
    if !(w > h && w >= BANNER_MIN_WIDTH) {
        return None;
    }
    let mut hero = parse_hero("", markdown.get(range.clone())?, config).0;
    hero.image = Some(src.clone());
    *picture = Block::Shortcode(Shortcode::Hero(hero));
    Some(range)
}

/// Parse a `:::hero` block. The picture comes from, in order:
/// 1. `image=path` in the `{...}` block.
/// 2. A path on the fence line: `:::hero ./path.jpg`, `:::hero ./path.jpg|attrs`
///    or `:::hero ./path.jpg {.classes}`.
/// 3. The leading media lines of the body (`![[path|attrs]]`, `![alt](path|attrs)`
///    or a bare media file name): the first is the picture, each further
///    consecutive one a crossfading slide. This is how the editor writes a
///    hero's picture; all three forms build the same page.
/// 4. None: the renderer emits a `<section>` with no `<img>`.
///
/// Returns the hero and the warnings collected while re-parsing the overlay
/// body as a fragment (e.g. a misspelled `:::name` shortcode nested inside
/// the overlay), see [`parse_overlay_to_blocks`].
pub(super) fn parse_hero(args: &str, body: &str, config: &ParseConfig) -> (HeroShortcode, Diagnostics) {
    let (positional, parsed) = split_hero_directive_args(args);
    let classes = parsed.class_string();
    let width = parsed.width.map(str::to_string);
    let mobile = parsed.get("mobile").map(str::to_string);
    let align = parsed.get("align").map(str::to_string);
    let panel = parsed.get("panel").map(str::to_string);
    let fade = parsed.get("fade").map(str::to_string);
    let max_height = parsed.get("max-height").and_then(crate::media::MaxHeight::parse);
    let cap_problem = parsed.get("max-height").filter(|_| max_height.is_none()).map(|v| format!("shortcode `:::hero` has `max-height={v}`, which is not a height moss can measure: write one length in px, rem or vw (`max-height=500px`) or `clamp()` of three px or vw lengths (`max-height=\"clamp(440px, 50vw, 680px)\"`). The hero is not capped."));
    let with_cap_problem = |mut d: Diagnostics| {
        d.warnings.extend(cap_problem.clone());
        d
    };
    // Read once, for all three image-source branches below — a caption belongs
    // to the hero, not to whichever syntax named its image.
    let caption = parse_caption_inlines(parsed.get("caption").unwrap_or_default().trim(), config);
    // The `alt` key is the only way to describe an `image=` or directive-form
    // hero picture; on a body embed it overrides the embed's own `![alt]`.
    let alt_attr = parsed.get("alt").unwrap_or_default().to_string();
    let header = parsed.get("header").map(str::to_string);
    let from = parsed.get("from").map(str::to_string).filter(|v| !v.trim().is_empty());
    let dark = parsed.get("dark").filter(|v| !v.trim().is_empty()).map(|v| Url::unresolved(v.trim().to_string()));

    // `image=` attribute.
    if let Some(image_value) = parsed.get("image") {
        let (path, attrs_str) = crate::media::split_pipe(image_value);
        let overlay_text = body.trim().to_string();
        let (overlay, source, overlay_warnings) = parse_overlay_to_blocks(&overlay_text, body, config);
        return (
            HeroShortcode {
                image: if path.trim().is_empty() {
                    None
                } else {
                    Some(Url::unresolved(path.trim().to_string()))
                },
                image_alt: alt_attr.clone(),
                extra_images: Vec::new(),
                attrs: attrs_str.to_string(),
                classes,
                overlay,
                source,
                overlay_text,
                width,
                mobile,
                align,
                panel: panel.clone(),
                fade: fade.clone(),
                max_height,
                caption,
                slide_captions: Vec::new(),
                header: header.clone(),
                from: from.clone(),
                dark: dark.clone(),
            },
            with_cap_problem(overlay_warnings),
        );
    }

    // Directive-line path. When the
    // positional text is non-empty, treat it as the image path with
    // optional `|attrs` pipe suffix. Body becomes pure overlay markdown.
    if !positional.is_empty() {
        let (path, attrs_str) = crate::media::split_pipe(positional);
        let overlay_text = body.trim().to_string();
        let (overlay, source, overlay_warnings) = parse_overlay_to_blocks(&overlay_text, body, config);
        return (
            HeroShortcode {
                image: if path.trim().is_empty() {
                    None
                } else {
                    Some(Url::unresolved(path.trim().to_string()))
                },
                image_alt: alt_attr.clone(),
                extra_images: Vec::new(),
                attrs: attrs_str.to_string(),
                classes,
                overlay,
                source,
                overlay_text,
                width,
                mobile,
                align,
                panel: panel.clone(),
                fade: fade.clone(),
                max_height,
                caption,
                slide_captions: Vec::new(),
                header: header.clone(),
                from: from.clone(),
                dark: dark.clone(),
            },
            with_cap_problem(overlay_warnings),
        );
    }

    // The body picture. Every CONSECUTIVE leading media line is a
    // background slide: the first is the primary image, the rest
    // `extra_images`; blank lines
    // between media lines don't end the run. The first non-media,
    // non-empty line starts the overlay.
    // The media/overlay split is `hero_media_run`'s, so the span emitter in
    // `shortcode_asset_spans` and this parser cannot disagree about which
    // body lines are slides. Kept honest by `spans_agree_with_parsers`.
    let lines: Vec<&str> = body.lines().collect();
    let run = hero_media_run(&lines);

    let mut image_path: Option<String> = None;
    let mut image_alt = String::new();
    let mut image_attrs = String::new();
    let mut extra_images: Vec<Url> = Vec::new();
    let mut slide_captions: Vec<Vec<Inline>> = Vec::new();
    for &k in &run.media {
        let Some(mut m) = hero_media_line_span(lines[k]) else {
            continue;
        };
        // Settings may sit in the brackets as for an ordinary picture
        // (`![alt|focus:50%,72%](p.png)`); the ones after the path win, and
        // the brackets are the caption either way.
        if m.alt.contains('|') {
            let words = super::parser::standard_image_words(&m.alt);
            if !words.display.is_empty() || !words.placement.is_empty() || words.pixels.is_some() {
                if m.attrs.is_empty() {
                    m.attrs = words.display;
                }
                m.alt = words.caption;
            }
        }
        // The hero frame sizes its pictures, so a pixel size is dropped, never shown.
        m.attrs = crate::media::split_pixel_size(&m.attrs).0.to_string();
        m.alt = crate::media::split_alt_pixel_size(&m.alt).0.to_string();
        // A pipe made only of media keywords (`cover top`) is attributes; any
        // other pipe text is that slide's caption.
        let (slide_attrs, caption) = if is_media_attrs_pipe(&m.attrs) {
            (m.attrs, Vec::new())
        } else {
            (String::new(), parse_caption_inlines(m.attrs.trim(), config))
        };
        slide_captions.push(caption);
        if image_path.is_none() {
            image_path = Some(m.path);
            image_alt = m.alt;
            // Frame-level media attrs (object-fit/position) come from the
            // primary slide and apply to every slide.
            image_attrs = slide_attrs;
        } else {
            extra_images.push(Url::unresolved(m.path));
        }
    }
    let overlay_text = run
        .overlay
        .iter()
        .map(|&k| lines[k])
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let (overlay, source, overlay_warnings) = parse_overlay_to_blocks(&overlay_text, body, config);
    (
        HeroShortcode {
            image: image_path.map(Url::unresolved),
            image_alt: if alt_attr.is_empty() { image_alt } else { alt_attr },
            extra_images,
            attrs: image_attrs,
            classes,
            overlay,
            source,
            overlay_text,
            width,
            mobile,
            align,
            panel,
            fade,
            max_height,
            caption,
            slide_captions: if slide_captions.iter().any(|c| !c.is_empty()) {
                slide_captions
            } else {
                Vec::new()
            },
            header,
            from,
            dark,
        },
        with_cap_problem(overlay_warnings),
    )
}

/// Whether a slide's pipe text is media attributes (`cover top`, `color=#333`)
/// rather than a caption: every word must be a keyword the attribute parser
/// reads. One unknown word makes the whole pipe a caption, so a caption never
/// loses words to the keyword parser.
fn is_media_attrs_pipe(pipe: &str) -> bool {
    let tokens: Vec<&str> = pipe.split_whitespace().collect();
    let mut i = 0;
    while i < tokens.len() {
        if i + 1 < tokens.len()
            && crate::media::Position::from_keyword(&format!("{} {}", tokens[i], tokens[i + 1]))
                .is_some()
        {
            i += 2;
            continue;
        }
        let token = tokens[i];
        let known = crate::media::Fit::from_keyword(token).is_some()
            || crate::media::Position::from_keyword(token).is_some()
            || crate::media::AlignSide::from_keyword(token).is_some()
            || token.strip_prefix("color=").is_some_and(|v| !v.is_empty());
        if !known {
            return false;
        }
        i += 1;
    }
    true
}

/// Parse a hero overlay's raw markdown source into `Vec<Block>`.
///
/// Mirrors `parse_cell_to_blocks` for the grid-cell path but without
/// compound-link detection (an overlay is not a compound-link surface; that
/// pattern is grid-cell-specific).
/// Returns an empty vec (and no warnings) when the overlay is empty.
/// Otherwise returns `(blocks, warnings)` — the fragment `Document`'s
/// warnings (e.g. a misspelled `:::name` shortcode nested inside the
/// overlay body) are carried out here rather than dropped, so they reach
/// [`parse_hero`] → [`super::shortcode_extract::parse_shortcode_block`],
/// which already merges its `Vec<String>` into `doc.warnings`.
///
/// `body` is the hero's whole body, which the overlay text is cut from; the
/// overlay's first line is where its text first appears there.
fn parse_overlay_to_blocks(
    raw: &str,
    body: &str,
    config: &ParseConfig,
) -> (Vec<Block>, ShortcodeSource, Diagnostics) {
    if raw.is_empty() {
        return (Vec::new(), ShortcodeSource::default(), Diagnostics::default());
    }
    let body_line = body.find(raw).map_or(0, |at| body.split_at(at).0.matches('\n').count());
    let (blocks, metas, diag) =
        fragment_parts(parse_fragment_with_config(raw, &config_at_body_line(config, body_line)));
    let source = ShortcodeSource {
        extra_lines: 0,
        fragments: vec![source_fragment(config, body_line, raw, metas)],
    };
    (blocks, source, diag)
}

/// A caption is one line of inline markdown. Anything that does not parse to
/// a single paragraph (a heading-like line, a list marker) is kept as plain
/// text, so it renders as the author wrote it.
pub(super) fn parse_caption_inlines(raw: &str, config: &ParseConfig) -> Vec<Inline> {
    if raw.is_empty() {
        return Vec::new();
    }
    match parse_fragment_with_config(raw, config).blocks.as_slice() {
        [Block::Paragraph(children)] => children.clone(),
        _ => vec![Inline::Text(raw.to_string())],
    }
}

/// File extensions recognized as media on a hero's body lines.
pub(crate) const HERO_MEDIA_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "avif", "svg", "mp4", "webm", "mov",
];

pub(crate) fn is_bare_hero_media(s: &str) -> bool {
    let (path_part, _) = crate::media::split_pipe(s);
    let path = path_part.trim();
    path.rfind('.')
        .map(|dot| {
            // char-aligned: dot points to ASCII '.' from str::rfind — `dot + 1`
            // lands on the byte after '.', which is also a char boundary.
            #[allow(clippy::string_slice)]
            let ext = &path[dot + 1..];
            HERO_MEDIA_EXTENSIONS
                .iter()
                .any(|e| e.eq_ignore_ascii_case(ext))
        })
        .unwrap_or(false)
}

/// Recognize one hero media line, with LINE-RELATIVE byte offsets.
///
/// The single grammar for a hero media line: [`parse_hero_media_line`] is a
/// wrapper over it and [`crate::ast::shortcode_extract::shortcode_asset_spans`]
/// lifts its offsets to absolute. Three arms, in the historical order —
/// wikilink embed, markdown image, bare media filename.
pub(crate) fn hero_media_line_span(line: &str) -> Option<MediaLineSpan> {
    let lead = line.len() - line.trim_start().len();
    let trimmed = line.trim();

    // Wikilink embed: ![[path|attrs]]
    if let Some(inner) = trimmed
        .strip_prefix("![[")
        .and_then(|s| s.strip_suffix("]]"))
    {
        let (path, attrs_str) = crate::media::split_pipe(inner);
        // `![[` is 3 ASCII bytes.
        let start = lead + 3;
        return Some(MediaLineSpan {
            path: path.trim().to_string(),
            alt: String::new(),
            attrs: attrs_str.to_string(),
            value: start..start + inner.len(),
            value_attrs: attrs_str.to_string(),
            is_token: true,
        });
    }

    // Standard markdown image: ![alt](path|attrs)
    if trimmed.starts_with("![") {
        if let Some(paren_open) = trimmed.find("](") {
            if trimmed.ends_with(')') {
                // char-aligned: paren_open points to ASCII "](" from str::find
                // (paren_open + 2 lands on first byte after `](`, char boundary);
                // `trimmed.len() - 1` is the byte before the trailing ASCII ')'.
                #[allow(clippy::string_slice)]
                let inner = &trimmed[paren_open + 2..trimmed.len() - 1];
                #[allow(clippy::string_slice)]
                let alt = trimmed[2..paren_open].to_string();
                let (path, attrs_str) = crate::media::split_pipe(inner);
                let start = lead + paren_open + 2;
                return Some(MediaLineSpan {
                    path: path.trim().to_string(),
                    alt,
                    attrs: attrs_str.to_string(),
                    value: start..start + inner.len(),
                    value_attrs: attrs_str.to_string(),
                    is_token: true,
                });
            }
        }
    }

    // Bare media filename: photo.jpg or photo.jpg|contain
    if is_bare_hero_media(trimmed) {
        let (path, attrs_str) = crate::media::split_pipe(trimmed);
        return Some(MediaLineSpan {
            path: path.trim().to_string(),
            alt: String::new(),
            attrs: attrs_str.to_string(),
            value: lead..lead + trimmed.len(),
            value_attrs: attrs_str.to_string(),
            is_token: false,
        });
    }

    None
}

/// Which body lines of a `:::hero` are background-media slides and which are
/// overlay markdown.
///
/// The consecutive-run rule for body pictures, lifted verbatim out of [`parse_hero`]
/// so the span emitter and the parser cannot drift. `overlay` is literally
/// the index list `parse_hero` pushes — blank lines INSIDE the run excluded,
/// everything from the first non-media line onward included — rather than
/// `lines[last_media + 1 ..]`, which is equivalent only by accident of the
/// trailing `.trim()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeroRun {
    pub media: Vec<usize>,
    pub overlay: Vec<usize>,
}

pub(crate) fn hero_media_run(lines: &[&str]) -> HeroRun {
    let mut media = Vec::new();
    let mut overlay = Vec::new();
    let mut in_media_run = true;
    let mut have_primary = false;

    for (k, line) in lines.iter().enumerate() {
        if in_media_run {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(m) = hero_media_line_span(line) {
                // A bare filename containing whitespace on a CONTINUATION
                // line is almost certainly prose that happens to end in a
                // media extension ("Photo: alpine-meadow.jpg") — treat it
                // as overlay rather than silently eating a caption. The
                // first line keeps the historical bare-filename grammar.
                let bare = !line.trim_start().starts_with("![");
                if !(have_primary && bare && m.path.contains(char::is_whitespace)) {
                    have_primary = true;
                    media.push(k);
                    continue;
                }
                // else fall through: this line ends the media run.
            }
            // First non-media, non-empty line — overlay starts here.
            in_media_run = false;
        }
        overlay.push(k);
    }

    HeroRun { media, overlay }
}
/// Hero image spans, mirroring [`parse_hero`]'s priority
/// ladder and short-circuiting at the same points.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hero_asset_spans(
    source: &str,
    mask: &str,
    table: &[(usize, usize, usize)],
    opener: usize,
    body_start: usize,
    close: usize,
    out: &mut Vec<AssetPathSpan>,
) {
    let (obase, ocontent, _) = table[opener];
    #[allow(clippy::string_slice)]
    let opener_masked = &mask[obase..obase + ocontent];

    // An `image=` attribute anywhere in the (possibly multi-line)
    // attribute block. `parse_attrs_spanned` is handed the rest of the
    // document from the `{` — it returns at the first `}` at item position,
    // so it terminates exactly where the gathered-args form would. See its
    // doc comment for the constraint that makes this legal. A `dark=` picture
    // is an asset reference whichever way the light one is written.
    let mut has_image_attr = false;
    if let Some(brace_rel) = opener_masked.find('{') {
        let brace_abs = obase + brace_rel;
        #[allow(clippy::string_slice)]
        // `find` on ASCII '{' → char boundary.
        let rest = &source[brace_abs..];
        if let Ok((_, kvs)) = crate::ast::attrs::parse_attrs_spanned(rest) {
            for key in ["image", "dark"] {
                let Some(kv) = kvs.iter().find(|kv| kv.key == key) else { continue };
                has_image_attr |= key == "image";
                let value = brace_abs + kv.value.start..brace_abs + kv.value.end;
                let mut item = brace_abs + kv.item.start..brace_abs + kv.item.end;
                // Absorb one leading space so removing the item doesn't
                // leave a double space inside the braces.
                if item.start > brace_abs && source.as_bytes()[item.start - 1] == b' ' {
                    item.start -= 1;
                }
                #[allow(clippy::string_slice)]
                // Both ends come from `char_indices()` over `rest`.
                let raw = &source[value.clone()];
                let inner = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(raw);
                let (path, attrs) = crate::media::split_pipe(inner);
                out.push(AssetPathSpan {
                    path: crate::media::strip_wikilink(path).to_string(),
                    attrs: attrs.to_string(),
                    quote: if raw.starts_with('"') { Some('"') } else { None },
                    value,
                    outer: item,
                    container: PathContainer::ShortcodeAttr { key: key.to_string() },
                });
            }
        }
    }
    // Body lines are pure overlay when `image=` is present.
    if has_image_attr {
        return;
    }

    // A positional path on the directive line, before any `{`.
    // `parse_shortcode_opener` already stripped the colons and the name.
    let opener_trimmed = opener_masked.trim();
    if let Some((_name, args)) = super::shortcode_extract::parse_shortcode_opener(opener_trimmed) {
        let cut = args.find('{').unwrap_or(args.len());
        #[allow(clippy::string_slice)]
        // `find` on ASCII '{' → char boundary; `args` is a suffix of the line.
        let positional = args[..cut].trim();
        if !positional.is_empty() {
            // Absolute offset of `positional` in the raw line. `args` is
            // `opener_trimmed` with the colons + name stripped and both ends
            // trimmed, and `opener_trimmed` has no trailing whitespace, so
            // `args` ends where `opener_trimmed` does — its start offset is
            // the length difference. `positional` starts at `args[0]`
            // because `args` is already left-trimmed.
            let lead = ocontent - opener_masked.trim_start().len();
            let start = obase + lead + (opener_trimmed.len() - args.len());
            let value = start..start + positional.len();
            let (path, attrs) = crate::media::split_pipe(positional);
            out.push(AssetPathSpan {
                path: crate::media::strip_wikilink(path.trim()).to_string(),
                attrs: attrs.to_string(),
                quote: None,
                value: value.clone(),
                outer: value,
                container: PathContainer::HeroDirective,
            });
            return;
        }
    }

    // The leading run of body media lines.
    let body: Vec<&str> = (body_start..close)
        .map(|k| {
            let (base, content, _) = table[k];
            #[allow(clippy::string_slice)]
            // Line boundaries from `line_table`; read verbatim, exactly as
            // `parse_hero` reads them.
            &source[base..base + content]
        })
        .collect();
    let run = hero_media_run(&body);
    for &k in &run.media {
        let Some(m) = hero_media_line_span(body[k]) else {
            continue;
        };
        let (base, content, term) = table[body_start + k];
        out.push(AssetPathSpan {
            path: crate::media::strip_wikilink(&m.path).to_string(),
            attrs: m.value_attrs,
            quote: None,
            value: base + m.value.start..base + m.value.end,
            outer: base..base + content + term,
            container: PathContainer::HeroBodyMedia,
        });
    }
}

#[cfg(test)]
#[path = "extract_hero_tests.rs"]
mod tests;

/// A block that holds only HTML comments, which a reader never sees.
pub fn is_comment(block: &Block) -> bool {
    matches!(block, Block::Other(html) if crate::heading::state::comment_only(html))
}
