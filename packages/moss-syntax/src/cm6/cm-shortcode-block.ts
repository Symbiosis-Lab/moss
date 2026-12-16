/**
 * Block-decoration StateField for shortcode blocks: pairs Open↔Close fence
 * markers from the synchronous Lezer tree and decorates them. The document alone
 * decides how a block's layout and text render; the caret only colours one rail (`cm-shortcode-caret-rail.ts`). The colons of a paired opening
 * fence and the whole closing fence hang into the margin (see `shortcodeFences`).
 *
 * On a long document the tree can stop short of the end; the field rebuilds when
 * the parse advances (`treeAdvanced`), so late blocks decorate once it reaches them.
 */

import { EditorView, Decoration, WidgetType } from '@codemirror/view';
import type { DecorationSet } from '@codemirror/view';
import { EditorState, Facet, StateField, RangeSetBuilder, type Extension, type Transaction } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { SHORTCODE_OPEN_RE, isOpenMatch, parseAttrKvSpans } from '../shortcode.js';

// ── Host strings seam ─────────────────────────────────────────────────────────
// This module used to call moss's `t()` directly; the package must not know
// about any host's i18n. Each string is a THUNK, not a value, because the old
// code called `t()` at widget-DOM time (`toDOM`) — locale-reactive: a locale
// switch re-renders with fresh text. Hosts that want that pass `() => t('…')`;
// hosts that don't pass nothing and get the English defaults.
export interface ShortcodeBlockStrings {
  /** Inline label after a deprecated `---` cell divider. */
  legacyDividerLabel: () => string;
  /** Tooltip on that label. */
  legacyDividerTooltip: () => string;
  /** The muted name of a grid's `n`th cell, drawn on the `+++` before it. */
  cellLabel: (n: number) => string;
}

const DEFAULT_STRINGS: ShortcodeBlockStrings = {
  legacyDividerLabel: () => 'old divider — use +++',
  legacyDividerTooltip: () =>
    'The grid still splits here, but --- is the old way to write a cell divider. Replace it with +++.',
  cellLabel: (n) => `Cell ${n}`,
};

export interface ShortcodeBlockInfo {
  from: number;       // start of the open-fence line
  to: number;         // end of the close-fence line
  name: string;
  attrs: string;
  closeFrom: number;  // start of the close-fence line
  arity: number;      // colon count of the fence (3 for `:::`, 4 for `::::`, …)
  /** How many blocks enclose it, itself included: the outermost is 1. Its rail place; the stylesheet caps how many rails draw. */
  depth: number;
  /** How many named blocks enclose it, itself included. A nameless block (`::: {.row}`) has a rail and no shading of its own. */
  shade: number;
  /** The depth of the innermost named block around it, itself included, or 0: the rail its shading starts at. */
  shadeFrom: number;
  children: ShortcodeBlockInfo[]; // nested blocks (e.g. `::::buttons` in `:::grid`)
}

/** The margin run of a paired fence: an opening fence's colons, a closing fence whole. `depth` is the nesting depth (1 outermost). */
export interface ShortcodeFence {
  from: number;
  to: number;
  role: 'open' | 'close';
  depth: number;
}

type Tree = ReturnType<typeof syntaxTree>;

