// Keyboard shortcuts for inline markdown formatting in the CM6 editor.
// Provides Cmd+B (bold), Cmd+I (italic), Cmd+Shift+S (strikethrough),
// Cmd+~ (inline code), Cmd+K (link) — all with smart toggle-off.
//
// Key strings use CM6's "Mod-" prefix (Meta on Mac, Ctrl on Win/Linux).
// Inline code uses "Mod-~" (event.key for Shift+Backtick on US layout)
// rather than "Mod-Shift-`" to work across keyboard layouts.
//
// The same module owns the line-type operations: `setLineType` (which the heading
// and quote toggles below call), Backspace on an indicator, and the indicator's
// click menu (see "Line type" below), and Tab / Shift-Tab on a list item (see
// "List indent"), and Alt-↑/↓ (move the block under the caret, see "Block move").

import { EditorView, keymap } from '@codemirror/view';
import { EditorSelection, Prec, type ChangeSpec, type EditorState, type Extension, type Text } from '@codemirror/state';
import { isolateHistory } from '@codemirror/commands';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { t } from "../i18n/index";
import { openCtxMenu, type CtxMenuEntry } from "../shared/ui/ctx-menu";
import { flattenBlocks, ownDividerLines, shortcodeBlockField, shortcodeBlocksIn } from '@symbiosis-lab/moss-syntax/cm6';
import { hangsOnLine, indicatorEndingAt, wholeOnLine, type Hang } from './cm-hangs';
import { blockEmbedOnLine, blockEmbedsIn, embedAsLink } from './cm/embed/embed-lines';
import { gripDragExtension } from './cm/grip-drag';
import type { SyntaxNode } from './cm-markdown-style';
import { columnsOf, indentOf, itemOnLine, markerColumn, type Tree } from './cm-lists';
import { wrapSelection, detectToggle } from './selection-toolbar';
import type { FormatAction } from './selection-toolbar';

/** No-selection insert: marker pairs and cursor offsets. */
const INSERT_MAP: Record<FormatAction, { text: string; cursorOffset: number }> = {
  bold:   { text: '****',  cursorOffset: 2 },
  italic: { text: '**',   cursorOffset: 1 },
  strike: { text: '~~~~', cursorOffset: 2 },
  code:   { text: '``',   cursorOffset: 1 },
  link:   { text: '[]()', cursorOffset: 1 },
};

/**
 * If `selected` itself INCLUDES the marker pair for `action`, return the inner
 * text — selecting `**bold**` whole and pressing Mod-b must unwrap, not
 * double-wrap. Returns null when the selection isn't marker-inclusive.
 */
export function inclusiveInner(selected: string, action: FormatAction): string | null {
  if (action === 'link') {
    const m = /^\[([^\]]*)\]\([^)]*\)$/.exec(selected);
    return m ? m[1] : null;
  }
  const markerMap: Record<Exclude<FormatAction, 'link'>, string> = {
    bold: '**', italic: '*', strike: '~~', code: '`',
  };
  const marker = markerMap[action];
  const mLen = marker.length;
  if (selected.length < mLen * 2) return null;
  if (!selected.startsWith(marker) || !selected.endsWith(marker)) return null;
  // Italic on a `**bold**` selection is a bold context, not italic — fall
  // through to wrap (producing ***bold-italic***), mirroring detectToggle.
  if (marker === '*' && (selected.startsWith('**') || selected.endsWith('**'))) return null;
  return selected.slice(mLen, selected.length - mLen);
}

/**
 * The ONE inline-format engine: smart toggle-off, word-expansion at a
 * collapsed caret, marker-pair insert, marker-inclusive unwrap. Exported so
 * the insert bar's format buttons dispatch the exact same behavior as ⌘B —
 * the two surfaces can never diverge.
 */
export function formatMark(view: EditorView, action: FormatAction): boolean {
  const { from, to } = view.state.selection.main;

  if (from === to) {
    // Collapsed cursor inside a word: expand to the word and toggle it —
    // Cmd+B mid-word must not inject a bare `****` (iA/Obsidian convention).
    // Link keeps the insert-pair behavior (no word-expansion for Cmd+K).
    const word = action !== 'link' ? view.state.wordAt(from) : null;
    if (word) {
      const toggle = detectToggle(view.state.doc, word.from, word.to, action);
      if (toggle.isToggle) {
        const inner = view.state.doc.sliceString(word.from, word.to);
        const openLen = word.from - toggle.removeFrom;
        view.dispatch({
          changes: { from: toggle.removeFrom, to: toggle.removeTo, insert: inner },
          selection: { anchor: Math.max(toggle.removeFrom, from - openLen) },
        });
        return true;
      }
      const wordText = view.state.doc.sliceString(word.from, word.to);
      const wrapped = wrapSelection(wordText, action);
      const openLen = (wrapped.length - wordText.length) / 2;
      view.dispatch({
        changes: { from: word.from, to: word.to, insert: wrapped },
        selection: { anchor: from + openLen }, // caret keeps its text position
      });
      return true;
    }

    // No word at the cursor — insert marker pair with cursor inside.
    const { text, cursorOffset } = INSERT_MAP[action];
    view.dispatch({
      changes: { from, to, insert: text },
      selection: { anchor: from + cursorOffset },
    });
    return true;
  }

  const selected = view.state.doc.sliceString(from, to);

  // Selection INCLUDES the markers (`**bold**` selected whole) → unwrap.
  const inner = inclusiveInner(selected, action);
  if (inner !== null) {
    view.dispatch({
      changes: { from, to, insert: inner },
      selection: { anchor: from + inner.length },
    });
    return true;
  }

  const toggle = detectToggle(view.state.doc, from, to, action);
  if (toggle.isToggle) {
    // Toggle-off: remove surrounding markers, keep inner text.
    view.dispatch({
      changes: { from: toggle.removeFrom, to: toggle.removeTo, insert: selected },
      selection: { anchor: toggle.removeFrom + selected.length },
    });
    return true;
  }

  // Wrap selection with markers. For a link, land the cursor INSIDE the `()`
  // — the URL is what the user types next.
  const wrapped = wrapSelection(selected, action);
  const anchor = action === 'link' ? from + wrapped.length - 1 : from + wrapped.length;
  view.dispatch({
    changes: { from, to, insert: wrapped },
    selection: { anchor },
  });
  return true;
}

