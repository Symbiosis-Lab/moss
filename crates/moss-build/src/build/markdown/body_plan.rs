//! The emitted body, segmented at the structural boundaries a later phase
//! needs — recorded BY the serializer, never discovered by scanning it.
//!
//! # Why this exists
//!
//! Two structural decisions about a page's body cannot be made while that page
//! renders, because both need facts that only exist once every page has parsed:
//!
//! - **Grid cells.** `:::grid` cells that link to a collection become cards
//!   showing the LINKED page's title, cover and child count.
//! - **The folder-cover column.** A `cover:`-bearing folder home renders
//!   "book-open": cover media on the left, the lede in a narrow column on the
//!   right. Everything past the lede has to be released back to full width, as
//!   a sibling AFTER the cover row.
//!
//! Before this module existed, both were answered by re-parsing the page's own rendered HTML
//! with regexes and a hand-rolled `<div>`-depth counter. That is what produced
//! a regression where a byte cursor advanced past a multi-byte character aborted the
//! build (`start byte index 66 is not a char boundary; it is inside '在'`), and
//! the release point could only ever be a literal `.moss-grid` match, so a
//! long-form article with no grid stayed in the ~20-character column forever.
//!
//! [`render_segmented`] fixes both at the root: it serializes the typed
//! `Document` one top-level block at a time and keeps the pieces. The
//! structural decisions are then made on typed [`Block`]s
//! ([`lede_end`], [`crate::build::render::grid_cells`]) and the string work is
//! reduced to concatenating pieces that were well-formed the moment they were
//! emitted. No cursor to walk, no tags to re-match, no balance to guess.
//!
//! # Invariant
//!
//! `BodyPlan::to_html()` is byte-identical to
//! `moss_core::ast::render_document(doc, hooks)` for the same inputs. This is
//! true by construction (the plan holds exactly the renderer's output, cut at
//! block boundaries) and is the falsifier the whole design rests on — see
//! `body_plan_tests::plan_reassembles_to_render_document_output`.

mod sections;
pub use sections::{HeadingName, SectionEmission, SectionPart};

use moss_core::ast::{
    grid_parts::TileKind, Block, Document, FormAction, FormShortcode, GridCellParts, GridParts, GridShortcode, RenderHooks,
    Shortcode,
};

/// Where a page's place-map locator goes, chosen once per page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocatorPlacement {
    /// In the page masthead, after the byline: pages that are not articles.
    Masthead,
    /// In the body, immediately before the first text block, where the
    /// horizontal float sits beside that text. A body with no text block
    /// takes the end of the body instead, as a block of its own.
    BeforeText,
    /// Heading the page's facts column, drawn with the facts rather than
    /// inserted into the body.
    Facts,
    /// In the body, immediately after the first text block, as a block of its
    /// own: vertical typesetting, where the author's words are read first.
    AfterText,
}

/// A page's emitted body, kept in the pieces the serializer produced it in.
#[derive(Debug, Clone, Default)]
pub struct BodyPlan {
    /// Segments in emission order. Concatenating every segment's HTML
    /// reproduces the whole body.
    pub segments: Vec<BodySegment>,
    /// How many LEADING segments belong inside the narrow folder-cover column.
    /// `segments.len()` means "the whole body stays in the column" (the
    /// behavior for a page whose body never reaches a release point).
    ///
    /// A segment index rather than a byte offset on purpose: each side of the
    /// split is serialized independently, so neither can end mid-element and
    /// the question `html_prefix_is_balanced` existed to answer never arises.
    pub lede_segments: usize,
    /// How many LEADING segments come before the body's first text block (a
    /// paragraph, list, definition list or blockquote) — see [`first_text_block`]. `0` when
    /// the first segment already opens with one, which is also the fallback
    /// for a body with no text block at all: nothing to skip past, so an
    /// insertion lands at the very front, same place moss has always put a
    /// place-map locator on a body it cannot subdivide further.
    pub first_text_segments: usize,
    /// How many LEADING segments end with the body's first text block: the
    /// insertion point for a locator that follows the opening text (vertical
    /// typesetting). Equal to [`first_text_segments`] when the body has no
    /// text block.
    ///
    /// [`first_text_segments`]: BodyPlan::first_text_segments
    pub after_first_text_segments: usize,
    /// Whether the body has a text block at all (see [`first_text_segments`]).
    ///
    /// [`first_text_segments`]: BodyPlan::first_text_segments
    pub has_text: bool,
    /// Each heading's anchor and the name it shares with headings of the same
    /// name (the id it is numbered from, else its own), in document order.
    pub heading_names: Vec<sections::HeadingName>,
}

