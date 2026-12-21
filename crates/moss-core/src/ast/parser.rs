//! Pulldown-cmark → typed AST parser.
//!
//! Walks `pulldown_cmark::Event` and assembles a [`Document`]. The parser
//! enables the same extensions moss's pipeline does: tables, footnotes,
//! strikethrough.
//!
//! All URL nodes start as [`Url::Unresolved`]; classifying into
//! [`Url::Resolved`] is the job of [`crate::ast::visit::visit_urls_mut`]
//! (a separate pass).
//!
//! Heading IDs ARE assigned by this parser: each
//! `Tag::Heading` arm computes the Obsidian-compatible anchor slug from
//! the heading's text content (only `Event::Text` / `Event::Code`,
//! matching the retired `transform_events` pass in moss-build's
//! markdown pipeline); a
//! post-parse pass ([`assign_heading_id_suffixes`]) walks all headings in
//! document order (recursively into BlockQuotes, lists, callouts) and
//! applies duplicate-suffix numbering (`{slug}-1`, `-2`, …) matching the
//! `id_counts` HashMap behavior in that same pipeline.

use std::collections::{HashMap, HashSet};

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::document::{BlockMeta, Document};
use crate::resolve::embeds::line_map::{LineLookup, LineMap, Origin, SourceLines};
use super::footnotes::FootnoteIndex;
use super::math_text::{math_inline, math_source};
use super::nesting::{cap_nesting, MAX_BLOCK_NESTING};
use super::plain_text::inlines_to_plain_text;
use super::node::{Block, CalloutKind, ColumnAlignment, Fold, HeadingNumber, CalloutHeading, Inline};
use super::shortcode::Shortcode;
use super::shortcode_extract::{extract_shortcodes_with_config, ExtractedShortcode};
use super::url::Url;
use crate::heading::anchor::obsidian_heading_anchor;

/// Parser configuration flags.
///
/// Threaded through [`parse_with_config`] to gate optional parser behaviors
/// that the renderer needs to coordinate with (source-line tracking for
/// preview scroll sync, implicit-figure promotion).
///
/// [`Default`] = "production preview off" — `emit_source_lines: false`,
/// `implicit_figure: true`. The `implicit_figure` default mirrors today's
/// always-on behavior of the parser before this config existed; flipping it
/// off is opt-in for the small set of fragment-render call sites that need
/// bare `<img>` (none today, but the flag exists for symmetry with the
/// legacy `transform_events` API and the production `site_config` field).
#[derive(Debug, Clone, Copy)]
pub struct ParseConfig<'a> {
    /// When true, populates [`BlockMeta::source_line`] for top-level
    /// blocks. The renderer emits `data-source-line="N"` on the opening
    /// tag for any block whose meta carries `Some(N)`.
    ///
    /// Production wires this from `process_markdown_file`'s
    /// `emit_source_lines` argument (`true` during preview builds, `false`
    /// during ship-stage publish builds — `data-source-line` is stripped
    /// at ship time anyway, but emitting fewer attrs upstream is cheaper
    /// and keeps published HTML clean from earlier stages).
    pub emit_source_lines: bool,

    /// When true (default), image-only paragraphs promote to
    /// [`Block::Figure`] via [`try_promote_to_figure`]. When false, they
    /// stay as [`Block::Paragraph`] containing one [`Inline::Image`].
    ///
    /// Production wires this from `site_config.implicit_figure` (default
    /// `true`). The flag mirrors the legacy `transform_events`
    /// implicit-figure pass: sites that prefer bare `<img>` (no `<figure>`
    /// wrap) can opt out.
    pub implicit_figure: bool,

    /// Where each line of the text came from. The emitted `data-source-line` /
    /// `data-source-range` values are the lines the editor shows in the file a
    /// block was written in, which is not the text's own numbering once
    /// frontmatter, transcluded notes or removed comments have changed it.
    /// `None` numbers the text's own lines from 1.
    pub source_lines: Option<SourceLines<'a>>,

    /// How many lines of the author's file sit above the parser's line 1
    /// (frontmatter, plus any blank lines between it and the body), so a
    /// warning can name a line of the file rather than a line of the body.
    ///
    /// It differs from `source_lines` on purpose. Those follow the editor's
    /// buffer, which holds the body without its frontmatter, and are only used
    /// when source lines are emitted. This one is always the real file line,
    /// because a warning is read against the file, not the editor.
    pub warning_line_offset: usize,

    /// When true, `$…$` / `$$…$$` parse as math ([`Options::ENABLE_MATH`])
    /// and render as escaped LaTeX source in `<code class="moss-math">`.
    /// When false (default), `$` is an ordinary character and math source
    /// passes through as literal text.
    ///
    /// Default is `false` — unlike the other flags, this one changes what
    /// the *characters* mean, so every in-crate `parse()` caller and every
    /// committed snapshot fixture keeps today's behavior until a site opts
    /// in. Production wires it from `site_config.math` (`[site].math`,
    /// default on), which is where the "is `$5` currency or an unclosed
    /// equation?" judgment belongs.
    pub math: bool,

    /// When true, a single newline inside a paragraph renders as `<br>`,
    /// matching Obsidian's default (`strictLineBreaks = false`, i.e. remark
    /// `breaks: true`). When false, CommonMark applies and the newline is a
    /// space.
    ///
    /// Default is `false` for the same reason `math` is: it changes what the
    /// author's *characters* mean, so every in-crate `parse()` caller and
    /// every committed fixture keeps today's behavior until a site opts in.
    /// Production wires it from `site_config.hard_line_breaks`.
    pub hard_line_breaks: bool,

    /// Fence names the installed plugins own. `None` means every such fence
    /// is an unknown one.
    pub blocks: Option<&'a crate::page::block_names::BlockNames>,
}

impl Default for ParseConfig<'_> {
    fn default() -> Self {
        Self {
            emit_source_lines: false,
            // `true` matches today's always-on behavior of the parser
            // before ParseConfig existed; the ~40 in-crate `parse()`
            // callers all assume figure promotion happens.
            implicit_figure: true,
            source_lines: None,
            warning_line_offset: 0,
            // Off by default so the ~40 in-crate `parse()` callers and every
            // committed snapshot fixture are untouched by math landing.
            // Production opts in via `[site].math`.
            math: false,
            // Off by default so in-crate callers and committed fixtures keep
            // CommonMark's "newline is a space". Production opts in.
            hard_line_breaks: false,
            blocks: None,
        }
    }
}

/// What a core parse does with a reference that has no definition. Every core
/// parse takes this one `fn` type, so pulldown's parser is compiled once.
pub type BrokenLinks = for<'a> fn(pulldown_cmark::BrokenLink<'a>) -> Option<(pulldown_cmark::CowStr<'a>, pulldown_cmark::CowStr<'a>)>;

/// pulldown's parser over `source`, leaving an undefined reference as text.
pub fn pulldown(source: &str, options: Options) -> Parser<'_, BrokenLinks> {
    Parser::new_with_broken_link_callback(source, options, None)
}

/// **The** pulldown-cmark option set moss parses markdown with.
///
/// Every parser construction site in the repo must call this rather than
/// hand-assembling its own `Options`: a site that drifts parses the same
/// document differently depending on which output it is headed for. A site
/// that legitimately needs a different set calls this and then adjusts the
/// one option, so the divergence reads as an explicit delta at the call
/// site. Dropping `ENABLE_FOOTNOTES`, for example, makes CommonMark read
/// `[^x]: <url>` as a link reference definition and delete the note outright.
///
/// `math` gates `ENABLE_MATH` (`$…$` / `$$…$$` → [`Event::InlineMath`] /
/// [`Event::DisplayMath`]). It is a parameter rather than part of the base
/// set because it changes the meaning of a character that appears in
/// ordinary prose (`$5`), so it is the one option a site must opt into —
/// production wires it from `[site].math` on `SiteConfig`.
///
/// **Enabling `math` obliges the caller's event walker to handle both math
/// events.** pulldown emits them as leaf inline events; a walker that
/// pattern-matches known events and ignores the rest will *silently delete*
/// every equation in the document (measured: `Energy $E = mc^2$.` →
/// `<p>Energy .</p>`). See this crate's math-wiring invariant test,
/// which fails any site that turns math on without arms in the same walker.
///
/// `ENABLE_TASKLISTS` carries the same obligation, and it is met by
/// [`Inline::TaskMarker`]: the flag makes pulldown emit
/// `Event::TaskListMarker` as the first event inside `Tag::Item`, and both
/// the leaf arm in `parse_inline` and the whitelist in `parse_inline_event`
/// model it. Turning the flag on WITHOUT those arms silently deletes the
/// checkbox — measured on `- [ ] todo\n- [x] done`, which rendered
/// `<ul><li>todo</li><li>done</li></ul>`.
pub fn parser_options(math: bool) -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_TASKLISTS);
    // `Term` line then `: definition` lines. Without the flag the `: ` line
    // is an ordinary paragraph, so the arms in `parse_block_with_tag` never see
    // the events.
    options.insert(Options::ENABLE_DEFINITION_LIST);
    // pulldown-cmark emits `LinkType::WikiLink` events for `[[…]]` /
    // `![[…]]` natively. The typed-AST parser preserves them as
    // `Inline::Link`/`Inline::Image` with `Url::Unresolved`; resolution
    // happens in the later `visit_urls_mut` pass.
    options.insert(Options::ENABLE_WIKILINKS);
    // CJK-friendly emphasis: closes a `*`/`**` run whose delimiter sits between
    // a CJK punctuation mark and a CJK ideograph (no ASCII space, as CJK prose
    // never has one) — vanilla CommonMark flanking leaves it as a literal `**`.
    // pulldown-cmark#1059, implementing the `tats-u/markdown-cjk-friendly`
    // amendment to CommonMark 0.31.2; backward-compatible on every existing
    // CommonMark example. Feature-gated because the flag exists only in the
    // `[patch]` fork until pulldown releases it, keeping the published crate
    // buildable against crates.io. Pinned by the desktop app's cjk_emphasis test.
    #[cfg(feature = "cjk-friendly-emphasis")]
    options.insert(Options::ENABLE_CJK_FRIENDLY_EMPHASIS);
    if math {
        options.insert(Options::ENABLE_MATH);
    }
    options
}

/// Parse markdown into a typed [`Document`] using the default config.
///
/// Equivalent to `parse_with_config(markdown, &ParseConfig::default())`.
/// This is the entry point for the ~40 in-crate callers that don't need
/// per-parse configuration (URL resolution tests, frontmatter round-trip
/// tests, etc.). Production paths that need source-line tracking or
/// implicit-figure toggling call [`parse_with_config`].
pub fn parse(markdown: &str) -> Document {
    parse_with_config(markdown, &ParseConfig::default())
}

/// Parse markdown into a typed [`Document`].
///
/// This is the AST entry point. The input is post-resolve markdown (the
/// upstream resolve pipeline has already rewritten wikilinks into standard
/// markdown links with `moss-resolved:` prefixes).
///
/// Two-stage parse:
/// 1. [`extract_shortcodes`] pre-scans for `:::name` blocks, replacing
///    each with a sentinel HTML comment.
/// 2. Pulldown-cmark parses the substituted markdown into events; each
///    sentinel comes back as a `Block::Other` raw HTML.
/// 3. A final pass walks the AST and substitutes `Block::Other` sentinel
///    payloads with the corresponding typed [`Block::Shortcode`].
///
/// When `config.emit_source_lines` is true, the parser walks events via
/// `into_offset_iter()` so each top-level block carries the byte offset
/// of its first event; a [`LineLookup`] converts the offset to a 1-based
/// line number stored in [`BlockMeta::source_line`].
pub fn parse_with_config(markdown: &str, config: &ParseConfig) -> Document {
    parse_document(markdown, config, HeadingIds::Number)
}

/// Parse a FRAGMENT that will be embedded in some other document's tree —
/// a `:::grid` cell, a compound-link card's inner blocks, a `:::hero`
/// overlay — and leave its heading ids holding their bare base slugs.
///
/// Duplicate-id numbering is a whole-PAGE decision: the fragment renders into
/// the same document as the body, so the only counter that can keep every
/// `id=` unique is the outer parse's. Numbering here as well suffixed twice —
/// a cell holding two `## Notes` arrived as `notes` / `notes-1`, and the outer
/// walk then bumped the first to `notes-1` (colliding with the second) and the
/// second to `notes-1-1`, a shape no slug rule can produce.
///
/// The outer [`assign_heading_id_suffixes`] reaches every fragment:
/// [`collect_heading_id_slots`] is exhaustive over `Block` and descends into
/// grid cells, hero overlays and link cards. Nested fragments inherit this
/// entry point, because [`super::shortcode_extract::parse_cell_to_blocks`] is
/// the only way a cell is parsed at any depth.
pub(super) fn parse_fragment_with_config(markdown: &str, config: &ParseConfig) -> Document {
    parse_document(markdown, config, HeadingIds::LeaveBare)
}

/// Whether a parse owns duplicate-heading-id numbering for its blocks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeadingIds {
    /// Top-level document parse: number every id in render order.
    Number,
    /// Embedded fragment: the enclosing document's parse numbers these.
    LeaveBare,
}

