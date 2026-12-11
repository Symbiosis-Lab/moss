import { describe, test, expect, vi, afterEach } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { minimalSetup } from 'codemirror';
import { undo, redo } from '@codemirror/commands';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import {
  beginPending, cancelPending, committedText, pendingCreateDestination, pendingCreateHook, pendingInsertExtension, pendingOf, pendingQuery,
} from '../cm/pending-insert';
import { applyCompletion, completionSource } from '../cm-completion';
import { wikilinkBracketCloseHandler, wikilinkCompleteExtension } from '../cm-wikilink-complete';
import { CmEditor } from '../cm-editor';
import { engine } from '../../engine';
import { ChangeSet } from '@codemirror/state';
import { CompletionContext } from '@codemirror/autocomplete';

const views: EditorView[] = [];
afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ''; });

function mount(doc: string, anchor = doc.length, extra: import('@codemirror/state').Extension[] = []) {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  const view = new EditorView({
    state: EditorState.create({
      doc, selection: { anchor },
      extensions: [minimalSetup, markdown({ extensions: MARKDOWN_EXTENSIONS }), pendingInsertExtension, wikilinkBracketCloseHandler(), ...extra],
    }),
    parent,
  });
  views.push(view);
  return view;
}
const typeInto = (view: EditorView, text: string) =>
  view.dispatch({ changes: { from: view.state.selection.main.head, insert: text }, selection: { anchor: view.state.selection.main.head + text.length }, userEvent: 'input.type' });
const pageRow = { insert: 'About/Teaching', kind: 'page' } as const;
const built = { phase: 'wikilink', embed: true, query: 'Te', from: 3, to: 5 } as never;