/**
 * Toggle the caret's line as a heading of `level` (H2 by default — the insert
 * bar's format-page counterpart to the empty-line page's H2 chip). A line that
 * is already that level loses the heading; any other heading level is replaced,
 * never stacked to `## # Title`. A heading inside a quote (`> ## x`) keeps its
 * `> `. Operates on the caret's line only — bound to Mod-Alt-1…6, so a
 * multi-line selection is out of scope. The prefix rewrite itself is `setLineType`.
 */
export function toggleHeading(view: EditorView, level = 2): boolean {
  const lineFrom = view.state.doc.lineAt(view.state.selection.main.head).from;
  const h = hangsOnLine(view.state, lineFrom).find((x) => x.kind === 'heading');
  if (h?.level === level) setLineType(view, lineFrom, { kind: 'paragraph' }, h);
  else setLineType(view, lineFrom, { kind: 'heading', level });
  view.focus();
  return true;
}

/**
 * Toggle the caret's line as a `> ` blockquote — the format-page counterpart
 * to the insert page's "bq" chip. Quoting a heading keeps the heading
 * (`## x` → `> ## x`); un-quoting a quoted heading keeps the heading. Operates
 * on the caret's line only, matching toggleHeading's scope.
 */
export function toggleBlockquote(view: EditorView): boolean {
  const lineFrom = view.state.doc.lineAt(view.state.selection.main.head).from;
  const q = hangsOnLine(view.state, lineFrom).find((x) => x.kind === 'quote');
  if (q) setLineType(view, lineFrom, { kind: 'paragraph' }, q);
  else setLineType(view, lineFrom, { kind: 'quote' });
  view.focus();
  return true;
}

export function formatKeysExtension(): Extension {
  return [shortcodeBlockField, blockMoveKeymap(),
    // Above minimalSetup's defaultKeymap, whose Mod-i (selectParentSyntax) runs
    // first at equal precedence and almost always succeeds.
    Prec.high(keymap.of([{ key: 'Mod-i', run: (view) => formatMark(view, 'italic') }])),
    keymap.of([
    { key: 'Tab', run: (view) => indentListItems(view), shift: (view) => indentListItems(view, true) },
    { key: 'Mod-b',       run: (view) => formatMark(view, 'bold') },
    { key: 'Mod-Shift-s', run: (view) => formatMark(view, 'strike') },
    { key: 'Mod-~',       run: (view) => formatMark(view, 'code') },
    { key: 'Mod-k',       run: (view) => formatMark(view, 'link') },
    // Mod-Shift-9: Notion's blockquote binding — the closest thing to a
    // cross-app convention for this action (Bear/Typora diverge on the key).
    { key: 'Mod-Shift-9', run: (view) => toggleBlockquote(view) },
    // Mod-Alt-1…6: Typora's Cmd+N (heading N) with Alt added to dodge the
    // Cmd+N tab-switch collision Bear's Cmd+Alt+N scheme works around; the
    // same line-type choices the indicator menu offers (cm-format-keys.ts).
    // Known caveat: on Windows/Linux this is Ctrl+Alt+N, which AltGr keyboard
    // layouts (German, French, Nordic, Polish, ...) intercept as a character
    // composition key rather than passing it through — the format-page button
    // and the indicator menu are the fallback.
    ...[1, 2, 3, 4, 5, 6].map((level) => ({ key: `Mod-Alt-${level}`, run: (view: EditorView) => toggleHeading(view, level) })),
  ])];
}

// ── List indent ────────────────────────────────────────────────────────────
// Tab and Shift-Tab on a list item: indent it one level, or outdent it, with its
// nested children and continuation lines moving along.
//
// The editor never binds Tab: nothing in minimalSetup/defaultKeymap does.
// Tab on a list item is handled by `indentBulletList`, which works on the
// syntax tree instead of a line regex, so it also handles `1.`, tasks, several
// selected items and a nested child under its parent.
//
// What counts as one level is what pulldown-cmark (the published page's parser)
// nests: a child belongs to the item above it when its marker starts at or past that
// item's CONTENT column, so an item moves in by its previous sibling's marker width
// (2 for `- `, 3 for `1. `, 4 for `10. `) and out by the distance to its parent's
// marker. The first item of a list has no sibling to nest under, so Tab leaves it be.
//
// Tab outside a list is not bound here and does what it always did (moves focus).
// Inside a list it is captured, so keyboard users leave with CM6's own Escape-then-Tab
// (view.inputState.tabFocusMode), which the Tab binding below does not run for.

// A parse that does not finish in 100ms leaves a partial tree: lines past its edge resolve to nothing, so the key does nothing there rather than waiting on a long document.
const treeUpTo = (state: EditorState, upto: number): Tree => ensureSyntaxTree(state, upto, 100) ?? syntaxTree(state);

/** Columns from an item's marker to its first content character (`- ` is 2, `1. ` is 3). */
function contentOffset(item: SyntaxNode, view: EditorView): number {
  const mark = item.firstChild!;
  const line = view.state.doc.lineAt(mark.from);
  const gap = /^[ ]{0,4}/.exec(line.text.slice(mark.to - line.from))![0].length;
  return mark.to - mark.from + Math.max(gap, 1);
}

/** The item above `item` in the same list; a quote's `>` between two lines of one list is a sibling node to skip. */
function itemBefore(item: SyntaxNode): SyntaxNode | null {
  let before = item.prevSibling;
  while (before?.name === 'QuoteMark') before = before.prevSibling;
  return before?.name === 'ListItem' ? before : null;
}

