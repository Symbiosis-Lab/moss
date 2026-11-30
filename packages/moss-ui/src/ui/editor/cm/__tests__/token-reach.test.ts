/**
 * Which token the caret's line sets in a stylesheet, and what the preview
 * needs to find its rule; and that the shell hears of it once per line.
 */
import { describe, expect, test } from 'vitest';
import { css } from '@codemirror/lang-css';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { inPageBus } from '../../../host';
import { TOKEN_REACH, type TokenAt } from '../../session/instrument-events';
import { tokenOnLine, tokenReachExtension } from '../token-reach';

const SHEET = [
  '/* tokens */',                              // 1
  ':root {',                                   // 2
  '  --ink: #224; /* text */',                 // 3
  '  color: var(--ink);',                      // 4
  '}',                                         // 5
  ':root[data-theme="dark"] {',                // 6
  '  --ink: #ccd;',                            // 7
  '}',                                         // 8
  '.card { & .title { --ink: red; } }',        // 9
  '@property --ink { syntax: "<color>"; }',    // 10
].join('\n');

const state = (doc = SHEET) => EditorState.create({ doc, extensions: [css()] });

describe('the token on a line', () => {
  test('names the token, its rule as written, and how many rules before it set it', () => {
    expect(tokenOnLine(state(), 3)).toEqual({ token: '--ink', selector: ':root', ordinal: 0 });
    expect(tokenOnLine(state(), 7)).toEqual({ token: '--ink', selector: ':root[data-theme="dark"]', ordinal: 1 });
    expect(tokenOnLine(state(), 9)).toEqual({ token: '--ink', selector: '& .title', ordinal: 2 });
  });

  test('is none on a line that uses a token, opens a rule, or is not a style rule', () => {
    for (const line of [1, 2, 4, 5, 10]) expect(tokenOnLine(state(), line), `line ${line}`).toBeNull();
  });
});

describe('telling the shell', () => {
  test('says each line once, and none when the caret leaves or the editor goes', () => {
    const bus = inPageBus();
    const heard: TokenAt[] = [];
    bus.on<TokenAt>(TOKEN_REACH, (at) => heard.push(at));
    const view = new EditorView({ state: EditorState.create({ doc: SHEET, extensions: [css(), tokenReachExtension(() => '.moss/theme/style.css', bus)] }) });
    const caretTo = (line: number) => view.dispatch({ selection: { anchor: view.state.doc.line(line).from + 2 } });
    caretTo(3);
    caretTo(3);
    caretTo(4);
    caretTo(7);
    view.destroy();
    expect(heard.map((at) => at.line)).toEqual([null, 3, null, 7, null]);
    expect(heard[1]).toEqual({ path: '.moss/theme/style.css', line: 3, token: '--ink', selector: ':root', ordinal: 0 });
  });
});