/// One piece of the emitted body.
#[derive(Debug, Clone)]
pub enum BodySegment {
    /// Verbatim HTML for one or more consecutive top-level blocks.
    Html(String),
    /// One `:::grid` block, kept typed so cell enhancement is a match on
    /// `Vec<Block>` rather than a pattern-match on markup.
    Grid(GridEmission),
    /// One inline `:::subscribe` form, kept typed because its hidden `scope`
    /// depends on the site's language sections, which exist only after every
    /// page has parsed. `email::stamp_inline_subscribe_scopes` re-renders it.
    Subscribe(SubscribeEmission),
    /// A heading over nothing but folder embeds, dropped with them when they
    /// all list nothing.
    Section(SectionEmission),
}

/// An inline `:::subscribe` form as its typed arguments and the HTML they
/// rendered to.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubscribeEmission {
    pub args: FormShortcode,
    pub html: String,
    /// The id of the text that names the form's email input, when there is one.
    pub labelled_by: Option<String>,
    /// The id of the members notice above the form, kept when the form is
    /// rendered again with its section's scope.
    pub members_lead: Option<String>,
    /// The id prefix of the form's own elements, kept the same way.
    pub form_id: String,
}

/// A `:::grid` block as both the HTML that was emitted and the typed cells it
/// was emitted from.
#[derive(Debug, Clone)]
pub struct GridEmission {
    /// The opener the serializer wrote, reused verbatim so `data-columns`, the
    /// ratio `style=`, `data-width` and `data-source-range` survive any cell
    /// substitution.
    pub open_tag: String,
    /// The author's `{.class}` list, read from the typed shortcode args. This
    /// is how the `no-cards` opt-out is detected — not by substring-matching
    /// the serialized opening tag.
    pub classes: String,
    /// `:::grid {collage}` with a count the collage takes.
    pub collage: bool,
    /// `{rows=equal}`, which [`GridParts::assemble`] counts the cards' parts for.
    pub equal_rows: bool,
    /// The `sizes=` a card's cover takes in one of this grid's cells.
    pub cell_sizes: String,
    pub cells: Vec<GridCellEmission>,
}

/// One grid cell: the classifier's typed input plus the pieces it serialized
/// to.
#[derive(Debug, Clone)]
pub struct GridCellEmission {
    /// The cell's typed content — the ONLY input to cell classification.
    /// Emptied by [`replace`], so a pass can never re-classify markup an
    /// earlier pass generated as if it were the author's content.
    ///
    /// [`replace`]: GridCellEmission::replace
    pub blocks: Vec<Block>,
    /// The cell's content and its card-chrome decision, as the serializer
    /// produced them. Used verbatim whenever the cell is not replaced, so a
    /// grid that resolves to nothing is byte-identical to an unenhanced render.
    pub parts: GridCellParts,
}

impl GridCellEmission {
    /// The cell's rendered content without its card chrome.
    ///
    /// A pass that re-wraps the cell — an internal-link cell becomes one big
    /// `<a class="moss-grid-card">` — needs the content, not the wrapper.
    pub fn inner(&self) -> &str {
        &self.parts.inner
    }

    /// Swap this cell for final markup that brings its own chrome (a
    /// collection card, a link preview). In a collage the card is a picture
    /// tile when it shows a cover, and a text tile when it does not.
    pub fn replace(&mut self, html: String, has_cover: bool) {
        self.blocks.clear();
        self.parts.replace(html);
        if self.parts.tile.is_some() {
            self.parts.tile = Some(if has_cover { TileKind::Picture } else { TileKind::Text });
        }
    }
}

impl GridEmission {
    /// The grid's HTML as the serializer emitted it, including the trailing
    /// newline `render_block`'s `Shortcode` arm appends.
    pub fn to_html(&self) -> String {
        let cells: Vec<String> = self.cells.iter().map(|c| c.parts.to_html()).collect();
        format!("{}\n", GridParts::assemble(&self.open_tag, &cells, self.equal_rows))
    }