/** The innermost list item each non-blank selected line belongs to, document order. One range: the editor never allows several (allowMultipleSelections is not set). */
function itemsOnSelection(view: EditorView): SyntaxNode[] {
  const { state } = view;
  const range = state.selection.main;
  const tree = treeUpTo(state, range.to);
  const found = new Map<number, SyntaxNode>();
  for (let n = state.doc.lineAt(range.from).number; n <= state.doc.lineAt(range.to).number; n++) {
    const line = state.doc.line(n);
    if (!line.text.slice(indentOf(line).at - line.from).trim()) continue;
    const item = itemOnLine(tree, line);
    if (item) found.set(item.from, item);
  }
  return [...found.values()].sort((a, b) => a.from - b.from);
}

/**
 * Indent (or, with `outdent`, outdent) every selected list item by one level. Returns
 * true when the selection touches a list item, so Tab is consumed there even when the
 * item cannot move (the first item of a list, a top-level item on Shift-Tab).
 */
export function indentListItems(view: EditorView, outdent = false): boolean {
  if (view.state.readOnly) return false;
  const items = itemsOnSelection(view);
  if (!items.length) return false;
  const { doc } = view.state;

  /** line number -> columns to add (positive) or remove (negative); the outermost moving item wins, so a child selected with its parent moves once, with it. */
  const shift = new Map<number, number>();
  for (const item of items) {
    let by = 0;
    if (outdent) {
      const parent = item.parent?.parent;
      if (parent?.name !== 'ListItem') continue;
      by = -Math.max(markerColumn(item, view.state) - markerColumn(parent, view.state), 1);
    } else {
      const before = itemBefore(item);
      if (!before) continue;
      by = contentOffset(before, view);
    }
    for (let n = doc.lineAt(item.from).number; n <= doc.lineAt(item.to).number; n++) if (!shift.has(n)) shift.set(n, by);
  }

  const changes: ChangeSpec[] = [];
  for (const [n, by] of shift) {
    const line = doc.line(n);
    const { at, chars } = indentOf(line);
    if (by > 0) {
      // After the existing indentation, so a tab keeps its stop and the line gains exactly `by` columns.
      if (line.text.slice(at - line.from).trim()) changes.push({ from: at + chars, insert: ' '.repeat(by) });
    } else if (chars) {
      // Take characters off the END of the indentation (what Tab added last); a tab that overshoots is traded for the spaces it leaves.
      const ws = line.text.slice(at - line.from, at - line.from + chars);
      let end = chars;
      while (end > 0 && columnsOf(ws) - columnsOf(ws.slice(0, end)) < -by) end--;
      const over = columnsOf(ws) - columnsOf(ws.slice(0, end)) + by;
      changes.push({ from: at + end, to: at + chars, insert: ' '.repeat(Math.max(0, over)) });
    }
  }
  if (changes.length) {
    const set = view.state.changes(changes);
    // Its own undo step: history would otherwise join an `input.*` event to typing within 500ms, and one undo would take the typed character with the indent.
    view.dispatch({ changes: set, selection: view.state.selection.map(set, 1), userEvent: outdent ? 'delete.dedent' : 'input.indent', annotations: isolateHistory.of('full'), scrollIntoView: true });
  }
  return true;
}

// ── Block move ─────────────────────────────────────────────────────────────
// Alt-↑ / Alt-↓: move the block under the caret, with its children, past its
// neighbour at the same level (the outliner convention: Obsidian's Outliner
// plugin, Logseq, Workflowy). Without this, `defaultKeymap`'s moveLineUp/Down
// moved a single line, which tears an item from its children and a fence from
// its closing line.
//
// `blockUnitAt` is the one definition of "the block": whole lines, the innermost
// unit containing the caret.
//   - a list item: its line, its wrapped and lazy lines and every nested child;
//     a block inside an item (a fence, a quote) is part of the item;
//   - a heading line: the heading and its section, up to the next heading of the
//     same or a higher level;
//   - a `:::` block, from either fence line: the block, fence to fence; a line in
//     its body is a unit of that body;
//   - an embed on a line of its own inside a paragraph of several lines: that line;
//   - any other top-level block (paragraph, fenced code, `$$`, quote or callout,
//     table, rule, ...): its own lines.
// Its siblings are the units one level up the same parent: the items of one list,
// the sections of one heading level under the same parent heading, the blocks of
// one section. A block never crosses a heading or a fence and an item never leaves
// its list, so a move cannot change anything's depth.

/** Whole lines: `from` is a line start, `to` a line end. */
export interface Span { from: number; to: number; /** A line of a multi-line paragraph, standing in the run in place of the paragraph. */ para?: true }

/** A unit and the sibling run it sits in; `key` names the run so two units can be told to share it. */
interface Level { key: string; siblings: Span[]; at: number }

/** One unit of a container: a block's lines, or a whole `:::` block; `level` is a heading's level, else 0. */
interface Item { span: Span; level: number }

/** The blocks of the document, or of one `:::` body; `key` is the opening fence's line start, -1 for the document. */
interface Container { key: number; items: Item[] }

/** The document's top-level blocks grouped into containers, read once per key press. `where[i]` is the container and item of top-level node `i`. */
interface Blocks { state: EditorState; tree: Tree; kids: SyntaxNode[]; where: { c: Container; at: number }[] }

const HEADING = /^(?:ATX|Setext)Heading(\d)$/;
const headingLevel = (c: SyntaxNode): number => Number(HEADING.exec(c.name)?.[1] ?? 0);

const childrenOf = (node: SyntaxNode): SyntaxNode[] => {
  const out: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) out.push(c);
  return out;
};

