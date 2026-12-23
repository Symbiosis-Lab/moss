//! Wikilink embed dispatch visitor.
//!
//! Walks a [`Document`] and routes every wikilink embed image
//! (`Inline::Image { is_wikilink: true, .. }`), plus a standard
//! `![alt](clip.mp4)` naming a typed site file ([`dispatcher_takes_embed`]),
//! through the
//! [`crate::resolve::wikilink_dispatch::dispatch_wikilink_embed`]
//! dispatcher, replacing the block-level paragraph with the renderer's
//! output (HTML, inline markdown re-parse, or standard link).
//!
//! # Why a separate visitor
//!
//! pulldown-cmark runs once, during `parse`, so the dispatcher must operate
//! on the typed AST rather than on the event stream.
//!
//! # Why ![`![[...]]`] needs pothole preservation
//!
//! The parser's wikilink-alt classification consumes params, so
//! `![[v.mp4|width=400]]` arrives at the AST with `alt: ""` and the original
//! `width=400` token is gone. The dispatcher needs the original pothole to
//! compose typed params for the video synth, so the parser populates
//! `wikilink_pothole` on `Inline::Image` from the raw alt text BEFORE
//! classification runs; this visitor reads it for embed dispatch.
//!
//! # Inline vs block-level
//!
//! Most wikilink embeds are a "lone embed paragraph": a paragraph whose
//! only content is one `Inline::Image { is_wikilink: true, .. }` plus
//! whitespace/linebreaks. The visitor detects this shape
//! ([`find_lone_wikilink_image`]) and replaces the whole paragraph with the
//! dispatch output (so block-level HTML doesn't get `<p>`-wrapped).
//!
//! An embed can also sit beside other content in the same paragraph — plain
//! prose before or after it (`Some text ![[icon.png]] more text`), or, without
//! hard line breaks, a caption on the next line (`![[clip.mp4]]\nA caption.`).
//! That paragraph isn't the lone-embed shape,
//! but every `Inline::Image { is_wikilink: true, .. }` inside it still names
//! a real file with a real extension, and [`dispatch_inline_wikilink_embeds`]
//! dispatches each one through [`dispatch_embed`] — the SAME call the
//! lone-paragraph path makes — so kind (image / video / audio / pdf /
//! iframe / 3D model) is decided in one place regardless of position. An
//! image extension routes back through the ordinary `render_inline` →
//! `hooks.render_image` synth path (the `<picture>` shape
//! `synthesize_image_html` produces is already correct there). A non-image
//! kind is spliced in via `Inline::Embed` ONLY when the dispatcher's answer
//! is known to be phrasing content (`EmitKind::Html`) — a bare `<video>`,
//! `<audio>`, `<object>`, `<iframe>` or `<model-viewer>`, all legal `<p>`
//! children. Anything block-level (a captioned `<figure>`) or not known to
//! be phrasing content (a deferred post-pass marker) is left as the
//! original `Inline::Image`; see
//! [`dispatch_inline_wikilink_embeds`]'s own doc for the full list.

use crate::asset_snapshot::AssetSnapshot;
use crate::content_graph::ContentGraph;
use crate::resolve::ext_kind::dispatcher_takes_embed;
use crate::resolve::wikilink_dispatch::{dispatch_wikilink_embed, EmitKind, WikilinkEmit};
use crate::resolve::{Diagnostic, OutgoingLink};

use super::document::Document;
use super::node::{Block, Inline};
use super::parser::parse;
use super::shortcode::Shortcode;
use super::url::Url;

/// Aggregated output of [`dispatch_wikilink_embeds`].
///
/// Returned alongside the in-place document mutation so callers
/// (currently `process_markdown_file`) can fold the discovered outgoing
/// links into the page's `ContentGraph` updates and surface diagnostics.
#[derive(Debug, Default, Clone)]
pub struct WikilinkDispatchResult {
    /// Outgoing links discovered by the dispatcher (target paths +
    /// display text). Caller may extend its own outgoing-link list.
    pub outgoing_links: Vec<OutgoingLink>,
    /// Diagnostics (e.g. unresolved reference). Caller logs via
    /// `log::warn!` per entry.
    pub diagnostics: Vec<Diagnostic>,
}

