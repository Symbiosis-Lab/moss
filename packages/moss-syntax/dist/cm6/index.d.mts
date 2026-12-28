import { r as ParsedColour } from "../colour-BFqfeHZr.mjs";
import { HighlightStyle, syntaxTree } from "@codemirror/language";
import { Decoration, DecorationSet, EditorView, ViewPlugin, ViewUpdate } from "@codemirror/view";
import { EditorState, Extension, Facet, StateField, TransactionSpec } from "@codemirror/state";

//#region src/cm6/cm-active-lines.d.ts

/**
 * True if any selection range overlaps the closed interval [from, to].
 *
 * Boundary-inclusive (non-strict `<=`): a collapsed caret parked exactly at
 * `from` or `to` counts as touching, so a node revealed on edge contact is
 * editable. Strict operators are deliberately avoided — they cause the
 * "markers re-hide and trap the cursor outside the run" class of bugs.
 */
declare function nodeTouchesSelection(state: EditorState, from: number, to: number): boolean;
//#endregion
//#region src/cm6/cm-link-extract.d.ts

interface ExtractedTarget {
  wiki?: boolean;
  /** The link target text (URL path or wikilink page name). */
  target: string;
  /** Start offset of the target text in the document (inclusive). */
  from: number;
  /** End offset of the target text in the document (exclusive). */
  to: number;
  /**
   * Range of the ENCLOSING link node (the whole `[text](url)` / `[[Page]]`),
   * i.e. the unit cm-live-preview reveals as one. Feedback suppression keys on
   * THIS range so it matches per-node reveal granularity, while the dim mark /
   * diagnostic is still placed on the visible `from`/`to` target span.
   */
  nodeFrom: number;
  nodeTo: number;
}
/**
 * Walk the full syntax tree of `state` and return one `ExtractedTarget` for
 * every navigable link: standard markdown links and wikilinks.
 *
 * Results are in document order (tree iteration is depth-first, left-to-right).
 */
declare function extractLinkTargets(state: EditorState): ExtractedTarget[];
//#endregion
//#region src/cm6/cm-image-extract.d.ts

/**
 * True for the Lezer node names that mean "an asset embed": a standard
 * markdown image `![alt](url)` (`Image`) and a wikilink embed `![[file]]`
 * (`WikilinkEmbed`).
 *
 * Invariant: an embed is identified by node NAME. The old
 * `node.name === 'Image' && !getChild('URL')` discriminator was a negative
 * test four modules re-derived independently; this is the one predicate.
 */
declare function isEmbedNode(name: string): boolean;
interface ImageTarget {
  wiki?: boolean;
  /** The resolved asset reference: a URL path or a wikilink filename. */
  target: string;
  /** Start offset of the target span in the document (inclusive). */
  from: number;
  /** End offset of the target span in the document (exclusive). */
  to: number;
  /** The whole embed, brackets and width included; a shortcode attribute's own span. */
  nodeFrom: number;
  nodeTo: number;
  /** Parsed width token (`"55%"` or named) if present, else undefined. */
  width?: string;
  /**
   * True when the path was written as a shortcode ATTRIBUTE
   * (`:::hero {image=photo.jpg}`) rather than as a markdown embed.
   *
   * The editor draws its picture small below the fence line; an embed's is
   * drawn at the size the page gives it.
   */
  attr?: boolean;
}
/**
 * Pull a width segment out of pipe-delimited text; returns the first match.
 * Exported so the live-preview layer (cm-live-preview.ts) reuses this single
 * read-side width parser instead of writing a third copy — keeping editor↔build
 * parity (this module MIRRORS moss-core `parse_image_width`).
 */
declare function widthFromPipe(text: string): string | undefined;
/**
 * Recognize a pipe segment that is wholly a pixel size, Obsidian's `N` or
 * `NxM` (ASCII digits, each at least 1). MIRROR of moss-core
 * `media::parse_pixel_size`.
 */
declare function parsePixelSize(seg: string): {
  width: number;
  height?: number;
} | undefined;
/**
 * Pipe text without its pixel size, read off the last segment as Obsidian
 * reads it. MIRROR of moss-core `media::split_pixel_size`.
 */
