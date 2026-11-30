import { describe, test, expect } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { insertPlusExtension } from '../cm/insert-plus';
import { slashMenuExtension, slashMenuField } from '../cm-slash-menu';
import { emptyLinesIn } from '../cm-hangs';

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