/// Walk the document's top-level blocks and dispatch every wikilink
/// embed image (`![[…]]` paragraph) through the wikilink-embed dispatcher.
///
/// Returns the aggregated outgoing-link + diagnostic data; mutates
/// `doc.blocks` in place to substitute embed paragraphs with their
/// dispatched output.
///
/// # When to call
///
/// Run BEFORE [`crate::ast::resolve_urls::resolve_urls`]. The dispatcher
/// reads `Inline::Image.src` as `Url::Unresolved(raw)` — the parser's
/// pre-resolve form — because `dispatch_wikilink_embed` does
/// its own [`crate::resolve::fuzzy_path::resolve_reference`] internally.
/// If `resolve_urls` runs first, the wikilink images' src is already
/// `Url::Resolved(href)` and the dispatcher's internal resolver would
/// double-resolve.
pub fn dispatch_wikilink_embeds(
    doc: &mut Document,
    snapshot: &AssetSnapshot,
    graph: &ContentGraph,
    source_path: &str,
) -> WikilinkDispatchResult {
    let mut result = WikilinkDispatchResult::default();
    dispatch_in_block_children(&mut doc.blocks, snapshot, graph, source_path, &mut result);
    result
}

/// Walk a `Vec<Block>` (top-level OR a BlockQuote / Callout / List item)
/// and dispatch any lone-embed paragraphs. Recurses into nested
/// containers (BlockQuote / Callout / List items).
fn dispatch_in_block_children(
    blocks: &mut Vec<Block>,
    snapshot: &AssetSnapshot,
    graph: &ContentGraph,
    source_path: &str,
    result: &mut WikilinkDispatchResult,
) {
    let mut i = 0;
    while i < blocks.len() {
        // First, check if this block is a lone wikilink embed paragraph.
        let dispatch_info = match &blocks[i] {
            Block::Paragraph(inlines) => find_lone_wikilink_image(inlines),
            _ => None,
        };

        if let Some((dest_url, pothole)) = dispatch_info {
            let emit = dispatch_embed(&dest_url, pothole.as_deref(), snapshot, graph, source_path);
            apply_emit(blocks, i, emit, result);
            i += 1;
            continue;
        }

        // Not a lone embed. A paragraph disqualified from the lone-embed
        // shape (sibling text, more than one embed) may still carry a
        // wikilink embed image whose extension is a real kind — dispatch
        // each one in place so paragraph position never decides whether an
        // embed gets its own element.
        if let Block::Paragraph(inlines) = &mut blocks[i] {
            dispatch_inline_wikilink_embeds(inlines, snapshot, graph, source_path, result);
        }

        // Descend into nested containers if any.
        //
        // The recursion matches the visitor pattern in `visit.rs` for
        // `Grid.cells` and `Hero.overlay`, so a wikilink embed inside a
        // `:::grid` cell or `:::hero` overlay is dispatched.
        match &mut blocks[i] {
            Block::BlockQuote(children)
            | Block::Callout { children, .. }
            | Block::FootnoteDefinition { children, .. }
            | Block::DefinitionList(children)
            | Block::DefinitionDefinition(children) => {
                dispatch_in_block_children(children, snapshot, graph, source_path, result);
            }
            Block::List { items, .. } => {
                for item in items.iter_mut() {
                    dispatch_in_block_children(item, snapshot, graph, source_path, result);
                }
            }
            Block::LinkCard { children, .. } => {
                // Compound-link cell: descend into its block body so
                // wikilinks inside a grid LinkCard render correctly.
                dispatch_in_block_children(children, snapshot, graph, source_path, result);
            }
            Block::Shortcode(sc) => {
                dispatch_in_shortcode(sc, snapshot, graph, source_path, result);
            }
            _ => {}
        }
        i += 1;
    }
}

/// Recurse into a shortcode's typed block bodies (Grid cells, Hero overlay).
/// Matches `visit.rs::visit_urls_in_shortcode` so wikilink embeds inside
/// shortcode bodies are dispatched alongside top-level ones.
fn dispatch_in_shortcode(
    sc: &mut Shortcode,
    snapshot: &AssetSnapshot,
    graph: &ContentGraph,
    source_path: &str,
    result: &mut WikilinkDispatchResult,
) {
    match sc {
        // Variants with no typed block body — nothing to descend into.
        Shortcode::Buttons(_)
        | Shortcode::Gallery(_)
        | Shortcode::Recent(_) | Shortcode::Form(_) => {}
        Shortcode::Hero(args) => {
            dispatch_in_block_children(&mut args.overlay, snapshot, graph, source_path, result);
        }
        Shortcode::Block(args) => dispatch_in_block_children(&mut args.body, snapshot, graph, source_path, result),
        Shortcode::Grid(args) => {
            for cell in args.cells.iter_mut() {
                dispatch_in_block_children(cell, snapshot, graph, source_path, result);
            }
        }
    }
}

