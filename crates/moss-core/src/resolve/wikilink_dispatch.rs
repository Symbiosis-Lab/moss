//! Entry point for wikilink embed dispatch.
//!
//! This module is the sole dispatcher for `[[…]]` / `![[…]]` events
//! emitted by pulldown-cmark with `Options::ENABLE_WIKILINKS`. This
//! crate's own AST visitor ([`mod@crate::ast::dispatch_wikilink_embeds`])
//! calls [`dispatch_wikilink_embed`] once per WikiLink-typed
//! event, swallows the event range, and substitutes the renderer-
//! produced HTML.
//!
//! Extension routing: three claims (the markdown/notebook/table pre-pass,
//! [`synth_kind_for_ext`], and the image-extension check below) cover every
//! extension that resolves to HTML or a marker; anything left over falls
//! back to a plain file link (Obsidian parity). Anchor/query splitting on
//! `dest_url` splits at whichever of `#` / `?` comes first. Width-token extraction uses
//! [`crate::media::extract_width_from_alias`].
//!
//! [`parse_pothole_params`] reads the pothole text (the `bar` in
//! `[[foo|bar]]`) and classifies it as one of:
//!   * empty — no pothole
//!   * width-token — Obsidian `[[img.jpg|400]]` shorthand
//!   * params — `width=400 align=left` (every-token-K=V rule)
//!   * alias — plain display text
//!
//! The every-token-K=V rule prevents free-text captions like
//! `alt text=cover` from being mis-parsed as `text=cover`.

use crate::asset_snapshot::AssetSnapshot;
use crate::ast::Embedded;
use crate::content_graph::ContentGraph;
use crate::path_ext::path_extension;
use crate::media::{
    extract_placement_from_alias, extract_width_from_alias, parse_media_attrs, AlignSide, Fit,
    MediaAttrs, Placement, Position,
};

use super::embed_renderer::{ParsedEmbed, Sizing, IMAGE_EXTENSIONS};
use super::fuzzy_path::{resolve_wikilink, ResolvedRef};
use super::title_params::TitleParams;
use super::{Diagnostic, DiagnosticKind, LinkType, OutgoingLink};

/// Classification of pothole text (`|...` in `[[file|...]]`).
#[derive(Debug, Clone, PartialEq)]
pub enum PotholeContent {
    /// No pothole or pothole is whitespace-only.
    Empty,
    /// Obsidian width-token shorthand: `[[img.jpg|400]]`, `[[img.jpg|100%]]`,
    /// `[[img.jpg|200x150]]`. Carries the canonical width string
    /// (one of `body | wide | page | screen` after token-matching) and the
    /// trailing alias remainder (often empty).
    WidthToken {
        width: &'static str,
        rest_alias: String,
    },
    /// Typed params: every whitespace-separated token matched
    /// `^[a-z][a-z0-9_-]*=...`.
    Params(TitleParams),
    /// Plain alias display text (Obsidian default).
    Alias(String),
}

/// Result of splitting a wikilink `dest_url` into its `file`, `section`,
/// `query` components.
///
/// Pulldown-cmark hands us `dest_url` verbatim — `[[foo#bar?baz]]` arrives as
/// `dest_url="foo#bar?baz"`. We still need to split for renderer dispatch
/// (image / markdown / iframe / etc.) and for emitted-href construction.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitDestUrl<'a> {
    pub file: &'a str,
    pub section: Option<&'a str>,
    pub query: Option<&'a str>,
}

/// Output of [`dispatch_wikilink_embed`].
#[derive(Debug, Clone)]
pub struct WikilinkEmit {
    /// Rendered HTML or markdown to splice into the event stream.
    /// For an embed (`![[…]]`) this is the renderer's output. For a plain
    /// wikilink (`[[…]]`) this is a markdown link the caller can let
    /// pulldown-cmark re-parse, or a final HTML fragment.
    pub output: EmitKind,
    /// Outgoing link to register with ContentGraph.
    pub outgoing_link: Option<OutgoingLink>,
    /// Diagnostics (e.g. unresolved reference).
    pub diagnostics: Vec<Diagnostic>,
}

/// The shape of the dispatcher's emitted content: one variant per embed
/// renderer output shape, plus a separate variant for non-embed wikilinks
/// (`[[file]]`).
#[derive(Debug, Clone, PartialEq)]
pub enum EmitKind {
    /// Markdown-level text that downstream CommonMark will re-process.
    /// Example: image renderer returns `![alt](url)`.
    Inline(String),
    /// Final HTML — must NOT be re-parsed by the markdown engine. Phrasing
    /// content: safe as a `<p>` child, which is what lets
    /// [`crate::ast::dispatch_wikilink_embeds`]'s mid-paragraph path splice
    /// it straight into a paragraph's inline stream. Example: iframe
    /// renderer, or any non-image embed with no caption.
    Html(Embedded),
    /// Final HTML wrapping the embed in a captioned `<figure>`
    /// ([`crate::render::placement::wrap_embed_with_caption`]) — block-level,
    /// never phrasing content. Distinct from [`EmitKind::Html`] so a
    /// mid-paragraph splice site can refuse it by type instead of sniffing
    /// the string for a leading `<figure`; the block-level (lone-paragraph)
    /// path treats it exactly like `Html`.
    HtmlFigure(Embedded),
    /// A standard markdown link string. Used for non-embed wikilinks
    /// (`[[file]]` rather than `![[file]]`).
    Link(String),
    /// A typed AST block to splice in directly (image-embed synth-collapse).
    /// Unlike [`EmitKind::Html`] (which lands as an opaque `Block::Other`
    /// carrying no `BlockMeta`), a typed block placed 1:1 at `blocks[i]`
    /// inherits the source paragraph's `block_meta[i]` — so a lone image
    /// embed rendered as `Block::Figure` keeps its `data-source-line` in
    /// preview/site builds. The image arm uses this; non-image embeds keep
    /// emitting `EmitKind::Html`.
    Block(Box<crate::ast::node::Block>),
}

