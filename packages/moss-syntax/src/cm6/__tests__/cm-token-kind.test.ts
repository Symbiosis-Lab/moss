import { describe, expect, test } from 'vitest';
import { readFileSync } from 'node:fs';
import { EditorState } from '@codemirror/state';
import { ensureSyntaxTree } from '@codemirror/language';
import { css } from '@codemirror/lang-css';
import { definitions, tokenLineAt } from '../cm-token-widget.js';
import { colourPalette, tokenKinds, type TokenKind } from '../../style-tokens.js';

function theme(doc: string) {
  const start = EditorState.create({ doc, extensions: [css()] });
  // A truncated tree would under-read a long theme without saying so; an empty transaction makes the full parse the state's tree.
  expect(ensureSyntaxTree(start, start.doc.length, 10_000)).not.toBeNull();
  const state = start.update({}).state;
  const defs = definitions(state);
  return { state, defs, kind: tokenKinds(defs) };
}

const shape = (k: TokenKind) => (k.kind === 'font' || k.kind === 'steps' ? { kind: k.kind, byVar: k.byVar, choices: k.choices.map((c) => c.name) } : { kind: k.kind });

const GARDEN = `:root {
  --ink: #1d2b24;
  --paper: oklch(0.98 0.01 100);
  --link: var(--ink);
  --face-text: "Fieldwork Sans", system-ui, sans-serif;
  --face-display: 'Orchard Serif', Georgia, serif;
  --face-code: ui-monospace, monospace;
  --body-face: var(--face-text);
  --space-1: 0.25rem;
  --space-2: 0.5rem;
  --space-3: 1rem;
  --space-4: 2rem;
  --gap: var(--space-2);
  --space-inset: 1rem;
  --measure: 62ch;
  --weight-body: 320;
  --ease: cubic-bezier(0.2, 0, 0, 1);
  --tint: currentColor;
}
@media (prefers-color-scheme: dark) {
  :root { --ink: #e8efe9; --face-text: Georgia, serif; }
}
`;

describe('token kinds in an invented theme', () => {
  const { kind } = theme(GARDEN);

  test('a colour, written out or through a var(), is a colour', () => {
    expect(['--ink', '--paper', '--link'].map((n) => kind(n).kind)).toEqual(['colour', 'colour', 'colour']);
  });

  test('a font stack offers every face the file declares, once each, in the form its line uses', () => {
    const faces = ['--face-text', '--face-display', '--face-code'];
    expect(shape(kind('--body-face'))).toEqual({ kind: 'font', byVar: true, choices: faces });
    expect(shape(kind('--face-display'))).toEqual({ kind: 'font', byVar: false, choices: faces });
    const k = kind('--face-display');
    expect(k.kind === 'font' && k.choices.map((c) => c.label)).toEqual(['Fieldwork Sans', 'Orchard Serif', 'ui-monospace']);
  });

  test('a var() to a step offers its scale; a value equal to a step, in a token named into that scale, offers it too, as values', () => {
    const scale = ['--space-1', '--space-2', '--space-3', '--space-4'];
    expect(shape(kind('--gap'))).toEqual({ kind: 'steps', byVar: true, choices: scale });
    expect(shape(kind('--space-inset'))).toEqual({ kind: 'steps', byVar: false, choices: scale });
  });

  test('a step itself, and anything with no choices in the file, is a plain value', () => {
    expect(['--space-3', '--measure', '--weight-body', '--ease', '--tint', '--missing'].map((n) => kind(n).kind))
      .toEqual(['value', 'value', 'value', 'value', 'value', 'value']);
  });
});

test('a fluid type scale with a negative step, and headings that name its steps', () => {
  const { kind } = theme(`:root {
  --step--1: clamp(0.83rem, 0.8rem + 0.2vw, 0.94rem);
  --step-0: clamp(1rem, 0.95rem + 0.25vw, 1.13rem);
  --step-1: clamp(1.2rem, 1.1rem + 0.5vw, 1.41rem);
  --step-2: clamp(1.44rem, 1.3rem + 0.7vw, 1.76rem);
  --title: var(--step-2);
  --gray-1: #f4f4f4;
  --gray-2: #e0e0e0;
  --rule: var(--gray-2);
}`);
  expect(shape(kind('--title'))).toEqual({ kind: 'steps', byVar: true, choices: ['--step--1', '--step-0', '--step-1', '--step-2'] });
  const title = kind('--title');
  expect(title.kind === 'steps' && title.choices.map((c) => c.label)).toEqual(['-1', '0', '1', '2']);
  // A palette named in steps is colours, not a size scale.
  expect(kind('--rule').kind).toBe('colour');
});

