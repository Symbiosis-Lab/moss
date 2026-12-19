import { afterEach, describe, expect, test } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { caretLineExtension } from '../caret-line';
import { CARET_LINE } from '../../session/instrument-events';

const sent: [string, unknown][] = [];
const host = { emit: (name: string, payload: unknown) => { sent.push([name, payload]); } };
let view: EditorView | null = null;
afterEach(() => { view?.destroy(); view = null; sent.length = 0; });

describe('the caret line, told to the shell', () => {
  test('is said when the caret moves to another line, and once for any number of moves within it, and not at open', () => {
    view = new EditorView({ state: EditorState.create({ doc: 'one\ntwo\nthree', extensions: [caretLineExtension(() => 'p.md', host)] }), parent: document.body });
    view.dispatch({ selection: { anchor: 4 } });
    view.dispatch({ selection: { anchor: 5 } });
    view.dispatch({ selection: { anchor: 9 } });
    expect(sent).toEqual([[CARET_LINE, { path: 'p.md', line: 2 }], [CARET_LINE, { path: 'p.md', line: 3 }]]);
  });

  test('is said when an edit above moves the caret to another line, and nowhere once the editor is gone', () => {
    view = new EditorView({ state: EditorState.create({ doc: 'one\ntwo', selection: { anchor: 4 }, extensions: [caretLineExtension(() => 'p.md', host)] }), parent: document.body });
    sent.length = 0;
    view.dispatch({ changes: { from: 0, insert: 'zero\n' } });
    expect(sent).toEqual([[CARET_LINE, { path: 'p.md', line: 3 }]]);
    view.destroy();
    view = null;
    expect(sent.at(-1)).toEqual([CARET_LINE, { path: 'p.md', line: null }]);
  });
});