/** A `+++` that divides a paired block's cells: `from`/`to` is its text on the line, `cell` the number of the cell it opens (the first cell is 1), `block` the name of the block it divides. */
export interface ShortcodeDivider {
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

/**
 * Pair Open↔Close fence markers with a plain stack: a close pops the innermost
 * open, whatever its colon count. Each block carries its nested `children`.
 * When the tree stops short of the document, an open still waiting for its close
 * keeps its margin run, so it does not flicker unhung when the parse reaches the close.
 */
function pairShortcodes(state: EditorState, tree: Tree): ShortcodePairs {
  interface OpenMarker { from: number; arity: number; name: string; attrs: string; children: ShortcodeBlockInfo[]; fence: ShortcodeFence; depth: number; shade: number; shadeFrom: number; }
  const stack: OpenMarker[] = [];
  const blocks: ShortcodeBlockInfo[] = [];
  const fences: ShortcodeFence[] = [];
  tree.iterate({
    enter(node) {
      if (node.name === 'ShortcodeOpenLine') {
        const lineFrom = state.doc.lineAt(node.from).from;
        const m = SHORTCODE_OPEN_RE.exec(state.doc.sliceString(lineFrom, node.to));
        const arity = m ? m[2].length : 3;
        let name = '', attrs = '';
        const c = node.node.cursor();
        if (c.firstChild()) {
          do {
            if (c.name === 'ShortcodeName') name = state.doc.sliceString(c.from, c.to);
            else if (c.name === 'ShortcodeAttrs') attrs = state.doc.sliceString(c.from, c.to).trim();
          } while (c.nextSibling());
        }
        const outer = stack[stack.length - 1];
        const depth = stack.length + 1;
        const fence: ShortcodeFence = { from: node.from, to: node.from + arity, role: 'open', depth };
        stack.push({ from: lineFrom, arity, name, attrs, children: [], fence, depth, shade: (outer?.shade ?? 0) + (name ? 1 : 0), shadeFrom: name ? depth : outer?.shadeFrom ?? 0 });
      } else if (node.name === 'ShortcodeCloseLine') {
        // A bare colon line closes the innermost open block, whatever its
        // colon count; with nothing open it is ordinary text.
        const open = stack.pop();
        if (open) {
          const block: ShortcodeBlockInfo = {
            from: open.from, to: node.to, name: open.name, attrs: open.attrs,
            closeFrom: node.from, arity: open.arity, children: open.children, depth: open.depth, shade: open.shade, shadeFrom: open.shadeFrom,
          };
          if (stack.length > 0) stack[stack.length - 1].children.push(block);
          else blocks.push(block);
          fences.push(open.fence, {
            from: node.from, to: node.from + state.doc.sliceString(node.from, node.to).trimEnd().length, role: 'close', depth: open.fence.depth,
          });
        }
      }
    },
  });
  if (tree.length < state.doc.length) for (const open of stack) fences.push(open.fence);
  return { blocks, fences: fences.sort((a, b) => a.from - b.from), dividers: dividersOf(state, blocks) };
}

/** The `+++` lines of every block's own cells, once per pairing. The cell number counts the retired `---` too, as the build does. */
function dividersOf(state: EditorState, blocks: ShortcodeBlockInfo[]): ShortcodeDivider[] {
  const out: ShortcodeDivider[] = [];
  for (const block of flattenBlocks(blocks)) {
    ownDividerLines(state, block).forEach((l, i) => {
      const text = state.doc.sliceString(l.from, l.to);
      if (isCellDividerLine(text)) out.push({ from: l.from + text.length - text.trimStart().length, to: l.from + text.trimEnd().length, cell: i + 2, block: block.name });
    });
  }
  return out.sort((a, b) => a.from - b.from);
}

/**
 * True when the incremental parse extended the tree without a doc change —
 * the parse worker's effect-only transactions on large documents. Without
 * this trigger, blocks beyond the initially-parsed region never decorate
 * until the next edit or cursor move (scrolling produces no transaction at
 * all for StateFields).
 */
function treeAdvanced(tr: Transaction): boolean {
  return syntaxTree(tr.state) != syntaxTree(tr.startState);
}

interface ShortcodeBlockState extends ShortcodePairs { decorations: DecorationSet }

const shortcodeStringsFacet = Facet.define<Partial<ShortcodeBlockStrings>, ShortcodeBlockStrings>({
  combine: (parts) => Object.assign({ ...DEFAULT_STRINGS }, ...parts),
});

const buildState = (state: EditorState): ShortcodeBlockState => {
  const pairs = pairShortcodes(state, syntaxTree(state));
  return { ...pairs, decorations: buildBlockDecorations(state, pairs.blocks, pairs.dividers, state.facet(shortcodeStringsFacet)) };
};

/** The pairing every reader of the blocks needs, rebuilt with the decorations when the document changes or the parse advances. An extension that reads it lists it; the editor's `shortcodeBlockExtension` shares it. */
export const shortcodeBlockField = StateField.define<ShortcodeBlockState>({
  create: buildState,
  update(value, tr) {
    if (!tr.docChanged && !treeAdvanced(tr)) return value;
    return buildState(tr.state);
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
});

const pairsOf = (state: EditorState): ShortcodeBlockState => state.field(shortcodeBlockField);

/** The TOP-LEVEL blocks of the document as the field last paired them (needs `shortcodeBlockField` installed); each carries its nested `children`. On a long document that is only as far as the parse has reached: a command that must see every pair uses `shortcodeBlocksIn` on a forced tree. */
export const collectShortcodeBlocks = (state: EditorState): ShortcodeBlockInfo[] => pairsOf(state).blocks;

/** The top-level blocks of `tree`, paired afresh (the field's pairing stops where its tree does). */
export const shortcodeBlocksIn = (state: EditorState, tree: Tree): ShortcodeBlockInfo[] => pairShortcodes(state, tree).blocks;

/** The margin runs of every paired fence, in document order. */
export const shortcodeFences = (state: EditorState): readonly ShortcodeFence[] => pairsOf(state).fences;

/** The `+++` cell dividers inside paired blocks, in document order (needs `shortcodeBlockField` installed). */
export const shortcodeDividers = (state: EditorState): readonly ShortcodeDivider[] => pairsOf(state).dividers;

/** The start of every line of `block`, its fences included. */
export function blockLineStarts(state: EditorState, block: ShortcodeBlockInfo): number[] {
  const out: number[] = [];
  for (let n = state.doc.lineAt(block.from).number; n <= state.doc.lineAt(block.to).number; n++) out.push(state.doc.line(n).from);
  return out;
}

/** Flatten a block tree to a document-ordered list (parent before children). */
export function flattenBlocks(blocks: ShortcodeBlockInfo[]): ShortcodeBlockInfo[] {
  const out: ShortcodeBlockInfo[] = [];
  const walk = (b: ShortcodeBlockInfo) => { out.push(b); for (const c of b.children) walk(c); };
  for (const b of blocks) walk(b);
  return out;
}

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
export function shortcodeBodyRanges(state: EditorState): { from: number; to: number }[] {
  const out: { from: number; to: number }[] = [];
  for (const top of collectShortcodeBlocks(state)) {
    const bodyFrom = Math.min(state.doc.lineAt(top.from).to + 1, top.closeFrom);
    if (bodyFrom < top.closeFrom) out.push({ from: bodyFrom, to: top.closeFrom });
  }
  return out;
}

/** True when `pos` falls inside any fence body. Linear over the ranges, which
 *  number one per top-level block on the page — the caller that runs per
 *  syntax-tree node computes the ranges ONCE and passes them in. */
export function inShortcodeBody(ranges: { from: number; to: number }[], pos: number): boolean {
  return ranges.some((r) => pos >= r.from && pos < r.to);
}

/** Shortcodes whose body splits into cells on a `+++` line (grid, buttons). */
const CELL_DIVIDER_NAMES = new Set(['grid', 'buttons']);

/** A body line that is exactly `+++` — the cell divider (mirrors the Rust
 *  `split_grid_cells` / `cells::split_cells` rule; legacy `---` form omitted). */
export function isCellDividerLine(text: string): boolean {
  return text.trim() === '+++';
}

/**
 * A body line that is exactly `---` — the OLD spelling of a cell divider.
 * Still accepted by the build (`split_grid_cells`), still deprecated, and only
 * ever a divider inside `:::grid`: `split_cells`, which every other cell type
 * uses, does not know `---` at all. Mirrors `match_divider` in the Rust
 * `editor_scan`, which likewise flags `---` only at grid depth.
 */
export function isLegacyDividerLine(text: string): boolean {
  return text.trim() === '---';
}

/** The deepest block whose BODY contains `lineFrom`, or null. */
function innermostBlockAt(lineFrom: number, subtree: ShortcodeBlockInfo[]): ShortcodeBlockInfo | null {
  let innermost: ShortcodeBlockInfo | null = null;
  for (const b of subtree) {
    if (b.from < lineFrom && lineFrom < b.closeFrom) {
      if (!innermost || b.from > innermost.from) innermost = b;
    }
  }
  return innermost;
}

/**
 * True when the INNERMOST block containing `lineFrom` in its body is a
 * cell-dividing shortcode (grid or buttons). A `+++` inside a nested
 * `::::buttons` still divides (buttons is a cell type); it renders as literal
 * body text only when the innermost container is a NON-cell type (e.g. hero) —
 * matching the build, which splits cells per-block, not recursively.
 */
export function dividesCellsAt(lineFrom: number, subtree: ShortcodeBlockInfo[]): boolean {
  const innermost = innermostBlockAt(lineFrom, subtree);
  return innermost != null && CELL_DIVIDER_NAMES.has(innermost.name);
}

/**
 * True when a `---` on this line is a deprecated cell divider rather than
 * ordinary content — i.e. the innermost enclosing block is a `:::grid`.
 * Inside `:::buttons` (or anywhere else) `---` is just text, and hinting
 * there would be wrong.
 */
export function legacyDividesCellsAt(lineFrom: number, subtree: ShortcodeBlockInfo[]): boolean {
  return innermostBlockAt(lineFrom, subtree)?.name === 'grid';
}

/** The lines of `block`'s own cell dividers (`+++`, and the old `---` in a grid), never those of a block nested in it. */
export function ownDividerLines(state: EditorState, block: ShortcodeBlockInfo): { from: number; to: number }[] {
  const subtree = flattenBlocks([block]);
  const out: { from: number; to: number }[] = [];
  for (let n = state.doc.lineAt(block.from).number + 1; n < state.doc.lineAt(block.closeFrom).number; n++) {
    const ln = state.doc.line(n);
    const divider = (isCellDividerLine(ln.text) && dividesCellsAt(ln.from, subtree)) || (isLegacyDividerLine(ln.text) && legacyDividesCellsAt(ln.from, subtree));
    if (divider && innermostBlockAt(ln.from, subtree) === block) out.push({ from: ln.from, to: ln.to });
  }
  return out;
}

/**
 * Count the legacy `---` dividers the Rust `editor_scan` would also count:
 * only those directly in a TOP-LEVEL `:::grid` body. Exists so the dev-only
 * divergence check can compare the two parsers on dividers, not just on block
 * names — the grid-only rule above is now written twice and would otherwise
 * drift silently.
 */
export function topLevelLegacyDividerCount(state: EditorState): number {
  let n = 0;
  for (const top of collectShortcodeBlocks(state)) {
    if (top.name !== 'grid') continue;
    const subtree = flattenBlocks([top]);
    let pos = state.doc.lineAt(top.from).from;
    while (pos <= top.to) {
      const ln = state.doc.lineAt(pos);
      if (isLegacyDividerLine(ln.text) && innermostBlockAt(ln.from, subtree) === top) n++;
      if (ln.to + 1 > top.to) break;
      pos = ln.to + 1;
    }
  }
  return n;
}

/**
 * The note next to a `---` cell divider: it still works, but `+++` is the
 * spelling to use. Sits at the END of the divider line so the author reads
 * what they typed first and the correction second, and so it never competes
 * with a decoration over the `---` itself — live-preview may already have
 * turned that text into a rule or a setext heading marker.
 *
 * Deliberately not a replacement: hiding the `---` would leave the author
 * told to type `+++` with nothing visible to change.
 */
class LegacyDividerHintWidget extends WidgetType {
  constructor(
    private readonly linePos: number,
    private readonly strings: ShortcodeBlockStrings,
  ) { super(); }
  eq(o: LegacyDividerHintWidget) { return o.linePos === this.linePos; }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-sc-legacy-hint';
    el.textContent = this.strings.legacyDividerLabel();
    el.setAttribute('data-tooltip', this.strings.legacyDividerTooltip());
    el.addEventListener('mousedown', (e) => {
      e.preventDefault();
      e.stopPropagation();
      const view = EditorView.findFromDOM(el);
      if (!view) return;
      view.dispatch({ selection: { anchor: this.linePos }, scrollIntoView: true });
      view.focus();
    });
    return el;
  }
  ignoreEvent(e: Event) { return e.type !== 'mousedown'; }
}

// ── Fence token marks ────────────────────────────────────────────────────────
// Every fence is shown as RAW SOURCE, regardless of caret — and raw is not
// plain: the fence gets token-level syntax highlighting — delimiters muted,
// payload styled — mirroring Obsidian's formatting/payload class split. The
// colons of a paired fence hang into the margin (the editor's hang reader); the
// name and attributes after them stay in the text column.
const MARK_SC_DELIM = Decoration.mark({ class: 'cm-sc-delim' });         // { }
const MARK_SC_FENCE = Decoration.mark({ class: 'cm-sc-delim' }); // ::: / +++
const MARK_SC_NAME = Decoration.mark({ class: 'cm-sc-name' });
const MARK_SC_ATTR_KEY = Decoration.mark({ class: 'cm-sc-attr-key' });

/**
 * Token marks for an OPEN fence line (`:::name {k=v}`): the repeated fence
 * characters are muted like the braces, name in keyword weight, attr keys
 * secondary, values plain. Reuses the fence grammar's own regex and the attr parser — no second
 * parser. Marks are emitted left-to-right so the RangeSetBuilder stays sorted.
 */
function addOpenFenceTokenMarks(
  builder: RangeSetBuilder<Decoration>,
  ln: { from: number; text: string },
  nameless: boolean,
): void {
  const m = SHORTCODE_OPEN_RE.exec(ln.text);
  if (!isOpenMatch(m)) return;
  const colonsFrom = ln.from + m![1].length;
  const colonsTo = colonsFrom + m![2].length;
  builder.add(colonsFrom, colonsTo, MARK_SC_FENCE);
  const nameLen = m![3]?.length ?? 0;
  if (nameLen > 0) builder.add(colonsTo, colonsTo + nameLen, MARK_SC_NAME);

  const brace = ln.text.indexOf('{', m![1].length + m![2].length + nameLen);
  if (brace === -1) return;
  // A nameless block is only its attributes, which are machinery like the colons.
  if (nameless) { builder.add(ln.from + brace, ln.from + ln.text.trimEnd().length, MARK_SC_DELIM); return; }
  builder.add(ln.from + brace, ln.from + brace + 1, MARK_SC_DELIM); // {
  const kvs = parseAttrKvSpans(ln.text.slice(brace));
  if (kvs === null) return; // malformed attrs → the build reads no attrs; stay quiet
  for (const kv of kvs) {
    builder.add(ln.from + brace + kv.keyFrom, ln.from + brace + kv.keyTo, MARK_SC_ATTR_KEY);
  }
  const close = ln.text.lastIndexOf('}');
  if (close > brace) builder.add(ln.from + close, ln.from + close + 1, MARK_SC_DELIM); // }
}

/** Mutes the trimmed content of a line that is nothing but repeated fence
 *  characters — the closing `:::` or a `+++` cell divider. */
function addFenceLineMark(
  builder: RangeSetBuilder<Decoration>,
  ln: { from: number; text: string },
): void {
  const indent = ln.text.length - ln.text.trimStart().length;
  const len = ln.text.trim().length;
  if (len > 0) builder.add(ln.from + indent, ln.from + indent + len, MARK_SC_FENCE);
}

function buildBlockDecorations(
  state: EditorState,
  blocks: ShortcodeBlockInfo[],
  dividers: readonly ShortcodeDivider[],
  strings: ShortcodeBlockStrings,
): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  const dividerAt = new Map(dividers.map((d) => [state.doc.lineAt(d.from).from, d]));
  // A line holds `--sc-depth`, how many rails it draws, and, when its block is shaded, `--sc-shade`, how many shades deep, and `--sc-from`, the rail the shading starts at; the stylesheet (cm-markdown-style.css) turns both into pixels and caps them.
  const line = (kind: string, b: ShortcodeBlockInfo, extra: Record<string, string> = {}) => Decoration.line({
    class: `cm-sc-line cm-sc-line-${kind} cm-sc-rail${b.shade ? ' cm-sc-shaded' : ''}`,
    attributes: { style: `--sc-depth:${b.depth};--sc-shade:${b.shade};--sc-from:${b.shadeFrom}`, ...extra },
  });
  for (const top of blocks) {
    const subtree = flattenBlocks([top]);
    const openByStart = new Map<number, ShortcodeBlockInfo>();
    const closeByStart = new Map<number, ShortcodeBlockInfo>();
    for (const b of subtree) { openByStart.set(b.from, b); closeByStart.set(b.closeFrom, b); }

    const around: ShortcodeBlockInfo[] = [];
    let pos = state.doc.lineAt(top.from).from;
    while (pos <= top.to) {
      const ln = state.doc.lineAt(pos);
      const open = openByStart.get(ln.from);
      if (open) {
        around.push(open);
        builder.add(ln.from, ln.from, line('fence', open));
        addOpenFenceTokenMarks(builder, ln, !open.name);
      } else if (closeByStart.has(ln.from)) {
        builder.add(ln.from, ln.from, line('fence', around.pop()!));
        addFenceLineMark(builder, ln);
      } else if (isCellDividerLine(ln.text) && dividesCellsAt(ln.from, subtree)) {
        const d = dividerAt.get(ln.from);
        builder.add(ln.from, ln.from, line('divider', around[around.length - 1], d?.block === 'grid' ? { 'data-label': strings.cellLabel(d.cell) } : {}));
        addFenceLineMark(builder, ln);
      } else if (isLegacyDividerLine(ln.text) && legacyDividesCellsAt(ln.from, subtree)) {
        builder.add(ln.from, ln.from, line('legacy-divider', around[around.length - 1]));
        builder.add(ln.to, ln.to,
          Decoration.widget({ widget: new LegacyDividerHintWidget(ln.from, strings), side: 1 }));
      } else {
        builder.add(ln.from, ln.from, line('body', around[around.length - 1]));
      }
      if (ln.to + 1 > top.to) break;
      pos = ln.to + 1;
    }
  }
  return builder.finish();
}

export interface ShortcodeBlockOptions {
  strings?: Partial<ShortcodeBlockStrings>;
}

export function shortcodeBlockExtension(opts: ShortcodeBlockOptions = {}): Extension {
  return [shortcodeStringsFacet.of(opts.strings ?? {}), shortcodeBlockField];
}