fn parse_document(markdown: &str, config: &ParseConfig, heading_ids: HeadingIds) -> Document {
    let extraction = extract_shortcodes_with_config(markdown, config);

    // `[![[x.png]]](/url)`: the embed is lifted to a sentinel, restored below.
    let (source, linked_embeds) =
        super::linked_embed::substitute(&extraction.markdown_with_placeholders, &extraction.nonce);

    let options = parser_options(config.math);

    // Offsets are always collected: source-line tracking reads them, and so
    // does the alt-only image rule (it needs the bracket text as written).
    let (events, offsets): (Vec<Event<'_>>, Vec<std::ops::Range<usize>>) =
        pulldown(&source, options).into_offset_iter().unzip();
    let (events, offsets, capped_at) = cap_nesting(events, offsets);

    // Lines are counted in `source`, the text pulldown-cmark reads. Extraction
    // keeps one line per source line (a sentinel pads to its block's length)
    // except the blank lines a wrapped div needs, which the lookup skips.
    let line_lookup = if config.emit_source_lines {
        Some(LineLookup::build(&source, config.source_lines, extraction.inserted_lines.clone()))
    } else {
        None
    };

    // Context handed to every recursive parser entry. The Tag::List /
    // Tag::Table arms consult its line lookup to annotate per-item / per-row
    // source lines (`None` when `emit_source_lines` is off: they emit empty
    // parallel vecs); the paragraph arm reads bracket text from `source`.
    let line_ctx = LineCtx {
        lookup: line_lookup.as_ref(),
        offsets: &offsets,
        source: &source,
    };

    let mut blocks = Vec::new();
    let mut block_meta: Vec<BlockMeta> = Vec::new();
    let mut i = 0;
    while i < events.len() {
        let event_start_idx = i;
        let (block, advance) = parse_block(&events, i, &line_ctx);
        if let Some(b) = block {
            // Compute source_line from the first event's byte offset, if
            // we collected offsets and a lookup is in scope.
            let origin = line_ctx.origin_at_event(event_start_idx);
            let source_line = origin.map(|o| o.line as usize);
            let end = line_ctx.last_origin_of_events(event_start_idx..event_start_idx + advance.max(1));
            // A block does not run on into the next file's lines.
            let source_end_line = end.filter(|e| Some(e.file) == origin.map(|o| o.file)).map(|e| e.line as usize);
            blocks.push(b);
            block_meta.push(BlockMeta {
                source_line,
                source_end_line,
                source_file: origin.map_or(0, |o| o.file),
                source_host: origin.map_or(0, |o| o.host),
                id: None,
            });
        }
        i += advance.max(1);
    }

    // Put the lifted things back: placeholders become typed Shortcodes, `![[…]]`
    // sentinels their `Inline::Image`. Both BEFORE `assign_heading_id_suffixes`.
    substitute_shortcode_placeholders(&mut blocks, &mut block_meta, &extraction.nonce, &extraction.extracted);
    super::linked_embed::restore(&mut blocks, &linked_embeds, config);
    crate::resolve::block_ids::apply(&mut blocks, &mut block_meta);
    // After the restore, so `[![[x.jpg]]](url)` and `[![x](x.jpg)](url)` reach
    // it as the same `Link(Image)` shape.
    promote_linked_figures(&mut blocks, &line_ctx);
    // Grid cells run the same rule from `parse_cell_to_blocks`; link cards and
    // hero overlays do not (a gallery link inside a card link nests anchors).
    if heading_ids == HeadingIds::Number { super::picture_row::promote(&mut blocks) }

    // Implicit-figure gating: the per-paragraph `try_promote_to_figure`
    // inside `parse_block_with_tag` always runs (so the figure promotion
    // happens at parse time inside the Tag::Paragraph arm). When
    // `config.implicit_figure` is false, we walk the assembled blocks
    // and "undo" the promotion — converting `Block::Figure { image, ..}`
    // back to `Block::Paragraph(vec![image])`.
    //
    // The unwinding-at-the-end approach was chosen over threading the
    // flag into `parse_block_with_tag` because the latter would mean
    // propagating `config` through ~14 inner parser functions whose
    // signatures are already tight. The unwind is O(N) and only fires
    // on the rare opt-out path; production keeps the default `true`.
    if !config.implicit_figure {
        for block in blocks.iter_mut() {
            unwrap_implicit_figure(block);
        }
    }

    super::accordion::group_callouts(&mut blocks);

    // Apply duplicate-suffix numbering to heading IDs in document order.
    // Each Tag::Heading arm computes the base slug; this pass disambiguates
    // collisions across the whole document, matching production's id_counts
    // HashMap behavior in pipeline.rs::transform_events.
    //
    // Skipped for embedded fragments — see [`parse_fragment_with_config`].
    // The page that hosts them owns the one counter that can keep every id
    // on the rendered page unique.
    if heading_ids == HeadingIds::Number {
        assign_heading_id_suffixes(&mut blocks);
    }

    let mut doc = Document::from_blocks_with_meta(blocks, block_meta);
    doc.source_files = config.source_lines.map(|lines| lines.map.files().to_vec()).unwrap_or_default();
    // Carry the extractor's findings out of the parse. Collected since the
    // unknown-name fallback landed, dropped here until now.
    doc.warnings = extraction.warnings;
    // `Number` marks a top-level parse. The scan reads the whole source, fenced
    // divs and grid cells included, so embedded fragments are covered by their host's scan.
    if heading_ids == HeadingIds::Number {
        doc.warnings.extend(crate::heading::attrs::warnings(markdown, config.warning_line_offset));
    }
    doc.advisories = extraction.advisories;
    if heading_ids == HeadingIds::Number {
        crate::resolve::block_ids::settle_heading_collisions(&mut doc);
        if let Some(offset) = capped_at {
            let line = config.warning_line_offset + source.get(..offset).unwrap_or_default().matches('\n').count() + 1;
            doc.warnings.push(format!(
                "line {line}: lists and blockquotes are nested more than {MAX_BLOCK_NESTING} levels deep; the levels past {MAX_BLOCK_NESTING} are flattened into level {MAX_BLOCK_NESTING}, so no text is lost"
            ));
        }
        let mut count = 0;
        let mut unknown_callouts = Vec::new();
        super::visit_blocks(&doc, |block| {
            match block {
                Block::Paragraph(inlines) => {
                    count += inlines.iter().filter(|i| matches!(i, Inline::Text(t) if t.trim() == "+++")).count();
                }
                Block::Callout { unknown_kind: Some(name), .. } => unknown_callouts.push(name.clone()),
                _ => {}
            }
            true
        });
        for name in unknown_callouts {
            doc.warnings.push(format!(
                "callout type '{name}' is not one moss knows, so it renders as a note; known types: {}",
                super::node::CALLOUT_TYPES.join(", ")
            ));
        }
        if count > 0 {
            doc.advisories.push(format!(
                "{count} line(s) of `+++` outside :::grid and :::buttons render as plain text; the divider only splits cells inside those blocks"
            ));
        }
    }

    // Runs before the hard-break pass so a `==` pair spans a soft break.
    super::inline::highlight::apply(&mut doc);

    // Obsidian parity: a single newline inside a paragraph becomes `<br>`.
    // Runs last, over the finished tree, because pulldown-cmark 0.13 has no
    // hard-break option — see `ast/inline/line_breaks.rs` for why a post-parse
    // transform is the only mechanism and why it is exact.
    if config.hard_line_breaks {
        super::line_breaks::apply(&mut doc);
    }
    // `HeadingIds::Number` marks the top-level parse: a grid cell or fragment
    // is laid out by its host.
    if heading_ids == HeadingIds::Number {
        super::picture_row::split_lines(&mut doc, &|run| captioned_figure(run, &line_ctx, config.implicit_figure));
    }

    doc
}

/// Promote every paragraph that is one image wrapped in one link, then a
/// caption line, to a figure carrying the link. Without the caption line a
/// linked picture (a logo, a badge) stays a paragraph.
fn promote_linked_figures(blocks: &mut [Block], line_ctx: &LineCtx<'_>) {
    for block in blocks.iter_mut() {
        match block {
            Block::Paragraph(inlines) => {
                if let Some(figure) = linked_figure(inlines, line_ctx) {
                    *block = figure;
                }
            }
            Block::BlockQuote(children)
            | Block::Callout { children, .. }
            | Block::FootnoteDefinition { children, .. } => promote_linked_figures(children, line_ctx),
            Block::List { items, .. } => {
                for item in items.iter_mut() {
                    promote_linked_figures(item, line_ctx);
                }
            }
            _ => {}
        }
    }
}

/// What one picture and the italic line under it make when a line break split
/// them out of a paragraph: the figure a blank line above would have given,
/// undone under `implicit_figure: false` as that one was.
fn captioned_figure(run: &[Inline], line_ctx: &LineCtx<'_>, implicit_figure: bool) -> Option<Block> {
    let mut figure = if run.iter().any(|i| matches!(i, Inline::Link { .. })) {
        linked_figure(run, line_ctx)?
    } else {
        let em = italic_caption_index(run)?;
        try_promote_image_only(run.to_vec(), &[], 0, line_ctx, Caption::Italic(em)).ok()?
    };
    if !implicit_figure {
        unwrap_implicit_figure(&mut figure);
    }
    Some(figure)
}

/// The figure a linked picture with a caption line makes, by the same rule an
/// unlinked one promotes by.
fn linked_figure(inlines: &[Inline], line_ctx: &LineCtx<'_>) -> Option<Block> {
    let at = inlines.iter().position(|i| matches!(i, Inline::Link { .. }))?;
    let Inline::Link { url, children, .. } = &inlines[at] else { return None };
    let image = super::node::linked_image(children)?;
    let mut unlinked = inlines.to_vec();
    unlinked[at] = image.clone();
    let em = italic_caption_index(&unlinked)?;
    match try_promote_image_only(unlinked, &[], 0, line_ctx, Caption::Italic(em)) {
        Ok(Block::Figure { image, caption, width, align, class_names, display, italic_caption, .. }) => {
            Some(Block::Figure { image, caption, width, align, class_names, display, italic_caption, link: Some(url.clone()) })
        }
        _ => None,
    }
}

/// Recursively undo implicit-figure promotion in `block` and its children.
///
/// Called when `ParseConfig::implicit_figure` is false. Walks the block
/// tree (descending into containers — `BlockQuote`, `Callout`, `List`,
/// `LinkCard`, `FootnoteDefinition`) and rewrites any `Block::Figure` back
/// to `Block::Paragraph(vec![image])` with the original alt text preserved.
/// The caption is discarded (matches the legacy bare-`<img>` shape).
///
/// The opt-out is a whole-document setting, so a container that holds
/// blocks and is NOT listed here silently keeps promoting — the `_ => {}`
/// below is why adding `Block::FootnoteDefinition` compiled fine while an
/// opted-out site published a `<figcaption>` in its endnotes. Deliberately
/// excluded: `Block::Shortcode` (a cell is its own parse and runs this walk
/// itself) and `Block::Table` (cells are `Vec<Inline>`, never blocks, so
/// nothing there can be a `Figure`). Every other block-holding variant
/// belongs in the arm below.
///
/// A figure the author explicitly ASKED for stays. `![pic|55%](x.png)` and
/// `![[x.png|wide]]` need the `<figure>` to hold their `style="width:…"` /
/// `data-width=` / align class, and none of that is implicit — the author
/// typed it. Only an undecorated figure is the promotion this pass undoes.
/// See [`is_implicit_figure`].
pub(crate) fn unwrap_implicit_figure(block: &mut Block) {
    // Replace this block if it's an undecorated Figure.
    if is_implicit_figure(block) {
        if let Block::Figure { image, caption, italic_caption, link, .. } = block {
            let italic_line = if *italic_caption { caption.take() } else { None };
            let img = std::mem::replace(
                image,
                Inline::Text(String::new()), // placeholder, overwritten below
            );
            let img = match link.take() {
                Some(url) => Inline::Link { url, title: None, children: vec![img], is_wikilink: false, has_pothole: false },
                None => img,
            };
            // The author's italic line under the image is their text, not an
            // inference: the opt-out undoes the figure, so the line goes back
            // as the line it was.
            let mut inlines = vec![img];
            if let Some(c) = italic_line {
                inlines.push(Inline::LineBreak);
                inlines.push(Inline::Emphasis(c));
            }
            *block = Block::Paragraph(inlines);
        }
        return;
    }
    // Recurse into containers.
    match block {
        Block::BlockQuote(children)
        | Block::Callout { children, .. }
        | Block::LinkCard { children, .. }
        | Block::FootnoteDefinition { children, .. } => {
            for child in children.iter_mut() {
                unwrap_implicit_figure(child);
            }
        }
        Block::List { items, .. } => {
            for item in items.iter_mut() {
                for child in item.iter_mut() {
                    unwrap_implicit_figure(child);
                }
            }
        }
        // Grid cells and a hero overlay. At parse time this is a no-op — a
        // cell is its own parse and has already run this walk — but the
        // post-dispatch caller needs it: `dispatch_wikilink_embeds` descends
        // into shortcode bodies (see `dispatch_in_shortcode`), so a
        // `![[tile.png]]` in a grid cell becomes a figure there and nowhere
        // else. The walk is idempotent, so running it twice costs a visit.
        Block::Shortcode(sc) => match sc {
            Shortcode::Grid(args) => {
                for cell in args.cells.iter_mut() {
                    for child in cell.iter_mut() {
                        unwrap_implicit_figure(child);
                    }
                }
            }
            Shortcode::Hero(args) => {
                for child in args.overlay.iter_mut() {
                    unwrap_implicit_figure(child);
                }
            }
            Shortcode::Block(args) => {
                for child in args.body.iter_mut() {
                    unwrap_implicit_figure(child);
                }
            }
            Shortcode::Buttons(_)
            | Shortcode::Gallery(_)
            | Shortcode::Recent(_) | Shortcode::Form(_) => {}
        },
        _ => {}
    }
}

/// Is this block a figure moss decided on by itself?
///
/// True only for a `Block::Figure` carrying none of the display parameters an
/// author can ask for. `|55%`, `|wide`, `|left` and a class all live ON the
/// figure, so unwrapping one of those would discard what the author typed —
/// the opt-out undoes an inference, never an instruction.
fn is_implicit_figure(block: &Block) -> bool {
    matches!(
        block,
        Block::Figure {
            width: None,
            align: None,
            class_names,
            display,
            ..
        } if class_names.is_empty() && display.is_empty()
    )
}

/// Undo implicit-figure promotion across a whole document.
///
/// Public because it runs twice, at times only the caller knows.
/// `parse_with_config` runs it on the blocks it just built; the build pipeline
/// runs it again after `dispatch_wikilink_embeds`, which mints `Block::Figure`
/// nodes of its own long after the parser finished. Without that second call
/// `implicit_figure = false` was honoured for `![alt](x.png)` and ignored for
/// `![[x.png]]` — one intent, two boxes, and any theme rule keyed on
/// `.moss-image` reached only the wikilink half of a page's images.
pub fn unwrap_implicit_figures(doc: &mut Document) {
    for block in doc.blocks.iter_mut() {
        unwrap_implicit_figure(block);
    }
}

/// Bundle of borrowed source state threaded through recursive parser
/// entries, constructed once per `parse_with_config`. `lookup` is `Some`
/// only when `emit_source_lines` is true.
///
/// `parse_block` / `parse_block_with_tag` consult `line_at_event` to
/// annotate per-`<li>` and per-`<tr>` source lines. The outer
/// top-level-block source line is computed at the parse loop itself
/// (already in place), not here.
struct LineCtx<'a> {
    lookup: Option<&'a LineLookup<'a>>,
    offsets: &'a [std::ops::Range<usize>],
    source: &'a str,
}

