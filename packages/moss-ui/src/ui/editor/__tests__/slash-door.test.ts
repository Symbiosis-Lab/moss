import { afterEach, describe, expect, test, vi } from 'vitest';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { history } from '@codemirror/commands';
import { shortcodeBlockExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { insertPlusExtension } from '../cm/insert-plus';
import { slashMenuExtension, slashMenuField } from '../cm-slash-menu';
import { committedText, pendingOf } from '../cm/pending-insert';
import { CmEditor } from '../cm-editor';

const views: EditorView[] = [];
afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ''; });

function mount(doc: string, anchor = doc.length) {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  // The first parse stops at 3000 characters or 20 ms: with the clock held, always at the characters.
  const clock = vi.spyOn(Date, 'now').mockReturnValue(0);
  const view = new EditorView({
    state: EditorState.create({
      doc, selection: { anchor },
      extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension(), slashMenuExtension(), insertPlusExtension(), history()],
    }),
    parent,
  });
  clock.mockRestore();
  views.push(view);
  return view;
}

/** A typed character, as the editor's input path delivers it: the input handlers first, the plain insert when none takes it. */
function typeKey(view: EditorView, ch: string): boolean {
  const { from, to } = view.state.selection.main;
  const handled = view.state.facet(EditorView.inputHandler).some((h) => h(view, from, to, ch, () => view.state.update({ changes: { from, to, insert: ch } })));
  if (!handled) view.dispatch({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
  return handled;
}
const typeWord = (view: EditorView, word: string) => { for (const ch of word) typeKey(view, ch); };
const key = (view: EditorView, name: string, mod = false) => runScopeHandlers(view, new KeyboardEvent('keydown', { key: name, ctrlKey: mod }), 'editor');
const press = (view: EditorView) => view.contentDOM.querySelector('.cm-plus')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
const shortcut = (view: EditorView) => key(view, 'j', true);
const settle = async () => { await Promise.resolve(); await Promise.resolve(); };
const menuOpen = (view: EditorView) => view.state.field(slashMenuField).active;
const composing = (view: EditorView, on: boolean) => { (view as unknown as { inputState: { composing: number } }).inputState.composing = on ? 1 : -1; };

describe('a typed / on an empty line', () => {
  test('opens the menu as a pending / that the file never sees', () => {
    const view = mount('a\n\nb', 2);
    expect(typeKey(view, '/')).toBe(true);
    expect(view.state.doc.toString()).toBe('a\n/\nb');
    expect(pendingOf(view.state)).toMatchObject({ kind: 'slash', typed: true, lead: '', open: '/' });
    expect(committedText(view.state)).toBe('a\n\nb');
    expect(menuOpen(view)).toBe(true);
    expect(view.state.selection.main.head).toBe(3);
  });

  test.each([
    ['the end of a text line', 'text', 4],
    ['the start of a text line', 'text', 0],
    ['after "> "', '> ', 2],
    ['after "- "', '- ', 2],
    ['a selection', '\n', 0],
  ])('does not open at %s', (_name, doc, anchor) => {
    const view = mount(doc, anchor);
    if (_name === 'a selection') view.dispatch({ selection: { anchor: 0, head: 1 } });
    expect(typeKey(view, '/')).toBe(false);
    expect(pendingOf(view.state)).toBeNull();
    expect(menuOpen(view)).toBe(false);
  });

  test('does not open in front matter or in a code fence', () => {
    const matter = mount('---\ntitle: x\n\n---\n\nbody', 14);
    expect(typeKey(matter, '/')).toBe(false);
    expect(pendingOf(matter.state)).toBeNull();
    const code = mount('```\n\n```\n', 4);
    expect(typeKey(code, '/')).toBe(false);
    expect(pendingOf(code.state)).toBeNull();
  });

  test('opens on an empty line below front matter and below a code fence', () => {
    const view = mount('---\ntitle: x\n---\n\nbody', 17);
    expect(typeKey(view, '/')).toBe(true);
    const after = mount('```\ncode\n```\n\nx', 13);
    expect(typeKey(after, '/')).toBe(true);
  });

  test('opens between two rules that open the body of a page whose front matter parsed', () => {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const at = (frontmatter: Record<string, unknown>) => {
      const editor = new CmEditor({ content: '---\n\n---\n', container, onChange: () => {}, insertBar: {} as never, getFrontmatter: () => frontmatter });
      const view = editor.getView();
      view.dispatch({ selection: { anchor: 4 } });
      const opened = typeKey(view, '/');
      editor.destroy();
      return opened;
    };
    expect(at({ title: 'x' })).toBe(true);
    expect(at({})).toBe(false);
  });

  test('does not open while an input method composes, nor from pasted text', () => {
    const view = mount('');
    composing(view, true);
    expect(typeKey(view, '/')).toBe(false);
    composing(view, false);
    view.dispatch({ changes: { from: 0, insert: '/' }, selection: { anchor: 1 }, userEvent: 'input.paste' });
    expect(pendingOf(view.state)).toBeNull();
    expect(menuOpen(view)).toBe(false);
  });
});

describe('the + and the insert shortcut put the same pending /', () => {
  test('on an empty line: a / the person did not type, caret after it, nothing in the file', () => {
    const view = mount('a\n\nb', 2);
    press(view);
    expect(view.state.doc.toString()).toBe('a\n/\nb');
    expect(pendingOf(view.state)).toMatchObject({ kind: 'slash', typed: false, lead: '', open: '/' });
    expect(view.state.selection.main.head).toBe(3);
    expect(committedText(view.state)).toBe('a\n\nb');
    expect(menuOpen(view)).toBe(true);
    const shortcutView = mount('a\n\nb', 2);
    shortcut(shortcutView);
    expect(shortcutView.state.doc.toString()).toBe(view.state.doc.toString());
    expect(pendingOf(shortcutView.state)).toMatchObject({ kind: 'slash', typed: false, lead: '' });
  });

  test('on a text line the shortcut puts it on a new line below, the newline held apart from the /', () => {
    const view = mount('hello');
    shortcut(view);
    expect(view.state.doc.toString()).toBe('hello\n/');
    expect(pendingOf(view.state)).toMatchObject({ typed: false, lead: '\n', open: '\n/' });
    expect(committedText(view.state)).toBe('hello');
  });

  test('opens nothing in code or front matter', () => {
    const code = mount('```\n\n```\n', 4);
    shortcut(code);
    expect(pendingOf(code.state)).toBeNull();
    expect(menuOpen(code)).toBe(false);
    const matter = mount('---\ntitle: x\n---\n', 4);
    shortcut(matter);
    expect(pendingOf(matter.state)).toBeNull();
  });
});

describe('what leaving keeps: a row chosen, words left, nothing left', () => {
  const open = {
    typed: (doc: string) => { const v = mount(doc); typeKey(v, '/'); return v; },
    pressed: (doc: string) => { const v = mount(doc); shortcut(v); return v; },
  };

  test('a row chosen: the whole /query goes and a new line\'s newline stays', async () => {
    for (const [how, doc, expected] of [['typed', '', '## '], ['pressed', 'hello', 'hello\n## ']] as const) {
      const view = open[how](doc);
      typeWord(view, 'h2');
      await settle();
      expect(key(view, 'Enter')).toBe(true);
      expect(view.state.doc.toString()).toBe(expected);
    }
  });

  test('words left: the / stays with them, whoever wrote it', () => {
    for (const how of ['typed', 'pressed'] as const) {
      const view = open[how]('');
      typeWord(view, 'pic');
      key(view, 'Escape');
      expect(view.state.doc.toString()).toBe('/pic');
      expect(committedText(view.state)).toBe('/pic');
    }
    const below = open.pressed('hello');
    typeWord(below, 'pic');
    key(below, 'Escape');
    expect(below.state.doc.toString()).toBe('hello\n/pic');
  });

  test('nothing typed: a / the person typed stays, one a press wrote goes with its newline', () => {
    const typed = open.typed('');
    key(typed, 'Escape');
    expect(typed.state.doc.toString()).toBe('/');
    expect(committedText(typed.state)).toBe('/');
    const pressed = open.pressed('');
    key(pressed, 'Escape');
    expect(pressed.state.doc.toString()).toBe('');
    const below = open.pressed('hello');
    key(below, 'Escape');
    expect(below.state.doc.toString()).toBe('hello');
  });

  test('the caret leaving and a click away end it by the same three answers', async () => {
    const view = mount('a\n\nb', 2);
    press(view);
    view.dispatch({ selection: { anchor: 0 } });
    await settle();
    expect(view.state.doc.toString()).toBe('a\n\nb');
    const typed = mount('a\n\nb', 2);
    typeKey(typed, '/');
    typed.dispatch({ selection: { anchor: 0 } });
    await settle();
    expect(typed.state.doc.toString()).toBe('a\n/\nb');
  });

  test('Backspace on a bare / ends the insert and removes the slash, typed or pressed', async () => {
    for (const how of ['typed', 'pressed'] as const) {
      const view = open[how]('hello\n');
      key(view, 'Backspace');
      expect(view.state.doc.toString(), how).toBe('hello\n');
      expect(pendingOf(view.state)).toBeNull();
      await settle();
      expect(menuOpen(view)).toBe(false);
    }
    const below = open.pressed('hello');
    key(below, 'Backspace');
    expect(below.state.doc.toString()).toBe('hello');
  });
});

describe('no row matches', () => {
  test('the text stays, / included, and the menu closes: /usr/bin', async () => {
    const view = mount('');
    typeKey(view, '/');
    for (const ch of 'zq/bin') { typeKey(view, ch); await settle(); }
    expect(view.state.doc.toString()).toBe('/zq/bin');
    expect(committedText(view.state)).toBe('/zq/bin');
    expect(pendingOf(view.state)).toBeNull();
    expect(menuOpen(view)).toBe(false);
  });

  test('Backspace afterwards does not reopen the menu', async () => {
    const view = mount('');
    typeKey(view, '/');
    typeWord(view, 'zq');
    await settle();
    view.dispatch({ changes: { from: 2, to: 3 }, userEvent: 'delete.backward' });
    view.dispatch({ changes: { from: 1, to: 2 }, userEvent: 'delete.backward' });
    await settle();
    expect(view.state.doc.toString()).toBe('/');
    expect(pendingOf(view.state)).toBeNull();
    expect(menuOpen(view)).toBe(false);
  });
});

describe('composition inside the pending range', () => {
  test('the range stays open while composing and ends on the next update with the text kept', async () => {
    const view = mount('');
    typeKey(view, '/');
    composing(view, true);
    view.dispatch({ changes: { from: 1, insert: '你好' }, selection: { anchor: 3 }, userEvent: 'input.type' });
    await settle();
    expect(pendingOf(view.state)).not.toBeNull();
    composing(view, false);
    view.dispatch({ selection: { anchor: 2 } });
    await settle();
    expect(pendingOf(view.state)).toBeNull();
    expect(committedText(view.state)).toBe('/你好');
  });
});

describe('closing the page or quitting', () => {
  test('cancels the pending insert first, so its words are saved as text', () => {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const editor = new CmEditor({ content: 'Intro\n', container, onChange: () => {} });
    const view = editor.getView();
    view.dispatch({ selection: { anchor: 6 } });
    typeKey(view, '/');
    typeWord(view, 'pic');
    expect(editor.getContent()).toBe('Intro\n');
    editor.cancelPendingInsert();
    expect(editor.getContent()).toBe('Intro\n/pic');
    expect(pendingOf(view.state)).toBeNull();
    expect(menuOpen(view)).toBe(false);
    editor.destroy();
  });
});
