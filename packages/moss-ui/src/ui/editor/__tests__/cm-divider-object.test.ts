// `+++` inside a paired block is one object: all mark, no caret position, joined (never deleted into a paragraph) by Backspace and Delete.
import { describe, test, expect, afterEach, beforeAll } from 'vitest';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { EditorSelection, EditorState } from '@codemirror/state';
import { history, undo } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import { MARKDOWN_EXTENSIONS } from '../cm-editor';
import { formatKeysExtension, lineIndicatorExtension } from '../cm-format-keys';
import { markdownStyleExtension } from '../cm-markdown-style';
import { hangsOnLine } from '../cm-hangs';

beforeAll(() => {
  const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => emptyRect;
});

let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; });

/** `¦` marks the caret. */
function mount(src: string): void {
  const text = src.replace('¦', '');
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = new EditorView({
    parent,
    state: EditorState.create({
      doc: text,
      selection: { anchor: src.includes('¦') ? src.indexOf('¦') : 0 },
      extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), history(), formatKeysExtension(), lineIndicatorExtension(), markdownStyleExtension()],
    }),
  });
  forceParsing(view, text.length, 1e9);
}
const key = (k: string): boolean => runScopeHandlers(view, new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }), 'editor');
const doc = (): string => view.state.doc.toString();
const caret = (): number => view.state.selection.main.head;
const go = (anchor: number, head = anchor) => view.dispatch({ selection: EditorSelection.single(anchor, head) });
const at = (needle: string, nth = 0): number => { let i = -1; for (let k = 0; k <= nth; k++) i = doc().indexOf(needle, i + 1); return i; };
const selectDivider = (nth = 0) => go(at('+++', nth), at('+++', nth) + 3);

const GRID = ':::grid\na\n+++\nb\n:::';

describe('what a divider is', () => {
  test('a `+++` in a grid or buttons block is a whole hang that carries its cell number; in any other block, in front matter or code it is nothing', () => {
    mount(':::grid\na\n+++\nb\n+++\nc\n:::\n\n:::hero\nx\n+++\ny\n:::\n\n```\n+++\n```');
    const hangs = (n: number) => hangsOnLine(view.state, at('+++', n)).map((h) => [h.kind, h.level, h.whole === true]);
    expect(hangs(0)).toEqual([['divider', 2, true]]);
    expect(hangs(1)).toEqual([['divider', 3, true]]);
    expect(hangs(2)).toEqual([]);
    expect(hangs(3)).toEqual([]);
    mount(':::buttons\na\n+++\nb\n:::');
    expect(hangsOnLine(view.state, at('+++')).map((h) => h.kind)).toEqual(['divider']);
  });
  test('a closing fence is not whole: it still rests the caret', () => {
    mount(GRID);
    expect(hangsOnLine(view.state, doc().length).map((h) => [h.kind, h.whole === true])).toEqual([['fence-close', false]]);
  });
  test('the grid labels the row "Cell N" and the buttons block labels nothing', () => {
    mount(':::grid\na\n+++\nb\n:::\n\n:::buttons\na\n+++\nb\n:::');
    const rows = [...view.dom.querySelectorAll('.cm-sc-line-divider')].map((l) => l.getAttribute('data-label'));
    expect(rows).toEqual(['Cell 2', null]);
  });
});

describe('the caret never rests on one', () => {
  test('a caret put on it (a click, a programmatic move) goes on the way it was heading: down from above, up from below', () => {
    mount(`${GRID}\n`.replace('a\n', '¦a\n'));
    go(at('+++') + 1);
    expect(caret()).toBe(at('b'));
    go(at('b') + 1);
    go(at('+++') + 3);
    expect(caret()).toBe(at('a') + 1);
  });
  test('a run of dividers is skipped whole; the empty cell between has no caret', () => {
    mount(':::grid\na\n+++\n+++\nb\n:::');
    go(at('a') + 1);
    go(at('+++') + 1);
    expect(caret()).toBe(at('b'));
    go(at('b') + 1);
    go(at('+++', 1) + 1);
    expect(caret()).toBe(at('a') + 1);
  });
  test('→ at the end of the cell above crosses it, and ← from the next cell crosses it back', () => {
    mount(GRID);
    go(at('a') + 1);
    view.dispatch({ selection: EditorSelection.cursor(at('+++')) }); // what → does: one step over the line break
    expect(caret()).toBe(at('b'));
    mount(':::grid\na\n+++\n¦b\n:::');
    expect(key('ArrowLeft')).toBe(false); // plain line start: CM6 moves to the divider's end, the filter carries it over
    view.dispatch({ selection: EditorSelection.cursor(at('+++') + 3) });
    expect(caret()).toBe(at('a') + 1);
  });
  test('a selection may hold it: a click selects the whole line and the head stays', () => {
    mount(GRID);
    selectDivider();
    expect([view.state.selection.main.from, view.state.selection.main.to]).toEqual([at('+++'), at('+++') + 3]);
  });
});

