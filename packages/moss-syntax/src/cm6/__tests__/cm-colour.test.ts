import { afterEach, describe, expect, test, vi } from 'vitest';
import { Annotation, EditorState, type Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { css } from '@codemirror/lang-css';
import { ensureSyntaxTree } from '@codemirror/language';
import { collectColourValues, collectContrastMarks, styleAid, openStyleAid, PICK_SETTLE_MS, type StyleAidOptions } from '../cm-colour.js';

const THEME = `:root {
  --accent: #ff0088;
  --ink: var(--accent);
}
a { color: var(--accent); border-color: rebeccapurple; display: block; }
p { color: rgb(0 0 0 / .9); background: url(a.png) hsl(120deg 50% 90%); }
.faint { color: #777; background-color: #fff; }
.fine { color: #000; background-color: #fff; }
.glass { color: #777; background-color: rgb(255 255 255 / .5); }
`;

// Creation parses for only 20 ms; a cold run can stop before the last rule.
const parsed = (state: EditorState) => { ensureSyntaxTree(state, state.doc.length, 5000); return state.update({}).state; };
const stateOf = (doc: string, anchor = 0) => parsed(EditorState.create({ doc, selection: { anchor }, extensions: [css()] }));

describe('collectColourValues', () => {
  test('finds literals, names, functions and tokens, and nothing else', () => {
    const state = stateOf(THEME);
    const texts = collectColourValues(state).map((v) => [state.sliceDoc(v.from, v.to), v.token?.name ?? null]);
    expect(texts).toEqual([
      ['#ff0088', null],
      ['var(--accent)', '--accent'],
      ['var(--accent)', '--accent'],
      ['rebeccapurple', null],
      ['rgb(0 0 0 / .9)', null],
      ['hsl(120deg 50% 90%)', null],
      ['#777', null], ['#fff', null],
      ['#000', null], ['#fff', null],
      ['#777', null], ['rgb(255 255 255 / .5)', null],
    ]);
  });

  test('a token resolves through other tokens, then its fallback', () => {
    const doc = 'a { color: var(--ink); c: var(--none, red); d: var(--none); }\n:root { --ink: var(--accent); --accent: #123456; }';
    const state = stateOf(doc);
    const found = collectColourValues(state);
    expect(found.map((v) => [state.sliceDoc(v.from, v.to), v.token?.definedAt ?? null])).toEqual([
      ['var(--ink)', doc.indexOf(' var(--accent)')],
      ['var(--none, red)', null],
      ['var(--accent)', doc.indexOf(' #123456')],
      ['#123456', null],
    ]);
    expect(found[0].colour.rgb).toEqual(found[3].colour.rgb);
  });

  test('a colour name is a colour only where the property takes one', () => {
    const doc = ':root { --brand: tan; --list: tan wheat; } h1 { font-family: Tan, serif; animation-name: red; grid-area: navy; } a { border: 1px solid red; background: linear-gradient(tan, white); }';
    const state = stateOf(doc);
    expect(collectColourValues(state).map((v) => state.sliceDoc(v.from, v.to))).toEqual(['tan', 'red', 'tan', 'white']);
  });

  test('a colour name inside a function that takes no colour is not one', () => {
    const doc = 'a { background-image: paint(red); background: linear-gradient(red, var(--x, blue)); }';
    const state = stateOf(doc);
    expect(collectColourValues(state).map((v) => state.sliceDoc(v.from, v.to))).toEqual(['red', 'var(--x, blue)']);
  });

  test('a token defined twice shows its first value, and says how many there are', () => {
    const doc = ':root { --bg: #fff; }\n@media (prefers-color-scheme: dark) { :root { --bg: #000; } }\nbody { background: var(--bg); }';
    const state = stateOf(doc);
    const [, , use] = collectColourValues(state);
    expect(use.token).toEqual({ name: '--bg', definedAt: doc.indexOf(' #fff'), definitions: 2 });
    expect(use.colour.rgb).toEqual({ r: 1, g: 1, b: 1 });
  });

  test('a token that refers to itself does not hang', () => {
    expect(collectColourValues(stateOf(':root { --a: var(--a); } a { color: var(--a); }'))).toEqual([]);
  });
});

describe('collectContrastMarks', () => {
  test('marks only a rule whose text is under 4.5:1 on an opaque background', () => {
    const state = stateOf(THEME);
    const marks = collectContrastMarks(state);
    expect(marks).toHaveLength(1);
    expect(state.sliceDoc(marks[0].at - 4, marks[0].at)).toBe('#777');
    expect(marks[0].ratio).toBeCloseTo(4.48, 2);
  });
});

// jsdom has no layout; the picker asks where its swatch is to open beside it.
const noRects = { length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] } as unknown as DOMRectList;
Range.prototype.getClientRects ??= () => noRects;
Range.prototype.getBoundingClientRect ??= () => new DOMRect();

