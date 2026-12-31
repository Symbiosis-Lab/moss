import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { loadEditorOnce } from '../../__tests__/helpers/load-editor-once';

async function bootEditorMain() {
  // A fresh host per boot, as the editor webview loads it; the bus records emits.
  const { resetTestHost, recordingBus } = await import("../../__tests__/helpers/test-host");
  resetTestHost();
  const { host } = await import("../../host");
  host.bus = recordingBus(mockEmit, (name, handler) => listenCallbacks.set(name, handler as Function));
  host.onFileDrop = mockOnWebviewDragDrop;
  const on = host.engine.on.bind(host.engine);
  host.engine.on = ((name: string, handler: never) => { listenCallbacks.set(name, handler); return on(name, handler); }) as typeof on;
  return import('../editor-main');
}

const { openListPane } = vi.hoisted(() => ({ openListPane: vi.fn() }));

// ── Hoisted mocks ────────────────────────────────────────────────────────
const { mockCommands, listenCallbacks, MockFileTree } = vi.hoisted(() => {
  const listenCallbacks = new Map<string, Function>();
  const ok = (data: unknown = null) => vi.fn().mockResolvedValue({ status: 'ok', data });
  const mockCommands = {
    pageFacts: ok({ position: null, auto: {}, unread: [] }),
    takePendingStarterPicker: vi.fn().mockResolvedValue(false),
    getSchema: ok({ fields: [] }),
    getProjectPath: ok('/proj'),
    resolvePageSource: ok({ source_path: null, takeover: null }),
    editorBootstrap: vi.fn().mockResolvedValue({
      status: 'ok',
      data: { schema: { frontmatter: { fields: {} } }, project_path: '/proj', initial_file: null, root_name: 'proj' },
    }),
    parseFrontmatter: vi.fn(),
    computeHeadingState: ok({ visible: false, text: '', source: 'Filename' }),
    getFileInfo: ok({ size: '0', modified: null, width: null, height: null }),
    saveEditorContent: ok(),
    resolveUrlForFile: ok(),
    copyFilesToProject: ok(),
    listDirectory: ok([]),
    listTemplates: ok([]),
    describeSourceRole: ok({ kind: 'page' }),
    validateContent: ok([]),
    createFiles: vi.fn().mockResolvedValue({ status: 'error', error: 'stop here' }),
  };
  // The anchor moves only on highlight(…, { forceAnchor }), as the real tree's does.
  const MockFileTree = vi.fn();
  return { mockCommands, listenCallbacks, MockFileTree };
});

const mockEmit = vi.fn().mockResolvedValue(undefined);
const mockOnWebviewDragDrop = vi.fn().mockResolvedValue(vi.fn());

vi.mock('../../engine', () => ({ engine: mockCommands }));
vi.mock('../chip-bar', () => ({
  ChipBar: vi.fn().mockImplementation(() => ({
    closeEditOverlay: vi.fn().mockReturnValue(true), setPageFacts: vi.fn(), render: vi.fn(), focusField: vi.fn(), destroy: vi.fn(), getValues: vi.fn().mockReturnValue({}),
  })),
}));
vi.mock('../cm-editor', () => ({
  CmEditor: vi.fn().mockImplementation(() => ({
    destroy: vi.fn(),
    getContent: vi.fn().mockReturnValue(''),
    cancelPendingInsert: vi.fn(),
    toJSON: vi.fn().mockReturnValue({}),
    getView: vi.fn().mockReturnValue({ scrollDOM: { addEventListener: vi.fn(), prepend: vi.fn() } }),
  })),
}));
vi.mock('../../csv/lists/list-pane', () => ({ openListPane }));
vi.mock('../cm/select-all', () => ({ selectWholeDocument: vi.fn() }));
vi.mock('../file-viewer');
vi.mock('../tree', async (orig) => ({ ...(await orig<object>()), FileTree: MockFileTree }));
vi.mock('../folder-mode/folder-mode', async (orig) => ({
  ...(await orig<object>()),
  mountFolderMode: vi.fn(),
  unmountFolderMode: vi.fn(),
  isFolderModeMounted: vi.fn().mockReturnValue(false),
}));

