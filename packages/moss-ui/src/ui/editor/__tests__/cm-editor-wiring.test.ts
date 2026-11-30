import { describe, test, expect, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import type { DecorationSet } from '@codemirror/view';
import { CmEditor } from '../cm-editor';
import { EntryRegistry } from '../entry-registry';
import { menuRows } from '../cm-slash-menu';
import type { MediaHooks } from '../cm/media-insert';
import { HERO_FRAME_REQUEST, HERO_WORDS } from '../session/instrument-events';
import { EDITOR_PICTURE_ACT } from '../session/editor-position';
import { engine } from '../../engine';
import { tokenReach } from '../cm/token-reach';

import { host } from "../../host";

vi.mock('../cm/token-reach', async (original) => {
  const actual = await original<typeof import('../cm/token-reach')>();
  return { ...actual, tokenReach: vi.fn(actual.tokenReach) };
});

const emit = vi.fn();
host.bus = { emit, on: () => () => {} };

// Wiring checks on the whole editor: the full extension stack, not one module.
describe('cm-editor wiring', () => {
  test("the folder's own listing leads the menu on the page the tree elects home, whatever its name", () => {
    const registry = new EntryRegistry();
    registry.reconcileSnapshot([
      { path: 'Opera', isDir: true, fileId: null },
      { path: 'Opera/Opera.md', isDir: false, fileId: null, isHome: true },
      { path: 'Opera/notes.md', isDir: false, fileId: null },
      { path: 'Stage', isDir: true, fileId: null },
      { path: 'Stage/index.md', isDir: false, fileId: null },
      { path: 'Stage/front.md', isDir: false, fileId: null, isHome: true },
    ]);
    const first = (path: string) => {
      const editor = new CmEditor({
        content: '', container: document.createElement('div'), onChange: () => {},
        getFromFile: () => path, insertBar: {} as MediaHooks,
        getIsHome: () => registry.recordAt(path)?.isHome === true,
      });
      const row = menuRows(editor.getView().state, '')[0];
      editor.destroy();
      return 'spec' in row ? row.spec.name : row.group;
    };
    expect(first('Opera/Opera.md'), 'a self-named page').toBe('ownpages');
    expect(first('Stage/front.md'), 'a page marked home: true').toBe('ownpages');
    expect(first('Opera/notes.md')).toBe('page');
    expect(first('Stage/index.md'), 'an index the tree did not elect').toBe('page');
  });

  test('a heading renders cm-lp-h1 and no writing-mode control exists', () => {
    const container = document.createElement('div');
    const editor = new CmEditor({ content: '# Title', container, onChange: () => {} });
    expect(container.querySelector('.cm-lp-h1')).not.toBeNull();
    expect(container.querySelector('.mode-control')).toBeNull(); // no such class after deletion
    editor.destroy();
  });

  // Every character is on screen:
  // no decoration of the full editor replaces text. An ATOMIC replace
  // that only feeds `EditorView.atomicRanges` is not rendered, so the assertion
  // reads what the view DRAWS (the decorations facet), not every decoration the
  // editor has.
  test('no rendered replace decoration hides text, whatever the document holds', () => {
    const doc = [
      '# Heading', '', '> quote', '', '- [ ] task', '- [x] done', '',
      'a [link](https://example.com) and [[Wiki|alias]] and a footnote[^1] and `code` and **bold** and ~~gone~~ and $x$.',
      '', '![pic](images/a.png) inline ![[b.png]] in prose', '', '![[images/logo.png]]', '',
      '{==comment==}{>>note<<} and {++add++} {--del--} {~~old~>new~~}', '',
      '> [!note] callout', '> body', '', '| a | b |', '| - | - |', '| 1 | 2 |', '',
      '```js', 'code', '```', '', '$$', 'x', '$$', '', ':::grid 2', 'left', '+++', 'right', ':::', '', '---', '', '[^1]: the note', '',
    ].join('\n');
    const container = document.createElement('div');
    document.body.append(container);
    const editor = new CmEditor({ content: doc, container, onChange: () => {}, getFromFile: () => 'a.md', getProjectRoot: () => '/x' });
    const view: EditorView = editor.getView();
    const hiding: string[] = [];
    for (const source of view.state.facet(EditorView.decorations)) {
      const set: DecorationSet = typeof source === 'function' ? source(view) : source;
      set.between(0, view.state.doc.length, (from, to, deco) => {
        // A replace is a "point" decoration spanning text; a widget at a position has from === to.
        if ((deco as unknown as { point?: boolean }).point === true && from < to) hiding.push(`${from}-${to} ${JSON.stringify(view.state.sliceDoc(from, to).slice(0, 30))}`);
      });
    }
    editor.destroy();
    expect(hiding).toEqual([]);
  });

  test('an instrument edit reaches onChange as the end of a gesture; typing does not', () => {
    const container = document.createElement('div');
    const seen: boolean[] = [];
    const editor = new CmEditor({ content: 'text', container, onChange: (gestureEnd) => seen.push(gestureEnd) });
    const view = editor.getView();
    view.dispatch({ changes: { from: 0, insert: 'a' }, userEvent: 'input.type' });
    view.dispatch({ changes: { from: 0, insert: 'b' }, userEvent: 'input.instrument' });
    editor.destroy();
    expect(seen).toEqual([false, true]);
  });

  test('a caret on a hero picture opens the focus-point instrument', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const editor = new CmEditor({ content: ':::hero\n![[a.jpg]]\n:::\n', container, onChange: () => {}, getFromFile: () => 'a.md', getProjectRoot: () => '/x' });
    const view = editor.getView();
    view.dispatch({ selection: { anchor: view.state.doc.line(2).from } });
    editor.destroy();
    expect(emit).toHaveBeenCalledWith(HERO_FRAME_REQUEST, { path: 'a.md', line: 1 });
  });

  test('a caret on a hero opening line tells the shell to draw the words box', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const editor = new CmEditor({ content: 'intro\n:::hero {image=a.jpg}\nTitle\n:::\n', container, onChange: () => {}, getFromFile: () => 'a.md', getProjectRoot: () => '/x' });
    const view = editor.getView();
    view.dispatch({ selection: { anchor: view.state.doc.line(2).from } });
    editor.destroy();
    expect(emit).toHaveBeenCalledWith(HERO_WORDS, { path: 'a.md', line: 2 });
  });

  // Every load makes a new editor, and a preview row's act arrives as soon as
  // it is made, before the first reference batch has filled its cache.
  test("a preview row's \"Show in file list\" reaches the file list on an editor just made", async () => {
    const acts = new Map<string, (payload: unknown) => void>();
    host.bus = { emit, on: <T,>(name: string, handler: (payload: T) => void) => (acts.set(name, handler as (payload: unknown) => void), () => {}) };
    vi.spyOn(engine, 'editorResolveReferences').mockImplementation(async (targets) => ({
      status: 'ok',
      data: targets.map((t) => ({ target: t.text, is_embed: t.is_embed, kind: { kind: 'image' }, resolved: null, url: null, anchor: null, resolved_path: `/x/${t.text}`, message: null, candidates: [], folder: null })),
    }) as Awaited<ReturnType<typeof engine.editorResolveReferences>>);
    const revealFile = vi.fn();
    const container = document.createElement('div');
    const editor = new CmEditor({ content: '![Twin|](sq.png) ![Pair|](wide.png)\n', container, onChange: () => {}, getFromFile: () => 'a.md', getProjectRoot: () => '/x', revealFile });
    acts.get(EDITOR_PICTURE_ACT)?.({ line: 1, act: 'reveal', picture: 0 });
    await vi.waitFor(() => expect(revealFile).toHaveBeenCalledWith('/x/sq.png'));
    editor.destroy();
    host.bus = { emit, on: () => () => {} };
    vi.restoreAllMocks();
  });
});

