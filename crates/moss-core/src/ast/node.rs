//! Block-level and inline-level AST nodes.
//!
//! Closed enums; pattern matching is the visitor framework. The variants
//! model every construct [`super::parser::parser_options`] turns on —
//! CommonMark plus the GFM tables, strikethrough, footnotes and task lists
//! moss enables — so nothing pulldown-cmark
//! emits for those constructs reaches a catch-all.
//!
//! `Block::Other` / `Inline::Other` are NOT a general catch-all. They carry
//! **raw HTML only** — `Tag::HtmlBlock` and `Event::Html`/`InlineHtml` in
//! [`super::parser`] — plus payloads moss synthesizes itself (math;
//! dispatched wikilink embeds). Anything pulldown-cmark emits that has no arm
//! is **dropped, not passed through**: `parse_block`, `parse_block_with_tag`
//! and `parse_inline` all end in `_ => (None, 1)`, and
//! `parse_inline_event`'s whitelist ends in `_ => None`.
//!
//! So turning on a new `Options` bit is never a one-line flag flip. It needs a
//! variant here PLUS arms in `parse_block_with_tag` / `parse_inline` /
//! `parse_inline_event`'s whitelist, in the same change, or the construct
//! silently disappears from published pages. That is not hypothetical: before
//! this rule was enforced, `~~` was a construct the AST hadn't modeled and it
//! did not flow through `Inline::Other` — `~~gone~~ stays` published
//! `gone stays` for two months.

use serde::{Deserialize, Serialize};

use super::shortcode::Shortcode;
use super::url::Url;

/// Canonical callout kind. Obsidian-dialect aliases canonicalize via
/// [`CalloutKind::from_raw`] (e.g. `tldr`/`summary` → [`CalloutKind::Abstract`]).
/// Unknown kinds fall back to [`CalloutKind::Note`]; the written name is kept
/// on [`Block::Callout::unknown_kind`] so the build can warn about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalloutKind {
    Note,
    Abstract,
    Info,
    Todo,
    Tip,
    Success,
    Question,
    Warning,
    Failure,
    Danger,
    Bug,
    Example,
    Quote,
    Important,
    Summary,
    Help,
}

/// The callout types an author can write, as they appear in the rendered
/// `data-type`. Aliases (`tldr`, `faq`, ...) collapse into these.
pub const CALLOUT_TYPES: &[&str] = &[
    "note", "abstract", "info", "todo", "tip", "success", "question", "warning", "failure",
    "danger", "bug", "example", "quote",
];

/// Per-column table alignment declared in GFM source (`|:--|` left,
/// `|:-:|` center, `|--:|` right; a bare `|---|` is [`ColumnAlignment::None`]).
///
/// This is **source-faithful**: it records only what the author wrote, so the
/// editor and any AST consumer see the same alignment the source declares.
/// Numeric auto-right-alignment (for columns the author left unaligned) is a
/// render-time transform in `ast::render`, deliberately *not* stored here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnAlignment {
    None,
    Left,
    Center,
    Right,
}

impl CalloutKind {
    /// Canonicalize a raw callout name (case-insensitive) to a
    /// [`CalloutKind`]. Returns `None` if the name is not a recognized
    /// canonical kind or alias.
    ///
    /// Alias table (Obsidian dialect):
    /// - `tldr` / `summary` → `Abstract`
    /// - `hint` / `important` → `Tip`
    /// - `check` / `done` → `Success`
    /// - `help` / `faq` → `Question`
    /// - `caution` / `attention` → `Warning`
    /// - `fail` / `missing` → `Failure`
    /// - `error` → `Danger`
    /// - `cite` → `Quote`
    ///
    /// `pending` is also accepted as an alias for `Todo` (existing sites
    /// use `> [!pending]`).
    ///
    /// Note: the [`CalloutKind`] enum reserves `Important`, `Summary`,
    /// and `Help` as canonical variants (e.g. for editor-emitted callouts
    /// that should not name-clash with the Obsidian aliases above). Author markdown can't currently produce
    /// these three through `from_raw`; they're reachable only via
    /// programmatic construction.
    pub fn from_raw(raw: &str) -> Option<Self> {
        let lower = raw.to_lowercase();
        let canonical = match lower.as_str() {
            // Canonical kinds (exact match, alias-free names)
            "note" => Self::Note,
            "abstract" => Self::Abstract,
            "info" => Self::Info,
            "todo" => Self::Todo,
            "tip" => Self::Tip,
            "success" => Self::Success,
            "question" => Self::Question,
            "warning" => Self::Warning,
            "failure" => Self::Failure,
            "danger" => Self::Danger,
            "bug" => Self::Bug,
            "example" => Self::Example,
            "quote" => Self::Quote,
            // Obsidian-dialect aliases
            "tldr" | "summary" => Self::Abstract,
            "hint" | "important" => Self::Tip,
            "check" | "done" => Self::Success,
            "help" | "faq" => Self::Question,
            "caution" | "attention" => Self::Warning,
            "fail" | "missing" => Self::Failure,
            "error" => Self::Danger,
            "cite" => Self::Quote,
            // Existing sites use `> [!pending]`; map to Todo.
            "pending" => Self::Todo,
            _ => return None,
        };
        Some(canonical)
    }

