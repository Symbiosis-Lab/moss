import { describe, test, expect } from 'vitest';

// ── applyInsert — shortcode routed through the ONE snippet path ───────────

import { EditorView as SlashEditorView } from '@codemirror/view';
import { EditorState as SlashEditorState } from '@codemirror/state';
import { applyInsert } from '../cm-slash-menu';
import { SLASH_CATALOG, BLOCK_COMMAND_CATALOG } from '../cm-shortcode-catalog';

describe('applyInsert (shortcode — snippet with tab stops)', () => {
  test('replaces /query with the expanded template, first field SELECTED', () => {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const view = new SlashEditorView({
      state: SlashEditorState.create({ doc: '', selection: { anchor: 0 } }),
      parent: container,
    });
    const grid = SLASH_CATALOG.find((s) => s.name === 'grid')!;
    expect(grid.kind).toBe('shortcode');

    applyInsert(view, grid);

    const doc = view.state.doc.toString();
    expect(doc.startsWith(':::grid 2')).toBe(true);
    expect(doc).toContain('cell one');
    // The first placeholder is selected — NOT the old dead spot at :::|grid.
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('2');
    view.destroy();
    container.remove();
  });
});

// ── applyInsert — block commands ──────────────────────────────────────────

describe('applyInsert (block commands)', () => {
  function makeView(doc: string, anchor: number) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    return {
      view: new SlashEditorView({
        state: SlashEditorState.create({ doc, selection: { anchor } }),
        parent: container,
      }),
      container,
    };
  }

  test('h1: inserts "# " at line start and removes the /query', () => {
    // doc = "/h1", cursor at 3, trigger "/" is at 0
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'h1')!;
    applyInsert(view, spec);
    // triggerTo = 0 + 1 + 2 = 3; line.from = 0
    // applyLinePrefix inserts "# " at 0, then removes chars [0+2, 3+2) = [2, 5) from "# /h1"
    // Result should be "# "
    expect(view.state.doc.toString()).toBe('# ');
    // Cursor should be after the prefix (at offset 2)
    expect(view.state.selection.main.anchor).toBe(2);
    view.destroy();
    container.remove();
  });

  test('task: inserts "- [ ] " at line start with cursor after it', () => {
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'task')!;
    applyInsert(view, spec);
    expect(view.state.doc.toString()).toBe('- [ ] ');
    expect(view.state.selection.main.anchor).toBe('- [ ] '.length);
    view.destroy();
    container.remove();
  });

  test('callout: inserts "> [!note] " at line start with cursor after it', () => {
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'callout')!;
    applyInsert(view, spec);
    expect(view.state.doc.toString()).toBe('> [!note] ');
    // Cursor after the template, ready for the callout text.
    expect(view.state.selection.main.anchor).toBe('> [!note] '.length);
    view.destroy();
    container.remove();
  });

  test('a list item put in right above another list item joins it; above a paragraph it stands apart', () => {
    const ul = BLOCK_COMMAND_CATALOG.find(s => s.name === 'ul')!;
    for (const [below, want] of [['- next', '- \n- next'], ['A paragraph.', '- \n\nA paragraph.']]) {
      const { view, container } = makeView('\n' + below, 0);
      applyInsert(view, ul);
      expect(view.state.doc.toString()).toBe(want);
      view.destroy();
      container.remove();
    }
  });

  test('hr: replaces current line with "---", cursor on next line', () => {
    // doc = "/hr\nnext line", cursor at 3
    const { view, container } = makeView('\nnext line', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'hr')!;
    applyInsert(view, spec);
    const doc = view.state.doc.toString();
    // Line 1 should be "---", line 2 should be "next line"
    expect(doc.startsWith('---')).toBe(true);
    expect(doc).toContain('next line');
    // Cursor at position 4 = "---\n" (start of next line)
    expect(view.state.selection.main.anchor).toBe(4);
    view.destroy();
    container.remove();
  });

  test('media without a host picker: inserts the standard form "![]()" with the cursor in the destination (offset +4)', () => {
    // doc = "/img", cursor at 4, triggerFrom = 0, triggerTo = 4
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'media')!;
    applyInsert(view, spec);
    expect(view.state.doc.toString()).toBe('![]()');
    // Cursor between the parentheses: "![](" = offset 4
    expect(view.state.selection.main.anchor).toBe(4);
    view.destroy();
    container.remove();
  });

  test('math: inserts "$$\\n\\n$$" with cursor on the blank middle line', () => {
    // doc = "/math", cursor at 5, triggerFrom = 0, triggerTo = 5
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'math')!;
    applyInsert(view, spec);
    expect(view.state.doc.toString()).toBe('$$\n\n$$');
    // Cursor on the blank middle line: "$$\n" = offset 3
    expect(view.state.selection.main.anchor).toBe(3);
    view.destroy();
    container.remove();
  });

  test('imath: inserts "$$" with cursor between the dollars', () => {
    // doc = "/imath", cursor at 6, triggerFrom = 0, triggerTo = 6
    const { view, container } = makeView('', 0);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'imath')!;
    applyInsert(view, spec);
    expect(view.state.doc.toString()).toBe('$$');
    // Cursor between the dollars: offset 1 → typing yields $x$
    expect(view.state.selection.main.anchor).toBe(1);
    view.destroy();
    container.remove();
  });

  test('h1 mid-line: "Hello /h1" inserts prefix and removes slash-query', () => {
    // "Hello /h1" — trigger "/" is at index 6, triggerTo = 6+1+2 = 9
    const { view, container } = makeView('Hello ', 6);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'h1')!;
    applyInsert(view, spec);
    // applyLinePrefix: line.from = 0; inserts "# " at 0, then deletes [6+2, 9+2) = [8, 11)
    // "# Hello /h1" → remove chars at [8,11) = "/h1" → "# Hello "
    expect(view.state.doc.toString()).toBe('# Hello ');
    view.destroy();
    container.remove();
  });
});

