import { afterEach, describe, expect, test } from 'vitest';
import { EditorState, type Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { css } from '@codemirror/lang-css';
import { openStyleAid, styleAid } from '../cm-colour.js';
import { tokenLineAt } from '../cm-token-widget.js';

Range.prototype.getBoundingClientRect ??= () => new DOMRect();
Range.prototype.getClientRects ??= () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;

const THEME = `:root {
  --ink: #1d2b24;
  --face-text: "Fieldwork Sans", system-ui, sans-serif;
  --face-display: 'Orchard Serif', Georgia, serif;
  --body-face: var(--face-text);
  --space-1: 0.25rem;
  --space-2: 0.5rem;
  --space-3: 1rem;
  --gap: var(--space-2);
  --space-inset: 1rem;
  --measure: 62ch;
}
`;

let view: EditorView | null = null;
/** Each scrub as the token it names, its value, and `written` for a write. */
let scrubs: (string | null)[][] = [];
let writes: Transaction[] = [];
afterEach(() => { view?.destroy(); view = null; scrubs = []; writes = []; });

/** An editor with its caret on the line of `token`. */
function at(token: string, doc = THEME, tokenTable?: Record<string, { name: string; value: string }[]>) {
  view = new EditorView({
    parent: document.body,
    state: EditorState.create({
      doc,
      selection: { anchor: doc.indexOf(token) + 2 },
      extensions: [css(), styleAid({ tokenTable, onScrub: (ed, s) => scrubs.push([tokenLineAt(ed.state, s.at)!.name, s.value, ...(s.written ? ['written'] : [])]) }), EditorView.updateListener.of((u) => writes.push(...u.transactions.filter((t) => t.docChanged)))],
    }),
  });
  return view;
}

const widgets = (v: EditorView) => Array.from(v.contentDOM.querySelectorAll<HTMLElement>('.cm-moss-token'));
const lines = (v: EditorView) => v.state.doc.toString().split('\n');

/** One instrument edit, after which every line but the one at `index` is as it was. */
function onlyLineChanged(before: string[], after: string[], index: number) {
  expect(writes.map((t) => t.isUserEvent('input.instrument'))).toEqual([true]);
  expect(after.length).toBe(before.length);
  expect(after.filter((_, i) => i !== index)).toEqual(before.filter((_, i) => i !== index));
  expect(after[index]).not.toBe(before[index]);
}

// Listed alphabetically, as the build lists a group: the scale's order is the sizes'.
const SPACE = { spacing: ['lg', 'md', 'sm', 'xs'].map((n) => ({ name: `moss-space-${n}`, value: `${{ xs: 0.5, sm: 1, md: 1.5, lg: 2 }[n as 'xs']}rem` })) };
const OVERRIDE = `:root {
  --moss-space-md: 1.5rem;
  --gutter: var(--moss-space-sm);
}
`;

describe('the token widget', () => {
  test('the host\'s space steps are offered where the file declares none, and a choice rewrites only that value', () => {
    const v = at('--gutter', OVERRIDE, SPACE);
    const before = lines(v);
    const range = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    expect([range.max, range.value]).toEqual(['3', '1']);
    range.value = '3';
    range.dispatchEvent(new Event('change'));
    onlyLineChanged(before, lines(v), 2);
    expect(lines(v)[2]).toBe('  --gutter: var(--moss-space-lg);');
  });

  test('a --moss-space step\'s own line is a free value, as a step of the file\'s own scale is', () => {
    expect(widgets(at('--moss-space-md', OVERRIDE, SPACE)).map((w) => w.dataset.kind)).toEqual(['value']);
  });

  test('without the host\'s steps the same lines are plain values', () => {
    expect(widgets(at('--gutter', OVERRIDE)).map((w) => w.dataset.kind)).toEqual(['value']);
  });

  test('shows under the caret\'s token line only, and under no other line', () => {
    const v = at('--gap');
    expect(widgets(v).map((w) => w.dataset.kind)).toEqual(['steps']);
    v.dispatch({ selection: { anchor: 0 } });
    expect(widgets(v)).toEqual([]);
    v.dispatch({ selection: { anchor: THEME.indexOf('--measure') } });
    expect(widgets(v).map((w) => w.dataset.kind)).toEqual(['value']);
  });

  test('a face writes its token in the line\'s own form, as one edit', () => {
    const v = at('--body-face');
    const before = lines(v);
    const faces = Array.from(v.contentDOM.querySelectorAll<HTMLButtonElement>('.cm-moss-token-face'));
    expect(faces.map((b) => [b.textContent, b.getAttribute('aria-pressed')])).toEqual([['Fieldwork Sans', 'true'], ['Orchard Serif', 'false']]);
    expect(faces[1].closest('[role="group"]')?.getAttribute('aria-label')).toBe('Face for --body-face');
    faces[1].click();
    onlyLineChanged(before, lines(v), 4);
    expect(lines(v)[4]).toBe('  --body-face: var(--face-display);');
    // The same buttons, now showing the new choice.
    expect(faces.map((b) => b.getAttribute('aria-pressed'))).toEqual(['false', 'true']);
  });

  test('a scrub over the steps is reported and not written; its release writes one step', () => {
    const v = at('--gap');
    const before = lines(v);
    const range = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    expect([range.value, range.max, range.getAttribute('aria-valuetext'), range.getAttribute('aria-label')]).toEqual(['1', '2', '2 · 0.5rem', 'Step for --gap']);
    range.value = '2';
    range.dispatchEvent(new Event('input'));
    expect(scrubs).toEqual([['--gap', 'var(--space-3)']]);
    expect(lines(v)).toEqual(before);
    range.dispatchEvent(new Event('change'));
    onlyLineChanged(before, lines(v), 8);
    expect(lines(v)[8]).toBe('  --gap: var(--space-3);');
    expect(scrubs[scrubs.length - 1]).toEqual(['--gap', 'var(--space-3)', 'written']);
    expect(v.contentDOM.querySelector('.cm-moss-token-steps')).toBe(range);
  });

  test('Escape during a scrub puts the line\'s own value back, and the rest of that drag writes nothing', () => {
    const v = at('--gap');
    const before = lines(v);
    const range = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    range.value = '2';
    range.dispatchEvent(new Event('input'));
    // From anywhere in the document: WebKit leaves the focus where it was when a slider is dragged.
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(scrubs).toEqual([['--gap', 'var(--space-3)'], ['--gap', null]]);
    expect(range.value).toBe('1');
    range.value = '0';
    range.dispatchEvent(new Event('input'));
    range.dispatchEvent(new Event('change'));
    expect([lines(v), writes.length, scrubs.length, range.value]).toEqual([before, 0, 2, '1']);
    // The next drag writes again.
    range.dispatchEvent(new Event('pointerdown'));
    range.value = '0';
    range.dispatchEvent(new Event('input'));
    range.dispatchEvent(new Event('change'));
    expect(lines(v)[8]).toBe('  --gap: var(--space-1);');
  });

  test('a scrub released where it started writes nothing and puts the line\'s own value back', () => {
    const v = at('--gap');
    const range = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    for (const step of ['2', '1']) { range.value = step; range.dispatchEvent(new Event('input')); }
    range.dispatchEvent(new Event('change'));
    expect([writes.length, scrubs]).toEqual([0, [['--gap', 'var(--space-3)'], ['--gap', 'var(--space-2)'], ['--gap', null]]]);
  });

  test('a value equal to a step snaps to the step\'s value, not a var()', () => {
    const v = at('--space-inset');
    const range = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    range.value = '0';
    range.dispatchEvent(new Event('change'));
    expect(lines(v)[9]).toBe('  --space-inset: 0.25rem;');
  });

  test('a plain value is written on change, and a value that would end the rule or comment out the lines after is refused', () => {
    const v = at('--measure');
    const before = lines(v);
    const field = v.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-value')!;
    expect([field.value, field.getAttribute('aria-label')]).toEqual(['62ch', 'Value of --measure']);
    for (const refused of ['40rem; color: red }', '40rem /* the lines after']) {
      field.value = refused;
      field.dispatchEvent(new Event('change'));
      expect([lines(v), field.value]).toEqual([before, '62ch']);
    }
    field.value = '58ch';
    field.dispatchEvent(new Event('change'));
    onlyLineChanged(before, lines(v), 10);
    expect(lines(v)[10]).toBe('  --measure: 58ch;');
  });

  test('a colour\'s widget is the aid\'s own swatch and picker, writing only that line', () => {
    const v = at('--ink');
    const before = lines(v);
    const swatch = v.contentDOM.querySelector<HTMLButtonElement>('.cm-moss-token-swatch')!;
    expect(swatch.getAttribute('aria-label')).toBe('Pick a colour');
    swatch.click();
    const input = v.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
    expect(input.value).toBe('#1d2b24');
    input.value = '#336699';
    input.dispatchEvent(new Event('input'));
    expect(scrubs).toEqual([['--ink', '#336699']]);
    input.dispatchEvent(new Event('change'));
    onlyLineChanged(before, lines(v), 1);
    expect(lines(v)[1]).toBe('  --ink: #336699;');
    // The picker closing on the value it wrote says nothing more.
    input.dispatchEvent(new Event('change'));
    expect(scrubs).toEqual([['--ink', '#336699'], ['--ink', '#336699', 'written']]);
  });

  test('a pick that ends on the colour it started from writes nothing and puts the line\'s own value back', () => {
    const v = at('--ink');
    v.contentDOM.querySelector<HTMLButtonElement>('.cm-moss-token-swatch')!.click();
    const input = v.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
    for (const hex of ['#336699', '#1d2b24']) { input.value = hex; input.dispatchEvent(new Event('input')); }
    input.dispatchEvent(new Event('change'));
    expect([writes.length, scrubs[scrubs.length - 1]]).toEqual([0, ['--ink', null]]);
  });

  test('a pick is reported as a token\'s value only when the colour is that whole value', () => {
    const v = at('--shadow', ':root {\n  --shadow: 0 0 4px #112233;\n  --ink: #1d2b24;\n}\n');
    for (const [swatch, hex] of [[0, '#445566'], [1, '#336699']] as const) {
      v.contentDOM.querySelectorAll('.cm-moss-swatch')[swatch].dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
      const input = v.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
      input.value = hex;
      input.dispatchEvent(new Event('input'));
    }
    expect(scrubs).toEqual([['--ink', '#336699']]);
  });

  test('the command at the caret moves into the widget, and Escape back to the text', () => {
    const v = at('--body-face');
    expect(openStyleAid(v)).toBe(true);
    expect(document.activeElement?.textContent).toBe('Fieldwork Sans');
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(v.hasFocus).toBe(true);
    v.dispatch({ selection: { anchor: 0 } });
    expect(openStyleAid(v)).toBe(false);
  });
});

const PALETTE = { color: [{ name: 'moss-color-accent', value: '#2d5a2d' }, { name: 'moss-color-bg', value: '#faf8f5' }] };
const RULE = 'a {\n  color: #336699;\n  border: 1px solid var(--moss-color-bg);\n}\n:root { --ink: #1d2b24; }\n';

describe('the palette under a colour value on a rule line', () => {
  const chips = (v: EditorView) => Array.from(v.contentDOM.querySelectorAll<HTMLButtonElement>('.cm-moss-token-chip'));

  test('leads with the table\'s colours and the file\'s own, and a choice writes var() as one edit', () => {
    const v = at('#336699', RULE, PALETTE);
    const before = lines(v);
    expect(widgets(v).map((w) => w.dataset.kind)).toEqual(['palette']);
    expect(chips(v).map((c) => c.title)).toEqual(['--moss-color-accent', '--moss-color-bg', '--ink']);
    chips(v)[0].click();
    onlyLineChanged(before, lines(v), 1);
    expect(lines(v)[1]).toBe('  color: var(--moss-color-accent);');
    expect(chips(v).map((c) => c.getAttribute('aria-pressed'))).toEqual(['true', 'false', 'false']);
  });

  test('a var() value shows the token it names as chosen', () => {
    expect(chips(at('var(--moss-color-bg)', RULE, PALETTE)).map((c) => c.getAttribute('aria-pressed'))).toEqual(['false', 'true', 'false']);
  });

  test('a caret move without an edit reads the palette once, not again per move', () => {
    let reads = 0;
    const table = { get color() { reads++; return PALETTE.color; } };
    const v = at('#336699', RULE, table);
    for (const token of ['var(--moss-color-bg)', '#336699', 'var(--moss-color-bg)']) v.dispatch({ selection: { anchor: RULE.indexOf(token) + 2 } });
    expect(widgets(v).map((w) => w.dataset.kind)).toEqual(['palette']);
    // One read sets up the resolver, one builds the palette.
    expect(reads).toBe(2);
    v.dispatch({ changes: { from: 0, insert: ' ' } });
    expect(reads).toBe(3);
  });

  test('a token\'s own line keeps the picker, and a line without a colour has no palette', () => {
    expect(widgets(at('--ink', RULE, PALETTE)).map((w) => w.dataset.kind)).toEqual(['colour']);
    expect(widgets(at('a {', RULE, PALETTE))).toEqual([]);
  });

  test('the swatch on a literal opens the palette, not the picker', () => {
    const v = at('a {', RULE, PALETTE);
    v.contentDOM.querySelectorAll('.cm-moss-swatch')[0].dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    expect([widgets(v).map((w) => w.dataset.kind), v.dom.querySelector('input.cm-moss-colour-input')]).toEqual([['palette'], null]);
  });

  test('the swatch on a token\'s own line still opens the picker', () => {
    const v = at('--ink', RULE, PALETTE);
    v.contentDOM.querySelectorAll('.cm-moss-swatch')[2].dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    expect(v.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')?.value).toBe('#1d2b24');
  });
});

describe('revealing the widget', () => {
  const scrollMargin = (v: EditorView, anchor: number) => {
    const tr = v.state.update({ selection: { anchor } });
    return tr.effects.map((e) => (e.value as { yMargin?: number }).yMargin).filter((m) => m !== undefined);
  };

  test('a widget under the last line of the file scrolls in with room for its height', () => {
    const doc = 'a { color: red; }\n:root { --gap: 0.5rem; }';
    const v = at('--gap', doc);
    v.dispatch({ selection: { anchor: 0 } });
    expect(scrollMargin(v, doc.indexOf('--gap') + 2)[0]).toBeGreaterThanOrEqual(40);
  });

  test('a widget above further lines keeps the default margin', () => {
    const doc = ':root { --gap: 0.5rem; }\na { color: red; }';
    const v = at('--gap', doc);
    v.dispatch({ selection: { anchor: doc.length } });
    expect(scrollMargin(v, doc.indexOf('--gap') + 2)[0]).toBe(5);
  });
});