    /// True when the author opted this grid out of collection-card conversion
    /// with `{.no-cards}`. Authors use it for navigation grids and
    /// mixed-content splits whose cells happen to contain internal links.
    ///
    /// Read from the typed class list, so a class that merely *contains* the
    /// token (`.no-cards-please`) does not opt out — which the old
    /// `grid_opener.contains("no-cards")` substring test could not tell apart.
    pub fn no_cards(&self) -> bool {
        self.classes.split_whitespace().any(|c| c == "no-cards")
    }

    /// True when the author asked for SUMMARY cards with `{summary}` (the
    /// extractor files the flag as this class, so `{.summary}` reads the same).
    ///
    /// Read the same way `no_cards` is — token-exact, off the typed class
    /// list — because fence classes are one vocabulary, not a grab bag of
    /// ad-hoc string tests. The variant replaces the grid's whole container
    /// (see `render::grid_cells::apply_summary_grids`), so nothing downstream
    /// reads this off the emitted opener.
    pub fn summary(&self) -> bool {
        self.classes.split_whitespace().any(|c| c == "summary")
    }
}

impl BodySegment {
    fn map_html(&mut self, f: &dyn Fn(&str) -> String) {
        match self {
            BodySegment::Html(s) => *s = f(s),
            BodySegment::Grid(g) => {
                g.open_tag = f(&g.open_tag);
                for cell in &mut g.cells {
                    cell.parts.inner = f(&cell.parts.inner);
                }
            }
            BodySegment::Subscribe(s) => s.html = f(&s.html),
            BodySegment::Section(s) => s.map_html(f),
        }
    }

    /// This segment's HTML.
    pub fn html(&self) -> std::borrow::Cow<'_, str> {
        match self {
            BodySegment::Html(s) => std::borrow::Cow::Borrowed(s),
            BodySegment::Grid(g) => std::borrow::Cow::Owned(g.to_html()),
            BodySegment::Subscribe(s) => std::borrow::Cow::Borrowed(&s.html),
            BodySegment::Section(s) => std::borrow::Cow::Owned(s.to_html()),
        }
    }
}

impl BodyPlan {
    /// A plan for a body that was rendered elsewhere (a synthesized page, a
    /// fragment render, a test). One opaque segment, nothing to release.
    pub fn opaque(html: String) -> Self {
        Self {
            segments: vec![BodySegment::Html(html)],
            lede_segments: 1,
            first_text_segments: 0,
            after_first_text_segments: 0,
            has_text: false,
            heading_names: Vec::new(),
        }
    }

