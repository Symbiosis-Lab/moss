import { afterEach, describe, expect, test, vi } from 'vitest';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { history, undo } from '@codemirror/commands';
import { currentCompletions, startCompletion } from '@codemirror/autocomplete';
import { shortcodeBlockExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { fenceInsertExtension, chooseFence } from '../cm/fence-insert';
import { committedText, pendingOf } from '../cm/pending-insert';
import { wikilinkCompleteExtension } from '../cm-wikilink-complete';

const views: EditorView[] = [];
afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ''; });

/** `|` in `doc` marks the caret. */
function mount(marked: string) {
  const anchor = marked.indexOf('|');
  const doc = marked.replace('|', '');
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  const view = new EditorView({
    state: EditorState.create({
      doc, selection: { anchor },
      extensions: [
        markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension(), history(),
        fenceInsertExtension,
        wikilinkCompleteExtension({ complete: () => Promise.reject(new Error('unused')), getCurrentPath: () => null }),
      ],
    }),
    parent,
  });
  views.push(view);
  return view;
}

function typeKey(view: EditorView, ch: string): boolean {
  const { from, to } = view.state.selection.main;
  const handled = view.state.facet(EditorView.inputHandler).some((h) => h(view, from, to, ch, () => view.state.update({ changes: { from, to, insert: ch } })));
  if (!handled) view.dispatch({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
  return handled;
}
const typeWord = (view: EditorView, word: string) => { for (const ch of word) typeKey(view, ch); };
const key = (view: EditorView, name: string) => runScopeHandlers(view, new KeyboardEvent('keydown', { key: name }), 'editor');
const wait = () => new Promise((r) => setTimeout(r, 30));
const labels = (view: EditorView) => currentCompletions(view.state).map((c) => c.label);

describe('typing ::: at the start of a line', () => {
  test('is pending, and the file never sees it', () => {
    const view = mount('a\n\n::|\nb');
    expect(typeKey(view, ':')).toBe(true);
    expect(pendingOf(view.state)).toMatchObject({ kind: 'fence' });
    expect(committedText(view.state)).toBe('a\n\n\nb');
  });

  test.each([
    ['after text', 'a ::|'],
    ['in a code fence', '```\n::|\n```'],
    ['in front matter', '---\n::|\n---\n'],
    ['inside an open block, where it closes the block', ':::grid\nx\n::|'],
    ['inside a block whose name the build reads but \\w does not', ':::图\nx\n::|'],
    ['before a name, which is an existing fence being completed', '::|grid'],
  ])('stays text %s', (_n, doc) => {
    const view = mount(doc);
    expect(typeKey(view, ':')).toBe(false);
    expect(pendingOf(view.state)).toBeNull();
  });

  test('stays text when pasted', () => {
    const view = mount('::|');
    view.dispatch({ changes: { from: 2, insert: ':' }, userEvent: 'input.paste' });
    expect(pendingOf(view.state)).toBeNull();
  });

  test('opens again after a closed block', () => {
    const view = mount(':::grid\nx\n:::\n::|');
    expect(typeKey(view, ':')).toBe(true);
    expect(pendingOf(view.state)?.kind).toBe('fence');
  });
});

describe('choosing a block name', () => {
  test('writes the pair in one undo step with the caret inside', () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'gri');
    expect(chooseFence(view, 'grid')).toBe(true);
    expect(view.state.doc.toString()).toBe(':::grid\n\n:::');
    expect(view.state.selection.main.head).toBe(':::grid\n'.length);
    expect(pendingOf(view.state)).toBeNull();
    undo(view);
    expect(view.state.doc.toString()).toBe('');
  });

  test('writes an empty pair ahead of the text that was on the line', () => {
    const view = mount('::| hello\nworld');
    typeKey(view, ':'); typeWord(view, 'grid');
    chooseFence(view, 'grid');
    expect(view.state.doc.toString()).toBe(':::grid\n\n:::\n hello\nworld');
  });

  test('a longer colon run opens and closes with the same run', () => {
    const view = mount('::|');
    typeKey(view, ':'); typeKey(view, ':'); typeWord(view, 'grid');
    chooseFence(view, 'grid');
    expect(view.state.doc.toString()).toBe('::::grid\n\n::::');
  });

  test('re-completing the name of a block that has its closer keeps the body', () => {
    const view = mount('::|\nbody\n:::');
    typeKey(view, ':'); typeWord(view, 'grid');
    chooseFence(view, 'grid');
    expect(view.state.doc.toString()).toBe(':::grid\nbody\n:::');
  });
});

describe('Enter', () => {
  test(':::grid 2 writes the pair with the settings', () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'grid 2');
    expect(key(view, 'Enter')).toBe(true);
    expect(view.state.doc.toString()).toBe(':::grid 2\n\n:::');
  });

  test('a name no block has writes nothing, stays pending, and says so', async () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'zzz');
    startCompletion(view); await wait();
    await vi.waitFor(() => expect(labels(view)).toEqual(['No block named “zzz”']));
    expect(key(view, 'Enter')).toBe(true);
    expect(pendingOf(view.state)?.kind).toBe('fence');
    expect(committedText(view.state)).toBe('');
    expect(view.state.doc.toString()).toBe(':::zzz');
  });

  test('Enter as soon as the list shows writes the pair, not a newline', async () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'grid');
    startCompletion(view);
    await vi.waitFor(() => expect(labels(view)).toContain('grid'), { interval: 5 });
    expect(key(view, 'Enter')).toBe(true);
    expect(view.state.doc.toString()).toBe(':::grid\n\n:::');
  });

  test('the row appears for a fence only, not for a typed word after ordinary :::', async () => {
    const view = mount(':::zzz|');
    startCompletion(view); await wait();
    expect(labels(view)).toEqual([]);
  });

  test('a bare ::: stays as text and the newline goes through', () => {
    const view = mount('::|');
    typeKey(view, ':');
    expect(key(view, 'Enter')).toBe(false);
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.doc.toString()).toBe(':::');
  });
});

describe('leaving without a choice', () => {
  test('Escape drops the colons and keeps the words', () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'gri');
    expect(key(view, 'Escape')).toBe(true);
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.doc.toString()).toBe('gri');
  });

  test('Escape on a bare ::: leaves nothing', () => {
    const view = mount('::|');
    typeKey(view, ':');
    key(view, 'Escape');
    expect(view.state.doc.toString()).toBe('');
  });

  test('a key that cannot belong to a name leaves, keeping the words and the key', () => {
    const view = mount('::|');
    typeKey(view, ':'); typeWord(view, 'gri');
    typeKey(view, '.');
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.doc.toString()).toBe('gri.');
  });
});

describe('a setting added to a fence', () => {
  test('is pending from its first letter and kept as text when left', () => {
    const view = mount(':::grid |\n\n:::');
    expect(typeKey(view, 'c')).toBe(true);
    expect(pendingOf(view.state)?.kind).toBe('setting');
    expect(committedText(view.state)).toBe(':::grid\n\n:::');
    key(view, 'Escape');
    expect(view.state.doc.toString()).toBe(':::grid c\n\n:::');
  });

  test('does not start in the middle of a line', () => {
    const view = mount(':::grid x|y');
    expect(typeKey(view, 'c')).toBe(false);
    expect(pendingOf(view.state)).toBeNull();
  });
});
