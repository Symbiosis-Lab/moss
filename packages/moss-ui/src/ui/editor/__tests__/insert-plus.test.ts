import { describe, test, expect } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { insertPlusExtension } from '../cm/insert-plus';
import { slashMenuExtension, slashMenuField } from '../cm-slash-menu';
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
  test('only empty lines carry it, never a text line', () => {
    const { view, cleanup } = mount('# Title\n\ntext\n  \nmore\n\n', 0);
    expect(plusLines(view)).toEqual([2, 4, 6, 7]);
    cleanup();
  });

  test('a blank line inside a code fence is code, so it gets none', () => {
    const { view, cleanup } = mount('```\n\ncode\n```\n\nafter', 0);
    expect(plusLines(view)).toEqual([5]);
    cleanup();
  });

  test('the caret line is marked, other empty lines are not', () => {
    const { view, cleanup } = mount('a\n\nb\n\nc', 2);
    const carets = [...view.contentDOM.querySelectorAll('.cm-plus--caret')].map((el) => view.state.doc.lineAt(view.posAtDOM(el)).number);
    expect(carets).toEqual([2]);
    cleanup();
  });

  test('the caret on a text line marks nothing', () => {
    const { view, cleanup } = mount('a\n\nb', 0);
    expect(view.contentDOM.querySelector('.cm-plus--caret')).toBeNull();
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

  test('pressing it types the slash and opens the menu; pressing again closes it', () => {
    const { view, cleanup } = mount('a\n\nb', 2);
    const press = () => view.contentDOM.querySelector('.cm-plus--caret, .cm-plus--open')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    press();
    expect(view.state.doc.toString()).toBe('a\n/\nb');
    expect(view.state.field(slashMenuField).active).toBe(true);
    expect(plusLines(view)).toContain(2);
    press();
    expect(view.state.doc.toString()).toBe('a\n\nb');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('emptyLinesIn reads line starts', () => {
    const state = EditorState.create({ doc: 'a\n\nb\n', extensions: [markdown()] });
    expect(emptyLinesIn(state, 0, state.doc.length)).toEqual([2, 5]);
  });
});