declare function withoutPixelSize(text: string): string;
/** Which syntax produced an embed. */
type EmbedSyntax = 'markdown-image' | 'wikilink-embed';
/** Everything a consumer needs from an embed node, read from the tree. */
interface EmbedParts {
  syntax: EmbedSyntax;
  /** The asset reference text. */
  target: string;
  /** Where the target is written: the URL of a markdown image, the path of a wikilink embed. */
  targetFrom: number;
  targetTo: number;
  /** Display text (the pothole for `![[a|b]]`, the alt text for `![b](a)`). */
  alt: string;
  /**
   * The raw `|`-delimited pothole text, or null when the embed has none.
   *
   * Distinct from `alt`, which falls back to the target when a wikilink embed
   * carries no pothole: `![[a.png]]` has alt `'a.png'` and pothole `null`.
   * A markdown image has no pothole at all — its width rides in the alt text.
   */
  pothole: string | null;
  /** Parsed width token (`"55%"` or named) if present. */
  width?: string;
}
/**
 * Structural slice of a Lezer node ref — matching this module's existing
 * convention of never importing @lezer/common.
 */
interface EmbedNodeRef {
  name: string;
  from: number;
  to: number;
  node: {
    getChild(name: string): {
      from: number;
      to: number;
    } | null;
  };
}
/** Structural slice of a Lezer SyntaxNode (avoids importing @lezer/common). */
interface TreeNode {
  name: string;
  from: number;
  to: number;
  getChild(name: string): TreeNode | null;
  parent: TreeNode | null;
}
interface DocSlice {
  sliceString(from: number, to: number): string;
}
/**
 * Read an embed node's target, display text and width FROM THE TREE.
 *
 * This is the single accessor that replaced four independent hand-rolled
 * re-scans of the raw source (in this module, cm-live-preview and
 * cm-email-guard) — the "parse once, lower to many" rule: never a
 * second hand-rolled scan of source the Lezer tree already models.
 *
 * Discriminates on `node.name`, never on the presence of a `URL`
 * child. Returns null when the node is not an embed, is structurally
 * incomplete, or has an empty target — `![[]]` (which the slash menu inserts
 * on every image verb) and `![]()` must NOT enter the resolve batch.
 */
declare function embedParts(node: EmbedNodeRef, doc: DocSlice): EmbedParts | null;
/**
 * The five params the folder-listing branch of the build acts on.
 *
 * `size` is deliberately absent: the listing branch ignores sizing entirely
 * (`moss_core::resolve::embed_renderer::folder_list`), so charting it would
 * promise the author something the site does not do.
 *
 * `style`, `depth` and `group` are `string`, never a union — the build keeps
 * any value for them and a narrower type here would silently drop a param the
 * site honours.
 */
interface FolderEmbedParams {
  style?: string;
  sort?: 'date' | 'date-asc' | 'order' | 'title';
  depth?: string;
  group?: string;
  limit?: number;
}
/**
 * Parse the `key:value,key:value` pothole of a folder embed.
 *
 * Parity with the build's `parse_params` is GATED, not asserted in prose:
 * `crates/moss-core/tests/fixtures/folder-embed-params.vectors.json` is run by
 * this module's test AND by `crates/moss-core/tests/it/folder_embed_params.rs`.
 * **Add a vector before you add a key** — a param added on the Rust side alone
 * produces a silently missing chip rather than a red test.
 *
 * The rule most easily got wrong, and the reason the vectors exist: each keyed
 * token ASSIGNS, so a later unparseable value CLEARS an earlier good one
 * (`sort:weight,sort:weght` → no sort). Bare tokens produce none of the five.
 */
declare function parseFolderParams(raw: string): FolderEmbedParams;
/**
 * The parsed folder pothole of an embed, or **null** when this is not a
 * wikilink embed.
 *
 * Null for a markdown image `![](/annals/)` on purpose: the build dispatches a
 * folder-listing marker only from the `![[…]]` form, so that form lists
 * nothing and a card must not claim otherwise.
 */
