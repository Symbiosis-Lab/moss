/**
 * @vitest-environment jsdom
 */
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { guardNativeEditCommands } from '../native-edit-commands';

describe('a focused file row and text left selected in the page', () => {
  let abort: AbortController;
  beforeEach(() => { abort = new AbortController(); });
  afterEach(() => { abort.abort(); document.body.innerHTML = ''; });

  test.each(['copy', 'cut'])('%s neither takes the text nor removes it', (type) => {
    document.body.innerHTML = '<div id="list"><div id="row" tabindex="0">a.md</div></div>';
    const view = new EditorView({ state: EditorState.create({ doc: 'Page text behind the list' }), parent: document.body });
    view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } });
    guardNativeEditCommands(document.getElementById('list')!, abort.signal);
    document.getElementById('row')!.focus();
    // Focusing a row leaves the page's selection where it was.
    window.getSelection()!.selectAllChildren(view.contentDOM.querySelector('.cm-line')!);
    // CodeMirror answers copy from the selection it remembers, which jsdom does not tell it.
    (view as unknown as { observer: { readSelectionRange(): boolean } }).observer.readSelectionRange();

    const clipboard = { clearData: vi.fn(), setData: vi.fn() };
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'clipboardData', { value: clipboard });
    view.contentDOM.dispatchEvent(event);

    expect(clipboard.setData).not.toHaveBeenCalled();
    // Not cancelled, Copy empties WebKit's clipboard.
    if (type === 'copy') expect(event.defaultPrevented).toBe(true);
    else expect(window.getSelection()!.toString()).toBe('');
    expect(view.state.doc.toString()).toBe('Page text behind the list');
    view.destroy();
  });
});
