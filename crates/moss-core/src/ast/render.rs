//! Render typed AST → HTML via [`RenderHooks`].
//!
//! Walks every variant; calls hooks at interceptable points. Debug-asserts
//! on `Url::Unresolved` reaching the renderer — a missing visitor is a bug.
//!
//! # Why the AST renders (not pulldown-cmark)
//!
//! moss has secondary consumers (page threading, the editor's
//! `scan_shortcodes`, `has_shortcode_recursive`, diagnostics) that cannot ride
//! on an event stream, and structural reshaping over events needs fragile
//! token-window pattern matching. The typed AST is the rendering source.

use super::document::{BlockMeta, Document};
use super::footnotes::{self, FootnoteCtx};
use super::hooks::{escape_attr, escape_text, HeadingMarks, ImageAttrs, RenderHooks};
use super::node::{Block, CalloutKind, ColumnAlignment, Embedded, Fold, Inline};
use super::url::Url;
use crate::i18n::passage::{render_text, Passage, PassageMarks};

/// Resolved (post-detection) per-column alignment used only for table HTML
/// emission. Distinct from [`ColumnAlignment`] (the source-faithful AST value):
/// this folds in numeric auto-detection and never carries a `None`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CellAlign {
    Left,
    Center,
    Right,
}

impl CellAlign {
    /// `class="…"` attribute fragment (with a leading space) for a cell of this
    /// alignment; empty for the default left alignment so unaligned tables emit
    /// exactly `<td>`.
    fn class_attr(self) -> &'static str {
        match self {
            CellAlign::Left => "",
            CellAlign::Center => " class=\"moss-col-center\"",
            CellAlign::Right => " class=\"moss-col-right\"",
        }
    }
}

/// Whether a single cell reads as a number for right-alignment: an optional
/// sign and currency mark, an ASCII digit run (with `,`/`.` group/decimal
/// separators), an optional percent, and an optional short unit tail (≤3
/// non-digit chars, e.g. `天`, `人`, `%`). Deliberately conservative so
/// CJK-mixed labels like `第1名` and ranges like `2020-2021` stay left.
fn cell_reads_as_number(s: &str) -> bool {
    let chars: Vec<char> = s.trim().chars().collect();
    if chars.is_empty() {
        return false;
    }
    let mut i = 0;
    if matches!(chars.get(i), Some('+' | '-')) {
        i += 1;
    }
    if matches!(chars.get(i), Some('¥' | '$' | '€' | '£')) {
        i += 1;
    }
    let mut saw_digit = false;
    while let Some(&c) = chars.get(i) {
        if c.is_ascii_digit() {
            saw_digit = true;
            i += 1;
        } else if c == ',' || c == '.' {
            i += 1;
        } else {
            break;
        }
    }
    if !saw_digit {
        return false;
    }
    if matches!(chars.get(i), Some('%' | '‰')) {
        i += 1;
    }
    let tail: String = chars[i..].iter().collect();
    let tail = tail.trim();
    tail.is_empty() || (tail.chars().count() <= 3 && !tail.chars().any(|c| c.is_ascii_digit()))
}

/// Whether body-column `col` is numeric: ≥1 non-empty cell and ≥80% of the
/// non-empty cells read as numbers. The header is intentionally excluded (a
/// numeric header label like `2024` should not flip an otherwise-text column).
fn column_reads_as_numeric(rows: &[Vec<Vec<Inline>>], col: usize) -> bool {
    let mut non_empty = 0usize;
    let mut numeric = 0usize;
    for row in rows {
        let Some(cell) = row.get(col) else { continue };
        let text = crate::ast::plain_text::inlines_to_plain_text(cell);
        if text.trim().is_empty() {
            continue;
        }
        non_empty += 1;
        if cell_reads_as_number(&text) {
            numeric += 1;
        }
    }
    non_empty > 0 && numeric * 5 >= non_empty * 4
}

/// Resolve effective per-column alignment. Author GFM alignment always wins;
/// an unaligned column right-aligns iff its body reads as numeric. Length
/// equals `header.len()`; cells beyond it fall back to left in emission.
fn resolve_column_alignment(
    header: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    alignments: &[ColumnAlignment],
) -> Vec<CellAlign> {
    (0..header.len())
        .map(
            |col| match alignments.get(col).copied().unwrap_or(ColumnAlignment::None) {
                ColumnAlignment::Left => CellAlign::Left,
                ColumnAlignment::Center => CellAlign::Center,
                ColumnAlignment::Right => CellAlign::Right,
                ColumnAlignment::None => {
                    if column_reads_as_numeric(rows, col) {
                        CellAlign::Right
                    } else {
                        CellAlign::Left
                    }
                }
            },
        )
        .collect()
}

/// Render a [`Document`] to an HTML string using the given hooks.
///
/// # Panics (debug only)
///
/// If any URL is still `Url::Unresolved` when the renderer reaches it.
/// `visit_urls_mut` must run before this function. In release builds the
/// raw unresolved string is emitted as-is to avoid crashing on a bug.
pub fn render_document<H: RenderHooks>(doc: &Document, hooks: &H) -> String {
    let mut out = String::new();
    // Walk blocks + meta in lockstep. Invariant: block_meta.len() ==
    // blocks.len() (asserted in debug, defensive in release).
    debug_assert_eq!(
        doc.blocks.len(),
        doc.block_meta.len(),
        "Document invariant: blocks.len() == block_meta.len()"
    );
    let mut fnotes = FootnoteCtx::for_document(&doc.blocks);
    for (i, block) in doc.blocks.iter().enumerate() {
        let meta = doc.block_meta.get(i).cloned().unwrap_or_default();
        render_located_block(hooks, &mut out, block, &meta, &doc.source_files, &mut fnotes);
    }
    footnotes::render_section(hooks, &mut out, &doc.blocks, &mut fnotes);
    out
}