impl<'a> LineCtx<'a> {
    /// 1-based source line of the event at `event_index`, or `None` if
    /// when line tracking is off.
    fn line_at_event(&self, event_index: usize) -> Option<usize> {
        let range = self.offsets.get(event_index)?;
        Some(self.lookup?.line_at(range.start))
    }

    /// Where the event at `event_index` was written.
    fn origin_at_event(&self, event_index: usize) -> Option<Origin> {
        Some(self.lookup?.origin_at(self.offsets.get(event_index)?.start))
    }

    /// The mark that names the other file the event was written in, if it was.
    fn foreign_mark(&self, events: std::ops::Range<usize>) -> Option<Block> {
        let origin = self.origin_at_event(events.start).filter(|o| o.file != 0)?;
        let file = self.lookup?.lines?.map.file(origin.file)?.to_string();
        let end = self.last_origin_of_events(events).filter(|e| e.file == origin.file).map_or(origin.line, |e| e.line);
        Some(Block::SourceMark { file, host: origin.host, line: origin.line, end: end.max(origin.line) })
    }

    /// The line the last non-blank byte of these events sits on: a block's
    /// own last line, its closing fence included. A list's range runs on
    /// through the blank line after it, which is not the list's.
    fn last_origin_of_events(&self, events: std::ops::Range<usize>) -> Option<Origin> {
        let lookup = self.lookup?;
        let events = events.start..events.end.min(self.offsets.len());
        let end = self.offsets.get(events)?.iter().map(|r| r.end).max()?;
        let written = self.source.get(..end)?.trim_end().len();
        Some(lookup.origin_at(written.saturating_sub(1)))
    }