describe('pending insert', () => {
  test('is grey, holds the caret inside, and is absent from the committed text', () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    expect(view.state.doc.toString()).toBe('Intro\n![[]]');
    expect(view.state.selection.main.head).toBe(9);
    expect(view.contentDOM.querySelector('.cm-pending-insert')).not.toBeNull();
    typeInto(view, 'Te');
    expect(pendingQuery(view.state)).toBe('Te');
    expect(committedText(view.state)).toBe('Intro\n');
  });

  test('commit is one undo step that restores the line without the pending text', () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    typeInto(view, 'Te');
    applyCompletion(view, 9, 11, pageRow, built);
    expect(view.state.doc.toString()).toBe('Intro\n![[About/Teaching]]');
    expect(pendingOf(view.state)).toBeNull();
    undo(view);
    expect(view.state.doc.toString()).toBe('Intro\n');
    undo(view);
    expect(view.state.doc.toString()).toBe('Intro\n');
    redo(view);
    expect(view.state.doc.toString()).toBe('Intro\n![[About/Teaching]]');
  });

  test('cancel keeps typed words as plain text, and undo does not bring the syntax back', () => {
    const view = mount('Intro\n');
    typeInto(view, 'x');
    beginPending(view, 7, 7, '![[', ']]');
    typeInto(view, 'Te');
    cancelPending(view);
    expect(view.state.doc.toString()).toBe('Intro\nxTe');
    undo(view);
    expect(view.state.doc.toString()).not.toContain('[[');
    expect(view.state.doc.toString()).not.toContain('Te');
  });

  test('cancelled words are their own undo step, not joined to the typing before them', () => {
    const view = mount('Intro\n');
    typeInto(view, 'x');
    beginPending(view, 7, 7, '![[', ']]');
    typeInto(view, 'Te');
    cancelPending(view);
    undo(view);
    expect(view.state.doc.toString()).toBe('Intro\nx');
  });

  test('what is typed inside is not an undo step', () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    typeInto(view, 'Te');
    undo(view);
    expect(pendingQuery(view.state)).toBe('Te');
  });

  test('cancelling an empty insert leaves nothing', () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    cancelPending(view);
    expect(view.state.doc.toString()).toBe('Intro\n');
  });

  test('a key that cannot belong to a name ends it and types the key', () => {
    const view = mount('');
    beginPending(view, 0, 0, '![[', ']]');
    typeInto(view, 'ab');
    view.state.facet(EditorView.inputHandler).some((h) => h(view, 5, 5, '[', () => view.state.update({})));
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.doc.toString()).toBe('ab[');
  });

  test('typing ] at the end confirms what was typed', () => {
    const view = mount('');
    beginPending(view, 0, 0, '![[', ']]');
    typeInto(view, 'Missing');
    view.state.facet(EditorView.inputHandler).some((h) => h(view, 10, 10, ']', () => view.state.update({})));
    expect(view.state.doc.toString()).toBe('![[Missing]]');
    expect(pendingOf(view.state)).toBeNull();
  });

  test('moving the caret out cancels it', async () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    typeInto(view, 'Te');
    view.dispatch({ selection: { anchor: 2 } });
    await Promise.resolve();
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.doc.toString()).toBe('Intro\nTe');
  });

  test('input-method composition inside the range keeps it open and commits correctly', async () => {
    const view = mount('Intro\n');
    beginPending(view, 6, 6, '![[', ']]');
    view.contentDOM.dispatchEvent(new CompositionEvent('compositionstart'));
    // jsdom has no composition DOM mutation, which is what marks the view as composing.
    (view as unknown as { inputState: { composing: number } }).inputState.composing = 1;
    view.dispatch({ changes: { from: 9, insert: 'ni' }, selection: { anchor: 11 }, userEvent: 'input.type.compose' });
    view.dispatch({ changes: { from: 9, to: 11, insert: '你' }, selection: { anchor: 10 }, userEvent: 'input.type.compose' });
    view.dispatch({ selection: { anchor: 0 } });
    await Promise.resolve();
    expect(view.composing).toBe(true);
    expect(pendingOf(view.state)).not.toBeNull();
    view.dispatch({ selection: { anchor: 10 } });
    expect(committedText(view.state)).toBe('Intro\n');
    (view as unknown as { inputState: { composing: number } }).inputState.composing = -1;
    view.contentDOM.dispatchEvent(new CompositionEvent('compositionend'));
    applyCompletion(view, 9, 10, { insert: '你好', kind: 'page' }, built);
    expect(view.state.doc.toString()).toBe('Intro\n![[你好]]');
    undo(view);
    expect(view.state.doc.toString()).toBe('Intro\n');
  });

  test('autosave while pending reads the committed text only', () => {
    const onChange = vi.fn();
    const container = document.createElement('div');
    document.body.appendChild(container);
    const editor = new CmEditor({ content: 'Intro\n', container, onChange });
    const view = editor.getView();
    beginPending(view, 6, 6, '![[', ']]');
    onChange.mockClear();
    typeInto(view, 'Te');
    expect(editor.getContent()).toBe('Intro\n');
    expect(onChange).not.toHaveBeenCalled();
    applyCompletion(view, 9, 11, pageRow, built);
    expect(onChange).toHaveBeenCalled();
    expect(editor.getContent()).toBe('Intro\n![[About/Teaching]]');
    editor.destroy();
  });

  test('a hand-typed ![[Missing]] stays as typed', () => {
    const view = mount('![[Missing]]\n');
    expect(pendingOf(view.state)).toBeNull();
    expect(committedText(view.state)).toBe('![[Missing]]\n');
  });

  test('typing [[ by hand opens the same pending object', () => {
    const view = mount('');
    typeInto(view, '[');
    view.state.facet(EditorView.inputHandler).some((h) => h(view, 1, 1, '[', () => view.state.update({})));
    expect(view.state.doc.toString()).toBe('[[]]');
    expect(pendingOf(view.state)).toMatchObject({ from: 0, to: 4, open: '[[' });
    expect(view.state.selection.main.head).toBe(2);
  });

  test('the Create row is hidden without the host hook and calls it, leaving the insert open, with it', async () => {
    const hook = vi.fn();
    const opts = { complete: async () => [], getCurrentPath: () => 'a.md' } as never;
    const probe = async (extra: import('@codemirror/state').Extension[]) => {
      const view = mount('', 0, extra);
      beginPending(view, 0, 0, '![[', ']]');
      typeInto(view, 'About/Teaching');
      const res = await completionSource(opts)(new CompletionContext(view.state, view.state.selection.main.head, true));
      return { view, res };
    };
    expect((await probe([])).res).toBeNull();
    const { view, res } = await probe([pendingCreateHook.of(hook), pendingCreateDestination.of(async () => 'About')]);
    const rows = (res as unknown as { options: { label: string; apply: (v: EditorView) => void }[] }).options;
    expect(rows[0].label).toBe('Create page "Teaching" in About/');
    rows[0].apply(view);
    expect(hook).toHaveBeenCalledWith(view, { kind: 'page', target: 'About/Teaching' });
    expect(pendingOf(view.state)).not.toBeNull();
  });
});

