// @vitest-environment jsdom
import { autocompletion, completionStatus } from '@codemirror/autocomplete';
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

const PICTURES = ['Newton.jpg', 'The Tyger.jpg'];
const withPictures = (names = PICTURES) => new EditorView({
  parent: document.body,
  state: EditorState.create({ extensions: [autocompletion({ override: [(at) => {
    const typed = at.matchBefore(/!\[\[[^\]]*/);
    const options = names.filter((name) => name.startsWith(typed?.text.slice(3) ?? '-')).map((label) => ({ label }));
    return typed && options.length ? { from: typed.from + 3, options, filter: false } : null;
  }] })] }),
});

test('a picture is added by typing its first letters and taking the suggestion', async () => {
  const view = withPictures();
  const done = createTypist(() => view).embed('New');
  for (let ms = 0; textOf(view) !== '![[New' && ms < 9000; ms += 10) await vi.advanceTimersByTimeAsync(10);
  await vi.advanceTimersByTimeAsync(600);
  expect(completionStatus(view.state)).toBe('active');
  expect(textOf(view)).toBe('![[New');
  await vi.runAllTimersAsync();
  expect(await done).toBe(true);
  expect(textOf(view)).toBe('![[Newton.jpg');
});

test('with no suggestion the picture is given up, and a scene that ends adds nothing', async () => {
  const none = withPictures([]);
  const given = createTypist(() => none).embed('New');
  await vi.runAllTimersAsync();
  expect(await given).toBe(false);

  const view = withPictures();
  const typist = createTypist(() => view);
  const done = typist.embed('New');
  await vi.advanceTimersByTimeAsync(400);
  typist.stop();
  typist.setDoc('The finished verse.');
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(view)).toBe('The finished verse.');
});

test('nothing is typed into the verse when a reader puts the caret there', async () => {
  const view = withPictures();
  const typist = createTypist(() => view);
  typist.setDoc('Verse. ');
  const done = typist.embed('New');
  for (let ms = 0; !textOf(view).endsWith('![[') && ms < 9000; ms += 10) await vi.advanceTimersByTimeAsync(10);
  view.dispatch({ selection: { anchor: 2 } });
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(view)).toBe('Verse. ![[');
});

test('a scene that ends while the picked picture is looked at adds nothing', async () => {
  const view = withPictures();
  const typist = createTypist(() => view);
  typist.setDoc('Verse. ');
  const done = typist.embed('New');
  for (let ms = 0; !textOf(view).endsWith('![[New') && ms < 9000; ms += 10) await vi.advanceTimersByTimeAsync(10);
  await vi.advanceTimersByTimeAsync(600);
  typist.stop();
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(view)).toBe('Verse. ![[New');
});

test('the brackets a reader gets closed for them are closed for the typist too', async () => {
  const view = new EditorView({ parent: document.body, state: EditorState.create({ extensions: [EditorView.inputHandler.of((v, from, to, text) => {
    if (text !== '[' || v.state.sliceDoc(from - 1, from) !== '[') return false;
    v.dispatch({ changes: { from, to, insert: '[]]' }, selection: { anchor: from + 1 } });
    return true;
  })] }) });
  const done = createTypist(() => view).embed('New');
  await vi.runAllTimersAsync();
  expect(await done).toBe(false);
  expect(textOf(view)).toBe('![[New]]');
});

test('shorter pauses leave the same text sooner', async () => {
  const time = async (pauses?: number) => {
    const view = newView(), start = Date.now();
    let took = 0;
    void createTypist(() => view).type('One day, two. Three', { pauses }).then(() => { took = Date.now() - start; });
    await vi.runAllTimersAsync();
    expect(textOf(view)).toBe('One day, two. Three');
    return took;
  };
  expect(await time(0.3)).toBeLessThan(await time() * 0.7);
});