    /// Slug form used in the rendered `data-type` attribute.
    pub fn as_slug(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Abstract => "abstract",
            Self::Info => "info",
            Self::Todo => "todo",
            Self::Tip => "tip",
            Self::Success => "success",
            Self::Question => "question",
            Self::Warning => "warning",
            Self::Failure => "failure",
            Self::Danger => "danger",
            Self::Bug => "bug",
            Self::Example => "example",
            Self::Quote => "quote",
            Self::Important => "important",
            Self::Summary => "summary",
            Self::Help => "help",
        }
    }

    /// Default display title (capitalized canonical kind) used when the
    /// author wrote `> [!type]` with no inline title text.
    pub fn default_title(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Abstract => "Abstract",
            Self::Info => "Info",
            Self::Todo => "Todo",
            Self::Tip => "Tip",
            Self::Success => "Success",
            Self::Question => "Question",
            Self::Warning => "Warning",
            Self::Failure => "Failure",
            Self::Danger => "Danger",
            Self::Bug => "Bug",
            Self::Example => "Example",
            Self::Quote => "Quote",
            Self::Important => "Important",
            Self::Summary => "Summary",
            Self::Help => "Help",
        }
    }
}

/// Foldable callout state. `> [!type]+` → [`Fold::Open`] (foldable,
/// open by default); `> [!type]-` → [`Fold::Closed`] (foldable, closed
/// by default). Non-foldable callouts have `fold: None` on the
/// containing [`Block::Callout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fold {
    Open,
    Closed,
}

/// The id a heading's id was numbered apart from, and its place among the
/// headings of that id in the order the page renders them (the first, which
/// keeps the bare id, is place 0).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HeadingNumber {
    pub from: String,
    pub place: usize,
}

/// A callout title written as a heading (`> [!faq]- ### Question`): it renders
/// as that heading, numbered and outlined with the page's other headings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalloutHeading {
    pub level: u8,
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbered_from: Option<HeadingNumber>,
}

/// A file or web address the author embedded (`![[talk.mp4]]`) that moss draws
/// as an element of its own: a film, a sound, a PDF, a frame, a 3D model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Embedded {
    /// The address of the thing itself, query and fragment included.
    pub href: String,
    /// The author's caption or name for it, or its file name.
    pub label: String,
    /// The element that shows it on the page.
    pub html: String,
}