declare function folderParamsFromEmbed(parts: EmbedParts): FolderEmbedParams | null;
/** A `[…](url)` link whose entire text is one embed — ONE clickable image. */
interface LinkedEmbed {
  /** The embed that is the link's whole text. */
  embed: TreeNode;
  /** The whole `[…](url)` span. */
  link: {
    from: number;
    to: number;
  };
  href: string;
  urlFrom: number;
  urlTo: number;
}
/**
 * Recognise `[![[x.png]]](/url)` / `[![alt](x.png)](/url)` — a link whose text
 * is exactly one embed, which live preview renders as one clickable image.
 *
 * SHAPE ONLY. Non-null iff all of:
 *   1. the node is a `Link`;
 *   2. it has a `URL` child spanning a non-empty string (so `[…][ref]` and
 *      `[…]()` are rejected — they have no destination to click through to);
 *   3. it has exactly one embed child;
 *   4. the link's text is ONLY that embed (rejects `[see ![[x]] here](/u)` and
 *      `[![[a]] ![[b]]](/u)`);
 *   5. the whole thing is on ONE line — the multi-line card form
 *      (`[` \n … \n `](url)`) is `findBlockLinks`' domain, and keeping this
 *      single-line means this introduces no new overlap with it.
 */
declare function linkedEmbedOf(link: TreeNode, doc: DocSlice): LinkedEmbed | null;
/** The linked-embed unit an embed node belongs to, or null if it is bare. */
declare function linkUnitOfEmbed(embed: TreeNode, doc: DocSlice): LinkedEmbed | null;
/**
 * Walk the syntax tree of `state` and return one `ImageTarget` for every
 * image or asset embed:
 *
 *   - `![alt](url)`     → `{ target: url, from: urlFrom, to: urlTo }`
 *   - `![[file.png]]`   → `{ target: 'file.png', from: pathFrom, to: pathTo }`
 *   - `![[f.png|alt]]`  → `{ target: 'f.png', from: pathFrom, to: pathTo }`
 *
 * …plus the one place an asset is named OUTSIDE an embed — a shortcode
 * attribute on an opening fence:
 *
 *   - `:::hero {image=p.jpg}` → `{ target: 'p.jpg', …, attr: true }`
 *
 * That last case is why this function is the right seam for it rather than a
 * fourth scanner: resolution, the broken-asset underline and the hover
 * popover all read this one list, so a hero's image joins all three at once.
 *
 * Results are in document order (depth-first, left-to-right tree iteration) —
 * `cm-reference-resolver` feeds them straight to a `RangeSetBuilder`, which
 * requires it. A shortcode's target is pushed when its OPEN LINE is entered,
 * and everything already pushed lies before that line, so order holds.
 */
declare function extractImageTargets(state: EditorState): ImageTarget[];
/**
 * Locate the Image node a block widget belongs to, AT GESTURE TIME.
 *
 * Block image/embed widgets must not bake absolute document positions into
 * their DOM: `eq()` deliberately excludes positions (so edits above the image
 * reuse the DOM without an <img> flash), which means a captured `nodeFrom`
 * goes stale after any edit above. Instead, the widget asks the view where its
 * DOM currently sits (`view.posAtDOM`) and resolves the Image node on that
 * line fresh from the syntax tree.
 *
 * `intraLineOffset` is the Image node's offset WITHIN its source line,
 * captured at build time. It is stable under edits above the line and
 * disambiguates multiple images anchored to the same line end: the candidate
 * whose intra-line offset is closest wins.
 *
 * Returns null when the widget's position cannot be mapped or no Image node
 * exists on the line (e.g. the source was deleted mid-gesture) — callers
 * must treat that as "do not commit".
 */
declare function imageNodeAtWidget(view: {
  state: EditorState;
  posAtDOM(node: Node): number;
}, dom: Node, intraLineOffset: number): {
  from: number;
  to: number;
} | null;
/**
 * Resolve the embed node enclosing `pos` — the source span a width rewrite
 * replaces. Handles BOTH `![alt](url)` and every `![[…]]` form (folder, PDF,
 * video, iframe), because both are embeds by name.
 *
 * The one owner of the resolveInner-and-climb, so a caller cannot climb for
 * `'Image'` only and silently no-op on every wikilink embed.
 *
 * Returns null when `pos` is not inside an embed.
 */