describe('the Create row in a real editor', () => {
  type Create = (title: string, kind?: 'page' | 'folder') => Promise<string | null>;
  function editorWith(createPageForLink: Create, typed = 'About/Teaching', open = '[[', dir = 'About') {
    vi.spyOn(engine, 'pageDestination').mockResolvedValue({ status: 'ok', data: { dir, becomes_folder: false } });
    vi.spyOn(engine, 'editorResolveReferences').mockResolvedValue({ status: 'ok', data: [] });
    const container = document.createElement('div');
    document.body.appendChild(container);
    const opts = { complete: async () => [], getCurrentPath: () => 'About/About.md' } as never;
    const editor = new CmEditor({
      content: 'Intro\n', container, onChange: () => {}, wikilinkComplete: opts, createPageForLink,
      getFromFile: () => 'About/About.md', getProjectRoot: () => '/site',
    });
    beginPending(editor.getView(), 6, 6, open, ']]');
    typeInto(editor.getView(), typed);
    return { editor, opts };
  }
  type Row = { label: string; apply: (v: EditorView) => void };
  const rowsOf = async (view: EditorView, opts: never) => ((await completionSource(opts)(
    new CompletionContext(view.state, view.state.selection.main.head, true),
  )) as unknown as { options: Row[] } | null)?.options ?? [];
  afterEach(() => vi.restoreAllMocks());

  test('choosing it creates the page once and commits the link it returns, in one undo step', async () => {
    const create = vi.fn(async () => '[[Teaching]]');
    const { editor, opts } = editorWith(create);
    const view = editor.getView();
    const rows = await rowsOf(view, opts);
    expect(rows[0].label).toBe('Create page "Teaching" in About/');
    rows[0].apply(view);
    await vi.waitFor(() => expect(pendingOf(view.state)).toBeNull());
    expect(create).toHaveBeenCalledTimes(1);
    expect(create).toHaveBeenCalledWith('Teaching', 'page');
    expect(editor.getContent()).toBe('Intro\n[[Teaching]]');
    undo(view);
    expect(editor.getContent()).toBe('Intro\n');
    editor.destroy();
  });

  test('the Folder row creates the folder and commits its embed', async () => {
    const create = vi.fn(async () => '![[Teaching/]]');
    const { editor, opts } = editorWith(create, 'About/Teaching', '![[');
    const view = editor.getView();
    const row = (await rowsOf(view, opts)).find((r) => r.label === 'Create folder…')!;
    row.apply(view);
    await vi.waitFor(() => expect(pendingOf(view.state)).toBeNull());
    expect(create).toHaveBeenCalledWith('Teaching', 'folder');
    expect(editor.getContent()).toBe('Intro\n![[Teaching/]]');
    editor.destroy();
  });

  test('a folder other than the one the page goes in gets no Create row', async () => {
    const { editor, opts } = editorWith(async () => '[[Teaching]]', 'Other/Teaching');
    expect(await rowsOf(editor.getView(), opts)).toEqual([]);
    editor.destroy();
  });

  test('choosing again while the first create is in flight makes no second entry', async () => {
    let finish!: (r: string) => void;
    const create = vi.fn(() => new Promise<string>((resolve) => { finish = resolve; }));
    const { editor, opts } = editorWith(create);
    const view = editor.getView();
    const [row] = await rowsOf(view, opts);
    row.apply(view);
    row.apply(view);
    expect(create).toHaveBeenCalledTimes(1);
    finish('[[Teaching]]');
    await vi.waitFor(() => expect(pendingOf(view.state)).toBeNull());
    expect(editor.getContent()).toBe('Intro\n[[Teaching]]');
    editor.destroy();
  });

  test('another writer moving the insert while the create is in flight does not lose the link', async () => {
    let finish!: (r: string) => void;
    const { editor, opts } = editorWith(() => new Promise<string>((resolve) => { finish = resolve; }));
    const view = editor.getView();
    (await rowsOf(view, opts))[0].apply(view);
    editor.applyExternal(ChangeSet.of({ from: 0, to: 0, insert: 'Added above.\n' }, 'Intro\n'.length));
    finish('[[Teaching]]');
    await vi.waitFor(() => expect(pendingOf(view.state)).toBeNull());
    expect(editor.getContent()).toBe('Added above.\nIntro\n[[Teaching]]');
    editor.destroy();
  });

  test('leaving the page while the create is in flight still writes the link', async () => {
    // The Create row moves a page into its own folder; any load of a file in
    // that time ended the insert first, and the link it returned was dropped.
    let finish!: (r: string) => void;
    const { editor, opts } = editorWith(() => new Promise<string>((resolve) => { finish = resolve; }));
    const view = editor.getView();
    (await rowsOf(view, opts))[0].apply(view);
    const leaving = editor.cancelPendingInsert();
    finish('[[Teaching]]');
    await leaving;
    expect(pendingOf(view.state)).toBeNull();
    expect(editor.getContent()).toBe('Intro\n[[Teaching]]');
    editor.destroy();
  });

  test('a failed create leaves the insert open and writes nothing', async () => {
    const { editor, opts } = editorWith(async () => null);
    const view = editor.getView();
    (await rowsOf(view, opts))[0].apply(view);
    await new Promise((r) => setTimeout(r, 0));
    expect(pendingOf(view.state)).not.toBeNull();
    expect(editor.getContent()).toBe('Intro\n');
    editor.destroy();
  });
});