/// Parse pothole text using the every-token-K=V rule.
///
/// Order of attempts:
/// 1. Empty → [`PotholeContent::Empty`].
/// 2. Obsidian width-token (`400`, `100%`, `200x150`, `full`, etc.) via
///    [`extract_width_from_alias`] → [`PotholeContent::WidthToken`].
/// 3. Every whitespace-separated token matches `^[a-z][a-z0-9_-]*=...`
///    → [`PotholeContent::Params`].
/// 4. Otherwise → [`PotholeContent::Alias`].
///
/// The every-token rule is critical: `[[file|alt text=cover]]` must be
/// recognized as alias text (because `alt` is bare), not as a `text=cover`
/// param. See plan v2 revision notes.
pub fn parse_pothole_params(text: &str) -> PotholeContent {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return PotholeContent::Empty;
    }

    // Step 2: try Obsidian width-token shorthand. This recognizes single
    // tokens like `400`, `100%`, `200x150`, `wide`, `full`, etc. The width
    // matcher only fires on isolated tokens; multi-word free text like
    // "wide angle photo" is not classified as a width token.
    let (width, rest_alias) = extract_width_from_alias(trimmed);
    if let Some(w) = width {
        return PotholeContent::WidthToken {
            width: w,
            rest_alias,
        };
    }

    // Step 3: every-token-K=V rule. Each whitespace-separated token must
    // match `^[a-z][a-z0-9_-]*=`. If ANY token fails the pattern, the
    // entire pothole falls through to alias.
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if !tokens.is_empty() && tokens.iter().all(|t| is_kv_token(t)) {
        let mut params = TitleParams::default();
        for token in &tokens {
            if let Some((k, v)) = token.split_once('=') {
                params.insert(k, v);
            }
        }
        return PotholeContent::Params(params);
    }

    // Step 4: fallback. Preserve original text exactly (caller may want
    // verbatim alias display).
    PotholeContent::Alias(text.to_string())
}

/// Test if a single token matches the K=V pattern: `^[a-z][a-z0-9_-]*=...`.
///
/// The key must start with a lowercase ASCII letter and continue with
/// lowercase ASCII letters / digits / underscore / hyphen, followed by
/// `=`. The value side is not constrained here.
fn is_kv_token(token: &str) -> bool {
    let Some((key, _value)) = token.split_once('=') else {
        return false;
    };
    if key.is_empty() {
        return false;
    }
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false; // empty key (guarded above, but keep the type-safe form)
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Split a pulldown-cmark wikilink `dest_url` into `file`, `section`, `query`.
///
/// Only the `before-pipe` half of a wikilink: the `|alias` part is handled
/// by pulldown-cmark via pothole events, so it doesn't appear in `dest_url`.
///
/// Whichever of `#` or `?` appears first in `dest_url` owns its tail; the
/// other is split out of that tail. Matches Obsidian's heading-ref priority
/// (`[[file#section]]`) while accepting URL-style mixes
/// (`[[file.html?x=1#frag]]`).
pub fn split_dest_url(dest_url: &str) -> SplitDestUrl<'_> {
    let hash_pos = dest_url.find('#');
    let query_pos = dest_url.find('?');

    // char-aligned: `h`/`q` are byte indices of ASCII `#`/`?`, each a
    // single-byte UTF-8 char. `h+1`/`q+1` step over the single byte.
    #[allow(clippy::string_slice)]
    match (hash_pos, query_pos) {
        (None, None) => SplitDestUrl {
            file: dest_url,
            section: None,
            query: None,
        },
        (Some(h), None) => SplitDestUrl {
            file: &dest_url[..h],
            section: Some(&dest_url[h + 1..]),
            query: None,
        },
        (None, Some(q)) => SplitDestUrl {
            file: &dest_url[..q],
            section: None,
            query: Some(&dest_url[q + 1..]),
        },
        (Some(h), Some(q)) if h < q => SplitDestUrl {
            file: &dest_url[..h],
            section: Some(&dest_url[h + 1..q]),
            query: Some(&dest_url[q + 1..]),
        },
        (Some(h), Some(q)) => SplitDestUrl {
            file: &dest_url[..q],
            section: Some(&dest_url[h + 1..]),
            query: Some(&dest_url[q + 1..h]),
        },
    }
}

/// Build the anchor fragment (e.g. `#getting-started` or `#block-id`) from a
/// section reference. Mirrors [`super::wikilinks`]'s `build_anchor`.
///
/// # Live-build scope (read before relying on this)
///
/// `build_anchor` is reached ONLY from [`dispatch_wikilink_form`] (the
/// `is_embed: false` branch). That branch is DORMANT in production: the sole
/// runtime caller of this dispatcher — the AST visitor
/// [`crate::ast::dispatch_wikilink_embeds`] — hard-codes `is_embed: true`
/// (it walks only `![[…]]` image embeds). The user-facing
/// `[[Page#Heading]]` text-link fragment slugging is performed instead by
/// `crate::ast::resolve_urls::slug_wikilink_suffix`, which this function
/// mirrors. Keep the two in sync; the resolve_urls tests are the real guards.
fn build_anchor(section: Option<&str>) -> String {
    use crate::heading::anchor::obsidian_heading_anchor;
    match section {
        None => String::new(),
        Some("") => String::new(),
        Some(s) => {
            if let Some(block_id) = s.strip_prefix('^') {
                format!("#{}", block_id)
            } else {
                format!("#{}", obsidian_heading_anchor(s))
            }
        }
    }
}