    /// The whole body.
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            out.push_str(&seg.html());
        }
        out
    }

    /// Split the body into `(lede, rest)` at [`lede_segments`].
    ///
    /// Both sides are whole segments, so neither can end inside an element and
    /// `lede + rest == to_html()` always. That is the property the deleted
    /// `html_prefix_is_balanced` byte-walker existed to guess at.
    ///
    /// [`lede_segments`]: BodyPlan::lede_segments
    pub fn split_at_lede(&self) -> (String, String) {
        let join = |segs: &[BodySegment]| -> String {
            segs.iter().map(|s| s.html().into_owned()).collect()
        };
        let cut = self.lede_segments.min(self.segments.len());
        (join(&self.segments[..cut]), join(&self.segments[cut..]))
    }

    /// Read every emitted piece, in the order [`map_html`] rewrites them.
    ///
    /// [`map_html`]: BodyPlan::map_html
    pub fn for_each_html(&self, f: &mut dyn FnMut(&str)) {
        for seg in &self.segments {
            match seg {
                BodySegment::Html(s) => f(s),
                BodySegment::Grid(g) => {
                    f(&g.open_tag);
                    for cell in &g.cells {
                        f(&cell.parts.inner);
                    }
                }
                BodySegment::Subscribe(s) => f(&s.html),
                BodySegment::Section(s) => s.for_each_html(f),
            }
        }
    }

    /// Rewrite every emitted piece with `f`.
    ///
    /// Used for the per-page HTML fixups that run after rendering
    /// (`sweep_unresolved_hrefs`, `adjust_relative_paths_for_pretty_urls`).
    /// Both rewrite an attribute value inside a single element, so applying
    /// them piecewise is equivalent to applying them to [`to_html`] — and it
    /// keeps the pieces authoritative instead of letting a second flat string
    /// drift away from them.
    ///
    /// [`to_html`]: BodyPlan::to_html
    pub fn map_html(&mut self, f: &dyn Fn(&str) -> String) {
        for seg in &mut self.segments {
            seg.map_html(f);
        }
    }

    /// [`map_html`] with `expand` for the folder embeds: a section whose embeds
    /// all expand to nothing is left out, and the ids of those left out are
    /// returned, each with whether a kept heading of the same name answers its
    /// anchor. No heading left changes its id; a kept heading of the same
    /// name also answers a dropped one's anchor, so `#posts` still lands on
    /// the first "Posts" the page shows.
    ///
    /// [`map_html`]: BodyPlan::map_html
    pub fn expand_html(&mut self, expand: &dyn Fn(&str) -> String) -> Vec<(String, bool)> {
        let mut dropped = Vec::new();
        let mut at = 0;
        while let Some(seg) = self.segments.get_mut(at) {
            let BodySegment::Section(section) = seg else {
                seg.map_html(expand);
                at += 1;
                continue;
            };
            if !section.settle(expand, &mut dropped) {
                at += 1;
                continue;
            }
            dropped.extend(section.id.clone());
            self.segments.remove(at);
            for cut in [&mut self.lede_segments, &mut self.first_text_segments, &mut self.after_first_text_segments] {
                if *cut > at {
                    *cut -= 1;
                }
            }
        }
        let answered = sections::answered_by_namesakes(&self.heading_names, &dropped);
        for (kept, alias) in &answered {
            self.map_html(&|html| sections::add_heading_alias(html, kept, alias));
        }
        dropped.into_iter().map(|id| { let is_answered = answered.iter().any(|(_, alias)| *alias == id); (id, is_answered) }).collect()
    }

    /// Every inline subscribe form in the body, for the Reduce pass that
    /// stamps their scope.
    pub fn subscribe_forms_mut(&mut self) -> impl Iterator<Item = &mut SubscribeEmission> {
        self.segments.iter_mut().filter_map(|s| match s {
            BodySegment::Subscribe(e) => Some(e),
            _ => None,
        })
    }

    /// Put `html` in front of the body, inside the cover column.
    ///
    /// The one caller is the auto-injected `<h1 class="moss-article-title">`,
    /// which runs at parse time — before `render/html.rs` ever reads
    /// `first_text_segments` to place the locator. A page it fires on CAN
    /// also take the cover branch — a term-claiming leaf with its own
    /// `cover:` renders book-open too (`render/html.rs`) — so `lede_segments`
    /// moving here is exactly what keeps the injected title inside the lede
    /// that ends up beside the cover, not past it. `first_text_segments`
    /// moves the same way, for the same reason: every existing segment
    /// index, including the one the locator is waiting to be inserted
    /// before, shifts by one.
    pub fn prepend_html(&mut self, html: String) {
        self.segments.insert(0, BodySegment::Html(html));
        self.lede_segments += 1;
        self.first_text_segments += 1;
        self.after_first_text_segments += 1;
    }

    /// Put `html` after the body, inside the cover column when the whole body
    /// is. No-op for an empty fragment.
    pub fn append_html(&mut self, html: String) {
        if html.is_empty() {
            return;
        }
        if self.lede_segments >= self.segments.len() {
            self.lede_segments += 1;
        }
        self.segments.push(BodySegment::Html(html));
    }

    /// Insert the place-map locator `html` into the body at `placement`:
    /// immediately before the body's first text block (a paragraph, list or
    /// blockquote), or immediately after it. A leading heading, rule or media
    /// block (figure, table, code block, another shortcode) stays above it at
    /// full width, simply by virtue of coming first in the emitted HTML. A
    /// body with no text block takes its end, unfloated, so a locator never
    /// sits above a leading picture with an empty band beside it; the first
    /// text block is a top-level one: a paragraph wrapped in a fenced div is
    /// not recognised. [`LocatorPlacement::Masthead`] and
    /// [`LocatorPlacement::Facts`] insert nothing.
    ///
    /// `idx <= lede_segments` moves `lede_segments` the same way
    /// [`prepend_html`] always does: an insertion landing inside (or right
    /// at the edge of) the cover column keeps that column's boundary
    /// correct. An insertion past the lede (the text block sits in a
    /// full-width trailer, e.g. after a release-triggering grid) leaves
    /// `lede_segments` alone, since the locator lands in the trailer with
    /// it.
    ///
    /// No-op for an empty fragment, same guard [`prepend_html`] uses.
    ///
    /// [`prepend_html`]: BodyPlan::prepend_html
    pub fn insert_locator(&mut self, html: String, placement: LocatorPlacement) {
        let after_text = match placement {
            LocatorPlacement::Masthead | LocatorPlacement::Facts => return,
            LocatorPlacement::BeforeText => false,
            LocatorPlacement::AfterText => true,
        };
        if html.is_empty() {
            return;
        }
        let (at, html) = if after_text {
            (self.after_first_text_segments, html)
        } else if self.has_text {
            (self.first_text_segments, html)
        } else {
            (self.segments.len(), crate::build::place_map::unfloat_locator(&html))
        };
        let idx = at.min(self.segments.len());
        self.segments.insert(idx, BodySegment::Html(html));
        if idx <= self.lede_segments {
            self.lede_segments += 1;
        }
        // A cut at or past an insertion in front of it moves with its segment.
        if !after_text && self.after_first_text_segments >= idx {
            self.after_first_text_segments += 1;
        }
    }
}