describe('colour aids', () => {
  const mount = (content: string, file: string, onChange: (gestureEnd: boolean) => void = () => {}, tokenTable?: Record<string, { name: string; value: string }[]>) => {
    const container = document.createElement('div');
    document.body.append(container);
    return new CmEditor({ content, container, onChange, getFromFile: () => file, tokenTable });
  };

  test('a theme stylesheet and a template get swatches; a page does not', () => {
    const css = mount('a { color: #f08; }', '.moss/theme/style.css');
    const html = mount('<style>a { color: #f08; }</style>', '.moss/theme/article.html');
    const md = mount('A page about #f08 and red.', 'a.md');
    const swatches = (e: CmEditor) => {
      const view = e.getView();
      // The swatches follow the syntax tree; under load the parse can still be running.
      forceParsing(view, view.state.doc.length, 5000);
      return view.contentDOM.querySelectorAll('.cm-moss-swatch').length;
    };
    expect([swatches(css), swatches(html), swatches(md)]).toEqual([1, 1, 0]);
    [css, html, md].forEach((e) => e.destroy());
  });

  test('reach is built for a stylesheet only', () => {
    const built = (file: string) => {
      vi.mocked(tokenReach).mockClear();
      const editor = mount('a { color: #f08; }', file);
      editor.destroy();
      return vi.mocked(tokenReach).mock.calls.length;
    };
    expect(['.moss/theme/style.css', 'a.md', '.moss/theme/article.html', 'app.js'].map(built)).toEqual([1, 0, 0, 0]);
  });

  test('a stylesheet keeps the bottom band\'s room as a scroll margin, as a page does', () => {
    const bottom = (file: string, bottomBand?: boolean) => {
      const container = document.createElement('div');
      document.body.append(container);
      const editor = new CmEditor({ content: 'a { color: #f08; }', container, onChange: () => {}, getFromFile: () => file, bottomBand });
      const view = editor.getView();
      const margins = view.state.facet(EditorView.scrollMargins).map((f) => f(view)?.bottom ?? 0);
      editor.destroy();
      return Math.max(0, ...margins);
    };
    expect([bottom('.moss/theme/style.css', true), bottom('a.md', true), bottom('.moss/theme/style.css')]).toEqual([64, 64, 0]);
  });

  test('Mod-K at a colour opens the picker; elsewhere it does nothing here', () => {
    const doc = ':root { --c: #f08; }\na { display: block; }';
    const editor = mount(doc, '.moss/theme/style.css');
    const view = editor.getView();
    const press = () => view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true }));
    view.dispatch({ selection: { anchor: doc.indexOf('#f08') + 2 } });
    press();
    expect(view.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')?.value).toBe('#ff0088');
    view.dispatch({ selection: { anchor: doc.indexOf('block') } });
    press();
    expect(view.state.doc.toString()).toBe(doc);
    editor.destroy();
  });

  test('a pick is saved at once and is its own undo step', () => {
    const seen: boolean[] = [];
    const editor = mount(':root { --c: #f08; }\n', '.moss/theme/style.css', (gestureEnd) => seen.push(gestureEnd));
    const view = editor.getView();
    view.contentDOM.querySelector('.cm-moss-swatch')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    const input = view.dom.querySelector<HTMLInputElement>('input.cm-moss-colour-input')!;
    input.value = '#aabbcc';
    input.dispatchEvent(new Event('change'));
    expect(view.state.doc.toString()).toBe(':root { --c: #abc; }\n');
    // Typing right after the value: without isolation, history would fold it into the pick.
    view.dispatch({ changes: { from: 17, insert: ' ' }, userEvent: 'input.type' });
    expect(seen).toEqual([true, false]);
    undo(view);
    expect(view.state.doc.toString()).toBe(':root { --c: #abc; }\n');
    undo(view);
    expect(view.state.doc.toString()).toBe(':root { --c: #f08; }\n');
    editor.destroy();
  });

  test('a palette swatch chosen on a rule line is saved at once, named in the UI language, and undone in one step', () => {
    const doc = 'a { color: #f08; }\n';
    const seen: boolean[] = [];
    const editor = mount(doc, '.moss/theme/style.css', (gestureEnd) => seen.push(gestureEnd), { color: [{ name: 'moss-color-accent', value: '#2d5a2d' }] });
    const view = editor.getView();
    view.dispatch({ selection: { anchor: doc.indexOf('#f08') + 1 } });
    expect(view.contentDOM.querySelector('.cm-moss-token-choices')?.getAttribute('aria-label')).toBe('Palette');
    view.contentDOM.querySelector<HTMLButtonElement>('.cm-moss-token-chip')!.click();
    expect(view.state.doc.toString()).toBe('a { color: var(--moss-color-accent); }\n');
    expect(seen).toEqual([true]);
    undo(view);
    expect(view.state.doc.toString()).toBe(doc);
    editor.destroy();
  });

  test('a step chosen under a token line is saved at once, named in the UI language, and undone in one step', () => {
    const doc = ':root {\n  --space-1: 0.5rem;\n  --space-2: 1rem;\n  --gap: var(--space-1);\n}\n';
    const seen: boolean[] = [];
    const editor = mount(doc, '.moss/theme/style.css', (gestureEnd) => seen.push(gestureEnd));
    const view = editor.getView();
    view.dispatch({ selection: { anchor: doc.indexOf('--gap') } });
    const range = view.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')!;
    expect(range.getAttribute('aria-label')).toBe('Step for --gap');
    range.value = '1';
    range.dispatchEvent(new Event('change'));
    expect(view.state.doc.toString()).toBe(doc.replace('var(--space-1);\n}', 'var(--space-2);\n}'));
    expect(seen).toEqual([true]);
    undo(view);
    expect(view.state.doc.toString()).toBe(doc);
    editor.destroy();
  });

  test('the bootstrap\'s token table reaches the token widget of a theme stylesheet and of a template', () => {
    const steps = { spacing: [{ name: 'moss-space-sm', value: '1rem' }, { name: 'moss-space-md', value: '1.5rem' }] };
    const css = ':root {\n  --room: var(--moss-space-sm);\n}\n';
    for (const [doc, file] of [[css, '.moss/theme/style.css'], [`<style>${css}</style>`, '.moss/theme/article.html']]) {
      const editor = mount(doc, file, () => {}, steps);
      const view = editor.getView();
      view.dispatch({ selection: { anchor: doc.indexOf('--room') } });
      expect(view.contentDOM.querySelector<HTMLInputElement>('.cm-moss-token-steps')?.max, file).toBe('1');
      editor.destroy();
    }
  });
});
