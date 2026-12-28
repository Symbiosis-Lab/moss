/**
 * A new page made while the editor is still moving to another file lands in
 * that file's folder, not the one the tree's create anchor still points at.
 * The anchor moves at the end of loadFile(); the address moves at its start.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { loadEditorOnce } from '../../__tests__/helpers/load-editor-once';

async function bootEditorMain() {
  // A fresh host per boot, as the editor webview loads it; the bus records emits.
  const { resetTestHost, recordingBus } = await import("../../__tests__/helpers/test-host");
  resetTestHost();
  const { host } = await import("../../host");
  host.bus = recordingBus(mockEmit, (name, handler) => listenCallbacks.set(name, handler as Function));
  host.onFileDrop = mockOnWebviewDragDrop;
  return import('../editor-main');
}

// ── Hoisted mocks ────────────────────────────────────────────────────────
const { mockCommands, listenCallbacks, MockFileTree } = vi.hoisted(() => {
  const listenCallbacks = new Map<string, Function>();
  const ok = (data: unknown = null) => vi.fn().mockResolvedValue({ status: 'ok', data });
  const mockCommands = {
    pageFacts: ok({ position: null, auto: {} }),
    takePendingStarterPicker: vi.fn().mockResolvedValue(false),
    getSchema: ok({ fields: [] }),
    getProjectPath: ok('/proj'),
    resolvePageSource: ok({ source_path: null, takeover: null }),
    editorBootstrap: vi.fn().mockResolvedValue({
      status: 'ok',
      data: { schema: { fields: [] }, project_path: '/proj', initial_file: null, root_name: 'proj' },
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
    closeEditOverlay: vi.fn().mockReturnValue(true),
    setPageFacts: vi.fn(), render: vi.fn(), destroy: vi.fn(), getValues: vi.fn().mockReturnValue({}),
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
vi.mock('../file-viewer');
vi.mock('../tree', async (orig) => ({ ...(await orig<object>()), FileTree: MockFileTree }));
vi.mock('../folder-mode/folder-mode', async (orig) => ({
  ...(await orig<object>()),
  mountFolderMode: vi.fn(),
  unmountFolderMode: vi.fn(),
  isFolderModeMounted: vi.fn().mockReturnValue(false),
}));

await loadEditorOnce();

describe('editor-main new page during a file switch', () => {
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
      };
    });
    Object.defineProperty(window, 'location', {
      value: { ...originalLocation, search: '?is_root=1' },
      writable: true,
    });
  });

  afterEach(() => {
    Object.defineProperty(window, 'location', { value: originalLocation, writable: true });
    vi.restoreAllMocks();
  });

  test('a page made while the preview moves to zh-hans/index.md lands in zh-hans', async () => {
    const parsed = { status: 'ok', data: { frontmatter: { title: 'Hi' }, body: '# Hi' } };
    let release!: (v: unknown) => void;
    mockCommands.parseFrontmatter.mockImplementation((p: string) =>
      p === '/proj/zh-hans/index.md'
        ? new Promise((resolve) => { release = resolve; })
        : Promise.resolve(parsed));

    await bootEditorMain();
    await vi.waitFor(() => expect(listenCallbacks.has('editor:load-source')).toBe(true));
    const loadSource = listenCallbacks.get('editor:load-source')!;
    await loadSource({ sourcePath: '/proj/index.md', isDir: false });

    // The switch parks on its parse; the address has already moved.
    void loadSource({ sourcePath: '/proj/zh-hans/index.md', isDir: false });
    await vi.waitFor(() => expect(release, JSON.stringify(mockCommands.parseFrontmatter.mock.calls)).toBeTypeOf('function'));
    listenCallbacks.get('editor:request-new-page')!();

    release(parsed);
    await vi.waitFor(() => expect(mockCommands.createFiles).toHaveBeenCalled());
    expect(mockCommands.createFiles.mock.calls[0][0][0].dir).toBe('/proj/zh-hans');
  });
});