/** The lines a node covers (a node can end at the newline after its last line). */
const linesOf = (state: EditorState, node: SyntaxNode): Span => ({
  from: state.doc.lineAt(node.from).from,
  to: state.doc.lineAt(Math.max(node.from, node.to - 1)).to,
});

/**
 * The parser gives a `:::` block's fences as siblings of the blocks between them;
 * the editor's one pairing (moss-syntax) says which are paired. A paired block is
 * one item of its container, and its body is a container of its own, so nothing is
 * moved across a fence. A fence the pairing leaves out, or one whose partner sits
 * inside a list or quote, is an ordinary block.
 */
function blocksOf(state: EditorState): Blocks {
  const tree = treeUpTo(state, state.doc.length);
  const kids = childrenOf(tree.topNode);
  const at = new Map<number, number>();
  kids.forEach((c, i) => { if (/^Shortcode(Open|Close)Line$/.test(c.name)) at.set(state.doc.lineAt(c.from).from, i); });
  const closeOf = new Map<number, number>();
  for (const b of flattenBlocks(shortcodeBlocksIn(state, tree))) {
    const o = at.get(b.from), c = at.get(state.doc.lineAt(b.closeFrom).from);
    if (o !== undefined && c !== undefined) closeOf.set(o, c);
  }
  const where: Blocks['where'] = [];
  const fill = (c: Container, lo: number, hi: number) => {
    for (let i = lo; i < hi; i++) {
      const j = closeOf.get(i);
      if (j === undefined) {
        where[i] = { c, at: c.items.push({ span: linesOf(state, kids[i]), level: headingLevel(kids[i]) }) - 1 };
        continue;
      }
      const at = c.items.push({ span: { from: linesOf(state, kids[i]).from, to: linesOf(state, kids[j]).to }, level: 0 }) - 1;
      where[i] = where[j] = { c, at };
      fill({ key: state.doc.lineAt(kids[i].from).from, items: [] }, i + 1, j);
      i = j;
    }
  };
  fill({ key: -1, items: [] }, 0, kids.length);
  return { state, tree, kids, where };
}

function levelOf({ state, tree, kids, where }: Blocks, lineFrom: number): Level | null {
  const line = state.doc.lineAt(lineFrom);
  const probe = indentOf(line);
  if (!line.text.slice(probe.at - line.from).trim()) return null; // a blank line is nobody's

  const item = itemOnLine(tree, line);
  if (item) {
    const list = item.parent!;
    const items = childrenOf(list).filter((c) => c.name === 'ListItem');
    return { key: `L${list.from}`, siblings: items.map((c) => linesOf(state, c)), at: items.findIndex((c) => c.from === item.from) };
  }

  let found: SyntaxNode | null = tree.resolveInner(probe.at + probe.chars, 1);
  while (found && found.parent?.parent) found = found.parent; // the child of the Document
  if (!found || found.name === 'Document') return null;
  const block: SyntaxNode = found;
  const base = blockLevel({ state, tree, kids, where }, block);
  // Embeds on consecutive lines are one paragraph, and each line is its own unit: the paragraph's lines stand in the section's run in place of the paragraph, so an embed line can leave it by a drag or Alt-arrow.
  const para = linesOf(state, block);
  const first = state.doc.lineAt(para.from).number, last = state.doc.lineAt(para.to).number;
  if (base && block.name === 'Paragraph' && first < last && blockEmbedsIn(state, line.from, line.to).length) {
    const lines: Span[] = [];
    for (let n = first; n <= last; n++) lines.push({ from: state.doc.line(n).from, to: state.doc.line(n).to, para: true });
    const siblings = [...base.siblings.slice(0, base.at), ...lines, ...base.siblings.slice(base.at + 1)];
    return { key: `${base.key}/P${block.from}`, siblings, at: base.at + line.number - first };
  }
  return base;
}

/** The block's own unit and its siblings: the items of its section, or its section among those of its heading level. */
function blockLevel({ state, kids, where }: Blocks, block: SyntaxNode): Level | null {
  const k = kids.findIndex((c) => c.from === block.from && c.name === block.name);
  if (k < 0) return null;
  const { c: { key: box, items }, at } = where[k];
  const mine = items[at].level;
  const heads = items.map((it, i) => ({ i, level: it.level })).filter((h) => h.level);

  if (mine) {
    // Sections of this level under the same parent heading. A section runs to the item before the next heading of its level or a higher one, and ends with its container.
    const hk = heads.findIndex((h) => h.i === at);
    let lo = hk, hi = hk;
    while (lo > 0 && heads[lo - 1].level >= mine) lo--;
    while (hi < heads.length - 1 && heads[hi + 1].level >= mine) hi++;
    const same = heads.slice(lo, hi + 1).filter((h) => h.level === mine);
    const sections = same.map((h) => {
      const next = heads.find((o) => o.i > h.i && o.level <= mine);
      return { from: items[h.i].span.from, to: items[next ? next.i - 1 : items.length - 1].span.to };
    });
    return { key: `H${mine}@${box}:${lo}`, siblings: sections, at: same.findIndex((h) => h.i === at) };
  }

  // A plain block or a whole `:::` block: its siblings are the items of the same section, so it never crosses a heading.
  let lo = at, hi = at;
  while (lo > 0 && !items[lo - 1].level) lo--;
  while (hi < items.length - 1 && !items[hi + 1].level) hi++;
  return { key: `S${box}:${items[lo].span.from}`, siblings: items.slice(lo, hi + 1).map((it) => it.span), at: at - lo };
}

/** The whole-line span of the innermost block containing `pos`, or null on a blank line. */
export function blockUnitAt(state: EditorState, pos: number): Span | null {
  const level = levelOf(blocksOf(state), state.doc.lineAt(pos).from);
  return level && level.siblings[level.at];
}

/**
 * Move the unit(s) under the selection one sibling up or down: with a selection,
 * the units its lines touch move together. Returns true even when nothing moves
 * (a boundary, a selection spanning two levels) so the key never falls through to
 * moving a bare line.
 */