/// Index into `blocks` where the narrow folder-cover column ends.
///
/// The cover thumbnail sits beside the *lede*; content past it has half the
/// viewport empty to its right, which is exactly what a real long-form
/// article once did with no release point to fall back on.
/// Release happens at whichever comes first:
///
/// - a block that is inherently full-width — `:::grid`, `:::gallery`, a table,
///   or a figure carrying a non-`body` width token;
/// - the end of the lede — the first heading that follows at least one
///   paragraph, i.e. where the intro stops and the article proper starts.
///
/// `blocks.len()` when neither is found: a body that is nothing but a short
/// intro belongs beside the cover in its entirety.
///
/// A body with no headings, no tables and no shortcodes stays in the column;
/// closing that case needs a length-based release point, which would change
/// existing sites' typography and wants a visual review first.
pub fn lede_end(blocks: &[Block]) -> usize {
    let mut seen_paragraph = false;
    for (i, block) in blocks.iter().enumerate() {
        if is_full_width_block(block) {
            return i;
        }
        match block {
            Block::Heading { .. } if seen_paragraph => return i,
            Block::Paragraph(_) => seen_paragraph = true,
            _ => {}
        }
    }
    blocks.len()
}

/// Index into `blocks` of the body's first text block — a paragraph, list,
/// definition list or blockquote — the place-map locator's insertion point (see
/// `render::credits`). `None` when the body has none: every block is a
/// heading, a rule, or media (a figure, a table, a code block, or a
/// shortcode like `:::grid`/`:::gallery`).
///
/// Unlike [`lede_end`], this walks the WHOLE body rather than stopping at
/// the first release point — a leading heading or wide figure is exactly
/// what the locator must be skipped past, not a boundary of its own. A
/// callout (`> [!note]`) never matches the `Block::BlockQuote` arm: the
/// parser already promotes that syntax to its own `Block::Callout` at parse
/// time, so there is nothing here for it to reach.
pub fn first_text_block(blocks: &[Block]) -> Option<usize> {
    blocks.iter().position(is_text_block)
}

fn is_text_block(block: &Block) -> bool {
    match block {
        // A paragraph holding only pictures renders as a picture, and the
        // locator's float must not start beside or over it.
        Block::Paragraph(inlines) => !inlines.iter().all(|inline| match inline {
            moss_core::ast::Inline::Image { .. } | moss_core::ast::Inline::LineBreak => true,
            moss_core::ast::Inline::Text(text) => text.trim().is_empty(),
            _ => false,
        }),
        Block::List { .. } | Block::DefinitionList(_) | Block::BlockQuote(_) => true,
        _ => false,
    }
}

/// Whether a raw HTML node is a folder-embed marker. The one predicate every
/// folder-embed decision in the page planner goes through.
pub fn is_folder_embed(html: &str) -> bool {
    html.contains(moss_core::resolve::embed_renderer::folder_list::MARKER_FOLDER_LIST)
}

/// The opening content that holds the page's eager slot.
pub enum Opening<'a> {
    /// An image node, returned as the node itself so the render can tell it
    /// apart from a repeat of the same file elsewhere on the page.
    Image(&'a moss_core::ast::ResolvedUrl),
    /// A folder embed, by its index in `blocks`.
    Embed(usize),
}