declare function embedNodeAt(state: EditorState, pos: number): {
  from: number;
  to: number;
} | null;
//#endregion
//#region src/cm6/cm-criticmarkup.d.ts
type CMType = 'addition' | 'deletion' | 'substitution' | 'highlight' | 'comment';
interface ParsedMark {
  /** Character offset of the opening `{` */
  from: number;
  /** Character offset just after the closing `}` */
  to: number;
  /** Token type */
  type: CMType;
  /** For substitution only: offset of the `~>` split */
  mid?: number;
}
/**
 * Parse CriticMarkup tokens from the document, skipping tokens inside code
 * regions (fenced blocks, indented blocks, inline spans) as reported by the
 * SYNTAX TREE — the same code regions the editor highlights as code.
 *
 * @returns Array of parsed marks in document order.
 */
declare function parseMarks(state: EditorState): ParsedMark[];
/**
 * CM6 extension that highlights CriticMarkup tokens.
 *
 * Incremental strategy (PATTERN 7): on each transaction, `RangeSet.map` re-
 * positions the existing decorations through the change set in O(log n). Only
 * when the change inserts/deletes a CriticMarkup or code trigger character —
 * or the change is unusually large — do we fall back to a full re-parse.
 * Typical typing of plain prose costs one `RangeSet.map`, not a whole-document
 * regex scan. Effect-only transactions rebuild only when the incremental
 * parse advanced (code masking beyond the initially-parsed region).
 */
declare function criticmarkupExtension(): Extension;
//#endregion
//#region src/cm6/cm-highlight.d.ts
declare const mossHighlight: HighlightStyle;
declare function mossHighlightExtension(): Extension;
//#endregion
//#region src/cm6/cm-shortcode-block.d.ts
interface ShortcodeBlockStrings {
  /** Inline label after a deprecated `---` cell divider. */
  legacyDividerLabel: () => string;
  /** Tooltip on that label. */
  legacyDividerTooltip: () => string;
  /** The muted name of a grid's `n`th cell, drawn on the `+++` before it. */
  cellLabel: (n: number) => string;
}
interface ShortcodeBlockInfo {
  from: number;
  to: number;
  name: string;
  attrs: string;
  closeFrom: number;
  arity: number;
  /** How many blocks enclose it, itself included: the outermost is 1. Its rail place; the stylesheet caps how many rails draw. */
  depth: number;
  /** How many named blocks enclose it, itself included. A nameless block (`::: {.row}`) has a rail and no shading of its own. */
  shade: number;
  /** The depth of the innermost named block around it, itself included, or 0: the rail its shading starts at. */
  shadeFrom: number;
  children: ShortcodeBlockInfo[];
}
/** The margin run of a paired fence: an opening fence's colons, a closing fence whole. `depth` is the nesting depth (1 outermost). */
interface ShortcodeFence {
  from: number;
  to: number;
  role: 'open' | 'close';
  depth: number;
}
type Tree = ReturnType<typeof syntaxTree>;
/** A `+++` that divides a paired block's cells: `from`/`to` is its text on the line, `cell` the number of the cell it opens (the first cell is 1), `block` the name of the block it divides. */
interface ShortcodeDivider {
  from: number;
  to: number;
  cell: number;
  block: string;
}
interface ShortcodePairs {
  blocks: ShortcodeBlockInfo[];
  /** Document order. */
  dividers: ShortcodeDivider[];
  /** Document order. */
  fences: ShortcodeFence[];
}
interface ShortcodeBlockState extends ShortcodePairs {
  decorations: DecorationSet;
}
/** The pairing every reader of the blocks needs, rebuilt with the decorations when the document changes or the parse advances. An extension that reads it lists it; the editor's `shortcodeBlockExtension` shares it. */
declare const shortcodeBlockField: StateField<ShortcodeBlockState>;
/** The TOP-LEVEL blocks of the document as the field last paired them (needs `shortcodeBlockField` installed); each carries its nested `children`. On a long document that is only as far as the parse has reached: a command that must see every pair uses `shortcodeBlocksIn` on a forced tree. */
declare const collectShortcodeBlocks: (state: EditorState) => ShortcodeBlockInfo[];
/** The top-level blocks of `tree`, paired afresh (the field's pairing stops where its tree does). */
declare const shortcodeBlocksIn: (state: EditorState, tree: Tree) => ShortcodeBlockInfo[];
/** The margin runs of every paired fence, in document order. */
declare const shortcodeFences: (state: EditorState) => readonly ShortcodeFence[];
/** The `+++` cell dividers inside paired blocks, in document order (needs `shortcodeBlockField` installed). */
declare const shortcodeDividers: (state: EditorState) => readonly ShortcodeDivider[];
/** The start of every line of `block`, its fences included. */
declare function blockLineStarts(state: EditorState, block: ShortcodeBlockInfo): number[];
/** Flatten a block tree to a document-ordered list (parent before children). */
declare function flattenBlocks(blocks: ShortcodeBlockInfo[]): ShortcodeBlockInfo[];
/**
 * Char ranges covered by every `:::` fence BODY — the open and close fence
 * lines excluded, document order, non-overlapping.
 *
 * Only TOP-LEVEL blocks contribute a range. A nested `::::buttons` lives inside
 * its parent's body by construction, so adding it would produce a second range
 * covering ground the parent already covers — and a caller asking "is this
 * position in a fence body?" would then have to dedupe. One range per top-level
 * block answers that question in one pass.
 *
 * Exists so the editor can render a fence body at STRUCTURE density (media
 * become one-line tokens) while ordinary body text is untouched. Lives here
 * rather than in the editor so there stays exactly one reader of the block
 * tree; two readers of the same structure drift.
 */