// ── SLASH_CATALOG shape ───────────────────────────────────────────────────

describe('SLASH_CATALOG', () => {
  test('contains the text block commands', () => {
    const blockNames = SLASH_CATALOG.filter(s => s.kind === 'block').map(s => s.name);
    expect(blockNames).toContain('h1');
    expect(blockNames).toContain('h2');
    expect(blockNames).toContain('h3');
    expect(blockNames).toContain('ul');
    expect(blockNames).toContain('task');
    expect(blockNames).toContain('ol');
    expect(blockNames).toContain('bq');
    expect(blockNames).toContain('callout');
    expect(blockNames).toContain('code');
    expect(blockNames).toContain('math');
    expect(blockNames).toContain('imath');
    expect(blockNames).toContain('hr');
    // 'link' intentionally excluded — the selection toolbar already provides Link.
  });

  test('grid shortcode has kind "shortcode"', () => {
    const grid = SLASH_CATALOG.find(s => s.name === 'grid');
    expect(grid?.kind).toBe('shortcode');
  });
});

// ── The one menu: rows, grouping, filtering, picker ───────────────────────

import { formatBarPresent, menuRows, ownFolderPage, setSlashMenu, slashMenuExtension, slashMenuField } from '../cm-slash-menu';
import { committedText, pendingOf } from '../cm/pending-insert';
import { insertPlusExtension } from '../cm/insert-plus';
import { menuMeta, specLabel } from '../cm-shortcode-catalog';
import { mediaHooksFacet } from '../cm/media-insert';
import { shortcodeBlockExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { markdown } from '@codemirror/lang-markdown';
import { startCompletion } from '@codemirror/autocomplete';
import { history, undo, undoDepth } from '@codemirror/commands';
import { vi } from 'vitest';
import { runScopeHandlers } from '@codemirror/view';
import { INSERT_KEY } from '../../utils/kbd-label';
import { initInsertMenu } from '../cm-slash-menu';
import { onMossSignal } from '../../utils/moss-events';
import type { RefFor } from '../cm-drop';
import { pickedRef } from './mock-data';

vi.mock('../../utils/moss-events', () => ({ onMossSignal: vi.fn() }));
vi.mock('@codemirror/autocomplete', async (orig) => ({
  ...(await orig<typeof import('@codemirror/autocomplete')>()),
  startCompletion: vi.fn(() => true),
}));

function menuState(doc: string, anchor = doc.length, extra: import('@codemirror/state').Extension[] = []) {
  // The first parse stops at 3000 characters or 20 ms: with the clock held, always at the characters.
  const clock = vi.spyOn(Date, 'now').mockReturnValue(0);
  const state = SlashEditorState.create({
    doc, selection: { anchor },
    extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension(), ...extra],
  });
  clock.mockRestore();
  return state;
}
const names = (rows: ReturnType<typeof menuRows>) => rows.map((s) => s.name);