export function moveBlock(view: EditorView, dir: -1 | 1): boolean {
  const { state } = view;
  if (state.readOnly) return false;
  const blocks = blocksOf(state);
  if (hungUnpairedFence(state, state.selection.main.head, blocks.tree)) return true;
  // A `+++` moves with no one: it is not a unit of its own.
  if (state.selection.ranges.some((r) => wholeOnLine(state, r.from) || wholeOnLine(state, r.to))) return true;
  const range = state.selection.main;
  const { doc } = state;
  // A selection that ends at a line start has not touched that line.
  const end = !range.empty && doc.lineAt(range.to).from === range.to ? range.to - 1 : range.to;

  const touched: { level: Level; unit: Span }[] = [];
  for (let n = doc.lineAt(range.from).number; n <= doc.lineAt(end).number; n++) {
    const level = levelOf(blocks, doc.line(n).from);
    if (level) touched.push({ level, unit: level.siblings[level.at] });
  }
  // A child selected together with its parent moves with it: only the outermost units count.
  const top = touched.filter((a) => !touched.some((b) => b.unit.from <= a.unit.from && a.unit.to <= b.unit.to && b.unit.to - b.unit.from > a.unit.to - a.unit.from));
  if (!top.length || top.some((u) => u.level.key !== top[0].level.key)) return true;

  const run = top[0].level.siblings;
  const lo = top[0].level.at, hi = top[top.length - 1].level.at;
  const gap = dir < 0 ? lo - 1 : hi + 2;
  if (gap >= 0 && gap <= run.length) moveToGap(view, run, lo, hi, gap);
  return true;
}

/** The unit holding the line at `lineFrom` and the run of siblings it sits in, as whole-line spans; null on a blank line. */
export function siblingsAt(state: EditorState, lineFrom: number): { siblings: Span[]; at: number } | null {
  return levelOf(blocksOf(state), lineFrom);
}

/**
 * Move the siblings `run[lo..hi]` to gap `gap`: gap `k` lies before `run[k]`, and `run.length` is after the last. One transaction and one undo step; the text between neighbours (blank lines, a missing final newline) stays where it is, and a selection endpoint inside the moved text or inside what it passes moves with it. Returns false, changing nothing, for the unit's own gaps (`lo`, `hi + 1`).
 */
export function moveToGap(view: EditorView, run: readonly Span[], lo: number, hi: number, gap: number, userEvent = 'move.line'): boolean {
  if (view.state.readOnly || gap < 0 || gap > run.length || (gap >= lo && gap <= hi + 1)) return false;
  const { doc, selection } = view.state;
  if (run[lo].para) {
    const paraAt = run.map((r, i) => (r.para ? i : -1)).filter((i) => i >= 0);
    if (gap < paraAt[0] || gap > paraAt[paraAt.length - 1] + 1) return lo === hi && moveOutOfParagraph(view, run, lo, gap, userEvent);
  }
  const moving = { from: run[lo].from, to: run[hi].to };
  const passed = gap < lo ? { from: run[gap].from, to: run[lo - 1].to } : { from: run[hi + 1].from, to: run[gap - 1].to };
  const [a, b] = gap < lo ? [passed, moving] : [moving, passed]; // a is the earlier span
  const sep = doc.sliceString(a.to, b.from);
  const aLen = a.to - a.from, bLen = b.to - b.from;
  const at = (pos: number): number => pos <= a.to ? (pos >= a.from ? pos + bLen + sep.length : pos) : pos >= b.from ? (pos <= b.to ? pos - aLen - sep.length : pos) : pos + bLen - aLen;
  view.dispatch({
    changes: { from: a.from, to: b.to, insert: doc.sliceString(b.from, b.to) + sep + doc.sliceString(a.from, a.to) },
    selection: EditorSelection.single(at(selection.main.anchor), at(selection.main.head)),
    userEvent,
    annotations: isolateHistory.of('full'),
    scrollIntoView: true,
  });
  return true;
}

/** One line of a paragraph to gap `gap` outside it: it lands as a block of its own, a blank line on each side where it touches text, and the selection goes with it. */
function moveOutOfParagraph(view: EditorView, run: readonly Span[], at: number, gap: number, userEvent: string): boolean {
  const { state } = view;
  const { doc } = state;
  const line = run[at];
  const text = doc.sliceString(line.from, line.to);
  const gone = line.to === doc.length ? { from: line.from - 1, to: line.to } : { from: line.from, to: line.to + 1 };
  const end = gap === run.length;
  const pad = !end && gap > 0 && doc.sliceString(run[gap - 1].to, run[gap].from) === '\n' ? '\n' : '';
  const lead = end ? '\n\n' : pad;
  const insert = { from: end ? run[gap - 1].to : run[gap].from, insert: `${lead}${text}${end ? '' : '\n\n'}` };
  const changes = state.changes([gone, insert]);
  const start = changes.mapPos(insert.from, -1) + lead.length;
  const follow = (pos: number): number => start + Math.min(Math.max(pos - line.from, 0), text.length);
  view.dispatch({
    changes,
    selection: EditorSelection.single(follow(state.selection.main.anchor), follow(state.selection.main.head)),
    userEvent,
    annotations: isolateHistory.of('full'),
    scrollIntoView: true,
  });
  return true;
}

/** Above `defaultKeymap`'s Alt-↑/↓ (moveLineUp/Down), which `minimalSetup` registers first. */
function blockMoveKeymap(): Extension {
  return Prec.high(keymap.of([
    { key: 'Alt-ArrowUp', run: (view) => moveBlock(view, -1) },
    { key: 'Alt-ArrowDown', run: (view) => moveBlock(view, 1) },
  ]));
}