declare function shortcodeBodyRanges(state: EditorState): {
  from: number;
  to: number;
}[];
/** True when `pos` falls inside any fence body. Linear over the ranges, which
 *  number one per top-level block on the page — the caller that runs per
 *  syntax-tree node computes the ranges ONCE and passes them in. */
declare function inShortcodeBody(ranges: {
  from: number;
  to: number;
}[], pos: number): boolean;
/** A body line that is exactly `+++` — the cell divider (mirrors the Rust
 *  `split_grid_cells` / `cells::split_cells` rule; legacy `---` form omitted). */
declare function isCellDividerLine(text: string): boolean;
/**
 * A body line that is exactly `---` — the OLD spelling of a cell divider.
 * Still accepted by the build (`split_grid_cells`), still deprecated, and only
 * ever a divider inside `:::grid`: `split_cells`, which every other cell type
 * uses, does not know `---` at all. Mirrors `match_divider` in the Rust
 * `editor_scan`, which likewise flags `---` only at grid depth.
 */
declare function isLegacyDividerLine(text: string): boolean;
/**
 * True when the INNERMOST block containing `lineFrom` in its body is a
 * cell-dividing shortcode (grid or buttons). A `+++` inside a nested
 * `::::buttons` still divides (buttons is a cell type); it renders as literal
 * body text only when the innermost container is a NON-cell type (e.g. hero) —
 * matching the build, which splits cells per-block, not recursively.
 */
declare function dividesCellsAt(lineFrom: number, subtree: ShortcodeBlockInfo[]): boolean;
/**
 * True when a `---` on this line is a deprecated cell divider rather than
 * ordinary content — i.e. the innermost enclosing block is a `:::grid`.
 * Inside `:::buttons` (or anywhere else) `---` is just text, and hinting
 * there would be wrong.
 */
declare function legacyDividesCellsAt(lineFrom: number, subtree: ShortcodeBlockInfo[]): boolean;
/** The lines of `block`'s own cell dividers (`+++`, and the old `---` in a grid), never those of a block nested in it. */
declare function ownDividerLines(state: EditorState, block: ShortcodeBlockInfo): {
  from: number;
  to: number;
}[];
/**
 * Count the legacy `---` dividers the Rust `editor_scan` would also count:
 * only those directly in a TOP-LEVEL `:::grid` body. Exists so the dev-only
 * divergence check can compare the two parsers on dividers, not just on block
 * names — the grid-only rule above is now written twice and would otherwise
 * drift silently.
 */