/// Entry point for wikilink dispatch.
///
/// Reads a parsed wikilink (the `dest_url` and pothole-text fields from
/// pulldown-cmark's `Tag::Link { link_type: LinkType::WikiLink { has_pothole } }`
/// or `Tag::Image { … LinkType::WikiLink … }`) and produces rendered output.
///
/// # Arguments
///
/// * `dest_url` — pulldown-cmark's `dest_url` (everything before `|` in
///   the source; may carry `#section` and/or `?query` fragments).
/// * `pothole` — the pothole text (everything after `|`), or `None` if
///   `has_pothole=false`.
/// * `is_embed` — `true` for `![[…]]` (image-form), `false` for `[[…]]`.
///   Routes embeds to a typed renderer; routes plain wikilinks to a
///   standard markdown link.
/// * `graph` — content graph for path resolution.
/// * `from_path` — calling file's path (for relative URL computation +
///   diagnostics).
///
/// This crate's own `ast::dispatch_wikilink_embeds` visitor is the sole
/// runtime caller, and always passes `is_embed: true` — it walks only
/// `![[…]]` image embeds, so [`dispatch_wikilink_form`]'s plain-wikilink
/// branch stays unit-tested but dormant in a real build.
pub fn dispatch_wikilink_embed(
    dest_url: &str,
    pothole: Option<&str>,
    is_embed: bool,
    graph: &ContentGraph,
    from_path: &str,
    assets: &AssetSnapshot,
) -> WikilinkEmit {
    let split = split_dest_url(dest_url);
    let pothole_content = match pothole {
        None => PotholeContent::Empty,
        Some(s) => parse_pothole_params(s),
    };

    if is_embed {
        if crate::resolve::ext_kind::is_web_address(split.file) {
            let full_url = reassemble_url(&split);
            if crate::resolve::ext_kind::is_remote_image_url(&full_url) {
                return WikilinkEmit {
                    output: EmitKind::Inline(remote_image_markdown(&full_url, pothole.unwrap_or(""))),
                    outgoing_link: None,
                    diagnostics: vec![],
                };
            }
        }
        let size = pothole.and_then(|p| crate::media::split_pixel_size(p).1);
        dispatch_embed_form(&split, pothole_content, size, graph, from_path, assets)
    } else {
        dispatch_wikilink_form(&split, pothole_content, graph, from_path)
    }
}

/// A link to an image file is an image, not a frame around one: it lowers to
/// the standard spelling, whose parser reads the same words, size included.
/// A bare size goes after a pipe there, since `![400](x)` is alt text.
fn remote_image_markdown(url: &str, words: &str) -> String {
    let lead = if !words.contains('|') && crate::media::parse_pixel_size(words).is_some() { "|" } else { "" };
    let words = words.replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]");
    format!("![{lead}{words}](<{url}>)")
}

/// Reassemble a `SplitDestUrl` back into a single URL string.
///
/// Inverse of `split_dest_url`. Used before external-URL provider detection
/// so the full URL (including `?query` and `#fragment`) is available.
///
/// Note: always emits in canonical `?query#fragment` order regardless of the
/// original source order. For well-formed URLs (query before fragment) this is
/// byte-identical to the input. Degenerate `#fragment?query` inputs are silently
/// reordered — acceptable for external URL embeds where providers only accept
/// canonical query-first URLs.
fn reassemble_url(split: &SplitDestUrl<'_>) -> String {
    let mut url = split.file.to_string();
    if let Some(q) = split.query {
        url.push('?');
        url.push_str(q);
    }
    if let Some(s) = split.section {
        url.push('#');
        url.push_str(s);
    }
    url
}

