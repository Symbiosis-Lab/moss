import { describe, test, expect } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { insertPlusExtension } from '../cm/insert-plus';
import { slashMenuExtension, slashMenuField } from '../cm-slash-menu';
import { committedText } from '../cm/pending-insert';
import { emptyLinesIn } from '../cm-hangs';
import { kbdLabel, INSERT_KEY } from '../../utils/kbd-label';

function mount(doc: string, anchor = 0) {
  const container = document.createElement('div');
  document.body.appendChild(container);
  const view = new EditorView({
    state: EditorState.create({
      doc, selection: { anchor },
      extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), slashMenuExtension(), insertPlusExtension()],
    }),
    parent: container,
  });
  return { view, cleanup: () => { view.destroy(); container.remove(); } };
}
const plusLines = (view: EditorView) =>
  [...view.contentDOM.querySelectorAll('.cm-plus')].map((el) => view.state.doc.lineAt(view.posAtDOM(el)).number);

describe('the margin +', () => {
  test('only the caret\'s empty line carries one, never a text line or the other empty lines', () => {
    const empty = mount('# Title\n\ntext\n  \nmore\n\n', 8);
    expect(plusLines(empty.view)).toEqual([2]);
    empty.cleanup();
    const text = mount('# Title\n\ntext\n  \nmore\n\n', 0);
    expect(plusLines(text.view)).toEqual([]);
    text.cleanup();
  });

  test('a selection carries none', () => {
    const { view, cleanup } = mount('a\n\nb', 0);
    view.dispatch({ selection: { anchor: 0, head: 3 } });
    expect(plusLines(view)).toEqual([]);
    cleanup();
  });

  test('a blank line inside a code fence is code, so it gets none', () => {
    const { view, cleanup } = mount('```\n\ncode\n```\n\nafter', 4);
    expect(plusLines(view)).toEqual([]);
    view.dispatch({ selection: { anchor: 14 } });
    expect(plusLines(view)).toEqual([5]);
    cleanup();
  });

  test('the + follows the caret from one empty line to the next', () => {
    const { view, cleanup } = mount('a\n\nb\n\nc', 2);
    expect(plusLines(view)).toEqual([2]);
    view.dispatch({ selection: { anchor: 5 } });
    expect(plusLines(view)).toEqual([4]);
    cleanup();
  });

  test('the line carries no text for it: no "+" in the DOM text or the document, an SVG glyph with an accessible button', () => {
    const { view, cleanup } = mount('a\n\nb', 2);
    const el = view.contentDOM.querySelector('.cm-plus')!;
    expect(view.contentDOM.textContent).not.toContain('+');
    expect(view.state.doc.toString()).not.toContain('+');
    expect([...el.childNodes].every((n) => n.nodeType === Node.ELEMENT_NODE)).toBe(true);
    expect(el.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true');
    expect(el.getAttribute('role')).toBe('button');
    expect(el.getAttribute('aria-label')).toBe('Insert');
    expect(el.getAttribute('data-tooltip')).toBe('Insert');
    expect(el.getAttribute('data-tooltip-kbd')).toBe(kbdLabel(INSERT_KEY));
    cleanup();
  });

  test('typing fades the marks and the pointer moving brings them back', () => {
    const { view, cleanup } = mount('a\n\nb', 2);
    view.dispatch({ changes: { from: 0, insert: 'x' }, userEvent: 'input.type' });
    expect(view.dom.classList.contains('cm-typing')).toBe(true);
    window.dispatchEvent(new Event('pointermove'));
    expect(view.dom.classList.contains('cm-typing')).toBe(false);
    cleanup();
  });

  test('pointerdown presses the mark, release lets go', () => {
    const { view, cleanup } = mount('a\n\nb', 2);
    const el = view.contentDOM.querySelector('.cm-plus')!;
    el.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(el.classList.contains('cm-plus--pressed')).toBe(true);
    el.dispatchEvent(new Event('pointerup', { bubbles: true }));
    expect(el.classList.contains('cm-plus--pressed')).toBe(false);
    cleanup();
  });

  test('pressing it opens the menu and writes nothing to the file; the line keeps its + while typed letters fill it', () => {
    const { view, cleanup } = mount('a\n\nb', 2);
    const press = () => view.contentDOM.querySelector('.cm-plus')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    press();
    expect(committedText(view.state)).toBe('a\n\nb');
    expect(view.state.field(slashMenuField).active).toBe(true);
    view.dispatch({ changes: { from: 3, insert: 'pi' }, selection: { anchor: 5 }, userEvent: 'input.type' });
    expect(plusLines(view)).toEqual([2]);
    expect(view.contentDOM.querySelector('.cm-plus--open')).not.toBeNull();
    press();
    expect(view.state.doc.toString()).toBe('a\n/pi\nb');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('emptyLinesIn reads line starts', () => {
    const state = EditorState.create({ doc: 'a\n\nb\n', extensions: [markdown()] });
    expect(emptyLinesIn(state, 0, state.doc.length)).toEqual([2, 5]);
  });
});