let view: EditorView | null = null;
afterEach(() => { view?.destroy(); view = null; vi.useRealTimers(); });

function mount(doc: string, options: StyleAidOptions = {}, anchor = 0) {
  const writes: Transaction[] = [];
  view = new EditorView({
    parent: document.body,
    state: parsed(EditorState.create({ doc, selection: { anchor }, extensions: [css(), styleAid(options), EditorView.updateListener.of((u) => writes.push(...u.transactions.filter((t) => t.docChanged)))] })),
  });
  return { view, writes };
}

const swatches = (v: EditorView) => Array.from(v.contentDOM.querySelectorAll<HTMLElement>('.cm-moss-swatch'));
const picker = (v: EditorView) => v.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
const press = (el: HTMLElement) => el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
const pick = (input: HTMLInputElement, hex: string, event: 'input' | 'change') => { input.value = hex; input.dispatchEvent(new Event(event)); };

describe('styleAid in the editor', () => {
  test('draws one swatch per colour, a token\'s as a dot, and the contrast mark', () => {
    const { view } = mount(THEME);
    const all = swatches(view);
    expect(all).toHaveLength(12);
    expect(all.filter((s) => s.classList.contains('cm-moss-swatch-token'))).toHaveLength(2);
    expect(all[0].querySelector<HTMLElement>('.cm-moss-swatch-fill')!.style.backgroundColor).not.toBe('');
    expect(Array.from(view.contentDOM.querySelectorAll('.cm-moss-contrast'), (m) => m.textContent)).toEqual(['4.4:1']);
    expect(view.state.doc.toString()).toBe(THEME);
  });

  test('a pick is written in the value\'s own syntax, as one instrument edit with the host\'s annotations', () => {
    const marker = Annotation.define<true>();
    const doc = ':root { --c: rgba(255, 0, 136, .5); }';
    const { view, writes } = mount(doc, { writeAnnotations: () => [marker.of(true)] });
    press(swatches(view)[0]);
    const input = picker(view);
    expect(input.value).toBe('#ff0088');
    pick(input, '#102030', 'change');
    expect(view.state.doc.toString()).toBe(':root { --c: rgba(16, 32, 48, .5); }');
    expect(writes).toHaveLength(1);
    expect(writes[0].isUserEvent('input.instrument')).toBe(true);
    expect(writes[0].annotation(marker)).toBe(true);
  });

  test('a moving picker recolours the swatch and writes once it settles', () => {
    vi.useFakeTimers();
    const { view, writes } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    const input = picker(view);
    pick(input, '#00ff00', 'input');
    pick(input, '#aabbcc', 'input');
    expect(writes).toHaveLength(0);
    expect(view.contentDOM.querySelector<HTMLElement>('.cm-moss-swatch-fill')!.style.backgroundColor).toBe('rgb(170, 187, 204)');
    vi.advanceTimersByTime(PICK_SETTLE_MS);
    expect(view.state.doc.toString()).toBe(':root { --c: #abc; }');
    pick(input, '#aabbcc', 'change');
    expect(writes).toHaveLength(1);
  });

  test('Escape while the picker moves restores its value and writes nothing, now or later', () => {
    vi.useFakeTimers();
    const { view, writes } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    const input = picker(view);
    pick(input, '#00ff00', 'input');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    expect(input.value).toBe('#ff0088');
    expect(view.contentDOM.querySelector<HTMLElement>('.cm-moss-swatch-fill')!.style.backgroundColor).toBe('rgb(255, 0, 136)');
    vi.advanceTimersByTime(PICK_SETTLE_MS * 2);
    pick(input, '#00ff00', 'change');
    expect(writes).toHaveLength(0);
    expect(view.state.doc.toString()).toBe(':root { --c: #f08; }');
  });

  test('closing a pick mid-move removes the Escape listener', () => {
    const { view } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    pick(picker(view), '#00ff00', 'input');
    const removed = vi.spyOn(document, 'removeEventListener');
    view.dispatch({ changes: { from: 14, to: 17, insert: '123' } });
    expect(removed.mock.calls.filter(([type]) => type === 'keydown')).toHaveLength(1);
    removed.mockRestore();
  });

  test('a picker that moves back to its opening value schedules no write', () => {
    vi.useFakeTimers();
    const { view } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    const input = picker(view);
    pick(input, '#00ff00', 'input');
    pick(input, '#ff0088', 'input');
    expect(vi.getTimerCount()).toBe(0);
  });

  test('closing the picker on the same colour writes nothing', () => {
    const { view, writes } = mount(':root { --c: oklch(70% 0.4 150); }');
    press(swatches(view)[0]);
    const input = picker(view);
    pick(input, input.value, 'change');
    expect(writes).toHaveLength(0);
  });

  test('a pick never overwrites text that changed under the open picker', () => {
    const { view, writes } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    view.dispatch({ changes: { from: 14, to: 17, insert: '123' } });
    pick(picker(view), '#000000', 'change');
    expect(view.state.doc.toString()).toBe(':root { --c: #123; }');
    expect(writes).toHaveLength(1);
  });

  test('deleting the value under an open picker closes it, even when identical text survives elsewhere', () => {
    const { view, writes } = mount(':root{--c:#f00}:root{--c:#f00}');
    press(swatches(view)[0]);
    view.dispatch({ changes: { from: 0, to: 15 } });
    pick(picker(view), '#00ff00', 'change');
    expect(view.state.doc.toString()).toBe(':root{--c:#f00}');
    expect(writes).toHaveLength(1);
  });

  test('an edit before an open picker moves it with the value', () => {
    const { view } = mount(':root { --c: #f08; }');
    press(swatches(view)[0]);
    view.dispatch({ changes: { from: 0, insert: 'b, ' } });
    pick(picker(view), '#000000', 'change');
    expect(view.state.doc.toString()).toBe('b, :root { --c: #000; }');
  });

  test('a token\'s swatch moves the caret to where the token is defined', () => {
    const doc = ':root { --accent: #ff0088; }\na { color: var(--accent); }';
    const { view, writes } = mount(doc);
    press(swatches(view)[1]);
    expect(view.state.selection.main.head).toBe(doc.indexOf(' #ff0088'));
    expect(writes).toHaveLength(0);
    expect(view.dom.querySelector('input.cm-moss-colour-input')).toBeNull();
  });

  test('the keyboard command opens the picker on the colour at the caret of a token\'s line, and declines elsewhere', () => {
    const doc = ':root { --c: #f08; }\na { display: block; }';
    const { view } = mount(doc, {}, doc.indexOf('#f08') + 2);
    expect(openStyleAid(view)).toBe(true);
    expect(picker(view).value).toBe('#ff0088');
    view.dispatch({ selection: { anchor: doc.indexOf('block') } });
    expect(openStyleAid(view)).toBe(false);
  });
});