/// Render ONE top-level block with its [`BlockMeta`] — the body of
/// [`render_document`]'s loop, exposed.
///
/// A host that serializes a document one top-level block at a time (so it can
/// record where each block's output begins and ends, instead of scanning the
/// finished string for structure later — see moss-build's `BodyPlan`)
/// must go through this rather than [`render_blocks`]: the latter has
/// no meta vec and would silently drop every `data-source-line` annotation.
///
/// Takes the caller's [`FootnoteCtx`] (built once via `FootnoteCtx::
/// for_document`, same as [`render_document`]) rather than owning one, so
/// footnote numbering/hoisting stays document-wide even when the caller
/// walks blocks one at a time instead of via `render_document`'s loop.
///
/// Concatenating this over `doc.blocks`/`doc.block_meta` in lockstep, sharing
/// one `FootnoteCtx` across the walk, is byte-identical to [`render_document`]
/// by construction.
pub fn render_block_with_meta<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    block: &Block,
    meta: &BlockMeta,
    files: &[String],
    fnotes: &mut FootnoteCtx,
) {
    render_located_block(hooks, out, block, meta, files, fnotes);
}

/// A plugin block's element around its body. Without an element the body
/// renders by itself, which is what a reader without the plugin gets.
pub fn render_plugin_block<H: RenderHooks + ?Sized>(hooks: &H, out: &mut String, args: &super::shortcode::BlockShortcode) {
    let open = args.open_tag();
    out.push_str(open.as_deref().unwrap_or_default());
    render_blocks(hooks, out, &args.body);
    if let (Some(_), Some(element)) = (open, &args.element) {
        out.push_str(&format!("</{element}>"));
    }
}

/// Render a sequence of blocks to HTML. Used by shortcode-body renderers —
/// grid cells and, via moss-build's `render_hero_html_typed`,
/// the hero overlay — to render a `Vec<Block>` that didn't come from a full
/// `Document`. [`render_document`] does NOT call this: it walks its blocks
/// and meta in lockstep, calling `render_block` directly.
///
/// **Not table cells.** A `Block::Table` holds `Vec<Vec<Vec<Inline>>>` — its
/// cells are inlines, rendered by `render_inlines` inside the table arm, so
/// they never reach any block-level entry point. Listing them here would
/// describe a caller that cannot exist.
///
/// **Source-line caveat:** this entry point has no per-block meta vec, so
/// every block renders without `data-source-line`. Callers that need
/// source-line annotations must walk meta-block pairs themselves (see
/// [`render_document`]). Today only [`render_document`] consumes meta;
/// nested-block walks (list items, callout bodies, blockquotes) are
/// also meta-free — `data-source-line` is a top-level-block-only
/// concern.
///
/// `H: ?Sized` so the function can be called with `&dyn RenderHooks` or
/// with `self: &Self` from inside a trait default method (where `Self`
/// is not statically `Sized`). The hook surface is a thin dispatch
/// boundary; monomorphization across all concrete impls is not required.
/// **Footnote caveat:** this entry point carries no [`FootnoteIndex`], so a
/// marker inside `blocks` renders as its literal `[^label]` source and a
/// definition renders in place. That is the honest shape for the callers
/// this function has — shortcode bodies, which are their own little
/// documents with no endnote section of their own. Nested walks INSIDE a
/// document use `render_blocks_with`.
pub fn render_blocks<H: RenderHooks + ?Sized>(hooks: &H, out: &mut String, blocks: &[Block]) {
    render_blocks_with(hooks, out, blocks, &mut FootnoteCtx::default());
}

/// [`render_blocks`] for a fragment whose blocks have positions (`metas`
/// parallel to `blocks`; a missing entry renders unannotated), so a hero
/// overlay or grid cell keeps its `data-source-line`s.
pub fn render_blocks_with_meta<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    blocks: &[Block],
    metas: &[BlockMeta],
) {
    let _scope = hooks.passages().map(|marks| marks.inside());
    let mut fnotes = FootnoteCtx::default();
    for (i, block) in blocks.iter().enumerate() {
        let meta = metas.get(i).cloned().unwrap_or_default();
        render_located_block(hooks, out, block, &meta, &[], &mut fnotes);
    }
}