/// A block-level AST node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    /// `# Heading` (level 1) through `###### Heading` (level 6).
    Heading {
        level: u8,
        children: Vec<Inline>,
        /// Heading anchor id (slug). Computed by the parser via
        /// [`crate::heading::anchor::obsidian_heading_anchor`].
        id: Option<String>,
        /// A second id this heading answers, when it differs from `id`: the
        /// renderer emits an empty element carrying it inside the heading. For
        /// a derived id it is the id before punctuation was dropped, so a
        /// stored `#old-id` link still lands here; for an id named with
        /// `{#id}` it is that id's slugged spelling, which `[[Page#id]]` emits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        legacy_id: Option<String>,
        /// Set when the parser added a `-N` to tell this id from an earlier
        /// heading's: `posts` and 1 for `posts-1`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        numbered_from: Option<HeadingNumber>,
        /// The author named the id with `{#id}`: a link target they chose.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        named_id: bool,
        /// The heading was written `## Title {contents=end}`: it opens the part
        /// of the page after the main sections.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        contents_end: bool,
        /// `## Title {contents-label="Short"}`: the section's name in the
        /// contents list, the floating bar and its panel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contents_label: Option<String>,
    },
    /// A paragraph of inline content.
    Paragraph(Vec<Inline>),
    /// `> [!type] body` — typed callouts. The `kind` is canonicalized
    /// via [`CalloutKind::from_raw`] (Obsidian-dialect aliases collapse
    /// to the canonical 16-kind set). Foldable callouts (`> [!type]+`
    /// open by default, `> [!type]-` closed) carry the [`Fold`] state;
    /// non-foldable callouts have `fold: None`.
    ///
    /// Title is the optional inline text following the marker
    /// (`> [!note] My title` → `title: Some("My title")`).
    Callout {
        kind: CalloutKind,
        fold: Option<Fold>,
        title: Option<String>,
        /// The name the author wrote when it is not a callout type moss
        /// knows; the callout then renders as a note.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unknown_kind: Option<String>,
        /// The `name` of the exclusive group a folded callout belongs to: set
        /// by [`crate::ast::accordion::group_callouts`] for a folded callout
        /// directly inside `::: {accordion}`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        /// Set when the title was written as a heading; `title` holds its text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<CalloutHeading>,
        children: Vec<Block>,
    },
    /// `- item` / `1. item`. Each item is a list of blocks (so list items
    /// can carry paragraphs, sub-lists, etc).
    ///
    /// `item_source_lines` is a parallel-to-`items` vec of 1-based source
    /// line numbers, populated by the parser only when
    /// [`crate::ast::ParseConfig::emit_source_lines`] is true. When tracking
    /// is off (production publish builds, the ~40 in-crate `parse()` callers
    /// that use the default config), the vec is empty (`vec![]`) and the
    /// renderer treats every item as `None` — no `data-source-line` on the
    /// emitted `<li>`. When tracking is on, length matches `items.len()`
    /// exactly; individual entries may still be `None` for synthesized
    /// items that have no faithful source position (none today, but kept
    /// for symmetry with [`crate::ast::document::BlockMeta::source_line`]).
    ///
    /// The preview's scroll-sync (the desktop editor's cm-scroll-sync, through
    /// moss-build's iframe bridge) interpolates editor positions
    /// proportionally between annotated DOM elements. A 30-item list
    /// spanning 50 source lines without per-`<li>` annotations forces
    /// interpolation between the outer `<ul>` and the next top-level
    /// block — potentially 100 lines away. The renderer therefore emits
    /// the attribute on `<li>` and `<tr>` too.
    List {
        ordered: bool,
        /// Explicit ordered-list start number (pulldown-cmark's
        /// `Tag::List(Option<u64>)` payload). `Some(N)` when the source
        /// is `N. item` and the renderer should emit `<ol start="N">`;
        /// `None` for unordered lists and for ordered lists where N is
        /// the implicit default `1`. CommonMark only honors the FIRST
        /// item's number as the list start; subsequent numbers are
        /// re-derived. Without it an explicit start is dropped: `3. foo`
        /// would render as `<ol><li>foo</li></ol>` instead of
        /// `<ol start="3"><li>foo</li></ol>`.
        #[serde(default)]
        start: Option<u64>,
        items: Vec<Vec<Block>>,
        #[serde(default)]
        item_source_lines: Vec<Option<usize>>,
    },
    /// A fenced code block.
    CodeBlock { lang: Option<String>, value: String },
    /// Markdown table.
    ///
    /// `header_source_line` and `row_source_lines` are populated by the
    /// parser only when [`crate::ast::ParseConfig::emit_source_lines`] is
    /// true. When tracking is off, `header_source_line` is `None` and
    /// `row_source_lines` is empty (`vec![]`); the renderer emits no
    /// `data-source-line` attributes. When tracking is on,
    /// `row_source_lines.len() == rows.len()`.
    ///
    /// See the doc comment on `Block::List` for the scroll-sync
    /// interpolation rationale.
    Table {
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        /// Per-column GFM alignment, parallel to `header`. Empty (the common
        /// case) means the author declared no alignment on any column.
        /// `skip_serializing_if` keeps previously-serialized ASTs and snapshot
        /// fixtures byte-stable when there is no alignment to record.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        alignments: Vec<ColumnAlignment>,
        #[serde(default)]
        header_source_line: Option<usize>,
        #[serde(default)]
        row_source_lines: Vec<Option<usize>>,
    },
    /// `> blockquote`
    BlockQuote(Vec<Block>),
    /// A definition list: a run of [`Block::DefinitionTitle`] and
    /// [`Block::DefinitionDefinition`] children in source order.
    DefinitionList(Vec<Block>),
    /// The term of a definition list entry.
    DefinitionTitle(Vec<Inline>),
    /// One definition of the preceding term. A tight definition holds a
    /// single `Paragraph`; the renderer emits its inlines without a `<p>`.
    DefinitionDefinition(Vec<Block>),
    /// A typed shortcode block (`:::name ...args\n body :::`).
    Shortcode(Shortcode),
    /// `<hr>` thematic break.
    ThematicBreak,
    /// Precedes a block inside a container that was written in another file
    /// (a note embedded in a callout or list item): the renderer names that
    /// file on the block's first element. Present only when source lines are
    /// emitted, and draws nothing itself.
    SourceMark { file: String, host: u32, line: u32, end: u32 },
    /// Precedes a block inside a container and names it: the renderer writes
    /// `id` on the block's first element. First in a list item, it names the
    /// `<li>`. A top-level block's id is [`super::BlockMeta::id`] instead.
    BlockId(String),
    /// Image-only paragraph promoted to a typed figure.
    ///
    /// Detected by the parser's `Tag::Paragraph` arm: a paragraph that contains exactly one
    /// [`Inline::Image`] modulo whitespace text and line breaks. The
    /// renderer emits `<figure class="moss-image">…<figcaption>…</figcaption></figure>`,
    /// wrapping the image hook's output and appending the caption when
    /// present.
    ///
    /// `image` is constrained by the parser to be an [`Inline::Image`];
    /// the renderer pattern-matches and falls back gracefully if the
    /// variant is anything else.
    ///
    /// `caption` defaults to the image's alt text at parse time. `None`
    /// means "figure wrap but no `<figcaption>`" — reserved for the
    /// empty-alt case (omit caption when there is nothing to read).
    ///
    /// The figure-level display params (`width`, `align`, `class_names`,
    /// `img_style`) are populated only when a figure originates from a
    /// parameterized wikilink embed (`![[photo.jpg|wide cover]]`), which is
    /// routed through this typed node so width/fit/position/align survive.
    /// The CommonMark `![](url)` promotion path (`try_promote_to_figure`)
    /// leaves them at their defaults.
    Figure {
        image: Inline,
        caption: Option<Vec<Inline>>,
        /// Canonical width token (`body | wide | page | screen`) emitted as
        /// `data-width="…"` on the `<figure>`, or a percent (`55%`) emitted as
        /// its `style` width. `None` omits both.
        /// `String` (not `&'static str`) so `Block` keeps its `Deserialize`
        /// derive.
        width: Option<String>,
        /// Figure-level align class (`moss-align-left` / `moss-align-right`),
        /// appended to the `<figure>` class list. `None` omits it.
        align: Option<String>,
        /// Extra author-supplied class names appended to the `<figure>` class
        /// list (after `moss-image` and any align class). Empty = none.
        class_names: Vec<String>,
        /// Inline `style=` fragment for the INNER `<img>` (e.g.
        /// `object-fit:cover;object-position:left` from a `|cover left`
        /// embed). `None` omits it. Distinct from any figure-level attribute:
        /// fit/position style belongs on the image element, not the figure.
        img_style: Option<String>,
        /// The caption is the author's italic line under the image
        /// (`![description](x)` then `*caption*`), not the image's own alt
        /// text. The opt-out from implicit figures puts the line back.
        #[serde(default)]
        italic_caption: bool,
        /// The address of the link the image sits in (`[![x](i.jpg)](url)`
        /// with a caption line under it). The renderer wraps the image, not
        /// the caption, in it.
        #[serde(default)]
        link: Option<Url>,
    },
    /// Compound-link grid cell: the entire cell is a single markdown
    /// link `[inner](url)` whose `inner` is parsed as block-level content
    /// (images, headings, paragraphs, emphasis). The poster-card
    /// pattern: `[![[poster]] ### Title *date* description](/url)`.
    ///
    /// CommonMark restricts
    /// `Inline::Link.children` to inline-level content; a markdown link
    /// wrapping `### Heading` + paragraphs cannot round-trip through
    /// pulldown-cmark's inline parser. The cell-string-level shape
    /// (`[...](url)` with multi-paragraph inner content) is detected by
    /// `crate::ast::shortcode_extract::parse_grid` BEFORE the cell flows
    /// through `crate::ast::parser::parse`; the matched cell yields a
    /// single-element `vec![Block::LinkCard { url, children }]` with the
    /// inner markdown parsed into typed blocks.
    ///
    /// Render shape:
    /// - External URL (`http(s)://...`): the unified `.moss-card` shell
    ///   (`<a href=URL class="moss-card" data-external target="_blank"
    ///   rel="noopener">…</a>`), the same shell an internal page card uses —
    ///   never the retired `.moss-grid-card.link-preview` shape. See
    ///   `super::link_card::render_external_link_card`.
    /// - Internal URL: `<a href=URL class="moss-grid-card" data-kind="link">children</a>`.
    LinkCard { url: Url, children: Vec<Block> },
    /// `[^label]: body` — a GFM footnote definition, wherever the author
    /// wrote it (pulldown-cmark nests one written inside a blockquote or a
    /// list item under that container). The renderer hoists it out to the
    /// document's endnote section.
    FootnoteDefinition { label: String, children: Vec<Block> },
    /// An embed alone in its paragraph, drawn without a `<p>` around it.
    Embed(Embedded),
    /// Raw HTML passthrough: a `Tag::HtmlBlock` the author wrote, or a
    /// payload moss synthesized itself (the shortcode sentinel pass in
    /// `dispatch_wikilink_embeds`). Emitted verbatim. NOT a fallback for
    /// unmodeled pulldown constructs — see the module doc.
    Other(String),
}