/// Detect a "lone wikilink image" paragraph: exactly one
/// image the dispatcher takes ([`dispatcher_takes_embed`]) modulo whitespace text and
/// line breaks.
///
/// Returns `Some((dest_url, pothole))` where `dest_url` is the unresolved
/// wikilink target (e.g. `"v.mp4"`) and `pothole` is the original pothole
/// text (e.g. `Some("width=400")`).
fn find_lone_wikilink_image(inlines: &[Inline]) -> Option<(String, Option<String>)> {
    let mut found: Option<(String, Option<String>)> = None;
    for inline in inlines {
        match inline {
            Inline::Image {
                src,
                alt,
                title,
                is_wikilink,
                wikilink_pothole,
                ..
            } => {
                if found.is_some() {
                    return None; // Multiple images — not a lone embed.
                }
                let dest = match src {
                    Url::Unresolved(s) => s.clone(),
                    Url::Resolved(r) => r.href.clone(),
                };
                if !dispatcher_takes_embed(*is_wikilink, &dest) {
                    return None; // A plain image: the ordinary image path owns it.
                }
                found = Some((dest, embed_pothole(*is_wikilink, alt, title, wikilink_pothole)));
            }
            // Whitespace / linebreak siblings are tolerated.
            Inline::Text(t) if t.trim().is_empty() => {}
            Inline::LineBreak => {}
            _ => return None, // Any non-whitespace sibling disqualifies.
        }
    }
    found
}

/// The pothole text the dispatcher reads for an image: the raw text after `|`
/// for a wikilink; for a standard `![alt](src "title")` image the alt text, or
/// the title when the alt is empty.
fn embed_pothole(
    is_wikilink: bool,
    alt: &str,
    title: &Option<String>,
    wikilink_pothole: &Option<String>,
) -> Option<String> {
    if is_wikilink {
        return wikilink_pothole.clone();
    }
    Some(if alt.is_empty() { title.clone().unwrap_or_default() } else { alt.to_string() })
        .filter(|t| !t.is_empty())
}

/// Dispatch every wikilink-embed image inside a paragraph that
/// [`find_lone_wikilink_image`] did NOT claim — i.e. one with sibling text,
/// or more than one embed. Mutates matching `Inline::Image` entries in
/// place.
///
/// Each embed is routed through [`dispatch_embed`], the exact dispatcher
/// call the lone-paragraph path uses — kind (image / video / audio / pdf /
/// iframe / 3D model) is decided in that one place regardless of where in
/// the document an embed sits. Only `EmitKind::Html` changes anything here;
/// every other variant is left exactly as it rendered before this function
/// existed (the original `Inline::Image`), because none of them are known
/// to be phrasing content — the one thing that's safe inside this
/// paragraph's `<p>`:
///
/// - `EmitKind::Html` — the dispatcher resolved a real, non-image kind with
///   no caption, which every per-kind synthesizer emits as a bare element
///   (`<video>`, `<audio>`, `<object>`, `<iframe>`, `<model-viewer>`) —
///   phrasing content. Its HTML replaces the `Inline::Image` via
///   `Inline::Embed`.
/// - `EmitKind::HtmlFigure` — the same resolution, but with a caption:
///   `wrap_embed_with_caption` wraps the element in a block-level
///   `<figure><figcaption>`. Splicing that into this paragraph's inline
///   stream would land a block element inside `<p>…</p>`, which a browser
///   corrects by closing the paragraph early and reopening a new one —
///   splitting the very paragraph this embed sits in.
/// - `EmitKind::Block` — an image extension (the dispatcher's typed
///   `Block::Figure` arm). Left untouched: the ordinary `render_inline` →
///   `hooks.render_image` path already produces the correct bare
///   `<picture>`/`<img>` shape for an inline image, and redoing that
///   decision here would just be a second copy of it.
/// - `EmitKind::Inline` / `Link` — an unresolved reference or an unknown
///   extension's link fallback. `resolve_urls` and the ordinary image path
///   already cover an unresolved/unknown embed the same way they did
///   before this function existed.
fn dispatch_inline_wikilink_embeds(
    inlines: &mut [Inline],
    snapshot: &AssetSnapshot,
    graph: &ContentGraph,
    source_path: &str,
    result: &mut WikilinkDispatchResult,
) {
    for inline in inlines.iter_mut() {
        let (dest_url, pothole) = match inline {
            Inline::Image {
                src: Url::Unresolved(dest),
                alt,
                title,
                is_wikilink,
                wikilink_pothole,
                ..
            } if dispatcher_takes_embed(*is_wikilink, dest) => {
                (dest.clone(), embed_pothole(*is_wikilink, alt, title, wikilink_pothole))
            }
            // Already-resolved src (shouldn't happen — this visitor runs
            // before `resolve_urls`) or an image the dispatcher doesn't take.
            _ => continue,
        };
        let emit = dispatch_embed(&dest_url, pothole.as_deref(), snapshot, graph, source_path);
        match emit.output {
            EmitKind::Html(embed) => {
                if let Some(link) = emit.outgoing_link {
                    result.outgoing_links.push(link);
                }
                result.diagnostics.extend(emit.diagnostics);
                *inline = Inline::Embed(embed);
            }
            // Not known to be phrasing content — see function doc. Left as
            // the original Inline::Image.
            EmitKind::HtmlFigure(_) | EmitKind::Block(_) | EmitKind::Inline(_) | EmitKind::Link(_) => {}
        }
    }
}

