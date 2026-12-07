// `:::` typed at the start of a line, and a setting added to a fence, are guided
// inserts (cm/pending-insert.ts): nothing reaches the file while they are
// pending, since a lone opening fence would pair with the next block's closing
// `:::` and swallow what lies between. Choosing a block writes the opening and
// closing fence in one transaction, as an empty pair ahead of any text.

import { EditorView, keymap } from '@codemirror/view';
import { Facet, Prec, type ChangeSpec, type EditorState } from '@codemirror/state';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { acceptCompletion, closeCompletion, completionStatus } from '@codemirror/autocomplete';
import { flattenBlocks, shortcodeBlocksIn, type ShortcodeBlockInfo } from '@symbiosis-lab/moss-syntax/cm6';
import { SHORTCODE_CATALOG } from '../cm-shortcode-catalog.js';
import { isInCode } from '../cm-wikilink-complete.js';
import { beginPending, cancelPending, commitPending, pendingOf, pendingQuery } from './pending-insert.js';

/** The blocks the build would pair once `change` is made, and the start of the line `at` lands on. */
function pairsAfter(state: EditorState, change: ChangeSpec, at: number): { blocks: ShortcodeBlockInfo[]; lineFrom: number } {
  const next = state.update({ changes: change }).state;
  // On a timeout the partial tree pairs fewer blocks, which reads as "not closed".
  const tree = ensureSyntaxTree(next, next.doc.length, 200) ?? syntaxTree(next);
  return { blocks: flattenBlocks(shortcodeBlocksIn(next, tree)), lineFrom: next.doc.lineAt(at).from };
}

/** Whether the fence written as `head` over `from`..`to` already has a closer below: then only its name changes. */
function closedBelow(state: EditorState, from: number, to: number, head: string): boolean {
  const { blocks, lineFrom } = pairsAfter(state, { from, to, insert: head }, from);
  return blocks.some((b) => b.from === lineFrom);
}

/** Whether the page's front matter was read into its own store: a `---` that opens this document is then a rule of the body. */
export const frontMatterApart = Facet.define<() => boolean, () => boolean>({ combine: (all) => () => all.some((f) => f()) });

/** Whether the `:::` that typing at `pos` completes closes an open block, as the build reads it. */
function closesABlock(state: EditorState, pos: number): boolean {
  const { blocks, lineFrom } = pairsAfter(state, { from: pos, insert: ':' }, pos);
  return blocks.some((b) => b.closeFrom === lineFrom);
}

function inFrontMatter(state: EditorState, pos: number): boolean {
  const { doc } = state;
  if (state.facet(frontMatterApart)() || doc.line(1).text.trimEnd() !== '---') return false;
  for (let n = 2; n <= doc.lines; n++) if (doc.line(n).text.trimEnd() === '---') return pos <= doc.line(n).to;
  return false;
}

/** The places `/` and `:::` are characters of the text. */
export function insertAllowed(state: EditorState, pos: number): boolean {
  return !inFrontMatter(state, pos) && !isInCode(state, pos);
}

/** What the range holds, split: an extra colon run, the block name, and the settings after a space. */
export function splitFence(query: string): { colons: string; name: string; rest: string | null } {
  const [, colons, name, rest] = /^(:*)([\w-]*)(?:\s+(.*))?$/s.exec(query) ?? ['', '', '', undefined];
  return { colons, name, rest: rest === undefined ? (/\s$/.test(query) ? '' : null) : rest.trimEnd() };
}

export const blockNames = (): string[] => SHORTCODE_CATALOG.map((s) => s.name);

/**
 * Writes the chosen block's name for the pending `:::`, with the settings typed after it, or, given
 * `lineNumber`, on that existing fence line. A fence the build already pairs with a closer below
 * changes only its name; a pending one with none gets its closing fence. False when neither applies.
 */
export function chooseFence(view: EditorView, name: string, lineNumber?: number): boolean {
  const p = pendingOf(view.state);
  if (!p || p.kind !== 'fence') {
    if (lineNumber === undefined) return false;
    const line = view.state.doc.line(Math.min(lineNumber, view.state.doc.lines));
    if (!closedBelow(view.state, line.from + 3, line.to, name)) return false;
    view.dispatch({ changes: { from: line.from + 3, to: line.to, insert: name } });
    return true;
  }
  const { colons, rest } = splitFence(pendingQuery(view.state));
  const run = p.open + colons;
  const line = view.state.doc.lineAt(p.from);
  const head = run + name + (rest ? ' ' + rest : '');
  if (closedBelow(view.state, p.from, p.to, head)) return commitPending(view, head);
  const trailing = view.state.sliceDoc(p.to, line.to) !== '';
  return commitPending(view, `${head}\n\n${run}${trailing ? '\n' : ''}`, head.length + 1);
}

/** `:::` typed on a line of its own, outside an open block, code and front matter, opens a pending range. */
const fenceTrigger = EditorView.inputHandler.of((view, from, to, text) => {
  if (text !== ':' || from !== to || view.composing || pendingOf(view.state)) return false;
  const line = view.state.doc.lineAt(from);
  if (from - line.from !== 2 || line.text.slice(0, 2) !== '::') return false;
  // A name right after the caret is an existing fence whose run is being completed.
  if (/^[\w-]/.test(line.text.slice(2))) return false;
  if (!insertAllowed(view.state, from) || closesABlock(view.state, from)) return false;
  return beginPending(view, line.from, to, ':::', '', 'fence');
});

/** A letter typed after a space on a block's fence line starts a setting; the space and the word are pending until a name is chosen or left. */
const settingTrigger = EditorView.inputHandler.of((view, from, to, text) => {
  if (!/^[a-z]$/.test(text) || from !== to || view.composing || pendingOf(view.state)) return false;
  const line = view.state.doc.lineAt(from);
  if (from !== line.to || !line.text.endsWith(' ')) return false;
  const block = /^:{3,}([\w-]+)\s/.exec(line.text);
  if (!block || !SHORTCODE_CATALOG.some((s) => s.name === block[1] && s.attrs.length > 0)) return false;
  if (!insertAllowed(view.state, from)) return false;
  if (!beginPending(view, from - 1, to, ' ', '', 'setting')) return false;
  view.dispatch({ changes: { from: from, insert: text }, selection: { anchor: from + 1 }, userEvent: 'input.type' });
  return true;
});

const pending = (view: EditorView, kind: 'fence' | 'setting') => pendingOf(view.state)?.kind === kind && !view.composing;

const fenceKeys = Prec.highest(keymap.of([
  { key: 'Escape', run: (view) => (pending(view, 'fence') || pending(view, 'setting')) && cancelPending(view) },
  {
    key: 'Enter',
    run: (view) => {
      if (pending(view, 'setting')) {
        if (completionStatus(view.state) === 'active') return false;
        cancelPending(view);
        return false;
      }
      if (!pending(view, 'fence')) return false;
      const { colons, name, rest } = splitFence(pendingQuery(view.state));
      const p = pendingOf(view.state)!;
      // A bare `:::` and Enter is text: the build reads a nameless `:::` as a closing line.
      if (name === '' && rest === null) {
        commitPending(view, p.open + colons);
        closeCompletion(view);
        return false;
      }
      if (rest !== null) return blockNames().includes(name) ? chooseFence(view, name) : true;
      // One word: a highlighted row takes it (the list refuses a key in its first moment); else a whole name is chosen and a word no block has leaves the insert pending.
      if (acceptCompletion(view)) return true;
      return blockNames().includes(name) ? chooseFence(view, name) : true;
    },
  },
]));

export const fenceInsertExtension = [fenceTrigger, settingTrigger, fenceKeys];