/// The page's opening content that is entitled to the one eager slot: the
/// first image or folder embed among the top-level blocks that comes before the
/// second text block (see [`first_text_block`] for what counts as text).
/// Headings, rules, figures without an image, and shortcodes such as `:::grid`
/// or `:::gallery` are neither text nor opening content, so content after them
/// still counts. `None` when the first two text blocks come before any of it.
///
/// A folder embed takes the slot even when none of its cards has a cover. The
/// page then has no eager image, which costs nothing: a lazy cover only gives
/// up a head start. The slot is the page's one `fetchpriority="high"` picture.
/// When the opening embed holds it, its first row of covers (up to four) loads
/// eagerly without priority; every other listing is lazy.
pub fn opening_content(blocks: &[Block]) -> Option<Opening<'_>> {
    let mut text_blocks = 0;
    for (index, block) in blocks.iter().enumerate() {
        if let Block::Other(html) = block {
            if is_folder_embed(html) {
                return Some(Opening::Embed(index));
            }
        }
        let image = match block {
            Block::Figure { image, .. } => Some(image),
            Block::Paragraph(inlines) => inlines
                .iter()
                .find(|inline| matches!(inline, moss_core::ast::Inline::Image { .. })),
            _ => None,
        };
        if let Some(moss_core::ast::Inline::Image {
            src: moss_core::ast::Url::Resolved(resolved),
            ..
        }) = image
        {
            return Some(Opening::Image(resolved));
        }
        if is_text_block(block) {
            text_blocks += 1;
            if text_blocks == 2 {
                return None;
            }
        }
    }
    None
}

/// The nearest heading's text before index `i` in `blocks` — the accessible
/// name an unlabeled `:::grid {scroll}` row falls back to (a row directly
/// under `## Related` is named "Related"). Scans backward and stops at the
/// FIRST heading found, same parent list only: a grid nested inside a
/// callout or list item never reaches this function, since `render_segmented`
/// only special-cases `Shortcode::Grid` at the top level. `None` when nothing
/// precedes `i`, when the nearest preceding block isn't a heading, or when
/// the nearest heading is empty — never keeps looking past it for an older
/// one, or "nearest" would be a lie.
fn nearest_heading_label(preceding: &[Block]) -> Option<String> {
    for block in preceding.iter().rev() {
        if let Block::Heading { children, .. } = block {
            let text = moss_core::ast::inlines_to_plain_text(children);
            return if text.is_empty() { None } else { Some(text) };
        }
    }
    None
}

/// Render a `:::grid`'s parts, falling back to the nearest preceding
/// heading's text as the scroll row's accessible name when the author wrote
/// no explicit `label=` — see [`nearest_heading_label`]. `args` is cloned
/// only on this rare path (a scroll row, no author label, a heading to
/// borrow from); every other grid — the vast majority — renders through the
/// caller's own reference with no allocation. Kept to a borrowed-`label`
/// swap rather than a new `render_grid_parts` parameter: the trait is public
/// (moss-core is the MIT-licensed open half), and every other caller of
/// [`RenderHooks::render_grid_parts`] already has no sibling blocks in view,
/// so a parameter only this one caller could ever fill is a signature every
/// implementor pays for and none but this one uses.
///
/// `args.is_scroll_row()`, not the old cells-exceed-columns test: a row
/// whose cells fit `columns` still becomes a real scroll region once the
/// viewport narrows (`GridShortcode::fits_without_scrolling`), so it needs
/// an accessible name just as much as a row that always scrolls.
fn grid_parts_with_heading_fallback<H: RenderHooks + ?Sized>(
    hooks: &H,
    args: &GridShortcode,
    source_line: Option<usize>,
    preceding: &[Block],
) -> GridParts {
    if args.is_scroll_row() && args.label.is_none() {
        if let Some(label) = nearest_heading_label(preceding) {
            let named = GridShortcode { label: Some(label), ..args.clone() };
            return hooks.render_grid_parts(&named, source_line);
        }
    }
    hooks.render_grid_parts(args, source_line)
}

/// Blocks whose rendering assumes the full content column.
fn is_full_width_block(block: &Block) -> bool {
    match block {
        Block::Shortcode(Shortcode::Grid(_)) | Block::Shortcode(Shortcode::Gallery(_)) => true,
        Block::Table { .. } => true,
        Block::Shortcode(Shortcode::Block(args)) => args.body.iter().any(is_full_width_block),
        // Width tokens: `body` is the default measure, so only a
        // widened figure forces a release.
        Block::Figure { width: Some(w), .. } => w != "body",
        _ => false,
    }
}