// ── Line type ──────────────────────────────────────────────────────────────
// Editing a line's type through its margin indicator. The indicator — a heading's
// `##`, a quote's `>`, a paired fence's `:::`, which has no line type and no menu — is real source
// drawn in the margin by cm-markdown-style.ts, and the caret never enters it, so
// it is edited from the text start and by pointer:
//
//   Backspace (Ctrl-H on a Mac) at the start of the text
//                                        removes ONE level (`###` -> `##` -> `#`
//                                        -> paragraph; `> ` -> paragraph), one
//                                        undo step each; on a paired `:::` fence
//                                        it unwraps the block (both fences go,
//                                        the body stays)
//   ⌘Backspace at the start of the text  the one exception: every indicator goes
//                                        at once and the line is a paragraph (a
//                                        fence unwraps its block, as Backspace does)
//   click on the indicator               opens a menu: Heading 1-3, Paragraph,
//                                        Quote; a pick rewrites the clicked
//                                        indicator in one transaction (a heading
//                                        inside a quote, `> ## x`, has two)
//
// Typing `## ` or `> ` at a line start needs nothing here: it is an ordinary
// edit that the style module then hangs. Keyboard parity for the menu is
// the Mod-Alt-1..6 and Mod-Shift-9 bindings in formatKeysExtension above.

type LineType = { kind: 'heading'; level: number } | { kind: 'paragraph' } | { kind: 'quote' };

const PARAGRAPH: LineType = { kind: 'paragraph' };

/** A fence has no line type: retyping one would orphan its partner. */
const isFence = (h: Hang): boolean => h.kind === 'fence-open' || h.kind === 'fence-close';
/** A fence or an embed's `!` has no line type: turning it into a heading would orphan its partner or break the embed. */
const hasNoLineType = (h: Hang): boolean => isFence(h) || h.kind === 'embed' || h.kind === 'divider';

/** The paired block whose opening or closing fence is on the line holding `pos`; null for an unpaired fence. */
const blockOfFence = (state: EditorState, pos: number, tree = treeUpTo(state, state.doc.length)) => {
  const lineFrom = state.doc.lineAt(pos).from;
  return flattenBlocks(shortcodeBlocksIn(state, tree)).find((b) => b.from === lineFrom || state.doc.lineAt(b.closeFrom).from === lineFrom) ?? null;
};

/** A hung fence the partial parse has not paired: the key does nothing, since falling through would delete a colon or move one fence line. */
const hungUnpairedFence = (state: EditorState, pos: number, tree = treeUpTo(state, state.doc.length)): boolean => {
  if (tree.length >= state.doc.length || !hangsOnLine(state, pos).some(isFence)) return false;
  const line = state.doc.lineAt(pos).from;
  return !flattenBlocks(shortcodeBlocksIn(state, tree)).some((b) => b.from === line || state.doc.lineAt(b.closeFrom).from === line);
};

const prefixFor = (type: LineType): string =>
  type.kind === 'heading' ? '#'.repeat(type.level) + ' ' : type.kind === 'quote' ? '> ' : '';

/** True when `h` already is `type` (a nested quote counts as a quote only at depth one, so choosing Quote flattens it). */
const isType = (h: Hang, type: LineType): boolean =>
  type.kind !== 'paragraph' && h.kind === type.kind && h.level === (type.kind === 'heading' ? type.level : 1);

/**
 * The one owner of rewriting a line's heading/quote prefix, in one transaction,
 * with the caret keeping its place in the text. The keyboard toggles, the insert
 * bar and the indicator menu all come here.
 *
 * A line can carry two indicators: a quote's `> ` and, after it, a heading's
 * `## ` (`> ## x`). `target` names the one being rewritten:
 *   - the menu passes the indicator that was clicked: it becomes `type`, and the
 *     line's other indicator of the same kind (a heading, when a quote was
 *     clicked and Heading is picked) is dropped so the result never says the same
 *     thing twice; Paragraph removes only the clicked indicator;
 *   - the toggles pass nothing for Heading/Quote: the line's own heading (or
 *     quote) is replaced, and one that is missing is added — a heading after any
 *     quote, a quote before any heading — so the other indicator stays; Paragraph
 *     without a target removes every indicator.
 * Returns false when nothing would change.
 */
export function setLineType(view: EditorView, lineFrom: number, type: LineType, target?: Hang): boolean {
  const { state } = view;
  const hangs = hangsOnLine(state, lineFrom);
  if (hangs.some(hasNoLineType)) return false;
  const slot = target ?? (type.kind === 'paragraph' ? undefined : hangs.find((h) => h.kind === type.kind));
  if (slot && isType(slot, type)) return false;
  const insert = prefixFor(type);
  const specs: { from: number; to: number; insert: string }[] = [];
  if (type.kind === 'paragraph') {
    for (const h of target ? [target] : hangs) specs.push({ from: h.from, to: h.to, insert: '' });
  } else if (slot) {
    specs.push({ from: slot.from, to: slot.to, insert });
    for (const h of hangs) if (h !== slot && h.kind === type.kind) specs.push({ from: h.from, to: h.to, insert: '' });
  } else {
    const at = type.kind === 'heading' ? (hangs.length ? hangs[hangs.length - 1].to : lineFrom) : (hangs.length ? hangs[0].from : lineFrom);
    specs.push({ from: at, to: at, insert });
  }
  if (!specs.length) return false;
  const changes = state.changes(specs.sort((a, b) => a.from - b.from));
  view.dispatch({ changes, selection: state.selection.map(changes, 1), userEvent: 'input.format', scrollIntoView: true });
  return true;
}

/** A line with its newline: the one after it, or the one before the last line of the document. */
const lineWithNewline = (doc: Text, l: { from: number; to: number }): { from: number; to: number } =>
  l.to < doc.length ? { from: l.from, to: l.to + 1 } : { from: Math.max(0, l.from - 1), to: l.to };