/// Dispatch for `![[…]]` (embed form). Mirrors `resolve_embed`'s body.
fn dispatch_embed_form(
    split: &SplitDestUrl<'_>,
    pothole: PotholeContent,
    // The pixel size ending the pothole as written, placement words included.
    size: Option<crate::media::Pixels>,
    graph: &ContentGraph,
    from_path: &str,
    assets: &AssetSnapshot,
) -> WikilinkEmit {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    // A web address other than an image file is a player or a generic frame.
    if crate::resolve::ext_kind::is_web_address(split.file) {
        let full_url = reassemble_url(split);
        let html = crate::render::url_embed::synthesize_url_embed_html(
            &full_url,
            &pothole,
            assets,
        );
        let label = match &pothole {
            PotholeContent::Alias(text) => extract_placement_from_alias(text).1,
            _ => String::new(),
        };
        let label = if label.is_empty() { full_url.clone() } else { label };
        return WikilinkEmit {
            output: EmitKind::Html(Embedded { href: full_url, label, html }),
            outgoing_link: None,
            diagnostics: vec![],
        };
    }

    // Resolve. Same logic as resolve_embed: empty file → same file;
    // non-empty → fuzzy resolve.
    let resolved = if split.file.is_empty() {
        ResolvedRef::Found(from_path.to_string())
    } else {
        resolve_wikilink(split.file, graph, from_path)
    };

    // Derive `alias` and `placement` for ParsedEmbed from the pothole.
    // For PotholeContent::Params we surface no alias; the params are
    // carried via TitleParams (consumers can read them directly without
    // round-tripping through the `moss:` title channel), so alias is None
    // for pure params.
    //
    // The placement is read off EVERY pipe segment, not just the first, so
    // `align-right|33%|A caption` keeps its float, its size and its caption.
    // What the placement did not claim is the alias every kind parses on its
    // own terms (sizing sugar, an iframe title, an image caption).
    let (alias_owned, placement): (Option<String>, Placement) = match &pothole {
        PotholeContent::Empty => (None, Placement::default()),
        PotholeContent::WidthToken { width, rest_alias } => {
            let (mut p, rest) = extract_placement_from_alias(rest_alias);
            p.width = Some(*width);
            (if rest.is_empty() { None } else { Some(rest) }, p)
        }
        PotholeContent::Params(params) => (None, placement_from_params(params)),
        PotholeContent::Alias(s) => {
            let (p, rest) = extract_placement_from_alias(s);
            (if rest.is_empty() { None } else { Some(rest) }, p)
        }
    };

    match resolved {
        ResolvedRef::Found(target_path) => {
            let outgoing = OutgoingLink {
                target_path: target_path.clone(),
                display_text: split.file.to_string(),
                link_type: LinkType::Embed,
            };

            let pinned_url = graph.pinned_url(&target_path);
            let parsed = ParsedEmbed {
                resolved_path: &target_path,
                from_path,
                pinned_url: &pinned_url,
                query: split.query,
                section: split.section,
                alias: alias_owned.as_deref(),
                placement: placement.clone(),
                attrs: None,
            };

            // Non-image wikilink embeds (video / pdf / audio / iframe / 3D)
            // route DIRECTLY to the typed-HTML synthesizer: derive
            // `TitleParams` from the pothole content and the pinned URL, then
            // hand them to the per-kind synthesizer. Routing them through
            // `EmitKind::Inline(markdown_link)` instead rendered them as plain
            // `<a href>` links, because the markdown round-trip drops the
            // title the params travelled in. Image embeds keep inline-markdown
            // emission so the `<picture>` / `<figure>` wrap stays on the path
            // that already worked.
            let ext = path_extension(&target_path);
            // Page-independent and case-canonical: same href from the vault root
            // and from a note nested three folders down.
            let url = pinned_url.clone();
            if let Some(synth_kind) = ext.as_deref().and_then(synth_kind_for_ext) {
                // What the placement did not take is a caption only when the
                // author wrote placement at all and the kind's own alias
                // grammar has no claim on it. Every pothole that means
                // something today therefore still means it: `|My Widget`
                // stays an iframe title, `|640x360` stays sizing.
                // A video's `loop` flag comes out of the text before it is
                // judged a caption: `loop|100%|A caption` captions "A caption".
                let mut caption_loops = false;
                let caption: Option<String> = match parsed.alias {
                    Some(rest) if !placement.is_empty() => {
                        let (has_loop, text) = match synth_kind {
                            SynthKind::Video => take_video_loop(rest),
                            _ => (false, rest.to_string()),
                        };
                        if has_loop && !text.is_empty() && !alias_is_sizing(synth_kind, &text) {
                            caption_loops = true;
                            Some(text)
                        } else if !alias_is_sizing(synth_kind, rest) {
                            Some(rest.to_string())
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                // With a caption, the whole placement — width, float AND
                // size — moves out to the wrapper: the width escape is a
                // direct-child selector, only the outermost element can
                // satisfy it, and a figure has no width of its own to fall
                // back on for its size either. CSS fills the inner element
                // to 100% of the figure.
                let element_placement = match caption {
                    Some(_) => Placement::default(),
                    None => placement.clone(),
                };
                let parsed = ParsedEmbed {
                    // A visible caption owns the text, so it is not repeated
                    // as the iframe's accessible name — the same reason a
                    // captioned figure blanks its image's `alt`.
                    alias: if caption.is_some() { None } else { parsed.alias },
                    placement: element_placement.clone(),
                    ..parsed
                };
                let mut params = build_synth_params(synth_kind, &parsed, &pothole);
                if caption_loops {
                    params.insert("loop", "1");
                }
                let html = match synth_kind {
                    SynthKind::Video => crate::render::video::synthesize_video_html(
                        &params,
                        &element_placement,
                        &url,
                        assets,
                    ),
                    SynthKind::Pdf => crate::render::pdf::synthesize_pdf_html(
                        &params,
                        &element_placement,
                        &url,
                        assets,
                    ),
                    SynthKind::Audio => crate::render::audio::synthesize_audio_html(
                        &params,
                        &element_placement,
                        &url,
                        assets,
                    ),
                    SynthKind::Iframe => crate::render::iframe::synthesize_iframe_html(
                        &params,
                        &element_placement,
                        &url,
                        assets,
                    ),
                    SynthKind::Model => crate::render::model::synthesize_model_html(
                        &params,
                        &element_placement,
                        &url,
                        assets,
                    ),
                };
                // A caption wraps the element in a block-level `<figure>`
                // (`HtmlFigure`); no caption leaves the element bare, which is
                // phrasing content (`Html`). This is the one place that knows
                // which shape the HTML below actually is — see `EmitKind`'s
                // doc for why the two are kept distinct rather than both
                // emitted as `Html`.
                let href = reassemble_url(&SplitDestUrl { file: &url, ..*split });
                let output = match caption {
                    Some(label) => {
                        let html = crate::render::placement::wrap_embed_with_caption(&html, &placement, &label);
                        EmitKind::HtmlFigure(Embedded { href, label, html })
                    }
                    None => {
                        let named = params.get("title").or_else(|| params.get("label"));
                        let label = named.map_or_else(|| split.file.to_string(), |name| name.to_string());
                        EmitKind::Html(Embedded { href, label, html })
                    }
                };
                return WikilinkEmit {
                    output,
                    outgoing_link: Some(outgoing),
                    diagnostics,
                };
            }

            // Image embeds — the unified arm (image-embed synth-collapse).
            //
            // ALL `![[photo.jpg]]` forms route through here to a typed
            // `Block::Figure`, the SAME node the CommonMark `![](url)` path
            // produces. This replaced the prior split (a fit/position
            // "fast-path" that emitted bare `<picture>` + an
            // `ImageRenderer::render_to_markdown` round-trip that dropped
            // width via `let _ = params`). Six embed kinds already went
            // dispatch → synth → Html; image now matches via
            // dispatch → Block::Figure → render_document.
            //
            // Five sources of display params are assembled into the figure:
            //   1. width  ← `embed.width` (canonical WidthToken) → figure `data-width=`
            //   2. caption + alt ← `read_image_words` (structural → none,
            //      caption-text → both, empty → none; never `Some("")`)
            //   3. fit/position ← `build_image_media_attrs` → `display()`
            //      → inner `<img>` `style=` (NOT the figure)
            //   4. align + class_names ← `build_image_media_attrs` → figure class list
            //   5. pixel size ← `read_image_words` → the image's own `size`
            //
            // Emitting `EmitKind::Block` (not `EmitKind::Html`) keeps the
            // 1:1 `apply_emit` substitution so the figure inherits the source
            // paragraph's `block_meta` → `data-source-line` survives.
            //
            // `find_lone_wikilink_image` guarantees the dispatcher is only
            // reached for a lone embed (within its container), so the figure
            // shape is always correct here.
            if matches!(ext.as_deref(), Some(e) if IMAGE_EXTENSIONS.iter().any(|x| *x == e)) {
                // The alias reaching here is the placement-stripped remainder,
                // so what is left is display words and a caption.
                // Only a size that ended the whole pothole counts, so a number
                // left last here by a placement word after it stays caption text.
                let alias = parsed.alias.unwrap_or_default();
                let rest = if size.is_some() { crate::media::split_pixel_size(alias).0 } else { alias };
                let words = crate::media::sort_image_words(rest, size);
                let media = build_image_media_attrs(&words.display, &pothole, parsed.attrs.as_ref());
                // A bare trailing `|` means alt only, as in `![Description|](x.jpg)`,
                // and so does a pixel size: a sized picture with no caption
                // line under it is a picture in a paragraph, its text the alt.
                let (alt, captioned) = match crate::ast::parser::alt_only_text(&words.caption) {
                    Some(alt) => (alt, false),
                    None => (words.caption, words.pixels.is_none()),
                };
                let caption: Option<Vec<crate::ast::node::Inline>> =
                    (captioned && !alt.is_empty()).then(|| vec![crate::ast::node::Inline::Text(alt.clone())]);
                // `AlignSide::css_class()` returns the canonical
                // `moss-align-left` / `moss-align-right` class verbatim —
                // the same class the figure renderer appends.
                let align = placement.align.map(|side| side.css_class().to_string());
                let display = media.display();
                // `Block::Figure.width` carries both width vocabularies: a
                // named token emits `data-width=`, a percent emits an inline
                // `style="width:NN%"`. A percent wins over a named width when
                // an author wrote both, the same rule `placement_attrs` holds
                // for every other embed: the escape's centring margins assume
                // the token's width, so both at once push the figure out of
                // the column.
                let figure_width: Option<String> = placement
                    .size
                    .clone()
                    .or_else(|| placement.width.map(str::to_string));
                let image = crate::ast::node::Inline::Image {
                    // `Asset` is the canonical kind for an `<img src>`
                    // (matches resolve_urls' image-URL classification).
                    src: crate::ast::url::Url::resolved(
                        url.clone(),
                        crate::ast::url::UrlKind::Asset,
                    ),
                    alt,
                    title: None,
                    is_wikilink: true,
                    // `resolve_urls` resolves the dark twin, on every route.
                    wikilink_pothole: words.dark.map(|file| format!("dark:{file}")),
                    size: words.pixels.map(crate::media::PictureSize::Pixels),
                };
                // An image with nothing to say about its display is the same
                // decorative image `![](x.png)` is: a bare paragraph, not a
                // figure (the parser's empty-alt rule).
                let block = if caption.is_none()
                    && figure_width.is_none()
                    && align.is_none()
                    && media.class_names.is_empty()
                    && display.is_empty()
                {
                    crate::ast::node::Block::Paragraph(vec![image])
                } else {
                    crate::ast::node::Block::Figure {
                        image,
                        caption,
                        // Named token OR `"NN%"` percent; the node stores
                        // `Option<String>` (for Deserialize).
                        width: figure_width,
                        align,
                        class_names: media.class_names,
                        display,
                        italic_caption: false,
                        link: None,
                    }
                };
                return WikilinkEmit {
                    output: EmitKind::Block(Box::new(block)),
                    outgoing_link: Some(outgoing),
                    diagnostics,
                };
            }

            // Every extension that resolves to a typed embed is already
            // claimed above (the markdown/notebook/table pre-pass, the
            // `synth_kind_for_ext` arm, or the image-extension arm just
            // above). Whatever's left — unrecognized extensions — falls
            // back to a plain file link (Obsidian parity).
            let emit = EmitKind::Inline(format!("[{}]({})", split.file, url));

            WikilinkEmit {
                output: emit,
                outgoing_link: Some(outgoing),
                diagnostics,
            }
        }
        ResolvedRef::Unresolved => {
            let kind = crate::resolve::ext_kind::missing_reference_kind(path_extension(split.file).as_deref());
            diagnostics.push(Diagnostic {
                message: format!("Unresolved embed: ![[{}]]", split.file),
                source_path: from_path.to_string(),
                reference: split.file.to_string(),
                kind,
            });

            WikilinkEmit {
                // Media that would have been drawn in place says it is
                // missing in place; a page not written yet stays a link. A
                // block, so an embed within a line of text is left for the
                // URL pass, which boxes it inline.
                output: if kind == crate::resolve::DiagnosticKind::MissingAsset {
                    EmitKind::Block(Box::new(crate::ast::node::Block::Other(
                        crate::resolve::embeds::missing_file_box("div", split.file),
                    )))
                } else {
                    EmitKind::Inline(format!("[{}](moss-unresolved:{})", split.file, split.file))
                },
                outgoing_link: Some(OutgoingLink {
                    target_path: split.file.to_string(),
                    display_text: split.file.to_string(),
                    link_type: LinkType::Embed,
                }),
                diagnostics,
            }
        }
    }
}

/// Dispatch for `[[…]]` (plain wikilink). Mirrors `resolve_wikilink`'s body
/// (the non-embed case).
///
/// DORMANT in the live build: the only production caller
/// ([`crate::ast::dispatch_wikilink_embeds`]) always passes `is_embed: true`,
/// so plain `[[…]]` text links never route here. They reach the typed AST as
/// `Inline::Link { is_wikilink: true }` and are resolved by
/// `crate::ast::resolve_urls` instead. This function remains as a tested
/// helper (and for any future plugin/CLI caller that passes `is_embed:
/// false`).
fn dispatch_wikilink_form(
    split: &SplitDestUrl<'_>,
    pothole: PotholeContent,
    graph: &ContentGraph,
    from_path: &str,
) -> WikilinkEmit {
    let mut diagnostics = Vec::new();

    // For plain wikilinks, only Alias-shaped potholes contribute to
    // display text. Width tokens and params are meaningless on a
    // non-embed wikilink, so they are ignored.
    let alias_display = match &pothole {
        PotholeContent::Alias(s) => Some(s.clone()),
        PotholeContent::WidthToken { rest_alias, .. } if !rest_alias.is_empty() => {
            Some(rest_alias.clone())
        }
        _ => None,
    };

    let display_text = if let Some(a) = alias_display {
        a
    } else if let Some(sec) = split.section {
        if split.file.is_empty() {
            sec.to_string()
        } else {
            format!("{} > {}", split.file, sec)
        }
    } else {
        split.file.to_string()
    };

    let resolved = if split.file.is_empty() {
        ResolvedRef::Found(from_path.to_string())
    } else {
        resolve_wikilink(split.file, graph, from_path)
    };

    match resolved {
        ResolvedRef::Found(target_path) => {
            let outgoing = OutgoingLink {
                target_path: target_path.clone(),
                display_text: display_text.clone(),
                link_type: LinkType::Wikilink,
            };

            let anchor = build_anchor(split.section);
            let link = if split.file.is_empty() {
                format!("[{}]({})", display_text, anchor)
            } else {
                format!(
                    "[{}](moss-resolved:{}{})",
                    display_text, target_path, anchor
                )
            };

            WikilinkEmit {
                output: EmitKind::Link(link),
                outgoing_link: Some(outgoing),
                diagnostics,
            }
        }
        ResolvedRef::Unresolved => {
            diagnostics.push(Diagnostic {
                message: format!("Unresolved wikilink: [[{}]]", split.file),
                source_path: from_path.to_string(),
                reference: split.file.to_string(),
                kind: DiagnosticKind::Other,
            });
            WikilinkEmit {
                output: EmitKind::Link(format!(
                    "[{}](moss-unresolved:{})",
                    display_text, split.file
                )),
                outgoing_link: Some(OutgoingLink {
                    target_path: split.file.to_string(),
                    display_text,
                    link_type: LinkType::Wikilink,
                }),
                diagnostics,
            }
        }
    }
}

/// Build [`MediaAttrs`] from a pothole's alias / params.
///
/// Two active sources of display vocabulary for image embeds:
///
/// - Alias form (`![[hero.jpg|cover left]]`) — whitespace-separated
///   display keywords. The pothole arrives as
///   [`PotholeContent::Alias`] or [`PotholeContent::WidthToken::rest_alias`]
///   when a width token preceded the keywords. `parse_media_attrs` decodes
///   them into typed `fit` / `position` / `align` fields.
/// - Params form (`![[hero.jpg|fit=cover position=left]]`) — every token
///   is `key=value`. The pothole arrives as
///   [`PotholeContent::Params`] carrying a `TitleParams` bag; we look up
///   `fit` / `position` / `align` by name and convert their values via the
///   per-enum `from_keyword`. Unknown keys flow through as `extra_attrs`.
///
/// Pandoc attribute blocks (`![[hero.jpg|cover]]{.theme-rounded x="y"}`) are
/// a third potential source, but [`ParsedEmbed::attrs`] is currently
/// hard-coded to `None` at the dispatcher's image branch (see
/// `dispatch_embed_form`). The `attrs` parameter is plumbed through for
/// future wiring; today the function ignores it. Don't grow the merge
/// logic here until a caller actually populates `parsed.attrs`.
fn build_image_media_attrs(
    display: &str,
    pothole: &PotholeContent,
    _attrs: Option<&crate::ast::attrs::AttrBlock>,
) -> MediaAttrs {
    let mut media = MediaAttrs::default();

    // Source 1: the alias's display words, sorted from its caption by
    // `read_image_words`, so those of `focus:20%,62%|A caption` still apply.
    let parsed = parse_media_attrs(display);
    media.fit = parsed.fit;
    media.position = parsed.position;

    // Source 2: Params form (K=V pothole). Recognized keys override; the
    // rest flow through as `extra_attrs`.
    //
    // `style` is filtered OUT here because `synthesize_image_with_media_attrs`
    // builds the `style="…"` attribute from `MediaAttrs::to_inline_style()`;
    // letting an author-typed `style=foo` ALSO flow into `extra_attrs` would
    // emit two `style=` attributes on the same `<img>` and the browser would
    // honor the last one, silently dropping moss's object-fit / object-position.
    if let PotholeContent::Params(params) = pothole {
        for (k, v) in &params.params {
            match k.as_str() {
                "fit" => {
                    if let Some(fit) = Fit::from_keyword(v) {
                        media.fit = Some(fit);
                    }
                }
                "position" => {
                    if let Some(pos) = Position::from_keyword(v) {
                        media.position = Some(pos);
                    }
                }
                // `align`, `width` and `data-width` ride on the wrapper, not
                // the inner `<img>` — handled upstream by `Placement`.
                "align" | "width" | "data-width" => {}
                "classes" => {
                    for c in v.split_whitespace() {
                        if !media.class_names.iter().any(|x| x == c) {
                            media.class_names.push(c.to_string());
                        }
                    }
                }
                // Drop `style=` to avoid duplicate-attribute emission;
                // see function-level note above.
                "style" => {}
                _ => {
                    media.extra_attrs.insert(k.clone(), v.clone());
                }
            }
        }
    }

    media
}

/// Split a video's `loop` flag from the text around it, for deciding what is
/// left to be a caption. `loop` is a flag only as a whole `|` segment (any
/// case, surrounding whitespace ignored); the word inside a caption ("The
/// Möbius loop") is caption text. `alias_is_sizing` and `build_synth_params`
/// keep their looser caption-less reading (the first `loop` word anywhere) so
/// existing output cannot change.
fn take_video_loop(text: &str) -> (bool, String) {
    let is_loop = |t: &str| t.trim().eq_ignore_ascii_case("loop");
    let segments: Vec<&str> = text.split('|').collect();
    if !segments.iter().any(|seg| is_loop(seg)) {
        return (false, text.to_string());
    }
    let kept: Vec<&str> = segments.into_iter().filter(|seg| !is_loop(seg)).collect();
    (true, kept.join("|"))
}

/// Whether a kind's own alias grammar claims `rest` as sizing sugar rather
/// than leaving it to be read as a caption.
///
/// Audio has no alias grammar, so nothing is ever claimed from it.
fn alias_is_sizing(kind: SynthKind, rest: &str) -> bool {
    match kind {
        SynthKind::Video => {
            // `loop` is a flag, not text; what surrounds it decides.
            let remainder: Vec<&str> = rest
                .split_whitespace()
                .filter(|t| !t.eq_ignore_ascii_case("loop"))
                .collect();
            remainder.is_empty() || Sizing::parse(&remainder.join(" ")).is_some()
        }
        SynthKind::Pdf | SynthKind::Model | SynthKind::Iframe => Sizing::parse(rest).is_some(),
        SynthKind::Audio => false,
    }
}

/// Read the placement out of a `key=value` pothole.
///
/// The K=V form is the other way an author writes the same three values
/// (`![[report.pdf|align=right data-width=wide]]`), so it lands in the same
/// carrier rather than a second one. `width=` is not read here: on the K=V
/// form it is the HTML pixel width attribute, which the per-kind synth params
/// still own.
fn placement_from_params(params: &TitleParams) -> Placement {
    let mut placement = Placement::default();
    for (k, v) in &params.params {
        match k.as_str() {
            "align" => placement.align = AlignSide::from_keyword(v),
            "data-width" => match crate::media::match_width_token(v) {
                Some(w) => placement.width = Some(w),
                None => {
                    placement.size = crate::media::parse_image_width(v)
                        .filter(|p| p.ends_with('%'));
                }
            },
            _ => {}
        }
    }
    placement
}

/// Discriminant for the per-kind HTML synthesizer the dispatcher routes to
/// directly. Non-image / non-deferred extensions skip the
/// markdown round-trip and emit `EmitKind::Html` straight from the synth
/// function — see the dispatcher branch in `dispatch_embed_form`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SynthKind {
    Video,
    Pdf,
    Audio,
    Iframe,
    Model,
}

/// Classify a file extension into a [`SynthKind`] when the dispatcher should
/// emit final HTML directly. Returns `None` for image (`png`/`jpg`/...) —
/// which keeps its inline-markdown round-trip — and for deferred kinds
/// (`md`/`ipynb`/`csv`/`tsv`) which still need moss-build's post-passes.
///
/// The built-in per-extension renderers this used to delegate to were
/// deleted as unreachable; `ext_kind::reference_kind_for_ext` is the
/// single source of truth for this table now.
fn synth_kind_for_ext(ext: &str) -> Option<SynthKind> {
    use crate::resolve::ext_kind::{reference_kind_for_ext, ExtKind};
    match reference_kind_for_ext(ext) {
        ExtKind::Video => Some(SynthKind::Video),
        ExtKind::Pdf => Some(SynthKind::Pdf),
        ExtKind::Audio => Some(SynthKind::Audio),
        ExtKind::Iframe => Some(SynthKind::Iframe),
        ExtKind::Model => Some(SynthKind::Model),
        ExtKind::Image | ExtKind::Transclusion | ExtKind::Notebook | ExtKind::Table | ExtKind::Other => None,
    }
}

/// Build the [`TitleParams`] handed to a per-kind synthesizer.
///
/// This is the canonical reference for which params each synth function
/// reads. It once mirrored a set of per-kind `*_extra_params` helpers in
/// `embed_renderer.rs` that fed the retired `moss:title` round-trip; the
/// iframe/pdf/audio/video ones were deleted as dead code (their `render()`
/// was unreachable from the live dispatch path this function actually
/// serves). Notable shape:
///
/// - **`data-width`** carries the canonical wrapper width (`body | wide |
///   page | screen`) when the pothole was an Obsidian width-token. Synth
///   functions emit it as the `data-width=` attribute on the wrapping
///   element.
/// - **`width` / `height`** come from `|WxH` sizing aliases parsed via
///   [`Sizing`]. Pixel/percent/vh values are CSS-formatted.
/// - **`title`** (iframe only) carries non-sizing alias text as the
///   iframe's accessible name (legacy behaviour: `[[widget.html|My Widget]]`).
/// - **`label`** (video / audio / pdf / 3D model) carries the same non-sizing
///   alias text; each synthesizer emits it as that element's accessible name.
/// - **`query` / `fragment`** (iframe/pdf only) reconstruct the served URL
///   from the split dest-url — pulldown-cmark percent-encodes `?` and `#`
///   if they stay in the URL slot, so the dispatcher hands them out-of-band.
/// - **Pothole `Params`** are folded last so author-typed `width=400` etc.
///   override the alias-derived values (every-token-K=V rule wins).
fn build_synth_params(
    kind: SynthKind,
    embed: &ParsedEmbed<'_>,
    pothole: &PotholeContent,
) -> TitleParams {
    let mut params = TitleParams::default();

    // iframe / pdf carry ?query and #fragment out-of-band on the synth side.
    if matches!(kind, SynthKind::Iframe | SynthKind::Pdf) {
        if let Some(q) = embed.query {
            params.insert("query", q);
        }
        if let Some(f) = embed.section {
            params.insert("fragment", f);
        }
    }

    // Per-kind alias handling. `embed.alias` is the pothole's alias-shaped
    // remainder (already excludes width tokens) — for non-image kinds it
    // overwhelmingly looks like a `|WxH` sizing hint, but iframe also
    // supports free-text titles.
    if let Some(alias) = embed.alias {
        match kind {
            SynthKind::Video => {
                // Video alias supports a bare `loop` keyword (case-insensitive)
                // plus an optional `WxH` sizing hint in any order.
                // `![[clip.mp4|loop]]` → params["loop"]="1", no sizing.
                // `![[clip.mp4|640x360 loop]]` → sizing AND loop.
                // `![[clip.mp4|640x360]]` → sizing only (backward-compat).
                //
                // Strategy: tokenise on whitespace, extract the `loop` token,
                // then run Sizing::parse on the remaining tokens joined by a
                // space so multi-token sizing like "640x360" keeps working.
                let mut tokens: Vec<&str> = alias.split_whitespace().collect();
                let loop_pos = tokens
                    .iter()
                    .position(|t| t.eq_ignore_ascii_case("loop"));
                if let Some(pos) = loop_pos {
                    tokens.remove(pos);
                    params.insert("loop", "1");
                }
                let remainder = tokens.join(" ");
                if !remainder.is_empty() {
                    match Sizing::parse(&remainder) {
                        Some(Sizing::Width(w)) => {
                            params.insert("width", w.to_css());
                        }
                        Some(Sizing::Box(w, h)) => {
                            params.insert("width", w.to_css());
                            params.insert("height", h.to_css());
                        }
                        None if is_label_text(&remainder) => params.insert("label", &remainder),
                        None => {}
                    }
                }
            }
            // Spelled like a frame: `Title|WxH` in any order.
            SynthKind::Pdf | SynthKind::Model => {
                match crate::resolve::title_params::apply_sized_alias(alias, &mut params) {
                    Some(label) if is_label_text(&label) => params.insert("label", label),
                    _ => {}
                }
            }
            // Non-sizing parts are the iframe's accessible name.
            SynthKind::Iframe => crate::resolve::title_params::apply_frame_alias(alias, &mut params),
            // Audio never sizes, but a size spelling (`400`, `640x360`) is
            // still not text to announce.
            SynthKind::Audio => {
                if Sizing::parse(alias).is_none() && is_label_text(alias) {
                    params.insert("label", alias);
                }
            }
        }
    }

    // Author-typed K=V params win over alias-derived values (every-token
    // rule already validated by `parse_pothole_params`).
    if let PotholeContent::Params(p) = pothole {
        for (k, v) in &p.params {
            params.insert(k.clone(), v.clone());
        }
    }

    params
}

/// Is `text` words for a player's accessible name? Display keywords
/// (`cover`, `top left`) describe how an image is fitted, not what a player is.
fn is_label_text(text: &str) -> bool {
    !matches!(crate::media::classify_alias_segment(text), crate::media::AliasSegment::Display(_))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "wikilink_dispatch_tests.rs"]
mod tests;