/// Dispatch one wikilink-embed image with `is_embed: true` — the one call
/// built by both the lone-paragraph path ([`dispatch_in_block_children`])
/// and the mid-paragraph path ([`dispatch_inline_wikilink_embeds`]), so the
/// two can never drift on how an embed is dispatched.
fn dispatch_embed(
    dest_url: &str,
    pothole: Option<&str>,
    snapshot: &AssetSnapshot,
    graph: &ContentGraph,
    source_path: &str,
) -> WikilinkEmit {
    dispatch_wikilink_embed(
        dest_url,
        pothole,
        true, // is_embed
        graph,
        source_path,
        snapshot,
    )
}

/// Apply the dispatcher's `EmitKind` to `blocks[i]`.
///
/// - `Html` / `HtmlFigure` → replace with `Block::Embed` (block-level
///   raw HTML, bypassing `<p>` wrap — the whole reason `HtmlFigure`'s
///   `<figure>` is fine here and only here: this call site is never inside
///   a `<p>`).
/// - `Inline` / `Link` → re-parse via [`parse`]; splice the resulting
///   blocks in at position `i` (so e.g. an image embed that re-parses
///   into a `Block::Paragraph(vec![Inline::Image { … }])` becomes the
///   exact same shape the inline-image renderer expects).
fn apply_emit(
    blocks: &mut Vec<Block>,
    i: usize,
    emit: WikilinkEmit,
    result: &mut WikilinkDispatchResult,
) {
    if let Some(link) = emit.outgoing_link {
        result.outgoing_links.push(link);
    }
    result.diagnostics.extend(emit.diagnostics);

    match emit.output {
        EmitKind::Html(embed) | EmitKind::HtmlFigure(embed) => {
            blocks[i] = Block::Embed(embed);
        }
        EmitKind::Block(block) => {
            // Image-embed synth-collapse: a typed `Block::Figure` (or other
            // typed block) substituted 1:1 at `blocks[i]`. This is the only
            // emit shape that preserves the source paragraph's `block_meta`
            // (a `Block::Other` HTML string carries none): replacing in place
            // leaves the parallel `block_meta` vec untouched, so the figure
            // inherits the original paragraph's `data-source-line`. No
            // re-parse, no splice — exactly one block in, one block out.
            blocks[i] = *block;
        }
        EmitKind::Inline(markdown) | EmitKind::Link(markdown) => {
            // Re-parse the emitted markdown and splice in the resulting
            // blocks at position `i`. Typical shape: a single
            // `Block::Paragraph(vec![Inline::Image { … }])` or
            // `Block::Figure { image: Inline::Image { … }, … }`, which
            // routes through the standard image-render path (synth
            // `<picture>` for raster, etc.).
            //
            // The caller's loop advances by 1, so we leave it to step
            // through any inserted blocks. The inserted blocks shouldn't
            // themselves contain wikilink embeds (re-parse of a
            // `![alt](url)` produces a plain markdown image), so a single
            // advance is safe.
            let parsed = parse(&markdown);
            // Latent invariant: caller (apply_emit) holds `&mut Document` and
            // splices block_meta in lockstep if/when parsed.blocks.len() != 1.
            // Today re-parse of an emit-rendered `![alt](url)` or `[text](url)`
            // always yields exactly one block, so the parallel-vec invariant
            // (blocks.len() == block_meta.len()) accidentally holds via this
            // path. If a future EmitKind expansion emits a multi-block
            // markdown fragment, this assert fails fast in debug builds
            // before render_document's own debug_assert panics with a less
            // helpful message.
            debug_assert_eq!(
                parsed.blocks.len(),
                1,
                "wikilink-emit re-parse must yield exactly one block; \
                 block_meta lockstep update needed here if this changes"
            );
            blocks.splice(i..=i, parsed.blocks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_snapshot::AssetSnapshot;
    use crate::content_graph::ContentGraph;

    fn empty_graph() -> ContentGraph {
        crate::content_graph::ContentGraphBuilder::new().build()
    }

    fn empty_snapshot() -> AssetSnapshot {
        AssetSnapshot::default()
    }

    #[test]
    fn lone_wikilink_embed_image_replaces_paragraph_with_inline_form() {
        // `![[photo.png]]` is a lone wikilink-embed paragraph. The image
        // renderer emits inline-markdown (`![alt](url)`), which re-parses
        // to `Block::Figure { image: Inline::Image { … }, … }` (image-only
        // paragraph promotion). The dispatcher splices in the re-parsed
        // result.
        let mut doc = Document::from_blocks(vec![Block::Paragraph(vec![Inline::Image {
            src: Url::unresolved("photo.png"),
            alt: String::new(),
            title: None,
            is_wikilink: true,
            wikilink_pothole: None,
            size: None,
        }])]);
        let snap = empty_snapshot();
        let graph = empty_graph();
        let result = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        // The original paragraph is replaced. Either with Block::Figure
        // (after re-parse) or Block::Paragraph (when re-parse doesn't
        // promote). Either way, the resulting blocks should NOT contain
        // a wikilink `Inline::Image`.
        let has_wikilink_image = find_any_wikilink_image(&doc.blocks);
        assert!(
            !has_wikilink_image,
            "dispatch should have removed the wikilink image"
        );
        // photo.png is unresolved in an empty graph; the result records
        // the missing-reference outgoing link (target_path == "photo.png").
        // We don't assert the exact form because the renderer's behavior
        // for unresolved paths is contract-tested in wikilink_dispatch.rs.
        let _ = result;
    }

    fn standard_image(dest: &str, alt: &str) -> Block {
        Block::Paragraph(vec![Inline::Image {
            src: Url::unresolved(dest),
            alt: alt.into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        }])
    }

    #[test]
    fn standard_image_is_left_alone_unless_it_is_a_typed_site_file() {
        // The dispatcher takes a standard `![alt](path)` only for a site file
        // of a typed non-image kind. Images, external URLs, data URIs and
        // unknown extensions stay plain images.
        for dest in [
            "photo.png",
            "photo.png?v=2",
            "https://example.com/clip.mp4",
            "//example.com/clip.mp4",
            "data:video/mp4;base64,AAAA",
            "thing.xyz",
        ] {
            let mut doc = Document::from_blocks(vec![standard_image(dest, "a")]);
            let _ = dispatch_wikilink_embeds(&mut doc, &empty_snapshot(), &empty_graph(), "post.md");
            match &doc.blocks[0] {
                Block::Paragraph(inlines) => match &inlines[0] {
                    Inline::Image { is_wikilink, .. } => assert!(!is_wikilink, "{dest}"),
                    _ => panic!("{dest}: expected Image"),
                },
                other => panic!("{dest}: expected Paragraph, got {other:?}"),
            }
        }
    }

    #[test]
    fn standard_image_of_a_typed_site_file_is_dispatched() {
        // Unresolved target: the dispatcher's answer for the wiki form
        // (a link to the missing file), not a left-behind `<img>`.
        let mut doc = Document::from_blocks(vec![standard_image("clip.mp4", "")]);
        let r = dispatch_wikilink_embeds(&mut doc, &empty_snapshot(), &empty_graph(), "post.md");
        assert!(!r.diagnostics.is_empty(), "dispatcher must have seen the embed");
    }

    #[test]
    fn inline_wikilink_image_with_surrounding_text_is_not_dispatched() {
        // `Some text ![[icon.png]] more text` — the wikilink image is
        // inline. Dispatch should NOT touch it (the inline path
        // renders through `render_image`).
        let mut doc = Document::from_blocks(vec![Block::Paragraph(vec![
            Inline::Text("hello ".into()),
            Inline::Image {
                src: Url::unresolved("icon.png"),
                alt: String::new(),
                title: None,
                is_wikilink: true,
                wikilink_pothole: None,
                size: None,
            },
            Inline::Text(" world".into()),
        ])]);
        let snap = empty_snapshot();
        let graph = empty_graph();
        let _ = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        // The paragraph should still carry the inline wikilink image
        // (text + image + text shape preserved).
        match &doc.blocks[0] {
            Block::Paragraph(inlines) => {
                assert_eq!(inlines.len(), 3);
                assert!(matches!(
                    &inlines[1],
                    Inline::Image {
                        is_wikilink: true,
                        ..
                    }
                ));
            }
            other => panic!("expected Paragraph, got {other:?}"),
        }
    }

    #[test]
    fn empty_document_is_a_no_op() {
        let mut doc = Document::from_blocks(vec![]);
        let snap = empty_snapshot();
        let graph = empty_graph();
        let result = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        assert!(doc.blocks.is_empty());
        assert!(result.outgoing_links.is_empty());
        assert!(result.diagnostics.is_empty());
    }

    /// Helper: scan blocks for any wikilink-embed Inline::Image. Used by
    /// the lone-embed test to verify dispatch removed the wikilink.
    fn find_any_wikilink_image(blocks: &[Block]) -> bool {
        for block in blocks {
            if block_has_wikilink_image(block) {
                return true;
            }
        }
        false
    }

    fn block_has_wikilink_image(block: &Block) -> bool {
        match block {
            Block::Paragraph(inlines) => inlines.iter().any(|i| {
                matches!(
                    i,
                    Inline::Image {
                        is_wikilink: true,
                        ..
                    }
                )
            }),
            Block::Figure { image, .. } => matches!(
                image,
                Inline::Image {
                    is_wikilink: true,
                    ..
                }
            ),
            Block::BlockQuote(children)
            | Block::Callout { children, .. }
            | Block::DefinitionList(children)
            | Block::DefinitionDefinition(children) => {
                children.iter().any(block_has_wikilink_image)
            }
            Block::List { items, .. } => items
                .iter()
                .any(|item| item.iter().any(block_has_wikilink_image)),
            Block::LinkCard { children, .. } => children.iter().any(block_has_wikilink_image),
            Block::Shortcode(sc) => shortcode_has_wikilink_image(sc),
            _ => false,
        }
    }

    fn shortcode_has_wikilink_image(sc: &super::super::shortcode::Shortcode) -> bool {
        use super::super::shortcode::Shortcode;
        match sc {
            // Variants with no typed block body — no wikilink images possible.
            // (`Recent` carries `fallback_markdown: String`, not typed blocks;
            // see `fix(ast): cover Shortcode::Recent in dispatch_wikilink_embeds`
            // commit 747b8f2b0 for the production-side rationale.)
            Shortcode::Buttons(_)
            | Shortcode::Gallery(_)
            | Shortcode::Recent(_) | Shortcode::Form(_) => false,
            Shortcode::Hero(args) => args.overlay.iter().any(block_has_wikilink_image),
            Shortcode::Block(args) => args.body.iter().any(block_has_wikilink_image),
            Shortcode::Grid(args) => args
                .cells
                .iter()
                .any(|cell| cell.iter().any(block_has_wikilink_image)),
        }
    }

    // -----------------------------------------------------------------
    // Shortcode-body recursion
    // -----------------------------------------------------------------

    #[test]
    fn grid_cell_wikilink_embed_is_dispatched() {
        // A `:::grid` whose cell contains a lone wikilink embed paragraph.
        // The visitor must descend into Grid.cells and dispatch the embed,
        // replacing the paragraph in place. Before flip-core-C, the
        // wikilink Inline::Image would survive in the cell.
        use super::super::shortcode::{GridShortcode, Shortcode};

        let cell = vec![Block::Paragraph(vec![Inline::Image {
            src: Url::unresolved("photo.png"),
            alt: String::new(),
            title: None,
            is_wikilink: true,
            wikilink_pothole: None,
            size: None,
        }])];
        let mut doc =
            Document::from_blocks(vec![Block::Shortcode(Shortcode::Grid(GridShortcode {
                source: Default::default(),
                columns: 1,
                ratio: None,
                classes: String::new(),
                id: None,
                cells: vec![cell],
                width: None,
                scroll: false,
                collage: false,
                equal_rows: false,
                mid_columns: None,
                label: None,
            }))]);
        let snap = empty_snapshot();
        let graph = empty_graph();
        let _ = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        let has_wikilink_image = find_any_wikilink_image(&doc.blocks);
        assert!(
            !has_wikilink_image,
            "dispatch should descend into Grid cells and remove the wikilink image"
        );
    }

    #[test]
    fn hero_overlay_wikilink_embed_is_dispatched() {
        // A `:::hero` whose overlay contains a lone wikilink embed paragraph.
        // The visitor must descend into Hero.overlay and dispatch the embed.
        // Real-site fixtures rely on this — hero overlays carry markdown
        // that may include `![[...]]` references.
        use super::super::shortcode::{HeroShortcode, Shortcode};

        let overlay = vec![Block::Paragraph(vec![Inline::Image {
            src: Url::unresolved("overlay.png"),
            alt: String::new(),
            title: None,
            is_wikilink: true,
            wikilink_pothole: None,
            size: None,
        }])];
        let mut doc =
            Document::from_blocks(vec![Block::Shortcode(Shortcode::Hero(HeroShortcode {
                source: Default::default(),
                image: None,
                image_alt: String::new(),
                extra_images: Vec::new(),
                attrs: String::new(),
                classes: String::new(),
                overlay,
                overlay_text: String::new(),
                width: None,
                mobile: None,
                panel: None,
                fade: None,
                max_height: None,
                align: None,
                caption: Vec::new(),
                slide_captions: Vec::new(),
                header: None,
                from: None,
                dark: None,
            }))]);
        let snap = empty_snapshot();
        let graph = empty_graph();
        let _ = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        let has_wikilink_image = find_any_wikilink_image(&doc.blocks);
        assert!(
            !has_wikilink_image,
            "dispatch should descend into Hero overlay and remove the wikilink image"
        );
    }

    // --- parse → dispatch composition (video sizing truth table) ---------
    //
    // Each stage was unit-tested in isolation while the COMPOSITION broke:
    // the parser promoted `![[clip.mov|77%]]` to Block::Figure (width
    // bypasses the empty-alt guard) and this visitor only dispatches
    // Paragraph-shaped embeds, so the video synthesizer never ran. These
    // tests pin the full parse→dispatch pipe for every video sizing shape.

    fn parse_and_dispatch(md: &str, files: &[&str]) -> Vec<Block> {
        let mut doc = crate::ast::parse(md);
        let mut b = crate::content_graph::ContentGraphBuilder::new();
        for p in files {
            let slug = std::path::Path::new(p)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(p);
            b.add_file(p, slug);
        }
        let graph = b.build();
        let snap = empty_snapshot();
        let _ = dispatch_wikilink_embeds(&mut doc, &snap, &graph, "post.md");
        doc.blocks
    }

    /// Extract the raw HTML of the single Block::Other the dispatcher
    /// emitted, panicking with the actual shape otherwise.
    fn dispatched_html(blocks: &[Block]) -> &str {
        match blocks {
            [Block::Embed(embed)] => &embed.html,
            other => panic!("expected one dispatched Block::Embed, got {other:?}"),
        }
    }

    #[test]
    fn video_plain_dispatches_to_video_synth() {
        let blocks = parse_and_dispatch("![[clip.mov]]\n", &["clip.mov"]);
        let html = dispatched_html(&blocks);
        assert!(html.contains("<video"), "got: {html}");
        assert!(html.contains("clip.mp4"), "mov→mp4 swap missing: {html}");
    }

    #[test]
    fn video_percent_keeps_video_and_width() {
        let blocks = parse_and_dispatch("![[clip.mov|77%]]\n", &["clip.mov"]);
        let html = dispatched_html(&blocks);
        assert!(html.contains("<video"), "got: {html}");
        // A bare percent is the element's own width, so it rides inline
        // style — `<video width="77%">` was never valid HTML anyway.
        assert!(
            html.contains(r#"style="width:77%""#),
            "percent width dropped: {html}"
        );
        assert!(
            !html.contains("<img"),
            "video must not render as <img>: {html}"
        );
    }

    #[test]
    fn video_box_sizing_keeps_video_and_dims() {
        let blocks = parse_and_dispatch("![[clip.mov|640x360]]\n", &["clip.mov"]);
        let html = dispatched_html(&blocks);
        assert!(html.contains("<video"), "got: {html}");
        assert!(html.contains(r#"width="640px""#), "got: {html}");
        assert!(html.contains(r#"height="360px""#), "got: {html}");
        assert!(
            !html.contains("figcaption"),
            "sizing alias must not become a caption: {html}"
        );
    }

    #[test]
    fn image_percent_still_promotes_to_figure() {
        // Images keep the parse-time Figure promotion (dispatch skips the
        // already-promoted block; resolve_urls owns its src downstream).
        let blocks = parse_and_dispatch("![[pic.jpg|55%]]\n", &["pic.jpg"]);
        match &blocks[..] {
            [Block::Figure { width, .. }] => {
                assert_eq!(width.as_deref(), Some("55%"));
            }
            other => panic!("expected Figure for image percent, got {other:?}"),
        }
    }

    #[test]
    fn a_wiki_image_split_out_of_a_paragraph_has_its_pipe_text_as_caption() {
        let breaks = crate::ast::parser::ParseConfig { hard_line_breaks: true, ..Default::default() };
        let mut doc = crate::ast::parser::parse_with_config("text\n![[pic.webp|Words]]\nmore\n", &breaks);
        let mut b = crate::content_graph::ContentGraphBuilder::new();
        b.add_file("pic.webp", "pic");
        let _ = dispatch_wikilink_embeds(&mut doc, &empty_snapshot(), &b.build(), "post.md");
        match &doc.blocks[..] {
            [Block::Paragraph(_), Block::Figure { caption: Some(caption), .. }, Block::Paragraph(_)] => {
                assert!(matches!(&caption[..], [Inline::Text(t)] if t == "Words"), "{caption:?}");
            }
            other => panic!("expected paragraph, figure, paragraph; got {other:?}"),
        }
    }

    // --- mid-paragraph embeds (not the lone-embed shape) ------------------
    //
    // An embed followed or preceded by text in the same paragraph (a
    // caption joined by a soft break, or plain prose) disqualifies
    // `find_lone_wikilink_image`. Before `dispatch_inline_wikilink_embeds`
    // existed, that meant the embed never reached kind dispatch at all: it
    // stayed an `Inline::Image` and rendered through the generic image
    // synth path regardless of its real extension — a video or audio file
    // rendered as `<img src="clip.mp4">`.

    /// One paragraph, one non-whitespace `Inline::Other` (the dispatched
    /// embed HTML) — panics with the actual shape otherwise.
    fn dispatched_inline_html(blocks: &[Block]) -> &str {
        match blocks {
            [Block::Paragraph(inlines)] => inlines
                .iter()
                .find_map(|i| match i {
                    Inline::Embed(embed) => Some(embed.html.as_str()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no Inline::Embed in paragraph: {inlines:?}")),
            other => panic!("expected one Paragraph, got {other:?}"),
        }
    }

    #[test]
    fn video_followed_by_text_in_same_paragraph_still_renders_as_video() {
        // The exact shape from the bug report: an embed alone on its line,
        // then a caption on the next line joined by a soft break (no blank
        // line between them, so it's one paragraph).
        let blocks = parse_and_dispatch(
            "![[clip.mp4]]\nSome caption text on the next line.\n",
            &["clip.mp4"],
        );
        let html = dispatched_inline_html(&blocks);
        assert!(html.contains("<video"), "got: {html}");
        assert!(!html.contains("<img"), "must not fall back to <img>: {html}");
        match &blocks[..] {
            [Block::Paragraph(inlines)] => {
                let text: String = inlines
                    .iter()
                    .filter_map(|i| match i {
                        Inline::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                assert!(
                    text.contains("Some caption text on the next line."),
                    "caption text must survive alongside the video: {inlines:?}"
                );
            }
            other => panic!("expected one Paragraph, got {other:?}"),
        }
    }

    #[test]
    fn text_before_video_in_same_paragraph_still_renders_as_video() {
        let blocks = parse_and_dispatch(
            "Watch this clip:\n![[clip.mp4]]\n",
            &["clip.mp4"],
        );
        let html = dispatched_inline_html(&blocks);
        assert!(html.contains("<video"), "got: {html}");
        assert!(!html.contains("<img"), "must not fall back to <img>: {html}");
    }

    #[test]
    fn audio_followed_by_text_in_same_paragraph_still_renders_as_audio() {
        let blocks = parse_and_dispatch(
            "![[clip.mp3]]\nRecorded live.\n",
            &["clip.mp3"],
        );
        let html = dispatched_inline_html(&blocks);
        assert!(html.contains("<audio"), "got: {html}");
        assert!(!html.contains("<img"), "must not fall back to <img>: {html}");
    }

    #[test]
    fn text_before_audio_in_same_paragraph_still_renders_as_audio() {
        let blocks = parse_and_dispatch(
            "Listen:\n![[clip.mp3]]\n",
            &["clip.mp3"],
        );
        let html = dispatched_inline_html(&blocks);
        assert!(html.contains("<audio"), "got: {html}");
        assert!(!html.contains("<img"), "must not fall back to <img>: {html}");
    }

    #[test]
    fn captioned_video_mid_paragraph_does_not_nest_a_figure_in_the_paragraph() {
        // `align-right|My caption` gives the embed both a placement token
        // and caption text, which the lone-paragraph path wraps in a
        // block-level `<figure>` (`wrap_embed_with_caption`). Mid-paragraph,
        // splicing that `<figure>` in would nest a block element inside
        // `<p>` — invalid HTML a browser corrects by splitting the
        // paragraph. The dispatcher must leave this one as `Inline::Image`
        // rather than produce that.
        let blocks = parse_and_dispatch(
            "Watch this: ![[clip.mp4|align-right|My caption]] please.\n",
            &["clip.mp4"],
        );
        match &blocks[..] {
            [Block::Paragraph(inlines)] => {
                assert!(
                    inlines.iter().all(|i| !matches!(i, Inline::Embed(e) if e.html.contains("<figure"))),
                    "a <figure> must never be spliced into paragraph inlines: {inlines:?}"
                );
                assert!(
                    inlines.iter().any(|i| matches!(
                        i,
                        Inline::Image {
                            is_wikilink: true,
                            ..
                        }
                    )),
                    "the embed must survive as Inline::Image when its HTML can't be inlined: {inlines:?}"
                );
            }
            other => panic!("expected one Paragraph, got {other:?}"),
        }
    }

}