/// The in-document nested-block walk: same as [`render_blocks`] but keeps
/// the caller's footnote state, so a marker inside a blockquote, callout,
/// multi-paragraph list item or link card is numbered like any other.
pub(super) fn render_blocks_with<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    blocks: &[Block],
    fnotes: &mut FootnoteCtx,
) {
    let _scope = hooks.passages().map(|marks| marks.inside());
    let mut mark: Option<&Block> = None;
    let mut id: Option<&str> = None;
    for block in blocks {
        match block {
            Block::SourceMark { .. } => { mark = Some(block); continue }
            Block::BlockId(named) => { id = id.or(Some(named)); continue }
            _ => {}
        }
        let start = out.len();
        // Nested blocks render without source-line annotations (the
        // legacy transform_events emitted `data-source-line` on the
        // outer `<ul>`/`<ol>`/`<blockquote>` and inner `<li>` only —
        // top-level + list-item depth. We omit the `<li>` annotation
        // for now; the iframe-bridge consumer picks the outer wrapper
        // when no inner annotation exists.
        render_block(hooks, out, block, &BlockMeta::default(), fnotes);
        if let Some(Block::SourceMark { file, host, line, end }) = mark.take() {
            let mut attrs = format!(r#" data-source-line="{line}""#);
            if end > line {
                attrs.push_str(&format!(r#" data-source-end="{end}""#));
            }
            attrs.push_str(&file_attrs(file, *host));
            insert_on_first_tag(out, start, &attrs);
        }
        if let Some(id) = id.take() {
            push_id_attr(out, start, id);
        }
    }
}

/// The inlines of a block list that is one bare paragraph: a tight list item or
/// definition, which renders without a `<p>`.
pub(super) fn tight_inlines(blocks: &[Block]) -> Option<&[Inline]> {
    match super::node::without_marks(blocks).as_slice() {
        [Block::Paragraph(inlines)] => Some(inlines),
        _ => None,
    }
}

/// A block that carries its source position, with its last line added.
fn render_located_block<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    block: &Block,
    meta: &BlockMeta,
    files: &[String],
    fnotes: &mut FootnoteCtx,
) {
    let start = out.len();
    render_block(hooks, out, block, meta, fnotes);
    push_source_end_attr(out, start, meta);
    push_source_file_attr(out, start, meta, files);
    if let Some(id) = &meta.id {
        push_id_attr(out, start, id);
    }
}

/// Name the first element the block emitted with its block id.
fn push_id_attr(out: &mut String, start: usize, id: &str) {
    insert_on_first_tag(out, start, &format!(r#" id="{}""#, escape_attr(id)));
}

/// Name the file a block was written in, and the page line of the embed that
/// brought it in, on the first element the block emitted: its `data-source-line`
/// counts that file's lines, and a typed embed's outer element carries its own
/// file. A block written in the page itself gets nothing.
fn push_source_file_attr(out: &mut String, start: usize, meta: &BlockMeta, files: &[String]) {
    let Some(file) = files.get(meta.source_file as usize).filter(|f| meta.source_file != 0 && !f.is_empty()) else { return };
    insert_on_first_tag(out, start, &file_attrs(file, meta.source_host));
}

/// ` data-source-file` and, when the embed's page line is known, ` data-source-host`.
fn file_attrs(file: &str, host: u32) -> String {
    let mut attrs = format!(r#" data-source-file="{}""#, crate::media::html_escape_attr(file));
    if host > 0 {
        attrs.push_str(&format!(r#" data-source-host="{host}""#));
    }
    attrs
}

/// Put `attrs` on the first element `out` holds from byte `start` on.
fn insert_on_first_tag(out: &mut String, start: usize, attrs: &str) {
    let Some(block) = out.get(start..) else { return };
    let bytes = block.as_bytes();
    let Some(tag) = (0..bytes.len().saturating_sub(1)).find(|&i| bytes[i] == b'<' && bytes[i + 1].is_ascii_alphabetic()) else { return };
    let name = bytes[tag + 1..].iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'-').count();
    out.insert_str(start + tag + 1 + name, attrs);
}

/// Add ` data-source-end="M"` beside the `data-source-line="N"` the block
/// just emitted, when the block spans more than its first line. One place
/// for every arm, the hook-rendered headings, diagrams and shortcodes
/// included; a block whose output carries no line of its own gets nothing.
fn push_source_end_attr(out: &mut String, start: usize, meta: &BlockMeta) {
    let (Some(first), Some(last)) = (meta.source_line, meta.source_end_line) else { return };
    if last <= first {
        return;
    }
    let line_attr = format!(r#" data-source-line="{first}""#);
    let Some(at) = out.get(start..).and_then(|block| block.find(&line_attr)) else { return };
    out.insert_str(start + at + line_attr.len(), &format!(r#" data-source-end="{last}""#));
}

fn render_block<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    block: &Block,
    meta: &BlockMeta,
    fnotes: &mut FootnoteCtx,
) {
    match block {
        Block::Heading {
            level,
            children,
            id,
            legacy_id,
            contents_end,
            contents_label,
            numbered_from,
            named_id,
        } => {
            let mut content = String::new();
            render_inlines(hooks, &mut content, children, fnotes, None);
            let marks = HeadingMarks { id: id.as_deref(), legacy_id: legacy_id.as_deref(), contents_end: *contents_end, contents_label: contents_label.as_deref(), named: *named_id && numbered_from.is_none() };
            hooks.render_heading(out, *level, marks, meta.source_line, &content);
            out.push('\n');
        }
        Block::Paragraph(children) => {
            let passage = classify_passage(hooks, children);
            out.push_str("<p");
            if let Some(class) = hooks.paragraph_class(children) {
                out.push_str(" class=\"");
                out.push_str(class);
                out.push('"');
            }
            out.push_str(&passage.attrs);
            let sized = super::picture_row::sized_pictures(children);
            if sized { out.push_str(r#" data-pictures="sized""#); }
            push_source_line_attr(out, meta.source_line);
            out.push('>');
            if sized { super::picture_row::render_row(hooks, out, children, fnotes) } else { render_passage_inlines(hooks, out, children, fnotes, passage.preserve_han) }
            out.push_str("</p>\n");
        }
        Block::Callout {
            unknown_kind: _,
            group,
            kind,
            fold,
            title, heading,
            children,
        } => {
            // Byte shape that production HTML assumes —
            // `<div class="moss-callout callout" data-type="{slug}"> /
            //   <div class="callout-title">{title}</div> /
            //   <div class="callout-content">…</div>
            // </div>`. `data-fold` marks Obsidian foldable callouts; it is
            // absent on non-foldable ones.
            //
            // `data-source-line` is injected when meta carries it; the
            // iframe bridge accepts the attr on any wrapper element.
            // A folded callout is a native <details> (keyboard and
            // screen-reader behaviour for free); the title is its <summary>.
            let (wrapper, title_tag) = if fold.is_some() {
                ("details", "summary")
            } else {
                ("div", "div")
            };
            out.push_str("<");
            out.push_str(wrapper);
            out.push_str(r#" class="moss-callout callout" data-type=""#);
            out.push_str(kind.as_slug());
            out.push_str(r#"""#);
            if let (Some(name), true) = (group, fold.is_some()) {
                out.push_str(r#" name=""#);
                out.push_str(&escape_text(name));
                out.push_str(r#"""#);
            }
            push_source_line_attr(out, meta.source_line);
            if let Some(fold_state) = fold {
                let fold_attr = match fold_state {
                    Fold::Open => "open",
                    Fold::Closed => "closed",
                };
                out.push_str(r#" data-fold=""#);
                out.push_str(fold_attr);
                out.push_str(r#"""#);
                if *fold_state == Fold::Open {
                    out.push_str(" open");
                }
            }
            out.push_str(">\n");
            // Title slot: prefer the parser-extracted title; fall back
            // to the kind's capitalized default.
            let authored = title.as_deref().map(str::trim).filter(|t| !t.is_empty());
            // A title-less, unfolded abstract is a lede: "Abstract" over it
            // says nothing. Every other kind's label carries its meaning,
            // and a folded callout needs its <summary>.
            let lede = authored.is_none() && heading.is_none() && fold.is_none() && *kind == CalloutKind::Abstract;
            if !lede {
                let display_title = authored
                    .map(escape_text)
                    .unwrap_or_else(|| kind.default_title().to_string());
                out.push_str(r#"  <"#);
                out.push_str(title_tag);
                out.push_str(r#" class="callout-title">"#);
                if let Some(h) = heading { hooks.render_heading(out, h.level, HeadingMarks { id: h.id.as_deref(), legacy_id: h.legacy_id.as_deref(), contents_end: false, contents_label: None, named: false }, None, &display_title) } else { out.push_str(&display_title) }
                out.push_str("</");
                out.push_str(title_tag);
                out.push_str(">\n");
            }
            // The box itself always survives: its title is text the AUTHOR
            // typed, and hoisting a footnote definition moves the note — it
            // must not delete the prose around it. What goes is the empty
            // content div a hoist leaves behind.
            let body = render_children_to_string(hooks, children, fnotes);
            if !hoist_emptied(children, &body) {
                out.push_str(r#"  <div class="callout-content">"#);
                out.push('\n');
                out.push_str(&body);
                out.push_str("</div>\n");
            }
            out.push_str("</");
            out.push_str(wrapper);
            out.push_str(">\n");
        }
        Block::List {
            ordered,
            start,
            items,
            item_source_lines,
        } => {
            // Parallel-vec invariant: when the parser populated per-item
            // source lines, the vector must align 1:1 with `items` so the
            // `idx`-keyed lookup at `item_source_lines.get(idx)` is
            // well-defined. Empty (default) means "parser ran without
            // `emit_source_lines`" — that's the legitimate skip case.
            // Mirrors the document-level `blocks.len() == block_meta.len()`
            // invariant asserted at the top of `render_document`.
            debug_assert!(
                item_source_lines.is_empty() || item_source_lines.len() == items.len(),
                "Block::List invariant: item_source_lines.len() ({}) must equal items.len() ({}) when populated",
                item_source_lines.len(),
                items.len()
            );
            // Items render into a buffer first so an item the hoist emptied
            // can be dropped — and, if that was the only item, so can the
            // list. The render still happens exactly once, in order, so the
            // `FootnoteCtx` side effects (hoist decisions, marker ids,
            // back-link counts) are identical either way.
            let mut body = String::new();
            let mut kept = 0usize;
            for (idx, item_blocks) in items.iter().enumerate() {
                let (li_id, item_blocks) = match item_blocks.split_first() {
                    Some((Block::BlockId(id), rest)) => (Some(id), rest),
                    _ => (None, item_blocks.as_slice()),
                };
                let mut item = String::new();
                // Single-paragraph items render their inline content inline
                // (no extra <p>). Mirrors pulldown-cmark's "tight list" output.
                let inline_body = tight_inlines(item_blocks);
                let passage = inline_body.map_or_else(Passage::default, |inlines| classify_passage(hooks, inlines));
                if let Some(inlines) = inline_body {
                    render_passage_inlines(hooks, &mut item, inlines, fnotes, passage.preserve_han);
                } else {
                    render_blocks_with(hooks, &mut item, item_blocks, fnotes);
                }
                if hoist_emptied(item_blocks, &item) {
                    continue;
                }
                // The non-tight `<li>\n…</li>` shape is restored only AFTER the
                // emptiness test, so the buffer under test is purely child
                // output. Prefixing first made every non-tight item look
                // non-empty, which forced `hoist_emptied` to `.trim()` — and
                // that trim deleted whitespace the author typed.
                if inline_body.is_none() {
                    item.insert(0, '\n');
                }
                kept += 1;
                // Per-`<li>` source line — populated only when the parser
                // ran with `emit_source_lines: true` (otherwise
                // `item_source_lines` is empty). Mirrors the legacy
                // transform_events shape (commit f91aca8fa, 2026-04-01) that
                // emitted `data-source-line` on `<li>` for proportional
                // scroll-sync interpolation between editor and preview.
                body.push_str("<li");
                if let Some(id) = li_id {
                    body.push_str(&format!(r#" id="{}""#, escape_attr(id)));
                }
                body.push_str(&passage.attrs);
                let item_line = item_source_lines.get(idx).copied().flatten();
                push_source_line_attr(&mut body, item_line);
                if let Some(Block::SourceMark { file, host, .. }) = item_blocks.first() {
                    body.push_str(&file_attrs(file, *host));
                }
                body.push('>');
                body.push_str(&item);
                body.push_str("</li>\n");
            }
            if items.is_empty() || kept > 0 {
                if *ordered {
                    out.push_str("<ol");
                    // Emit `start="N"` when the parser captured an explicit
                    // non-default start number (`3. foo` → `Some(3)`).
                    // `None` for the default `1. foo` case keeps the
                    // shorter `<ol>` shape. Attribute order mirrors other
                    // typed-AST blocks: existing tag attrs first, then
                    // `data-source-line`.
                    if let Some(n) = start {
                        out.push_str(" start=\"");
                        out.push_str(&n.to_string());
                        out.push('"');
                    }
                    push_source_line_attr(out, meta.source_line);
                    out.push_str(">\n");
                } else {
                    out.push_str("<ul");
                    push_source_line_attr(out, meta.source_line);
                    out.push_str(">\n");
                }
                out.push_str(&body);
                if *ordered {
                    out.push_str("</ol>\n");
                } else {
                    out.push_str("</ul>\n");
                }
            }
        }
        Block::CodeBlock { lang, value } => {
            if let Some(info) = lang.as_deref().filter(|l| super::visit::is_diagram_lang(l)) {
                let mut code = String::new();
                push_code_block(&mut code, lang.as_deref(), value, meta.source_line);
                hooks.render_diagram(out, info, value, meta.source_line, &code);
            } else {
                push_code_block(out, lang.as_deref(), value, meta.source_line);
            }
        }
        Block::Table {
            header,
            rows,
            alignments,
            header_source_line,
            row_source_lines,
        } => {
            // Parallel-vec invariant: when the parser populated per-row
            // source lines, the vector must align 1:1 with `rows`.
            // Empty (default) means "parser ran without
            // `emit_source_lines`" — that's the legitimate skip case.
            // Mirrors the `Block::List` and document-level invariants.
            debug_assert!(
                row_source_lines.is_empty() || row_source_lines.len() == rows.len(),
                "Block::Table invariant: row_source_lines.len() ({}) must equal rows.len() ({}) when populated",
                row_source_lines.len(),
                rows.len()
            );
            // Per-column alignment: author GFM `|--:|` wins; otherwise numeric
            // columns auto-right-align (so figure columns stop reading ragged).
            let col_align = resolve_column_alignment(header, rows, alignments);
            let cell_class = |col: usize| -> &'static str {
                col_align.get(col).copied().map_or("", CellAlign::class_attr)
            };
            // Accessible horizontal-scroll wrapper: keeps the `<table>`
            // semantically intact (unlike a `display:block` table), and
            // `tabindex` makes an overflowing table keyboard-scrollable.
            out.push_str("<div class=\"moss-table-scroll\" tabindex=\"0\">\n");
            out.push_str("<table");
            push_source_line_attr(out, meta.source_line);
            out.push_str(">\n");
            // A header whose cells are all blank (`| | |` over `|---|---|`) is
            // a rule, not a heading: its `<thead>` border doubles the table's
            // top border, so the row is left out and the body stands alone.
            let blank_header = header.iter().all(|cell| {
                cell.iter()
                    .all(|inline| matches!(inline, Inline::Text(t) if t.trim().is_empty()))
            });
            if !blank_header {
                out.push_str("<thead>\n<tr");
                // Header `<tr>` source line. Same f91aca8fa shape — annotated
                // when the parser tracked lines, omitted otherwise.
                push_source_line_attr(out, *header_source_line);
                out.push('>');
                for (col, cell) in header.iter().enumerate() {
                    out.push_str("<th");
                    out.push_str(cell_class(col));
                    out.push('>');
                    render_inlines(hooks, out, cell, fnotes, None);
                    out.push_str("</th>");
                }
                out.push_str("</tr>\n</thead>\n");
            }
            if !rows.is_empty() {
                out.push_str("<tbody>\n");
                for (idx, row) in rows.iter().enumerate() {
                    out.push_str("<tr");
                    let row_line = row_source_lines.get(idx).copied().flatten();
                    push_source_line_attr(out, row_line);
                    out.push('>');
                    for (col, cell) in row.iter().enumerate() {
                        out.push_str("<td");
                        out.push_str(cell_class(col));
                        out.push('>');
                        render_inlines(hooks, out, cell, fnotes, None);
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody>\n");
            }
            out.push_str("</table>\n");
            out.push_str("</div>\n");
        }
        Block::BlockQuote(children) => {
            let body = render_children_to_string(hooks, children, fnotes);
            if !hoist_emptied(children, &body) {
                out.push_str("<blockquote");
                if let Some(source) = super::quote_source::prose_quote_source(children) {
                    out.push_str(" cite=\"");
                    out.push_str(&escape_attr(&source.href));
                    out.push('"');
                }
                push_source_line_attr(out, meta.source_line);
                out.push_str(">\n");
                out.push_str(&body);
                out.push_str("</blockquote>\n");
            }
        }
        Block::DefinitionList(children) => {
            out.push_str("<dl");
            push_source_line_attr(out, meta.source_line);
            out.push_str(">\n");
            render_blocks_with(hooks, out, children, fnotes);
            out.push_str("</dl>\n");
        }
        Block::DefinitionTitle(children) => {
            out.push_str("<dt>");
            render_inlines(hooks, out, children, fnotes, None);
            out.push_str("</dt>\n");
        }
        Block::DefinitionDefinition(children) => {
            out.push_str("<dd>");
            if let Some(inlines) = tight_inlines(children) {
                render_inlines(hooks, out, inlines, fnotes, None);
            } else {
                out.push('\n');
                render_blocks_with(hooks, out, children, fnotes);
            }
            out.push_str("</dd>\n");
        }
        Block::Shortcode(sc) => {
            hooks.render_shortcode(out, sc, meta.source_line);
            out.push('\n');
        }
        Block::SourceMark { .. } | Block::BlockId(_) => {}
        Block::ThematicBreak => {
            out.push_str("<hr");
            push_source_line_attr(out, meta.source_line);
            out.push_str(" />\n");
        }
        Block::Figure {
            image,
            caption,
            width,
            align,
            class_names,
            display,
            italic_caption: _,
            link,
        } => {
            // Image-only paragraphs promoted at parse time become
            // Block::Figure: a `<figure class="moss-image">` wrap around the
            // image hook's output, optionally followed by
            // `<figcaption>{caption}</figcaption>`.
            //
            // The inner image renders via `hooks.render_image` (the same
            // path as Inline::Image, `ImageContext::MarkdownInline`, giving
            // the bare `<picture><img></picture>` shape). The structural
            // `<figure>` wrapper is the Figure renderer's responsibility.
            //
            // `caption: None` means "no figcaption" (the empty-alt case); an
            // empty caption Vec is treated the same, since `Some(vec![])`
            // would otherwise emit `<figcaption></figcaption>`.
            //
            // Figure-level display params (`width`, `align`, `class_names`,
            // `display`) are populated only by parameterized wikilink
            // embeds. The class list / `data-width=` byte shape matches
            // `render::image::wrap_in_figure_full` so an embed-sourced figure
            // and a CommonMark `![](url)` figure with the same params are
            // byte-identical. For the CommonMark path these are all defaults:
            // `class="moss-image"` with no `data-width=`.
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
            out.push_str(r#"<figure class=""#);
            out.push_str(&escape_attr(&class_value));
            out.push('"');
            let pixels = if let Inline::Image { size: Some(crate::media::PictureSize::Pixels(px)), .. } = image { Some(*px) } else { None };
            if let Some(w) = width {
                if w.ends_with('%') {
                    // Content-relative percent → inline style on the figure.
                    // The figure has never carried `style=` (display words live on
                    // the inner <img>), so there is no collision; the centering
                    // CSS keys off the same shape.
                    out.push_str(r#" style="width:"#);
                    out.push_str(&escape_attr(w));
                    out.push('"');
                } else {
                    // Named token → data-width contract (unchanged).
                    out.push_str(r#" data-width=""#);
                    out.push_str(&escape_attr(w));
                    out.push('"');
                }
            } else if let Some(px) = pixels {
                // The figure is as wide as its sized picture, so the caption wraps to it.
                out.push_str(&format!(r#" style="width:{}px""#, px.width));
            }
            push_source_line_attr(out, meta.source_line);
            out.push('>');
            // A shown caption already names the image for a screen reader, so
            // an alt that is empty or only repeats it would be announced
            // twice; it goes out as `alt=""`. An alt that differs from the
            // caption (the description written in the brackets, the caption
            // on an italic line below) is the author's and is kept.
            // Render the inner image. Pattern-match the constrained shape;
            // any other inline falls back to the standard inline path so
            // the renderer never panics on a malformed Figure.
            let mut img_html = String::new();
            let img_out = &mut img_html;
            match image {
                Inline::Image {
                    src, alt, title, wikilink_pothole, ..
                } => match src {
                    Url::Resolved(r) => {
                        let dark = crate::media::dark_twin(wikilink_pothole.as_deref());
                        let repeats_caption = caption.as_ref().is_some_and(|c| {
                            !c.is_empty()
                                && (alt.trim().is_empty()
                                    || super::plain_text::inlines_to_plain_text(c).trim()
                                        == alt.trim())
                        });
                        let alt = if repeats_caption { "" } else { alt.as_str() };
                        hooks.render_image(
                            img_out,
                            r,
                            alt,
                            ImageAttrs { title: title.as_deref(), display: *display, width: width.as_deref(), pixels, dark: dark.as_deref(), ..Default::default() },
                        );
                    }
                    Url::Unresolved(s) => {
                        debug_assert!(
                                false,
                                "Url::Unresolved({s:?}) reached Block::Figure renderer — visit_urls_mut missing or buggy"
                            );
                        img_out.push_str(r#"<img src=""#);
                        img_out.push_str(&escape_attr(s));
                        img_out.push_str(r#"" alt=""#);
                        img_out.push_str(&escape_attr(alt));
                        img_out.push_str(r#"" />"#);
                    }
                },
                _ => {
                    // Defensive: a non-Image inline in a Figure violates
                    // the parser-enforced shape, but the renderer must
                    // still emit something rather than crash.
                    render_inline(hooks, img_out, image, fnotes, None);
                }
            }
            // A linked picture: the link holds the image, never the caption.
            match link {
                Some(Url::Resolved(r)) => hooks.render_link(out, r, false, &img_html),
                Some(Url::Unresolved(s)) => {
                    debug_assert!(false, "Url::Unresolved({s:?}) reached a Block::Figure link — visit_urls_mut missing or buggy");
                    out.push_str(&img_html);
                }
                None => out.push_str(&img_html),
            }
            if let Some(cap_inlines) = caption {
                if !cap_inlines.is_empty() {
                    out.push_str("<figcaption>");
                    render_inlines(hooks, out, cap_inlines, fnotes, None);
                    out.push_str("</figcaption>");
                }
            }
            out.push_str("</figure>\n");
        }
        Block::LinkCard { url, children } => {
            // The compound-link grid-cell shape.
            // External URLs render as a link-preview wrapper; internal URLs
            // render as `data-kind="link"` grid-card. The wrapping
            // `<div class="moss-grid">` chrome lives in the Grid render
            // arm in hooks.rs; LinkCard is the per-cell shape.
            let body = render_children_to_string(hooks, children, fnotes);
            if hoist_emptied(children, &body) {
                return;
            }
            let resolved = match url {
                Url::Resolved(r) => r,
                Url::Unresolved(s) => {
                    debug_assert!(
                        false,
                        "Url::Unresolved({s:?}) reached Block::LinkCard renderer — visit_urls_mut missing or buggy"
                    );
                    out.push_str(r#"<a href=""#);
                    out.push_str(&escape_attr(s));
                    out.push_str(r#"" class="moss-grid-card" data-kind="link">"#);
                    out.push_str(&body);
                    out.push_str("</a>");
                    return;
                }
            };
            let is_external = resolved.kind.opens_new_tab();
            if is_external {
                // The owner's "one card kind" decision: an external whole-
                // cell link becomes a `.moss-card`, same as an internal
                // page card, never the retired `.moss-grid-card.link-preview`
                // shape. `moss-build`'s `grid_cells::render_external_card`
                // overrides this with cache/pipeline access for any page
                // that runs the ordinary body-plan pass; this pure render
                // is what a plan-less page gets instead. See
                // `super::link_card`'s doc comment.
                out.push_str(&super::link_card::render_external_link_card(resolved, children));
            } else {
                out.push_str(r#"<a href=""#);
                out.push_str(&escape_attr(&resolved.href));
                out.push_str(r#"" class="moss-grid-card" data-kind="link">"#);
                out.push_str(&body);
                out.push_str("</a>");
            }
        }
        Block::FootnoteDefinition { label, children } => {
            // The first definition of a label is hoisted into the endnote
            // section, so it emits nothing here. Identity-decided, so
            // skipping this subtree leaves no counter stale for a nested
            // definition inside it.
            if footnotes::is_hoisted(label, children, fnotes) {
                return;
            }
            render_blocks_with(hooks, out, children, fnotes);
        }
        Block::Other(html) | Block::Embed(Embedded { html, .. }) => {
            if let Some(marks) = hooks.passages() {
                marks.raw_html(html);
            }
            out.push_str(html);
        }
    }
}

/// Render a container's children into their own buffer.
///
/// The buffer is what lets a container ask "did my children produce
/// anything?" before it commits to a wrapper element. Rendering still
/// happens exactly once and in document order, so the [`FootnoteCtx`]
/// side effects — hoist decisions, marker ids, back-link counts — are
/// byte-for-byte what they were when the children rendered straight into
/// `out`.
fn render_children_to_string<H: RenderHooks + ?Sized>(
    hooks: &H,
    children: &[Block],
    fnotes: &mut FootnoteCtx,
) -> String {
    let mut buf = String::new();
    render_blocks_with(hooks, &mut buf, children, fnotes);
    buf
}

/// True when a container HAD children and they all rendered to nothing —
/// which today means the only thing inside it was a footnote definition, and
/// `footnotes::render_section` hoisted that to the end of the page.
///
/// The `!children.is_empty()` half is the whole guard: a container the AUTHOR
/// left empty (`- one\n-\n- two`, a bare `>`) still renders, because pruning
/// is about the hoist moving content out from under a wrapper, not about
/// tidying up the author's markup. Without it, `- one\n-\n- two` would drop
/// from three bullets to two.
///
/// The test is EXACT emptiness, never `.trim()`: `str::trim` strips every
/// `char::is_whitespace`, so an item holding only U+00A0 or U+3000 (the
/// full-width space CJK authors type to indent) read as residue and was
/// deleted. Callers must hand this child output and nothing else — the list
/// arm adds its `'\n'` prefix only after this returns.
fn hoist_emptied(children: &[Block], rendered: &str) -> bool {
    !children.is_empty() && rendered.is_empty()
}

pub(super) fn classify_passage<'a, H: RenderHooks + ?Sized>(hooks: &'a H, inlines: &[Inline]) -> Passage<'a> {
    hooks.passages().map_or_else(Passage::default, |marks| marks.classify(&super::plain_text::passage_text(inlines)))
}

/// Append ` data-source-line="N"` to `out` when `source_line` is `Some`.
/// No-op otherwise.
///
/// Used at every top-level block's opening tag arm so the desktop editor's
/// `cm-scroll-sync`, through moss-build's iframe bridge, can locate
/// the DOM element that corresponds to a given editor source line.
///
/// Matches the legacy `transform_events` emit byte shape — leading space,
/// double-quoted attribute value, decimal integer — verified against
/// moss-build's `ship.rs::apply_strip_removes_data_source_line`
/// which scrubs this exact pattern from the ship-stage output.
fn push_source_line_attr(out: &mut String, source_line: Option<usize>) {
    if let Some(n) = source_line {
        use std::fmt::Write as _;
        // unwrap_or: writing into a String never fails, but the API
        // returns Result. Keep this honest.
        let _ = write!(out, r#" data-source-line="{}""#, n);
    }
}

/// Render a run of inline markdown on its own, outside any document: a hero
/// caption. Footnote markers in it are not numbered, because a caption has no
/// endnote section of its own.
pub fn render_inlines_html<H: RenderHooks + ?Sized>(hooks: &H, inlines: &[Inline]) -> String {
    let mut out = String::new();
    render_inlines(hooks, &mut out, inlines, &mut FootnoteCtx::default(), None);
    out
}

pub(super) fn render_passage_inlines<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    inlines: &[Inline],
    fnotes: &mut FootnoteCtx,
    preserve_han: Option<&PassageMarks>,
) {
    let _scope = preserve_han.map(PassageMarks::inside);
    render_inlines(hooks, out, inlines, fnotes, preserve_han);
}

fn render_inlines<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    inlines: &[Inline],
    fnotes: &mut FootnoteCtx,
    preserve_han: Option<&PassageMarks>,
) {
    for inline in inlines {
        render_inline(hooks, out, inline, fnotes, preserve_han);
    }
}

pub(super) fn render_inline<H: RenderHooks + ?Sized>(
    hooks: &H,
    out: &mut String,
    inline: &Inline,
    fnotes: &mut FootnoteCtx,
    preserve_han: Option<&PassageMarks>,
) {
    match inline {
        Inline::Text(t) => render_text(out, t, preserve_han),
        Inline::Link {
            url,
            title: _title,
            children,
            is_wikilink,
            has_pothole: _,
        } => {
            let resolved = match url {
                Url::Resolved(r) => r,
                Url::Unresolved(s) => {
                    debug_assert!(
                        false,
                        "Url::Unresolved({s:?}) reached renderer — visit_urls_mut missing or buggy"
                    );
                    // In release: emit href as-is so we don't crash, but
                    // the wide-net invariant test will catch the leak.
                    out.push_str(r#"<a href=""#);
                    out.push_str(&escape_attr(s));
                    out.push_str(r#"">"#);
                    render_inlines(hooks, out, children, fnotes, preserve_han);
                    out.push_str("</a>");
                    return;
                }
            };
            let mut content = String::new();
            render_inlines(hooks, &mut content, children, fnotes, preserve_han);
            // Pass the `is_wikilink` flag directly to the hook; the resolved
            // `UrlKind` must stay intact (`AssetNewtab` wikilinks keep their
            // `target="_blank" rel="noopener"`), so the hook receives both
            // concerns orthogonally.
            if *is_wikilink && resolved.href.is_empty() {
                out.push_str(&content);
            } else {
                hooks.render_link(out, resolved, *is_wikilink, &content);
            }
        }
        Inline::Image {
            src, alt, title, is_wikilink, size, wikilink_pothole, ..
        } => {
            let resolved = match src {
                Url::Resolved(r) => r,
                Url::Unresolved(s) => {
                    debug_assert!(
                        false,
                        "Url::Unresolved({s:?}) reached renderer — visit_urls_mut missing or buggy"
                    );
                    out.push_str(r#"<img src=""#);
                    out.push_str(&escape_attr(s));
                    out.push_str(r#"" alt=""#);
                    out.push_str(&escape_attr(alt));
                    out.push_str(r#"" />"#);
                    return;
                }
            };
            // An image inside a link or running text is not promoted to a
            // figure, so its size and display words are read here.
            let (alt, display, percent, pixels) = super::picture_row::inline_image_attrs(alt, *is_wikilink, size);
            let dark = crate::media::dark_twin(wikilink_pothole.as_deref());
            hooks.render_image(out, resolved, &alt, ImageAttrs { title: title.as_deref(), display, percent, pixels, dark: dark.as_deref(), ..Default::default() });
        }
        Inline::Emphasis(children) => {
            out.push_str("<em>");
            render_inlines(hooks, out, children, fnotes, preserve_han);
            out.push_str("</em>");
        }
        Inline::Strong(children) => {
            out.push_str("<strong>");
            render_inlines(hooks, out, children, fnotes, preserve_han);
            out.push_str("</strong>");
        }
        Inline::Code(c) => {
            out.push_str("<code>");
            render_text(out, c, preserve_han);
            out.push_str("</code>");
        }
        Inline::Strikethrough(children) => {
            out.push_str("<del>");
            render_inlines(hooks, out, children, fnotes, preserve_han);
            out.push_str("</del>");
        }
        Inline::Mark(children) => {
            out.push_str("<mark>");
            render_inlines(hooks, out, children, fnotes, preserve_han);
            out.push_str("</mark>");
        }
        Inline::FootnoteRef(label) => footnotes::render_marker(hooks, out, label, fnotes),
        // GFM's shape, which is also Obsidian's: a disabled checkbox inline at
        // the head of the item. `disabled` because a published page is not an
        // app — the state is whatever the source says. The `<li>` needs no
        // class; `site.css` selects both shapes this renderer produces —
        // `li:has(> input[type="checkbox"])` for tight items, and
        // `li:has(> p:first-child > input[type="checkbox"]:first-child)` for
        // loose/multi-block items whose leading paragraph is wrapped in `<p>`.
        Inline::TaskMarker(checked) => {
            out.push_str(if *checked {
                "<input type=\"checkbox\" disabled checked /> "
            } else {
                "<input type=\"checkbox\" disabled /> "
            });
        }
        Inline::LineBreak => out.push_str("<br />\n"),
        Inline::Embed(embed) => out.push_str(&embed.html),
        Inline::Other(html) => {
            // A math node is an `Inline::Other` carrying the P1
            // escaped-source `<code class="moss-math">` payload. Route it
            // through `render_math` so a typesetting hook (moss-build's
            // `PipelineHooks`) can replace it with an SVG; the default hook
            // re-emits `html` verbatim, so non-pipeline renders are byte-
            // identical to P1. Any non-math `Inline::Other` falls straight
            // through to a raw push.
            match super::math_text::math_node_parts(html) {
                Some((tex, display)) => hooks.render_math(out, &tex, display, html),
                None => {
                    if let Some(marks) = preserve_han {
                        marks.raw_html(html);
                    }
                    out.push_str(html);
                }
            }
        }
    }
}

/// The wrapper is for what stands over the block without scrolling with it, as the copy button does.
fn push_code_block(out: &mut String, lang: Option<&str>, value: &str, source_line: Option<usize>) {
    // `tabindex`: a long line scrolls the block sideways, and only a
    // focusable box can be scrolled from the keyboard, as a table's
    // wrapper can.
    out.push_str("<div class=\"moss-code\"><pre tabindex=\"0\"");
    push_source_line_attr(out, source_line);
    out.push('>');
    match lang {
        Some(l) => {
            out.push_str(r#"<code class="language-"#);
            out.push_str(&escape_attr(l));
            out.push_str(r#"">"#);
        }
        None => out.push_str("<code>"),
    }
    out.push_str(&escape_text(value));
    out.push_str("</code></pre></div>\n");
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