/**
 * What removing the `+++` line `l` deletes. Two paragraphs the divider kept apart must not become one, so when text lies on both sides the line is only emptied and a blank line stays; beside a blank line, the edge of the document or a line going in the same change (`gone`, line numbers) the whole line goes. The neighbours are read past any `gone` lines.
 */
function dividerRemoval(doc: Text, l: { from: number; to: number }, gone: ReadonlySet<number> = new Set()): { from: number; to: number } {
  const here = doc.lineAt(l.from).number;
  const textAt = (step: -1 | 1): boolean => {
    let n = here + step;
    while (gone.has(n)) n += step;
    return n >= 1 && n <= doc.lines && doc.line(n).text.trim() !== '';
  };
  return textAt(-1) && textAt(1) ? { from: l.from, to: l.to } : lineWithNewline(doc, l);
}

/** Join the two cells the `+++` on `line` divides: the divider goes, a blank line stays between text. */
function joinCells(view: EditorView, line: { from: number; to: number }, userEvent: string): boolean {
  const { state } = view;
  const changes = state.changes(dividerRemoval(state.doc, line));
  view.dispatch({ changes, selection: state.selection.map(changes, 1), userEvent, annotations: isolateHistory.of('full'), scrollIntoView: true });
  return true;
}

/** Backspace at the first character of a cell, and Delete at the last character of the one before: the `+++` between them goes. A selected `+++` is deleted the same way. */
function joinAtDivider(forward: boolean) {
  return (view: EditorView): boolean => {
    if (view.composing || view.state.readOnly) return false;
    const { state } = view;
    const { doc } = state;
    const r = state.selection.main;
    const own = (pos: number) => { const w = wholeOnLine(state, pos); return w ? doc.lineAt(w.from) : null; };
    if (!r.empty) {
      const w = own(r.from);
      return w && r.from === w.from && r.to === w.to ? joinCells(view, w, forward ? 'delete.forward' : 'delete.backward') : false;
    }
    const here = doc.lineAt(r.head);
    if (forward ? r.head !== here.to || here.number === doc.lines : r.head !== here.from || here.number === 1) return false;
    const neighbour = doc.line(here.number + (forward ? 1 : -1));
    const w = own(neighbour.from);
    return w ? joinCells(view, w, forward ? 'delete.forward' : 'delete.backward') : false;
  };
}

/** Enter on a selected `+++`: where the next cell has no line, one is added and the caret goes in it; otherwise the caret goes to the start of the next cell. The divider is never replaced. */
function enterOnDivider(view: EditorView): boolean {
  const { state } = view;
  const { doc } = state;
  const r = state.selection.main;
  const w = r.empty || view.composing ? null : wholeOnLine(state, r.from);
  const line = w && doc.lineAt(w.from);
  if (!line || r.from !== line.from || r.to !== line.to || line.number === doc.lines) return false;
  const next = hangsOnLine(state, doc.line(line.number + 1).from);
  if (next.some((h) => h.whole || h.kind === 'fence-close')) {
    view.dispatch({ changes: { from: line.to, insert: '\n' }, selection: { anchor: line.to + 1 }, userEvent: 'input', scrollIntoView: true });
  } else {
    view.dispatch({ selection: { anchor: next.length ? next[next.length - 1].to : line.to + 1 }, userEvent: 'select', scrollIntoView: true });
  }
  return true;
}

/**
 * Remove a paired block's two fence lines and its own cell dividers, keeping the
 * body, in one transaction: `+++` left behind would be a stray paragraph and `---`
 * a rule. A nested block is body and stays whole. Returns false for a fence the
 * pairing does not know.
 */
function unwrapBlock(view: EditorView, fence: Hang): boolean {
  const { state } = view;
  const { doc } = state;
  const tree = treeUpTo(state, doc.length);
  const block = blockOfFence(state, fence.from, tree);
  if (!block) return hungUnpairedFence(state, fence.from, tree);
  const dividers = ownDividerLines(state, block);
  const gone = new Set([doc.lineAt(block.from).number, doc.lineAt(block.closeFrom).number, ...dividers.map((l) => doc.lineAt(l.from).number)]);
  const lines = [doc.lineAt(block.from), ...dividers.map((l) => doc.lineAt(l.from)), doc.lineAt(block.closeFrom)];
  const specs: { from: number; to: number }[] = [];
  for (const l of lines) {
    const span = dividers.some((d) => d.from === l.from) ? dividerRemoval(doc, l, gone) : lineWithNewline(doc, l);
    const prev = specs[specs.length - 1];
    if (prev && span.from <= prev.to) prev.to = Math.max(prev.to, span.to);
    else specs.push(span);
  }
  const changes = state.changes(specs);
  view.dispatch({ changes, selection: state.selection.map(changes, 1), userEvent: 'delete.backward', annotations: isolateHistory.of('full'), scrollIntoView: true });
  return true;
}

/** The embed on the line holding `pos` becomes a link to its target, in one undo step of its own. */
function embedToLink(view: EditorView, pos: number, userEvent: string): boolean {
  const b = blockEmbedOnLine(view.state, pos);
  if (!b) return false;
  const insert = embedAsLink(view.state.doc, b);
  view.dispatch({ changes: { from: b.from, to: b.to, insert }, selection: { anchor: b.from }, userEvent, annotations: isolateHistory.of('full'), scrollIntoView: true });
  return true;
}

/** Backspace at the first character of a heading's or quote's text: one level off, never the whole marker at once. */
function stepBackspace(view: EditorView): boolean {
  if (view.composing) return false;
  const { state } = view;
  const r = state.selection.main; // one range: the editor never allows several (allowMultipleSelections is not set)
  const h = r.empty ? indicatorEndingAt(state, r.head) : null;
  if (!h) return false; // any other range: CM6's own Backspace
  if (isFence(h)) return unwrapBlock(view, h);
  if (h.kind === 'embed' && embedToLink(view, h.from, 'delete.backward')) return true;
  const change: ChangeSpec =
    h.kind === 'heading' && h.level > 1 ? { from: h.from, to: h.from + 1 }
    : h.kind === 'quote' ? { from: h.from + state.doc.sliceString(h.from, h.to).lastIndexOf('>'), to: h.to }
    : { from: h.from, to: h.to };
  // Each level is its own undo step: quick presses would otherwise merge into one group and a single ⌘Z would restore all of them.
  view.dispatch({ changes: change, userEvent: 'delete.backward', annotations: isolateHistory.of('full'), scrollIntoView: true });
  return true;
}

