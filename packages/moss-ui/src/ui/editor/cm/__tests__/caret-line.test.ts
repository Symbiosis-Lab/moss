import { describe, expect, test } from 'vitest';
import { EditorState } from '@codemirror/state';
import { shiftsLines } from '../caret-line';

describe('source lines awaiting a fresh preview', () => {
  test('detects blank lines even when the total line count stays the same', () => {
    const state = EditorState.create({ doc: 'a\nb\nc' });
    const change = (from: number, to: number, insert: string) => shiftsLines(state.update({ changes: { from, to, insert } }));
    expect(change(1, 1, 'word')).toBe(false);
    expect(change(1, 1, '\n')).toBe(true);
    expect(change(1, 2, '')).toBe(true);
    expect(change(0, 3, 'ab\n')).toBe(true);
  });
});