/// The hooks a segmented render takes: the page's [`RenderHooks`], plus what
/// the last `:::subscribe` form they drew needs kept beside its HTML.
pub trait SegmentHooks: RenderHooks {
    /// The id of the members notice the last subscribe form drew, if it drew one.
    fn take_members_lead(&self) -> Option<String> {
        None
    }
    /// The id prefix of the last subscribe form drawn, unique on the page.
    fn take_form_id(&self) -> Option<String> {
        None
    }
}

impl SegmentHooks for moss_core::ast::DefaultHooks<'_> {}

/// Serialize `doc` into a [`BodyPlan`].
///
/// Byte-identical to `moss_core::ast::render_document(doc, hooks)` when
/// re-concatenated: every block goes through the same
/// `render_block_with_meta`, sharing one [`FootnoteCtx`] across the walk so
/// numbering/hoisting stays document-wide, and `:::grid` blocks go through
/// the same `RenderHooks::render_grid_parts` the flat `Grid` arm uses.
pub fn render_segmented<H: SegmentHooks + ?Sized>(doc: &Document, hooks: &H) -> BodyPlan {
    let lede_end_block = lede_end(&doc.blocks);
    let text_block_index = first_text_block(&doc.blocks);
    let mut segments: Vec<BodySegment> = Vec::new();
    let mut buf = String::new();
    let mut lede_segments: Option<usize> = None;
    let mut first_text_segments: Option<usize> = None;
    let mut after_first_text_segments: Option<usize> = None;
    let mut fnotes = moss_core::ast::footnotes::FootnoteCtx::for_document(&doc.blocks);
    let mut tagged_prompt = false;
    let mut section_until = 0;

    for (i, block) in doc.blocks.iter().enumerate() {
        if i == lede_end_block {
            flush(&mut buf, &mut segments);
            lede_segments = Some(segments.len());
        }
        if Some(i) == text_block_index {
            flush(&mut buf, &mut segments);
            first_text_segments = Some(segments.len());
        }
        if text_block_index.is_some_and(|t| i == t + 1) {
            flush(&mut buf, &mut segments);
            after_first_text_segments = Some(segments.len());
        }
        if i < section_until {
            continue;
        }
        if let Some(end) = sections::section_end(&doc.blocks, i) {
            flush(&mut buf, &mut segments);
            let mut render = |at: usize| {
                let mut html = String::new();
                let meta = doc.block_meta.get(at).copied().unwrap_or_default();
                moss_core::ast::render_block_with_meta(hooks, &mut html, &doc.blocks[at], &meta, &doc.source_files, &mut fnotes);
                html
            };
            segments.push(BodySegment::Section(sections::build(&doc.blocks, i, end, &mut render)));
            section_until = end;
            continue;
        }
        let meta = doc.block_meta.get(i).copied().unwrap_or_default();
        match block {
            Block::Shortcode(Shortcode::Grid(args)) => {
                flush(&mut buf, &mut segments);
                let parts =
                    grid_parts_with_heading_fallback(hooks, args, meta.source_line, &doc.blocks[..i]);
                segments.push(BodySegment::Grid(emission(args, parts)));
            }
            Block::Paragraph(_) if doc.subscribe_labels.contains_key(&(i + 1)) => {
                let mut html = String::new();
                moss_core::ast::render_block_with_meta(hooks, &mut html, block, &meta, &doc.source_files, &mut fnotes);
                match html.strip_prefix("<p").filter(|rest| rest.starts_with(['>', ' '])) {
                    Some(rest) => {
                        buf.push_str(&format!("<p id=\"{}\"{rest}", doc.subscribe_labels[&(i + 1)]));
                        tagged_prompt = true;
                    }
                    None => buf.push_str(&html),
                }
            }
            Block::Shortcode(Shortcode::Form(args)) if matches!(args.action, FormAction::Subscribe { .. }) => {
                flush(&mut buf, &mut segments);
                let mut html = String::new();
                moss_core::ast::render_block_with_meta(hooks, &mut html, block, &meta, &doc.source_files, &mut fnotes);
                let members_lead = hooks.take_members_lead();
                let form_id = hooks.take_form_id();
                let above_is_paragraph = matches!(i.checked_sub(1).and_then(|p| doc.blocks.get(p)), Some(Block::Paragraph(_)));
                let labelled_by = doc.subscribe_labels.get(&i).filter(|_| !above_is_paragraph || std::mem::take(&mut tagged_prompt)).cloned();
                if let Some(id) = &labelled_by {
                    html = crate::build::features::email::label_subscribe_input(&html, id);
                }
                match form_id {
                    Some(form_id) => segments.push(BodySegment::Subscribe(SubscribeEmission { args: args.clone(), html, labelled_by, members_lead, form_id })),
                    // Hooks that mint no id drew a form with no ids of its own to re-render under a scope.
                    None => buf.push_str(&html),
                }
            }
            _ => moss_core::ast::render_block_with_meta(hooks, &mut buf, block, &meta, &doc.source_files, &mut fnotes),
        }
    }
    // Flush and resolve the lede cut BEFORE rendering the footnote section: on
    // a short body that never reaches `lede_end_block` (no heading/grid/table
    // release point), `lede_segments` is still `None` here. Resolving it
    // against `segments.len()` after appending footnotes to `buf` would count
    // the about-to-be-flushed footnote segment as part of the lede, landing
    // the endnote list inside the narrow cover-body column. Flushing first
    // fixes `lede_segments` at the tail of real content; the footnote section
    // then always lands in its own segment, in the trailer.
    flush(&mut buf, &mut segments);
    // A text block that ends the body has no following block to trigger the cut.
    if text_block_index.is_some() && after_first_text_segments.is_none() {
        after_first_text_segments = Some(segments.len());
    }
    let lede_segments = lede_segments.unwrap_or(segments.len());
    // Unlike `lede_segments`, a body with no text block falls back to `0`
    // (the very front) rather than `segments.len()` — see
    // `BodyPlan::first_text_segments`. Resolved here, before the footnote
    // section is appended, for the same reason `lede_segments` is: the
    // about-to-be-flushed endnote segment must never count toward either cut.
    let has_text = text_block_index.is_some();
    let first_text_segments = first_text_segments.unwrap_or(0);
    let after_first_text_segments = after_first_text_segments.unwrap_or(first_text_segments);
    moss_core::ast::footnotes::render_section(hooks, &mut buf, &doc.blocks, &mut fnotes);
    flush(&mut buf, &mut segments);
    let heading_names = sections::heading_names(doc);

    BodyPlan {
        segments,
        lede_segments,
        first_text_segments,
        after_first_text_segments,
        has_text,
        heading_names,
    }
}

