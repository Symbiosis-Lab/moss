import { describe, test, expect } from 'vitest';
import { parseSlashContext } from '../cm-slash-menu';

describe('parseSlashContext', () => {
  test('returns null for non-slash line', () => {
    expect(parseSlashContext('hello', 5)).toBeNull();
  });

  // --- line-start cases ---
  test('returns empty query for lone slash at line start', () => {
    expect(parseSlashContext('/', 1)).toMatchObject({ query: '', from: 0 });
  });
  test('returns query for /gr at line start', () => {
    expect(parseSlashContext('/gr', 3)).toMatchObject({ query: 'gr', from: 0 });
  });
  test('returns null once space follows slash at line start', () => {
    expect(parseSlashContext('/grid ', 6)).toBeNull();
  });

  // --- mid-line cases ---
  test('slash immediately after a space → context', () => {
    // "some /text" — slash at index 5, cursor at 10
    const result = parseSlashContext('some /text', 10);
    expect(result).toMatchObject({ query: 'text', from: 5 });
  });
  test('slash after tab → context', () => {
    const result = parseSlashContext('\t/h1', 4);
    expect(result).toMatchObject({ query: 'h1', from: 1 });
  });
  test('empty query when slash is right after space and cursor is on slash+1', () => {
    // "foo /" — cursor at position 5 (right after "/")
    const result = parseSlashContext('foo /', 5);
    expect(result).toMatchObject({ query: '', from: 4 });
  });

  // --- rejection cases ---
  test('mid-word slash → null', () => {
    // "ab/cd" — the "/" is not at BOL and not after whitespace
    expect(parseSlashContext('ab/cd', 5)).toBeNull();
  });
  test('"http://" → null (mid-word slashes)', () => {
    expect(parseSlashContext('http://example', 14)).toBeNull();
  });
  test('space in query → null', () => {
    // "/grid foo" — query would contain a space
    expect(parseSlashContext('/grid foo', 9)).toBeNull();
  });
  test('"/ text" (space right after slash) → null', () => {
    expect(parseSlashContext('/ text', 6)).toBeNull();
  });
  test('"some /query here" with space in query → null', () => {
    expect(parseSlashContext('some /query here', 16)).toBeNull();
  });
});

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
      state: SlashEditorState.create({ doc: '/gr', selection: { anchor: 3 } }),
      parent: container,
    });
    const grid = SLASH_CATALOG.find((s) => s.name === 'grid')!;
    expect(grid.kind).toBe('shortcode');

    applyInsert(view, grid, { active: true, query: 'gr', triggerFrom: 0, selectedIndex: 0 });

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
    const { view, container } = makeView('/h1', 3);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'h1')!;
    applyInsert(view, spec, { active: true, query: 'h1', triggerFrom: 0, selectedIndex: 0 });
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
    const { view, container } = makeView('/task', 5);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'task')!;
    applyInsert(view, spec, { active: true, query: 'task', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('- [ ] ');
    expect(view.state.selection.main.anchor).toBe('- [ ] '.length);
    view.destroy();
    container.remove();
  });

  test('callout: inserts "> [!note] " at line start with cursor after it', () => {
    const { view, container } = makeView('/callout', 8);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'callout')!;
    applyInsert(view, spec, { active: true, query: 'callout', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('> [!note] ');
    // Cursor after the template, ready for the callout text.
    expect(view.state.selection.main.anchor).toBe('> [!note] '.length);
    view.destroy();
    container.remove();
  });

  test('hr: replaces current line with "---", cursor on next line', () => {
    // doc = "/hr\nnext line", cursor at 3
    const { view, container } = makeView('/hr\nnext line', 3);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'hr')!;
    applyInsert(view, spec, { active: true, query: 'hr', triggerFrom: 0, selectedIndex: 0 });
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
    const { view, container } = makeView('/media', 6);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'media')!;
    applyInsert(view, spec, { active: true, query: 'media', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('![]()');
    // Cursor between the parentheses: "![](" = offset 4
    expect(view.state.selection.main.anchor).toBe(4);
    view.destroy();
    container.remove();
  });

  test('math: inserts "$$\\n\\n$$" with cursor on the blank middle line', () => {
    // doc = "/math", cursor at 5, triggerFrom = 0, triggerTo = 5
    const { view, container } = makeView('/math', 5);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'math')!;
    applyInsert(view, spec, { active: true, query: 'math', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('$$\n\n$$');
    // Cursor on the blank middle line: "$$\n" = offset 3
    expect(view.state.selection.main.anchor).toBe(3);
    view.destroy();
    container.remove();
  });

  test('imath: inserts "$$" with cursor between the dollars', () => {
    // doc = "/imath", cursor at 6, triggerFrom = 0, triggerTo = 6
    const { view, container } = makeView('/imath', 6);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'imath')!;
    applyInsert(view, spec, { active: true, query: 'imath', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('$$');
    // Cursor between the dollars: offset 1 → typing yields $x$
    expect(view.state.selection.main.anchor).toBe(1);
    view.destroy();
    container.remove();
  });

  test('h1 mid-line: "Hello /h1" inserts prefix and removes slash-query', () => {
    // "Hello /h1" — trigger "/" is at index 6, triggerTo = 6+1+2 = 9
    const doc = 'Hello /h1';
    const { view, container } = makeView(doc, 9);
    const spec = BLOCK_COMMAND_CATALOG.find(s => s.name === 'h1')!;
    applyInsert(view, spec, { active: true, query: 'h1', triggerFrom: 6, selectedIndex: 0 });
    // applyLinePrefix: line.from = 0; inserts "# " at 0, then deletes [6+2, 9+2) = [8, 11)
    // "# Hello /h1" → remove chars at [8,11) = "/h1" → "# Hello "
    expect(view.state.doc.toString()).toBe('# Hello ');
    view.destroy();
    container.remove();
  });
});

// ── removeTriggerAndClose — abandoned "/" trigger is deleted ───────────────

import { removeTriggerAndClose, setSlashMenu, slashMenuField } from '../cm-slash-menu';

describe('removeTriggerAndClose', () => {
  function makeFieldView(doc: string, anchor: number) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    return {
      view: new SlashEditorView({
        state: SlashEditorState.create({
          doc, selection: { anchor }, extensions: [slashMenuField],
        }),
        parent: container,
      }),
      container,
    };
  }

  test('deletes the "/query" trigger text and closes the menu', () => {
    const { view, container } = makeFieldView('hello /gr', 9);
    view.dispatch({ effects: setSlashMenu.of({ active: true, query: 'gr', triggerFrom: 6, selectedIndex: 0 }) });
    removeTriggerAndClose(view);
    expect(view.state.doc.toString()).toBe('hello ');
    expect(view.state.field(slashMenuField).active).toBe(false);
    view.destroy();
    container.remove();
  });

  test('deletes a lone "/" at line start', () => {
    const { view, container } = makeFieldView('/', 1);
    view.dispatch({ effects: setSlashMenu.of({ active: true, query: '', triggerFrom: 0, selectedIndex: 0 }) });
    removeTriggerAndClose(view);
    expect(view.state.doc.toString()).toBe('');
    view.destroy();
    container.remove();
  });

  test('no-op when the menu is not active', () => {
    const { view, container } = makeFieldView('/gr', 3);
    removeTriggerAndClose(view);
    expect(view.state.doc.toString()).toBe('/gr');
    view.destroy();
    container.remove();
  });

  test('guards against drift: does not delete if the span no longer starts with "/"', () => {
    const { view, container } = makeFieldView('hello', 5);
    view.dispatch({ effects: setSlashMenu.of({ active: true, query: '', triggerFrom: 0, selectedIndex: 0 }) });
    removeTriggerAndClose(view);
    expect(view.state.doc.toString()).toBe('hello');
    expect(view.state.field(slashMenuField).active).toBe(false);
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

import { menuRows, openSlashMenu, ownFolderPage, slashMenuExtension } from '../cm-slash-menu';
import { committedText } from '../cm/pending-insert';
import { insertPlusExtension } from '../cm/insert-plus';
import { menuMeta, specLabel } from '../cm-shortcode-catalog';
import { mediaHooksFacet } from '../cm/media-insert';
import { shortcodeBlockExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { MARKDOWN_EXTENSIONS } from '../cm/source-extensions';
import { markdown } from '@codemirror/lang-markdown';
import { startCompletion } from '@codemirror/autocomplete';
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

function menuState(doc: string, anchor = doc.length) {
  return SlashEditorState.create({
    doc, selection: { anchor },
    extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension()],
  });
}
const names = (rows: ReturnType<typeof menuRows>) => rows.flatMap((r) => ('spec' in r ? [r.spec.name] : []));

describe('menuRows', () => {
  test('the first screen is six items, then the groups', () => {
    const rows = menuRows(menuState(''), '');
    expect(names(rows).slice(0, 6)).toEqual(['page', 'media', 'h2', 'ul', 'grid', 'callout']);
    expect(rows.slice(6)[0]).toEqual({ group: 'pages' });
    expect(rows.flatMap((r) => ('group' in r ? [r.group] : []))).toEqual(['pages', 'text', 'media', 'layout', 'forms']);
  });

  test('the Pages group offers the three embed forms after Page or folder', () => {
    const rows = menuRows(menuState(''), '');
    const pages = rows.slice(rows.findIndex((r) => 'group' in r && r.group === 'pages') + 1);
    expect(names(pages).slice(0, 3)).toEqual(['part', 'folderpages', 'latest']);
    expect(['part', 'folderpages', 'latest'].map((n) => menuMeta(SLASH_CATALOG.find((s) => s.name === n)!).writes))
      .toEqual(['![[Page#Heading]]', '![[Folder/]]', '![[News/|limit:3]]']);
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
  function mountMenu(doc: string, hooks?: { pickMedia: (k: string) => Promise<string[] | null>; refFor?: RefFor; afterMediaInsert?: () => void }) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const view = new SlashEditorView({
      state: SlashEditorState.create({
        doc, selection: { anchor: doc.length },
        extensions: [
          markdown({ extensions: MARKDOWN_EXTENSIONS }), shortcodeBlockExtension(),
          slashMenuExtension(), insertPlusExtension(),
          ...(hooks ? [mediaHooksFacet.of(hooks as never)] : []),
        ],
      }),
      parent: container,
    });
    return { view, cleanup: () => { view.destroy(); container.remove(); } };
  }
  const rowNames = () => [...document.querySelectorAll('.cm-slash-menu-item')].map((e) => (e as HTMLElement).dataset.name);

  const modJ = { ctrlKey: true, metaKey: false };

  test('pressing the + opens the menu, with no header row', async () => {
    const { view, cleanup } = mountMenu('');
    view.contentDOM.querySelector('.cm-plus')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    await Promise.resolve();
    expect(view.state.doc.toString()).toBe('/');
    expect(rowNames().length).toBeGreaterThan(6);
    expect(document.querySelector('.cm-slash-menu-head, .cm-slash-menu-key')).toBeNull();
    expect(view.contentDOM.querySelector('.cm-plus--open')).not.toBeNull();
    cleanup();
  });

  test('typing a slash opens nothing', async () => {
    const { view, cleanup } = mountMenu('');
    const handled = view.state.facet(SlashEditorView.inputHandler).some((h) => h(view, 0, 0, '/', () => view.state.update({})));
    await Promise.resolve();
    expect(handled).toBe(false);
    expect(view.state.field(slashMenuField).active).toBe(false);
    expect(document.querySelector('.cm-slash-menu')).toBeNull();
    cleanup();
  });

  test('the insert shortcut opens the same menu on an empty line and closes it again', async () => {
    const { view, cleanup } = mountMenu('');
    const byPlus = mountMenu('');
    byPlus.view.contentDOM.querySelector('.cm-plus')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    await Promise.resolve();
    const fromPlus = rowNames();
    byPlus.cleanup();
    expect(INSERT_KEY).toBe('Mod-j');
    expect(runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor')).toBe(true);
    await Promise.resolve();
    expect(view.state.doc.toString()).toBe('/');
    expect(rowNames()).toEqual(fromPlus);
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
    expect(view.state.doc.toString()).toBe('');
    expect(view.state.field(slashMenuField).active).toBe(false);
    cleanup();
  });

  test.each([['hello'], ['']])('cancelling the shortcut leaves %j exactly as it was', async (doc) => {
    const modJ$ = { ctrlKey: true, metaKey: false };
    const twice = mountMenu(doc);
    runScopeHandlers(twice.view, new KeyboardEvent('keydown', { key: 'j', ...modJ$ }), 'editor');
    runScopeHandlers(twice.view, new KeyboardEvent('keydown', { key: 'j', ...modJ$ }), 'editor');
    expect(twice.view.state.doc.toString()).toBe(doc);
    twice.cleanup();
    const esc = mountMenu(doc);
    runScopeHandlers(esc.view, new KeyboardEvent('keydown', { key: 'j', ...modJ$ }), 'editor');
    await Promise.resolve();
    runScopeHandlers(esc.view, new KeyboardEvent('keydown', { key: 'Escape' }), 'editor');
    expect(esc.view.state.doc.toString()).toBe(doc);
    expect(esc.view.state.field(slashMenuField).active).toBe(false);
    esc.cleanup();
  });

  test('the insert shortcut on a text line opens the menu on a new line below', async () => {
    const { view, cleanup } = mountMenu('hello');
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'j', ...modJ }), 'editor');
    await Promise.resolve();
    expect(view.state.doc.toString()).toBe('hello\n/');
    expect(view.state.field(slashMenuField).active).toBe(true);
    cleanup();
  });

  test('the Picture row opens the host picker and inserts what it returns', async () => {
    const pickMedia = vi.fn(async () => ['photo.jpg']);
    const afterMediaInsert = vi.fn();
    const { view, cleanup } = mountMenu('', { pickMedia, afterMediaInsert, refFor: async (t) => pickedRef(t, `![](${t})`) });
    openSlashMenu(view, 0);
    await Promise.resolve();
    const row = document.querySelector('.cm-slash-menu-item[data-name="media"]') as HTMLElement;
    expect(specLabel(SLASH_CATALOG.find((s) => s.name === 'media')!)).toBe('Picture or file');
    const pending = applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'media')!, { active: true, query: '', triggerFrom: 0, selectedIndex: 0 });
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
      const { view, cleanup } = mountMenu('/', { pickMedia });
      await applyInsert(view, SLASH_CATALOG.find((s) => s.name === name)!, { active: true, query: '', triggerFrom: 0, selectedIndex: 0 });
      expect(pickMedia).toHaveBeenCalledWith(kind);
      cleanup();
    }
  });

  test('Page or folder opens a pending ![[]] and starts the site search', () => {
    const { view, cleanup } = mountMenu('/');
    applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'page')!, { active: true, query: '', triggerFrom: 0, selectedIndex: 0 });
    expect(view.state.doc.toString()).toBe('![[]]');
    expect(committedText(view.state)).toBe('');
    expect(view.state.selection.main.head).toBe(3);
    expect(startCompletion).toHaveBeenCalled();
    cleanup();
  });

  test('Part of a page writes the template with Page selected', () => {
    const { view, cleanup } = mountMenu('/');
    applyInsert(view, SLASH_CATALOG.find((s) => s.name === 'part')!, { active: true, query: '', triggerFrom: 0, selectedIndex: 0 });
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