declare function topLevelLegacyDividerCount(state: EditorState): number;
interface ShortcodeBlockOptions {
  strings?: Partial<ShortcodeBlockStrings>;
}
declare function shortcodeBlockExtension(opts?: ShortcodeBlockOptions): Extension;
//#endregion
//#region src/cm6/cm-shortcode-caret-rail.d.ts
/** Needs `shortcodeBlockField` installed before it. */
declare const shortcodeCaretRail: Extension;
//#endregion
//#region src/cm6/cm-shortcode-pick.d.ts
/** Needs `shortcodeBlockField` installed before it. */
declare const shortcodePick: Extension;
//#endregion
//#region src/cm6/cm-link-clickable.d.ts
interface EditorReferenceResolution {
  /** The original reference text that was classified. */
  target: string;
  /** Whether the reference was resolved in embed context. */
  is_embed: boolean;
  /** The classified kind — discriminated on `kind.kind` ("link", "external", "anchor", "not-found", …). */
  kind: {
    kind: string;
  };
  /** For file/asset embed kinds: the enriched asset. Null for non-asset kinds.
   *  `absolute_path` is the asset's source file — what following the embed
   *  opens (cm-link-nav), the sibling of `resolved_path` below. */
  resolved: {
    provenance: string;
    absolute_path: string;
  } | null;
  /** For Link kinds: the resolved deployed URL. */
  url: string | null;
  /** For Link kinds with a `#fragment`: the anchor. */
  anchor: string | null;
  /** The absolute source FILE this reference opens when followed: a resolved
   *  internal Link, or a FolderListing embed (the folder's index source, never
   *  the directory). Always a file — every consumer opens it. */
  resolved_path: string | null;
  /** Human-readable diagnostic note (separator-fallback / case-mismatch / …). */
  message: string | null;
  /** For Ambiguous: all candidate paths. */
  candidates: string[];
}
/** The syntax-aware lookup a host's reference cache exposes. */
interface ReferenceCacheRead {
  get(text: string, isEmbed: boolean, wiki?: boolean): EditorReferenceResolution | undefined;
}
/**
 * `cm-link-clickable` on every link NODE and every EMBED node — the class the
 * host's Cmd/Ctrl-held cursor rule keys on. Exported for unit tests.
 *
 * Embeds are a separate walk rather than an addition to `extractLinkTargets`:
 * that extractor skips `WikilinkEmbed` on purpose, because a host may render an
 * embed in place of its text. While it is rendered its source is hidden and
 * nothing is painted; the moment the cursor reveals the raw `![[ … ]]`, a press
 * follows it and the hand must say so.
 */
declare function buildLinkDecorations(state: EditorState): DecorationSet;
/** The followable-cursor mark, rebuilt as the document or the viewport changes. */
declare function linkClickableExtension(): Extension;
//#endregion
//#region src/cm6/cm-footnote.d.ts
/** A decoration to place, in the shape cm-live-preview collects. */
interface FootnoteDeco {
  from: number;
  to: number;
  deco: Decoration;
}
/** Direct children of `node` named `name`, in order. */
declare function childrenNamed(node: {
  cursor(): {
    firstChild(): boolean;
    nextSibling(): boolean;
    name: string;
    from: number;
    to: number;
  };
}, name: string): Array<{
  from: number;
  to: number;
}>;
/** Where a footnote label is written: the whole construct, and its label span. */
interface FootnoteSite {
  /** The whole `[^1]` / `[^1]: …` node. */
  from: number;
  to: number;
  /** The label text alone — where a jump puts the caret, and what is raised. */
  labelFrom: number;
  labelTo: number;
  /** End of the trailing mark (`]` or `]:`), i.e. the end of the CHROME. On a
   *  definition this is well short of `to`; the note body follows. */
  markEnd: number;
}
/**
 * Every footnote in the document, indexed by label: where it is defined, and
 * where it is first referenced.
 *
 * One walk answers all three questions the feature asks — may this marker
 * render (is it defined), does this definition earn a back-jump (is it
 * referenced), and where does either jump land. Splitting them across three
 * walks is how a marker and its jump end up disagreeing about which
 * definition is "the" one when a label is defined twice.
 *
 * Duplicate labels: FIRST wins, on both sides. The build renders the first
 * definition's body and back-links to the first reference, so the
 * editor's jump lands where the reader's would.
 */