fn flush(buf: &mut String, segments: &mut Vec<BodySegment>) {
    if !buf.is_empty() {
        segments.push(BodySegment::Html(std::mem::take(buf)));
    }
}

/// Pair each typed cell with the HTML it serialized to.
///
/// `GridParts::cells` is produced by iterating `args.cells` in order, so the
/// two vectors are parallel by construction. A length mismatch would mean
/// moss-core's grid serializer stopped being one-HTML-string-per-typed-cell;
/// the `zip` degrades to the shorter side rather than panicking on a
/// production build, and the debug assert makes it loud in development.
fn emission(args: &GridShortcode, parts: GridParts) -> GridEmission {
    debug_assert_eq!(
        args.cells.len(),
        parts.cells.len(),
        "grid serializer must emit one HTML string per typed cell"
    );
    GridEmission {
        open_tag: parts.open_tag,
        classes: args.classes.clone(),
        collage: args.is_collage(),
        equal_rows: parts.equal_rows,
        cell_sizes: args.cell_sizes(),
        cells: args
            .cells
            .iter()
            .zip(parts.cells)
            .map(|(blocks, parts)| GridCellEmission {
                blocks: blocks.clone(),
                parts,
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "body_plan_tests.rs"]
mod tests;

/// Report a `{rows=equal}` grid with a card whose parts moss cannot count: raw
/// HTML with an unclosed or stray tag. Once per grid, read off the typed cells
/// (the raw blocks of a card must close their own tags), with the page's path.
pub(crate) fn warn_uncountable_cards(doc: &Document, file_path: &str) {
    for block in &doc.blocks {
        let Block::Shortcode(Shortcode::Grid(args)) = block else { continue };
        let raw = |cell: &Vec<Block>| -> String { cell.iter().filter_map(|b| if let Block::Other(html) = b { Some(html.as_str()) } else { None }).collect() };
        if args.has_equal_rows() && args.cells.iter().any(|c| moss_core::ast::card_parts(&format!("<div>{}</div>", raw(c))).is_none()) {
            crate::build::cli_output::log_warn_problem!(
                "[{file_path}] a `{{rows=equal}}` grid has a card with raw HTML moss cannot count (an unclosed or stray tag), so its rows may not line up; close every tag inside the card."
            );
        }
    }
}
