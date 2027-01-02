import { afterEach, describe, expect, test, vi } from 'vitest';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { CmEditor } from '../cm-editor';
import { gotoLine, selectTextNearLine } from '../cm-scroll-sync';
import { host } from '../../host';

host.bus = { emit: vi.fn(), on: () => () => {} };

const PAGE = 'ALPHAWORD stands on the front page.\n\nThe second paragraph holds BRAVOWORD and nothing else.\n';

let editor: CmEditor;
let elsewhere: HTMLButtonElement;
const open = (page = PAGE): EditorView => {
  const container = document.body.appendChild(document.createElement('div'));
  elsewhere = document.body.appendChild(document.createElement('button'));
  editor = new CmEditor({ content: page, container, onChange: () => {}, getFromFile: () => 'index.md' });
  return editor.getView();
};
afterEach(() => { editor.destroy(); document.body.innerHTML = ''; });

/** The system's Cut or Copy, as the web view delivers it. Answers what it put on the clipboard. */
const command = (view: EditorView, type: 'cut' | 'copy'): string | null => {
  // CodeMirror answers from the selection it last read, which jsdom does not tell it.
  (view as unknown as { observer: { readSelectionRange(): boolean } }).observer.readSelectionRange();
  let clipboard: string | null = null;
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'clipboardData', { value: { clearData: () => {}, setData: (_: string, text: string) => { clipboard = text; } } });
  view.contentDOM.dispatchEvent(event);
  // What the web view would do by itself: nothing for Copy, and for Cut nothing it can take.
  if (!event.defaultPrevented) expect([type, window.getSelection()!.toString()]).toEqual(['cut', '']);
  return clipboard;
};

describe('Cut after a double-click on a word in the preview', () => {
  // The page posts the selected words by themselves too, before the double-click when the press is slow.
  const doubleClick = (view: EditorView, line: number, block: string, text: string, offset = block.lastIndexOf(text)) => {
    selectTextNearLine(view, line, line, text);
    gotoLine(view, line, true, { block, text, offset, endLine: line, findable: !view.state.doc.line(line).text.startsWith('- ') });
  };
  test('takes a word that a list item holds once', () => {
    const page = 'One.\n\n- red blue\n';
    const view = open(page);
    doubleClick(view, 3, 'red blue', 'blue');
    expect(command(view, 'cut')).toBe('blue');
    expect(view.state.doc.toString()).toBe('One.\n\n- red \n');
    undo(view);
    expect(view.state.doc.toString()).toBe(page);
  });

  test.each([
    ['twice in a list item', '- red blue red', 'red blue red', 'red'],
    ['not found in the source', 'It is delta.', 'It’s delta.', 'It’s'],
  ])('takes nothing when the word is %s', (_, line, block, text) => {
    const page = `One.\n\n${line}\n`;
    const view = open(page);
    // An older selection in the same line is not the word that was clicked.
    view.dispatch({ selection: { anchor: 6, head: 10 } });
    doubleClick(view, 3, block, text);
    expect(command(view, 'cut')).toBeNull();
    expect(view.state.doc.toString()).toBe(page);
  });
});

describe('Cut after a double-click on a block whose words are also a paragraph of their own', () => {
  test.each([['a heading', '## Overview'], ['a list item', '- Overview'], ['a quote', '> Overview']])('takes them from %s', (_, line) => {
    const view = open(`${line}\n\nBetween.\n\nOverview\n`);
    gotoLine(view, 1, true, { block: 'Overview', text: 'Overview', offset: 0, endLine: 1, findable: false });
    expect(command(view, 'cut')).toBe('Overview');
    expect(view.state.doc.toString()).toBe(`${line.replace('Overview', '')}\n\nBetween.\n\nOverview\n`);
  });
});

describe.each(['cut', 'copy'] as const)('%s in the editor', (type) => {
  test('does nothing when nothing is selected', () => {
    const view = open();
    view.focus();
    expect(command(view, type)).toBeNull();
    expect(view.state.doc.toString()).toBe(PAGE);
  });
});

describe('with text selected and the focus outside the text', () => {
  const selectThenLeave = (leave: (view: EditorView) => void) => {
    const view = open();
    view.focus();
    view.dispatch({ selection: { anchor: 0, head: 9 } });
    leave(view);
    window.getSelection()!.selectAllChildren(view.contentDOM.querySelector('.cm-line')!);
    return view;
  };

  test('Cut leaves the text alone', () => {
    const view = selectThenLeave(() => elsewhere.focus());
    expect(command(view, 'cut')).toBeNull();
    expect(view.state.doc.toString()).toBe(PAGE);
  });

  // Cancelled with the focus nowhere, it would empty the clipboard on macOS.
  test('Copy takes the selected text', () => {
    const view = selectThenLeave(v => v.contentDOM.blur());
    expect(document.activeElement).toBe(document.body);
    expect(command(view, 'copy')).toBe('ALPHAWORD');
  });
});