declare function footnoteIndex(state: EditorState): {
  definitions: Map<string, FootnoteSite>;
  firstRefs: Map<string, FootnoteSite>;
};
/**
 * Where following the footnote at `pos` should land, or null.
 *
 * A footnote is a reference like any other, so it answers the same two
 * gestures every other reference does (Cmd/Ctrl+click and Mod-Enter, wired in
 * cm-link-nav.ts) — but it navigates WITHIN the document rather than opening a
 * file, so it cannot go through `navigateToReference`.
 *
 * Both directions, matching what the built page gives a reader:
 *   - on a marker  → its definition;
 *   - on a definition's MARKER → its first reference (the build's `↩`
 *     back-link).
 *
 * The definition side is deliberately scoped to the `[^1]:` chrome rather than
 * the whole note. The note body is prose the author edits, and Mod-Enter with
 * the caret in the middle of a sentence should insert a line, not teleport.
 *
 * Ends excluded, the rule `followTargetAt` uses and for the same reason: at
 * `node.from` the caret is beside the construct, not on it, and Mod-Enter
 * should still be Mod-Enter there.
 */
declare function footnoteJumpTarget(state: EditorState, pos: number): FootnoteSite | null;
/**
 * Decorations for every footnote marker and definition in `state`.
 *
 * Returns an empty array for the overwhelmingly common case of a document
 * with no footnotes, so the cost of the feature on an ordinary page is one
 * tree walk that matches nothing.
 */
declare function footnoteDecorations(state: EditorState): FootnoteDeco[];
/** Base styles, so the feature needs no edit to a stylesheet to work. */
declare const footnoteTheme: Extension;
/** Test-only seam onto the live plugin instance, so a test can read its
 *  current decoration set without going through the DOM. Production code
 *  never imports this, only the test file does. */
declare const footnoteViewPluginForTest: ViewPlugin<{
  decorations: DecorationSet;
  update(update: ViewUpdate): void;
  build(view: EditorView): DecorationSet;
}, undefined>;
/**
 * The extension: a ViewPlugin that decorates the visible document, plus the
 * base theme. Registered separately from other syntax passes — the two
 * produce disjoint ranges, and keeping this pass standalone means the
 * footnote feature is one file to read and one line to remove.
 */
declare function footnoteExtension(): Extension;
//#endregion
//#region src/style-tokens.d.ts
/** A build's token table: its tokens by group, names without the `--`. */
type TokenTable = Readonly<Record<string, readonly {
  name: string;
  value: string;
}[]>>;
//#endregion
//#region src/cm6/cm-token-widget.d.ts
interface Definition {
  value: string;
  at: number;
  count: number;
}
interface TokenWidgetStrings {
  /** Accessible name of a font token's faces. */
  faces: (name: string) => string;
  /** Accessible name of a token's step slider. */
  steps: (name: string) => string;
  /** Accessible name of a token's value field. */
  value: (name: string) => string;
  /** Accessible name of the palette under a colour value on a rule line. */
  palette: () => string;
}
/**
 * `at` is the start of the token line's value. `value` is null when the
 * gesture ends without a write, so the line's own value stands again; `written`
 * marks the value the aid has just written over it.
 */
