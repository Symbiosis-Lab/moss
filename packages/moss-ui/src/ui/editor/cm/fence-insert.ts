// `:::` typed at the start of a line, and a setting added to a fence, are guided
// inserts (cm/pending-insert.ts): nothing reaches the file while they are
// pending, since a lone opening fence would pair with the next block's closing
// `:::` and swallow what lies between. Choosing a block writes the opening and
// closing fence in one transaction, as an empty pair ahead of any text.

import { EditorView, keymap } from '@codemirror/view';
import { Facet, Prec, type EditorState } from '@codemirror/state';
import { acceptCompletion, closeCompletion, completionStatus } from '@codemirror/autocomplete';
import { SHORTCODE_CATALOG } from '../cm-shortcode-catalog.js';
import { isInCode } from '../cm-wikilink-complete.js';
import { beginPending, cancelPending, commitPending, pendingOf, pendingQuery } from './pending-insert.js';

/** Lines of the document, as `blockAlreadyClosed` and the open-block scan read them. */
type Lines = { doc: { lines: number; line(n: number): { text: string } } };

const OPEN_FENCE = /^(:{3,})\s*[\w-]/;
const CLOSE_FENCE = /^\s*(:{3,})\s*$/;

/**
 * True when the fence line at `lineNumber` already has a closing fence below
 * it, i.e. the person is re-completing the NAME of an EXISTING block. Scanning
 * stops at the first other open fence: if another block starts before any bare
 * close fence, this block is unclosed.
 */
export function blockAlreadyClosed(state: Lines, lineNumber: number): boolean {
  for (let n = lineNumber + 1; n <= state.doc.lines; n++) {
    const text = state.doc.line(n).text;
    if (/^\s*:{3,}\s*$/.test(text)) return true;
    if (/^:{3,}\s*\w/.test(text)) return false;
  }
  return false;
}

/** Whether the page's front matter was read into its own store: a `---` that opens this document is then a rule of the body. */
export const frontMatterApart = Facet.define<() => boolean, () => boolean>({ combine: (all) => () => all.some((f) => f()) });

/** Whether an open fence above `lineNumber` has no closer yet: a bare `:::` there is its closer, as the build reads it. */
function enclosed(state: Lines, lineNumber: number): boolean {
  let depth = 0;
  for (let n = 1; n < lineNumber; n++) {
    const text = state.doc.line(n).text;
    if (OPEN_FENCE.test(text)) depth++;
    else if (CLOSE_FENCE.test(text) && depth > 0) depth--;
  }
  return depth > 0;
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

/** Writes the chosen block's fence pair for the pending `:::`, with the settings typed after its name. */
export function chooseFence(view: EditorView, name: string): boolean {
  const p = pendingOf(view.state);
  if (!p || p.kind !== 'fence') return false;
  const { colons, rest } = splitFence(pendingQuery(view.state));
  const run = p.open + colons;
  const line = view.state.doc.lineAt(p.from);
  const head = run + name + (rest ? ' ' + rest : '');
  // A closer already below: only the name (and settings) changes, the body stays.
  if (blockAlreadyClosed(view.state, line.number)) return commitPending(view, head);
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
  if (!insertAllowed(view.state, from) || enclosed(view.state, line.number)) return false;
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
