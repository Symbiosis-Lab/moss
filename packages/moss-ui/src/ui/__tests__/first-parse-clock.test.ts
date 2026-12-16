import { expect, test } from 'vitest';
import { EditorState } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';

test('a state is parsed whole on a machine too busy to finish in 20 ms', () => {
  const clock = Date.now;
  let now = 0;
  // Assigned, not mocked: a mocked clock asks for the parse to be stopped.
  Date.now = () => (now += 1000);
  try {
    const doc = 'One.\n\nTwo.\n\nThree.';
    const state = EditorState.create({ doc, extensions: [markdown()] });
    expect(syntaxTree(state).length).toBe(doc.length);
    const edited = state.update({ changes: { from: 0, insert: 'Zero.\n\n' } }).state;
    expect(syntaxTree(edited).length).toBe(edited.doc.length);
  } finally {
    Date.now = clock;
  }
});