await loadEditorOnce();

describe('editor-main with a list open over the page', () => {
  const originalLocation = window.location;
  beforeEach(() => {
    vi.resetModules();
    listenCallbacks.clear();
    document.body.innerHTML = `
      <div id="nav-surface"><div id="nav-grid"></div></div>
      <div id="divider"></div>
      <div class="moss-editor-scroll">
        <div id="chip-bar"></div>
        <div id="moss-editor-cm"></div>
      </div>
      <div id="moss-save-indicator"></div>`;
    mockCommands.parseFrontmatter.mockReset();
    mockCommands.createFiles.mockClear();
    MockFileTree.mockImplementation(() => {
      let anchor: { path: string; isDir: boolean } | null = null;
      return {
        mount: vi.fn().mockResolvedValue(undefined),
        unmount: vi.fn(),
        setupDragHandle: vi.fn(),
        highlight: vi.fn((p: string, o?: { forceAnchor?: boolean }) => {
          if (o?.forceAnchor) anchor = { path: p, isDir: false };
        }),
        get createAnchor() { return anchor; },
        getFirstFile: vi.fn().mockReturnValue('/proj/index.md'),
        collapse: vi.fn(),
        collapseForReopen: vi.fn(),
        isEditing: vi.fn().mockReturnValue(false),
        startCreate: vi.fn(),
        selectAllRows: vi.fn().mockReturnValue(false),
      };
    });
    Object.defineProperty(window, 'location', {
      value: { ...originalLocation, search: '?is_root=1' },
      writable: true,
    });
  });

  afterEach(() => {
    Object.defineProperty(window, 'location', { value: originalLocation, writable: true });
  });

  const page = (title: string) => ({ status: 'ok', data: { frontmatter: { title }, body: `# ${title}`, hash: title } });
  const load = (path: string) => listenCallbacks.get('editor:load-source')!({ sourcePath: path, isDir: false });
  const chipBars = async () => vi.mocked((await import('../chip-bar')).ChipBar).mock;

  async function openOverPage(pane: { leave: ReturnType<typeof vi.fn>; save: ReturnType<typeof vi.fn>; close: ReturnType<typeof vi.fn>; selectAll: ReturnType<typeof vi.fn> }, fields: Record<string, unknown> = {}) {
    mockCommands.parseFrontmatter.mockImplementation(async (p: string) => {
      const loaded = page(p);
      return { ...loaded, data: { ...loaded.data, frontmatter: { ...loaded.data.frontmatter, ...fields } } };
    });
    openListPane.mockReset().mockResolvedValue(pane);
    await bootEditorMain();
    await vi.waitFor(() => expect(listenCallbacks.has('editor:load-source')).toBe(true));
    await load('/proj/apply.md');
    const bars = await chipBars();
    await vi.waitFor(() => expect(bars.calls.length).toBeGreaterThan(0));
    const options = bars.calls.at(-1)![2] as unknown as { lists: { open(name: string): void } };
    mockCommands.parseFrontmatter.mockClear();
    const tree = MockFileTree.mock.results.at(-1)!.value;
    tree.highlight.mockClear();
    const before = bars.calls.length;
    options.lists.open('申请人');
    await vi.waitFor(() => expect(openListPane).toHaveBeenCalledOnce());
    await new Promise((r) => setTimeout(r, 0));
    return { tree, bars, before, options: openListPane.mock.calls[0][0] as { name: string; onBack(): void; onDeleted(): void; openPage(path: string): void } };
  }
  const pane = (left: boolean) => ({ leave: vi.fn(async () => left), save: vi.fn(async () => left), close: vi.fn(), selectAll: vi.fn(() => true) });

  test('opening a list loads no file, moves no tree row and keeps the chip bar; Back saves and closes it', async () => {
    const list = pane(true);
    const { tree, bars, before, options } = await openOverPage(list);
    expect(options.name).toBe('申请人');
    expect(mockCommands.parseFrontmatter).not.toHaveBeenCalled();
    expect(tree.highlight).not.toHaveBeenCalled();
    expect(bars.calls.length).toBe(before);
    options.onBack();
    await vi.waitFor(() => expect(list.close).toHaveBeenCalledOnce());
    expect(list.leave).toHaveBeenCalledOnce();
    expect(mockCommands.parseFrontmatter).not.toHaveBeenCalled();
  });

  test("Edit > Select All reaches the list and never the page underneath", async () => {
    const { selectWholeDocument } = await import('../cm/select-all');
    vi.mocked(selectWholeDocument).mockClear();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    const list = pane(true);
    const { options } = await openOverPage(list);
    await vi.waitFor(() => expect([...listenCallbacks.keys()]).toContain('menu:edit-select-all'));
    listenCallbacks.get('menu:edit-select-all')!();
    expect(list.selectAll).toHaveBeenCalledOnce();
    expect(selectWholeDocument).not.toHaveBeenCalled();
    options.onBack();
    await vi.waitFor(() => expect(list.close).toHaveBeenCalledOnce());
    listenCallbacks.get('menu:edit-select-all')!();
    expect(selectWholeDocument).toHaveBeenCalledOnce();
    expect(list.selectAll).toHaveBeenCalledOnce();
  });

  test('Edit > Select All with a file-tree row focused selects rows, not the list or the page', async () => {
    const { selectWholeDocument } = await import('../cm/select-all');
    vi.mocked(selectWholeDocument).mockClear();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    const list = pane(true);
    const { tree } = await openOverPage(list);
    await vi.waitFor(() => expect([...listenCallbacks.keys()]).toContain('menu:edit-select-all'));
    tree.selectAllRows.mockReturnValue(true);
    listenCallbacks.get('menu:edit-select-all')!();
    expect(tree.selectAllRows).toHaveBeenCalledOnce();
    expect(list.selectAll).not.toHaveBeenCalled();
    expect(selectWholeDocument).not.toHaveBeenCalled();
  });

  test('another page waits while the list holds text that could not be written', async () => {
    const list = pane(false);
    await openOverPage(list);
    await load('/proj/about.md');
    await vi.waitFor(() => expect(list.leave).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 20));
    expect(mockCommands.parseFrontmatter).not.toHaveBeenCalledWith('/proj/about.md');
    expect(list.close).not.toHaveBeenCalled();
  });

  test('a page with no source file waits too', async () => {
    const list = pane(false);
    await openOverPage(list);
    await listenCallbacks.get('editor:load-source')!({ sourcePath: null, isRoot: false, takeover: null, pending: null });
    expect(list.leave).toHaveBeenCalled();
    expect(list.close).not.toHaveBeenCalled();
  });

  test('another page saves the list and takes it down', async () => {
    const list = pane(true);
    await openOverPage(list);
    await load('/proj/about.md');
    await vi.waitFor(() => expect(mockCommands.parseFrontmatter).toHaveBeenCalledWith('/proj/about.md'));
    expect(list.close).toHaveBeenCalledOnce();
  });

  describe('with the real chip bar', () => {
    beforeEach(async () => {
      vi.stubGlobal('ResizeObserver', class { observe(): void {} disconnect(): void {} });
      const { ChipBar } = await vi.importActual<typeof import('../chip-bar')>('../chip-bar');
      vi.mocked((await import('../chip-bar')).ChipBar)
        .mockImplementation((...args: ConstructorParameters<typeof ChipBar>) => new ChipBar(...args));
    });
    afterEach(() => vi.unstubAllGlobals());

    test.each([['Back', 'onBack'], ['deleting the list', 'onDeleted']] as const)('%s puts the keyboard on the page\'s "Who can read" chip', async (_, way) => {
      const list = pane(true);
      const { options } = await openOverPage(list, { access: '申请人' });
      expect(document.activeElement).toBe(document.body);
      options[way]();
      await vi.waitFor(() => expect(list.close).toHaveBeenCalledOnce());
      await vi.waitFor(() => expect((document.activeElement as HTMLElement).dataset.key).toBe('access'));
    });
  });
});
