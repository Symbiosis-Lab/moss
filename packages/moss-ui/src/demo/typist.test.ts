// @vitest-environment jsdom
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { createTypist } from './typist';

const newView = (doc = '') => new EditorView({ state: EditorState.create({ doc }), parent: document.body });
const textOf = (view: EditorView) => view.state.doc.toString();

// jsdom has no layout, and scrolling to the caret asks for the text's boxes.
Range.prototype.getClientRects = () => [] as unknown as DOMRectList;

async function untilSlip(view: EditorView) {
  for (let ms = 0; textOf(view) !== 'an' && ms < 5000; ms += 10) await vi.advanceTimersByTimeAsync(10);
  expect(textOf(view)).toBe('an');
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); document.body.replaceChildren(); });

test('a slip is typed and corrected', async () => {
  const view = newView();
  const done = createTypist(() => view).type('abc', { slipAt: 1 });
  await untilSlip(view);
  await vi.runAllTimersAsync();
  expect(await done).toBe(true);
  expect(textOf(view)).toBe('abc');
});

test('a scene that ends during the slip keeps its finished text whole', async () => {
  const view = newView();
  const typist = createTypist(() => view);
  const done = typist.type('abc', { slipAt: 1 });
  await untilSlip(view);
  typist.stop();
  typist.setDoc('The finished verse.');
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(view)).toBe('The finished verse.');
});

test('a reader who empties the page during the slip does not break the typing', async () => {
  const view = newView();
  const done = createTypist(() => view).type('abc', { slipAt: 1 });
  await untilSlip(view);
  view.dispatch({ changes: { from: 0, to: 2 } });
  await vi.runAllTimersAsync();
  expect(await done).toBe(true);
  expect(textOf(view)).toBe('bc');
});

test('typing ends when the reader opens another page', async () => {
  let view: EditorView | null = newView();
  const typist = createTypist(() => view);
  const done = typist.type('abc');
  const other = view = newView('Their page.');
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(other)).toBe('Their page.');
});

test('with no editor mounted the homepage goes on without the typing', async () => {
  const typist = createTypist(() => null);
  typist.setDoc('x'); typist.focus(); typist.blur();
  expect(await typist.type('abc')).toBe(false);
});