    /// The first image's bracket text as written in the source, so an escape
    /// is still visible (`![a\\|](x)` gives `a\\|`). `None` for an image with
    /// no text.
    fn bracket_text(&self, events: &[Event<'_>], para_start: usize) -> Option<&'a str> {
        let start = (para_start + 1..events.len())
            .find(|&i| matches!(events[i], Event::Start(Tag::Image { .. })))?;
        let mut depth = 0;
        let end = (start..events.len()).find(|&i| {
            // allow:math-events-ignored — this only counts image nesting to
            // find the image's closing event; math inside the brackets is
            // read from the source text, not from events.
            match events[i] {
                Event::Start(Tag::Image { .. }) => depth += 1,
                Event::End(TagEnd::Image) => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        if end == start + 1 {
            return None;
        }
        // The last child's range stops short of an escape's backslash, so
        // read on to the closing bracket.
        let last = self.offsets[end - 1].end;
        let close = last + self.source.get(last..)?.find(']')?;
        self.source.get(self.offsets[start].start + 2..close)
    }
}

/// Walk top-level blocks; replace every `<!--MOSS_SC_{nonce}_{index}-->`
/// sentinel in a `Block::Other` with the corresponding typed
/// [`Block::Shortcode`]. A sentinel written between the lines of a raw HTML
/// block (`<div>`, the shortcode, `</div>`, no blank lines) shares its block
/// with that HTML, so the block is split around it. The first piece keeps the
/// block's metadata; `block_meta` stays one entry per block.
fn substitute_shortcode_placeholders(
    blocks: &mut Vec<Block>,
    block_meta: &mut Vec<BlockMeta>,
    nonce: &str,
    extracted: &[ExtractedShortcode],
) {
    let open = format!("<!--MOSS_SC_{nonce}_");
    let mut out = Vec::with_capacity(blocks.len());
    let mut out_meta = Vec::with_capacity(blocks.len());
    for (block, meta) in blocks.drain(..).zip(block_meta.drain(..)) {
        out_meta.push(meta);
        let Block::Other(html) = &block else {
            out.push(block);
            continue;
        };
        let mut rest = html.as_str();
        let mut pieces = Vec::new();
        while let Some((before, tail)) = rest.split_once(&open) {
            let shortcode = tail.split_once("-->").and_then(|(index, after)| {
                let index = index.parse::<usize>().ok()?;
                let entry = extracted.iter().find(|e| e.index == index)?;
                Some((entry.shortcode.clone(), after))
            });
            let Some((shortcode, after)) = shortcode else { break };
            if !before.trim().is_empty() {
                pieces.push(Block::Other(before.to_string()));
            }
            pieces.push(Block::Shortcode(shortcode));
            rest = after;
        }
        if pieces.is_empty() {
            out.push(block);
            continue;
        }
        if !rest.trim().is_empty() {
            pieces.push(Block::Other(rest.to_string()));
        }
        out_meta.extend(std::iter::repeat_n(BlockMeta::default(), pieces.len() - 1));
        out.extend(pieces);
        // Future: descend into BlockQuote / List items / Callouts when
        // shortcodes inside those constructs are modeled.
    }
    *blocks = out;
    *block_meta = out_meta;
}

/// Parse one block-level construct starting at `events[start]`. Returns
/// the parsed block (or `None` if `events[start]` was a closing tag /
/// stray event we skip) and how many events to advance.
///
/// `line_ctx` carries the optional line-tracking context for per-item
/// (`<li>`) and per-row (`<tr>`) source-line annotation; threaded through
/// to `parse_block_with_tag`.
fn parse_block(
    events: &[Event<'_>],
    start: usize,
    line_ctx: &LineCtx<'_>,
) -> (Option<Block>, usize) {
    // Block-level dispatch. pulldown always wraps loose inlines (math
    // included) in Tag::Paragraph at top level, so no math event ever reaches
    // this match; the paragraph's inlines are collected by the math-aware
    // parse_inline. Pinned by `display_math_block_survives_on_its_own_lines`.
    // allow:math-events-ignored — see above.
    match &events[start] {
        Event::Start(tag) => parse_block_with_tag(events, start, tag, line_ctx),
        Event::Text(_) | Event::Code(_) | Event::Html(_) | Event::SoftBreak | Event::HardBreak => {
            // Top-level stray inlines: pulldown-cmark always wraps these in
            // `Tag::Paragraph` at top level, so this branch is dead in practice.
            //
            // The tight-list-item case where the inlines are emitted directly
            // (no Tag::Paragraph wrap) was the load-bearing reason this branch
            // looked relevant; `collect_item_blocks` handles it by
            // synthesizing a Block::Paragraph for stray inlines inside
            // Tag::Item.
            (None, 1)
        }
        Event::End(_) => (None, 1),
        Event::Rule => (Some(Block::ThematicBreak), 1),
        _ => (None, 1),
    }
}

/// Drop a heading's attribute block from the end of its inlines. It is plain
/// text, so it is the tail of the last text inline.
fn strip_trailing_marker(children: &mut Vec<Inline>) {
    if let Some(Inline::Text(text)) = children.last_mut() {
        if let Some(title) = crate::heading::attrs::heading_attrs(text).map(|a| a.title.to_string()) {
            *text = title;
        }
    }
    if matches!(children.last(), Some(Inline::Text(t)) if t.is_empty()) {
        children.pop();
    }
}

fn parse_block_with_tag(
    events: &[Event<'_>],
    start: usize,
    tag: &Tag<'_>,
    line_ctx: &LineCtx<'_>,
) -> (Option<Block>, usize) {
    match tag {
        Tag::Heading { level, .. } => {
            let (children, end) = collect_inlines_until(events, start + 1, |e| {
                matches!(e, Event::End(TagEnd::Heading(_)))
            });
            // A bare `## ` has nothing to show or link to.
            if children.is_empty() {
                return (None, end - start + 1);
            }
            // A heading is linked by its name: its block id goes before the slug.
            let mut children = children;
            crate::resolve::block_ids::take_trailing(&mut children);
            let level_num = match level {
                HeadingLevel::H1 => 1,
                HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                HeadingLevel::H4 => 4,
                HeadingLevel::H5 => 5,
                HeadingLevel::H6 => 6,
            };
            let heading_text = super::plain_text::heading_text(&children);
            // Attributes are read only from a trailing text run, so a block
            // inside a code span stays code. `{#id}` names the id verbatim.
            let trailing_text = matches!(children.last(), Some(Inline::Text(t)) if crate::heading::attrs::heading_attrs(t).is_some());
            let attrs = if trailing_text { crate::heading::attrs::heading_attrs(&heading_text) } else { None };
            let named = attrs.as_ref().and_then(|a| a.id);
            let contents_end = attrs.as_ref().is_some_and(|a| a.contents_end);
            let contents_label = attrs.as_ref().and_then(|a| a.contents_label).map(str::to_string);
            if attrs.is_some() {
                strip_trailing_marker(&mut children);
            }
            // A named id also answers its slugged spelling, which is what a
            // `[[Page#v1.2]]` wikilink emits. `assign_heading_id_suffixes`
            // then numbers duplicate ids, named ones included.
            let (id, legacy_id) = match named {
                Some(n) => (n.to_string(), Some(obsidian_heading_anchor(n)).filter(|a| a != n)),
                None => crate::heading::anchor::derived_heading_ids(&children),
            };
            (
                Some(Block::Heading {
                    level: level_num,
                    children,
                    id: Some(id),
                    legacy_id,
                    numbered_from: None,
                    named_id: named.is_some(),
                    contents_end,
                    contents_label,
                }),
                end - start + 1,
            )
        }
        Tag::Paragraph => {
            let (children, end) = collect_inlines_until(events, start + 1, |e| {
                matches!(e, Event::End(TagEnd::Paragraph))
            });
            // Detect image-only paragraphs and promote to `Block::Figure`.
            // The rule: exactly one `Inline::Image` plus any number of
            // whitespace-only `Inline::Text` / `Inline::LineBreak`
            // siblings qualifies. Caption defaults to the image's alt
            // text (mirroring transform_events' implicit-figure path);
            // empty alt yields `caption: None` so no `<figcaption>` is
            // emitted.
            //
            // A paragraph with image+prose (e.g. `![img](src) caption text`)
            // does NOT qualify; it stays as `Block::Paragraph`. This is the
            // critical regression guard: inline images use `MarkdownInline`
            // (no figure wrap); only the standalone figure case here uses
            // the figure wrap.
            let block = match try_promote_to_figure(children, events, start, line_ctx) {
                Ok(figure) => figure,
                Err(original_inlines) => Block::Paragraph(original_inlines),
            };
            (Some(block), end - start + 1)
        }
        Tag::CodeBlock(kind) => {
            let lang = match kind {
                pulldown_cmark::CodeBlockKind::Fenced(s) if !s.is_empty() => Some(s.to_string()),
                _ => None,
            };
            let mut value = String::new();
            let mut i = start + 1;
            while i < events.len() {
                match &events[i] {
                    // allow:math-events-ignored — pulldown does not parse math
                    // inside a code fence, so it emits no math event here;
                    // ```\n$x^2$\n``` is byte-identical at math on and off.
                    Event::End(TagEnd::CodeBlock) => break,
                    Event::Text(t) => value.push_str(t),
                    _ => {}
                }
                i += 1;
            }
            (Some(Block::CodeBlock { lang, value }), i - start + 1)
        }
        Tag::BlockQuote(_) => {
            // Detect Obsidian-style callouts. A blockquote whose first paragraph's leading text matches `[!<kind>]`
            // (with optional `+`/`-` foldable suffix and optional
            // inline title) promotes to `Block::Callout`. Otherwise it
            // stays a plain blockquote.
            //
            // Detection works on the EVENT stream (not the parsed
            // children) because pulldown-cmark's SoftBreak events
            // become `Inline::Text("\n")` during inline parsing
            // (see `parse_inline` SoftBreak handling). Working on events
            // preserves the structural break before inline
            // collapse, which is what the marker-line-vs-body-line
            // boundary check needs.
            match detect_and_assemble_callout(events, start + 1, line_ctx) {
                Some((block, body_end)) => (Some(block), body_end - start + 1),
                None => {
                    let (children, end) = collect_flow_until(events, start + 1, line_ctx, |e| {
                        matches!(e, Event::End(TagEnd::BlockQuote(_)))
                    });
                    (Some(Block::BlockQuote(children)), end - start + 1)
                }
            }
        }
        Tag::List(start_num) => {
            let ordered = start_num.is_some();
            // Preserve explicit ordered-list start number when it's not
            // the implicit default `1`. `3. foo` → `Some(3)` so the
            // renderer can emit `<ol start="3">`. pulldown-cmark
            // normalizes `1. foo` to `Some(1)`, which we collapse to
            // `None` because `<ol>` and `<ol start="1">` are
            // semantically identical and we prefer the cleaner attr-free
            // shape for the common case. Bound name is `list_start` to
            // avoid shadowing the outer `start: usize` event-index
            // parameter.
            let list_start = match start_num {
                Some(n) if *n != 1 => Some(*n),
                _ => None,
            };
            let mut items: Vec<Vec<Block>> = Vec::new();
            // Parallel-to-`items` per-`<li>` source-line annotations.
            // Empty when `line_ctx` is None; otherwise tracks each
            // `Event::Start(Tag::Item)`'s byte offset → line. The renderer
            // emits `<li data-source-line="N">` for entries that are Some.
            let mut item_source_lines: Vec<Option<usize>> = Vec::new();
            let track_lines = line_ctx.lookup.is_some();
            let mut i = start + 1;
            while i < events.len() {
                match &events[i] {
                    // allow:math-events-ignored — structural walk that only
                    // locates item boundaries; every item's content is parsed
                    // by the math-aware collect_item_blocks. Pinned by
                    // `math_survives_inside_list_items`.
                    Event::End(TagEnd::List(_)) => break,
                    Event::Start(Tag::Item) => {
                        if track_lines {
                            item_source_lines.push(line_ctx.line_at_event(i));
                        }
                        let (item_blocks, end) = collect_item_blocks(events, i + 1, line_ctx);
                        items.push(item_blocks);
                        i = end + 1;
                    }
                    _ => i += 1,
                }
            }
            (
                Some(Block::List {
                    ordered,
                    start: list_start,
                    items,
                    item_source_lines,
                }),
                i - start + 1,
            )
        }
        Tag::Table(column_alignments) => {
            // GFM per-column alignment (`|:--|`, `|:-:|`, `|--:|`). Kept
            // source-faithful in the AST; numeric auto-alignment for unaligned
            // columns is resolved later, at render time.
            //
            // pulldown emits a full-width `Vec` of `Alignment::None` for a bare
            // `|---|` table. Normalize that to an empty vec so an unaligned
            // table carries no `alignments` — which keeps serialized ASTs
            // byte-stable (via `skip_serializing_if`) and lets the renderer read
            // "empty ⇒ every column auto-detects".
            let alignments: Vec<ColumnAlignment> = if column_alignments
                .iter()
                .all(|a| matches!(a, pulldown_cmark::Alignment::None))
            {
                Vec::new()
            } else {
                column_alignments
                    .iter()
                    .map(|a| match a {
                        pulldown_cmark::Alignment::None => ColumnAlignment::None,
                        pulldown_cmark::Alignment::Left => ColumnAlignment::Left,
                        pulldown_cmark::Alignment::Center => ColumnAlignment::Center,
                        pulldown_cmark::Alignment::Right => ColumnAlignment::Right,
                    })
                    .collect()
            };
            let mut header: Vec<Vec<Inline>> = Vec::new();
            let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
            // Per-`<tr>` source-line tracking. `header_source_line` is the
            // `<thead><tr>` line; `row_source_lines` is parallel to `rows`.
            // Both stay empty / None when `line_ctx` is None.
            let mut header_source_line: Option<usize> = None;
            let mut row_source_lines: Vec<Option<usize>> = Vec::new();
            let track_lines = line_ctx.lookup.is_some();
            let mut current_row: Vec<Vec<Inline>> = Vec::new();
            let mut in_head = false;
            let mut in_body_row = false;
            let mut i = start + 1;
            while i < events.len() {
                match &events[i] {
                    // allow:math-events-ignored — structural walk over table
                    // section/row/cell boundaries; cell content is collected by
                    // the math-aware collect_inlines_until. Pinned by
                    // `math_survives_inside_a_table_cell`.
                    Event::End(TagEnd::Table) => break,
                    Event::Start(Tag::TableHead) => {
                        in_head = true;
                        // pulldown-cmark does NOT emit `Tag::TableRow` for the
                        // header row — it goes straight from `Tag::TableHead`
                        // to the cells. So we anchor the header `<tr>` line
                        // to the `TableHead` event itself (line of the
                        // markdown `| h |` row).
                        if track_lines {
                            header_source_line = line_ctx.line_at_event(i);
                        }
                        i += 1;
                    }
                    Event::End(TagEnd::TableHead) => {
                        in_head = false;
                        i += 1;
                    }
                    Event::Start(Tag::TableRow) => {
                        in_body_row = true;
                        current_row = Vec::new();
                        if track_lines {
                            // pulldown-cmark only emits `TableRow` for body
                            // rows (header cells live directly inside
                            // `TableHead`). Always push to body lines here.
                            row_source_lines.push(line_ctx.line_at_event(i));
                        }
                        i += 1;
                    }
                    Event::End(TagEnd::TableRow) => {
                        if in_body_row {
                            rows.push(std::mem::take(&mut current_row));
                            in_body_row = false;
                        }
                        i += 1;
                    }
                    Event::Start(Tag::TableCell) => {
                        let (cell_inlines, end) = collect_inlines_until(events, i + 1, |e| {
                            matches!(e, Event::End(TagEnd::TableCell))
                        });
                        if in_head {
                            header.push(cell_inlines);
                        } else {
                            current_row.push(cell_inlines);
                        }
                        i = end + 1;
                    }
                    _ => i += 1,
                }
            }
            (
                Some(Block::Table {
                    header,
                    rows,
                    alignments,
                    header_source_line,
                    row_source_lines,
                }),
                i - start + 1,
            )
        }
        Tag::HtmlBlock => {
            let mut html = String::new();
            let mut i = start + 1;
            while i < events.len() {
                match &events[i] {
                    // allow:math-events-ignored — a raw HTML block is passed
                    // through verbatim; pulldown emits only Html/Text inside
                    // one, never a math event.
                    Event::End(TagEnd::HtmlBlock) => break,
                    Event::Html(s) | Event::Text(s) => html.push_str(s),
                    _ => {}
                }
                i += 1;
            }
            // The listing has no element to annotate until the build expands its marker.
            use crate::resolve::embed_renderer::folder_list::{marker_body, MARKER_END};
            if marker_body(html.trim_end()).is_some() {
                if let Some(host) = line_ctx.origin_at_event(start).map(LineMap::host_of).filter(|&n| n > 0) {
                    html.insert_str(html.trim_end().len() - MARKER_END.len(), &format!("|host={host}"));
                }
            }
            (Some(Block::Other(html)), i - start + 1)
        }
        // `[^label]: body`. pulldown emits this wherever the author wrote it,
        // including nested inside a blockquote or list item, so this arm is
        // reached from every block collector. Hoisting to the endnote section
        // is the renderer's job.
        Tag::FootnoteDefinition(label) => {
            let (children, end) = collect_flow_until(events, start + 1, line_ctx, |e| {
                matches!(e, Event::End(TagEnd::FootnoteDefinition))
            });
            let label = label.to_string();
            (
                Some(Block::FootnoteDefinition { label, children }),
                end - start + 1,
            )
        }
        // `Term` / `: definition` pairs. Pulldown emits the term and each
        // definition as flat siblings inside the list, so the arms walk them in
        // order. A definition goes through the item collector, which handles
        // both the tight (inline) and loose (paragraph) shapes.
        Tag::DefinitionList => {
            let mut children = Vec::new();
            let mut i = start + 1;
            while i < events.len() {
                match &events[i] {
                    // allow:math-events-ignored — structural walk over term and
                    // definition boundaries; their content is collected by the
                    // math-aware collect_inlines_until and collect_flow_until.
                    // Pinned by `math_survives_inside_a_definition`.
                    Event::End(TagEnd::DefinitionList) => break,
                    Event::Start(Tag::DefinitionListTitle) => {
                        let (inlines, end) = collect_inlines_until(events, i + 1, |e| {
                            matches!(e, Event::End(TagEnd::DefinitionListTitle))
                        });
                        children.push(Block::DefinitionTitle(inlines));
                        i = end + 1;
                    }
                    Event::Start(Tag::DefinitionListDefinition) => {
                        let (blocks, end) = collect_flow_until(events, i + 1, line_ctx, |e| {
                            matches!(e, Event::End(TagEnd::DefinitionListDefinition))
                        });
                        children.push(Block::DefinitionDefinition(blocks));
                        i = end + 1;
                    }
                    _ => i += 1,
                }
            }
            (Some(Block::DefinitionList(children)), i - start + 1)
        }
        // Unmodeled containers: skip to End and emit nothing. The events
        // inside are dropped — anything moss cares about should be modeled
        // explicitly.
        _ => (None, 1),
    }
}

/// Decide whether a paragraph's inlines qualify for promotion to
/// [`Block::Figure`]: exactly one [`Inline::Image`]
/// plus any number of whitespace-only [`Inline::Text`] /
/// [`Inline::LineBreak`] siblings. Any other inline shape (Emphasis,
/// Strong, Link, Code, non-whitespace Text, …) disqualifies the
/// paragraph and it stays as [`Block::Paragraph`].
///
/// **Empty-alt guard:** if the matched image has an empty alt (decorative
/// image), the paragraph is NOT promoted: a `<figure>` whose caption
/// duplicates a missing alt would be useless for assistive tech and adds
/// visual noise. The empty-alt image stays as `<p><img></p>`.
///
/// On qualification, returns `Ok(Block::Figure { image, caption })`. For a
/// standard-markdown image the caption renders the alt as INLINE MARKDOWN
/// (option B, matching Pandoc's implicit-figure model): `*em*`, links,
/// `` `code` `` and typeset math survive, built from the image's parsed
/// inline children (`events`/`para_start` re-parse the alt event span). The
/// `alt=` attribute stays the flat plain-text source. A plain-text alt (no
/// inline markup) keeps the flat single-[`Inline::Text`] caption.
///
/// On disqualification, returns `Err(original_inlines)` so the caller
/// can fall back to constructing the standard `Block::Paragraph` without
/// re-walking events.
fn try_promote_to_figure(
    inlines: Vec<Inline>,
    events: &[Event<'_>],
    para_start: usize,
    line_ctx: &LineCtx<'_>,
) -> Result<Block, Vec<Inline>> {
    // `![Description](x.jpg)` followed on the next line by one italic line is
    // a figure whose caption is the italic line and whose alt stays the
    // bracket text, so the two can differ. A refusal hands the paragraph back
    // untouched.
    let source = italic_caption_index(&inlines).map_or(Caption::FromAlt, Caption::Italic);
    try_promote_image_only(inlines, events, para_start, line_ctx, source)
}

/// Where a promoted figure's caption comes from.
enum Caption {
    /// The image's alt text (`![Description](x.jpg)`).
    FromAlt,
    /// The italic line at this inline index, which follows the image.
    Italic(usize),
    /// None: the bracket text ended in a bare `|` (`![Description|](x.jpg)`).
    /// The figure exists only when a placement needs it.
    None,
}

/// The alt a bracket text means when it ends in a bare `|`, with any
/// placement taken out: `A lake|` is `A lake`, and `A lake|page|` is also
/// `A lake` (the caller reads the placement from the text itself). `None` when
/// there is no trailing pipe, when the pipe is escaped (`\|`), or when the
/// text before it is only a placement (`55%|`), which is a media attribute and
/// not alt text. This is the one place the rule lives: the standalone-image
/// parser runs it on the bracket text as written, so the backslash is still
/// there, and the `:::gallery` line parser runs it on its own line text.
pub(crate) fn alt_only_text(bracket_text: &str) -> Option<String> {
    let head = bracket_text.trim_end().strip_suffix('|')?;
    // An odd run of backslashes ends in an escape; an even run is escaped
    // backslashes and leaves the pipe bare.
    if (head.len() - head.trim_end_matches('\\').len()) % 2 == 1 {
        return None;
    }
    let (placement, rest) = crate::media::extract_placement_from_alias(head.trim());
    if !placement.is_empty() && rest.is_empty() {
        return None;
    }
    Some(rest)
}

/// Index of the italic line when the paragraph is exactly `image`, a line
/// break (hard, or the soft `\n` text), `*italic*`. An italic span on the
/// image's own line (`![logo](x.png) *beta*`) is prose, not a caption.
fn italic_caption_index(inlines: &[Inline]) -> Option<usize> {
    let blank = |i: &Inline| matches!(i, Inline::Text(s) if s.trim().is_empty()) || matches!(i, Inline::LineBreak);
    let breaks = |i: &Inline| matches!(i, Inline::LineBreak) || matches!(i, Inline::Text(s) if s.contains('\n'));
    let img = inlines.iter().position(|i| matches!(i, Inline::Image { .. }))?;
    let em = inlines.iter().position(|i| matches!(i, Inline::Emphasis(c) if !c.is_empty()))?;
    (em > img
        && inlines[..img].iter().all(blank)
        && inlines[img + 1..em].iter().all(blank)
        && inlines[img + 1..em].iter().any(breaks)
        && inlines[em + 1..].iter().all(blank))
    .then_some(em)
}

/// With `Caption::Italic`, everything from the italic line on is dropped from
/// the paragraph once it promotes.
fn try_promote_image_only(
    mut inlines: Vec<Inline>,
    events: &[Event<'_>],
    para_start: usize,
    line_ctx: &LineCtx<'_>,
    mut source: Caption,
) -> Result<Block, Vec<Inline>> {
    let italic_at = match source {
        Caption::Italic(at) => Some(at),
        _ => None,
    };
    let mut image_count = 0;
    for inline in &inlines[..italic_at.unwrap_or(inlines.len())] {
        match inline {
            Inline::Image { .. } => image_count += 1,
            Inline::Text(s) if s.trim().is_empty() => {} // whitespace OK
            Inline::LineBreak => {}                      // line break OK
            _ => return Err(inlines),
        }
    }
    if image_count != 1 {
        return Err(inlines);
    }

    // Non-image embeds never promote. pulldown-cmark parses every `![[…]]`
    // as an Image event, but Figure is an image concept: a video / pdf /
    // audio wikilink promoted here bypasses `dispatch_wikilink_embeds`
    // (which only dispatches Paragraph-shaped lone embeds), so its typed
    // synthesizer never runs and the page ships `<figure><img src="clip.mov">`
    // — a broken image. The gate keys off the same classifier the dispatcher
    // uses (`resolve::ext_kind`), so parse-time promotion and dispatch-time
    // synthesis cannot disagree about who owns the block. Extension-less
    // wikilinks (`![[draft|55%]]`) also stay Paragraph: only the with-graph
    // dispatcher can resolve their kind, and committing them to an image
    // Figure here would be a guess. A standard `![](clip.mp4)` stays
    // Paragraph only for a typed site file. The rule is
    // `ext_kind::embed_stays_paragraph`, shared with the dispatcher's own
    // `dispatcher_takes_embed`.
    if let Some(Inline::Image { src, is_wikilink, .. }) =
        inlines.iter().find(|i| matches!(i, Inline::Image { .. }))
    {
        let dest = match src {
            Url::Unresolved(s) => s.as_str(),
            Url::Resolved(r) => r.href.as_str(),
        };
        if crate::resolve::ext_kind::embed_stays_paragraph(*is_wikilink, dest) {
            return Err(inlines);
        }
    }

    // A bare `|` ending the bracket text of this lone standard image means alt
    // only: drop the pipe from the alt (a placement before it stays, for the
    // extraction below) and, unless an italic line is the caption, the figure
    // has none. An inline image in prose never gets here and keeps its pipe.
    // A wiki embed's pipe text is already the alt, so the rule reads it directly.
    let bare_pipe = match inlines.iter().find(|i| matches!(i, Inline::Image { .. })) {
        Some(Inline::Image { alt, is_wikilink: true, .. }) => alt_only_text(alt).is_some(),
        _ => line_ctx.bracket_text(events, para_start).is_some_and(|raw| alt_only_text(raw).is_some()),
    };
    if let (true, Some(Inline::Image { alt, .. })) =
        (bare_pipe, inlines.iter_mut().find(|i| matches!(i, Inline::Image { .. })))
    {
        if let Some(head) = alt.trim_end().strip_suffix('|') {
            *alt = head.trim().to_string();
            if matches!(source, Caption::FromAlt) {
                source = Caption::None;
            }
        }
    }

    // Probe the width + remaining alt on a BORROW first, so the empty-alt
    // guard can still return `Err(inlines)` with the original whitespace /
    // line-break siblings intact (production `<p><img>…</p>` parity).
    //
    // Standard-markdown images carry no structured pothole — a `|55%`/`|wide`
    // width rides in the raw alt text. Split it out so the figure carries the
    // width and the caption is the remaining alt.
    //
    // Wikilink images carry the raw pothole in `wikilink_pothole`; named width
    // tokens are already classified by `parse_pothole_params` (WidthToken arm),
    // but a content-relative percent (`55%`) is classified as `Alias` and
    // lands in `alt` (or is stripped from alt by our parser-level Alias fix).
    // Recover the percent from `wikilink_pothole` directly so the figure
    // carries the width on both the with-graph path (wikilink_dispatch) and
    // the no-graph path (fragment/test render with no ContentGraph).
    // Both forms sort their pipe text with `media::read_image_words`, the
    // reader the with-graph twin in resolve/wikilink_dispatch.rs also uses. A
    // wikilink's alt is already its caption (the `Tag::Image` arm sorted it);
    // only its placement and display words are read back off the pothole.
    let mut rewritten_alt: Option<String> = None;
    let words = match inlines.iter().find(|i| matches!(i, Inline::Image { .. })) {
        Some(Inline::Image { alt, is_wikilink: false, .. }) => {
            let words = standard_image_words(alt);
            if !words.placement.is_empty() || !words.display.is_empty() || words.pixels.is_some() {
                rewritten_alt = Some(words.caption.clone());
            }
            words
        }
        Some(Inline::Image { is_wikilink: true, wikilink_pothole: Some(pothole), .. }) => {
            crate::media::read_image_words(pothole)
        }
        _ => crate::media::ImageWords::default(),
    };
    let placement = words.placement.clone();
    // A pixel size makes the bracket text alt only, never a caption: without
    // an italic line under it the picture stays in its paragraph, a logo.
    if words.pixels.is_some() {
        source = Caption::None;
    }
    let display = words.image_display();
    let is_wikilink = matches!(inlines.iter().find(|i| matches!(i, Inline::Image { .. })), Some(Inline::Image { is_wikilink: true, .. }));
    // `Block::Figure.width` carries both width vocabularies: a named token
    // emits `data-width=`, a percent emits an inline `style="width:NN%"`.
    // A percent wins when both are written (see `placement_attrs`).
    let figure_width: Option<String> = placement
        .size
        .clone()
        .or_else(|| placement.width.map(str::to_string));

    // The figure's caption text is the effective alt (width-stripped if a
    // width was present, else the raw alt), trimmed.
    let raw_alt = inlines.iter().find_map(|i| match i {
        Inline::Image { alt, .. } => Some(alt.as_str()),
        _ => None,
    });
    let alt_text = rewritten_alt
        .as_deref()
        .or(raw_alt)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    // Empty-alt guard: refuse to promote a decorative image (preserve the
    // original `<p><img></p>` shape with its whitespace siblings) — UNLESS it
    // carries a width, which needs a figure to hold the inline
    // `style="width:NN%"` / `data-width=`.
    // A display-only wikilink stays a paragraph: the dispatcher builds its figure.
    if (alt_text.is_empty() || matches!(source, Caption::None))
        && placement.is_empty()
        && (is_wikilink || display.is_empty())
        && italic_at.is_none()
    {
        return Err(inlines);
    }

    // Extract the single image, applying the width-stripped alt if any.
    let Some(image_pos) = inlines.iter().position(|i| matches!(i, Inline::Image { .. }))
    else {
        // `image_count == 1` was checked above, so this never fires. Handing the
        // inlines back is this function's own "can't promote" path — a better
        // failure than a panic if that invariant ever stops holding.
        return Err(inlines);
    };
    // From here the paragraph is promoting: lift the italic line out of it.
    let italic_caption = italic_at.map(|at| {
        let line = match &mut inlines[at] {
            Inline::Emphasis(c) => std::mem::take(c),
            _ => Vec::new(),
        };
        inlines.truncate(at);
        line
    });
    let mut image = inlines.swap_remove(image_pos);
    let alt_rewritten = rewritten_alt.is_some();
    if let (Some(new_alt), Inline::Image { alt, .. }) = (rewritten_alt, &mut image) {
        *alt = new_alt;
    }

    // Caption. Empty alt yields None so no empty <figcaption> is emitted.
    // Otherwise, for a standard-markdown image, render the alt as inline
    // markdown (option B) — `*em*`, links, `` `code` ``, typeset math — built
    // from the image's parsed inline children. A wikilink image keeps its
    // flat pothole-derived caption (its alias is a literal string, not
    // markdown), and a plain-text alt keeps the flat single-Text caption so
    // the byte shape is unchanged for the common case.
    let has_italic_caption = italic_caption.is_some();
    let caption = if has_italic_caption {
        italic_caption
    } else if matches!(source, Caption::None) || alt_text.is_empty() {
        None
    } else {
        Some(build_caption_inlines(
            &image,
            events,
            para_start,
            alt_text,
            alt_rewritten,
        ))
    };

    Ok(Block::Figure {
        image,
        caption,
        width: figure_width,
        align: placement.align.map(|side| side.css_class().to_string()),
        class_names: Vec::new(),
        display,
        italic_caption: has_italic_caption,
        link: None,
    })
}

/// A standard image's bracket text, sorted. Display words count only after a
/// `|`, so an alt that happens to be one (`![Cover](c.jpg)`) stays the alt.
pub(super) fn standard_image_words(alt: &str) -> crate::media::ImageWords {
    if alt.contains('|') {
        return crate::media::read_image_words(alt);
    }
    let (placement, rest) = crate::media::extract_placement_from_alias(alt);
    crate::media::ImageWords { placement, caption: rest.trim().to_string(), ..Default::default() }
}

/// Build the implicit-figure caption inlines for the promoted image.
///
/// Option B (matching Pandoc's implicit-figure model): a standard-markdown
/// image's caption is the alt CONTENT parsed as inline markdown — the typed
/// `Emphasis` / `Link` / `Code` / math nodes from the image's own event
/// span — so the renderer's hook-aware inline path (`render_inlines`)
/// emits `<em>`, `<a>`, and typeset math in the `<figcaption>`. The
/// `alt=` attribute (the `Inline::Image.alt` string) is untouched: it stays
/// the flat plain-text source (math as `$…$`) for assistive tech and
/// blocked-image fallback.
///
/// Falls back to the flat single-`Inline::Text` caption (byte-identical to
/// the pre-option-B shape) when:
/// - the image is a wikilink embed — its pothole alias is a literal
///   caption string by grammar, not markdown; and
/// - a width token was split out of the alt (`![cap|50%](p)`) — the raw
///   event span still contains the `|50%` text, so re-parsing it would
///   leak the width token into the caption.
fn build_caption_inlines(
    image: &Inline,
    events: &[Event<'_>],
    para_start: usize,
    alt_text: String,
    has_width: bool,
) -> Vec<Inline> {
    let is_wikilink = matches!(
        image,
        Inline::Image {
            is_wikilink: true,
            ..
        }
    );
    if is_wikilink || has_width {
        return vec![Inline::Text(alt_text)];
    }

    // Locate the image's own event span inside the paragraph:
    // Start(Tag::Image) … End(TagEnd::Image). The promotion invariant
    // guarantees exactly one image among the paragraph's inlines, so the
    // FIRST Start(Tag::Image) after `para_start` is that image's own start.
    //
    // Below, `collect_inlines_until` stops at the first End(TagEnd::Image)
    // its `is_end` check observes — but for a nested image
    // (`![a ![b](inner.png) c](outer.png)`, valid CommonMark) that is never
    // the inner image's own End: `parse_inline`'s `Tag::Image` arm
    // depth-tracks and fully consumes a nested inner image — including its
    // matching End — before returning control to this loop, the same way it
    // builds the depth-tracked `Inline::Image.alt` string. So the first End
    // this loop's `is_end` check actually sees is the OUTER image's own
    // close, and both surfaces (the flat alt string and this re-parsed
    // caption) agree on the span.
    let mut img_children_start: Option<usize> = None;
    let mut i = para_start + 1;
    while i < events.len() {
        // This arm set only LOCATES the image span (routes on event kind:
        // where Start(Image) is); it builds no output. The alt payload, math
        // included, is collected right below by the math-aware
        // collect_inlines_until/parse_inline, pinned by
        // implicit_figure_caption_carries_link_and_math_nodes.
        // allow:math-events-ignored — span locator, payload survives below.
        match &events[i] {
            Event::Start(Tag::Image { .. }) => {
                img_children_start = Some(i + 1);
                break;
            }
            Event::End(TagEnd::Paragraph) => break,
            _ => {}
        }
        i += 1;
    }
    let Some(children_start) = img_children_start else {
        // Defensive: no image span found (should be unreachable given the
        // promotion invariant) — keep the flat caption rather than guess.
        return vec![Inline::Text(alt_text)];
    };

    // Re-parse the alt event span through the SAME inline machinery as body
    // text, so `*em*` → Inline::Emphasis, `[l](/x)` → Inline::Link, and
    // `$x^2$` → the math Inline::Other node (which the renderer routes
    // through PipelineHooks::render_math for typesetting).
    let (mut caption, _end) = collect_inlines_until(events, children_start, |e| {
        matches!(e, Event::End(TagEnd::Image))
    });

    // A plain-text alt (every child is bare Text) keeps the flat trimmed
    // single-Text caption — byte-identical to the pre-option-B shape, so
    // only captions that actually carry markup change output.
    if caption.iter().all(|c| matches!(c, Inline::Text(_))) {
        return vec![Inline::Text(alt_text)];
    }

    // Trim the caption edges the way the flat path's `.trim()` did: leading
    // whitespace off the first Text node, trailing off the last, dropping
    // nodes that become empty.
    if let Some(Inline::Text(first)) = caption.first_mut() {
        *first = first.trim_start().to_string();
        if first.is_empty() {
            caption.remove(0);
        }
    }
    if let Some(Inline::Text(last)) = caption.last_mut() {
        *last = last.trim_end().to_string();
        if last.is_empty() {
            caption.pop();
        }
    }
    if caption.is_empty() {
        // Defensive: markup collapsed to nothing — fall back to the flat
        // alt so we never emit an empty <figcaption>.
        return vec![Inline::Text(alt_text)];
    }
    caption
}

fn is_line_end(e: &Event<'_>) -> bool {
    matches!(e, Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph))
}

/// Collect a contiguous run of inline events into `Vec<Inline>`. Stops
/// when `is_end(event)` returns true or events run out. Returns the
/// collected inlines and the end-event index.
fn collect_inlines_until<F>(events: &[Event<'_>], start: usize, is_end: F) -> (Vec<Inline>, usize)
where
    F: Fn(&Event<'_>) -> bool,
{
    let mut out: Vec<Inline> = Vec::new();
    let mut i = start;
    while i < events.len() {
        if is_end(&events[i]) {
            return (out, i);
        }
        let (inline, advance) = parse_inline(events, i);
        if let Some(node) = inline {
            out.push(node);
        }
        i += advance.max(1);
    }
    (out, i)
}

/// Parse one inline construct starting at `events[start]`.
fn parse_inline(events: &[Event<'_>], start: usize) -> (Option<Inline>, usize) {
    match &events[start] {
        Event::Text(t) => (Some(Inline::Text(t.to_string())), 1),
        Event::Code(c) => (Some(Inline::Code(c.to_string())), 1),
        // Match pulldown-cmark's `push_html` byte shape — SoftBreak emits
        // `\n` between inline siblings, not a space (e.g. `Main Hall ·
        // Riverside Center\n12 Example Street`).
        Event::SoftBreak => (Some(Inline::Text("\n".to_string())), 1),
        Event::HardBreak => (Some(Inline::LineBreak), 1),
        Event::Html(s) | Event::InlineHtml(s) => (Some(Inline::Other(s.to_string())), 1),
        // Math. Both are LEAF inline events carrying the raw TeX.
        // These arms are load-bearing: without them the two catch-alls below
        // return `(None, 1)` and every equation is silently deleted from the
        // document (`Energy $E = mc^2$.` → `<p>Energy .</p>`).
        //
        // P1 has no typesetting engine, so math renders as its own escaped
        // source — honest, never blank. `Inline::Other` is a RAW passthrough
        // at render time (render.rs), which is exactly why the escaping has
        // to happen HERE, at construction: the TeX is author input and is
        // full of `<`, `>` and `&`. This rides
        // `Inline::Other` instead of a new `Inline::Math` variant (the enum
        // is published, serialized and not `#[non_exhaustive]`, so a variant
        // is a semver one-way door).
        Event::InlineMath(tex) => (Some(math_inline(tex, false)), 1),
        Event::DisplayMath(tex) => (Some(math_inline(tex, true)), 1),
        // `[^label]`. A LEAF event, same hazard as math: without this arm the
        // catch-all deletes the marker and the reader loses the pointer to
        // the note. pulldown only emits it when a matching definition exists,
        // so a bare `[^abc]` in prose stays literal text.
        Event::FootnoteReference(label) => (Some(Inline::FootnoteRef(label.to_string())), 1),
        // `[ ]` / `[x]` at the head of a task-list item. Another LEAF, same
        // hazard as the two above: no arm here and the checkbox disappears
        // while the item text survives, so the list silently loses its
        // meaning rather than looking broken.
        Event::TaskListMarker(checked) => (Some(Inline::TaskMarker(*checked)), 1),
        Event::Start(tag) => match tag {
            Tag::Emphasis => {
                let (children, end) = collect_inlines_until(events, start + 1, |e| {
                    matches!(e, Event::End(TagEnd::Emphasis))
                });
                (Some(Inline::Emphasis(children)), end - start + 1)
            }
            Tag::Strong => {
                let (children, end) = collect_inlines_until(events, start + 1, |e| {
                    matches!(e, Event::End(TagEnd::Strong))
                });
                (Some(Inline::Strong(children)), end - start + 1)
            }
            Tag::Strikethrough => {
                let (children, end) = collect_inlines_until(events, start + 1, |e| {
                    matches!(e, Event::End(TagEnd::Strikethrough))
                });
                (Some(Inline::Strikethrough(children)), end - start + 1)
            }
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => {
                let (children, end) = collect_inlines_until(events, start + 1, |e| {
                    matches!(e, Event::End(TagEnd::Link))
                });
                let title_opt = if title.is_empty() {
                    None
                } else {
                    Some(title.to_string())
                };
                // Preserve pulldown-cmark's `LinkType::WikiLink` discriminator on the typed AST so
                // the renderer can emit `class="wikilink"` and graph
                // builders can identify wikilink targets.
                let is_wikilink = matches!(*link_type, pulldown_cmark::LinkType::WikiLink { .. });
                // `has_pothole` is pulldown-cmark's own name for "the author
                // wrote `|alias`" — false for a bare `[[target]]`, where the
                // text a consumer sees is a synthesized copy of the target,
                // not an authored choice.
                let has_pothole = matches!(
                    *link_type,
                    pulldown_cmark::LinkType::WikiLink { has_pothole: true }
                );
                // pulldown-cmark leaves the scheme off an email autolink.
                let url = if matches!(*link_type, pulldown_cmark::LinkType::Email) {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                (
                    Some(Inline::Link {
                        url: Url::unresolved(url),
                        title: title_opt,
                        children,
                        is_wikilink,
                        has_pothole,
                    }),
                    end - start + 1,
                )
            }
            Tag::Image {
                link_type,
                dest_url,
                title,
                ..
            } => {
                // Collect alt text from text events between Start/End. A
                // nested image (`![a ![b](inner.png) c](outer.png)`, valid
                // CommonMark) emits its own Start/End(Image) pair inside this
                // span — depth-track so only the OUTER's own matching End
                // stops the loop; otherwise trailing content after the inner
                // image (here " c") escapes as a sibling paragraph inline
                // instead of folding into the outer alt, matching
                // `infra/newsletter.rs`'s `image_depth` counter on the email
                // side.
                let mut alt = String::new();
                let mut i = start + 1;
                let mut depth: u32 = 1;
                while i < events.len() {
                    match &events[i] {
                        Event::Start(Tag::Image { .. }) => depth += 1,
                        Event::End(TagEnd::Image) => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        Event::Text(t) => alt.push_str(t),
                        Event::Code(c) => alt.push_str(c),
                        // `alt` is a plain-text attribute AND (via the
                        // implicit-figure path) the visible `<figcaption>`,
                        // so math is carried as its markdown source, not as
                        // the `<code>` node. Dropping it deleted the
                        // equation from both surfaces.
                        Event::InlineMath(t) => alt.push_str(&math_source(t, false)),
                        Event::DisplayMath(t) => alt.push_str(&math_source(t, true)),
                        // A line break inside alt is a SPACE — how browsers
                        // and Obsidian flatten it, and the rule
                        // `infra/newsletter.rs` already applies on the email
                        // side. Dropping the break ran a soft-wrapped
                        // sentence together (`Cover art\nby Jane` →
                        // `Cover artby Jane`) in the `alt=` attribute and, via
                        // the implicit-figure path, in the visible
                        // `<figcaption>`. pulldown hands the wrapped line's
                        // trailing spaces to the preceding Text run, so guard
                        // against emitting a second one.
                        Event::SoftBreak | Event::HardBreak => {
                            if !alt.is_empty() && !alt.ends_with(' ') {
                                alt.push(' ');
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                // For wikilink images (`![[file]]` / `![[file|pothole]]`),
                // pulldown-cmark synthesizes text events that aren't always
                // author-intended alt:
                //   - `![[logo.png]]` → text "logo.png" (synthesized from
                //     dest); treated as empty alt.
                //   - `![[logo.png|contain center]]` → text "contain center"
                //     (display-attrs); classified as styling, NOT alt.
                //   - `![[logo.png|width=400]]` → text "width=400" (typed
                //     params); classified as params, NOT alt.
                //   - `![[logo.png|My caption]]` → text "My caption";
                //     genuine alt.
                //
                // Without this classification, `Block::Figure` detection
                // would promote wikilink-image paragraphs with synth-derived
                // "alt" to Figure with bogus figcaptions. The same
                // classifiers (`media::read_image_words` +
                // `parse_pothole_params`) run here.
                //
                // The ORIGINAL pothole text is preserved on
                // `Inline::Image.wikilink_pothole` BEFORE alt-classification
                // consumes it: `dispatch_wikilink_embeds` needs the raw
                // pothole to route `![[v.mp4|width=400]]` → typed video synth
                // with the `width=400` param intact. The pothole is the
                // substring after `|`; pulldown-cmark gives us the
                // synthesized text, so we strip the dest synth case
                // (text == dest_url ⇒ no pothole) and otherwise carry the
                // trimmed alt.
                let is_wikilink_image =
                    matches!(link_type, pulldown_cmark::LinkType::WikiLink { .. });
                let wikilink_pothole: Option<String> = if is_wikilink_image {
                    let dest_str: &str = dest_url;
                    let trimmed = alt.trim();
                    if trimmed.is_empty() || trimmed == dest_str {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                } else {
                    None
                };
                if is_wikilink_image {
                    let dest_str: &str = dest_url;
                    let trimmed = alt.trim().to_string();
                    if trimmed.is_empty() || trimmed == dest_str {
                        // Empty pothole OR pulldown-cmark synthesized
                        // dest_url as text → no author alt.
                        alt.clear();
                    } else {
                        // Width, float side and float size are display data,
                        // never caption text — strip them first so none of
                        // them can leak into `<figcaption>`. The values
                        // themselves are recovered from `wikilink_pothole` by
                        // `dispatch_wikilink_embeds` (with-graph path) or by
                        // `try_promote_to_figure` (no-graph path).
                        let rest = crate::media::read_image_words(&trimmed).caption;
                        if rest.is_empty() {
                            // Only placement and display words: no alt.
                            alt.clear();
                        } else {
                            use crate::resolve::wikilink_dispatch::{
                                parse_pothole_params, PotholeContent,
                            };
                            match parse_pothole_params(&rest) {
                                PotholeContent::Empty | PotholeContent::Params(_) => {
                                    alt.clear();
                                }
                                PotholeContent::WidthToken { rest_alias, .. } => {
                                    alt = rest_alias;
                                }
                                PotholeContent::Alias(text) => {
                                    alt = text;
                                }
                            }
                        }
                    }
                }
                let title_opt = if title.is_empty() {
                    None
                } else {
                    Some(title.to_string())
                };
                let size = match &wikilink_pothole {
                    Some(pothole) => crate::media::split_pixel_size(pothole).1,
                    None if is_wikilink_image => None,
                    None => crate::media::split_alt_pixel_size(&alt).1,
                }
                .map(crate::media::PictureSize::Pixels);
                (
                    Some(Inline::Image {
                        src: Url::unresolved(dest_url.to_string()),
                        alt,
                        title: title_opt,
                        is_wikilink: is_wikilink_image,
                        wikilink_pothole,
                        size,
                    }),
                    i - start + 1,
                )
            }
            // Unmodeled inline container: skip to its End.
            _ => (None, 1),
        },
        // End / unhandled — caller handles.
        _ => (None, 1),
    }
}

/// Collect the children of a `Tag::Item` until the matching `End(Item)`.
///
/// Pulldown-cmark's **tight-list** mode emits item contents as inline
/// events (Text/Code/SoftBreak/inline-tag Start...) DIRECTLY inside
/// `Tag::Item` without wrapping in `Tag::Paragraph`. The plain
/// plain block dispatcher would route those events through
/// [`parse_block`], which drops stray inlines — yielding empty `<li></li>`.
///
/// This helper preserves both modes:
/// - Inline events accumulate into a synthesized [`Block::Paragraph`] that
///   is flushed when a block-level event (Tag::Paragraph, Tag::List,
///   nested Tag::Item, etc.) appears or at the end of the item.
/// - Block-level events are parsed via [`parse_block_with_tag`] (the
///   standard path).
///
/// The renderer recognises a single-paragraph item shape and emits
/// `<li>...inline...</li>` without an inner `<p>`, matching production's
/// tight-list output byte-for-byte.
fn collect_item_blocks(
    events: &[Event<'_>],
    start: usize,
    line_ctx: &LineCtx<'_>,
) -> (Vec<Block>, usize) {
    collect_flow_until(events, start, line_ctx, |e| {
        matches!(e, Event::End(TagEnd::Item))
    })
}

/// [`collect_item_blocks`] for any container whose content is flow content
/// (a list item, a definition): the same inline-vs-block handling, stopping
/// at the event that `is_end` accepts. Returns that event's index.
fn collect_flow_until<F>(
    events: &[Event<'_>],
    start: usize,
    line_ctx: &LineCtx<'_>,
    is_end: F,
) -> (Vec<Block>, usize)
where
    F: Fn(&Event<'_>) -> bool,
{
    let mut out: Vec<Block> = Vec::new();
    let mut pending_inlines: Vec<Inline> = Vec::new();
    let mut pending_at = start;
    let flush = |out: &mut Vec<Block>, pending: &mut Vec<Inline>, at: usize, to: usize| {
        if !pending.is_empty() {
            out.extend(line_ctx.foreign_mark(at..to));
        }
        flush_pending_paragraph(out, pending);
    };
    let mut i = start;
    while i < events.len() {
        if is_end(&events[i]) {
            flush(&mut out, &mut pending_inlines, pending_at, i);
            return (out, i);
        }
        if let Some((inline, advance)) = parse_inline_event(events, i) {
            if let Some(node) = inline {
                if pending_inlines.is_empty() {
                    pending_at = i;
                }
                pending_inlines.push(node);
            }
            i += advance.max(1);
            continue;
        }
        // Block-level event: flush any accumulated inlines, then parse
        // through the standard dispatcher.
        flush(&mut out, &mut pending_inlines, pending_at, i);
        let (block, advance) = parse_block(events, i, line_ctx);
        if let Some(b) = block {
            out.extend(line_ctx.foreign_mark(i..i + advance.max(1)));
            out.push(b);
        }
        i += advance.max(1);
    }
    flush(&mut out, &mut pending_inlines, pending_at, i);
    (out, i)
}

/// Detect a callout marker inside a blockquote and, if found, assemble the
/// entire `Block::Callout` (with body blocks).
///
/// `start` is the event index AFTER `Start(BlockQuote)`. Returns
/// `Some((Block::Callout, end_index))` where `end_index` is the event
/// index of the matching `End(TagEnd::BlockQuote(_))`, so the outer
/// caller can compute the advance. Returns `None` for plain
/// blockquotes (no `[!type]` marker on the first paragraph).
///
/// Detection rule:
/// - The first event must be `Start(Tag::Paragraph)`.
/// - The leading `Event::Text` run (before the first `SoftBreak` or
///   any non-Text inline event) must match `[!<kind>]`, optionally
///   followed by `+` or `-` for foldable callouts, optionally followed
///   by space + inline title.
/// - The kind is canonicalized via [`CalloutKind::from_raw`]; unknown
///   kinds fall back to [`CalloutKind::Note`], keeping the written name.
///
/// Why detection runs on events (not parsed children): the inline
/// parser collapses `SoftBreak` events into `Inline::Text("\n")`, which
/// makes the marker-line vs body-line boundary an embedded `\n` rather
/// than a distinct AST node. Working at the event layer preserves the
/// SoftBreak boundary so we can split "title" (before SoftBreak) from
/// "body" (after SoftBreak) correctly.
fn detect_and_assemble_callout(
    events: &[Event<'_>],
    start: usize,
    line_ctx: &LineCtx<'_>,
) -> Option<(Block, usize)> {
    if !matches!(events.get(start), Some(Event::Start(Tag::Paragraph))) {
        return None;
    }
    // The marker sits in the paragraph's leading run of text.
    let mut leading = String::new();
    let mut i = start + 1;
    while let Some(Event::Text(t)) = events.get(i) {
        leading.push_str(t);
        i += 1;
    }
    if leading.is_empty() {
        return None;
    }

    let (raw_kind, fold, title, _marker_byte_len) = parse_callout_marker(&leading)?;
    let known = CalloutKind::from_raw(raw_kind);
    let unknown_kind = known.is_none().then(|| raw_kind.to_string());
    let kind = known.unwrap_or(CalloutKind::Note);
    // The title is the whole marker line. Inline markup on it (`**name**`, a
    // link) ends the leading text run, so the rest of the line is collected
    // up to the line break and read as plain text: `title` is a `String`.
    let title = title
        .map(|head| {
            let (tail, stop) = collect_inlines_until(events, i, is_line_end);
            i = stop;
            format!("{head}{}", inlines_to_plain_text(&tail)).trim().to_string()
        })
        .filter(|s| !s.is_empty());
    let (title, heading) = match title.as_deref().and_then(split_heading_marker) {
        Some((level, text)) => {
            let (id, legacy_id) = crate::heading::anchor::derived_heading_ids(&[Inline::Text(text.to_string())]);
            let heading = CalloutHeading { level, id: Some(id), legacy_id, numbered_from: None };
            (Some(text.to_string()), Some(heading))
        }
        None => (title, None),
    };

    // With a title, `i` is at the marker line's end; without one, at the
    // first event after the marker in the (still-open) marker paragraph.
    //
    // Three shapes from here:
    //   (A) SoftBreak / HardBreak → body lines continue in the same
    //       Paragraph. Skip the break, then collect inlines until
    //       End(Paragraph). Wrap them in a synthetic Block::Paragraph.
    //   (B) End(Paragraph) immediately → marker-only callout (no body
    //       in the marker paragraph). Skip End(Paragraph).
    //   (C) Another inline event directly after a marker with no space
    //       (`[!note]**x**`): there is no title, and the inlines start
    //       the body paragraph. With a space they were already taken
    //       into the title above.
    let mut body_blocks: Vec<Block> = Vec::new();
    // This match chooses WHERE the callout body starts; it does not collect
    // content. A math event directly after the marker falls into the `_` arm,
    // which starts the body at `i` and hands it to the math-aware
    // collect_inlines_until. Pinned by
    // `callout_title_is_not_truncated_at_the_first_dollar`.
    // allow:math-events-ignored — see above.
    let body_paragraph_start: Option<usize> = match events.get(i) {
        Some(Event::SoftBreak) | Some(Event::HardBreak) => {
            // Skip the break; collect remaining inlines for the body
            // paragraph.
            Some(i + 1)
        }
        Some(Event::End(TagEnd::Paragraph)) => {
            // Marker was the entire paragraph. Skip past End.
            i += 1;
            None
        }
        _ => Some(i),
    };

    if let Some(body_start) = body_paragraph_start {
        // Collect inlines until End(Paragraph) and synthesize a
        // Block::Paragraph for the marker-paragraph body content.
        let (body_inlines, after_para) = collect_inlines_until(events, body_start, |e| {
            matches!(e, Event::End(TagEnd::Paragraph))
        });
        // Skip past End(Paragraph) itself.
        i = after_para + 1;
        // Trim leading whitespace-only Text inlines (e.g. if the
        // line-break Text(" ") leaks through).
        let trimmed_empty = body_inlines.iter().all(|x| match x {
            Inline::Text(t) => t.trim().is_empty(),
            _ => false,
        });
        if !trimmed_empty {
            body_blocks.push(Block::Paragraph(body_inlines));
        }
    }

    // Continue collecting subsequent blocks until End(BlockQuote).
    let (rest, end) = collect_flow_until(events, i, line_ctx, |e| {
        matches!(e, Event::End(TagEnd::BlockQuote(_)))
    });
    body_blocks.extend(rest);
    i = end;

    // `i` now points at `End(BlockQuote)`. Return total event
    // span: outer caller computes `i - start + 1` (where `start` here
    // is the pre-Start-BlockQuote index in the outer scope; but we
    // were called with `start = outer_start + 1`, so the outer
    // caller's `start` correctly indexes the opening `Start(BlockQuote)`).
    // Per the call shape in `parse_block_with_tag` Tag::BlockQuote arm:
    //   `match detect_and_assemble_callout(events, start + 1)`
    //   `Some((block, body_end)) => (Some(block), body_end - start + 1)`
    // we must return `body_end = i` (the `End(BlockQuote)` index).
    let block = Block::Callout {
        kind,
        fold,
        title,
        unknown_kind,
        group: None,
        heading,
        children: body_blocks,
    };
    Some((block, i))
}

/// `### Text` → `(3, "Text")`: the ATX heading marker, one to six `#` and a
/// space, with text after it.
fn split_heading_marker(title: &str) -> Option<(u8, &str)> {
    let hashes = title.len() - title.trim_start_matches('#').len();
    let text = title.get(hashes..)?.strip_prefix(' ')?.trim();
    ((1..=6).contains(&hashes) && !text.is_empty()).then_some((hashes as u8, text))
}

/// Parse the leading text of a callout-shaped paragraph.
///
/// Accepts text shaped like `[!kind] title text…`, `[!kind]+ title`,
/// `[!kind]-`, etc. Returns:
/// - `raw_kind` — the kind identifier verbatim (lowercased on
///   canonicalization, not here).
/// - `fold` — `Some(Fold::Open)` for `+`, `Some(Fold::Closed)` for `-`,
///   `None` otherwise.
/// - `title` — `Some(title_text)` when text follows the marker (space
///   separator consumed); `None` when the marker is the entire string.
///   Title may be empty (`""`) if author wrote `[!note] ` with trailing
///   whitespace only — caller treats empty as None.
/// - `marker_byte_len` — number of bytes from the start of `text` that
///   constituted the marker + the single separator space (if any). The
///   caller slices `&text[marker_byte_len..]` to recover trailing body
///   text that should stay in the paragraph (multi-line callouts where
///   pulldown-cmark concatenated lines).
fn parse_callout_marker(text: &str) -> Option<(&str, Option<Fold>, Option<&str>, usize)> {
    let after_open = text.strip_prefix("[!")?;
    let close_offset = after_open.find(']')?;
    let raw_kind = after_open.get(..close_offset)?;
    if raw_kind.is_empty() || raw_kind.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    // Offset within `text` immediately after the `]`.
    let after_bracket_offset = 2 + close_offset + 1;
    let rest = text.get(after_bracket_offset..)?;

    let (fold, after_fold_offset) = match rest.chars().next() {
        Some('+') => (Some(Fold::Open), after_bracket_offset + 1),
        Some('-') => (Some(Fold::Closed), after_bracket_offset + 1),
        _ => (None, after_bracket_offset),
    };

    let rest_after_fold = text.get(after_fold_offset..)?;
    let (title, marker_byte_len) = if rest_after_fold.is_empty() {
        // Marker only, no title segment.
        (None, after_fold_offset)
    } else if let Some(remainder) = rest_after_fold.strip_prefix(' ') {
        // ` title text…` — title is everything in this coalesced
        // leading-text string. Pulldown-cmark splits line breaks into
        // SoftBreak inlines, so this Text inline never contains
        // newlines; the title is bounded by the next non-Text inline.
        let title_str = remainder;
        let consumed = after_fold_offset + 1 + remainder.len();
        (Some(title_str), consumed)
    } else {
        // No separator after marker but more text follows (e.g.
        // `[!note]+body` with no space). Treat as no title; keep the
        // text intact.
        (None, after_fold_offset)
    };

    Some((raw_kind, fold, title, marker_byte_len))
}

/// If `events[i]` is an inline-level event, parse it via the existing
/// [`parse_inline`] machinery and return `(inline, advance)`. Returns
/// `None` for block-level events, end tags, or anything the inline
/// dispatcher doesn't own — letting the caller fall back to the block
/// path.
fn parse_inline_event(events: &[Event<'_>], i: usize) -> Option<(Option<Inline>, usize)> {
    match &events[i] {
        Event::Text(_)
        | Event::Code(_)
        | Event::Html(_)
        | Event::InlineHtml(_)
        | Event::SoftBreak
        | Event::HardBreak
        // Math and footnote markers are inline LEAVES. This whitelist is the
        // ONLY way they reach `parse_inline` from `collect_item_blocks` (its
        // sole caller), so omitting one deletes it in LIST ITEMS while the
        // same construct in a paragraph still looks fine — a wiring failure a
        // mechanism test cannot see. Table cells/blockquotes take other
        // routes (tests/math_parsing.rs). The Start-tag arm below carries the
        // same obligation for inline CONTAINERS, where a miss does worse than
        // delete: the unknown tag flushes the pending inlines, splitting one
        // item into two paragraphs (measured on `- ~~gone~~ stays`, which
        // rendered `<li><p>gone</p><p> stays</p></li>`).
        | Event::InlineMath(_)
        | Event::DisplayMath(_)
        | Event::FootnoteReference(_)
        // Task markers reach the AST ONLY through this arm — they occur
        // exclusively inside `Tag::Item`, whose content is collected by
        // `collect_item_blocks`, whose sole inline route is this function.
        // Omitting it deletes every checkbox in the document.
        | Event::TaskListMarker(_) => Some(parse_inline(events, i)),
        Event::Start(tag) => match tag {
            Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Link { .. }
            | Tag::Image { .. } => Some(parse_inline(events, i)),
            _ => None,
        },
        _ => None,
    }
}

/// Drain `pending_inlines` into a [`Block::Paragraph`] appended to `out`,
/// unless it's empty. No-op when there are no pending inlines.
fn flush_pending_paragraph(out: &mut Vec<Block>, pending_inlines: &mut Vec<Inline>) {
    if !pending_inlines.is_empty() {
        out.push(Block::Paragraph(std::mem::take(pending_inlines)));
    }
}

/// Post-parse pass: disambiguate duplicate heading IDs by appending `-1`,
/// `-2`, … to the slug, in the order the headings will appear ON THE PAGE.
///
/// Mirrors the `id_counts: HashMap<String, usize>` behavior in moss-build's
/// markdown pipeline:
///
/// - First occurrence of slug `foo` keeps id `foo`; counter starts at 1.
/// - Second occurrence becomes `foo-1`; counter becomes 2.
/// - Third occurrence becomes `foo-2`; counter becomes 3.
///
/// **Render order, not source order.** [`super::render::render_document`]
/// emits the body first — the FIRST definition of every footnote label
/// emitting nothing, because [`super::footnotes::render_section`] hoists it
/// to the end of the page — and then the endnote section, in first-reference
/// order (a third ordering, agreeing with neither of the other two).
/// Numbering in source order therefore handed the bare slug to a heading
/// that renders LAST: `[^a]: ## Notes` written above a body `## Notes`
/// published `id="notes"` inside the endnote list and `id="notes-1"` on the
/// visible section, while `[[Note#Notes]]` — slugged from heading text with
/// no counter — kept pointing at `#notes`.
///
/// Headings whose base slug is `None` (not expected, but
/// safe-guarded) are left untouched.
fn assign_heading_id_suffixes(blocks: &mut [Block]) {
    let mut id_counts: HashMap<String, usize> = HashMap::new();
    let mut legacy_counts: HashMap<String, usize> = HashMap::new();
    let mut slots = heading_id_slots(blocks);
    // Replay the numbering the earlier id rule gave every heading, so the
    // alias is exactly the id a stored link carries.
    for slot in slots.iter_mut() {
        let mut old = slot.legacy_id.take().or_else(|| slot.id.clone());
        disambiguate_heading_id(&mut old, &mut legacy_counts);
        let base = slot.id.clone();
        let place = disambiguate_heading_id(slot.id, &mut id_counts);
        *slot.numbered_from = base.zip(place).map(|(from, place)| HeadingNumber { from, place });
        *slot.legacy_id = old.filter(|o| Some(o) != slot.id.as_ref());
    }
    // An alias that is another heading's id would duplicate it: that id
    // belongs to the heading, not the alias.
    let live: HashSet<String> = slots.iter().filter_map(|s| s.id.clone()).collect();
    for slot in slots.iter_mut() {
        if slot.legacy_id.as_ref().is_some_and(|l| live.contains(l)) {
            *slot.legacy_id = None;
        }
    }
}

/// Drop every heading's id, so the renderer emits no `id` and no permalink
/// anchor. For a document that is injected beside other pages' headings (the
/// footer), where an id would collide with the page's own.
pub fn clear_heading_ids(doc: &mut Document) {
    for slot in heading_id_slots(&mut doc.blocks) {
        *slot.id = None;
        *slot.legacy_id = None;
        *slot.numbered_from = None;
    }
}

/// Move every heading one level down when any is at level 1, so a document
/// drawn inside another page adds no second top-level heading to it and keeps
/// its own outline. Level 6 stays at 6.
pub(crate) fn demote_level_one_headings(doc: &mut Document) {
    let mut slots = heading_id_slots(&mut doc.blocks);
    if slots.iter().any(|slot| *slot.level == 1) {
        for slot in &mut slots {
            *slot.level = (*slot.level + 1).min(6);
        }
    }
}

/// Every heading's id slot, in the order the headings appear on the rendered
/// page: the body first, then each hoisted endnote in endnote order.
/// Every heading id on the page, the fragments' included.
pub(crate) fn heading_ids(blocks: &mut [Block]) -> HashSet<String> {
    heading_id_slots(blocks).into_iter().filter_map(|slot| slot.id.clone()).collect()
}

fn heading_id_slots(blocks: &mut [Block]) -> Vec<HeadingSlot<'_>> {
    // Built BEFORE the mutable walk, which it cannot borrow alongside: a
    // note's number is the order `render_section` emits the `<li id="fn-N">`s.
    let index = FootnoteIndex::build(blocks);

    let mut body: Vec<HeadingSlot<'_>> = Vec::new();
    let mut notes: Vec<(String, Vec<HeadingSlot<'_>>)> = Vec::new();
    let mut hoisted: HashSet<String> = HashSet::new();
    let scope = HoistScope {
        document_notes: &index,
        in_shortcode: false,
    };
    collect_heading_id_slots(blocks, &mut body, &mut hoisted, &mut notes, scope);

    // Stable sort into endnote order. A label the index doesn't own is
    // impossible today (every defined label is numbered); if one ever
    // appears it keeps its document position, at the end.
    notes.sort_by_key(|(label, _)| index.number(label).unwrap_or(usize::MAX));
    body.extend(notes.into_iter().flat_map(|(_, slots)| slots));
    body
}

/// A heading's id and the id it had before punctuation was dropped from ids.
struct HeadingSlot<'a> {
    level: &'a mut u8,
    id: &'a mut Option<String>,
    legacy_id: &'a mut Option<String>,
    numbered_from: &'a mut Option<HeadingNumber>,
}

/// Apply the `-N` suffix rule to one heading id slot; the N it added, if any.
fn disambiguate_heading_id(id: &mut Option<String>, id_counts: &mut HashMap<String, usize>) -> Option<usize> {
    let slug = id.clone()?;
    let count = *id_counts.entry(slug.clone()).or_insert(0);
    id_counts.insert(slug.clone(), count + 1);
    (count > 0).then(|| {
        *id = Some(format!("{slug}-{count}"));
        count
    })
}

/// Collect a mutable handle to every heading id in the tree, bucketed by
/// WHERE the renderer puts it: `body` in document order, and one bucket per
/// hoisted footnote definition so the caller can order those the way
/// `render_section` emits them.
///
/// `hoisted` records which labels have had their first definition seen, in
/// document order — the same rule [`super::footnotes::Definitions`] uses to
/// pick the definition whose body the endnote renders. A REPEAT
/// definition of a label is not hoisted (it renders in place), so its
/// headings stay in the surrounding bucket.
/// Where the walk currently is, for deciding whether a footnote definition
/// will be HOISTED to the endnote section (so its headings are numbered after
/// the whole body) or rendered IN PLACE (so they are numbered where they sit).
///
/// Two independent reasons a definition is not hoisted, and both must be
/// checked or the id order inverts against the DOM:
///
/// 1. The document index doesn't own the label. `footnotes::is_hoisted`
///    answers from a map built only from the index's entries, and that index
///    is exactly `document_notes`. A repeat definition of an already-defined
///    label is left in place by the renderer.
/// 2. The walk is inside a shortcode body. `footnotes::Definitions`
///    stops at shortcode bodies, so a `[^x]: …` written inside a `:::grid`
///    cell is never collected, never numbered, and never hoisted — it renders
///    in the cell. Bucketing it as an endnote would number a grid heading
///    after the body even though it renders before it.
#[derive(Clone, Copy)]
struct HoistScope<'a> {
    /// The document's footnotes; a label it does not number is never hoisted.
    document_notes: &'a FootnoteIndex,
    /// Whether the walk is inside a `:::grid` cell or `:::hero` overlay.
    in_shortcode: bool,
}

impl HoistScope<'_> {
    /// Whether a definition of `label` here becomes an endnote. Consumes the
    /// first-wins claim on `hoisted` only when it genuinely hoists, so a
    /// repeat definition later in the body is still judged on its own terms.
    fn hoists(&self, label: &str, hoisted: &mut HashSet<String>) -> bool {
        if self.in_shortcode {
            return false;
        }
        if self.document_notes.number(label).is_none() {
            return false;
        }
        hoisted.insert(label.to_string())
    }

    /// The same scope, entering a shortcode body.
    fn inside_shortcode(self) -> Self {
        Self {
            in_shortcode: true,
            ..self
        }
    }
}

fn collect_heading_id_slots<'a>(
    blocks: &'a mut [Block],
    sink: &mut Vec<HeadingSlot<'a>>,
    hoisted: &mut HashSet<String>,
    notes: &mut Vec<(String, Vec<HeadingSlot<'a>>)>,
    scope: HoistScope<'_>,
) {
    for block in blocks.iter_mut() {
        match block {
            Block::Heading { level, id, legacy_id, numbered_from, .. } => sink.push(HeadingSlot { level, id, legacy_id, numbered_from }),
            Block::FootnoteDefinition { label, children } => {
                let label = label.clone();
                // A definition is bucketed as an endnote only when the
                // renderer will actually hoist it — `footnotes::is_hoisted`
                // only ever hoists labels the document index owns, and the
                // index is exactly `document_notes`. Deciding from `hoisted` alone put
                // a definition the renderer leaves IN PLACE into a bucket
                // that is numbered after the whole body, so a heading that
                // renders first was numbered last.
                if scope.hoists(&label, hoisted) {
                    let mut note_sink: Vec<HeadingSlot<'a>> = Vec::new();
                    collect_heading_id_slots(children, &mut note_sink, hoisted, notes, scope);
                    notes.push((label, note_sink));
                } else {
                    collect_heading_id_slots(children, sink, hoisted, notes, scope);
                }
            }
            // Every container whose children render into the SAME page
            // shares one id counter, or the page emits duplicate DOM ids and
            // `#slug` resolves to whichever copy the browser meets first.
            // LinkCard counts: it is the compound-link grid cell, and its
            // children include headings.
            Block::Callout { heading, children, .. } => {
                if let Some(CalloutHeading { level, id, legacy_id, numbered_from }) = heading {
                    sink.push(HeadingSlot { level, id, legacy_id, numbered_from });
                }
                collect_heading_id_slots(children, sink, hoisted, notes, scope);
            }
            Block::BlockQuote(children)
            | Block::DefinitionList(children)
            | Block::DefinitionDefinition(children)
            | Block::LinkCard { children, .. } => {
                collect_heading_id_slots(children, sink, hoisted, notes, scope);
            }
            Block::List { items, .. } => {
                for item in items.iter_mut() {
                    collect_heading_id_slots(item, sink, hoisted, notes, scope);
                }
            }
            Block::Shortcode(sc) => match sc {
                // Grid cells and the Hero overlay are typed `Vec<Block>`
                // and rendered into this page. Each is parsed by a
                // RECURSIVE `parse_fragment_with_config`, which is told to
                // skip `assign_heading_id_suffixes` precisely so they arrive
                // here holding un-disambiguated base slugs — this walk is the
                // page's only numbering pass. When the nested parse numbered
                // too, a cell with two `## Notes` arrived as `notes` /
                // `notes-1` and got suffixed a second time, yielding a
                // duplicate `notes-1` and an impossible `notes-1-1`.
                Shortcode::Grid(args) => {
                    for cell in args.cells.iter_mut() {
                        collect_heading_id_slots(cell, sink, hoisted, notes, scope.inside_shortcode());
                    }
                }
                Shortcode::Block(args) => {
                    collect_heading_id_slots(&mut args.body, sink, hoisted, notes, scope.inside_shortcode());
                }
                Shortcode::Hero(args) => {
                    collect_heading_id_slots(&mut args.overlay, sink, hoisted, notes, scope.inside_shortcode());
                }
                // No block children: Buttons/Gallery carry typed item lists,
                // Form fields are parsed out, and Recent's fallback is unparsed
                // markdown.
                Shortcode::Buttons(_)
                | Shortcode::Gallery(_)
                | Shortcode::Recent(_) | Shortcode::Form(_) => {}
            },
            // Deliberately exhaustive, no `_` arm: these carry no block
            // children, and the next `Block` variant that gains a
            // `Vec<Block>` must fail to compile HERE rather than silently
            // leak duplicate ids onto the page.
            Block::Paragraph(_) | Block::DefinitionTitle(_)
            | Block::CodeBlock { .. }
            | Block::Table { .. }
            | Block::ThematicBreak
            | Block::SourceMark { .. } | Block::BlockId(_)
            | Block::Figure { .. }
            | Block::Embed(_)
            | Block::Other(_) => {}
        }
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