describe('another writer while an insert is pending', () => {
  const edit = (doc: string, from: number, to: number, insert: string) => ChangeSet.of({ from, to, insert }, doc.length);
  function editorWithPending(content: string, at: number) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const editor = new CmEditor({ content, container, onChange: () => {} });
    beginPending(editor.getView(), at, at, '![[', ']]');
    typeInto(editor.getView(), 'Te');
    return editor;
  }

  test.each([
    ['before it', 'abc\ndef\n', 4, 0, 1, 'X', 'Xbc\ndef\n'],
    ['after it', 'abc\ndef\n', 4, 5, 6, 'Y', 'abc\ndYf\n'],
    ['at its position', 'abc\ndef\n', 4, 4, 4, 'Z', 'abc\nZdef\n'],
    ['across it', 'abc\ndef\n', 4, 2, 6, '-', 'ab-f\n'],
  ])('a change %s lands in the right place and leaves the insert open', (_n, content, at, from, to, insert, want) => {
    const editor = editorWithPending(content, at);
    editor.applyExternal(edit(content, from, to, insert));
    expect(editor.getContent()).toBe(want);
    expect(pendingOf(editor.getView().state)).not.toBeNull();
    expect(pendingQuery(editor.getView().state)).toBe('Te');
    editor.destroy();
  });

  test('a range found in the committed text is moved past the pending range', () => {
    const editor = editorWithPending('abc\ndef\n', 4);
    const v = editor.getView();
    expect(editor.docRange({ from: 5, to: 6 })).toEqual({ from: 5 + 7, to: 6 + 7 });
    expect(editor.docRange({ from: 0, to: 2 })).toEqual({ from: 0, to: 2 });
    expect(v.state.sliceDoc(12, 13)).toBe('e');
    expect(editor.docRange({ from: 4, to: 4 })).toEqual({ from: 11, to: 11 });
    editor.destroy();
  });
});
void wikilinkCompleteExtension;