describe('menuRows', () => {
  const bar = [formatBarPresent.of(true)];
  const folderPage = [ownFolderPage.of(() => true)];

  test('where the bottom bar is, the first screen is six rows and Heading is not one of them', () => {
    expect(names(menuRows(menuState('', 0, bar), ''))).toEqual(['media', 'page', 'ul', 'callout', 'grid', 'buttons']);
  });

  test('where there is no bottom bar, Heading keeps its place and the screen holds seven rows', () => {
    expect(names(menuRows(menuState(''), ''))).toEqual(['media', 'page', 'h2', 'ul', 'callout', 'grid', 'buttons']);
  });

  test('typing finds Heading wherever the bar is', () => {
    expect(names(menuRows(menuState('', 0, bar), 'head'))).toContain('h2');
  });

  test('inside :::buttons a button leads; elsewhere it is not offered', () => {
    const doc = ':::buttons\n\n:::';
    expect(names(menuRows(menuState(doc, 11, bar), ''))[0]).toBe('button');
    expect(names(menuRows(menuState('', 0, bar), ''))).not.toContain('button');
  });

  test('context rows are two at most and the screen never passes seven', () => {
    const doc = ':::grid 2\n\n:::';
    const rows = names(menuRows(menuState(doc, 10, folderPage), ''));
    expect(rows.slice(0, 2)).toEqual(['ownpages', 'cell']);
    expect(rows).toHaveLength(7);
    expect(rows.slice(2)).toEqual(['media', 'page', 'h2', 'ul', 'callout']);
  });

  test('where three places apply at once, two context rows show and typing finds the third', () => {
    const state = menuState('::::grid 2\n:::buttons\n\n:::\n::::', 22, [folderPage]);
    const within = (rows: ReturnType<typeof menuRows>) => names(rows.filter((s) => menuMeta(s).within));
    expect(within(menuRows(state, ''))).toHaveLength(2);
    expect(within(menuRows(state, 'button'))).toContain('button');
    expect(within(menuRows(state, 'cell'))).toContain('cell');
  });

  test('every row the first screen leaves out is found by typing', () => {
    const shown = new Set(names(menuRows(menuState('', 0, bar), '')));
    for (const spec of SLASH_CATALOG.filter((s) => !menuMeta(s).within && !shown.has(s.name))) {
      expect(names(menuRows(menuState('', 0, bar), spec.name)), spec.name).toContain(spec.name);
    }
  });

  test('recent is not offered, and each row shows what it writes', () => {
    expect(SLASH_CATALOG.some((s) => s.name === 'recent')).toBe(false);
    for (const spec of SLASH_CATALOG) expect(menuMeta(spec).writes.length).toBeGreaterThan(0);
  });

  test.each([['include', 'page'], ['embed', 'folderpages'], ['transclude', 'latest'], ['cards', 'grid'], ['list', 'ul']])(
    'the alias %s finds %s', (alias, name) => {
      expect(names(menuRows(menuState(''), alias))).toContain(name);
    },
  );

  test.each(['columns', 'Spalten', '分栏', '分欄', 'grid', 'raster', '网格', '網格'])('the block called Grid is found by %s', (word) => {
    expect(names(menuRows(menuState(''), word))).toContain('grid');
  });

  test('the block is named Grid in the menu', () => {
    const label = specLabel(SLASH_CATALOG.find((s) => s.name === 'grid')!);
    expect(label).toBe('Grid');
  });

  test('a query matches the name and the label, prefixes first', () => {
    expect(names(menuRows(menuState(''), 'h2'))[0]).toBe('h2');
    const byLabel = names(menuRows(menuState(''), 'pict'));
    expect(byLabel).toEqual(['media']);
    const lists = names(menuRows(menuState(''), 'list'));
    expect(lists.indexOf('ul')).toBeLessThan(lists.indexOf('page') === -1 ? 99 : lists.indexOf('page'));
  });

  test("on a folder's own page its own listing leads; elsewhere it is not offered", () => {
    const onIndex = SlashEditorState.create({ doc: '', extensions: [ownFolderPage.of(() => true)] });
    expect(names(menuRows(onIndex, ''))[0]).toBe('ownpages');
    expect(names(menuRows(menuState(''), ''))).not.toContain('ownpages');
    const own = SLASH_CATALOG.find((s) => s.name === 'ownpages')!;
    expect(menuMeta(own).writes).toBe('![[./]]');
  });

  test('inside a :::grid a cell leads; elsewhere it is not offered', () => {
    const doc = ':::grid 2\n\n:::';
    expect(names(menuRows(menuState(doc, 10), ''))[0]).toBe('cell');
    expect(names(menuRows(menuState(''), ''))).not.toContain('cell');
    expect(names(menuRows(menuState(doc, 0), ''))).not.toContain('cell');
  });
});