test('a value equal to a step offers only the scale the token is named into, the closest one', () => {
  const { kind } = theme(`:root {
  --text-sm: .875rem;
  --text-base: 1rem;
  --text-lg: 1.25rem;
  --space-1: .5rem;
  --space-2: 1rem;
  --space-3: 2rem;
  --space-inline-1: 1rem;
  --space-inline-2: 2rem;
  --gutter: 1rem;
  --space-gutter: 1rem;
  --space-inline-gap: 1rem;
}`);
  expect(kind('--gutter').kind).toBe('value');
  expect(shape(kind('--space-gutter'))).toEqual({ kind: 'steps', byVar: false, choices: ['--space-1', '--space-2', '--space-3'] });
  expect(shape(kind('--space-inline-gap'))).toEqual({ kind: 'steps', byVar: false, choices: ['--space-inline-1', '--space-inline-2'] });
});

test('a theme with one face and no scale has nothing to choose among', () => {
  const { kind } = theme(':root {\n  --face: "Ledger", serif;\n  --pad: var(--space-md);\n  --space-md: 1rem;\n}\n');
  expect([kind('--face').kind, kind('--pad').kind]).toEqual(['value', 'value']);
});

describe("moss's own stylesheet", () => {
  const { state, kind } = theme(readFileSync(new URL('../../../../../crates/moss-build/src/assets/css/site.css', import.meta.url), 'utf8'));

  test('its colours, its two faces and its plain values', () => {
    expect(kind('--moss-place-water').kind).toBe('colour');
    expect(shape(kind('--moss-font-body'))).toEqual({ kind: 'font', byVar: true, choices: ['--moss-font-body-han', '--moss-font-heading-han'] });
    expect(['--moss-font-weight-body', '--moss-hero-wash-size', '--moss-mark-fade', '--moss-mark-paint', '--moss-nav-group-gap'].map((n) => kind(n).kind))
      .toEqual(['value', 'value', 'value', 'value', 'value']);
  });

  test('a var() to a step the file does not define gets no steps', () => {
    expect(kind('--moss-footer-end').kind).toBe('value');
  });

  test('a declaration over several lines is one token line, from any of its lines', () => {
    const at = state.doc.toString().indexOf('--moss-font-body-han:');
    const second = state.doc.lineAt(at).to + 3;
    const line = tokenLineAt(state, second);
    expect(line?.name).toBe('--moss-font-body-han');
    expect(state.sliceDoc(line!.from, line!.to)).toMatch(/^-apple-system,[^;]*sans-serif$/);
  });
});

test('`!important` is not part of the value a token is matched or edited by', () => {
  const doc = ':root {\n  --space-1: 0.5rem;\n  --space-2: 1rem !important;\n  --space-inset: 1rem !important;\n}\n';
  const { state, kind } = theme(doc);
  expect(shape(kind('--space-inset'))).toEqual({ kind: 'steps', byVar: false, choices: ['--space-1', '--space-2'] });
  const line = tokenLineAt(state, doc.indexOf('--space-inset'))!;
  expect(state.sliceDoc(line.from, line.to)).toBe('1rem');
});

describe('the palette view of the token table', () => {
  const TABLE = { color: [{ name: 'moss-color-accent', value: '#2d5a2d' }, { name: 'moss-color-bg', value: '#faf8f5' }, { name: 'moss-color-hover', value: 'color-mix(in oklch, red 85%, black)' }, { name: 'moss-border-light', value: '#e6e2db' }], spacing: [{ name: 'moss-space-sm', value: '1rem' }] };
  const palette = (doc: string) => colourPalette(theme(doc).defs, TABLE).map((c) => [c.name, c.value, c.css]);

  test('a value is the file\'s own definition, else the table default; only --moss-color tokens that are colours are offered', () => {
    expect(palette(':root { --moss-color-accent: #ff0000; }')).toEqual([
      ['--moss-color-accent', '#ff0000', '#ff0000'],
      ['--moss-color-bg', '#faf8f5', '#faf8f5'],
    ]);
  });

  test('the names also include the file\'s own colour tokens, and a file token that is not a colour is left out', () => {
    expect(palette(':root { --ink: #1d2b24; --link: var(--ink); --gap: 1rem; }')).toEqual([
      ['--moss-color-accent', '#2d5a2d', '#2d5a2d'],
      ['--moss-color-bg', '#faf8f5', '#faf8f5'],
      ['--ink', '#1d2b24', '#1d2b24'],
      ['--link', 'var(--ink)', '#1d2b24'],
    ]);
  });

  test('a table token the file defines as a var() keeps that definition and resolves through the file', () => {
    expect(palette(':root { --moss-color-bg: var(--paper); --paper: #fff; }').find(([n]) => n === '--moss-color-bg')).toEqual(['--moss-color-bg', 'var(--paper)', '#fff']);
  });

  test('without a table the palette is the file\'s colours alone', () => {
    expect(colourPalette(theme(':root { --ink: #1d2b24; }').defs).map((c) => c.name)).toEqual(['--ink']);
  });
});