/** ⌘Backspace (delete to line start) at the first character of a hung line's text: the one exception to one-level-at-a-time — every indicator goes and the line becomes a paragraph. Anywhere else it is CM6's own. */
function removeIndicators(view: EditorView): boolean {
  if (view.composing) return false;
  const r = view.state.selection.main;
  const hangs = hangsOnLine(view.state, r.head);
  if (!r.empty || !hangs.length || hangs[hangs.length - 1].to !== r.head) return false;
  if (isFence(hangs[hangs.length - 1])) return unwrapBlock(view, hangs[hangs.length - 1]);
  if (hangs[hangs.length - 1].kind === 'embed' && embedToLink(view, r.head, 'delete.line')) return true;
  view.dispatch({ changes: { from: hangs[0].from, to: r.head }, userEvent: 'delete.line', annotations: isolateHistory.of('full'), scrollIntoView: true });
  return true;
}

function openIndicatorMenu(view: EditorView, anchor: HTMLElement, lineFrom: number, clicked: Hang['kind']): void {
  const entry = (id: string, label: string, type: LineType): CtxMenuEntry => ({
    id,
    label,
    action: () => {
      // The clicked indicator is looked up again: the menu outlives the state it was opened on.
      const target = hangsOnLine(view.state, lineFrom).find((h) => h.kind === clicked);
      if (target) setLineType(view, lineFrom, type, target);
      view.focus();
    },
  });
  openCtxMenu({
    entries: [
      entry('heading-1', t('indicator.heading', { level: '1' }), { kind: 'heading', level: 1 }),
      entry('heading-2', t('indicator.heading', { level: '2' }), { kind: 'heading', level: 2 }),
      entry('heading-3', t('indicator.heading', { level: '3' }), { kind: 'heading', level: 3 }),
      entry('paragraph', t('indicator.paragraph'), PARAGRAPH),
      entry('quote', t('indicator.quote'), { kind: 'quote' }),
    ],
    position: { kind: 'below', anchor },
    outsideAnchor: anchor,
    ariaLabel: t('indicator.menu'),
    logSurface: 'line-indicator',
  });
}

export function lineIndicatorExtension(): Extension {
  return [
    Prec.high(keymap.of([
      { key: 'Backspace', run: (v) => stepBackspace(v) || joinAtDivider(false)(v), shift: stepBackspace },
      { mac: 'Ctrl-h', run: stepBackspace }, // the macOS backspace
      { key: 'Delete', run: joinAtDivider(true) },
      { key: 'Enter', run: enterOnDivider },
      { key: 'Mod-Backspace', run: removeIndicators },
    ])),
    EditorView.domEventHandlers({
      // The indicator sits outside the text, so CM6 would map a press on it to a
      // caret in the margin. Take the press instead: caret to the text start, menu
      // open on the indicator that was pressed. A read-only editor leaves it to CM6.
      // A grip is taken by its drag gesture, which calls `press` when nothing was dragged.
      mousedown(event, view) {
        // A `+++` is a whole row: a press anywhere on it selects it.
        if ((event.target as Element | null)?.closest?.('.cm-sc-line-divider') && event.button === 0 && !view.state.readOnly) {
          const pos = view.posAtCoords({ x: event.clientX, y: event.clientY }, false);
          if (wholeOnLine(view.state, pos)) { event.preventDefault(); selectLine(view, pos); return true; }
        }
        const el = (event.target as Element | null)?.closest?.<HTMLElement>('.cm-hang[data-indicator]:not([data-grip])');
        if (!el || event.button !== 0 || view.state.readOnly) return false;
        event.preventDefault();
        pressIndicator(view, el);
        return true;
      },
    }),
    gripDragExtension({
      press: pressIndicator,
      siblingsAt,
      move: (view, siblings, at, gap) => { moveToGap(view, siblings, at, at, gap, 'move.line.drop'); },
    }),
  ];
}

/** The whole line holding `pos` is selected, head at its end on the text side. */
function selectLine(view: EditorView, pos: number): void {
  const line = view.state.doc.lineAt(pos);
  selectRange(view, line.from, line.to);
}

/** `from` to `to` selected, the head on the text side of the last line. */
function selectRange(view: EditorView, from: number, to: number): void {
  view.dispatch({ selection: EditorSelection.range(from, to, undefined, undefined, 1), userEvent: 'select' });
  view.focus();
}

/** The caret goes to the text start of the pressed indicator's line and a heading's or quote's indicator opens the line-type menu; a paired fence selects its whole block, an unpaired one nothing, and a `+++` selects its line. */
function pressIndicator(view: EditorView, el: HTMLElement): void {
  const pos = view.posAtDOM(el);
  const hangs = hangsOnLine(view.state, pos);
  const h = hangs.find((x) => pos >= x.from && pos < x.to);
  if (h?.whole) { selectLine(view, pos); return; }
  if (h && isFence(h)) {
    const block = blockOfFence(view.state, pos);
    if (block) selectRange(view, view.state.doc.lineAt(block.from).from, view.state.doc.lineAt(block.closeFrom).to);
    return;
  }
  if (!h || hasNoLineType(h)) return;
  view.dispatch({ selection: { anchor: hangs[hangs.length - 1].to } });
  view.focus();
  openIndicatorMenu(view, el, view.state.doc.lineAt(pos).from, h.kind);
}