/// A container's children as the author wrote them, without the
/// [`Block::SourceMark`]s and [`Block::BlockId`]s between them. Code that matches children by shape,
/// count or neighbour goes through this, so content embedded from another file
/// reads as it would written in place.
pub fn without_marks(blocks: &[Block]) -> Vec<&Block> {
    blocks.iter().filter(|b| !matches!(b, Block::SourceMark { .. } | Block::BlockId(_))).collect()
}

/// An inline-level AST node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inline {
    Text(String),
    /// `[content](url "title")` or `[[wikilink]]`.
    ///
    /// `is_wikilink` preserves pulldown-cmark's `LinkType::WikiLink`
    /// discriminator at parse time so the renderer can emit
    /// `class="wikilink"` on the `<a>` tag and downstream consumers
    /// (graph builder, link-resolver) can distinguish wikilink targets
    /// from standard markdown links. Matches mdast convention (Link node +
    /// extension flag, mirroring `LinkType::WikiLink` as a tag).
    Link {
        url: Url,
        title: Option<String>,
        children: Vec<Inline>,
        /// True when pulldown-cmark emitted `Tag::Link { link_type:
        /// LinkType::WikiLink, .. }` (i.e. the markdown source was
        /// `[[target]]` or `[[target|alias]]`).
        /// Renderer adds `class="wikilink"` for true.
        #[serde(default)]
        is_wikilink: bool,
        /// True when a wikilink carried an explicit `|alias` (mirrors
        /// pulldown-cmark's `LinkType::WikiLink { has_pothole }`). Meaningless
        /// when `is_wikilink` is false — a standard `[text](url)` link has no
        /// synthesized default, so `text` is always the author's choice there.
        ///
        /// For a bare `[[target]]`, pulldown-cmark synthesizes `target` itself
        /// as the child text (see `wikilink_has_pothole` in the pulldown-cmark
        /// fork), which is not something the author wrote — a consumer that
        /// wants "did the author choose this text" must check this flag
        /// rather than compare `children`'s text against the target, because
        /// an alias that happens to equal the target must still count as
        /// chosen.
        #[serde(default)]
        has_pothole: bool,
    },
    /// `![alt](src "title")` or `![[wikilink]]`.
    ///
    /// `is_wikilink` + `wikilink_pothole` preserve pulldown-cmark's `LinkType::WikiLink`
    /// discriminator and the original pothole text so the
    /// `dispatch_wikilink_embeds` visitor can route `![[v.mp4|width=400]]`
    /// → per-extension renderer (video / pdf / audio / iframe / 3D /
    /// notebook / etc) with the typed params intact. The parser's
    /// `Tag::Image` arm captures the raw pothole BEFORE wikilink-alt
    /// classification consumes it into the `alt` field;
    /// without preservation, the `width=400` token is erased after
    /// alt-classification.
    ///
    /// `is_wikilink: false` and `wikilink_pothole: None` for standard
    /// `![alt](src)` markdown images.
    Image {
        src: Url,
        alt: String,
        title: Option<String>,
        /// True when pulldown-cmark emitted `Tag::Image { link_type:
        /// LinkType::WikiLink, .. }` (i.e. the markdown source was
        /// `![[target]]` / `![[target|pothole]]`). Mirrors
        /// `Inline::Link.is_wikilink`.
        #[serde(default)]
        is_wikilink: bool,
        /// Original pothole text (after `|`) preserved verbatim from the
        /// pulldown-cmark text events for wikilink images. `None` for
        /// non-wikilink images and for wikilinks without a pothole
        /// (pulldown-cmark synthesizes the dest as text when no pothole
        /// is present).
        #[serde(default)]
        wikilink_pothole: Option<String>,
        /// The size the author wrote after the last pipe (`|120`, `|200x150`),
        /// or a percent kept by a paragraph of sized pictures.
        #[serde(default)]
        size: Option<crate::media::PictureSize>,
    },
    /// `*emphasis*`
    Emphasis(Vec<Inline>),
    /// `**strong**`
    Strong(Vec<Inline>),
    /// `` `code` ``
    Code(String),
    /// Hard line break.
    LineBreak,
    /// `~~struck~~`
    Strikethrough(Vec<Inline>),
    /// `==highlighted==`, rendered as `<mark>`.
    Mark(Vec<Inline>),
    /// `[^label]` — a GFM footnote marker. Carries the author's label, not
    /// the printed number: numbering is first-reference order over the whole
    /// document, which is a render-time fact (same rule as
    /// [`ColumnAlignment`]'s numeric auto-alignment).
    FootnoteRef(String),
    /// The `[ ]` / `[x]` of a GFM task-list item, carrying its checked state.
    ///
    /// Modeled as an INLINE, not as a field on [`Block::List`], because that is
    /// where pulldown-cmark puts it: `Event::TaskListMarker` is the first event
    /// *inside* `Tag::Item`, ahead of the item's own content. Keeping it inline
    /// leaves `Block::List`'s shape untouched and avoids a third vector parallel
    /// to `items` / `item_source_lines`.
    TaskMarker(bool),
    /// An embed beside other content in a paragraph; its element is always
    /// phrasing content.
    Embed(Embedded),
    /// Raw inline HTML passthrough (`Event::Html` / `Event::InlineHtml`),
    /// plus the math node `math_text::math_inline` synthesizes.
    /// NOT a fallback for unmodeled pulldown constructs — see the module doc.
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::super::url::{Url, UrlKind};
    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text(s.to_string())
    }

    #[test]
    fn block_heading_constructable() {
        let b = Block::Heading {
            level: 1,
            children: vec![text("Hello")],
            id: Some("hello".to_string()),
            legacy_id: None,
            numbered_from: None,
            named_id: false,
            contents_end: false,
            contents_label: None,
        };
        match b {
            Block::Heading {
                level,
                children,
                id,
                ..
            } => {
                assert_eq!(level, 1);
                assert_eq!(children.len(), 1);
                assert_eq!(id.as_deref(), Some("hello"));
            }
            _ => panic!("expected Heading"),
        }
    }

    #[test]
    fn block_paragraph_holds_inlines() {
        let b = Block::Paragraph(vec![text("hi"), Inline::LineBreak, text("there")]);
        match b {
            Block::Paragraph(items) => assert_eq!(items.len(), 3),
            _ => panic!("expected Paragraph"),
        }
    }

    #[test]
    fn block_list_each_item_is_block_vec() {
        let b = Block::List {
            ordered: false,
            start: None,
            items: vec![
                vec![Block::Paragraph(vec![text("first")])],
                vec![Block::Paragraph(vec![text("second")])],
            ],
            item_source_lines: vec![],
        };
        match b {
            Block::List {
                ordered,
                start,
                items,
                ..
            } => {
                assert!(!ordered);
                assert!(start.is_none());
                assert_eq!(items.len(), 2);
            }
            _ => panic!("expected List"),
        }
    }

    #[test]
    fn block_list_carries_explicit_start_number() {
        // Ordered lists with an explicit non-default start number round-trip
        // through the AST.
        let b = Block::List {
            ordered: true,
            start: Some(3),
            items: vec![vec![Block::Paragraph(vec![text("foo")])]],
            item_source_lines: vec![],
        };
        match b {
            Block::List {
                ordered,
                start,
                items,
                ..
            } => {
                assert!(ordered);
                assert_eq!(start, Some(3));
                assert_eq!(items.len(), 1);
            }
            _ => panic!("expected List"),
        }
    }

    #[test]
    fn block_table_two_dim_rows() {
        let b = Block::Table {
            header: vec![vec![text("A")], vec![text("B")]],
            rows: vec![
                vec![vec![text("1")], vec![text("2")]],
                vec![vec![text("3")], vec![text("4")]],
            ],
            alignments: Vec::new(),
            header_source_line: None,
            row_source_lines: vec![],
        };
        match b {
            Block::Table { header, rows, .. } => {
                assert_eq!(header.len(), 2);
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
            }
            _ => panic!("expected Table"),
        }
    }

    #[test]
    fn block_other_carries_raw_html() {
        let b = Block::Other("<custom>raw</custom>".to_string());
        match b {
            Block::Other(s) => assert_eq!(s, "<custom>raw</custom>"),
            _ => panic!("expected Other"),
        }
    }

    #[test]
    fn block_thematic_break_is_unit_variant() {
        let b = Block::ThematicBreak;
        assert!(matches!(b, Block::ThematicBreak));
    }

    #[test]
    fn block_figure_carries_image_and_optional_caption() {
        // Block::Figure wraps a single Inline::Image and an
        // optional caption (vector of inlines so emphasis/strong can ride
        // through). Caption defaults to the image's alt text at parse time;
        // None is reserved for the empty-alt case.
        let image = Inline::Image {
            src: Url::resolved("photo.jpg", UrlKind::Asset),
            alt: "A photo".to_string(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        };
        let b = Block::Figure {
            image: image.clone(),
            caption: Some(vec![text("A photo")]),
            width: None,
            align: None,
            class_names: Vec::new(),
            img_style: None,
            italic_caption: false,
            link: None,
        };
        match b {
            Block::Figure {
                image: img,
                caption,
                ..
            } => {
                assert!(matches!(img, Inline::Image { .. }));
                let cap = caption.expect("caption present");
                assert_eq!(cap.len(), 1);
            }
            _ => panic!("expected Figure"),
        }
    }

    #[test]
    fn block_figure_without_caption_serializes() {
        // Empty-alt case: caption: None means "no figcaption emission."
        let b = Block::Figure {
            image: Inline::Image {
                src: Url::resolved("x.jpg", UrlKind::Asset),
                alt: String::new(),
                title: None,
                is_wikilink: false,
                wikilink_pothole: None,
                size: None,
            },
            caption: None,
            width: None,
            align: None,
            class_names: Vec::new(),
            img_style: None,
            italic_caption: false,
            link: None,
        };
        let s = serde_json::to_string(&b).expect("serialize");
        let back: Block = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(b, back);
    }

    #[test]
    fn inline_link_carries_url_and_children() {
        let i = Inline::Link {
            url: Url::unresolved("docs/"),
            title: None,
            children: vec![text("Documentation")],
            is_wikilink: false,
            has_pothole: false,
        };
        match i {
            Inline::Link {
                url,
                title,
                children,
                is_wikilink,
                has_pothole: _,
            } => {
                assert!(url.is_unresolved());
                assert!(title.is_none());
                assert_eq!(children.len(), 1);
                assert!(!is_wikilink);
            }
            _ => panic!("expected Link"),
        }
    }

    #[test]
    fn inline_image_uses_url_for_src() {
        // Per R6: Inline::Image carries Url (not a separate Src type).
        // UrlKind::Asset is the relevant variant after resolution.
        let i = Inline::Image {
            src: Url::resolved("img/cat.jpg", UrlKind::Asset),
            alt: "Cat".to_string(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        };
        match i {
            Inline::Image {
                src,
                alt,
                title: _,
                is_wikilink: _,
                wikilink_pothole: _,
                size: _,
            } => {
                let Url::Resolved(r) = src else {
                    panic!("expected Resolved, got {src:?}")
                };
                assert_eq!(r.kind, UrlKind::Asset);
                assert_eq!(alt, "Cat");
            }
            _ => panic!("expected Image"),
        }
    }

    #[test]
    fn inline_emphasis_and_strong_nest() {
        let i = Inline::Strong(vec![Inline::Emphasis(vec![text("nested")])]);
        match i {
            Inline::Strong(children) => match &children[0] {
                Inline::Emphasis(inner) => assert_eq!(inner.len(), 1),
                _ => panic!("expected Emphasis"),
            },
            _ => panic!("expected Strong"),
        }
    }

    #[test]
    fn block_round_trips_through_serde() {
        let original = Block::Heading {
            level: 2,
            children: vec![Inline::Text("Setup".to_string())],
            id: Some("setup".to_string()),
            legacy_id: None,
            numbered_from: None,
            named_id: false,
            contents_end: false,
            contents_label: None,
        };
        let s = serde_json::to_string(&original).expect("serialize");
        let back: Block = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(original, back);
    }

    // -----------------------------------------------------------------
    // CalloutKind canonicalization
    // -----------------------------------------------------------------

    #[test]
    fn callout_kind_canonicalizes_canonical_names() {
        assert_eq!(CalloutKind::from_raw("note"), Some(CalloutKind::Note));
        assert_eq!(CalloutKind::from_raw("tip"), Some(CalloutKind::Tip));
        assert_eq!(CalloutKind::from_raw("warning"), Some(CalloutKind::Warning));
        assert_eq!(CalloutKind::from_raw("danger"), Some(CalloutKind::Danger));
        assert_eq!(CalloutKind::from_raw("info"), Some(CalloutKind::Info));
        assert_eq!(CalloutKind::from_raw("todo"), Some(CalloutKind::Todo));
        assert_eq!(CalloutKind::from_raw("success"), Some(CalloutKind::Success));
        assert_eq!(
            CalloutKind::from_raw("question"),
            Some(CalloutKind::Question)
        );
        assert_eq!(CalloutKind::from_raw("failure"), Some(CalloutKind::Failure));
        assert_eq!(CalloutKind::from_raw("bug"), Some(CalloutKind::Bug));
        assert_eq!(CalloutKind::from_raw("example"), Some(CalloutKind::Example));
        assert_eq!(CalloutKind::from_raw("quote"), Some(CalloutKind::Quote));
        assert_eq!(
            CalloutKind::from_raw("abstract"),
            Some(CalloutKind::Abstract)
        );
    }

    #[test]
    fn callout_kind_canonicalizes_all_obsidian_aliases() {
        // The 8 Obsidian alias mappings.
        assert_eq!(CalloutKind::from_raw("tldr"), Some(CalloutKind::Abstract));
        assert_eq!(
            CalloutKind::from_raw("summary"),
            Some(CalloutKind::Abstract)
        );
        assert_eq!(CalloutKind::from_raw("hint"), Some(CalloutKind::Tip));
        assert_eq!(CalloutKind::from_raw("important"), Some(CalloutKind::Tip));
        assert_eq!(CalloutKind::from_raw("check"), Some(CalloutKind::Success));
        assert_eq!(CalloutKind::from_raw("done"), Some(CalloutKind::Success));
        assert_eq!(CalloutKind::from_raw("help"), Some(CalloutKind::Question));
        assert_eq!(CalloutKind::from_raw("faq"), Some(CalloutKind::Question));
        assert_eq!(CalloutKind::from_raw("caution"), Some(CalloutKind::Warning));
        assert_eq!(
            CalloutKind::from_raw("attention"),
            Some(CalloutKind::Warning)
        );
        assert_eq!(CalloutKind::from_raw("fail"), Some(CalloutKind::Failure));
        assert_eq!(CalloutKind::from_raw("missing"), Some(CalloutKind::Failure));
        assert_eq!(CalloutKind::from_raw("error"), Some(CalloutKind::Danger));
        assert_eq!(CalloutKind::from_raw("cite"), Some(CalloutKind::Quote));
        // Legacy alias for the `> [!pending]` syntax existing sites use.
        assert_eq!(CalloutKind::from_raw("pending"), Some(CalloutKind::Todo));
    }

    #[test]
    fn callout_kind_is_case_insensitive() {
        assert_eq!(CalloutKind::from_raw("NOTE"), Some(CalloutKind::Note));
        assert_eq!(CalloutKind::from_raw("Warning"), Some(CalloutKind::Warning));
        assert_eq!(CalloutKind::from_raw("TLDR"), Some(CalloutKind::Abstract));
    }

    #[test]
    fn callout_kind_unknown_returns_none() {
        assert_eq!(CalloutKind::from_raw("xyz"), None);
        assert_eq!(CalloutKind::from_raw(""), None);
        assert_eq!(CalloutKind::from_raw("not-a-kind"), None);
    }

    #[test]
    fn callout_kind_slug_matches_canonical_name() {
        assert_eq!(CalloutKind::Note.as_slug(), "note");
        assert_eq!(CalloutKind::Abstract.as_slug(), "abstract");
        assert_eq!(CalloutKind::Warning.as_slug(), "warning");
        assert_eq!(CalloutKind::Danger.as_slug(), "danger");
    }

    #[test]
    fn callout_kind_default_title_is_capitalized() {
        assert_eq!(CalloutKind::Note.default_title(), "Note");
        assert_eq!(CalloutKind::Warning.default_title(), "Warning");
        assert_eq!(CalloutKind::Abstract.default_title(), "Abstract");
    }

    #[test]
    fn block_callout_round_trips_through_serde() {
        let original = Block::Callout {
            unknown_kind: None,
            group: None,
            heading: None,
            kind: CalloutKind::Warning,
            fold: Some(Fold::Open),
            title: Some("Hey".to_string()),
            children: vec![Block::Paragraph(vec![Inline::Text("body".into())])],
        };
        let s = serde_json::to_string(&original).expect("serialize");
        let back: Block = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(original, back);
    }

    #[test]
    fn inline_link_with_resolved_url_round_trips() {
        let original = Inline::Link {
            url: Url::resolved("../docs/", UrlKind::Wikilink),
            title: Some("Docs".to_string()),
            children: vec![Inline::Text("see".to_string())],
            is_wikilink: true,
            has_pothole: false,
        };
        let s = serde_json::to_string(&original).expect("serialize");
        let back: Inline = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(original, back);
    }

    #[test]
    fn inline_link_is_wikilink_serde_defaults_to_false() {
        // A missing `is_wikilink` field must default to `false`
        // (back-compat for serialized snapshots).
        let json =
            r#"{"link":{"url":{"unresolved":"docs/"},"title":null,"children":[{"text":"Docs"}]}}"#;
        let back: Inline = serde_json::from_str(json).expect("deserialize");
        match back {
            Inline::Link { is_wikilink, .. } => assert!(!is_wikilink),
            _ => panic!("expected Link"),
        }
    }
}

/// Whether an inline is only spaces: a soft break or the gap between words.
pub(crate) fn is_blank(inline: &Inline) -> bool {
    matches!(inline, Inline::Text(s) if s.trim().is_empty())
}

/// The words of a line that is one italic span and nothing else.
pub(crate) fn lone_italic(line: &[Inline]) -> Option<&[Inline]> {
    let mut shown = line.iter().filter(|i| !is_blank(i));
    match (shown.next(), shown.next()) {
        (Some(Inline::Emphasis(words)), None) if !words.is_empty() => Some(words),
        _ => None,
    }
}

/// The picture a link wraps, when the link holds nothing else.
pub(crate) fn linked_image(children: &[Inline]) -> Option<&Inline> {
    let mut shown = children.iter().filter(|c| !is_blank(c));
    let image = shown.next().filter(|i| matches!(i, Inline::Image { .. }))?;
    shown.next().is_none().then_some(image)
}

/// Whether a paragraph's inlines are nothing but links, with only spaces or
/// line breaks between them: a row of links, not a sentence holding one.
pub fn is_link_row(inlines: &[Inline]) -> bool {
    inlines.iter().any(|i| matches!(i, Inline::Link { .. }))
        && inlines.iter().all(|i| match i {
            Inline::Link { .. } | Inline::LineBreak => true,
            Inline::Text(t) => t.trim().is_empty(),
            _ => false,
        })
}

/// Whether the paragraph is one code span and nothing else: a line to copy.
pub fn is_code_line(inlines: &[Inline]) -> bool {
    matches!(inlines, [Inline::Code(_)])
}

/// The class a paragraph gets from its contents, a shape no CSS selector can
/// tell from a sentence: `moss-links` when it holds only links,
/// `moss-code-line` when it is one code span, `moss-bold-line` when it is one
/// bold run and nothing else.
pub fn paragraph_class(inlines: &[Inline]) -> Option<&'static str> {
    if is_text_link_row(inlines) {
        return Some("moss-links");
    }
    if is_code_line(inlines) {
        return Some("moss-code-line");
    }
    let mut shown = inlines.iter().filter(|i| !is_blank(i));
    matches!((shown.next(), shown.next()), (Some(Inline::Strong(_)), None)).then_some("moss-bold-line")
}

/// [`is_link_row`] where every link has words in it. A link around nothing but
/// a picture belongs to a figure or gallery, not to a row of buttons, and a
/// picture anywhere inside the link, however it is bolded or emphasised,
/// keeps it out.
pub fn is_text_link_row(inlines: &[Inline]) -> bool {
    /// Whether the inlines hold some words and no image at any depth.
    fn words_without_picture(inlines: &[Inline]) -> Option<bool> {
        let mut words = false;
        for i in inlines {
            match i {
                Inline::Image { .. } => return None,
                Inline::Text(t) => words |= !t.trim().is_empty(),
                Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) | Inline::Link { children: c, .. } => {
                    words |= words_without_picture(c)?;
                }
                Inline::LineBreak => {}
                _ => words = true,
            }
        }
        Some(words)
    }
    is_link_row(inlines)
        && inlines.iter().all(|i| match i {
            Inline::Link { children, .. } => words_without_picture(children) == Some(true),
            _ => true,
        })
}