describe('Backspace and Delete join the cells and keep a blank line', () => {
  test('Backspace at the start of the next cell', () => {
    mount(':::grid\na\n+++\n¦b\n:::');
    expect(key('Backspace')).toBe(true);
    expect(doc()).toBe(':::grid\na\n\nb\n:::');
    expect(caret()).toBe(at('b'));
  });
  test('Delete at the end of the cell before', () => {
    mount(':::grid\na¦\n+++\nb\n:::');
    expect(key('Delete')).toBe(true);
    expect(doc()).toBe(':::grid\na\n\nb\n:::');
  });
  test('a blank line beside the divider takes the divider away whole', () => {
    mount(':::grid\na\n\n+++\n¦b\n:::');
    key('Backspace');
    expect(doc()).toBe(':::grid\na\n\nb\n:::');
  });
  test('one undo puts the divider back', () => {
    mount(':::grid\na\n+++\n¦b\n:::');
    key('Backspace');
    undo(view);
    expect(doc()).toBe(':::grid\na\n+++\nb\n:::');
  });
  test('a selected divider is joined by either key', () => {
    mount(GRID);
    selectDivider();
    key('Backspace');
    expect(doc()).toBe(':::grid\na\n\nb\n:::');
    mount(GRID);
    selectDivider();
    key('Delete');
    expect(doc()).toBe(':::grid\na\n\nb\n:::');
  });
  test('mid-line Backspace and Delete are CM6\'s own', () => {
    mount(':::grid\na\n+++\nb¦\n:::');
    expect(key('Backspace')).toBe(false);
    mount(':::grid\n¦a\n+++\nb\n:::');
    expect(key('Delete')).toBe(false);
  });
});

describe('Enter on a selected divider', () => {
  test('where the next cell has no line it adds one and the caret goes in it', () => {
    mount(':::grid\na\n+++\n+++\nb\n:::');
    selectDivider(0);
    expect(key('Enter')).toBe(true);
    expect(doc()).toBe(':::grid\na\n+++\n\n+++\nb\n:::');
    expect(caret()).toBe(at('+++') + 4);
  });
  test('an empty last cell too', () => {
    mount(':::grid\na\n+++\n:::');
    selectDivider();
    key('Enter');
    expect(doc()).toBe(':::grid\na\n+++\n\n:::');
  });
  test('where the next cell has text the caret goes to it and nothing is written or removed', () => {
    mount(GRID);
    selectDivider();
    key('Enter');
    expect(doc()).toBe(GRID);
    expect(caret()).toBe(at('b'));
  });
});

describe('a divider is not a unit', () => {
  test('Alt-moves leave it where it is', () => {
    mount(':::grid\na\n+++\nb\n:::');
    selectDivider();
    for (const k of ['ArrowUp', 'ArrowDown']) {
      expect(runScopeHandlers(view, new KeyboardEvent('keydown', { key: k, altKey: true, bubbles: true, cancelable: true }), 'editor')).toBe(true);
    }
    expect(doc()).toBe(':::grid\na\n+++\nb\n:::');
  });
  test('a press on its mark, or anywhere on its row, selects the line and changes nothing', () => {
    for (const sel of ['.cm-sc-line-divider .cm-hang', '.cm-sc-line-divider']) {
      mount(GRID);
      view.dom.querySelector(sel)!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
      const { from, to } = view.state.selection.main;
      expect([from, to]).toEqual([at('+++'), at('+++') + 3]);
      expect(doc()).toBe(GRID);
      view.destroy();
    }
  });
  test('it is no grip', () => {
    mount(GRID);
    const mark = view.dom.querySelector('.cm-sc-line-divider .cm-hang');
    expect(mark?.getAttribute('data-indicator')).toBe('divider');
    expect(mark?.hasAttribute('data-grip')).toBe(false);
  });
});