interface TokenScrub {
  at: number;
  value: string | null;
  written?: true;
}
/** What the style aid lends its widget: the file's tokens, its colour swatch and picker, its one write and its scrub. */
interface TokenWidgetHost {
  swatch: (state: EditorState, from: number, to: number) => {
    css: string;
    label: string;
  } | null;
  pickColour: (view: EditorView, from: number, to: number) => void;
  write: (view: EditorView, from: number, to: number, insert: string) => void;
  scrub: (view: EditorView, scrub: TokenScrub) => void;
  /** The colour value touching `pos` outside a custom property's own line: the palette's target. */
  ruleColour: (state: EditorState, pos: number, defs: ReadonlyMap<string, Definition>) => {
    from: number;
    to: number;
  } | null;
  strings: TokenWidgetStrings;
  /** The build's token table, for the choices a file does not declare. */
  tokenTable?: TokenTable;
}
//#endregion
//#region src/cm6/cm-colour.d.ts
interface StyleAidStrings extends TokenWidgetStrings {
  /** Label of a swatch that opens the picker. */
  pick: () => string;
  /** Label of a token's swatch: what it resolves to. */
  token: (name: string, value: string) => string;
  /** The same, for a token this file defines more than once (a dark-mode override, say): the swatch shows the first. */
  tokenFirstOf: (name: string, value: string, count: number) => string;
  /** The contrast ratio as the mark shows it (`4.4`; a host formats it for its locale). */
  ratio: (value: number) => string;
  /** Label of the contrast mark, given the ratio as `ratio` formats it. */
  contrast: (ratio: string) => string;
}
interface StyleAidOptions {
  /** Annotations for the aid's edits, e.g. the host's history isolation so one pick is one undo step. */
  writeAnnotations?: () => TransactionSpec['annotations'];
  /** A token line's value as a gesture moves it (the picker, the step slider), and the value the aid writes there. */
  onScrub?: (view: EditorView, scrub: TokenScrub) => void;
  strings?: Partial<StyleAidStrings>;
  /** The build's token table: its spacing scale is offered as steps for a token the file declares none of, and its colours as the palette. */
  tokenTable?: TokenWidgetHost['tokenTable'];
}
/** A colour value in the document: a literal, or a `var()` that resolves to one. */
interface ColourValue {
  from: number;
  to: number;
  colour: ParsedColour;
  /** Set for a `var()`: the property's name, where this file first defines it (null when only the host knows it), and how often. */
  token?: Token;
}
/** A pick is written once the picker has been still this long, so a drag is one edit, not hundreds. */
declare const PICK_SETTLE_MS = 400;
interface Token {
  name: string;
  definedAt: number | null;
  definitions: number;
}
/** The colour values between `from` and `to`. */
declare function collectColourValues(state: EditorState, from?: number, to?: number): ColourValue[];
interface ContrastMark {
  at: number;
  ratio: number;
}
/**
 * Rules that set both `color` and an opaque single background colour whose
 * contrast is under 4.5:1. The mark goes after the `color` value.
 */
declare function collectContrastMarks(state: EditorState, from?: number, to?: number): ContrastMark[];
/** The colour value under (or touching) the caret, if any. */
declare function colourValueAtCaret(state: EditorState, head?: number, colours?: readonly {
  name: string;
  value: string;
}[]): ColourValue | null;
declare function styleAid(options?: StyleAidOptions): Extension;
/** The "act at the caret" command, for the host to bind to a key and a menu. */
declare const styleAidCommand: Facet<(view: EditorView) => boolean, ((view: EditorView) => boolean) | null>;
/** Open the picker for the colour at the caret, or else move into the token widget under its line; false when there is neither (so a keymap falls through). */
declare function openStyleAid(view: EditorView): boolean;
//#endregion
export { CMType, ColourValue, ContrastMark, EditorReferenceResolution, EmbedNodeRef, EmbedParts, EmbedSyntax, ExtractedTarget, FolderEmbedParams, FootnoteDeco, FootnoteSite, ImageTarget, LinkedEmbed, PICK_SETTLE_MS, ParsedMark, ReferenceCacheRead, ShortcodeBlockInfo, ShortcodeBlockOptions, ShortcodeBlockStrings, ShortcodeDivider, ShortcodeFence, StyleAidOptions, StyleAidStrings, type TokenScrub, TreeNode, blockLineStarts, buildLinkDecorations, childrenNamed, collectColourValues, collectContrastMarks, collectShortcodeBlocks, colourValueAtCaret, criticmarkupExtension, dividesCellsAt, embedNodeAt, embedParts, extractImageTargets, extractLinkTargets, flattenBlocks, folderParamsFromEmbed, footnoteDecorations, footnoteExtension, footnoteIndex, footnoteJumpTarget, footnoteTheme, footnoteViewPluginForTest, imageNodeAtWidget, inShortcodeBody, isCellDividerLine, isEmbedNode, isLegacyDividerLine, legacyDividesCellsAt, linkClickableExtension, linkUnitOfEmbed, linkedEmbedOf, mossHighlight, mossHighlightExtension, nodeTouchesSelection, openStyleAid, ownDividerLines, parseFolderParams, parseMarks, parsePixelSize, shortcodeBlockExtension, shortcodeBlockField, shortcodeBlocksIn, shortcodeBodyRanges, shortcodeCaretRail, shortcodeDividers, shortcodeFences, shortcodePick, styleAid, styleAidCommand, topLevelLegacyDividerCount, widthFromPipe, withoutPixelSize };