describe('one menu behind + and the insert shortcut', () => {
  function mountMenu(doc: string, hooks?: { pickMedia: (k: string) => Promise<string[] | null>; refFor?: RefFor; afterMediaInsert?: () => void }, anchor = doc.length) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const view = new SlashEditorView({
      state: SlashEditorState.create({
        doc, selection: { anchor },
        extensions: [
          markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension(),
          slashMenuExtension(), insertPlusExtension(), history(),
          ...(hooks ? [mediaHooksFacet.of(hooks as never)] : []),
        ],
      }),
      parent: container,
    });
    return { view, cleanup: () => { view.destroy(); container.remove(); } };
  }
  const rowNames = () => [...document.querySelectorAll('.cm-slash-menu-item')].map((e) => (e as HTMLElement).dataset.name);
  const press = (view: SlashEditorView) => view.contentDOM.querySelector('.cm-plus')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
  const type = (view: SlashEditorView, text: string) => {
    const at = view.state.selection.main.head;
    view.dispatch({ changes: { from: at, insert: text }, selection: { anchor: at + text.length }, userEvent: 'input.type' });
  };
  const key = (view: SlashEditorView, name: string, mod = false) =>
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: name, ctrlKey: mod }), 'editor');

  const modJ = { ctrlKey: true, metaKey: false };

  test('a callout picked from a "/" typed on the empty line right above a paragraph leaves that paragraph outside it', async () => {
    const { view, cleanup } = mountMenu('\nThe paragraph.', undefined, 0);
    view.state.facet(SlashEditorView.inputHandler).some((h) => h(view, 0, 0, '/', () => view.state.update({})));
    type(view, 'callout');
    await Promise.resolve();
    await Promise.resolve();
    expect(rowNames()[0]).toBe('callout');
    key(view, 'Enter');
    expect(view.state.doc.toString()).toBe('> [!note] \n\nThe paragraph.');
    expect(view.state.selection.main.head).toBe('> [!note] '.length);
    cleanup();
  });

  test('pressing the + opens the menu with no header row and writes nothing to the file', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    await Promise.resolve();
    expect(committedText(view.state)).toBe('');
    expect(view.state.doc.toString()).toBe('/');
    expect(view.state.field(slashMenuField).active).toBe(true);
    expect(rowNames().length).toBeGreaterThan(6);
    expect(document.querySelector('.cm-slash-menu-head, .cm-slash-menu-key, .cm-slash-menu-group')).toBeNull();
    expect(rowNames().length).toBeLessThanOrEqual(7);
    const shown = [...document.querySelectorAll('.cm-slash-menu-item-writes')];
    expect(shown).toHaveLength(1);
    expect(shown[0].closest('.is-active')).not.toBeNull();
    expect(view.contentDOM.querySelector('.cm-plus--open')).not.toBeNull();
    cleanup();
  });

  test.each([[true, 'sheet'], [false, undefined]])('on a narrow screen (%s) it is a sheet above the keyboard, and follows it', async (narrow, placement) => {
    vi.stubGlobal('matchMedia', () => ({ matches: narrow, addEventListener() {}, removeEventListener() {} }));
    const viewport = Object.assign(new EventTarget(), { offsetTop: 0, height: window.innerHeight - 300 });
    vi.stubGlobal('visualViewport', viewport);
    Element.prototype.scrollIntoView ??= () => {};
    const { view, cleanup } = mountMenu('');
    view.coordsAtPos = () => ({ left: 0, right: 0, top: 10, bottom: 20 }) as DOMRect;
    const menu = () => document.querySelector<HTMLElement>('.cm-slash-menu')!;
    press(view);
    await vi.waitFor(() => expect(menu().style.bottom).not.toBe(''));
    expect(menu().dataset.placement).toBe(placement);
    expect(menu().style.bottom).toBe(narrow ? '300px' : 'auto');
    viewport.height = window.innerHeight;
    viewport.dispatchEvent(new Event('resize'));
    if (narrow) await vi.waitFor(() => expect(menu().style.bottom).toBe('0px'));
    cleanup();
    vi.unstubAllGlobals();
  });

  test('a Cell leaves an empty line of its own after the divider, caret in it', () => {
    const doc = ':::grid 2\nOne.\n\n:::';
    const { view, cleanup } = mountMenu(doc, undefined, doc.indexOf('\n\n') + 1);
    press(view);
    applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'cell')!);
    expect(view.state.doc.toString()).toBe(':::grid 2\nOne.\n+++\n\n:::');
    expect(view.state.doc.lineAt(view.state.selection.main.head).number).toBe(4);
    cleanup();
  });

  test('pressing the + again closes it and leaves the line empty', () => {
    const { view, cleanup } = mountMenu('a\n\nb', undefined, 2);
    press(view);
    press(view);
    expect(view.state.doc.toString()).toBe('a\n\nb');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('the letters typed next filter the menu and are not in the file', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    type(view, 'pic');
    await Promise.resolve();
    await Promise.resolve();
    expect(rowNames()).toEqual(['media']);
    expect(committedText(view.state)).toBe('');
    expect(view.contentDOM.querySelector('.cm-plus--open')).not.toBeNull();
    cleanup();
  });

  test('choosing a row replaces the typed letters with what the row inserts', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    type(view, 'h2');
    await Promise.resolve();
    await Promise.resolve();
    expect(key(view, 'Enter')).toBe(true);
    expect(view.state.doc.toString()).toBe('## ');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('Escape keeps the typed letters as plain text, slash included', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    type(view, 'pic');
    key(view, 'Escape');
    expect(view.state.doc.toString()).toBe('/pic');
    expect(committedText(view.state)).toBe('/pic');
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('Escape with nothing typed leaves the line empty', () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    key(view, 'Escape');
    expect(view.state.doc.toString()).toBe('');
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test('the caret leaving ends the insert and keeps the words', async () => {
    const { view, cleanup } = mountMenu('a\n\nb', undefined, 2);
    press(view);
    type(view, 'pic');
    view.dispatch({ selection: { anchor: 0 } });
    await Promise.resolve();
    await Promise.resolve();
    expect(view.state.doc.toString()).toBe('a\n/pic\nb');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });


  test('the insert shortcut opens the same menu as the +, writing nothing, and closes it again', async () => {
    const { view, cleanup } = mountMenu('');
    const byPlus = mountMenu('');
    press(byPlus.view);
    await Promise.resolve();
    const fromPlus = rowNames();
    byPlus.cleanup();
    expect(INSERT_KEY).toBe('Mod-j');
    expect(runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor')).toBe(true);
    await Promise.resolve();
    expect(committedText(view.state)).toBe('');
    expect(rowNames()).toEqual(fromPlus);
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
    expect(view.state.doc.toString()).toBe('');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  describe('the shortcut on a text line opens the menu for a new line below', () => {
    const open = async (doc = 'hello') => {
      const m = mountMenu(doc);
      runScopeHandlers(m.view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
      await Promise.resolve();
      return m;
    };

    test('nothing reaches the file while it is open, and the menu is the same', async () => {
      const { view, cleanup } = await open();
      expect(committedText(view.state)).toBe('hello');
      expect(view.state.field(slashMenuField).active).toBe(true);
      expect(rowNames().length).toBeGreaterThan(6);
      cleanup();
    });

    test('Escape with nothing typed leaves the document exactly as it was', async () => {
      const { view, cleanup } = await open();
      key(view, 'Escape');
      expect(view.state.doc.toString()).toBe('hello');
      expect(pendingOf(view.state)).toBeNull();
      cleanup();
    });

    test('Escape with typed words keeps them on the new line', async () => {
      const { view, cleanup } = await open();
      type(view, 'pic');
      key(view, 'Escape');
      expect(view.state.doc.toString()).toBe('hello\n/pic');
      cleanup();
    });

    test('choosing a row puts the block on the new line', async () => {
      const { view, cleanup } = await open();
      type(view, 'h2');
      await Promise.resolve();
      await Promise.resolve();
      key(view, 'Enter');
      expect(view.state.doc.toString()).toBe('hello\n## ');
      cleanup();
    });
  });

  test('an outside change at the + stays in the file and is not swallowed by the range', () => {
    const { view, cleanup } = mountMenu('a\n\nb', undefined, 2);
    press(view);
    view.dispatch({ changes: { from: 2, insert: 'X' } });
    expect(committedText(view.state)).toBe('a\nX\nb');
    cleanup();
  });

  test('the editor\'s own edit (an undo of an outside change, an `input` event) at the + stays outside the range', () => {
    const { view, cleanup } = mountMenu('a\n\nb', undefined, 2);
    press(view);
    view.dispatch({ changes: { from: 2, insert: 'X' }, userEvent: 'input' });
    expect(committedText(view.state)).toBe('a\nX\nb');
    cleanup();
  });

  test('typing a sentence no row matches ends the insert; Enter, a second line and undo act on the file', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    for (const ch of 'zq now') { type(view, ch); await Promise.resolve(); await Promise.resolve(); }
    expect(pendingOf(view.state)).toBeNull();
    expect(view.state.field(slashMenuField).active).toBe(false);
    expect(committedText(view.state)).toBe('/zq now');
    view.dispatch({ changes: { from: 7, insert: '\nsecond' }, selection: { anchor: 14 }, userEvent: 'input.type' });
    expect(view.state.doc.toString()).toBe('/zq now\nsecond');
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).not.toContain('second');
    cleanup();
  });

  test('a composition that ends with no match closes the range on the next update and keeps the text', async () => {
    const { view, cleanup } = mountMenu('');
    press(view);
    (view as unknown as { inputState: { composing: number } }).inputState.composing = 1;
    type(view, '你好');
    await Promise.resolve(); await Promise.resolve();
    expect(pendingOf(view.state)).not.toBeNull();
    (view as unknown as { inputState: { composing: number } }).inputState.composing = -1;
    view.dispatch({ selection: { anchor: 2 } });
    await Promise.resolve(); await Promise.resolve();
    expect(pendingOf(view.state)).toBeNull();
    expect(committedText(view.state)).toBe('/你好');
    cleanup();
  });

  test('a picker row on a text line writes nothing until the pick, a cancel changes nothing, and a pick is one undo step', async () => {
    let release!: (v: string[] | null) => void;
    const pickMedia = vi.fn(() => new Promise<string[] | null>((r) => { release = r; }));
    const { view, cleanup } = mountMenu('hello', { pickMedia });
    const media = SLASH_CATALOG.find((s) => s.name === 'media')!;
    const open = () => runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
    const depth = undoDepth(view.state);

    open();
    const cancelled = applyInsert(view, media) as Promise<void>;
    expect(view.state.doc.toString()).toBe('hello');
    expect(view.state.selection.main.head).toBe(5);
    release(null);
    await cancelled;
    expect(view.state.doc.toString()).toBe('hello');
    expect(undoDepth(view.state)).toBe(depth);

    open();
    const picked = applyInsert(view, media) as Promise<void>;
    release(['photo.jpg']);
    await picked;
    expect(view.state.doc.toString()).toBe('hello\n![[photo.jpg]]');
    expect(undoDepth(view.state)).toBe(depth + 1);
    undo(view);
    expect(view.state.doc.toString()).toBe('hello');
    cleanup();
  });

  test('a caret moved into a word while the picker is open leaves the word whole', async () => {
    let release!: (v: string[] | null) => void;
    const { view, cleanup } = mountMenu('hello', { pickMedia: () => new Promise<string[] | null>((r) => { release = r; }) });
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
    const picked = applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'media')!) as Promise<void>;
    view.dispatch({ selection: { anchor: 2 } });
    release(['photo.jpg']);
    await picked;
    expect(view.state.doc.toString()).toBe('hello\n![[photo.jpg]]');
    cleanup();
  });

  test('the Picture row opens the host picker and inserts what it returns', async () => {
    const pickMedia = vi.fn(async () => ['photo.jpg']);
    const afterMediaInsert = vi.fn();
    const { view, cleanup } = mountMenu('', { pickMedia, afterMediaInsert, refFor: async (t) => pickedRef(t, `![](${t})`) });
    press(view);
    type(view, 'pic');
    await Promise.resolve();
    await Promise.resolve();
    const row = document.querySelector('.cm-slash-menu-item[data-name="media"]') as HTMLElement;
    expect(specLabel(SLASH_CATALOG.find((s) => s.name === 'media')!)).toBe('Picture or file');
    const pending = applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'media')!);
    await pending;
    expect(row).not.toBeNull();
    expect(pickMedia).toHaveBeenCalledWith('media');
    expect(view.state.doc.toString()).toBe('![](photo.jpg)');
    expect(afterMediaInsert).toHaveBeenCalledTimes(1);
    cleanup();
  });

  test('Gallery and Hero also go through the picker', async () => {
    for (const [name, kind] of [['gallery', 'gallery'], ['hero', 'hero']]) {
      const pickMedia = vi.fn(async () => ['a.jpg']);
      const { view, cleanup } = mountMenu('', { pickMedia });
      await applyInsert(view, SLASH_CATALOG.find((s) => s.name === name)!);
      expect(pickMedia).toHaveBeenCalledWith(kind);
      cleanup();
    }
  });

  test('Page or folder opens a pending ![[]] and starts the site search', () => {
    const { view, cleanup } = mountMenu('');
    applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'page')!);
    expect(view.state.doc.toString()).toBe('![[]]');
    expect(committedText(view.state)).toBe('');
    expect(view.state.selection.main.head).toBe(3);
    expect(startCompletion).toHaveBeenCalled();
    cleanup();
  });

  test('Part of a page writes the template with Page selected', () => {
    const { view, cleanup } = mountMenu('');
    applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'part')!);
    expect(view.state.doc.toString()).toBe('![[Page#Heading]]');
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('Page');
    cleanup();
  });
});

describe('insert menu routing (app menu)', () => {
  test('opens the menu from the app menu in the focused webview only', () => {
    const handlers: Record<string, () => void> = {};
    vi.mocked(onMossSignal).mockImplementation((name: string, cb: () => void) => {
      handlers[name] = cb;
      return Promise.resolve(() => {});
    });
    const run = vi.fn();
    initInsertMenu(run);
    vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    handlers['menu:edit-insert']();
    expect(run).not.toHaveBeenCalled();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    handlers['menu:edit-insert']();
    expect(run).toHaveBeenCalledOnce();
  });
});
