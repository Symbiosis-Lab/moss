/**
 * The commit-hold / flush / reload ordering a rename, move and undo wrap
 * their backend call in (edit-session.ts commitRename, ops.ts moveEntriesTo,
 * rename-toast.ts performRenameUndo). A dirty page whose links the commit
 * rewrites must not have its stale buffer autosaved back over the rewrite,
 * and the commit's own content change to an open file must reach the buffer
 * once the commit settles, since the rename lifecycle event is a path change
 * only.
 *
 * These assert the mechanism (call order, and the hold's span across the
 * in-flight command) rather than driving a real CM6 buffer. The span opens
 * before the flush: a keystroke landing while the flush's own IPC is in
 * flight would otherwise arm an autosave nothing then cancels. It stays open
 * for the whole round trip, and the reload runs before it closes.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';
import { installPointerEventPolyfill, enterDirMode, priv, dir, file } from './test-helpers';

installPointerEventPolyfill();

const {
  mockListTree, mockGetProjectPath, mockRenameEntryWithRefs, mockMoveEntries, mockUndoRename,
} = vi.hoisted(() => ({
  mockListTree: vi.fn(),
  mockGetProjectPath: vi.fn(),
  mockRenameEntryWithRefs: vi.fn(),
  mockMoveEntries: vi.fn(),
  mockUndoRename: vi.fn(),
}));

vi.mock('../../../engine', () => ({
  engine: {
    listTree: mockListTree,
    getProjectPath: mockGetProjectPath,
    renameEntryWithRefs: mockRenameEntryWithRefs,
    moveEntries: mockMoveEntries,
    undoRename: mockUndoRename,
    copyFilesToProject: vi.fn(),
    deleteEntry: vi.fn(),
    revealEntry: vi.fn(),
    duplicateEntry: vi.fn(),
    createFiles: vi.fn(),
    createFolder: vi.fn(),
    resolveUrlForFile: vi.fn().mockResolvedValue({ status: 'ok', data: '/' }),
  },
}));

const { mockShowAck } = vi.hoisted(() => ({ mockShowAck: vi.fn() }));
vi.mock("../../../shared/ui/toast/toast-manager", () => ({
  showAck: mockShowAck,
  showToast: vi.fn(),
}));


if (typeof globalThis.CSS === 'undefined') {
  (globalThis as unknown as { CSS: { escape(s: string): string } }).CSS = {
    escape: (s: string) => s.replace(/(["\\])/g, '\\$1'),
  };
}

import { FileTree } from '../controller';
import { EntryRegistry } from '../../entry-registry';
import { PendingRenames } from '../../session/pending-renames';

/** Hooks whose `moves` span reports through `setCommitHold`, the way editor-main's 'commit' hold reads it. */
function hooksWithHold(flushPendingSave: () => Promise<unknown>, setCommitHold: (held: boolean) => void, reloadActiveFileFromDisk: () => Promise<void>) {
  const moves = new PendingRenames();
  moves.subscribe(() => setCommitHold(moves.isOpen));
  return { flushPendingSave, moves, reloadActiveFileFromDisk };
}

const ROOT = '/Users/me/Sites/vault';

function makeTree(files: string[]) {
  return dir(ROOT, files.map((name) => file(`${ROOT}/${name}`)), { name: 'vault' });
}

/** A deferred value: resolves only when `settle` is called, so a test can
 *  observe what happened WHILE the backend call was still in flight. */
function deferred<T>() {
  let settle!: (v: T) => void;
  const promise = new Promise<T>((resolve) => { settle = resolve; });
  return { promise, settle };
}

const okSummary = { moved: [{ old_path: 'a.md', new_path: 'b.md', is_dir: false }], edited_link_count: 0, edited_pages: [], skipped_pages: [], in_cloud_pages: [], undo_id: 'undo-1' };

describe('editor commit hooks: commit hold, flush and reload ordering', () => {
  let registry: EntryRegistry;
  let fileTree: FileTree;
  let container: HTMLElement;
  let hooks: { flushPendingSave: ReturnType<typeof vi.fn>; setCommitHold: ReturnType<typeof vi.fn>; reloadActiveFileFromDisk: ReturnType<typeof vi.fn> };
  let calls: string[];

  beforeEach(async () => {
    vi.clearAllMocks();
    calls = [];
    hooks = {
      flushPendingSave: vi.fn(async () => { calls.push('flushPendingSave'); }),
      setCommitHold: vi.fn((held: boolean) => { calls.push(`hold:${held}`); }),
      reloadActiveFileFromDisk: vi.fn(async () => { calls.push('reloadActiveFileFromDisk'); }),
    };
    mockGetProjectPath.mockResolvedValue({ status: 'ok', data: ROOT });
    mockListTree.mockResolvedValue({ status: 'ok', data: makeTree(['a.md', 'b.md']) });

    registry = new EntryRegistry();
    fileTree = new FileTree(registry, undefined, hooksWithHold(hooks.flushPendingSave, hooks.setCommitHold, hooks.reloadActiveFileFromDisk));
    container = document.createElement('div');
    document.body.appendChild(container);
    await fileTree.mount(container, ROOT, false);
    enterDirMode(fileTree);
  });

  test('a rename holds, flushes, calls the command, reloads, then releases — in that order', async () => {
    mockRenameEntryWithRefs.mockImplementation(async () => {
      calls.push('renameEntryWithRefs');
      return { status: 'ok', data: okSummary };
    });

    await fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`);

    expect(calls).toEqual([
      'hold:true',
      'flushPendingSave',
      'renameEntryWithRefs',
      'reloadActiveFileFromDisk',
      'hold:false',
    ]);
  });

  test('the hold is still engaged while the rename command is in flight — nothing a keystroke could lose slips through', async () => {
    const held = deferred<{ status: 'ok'; data: typeof okSummary }>();
    mockRenameEntryWithRefs.mockReturnValue(held.promise);

    const rename = fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`);
    await Promise.resolve();
    await Promise.resolve();

    expect(hooks.setCommitHold).toHaveBeenLastCalledWith(true);
    expect(hooks.setCommitHold).not.toHaveBeenCalledWith(false);

    held.settle({ status: 'ok', data: okSummary });
    await rename;

    expect(hooks.setCommitHold).toHaveBeenLastCalledWith(false);
  });

  test('a rename that fails still releases the hold (no stuck read-only editor)', async () => {
    mockRenameEntryWithRefs.mockImplementation(async () => {
      calls.push('renameEntryWithRefs');
      return { status: 'error', error: 'disk full' };
    });

    await expect(fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`)).rejects.toThrow('disk full');

    expect(calls).toEqual(['hold:true', 'flushPendingSave', 'renameEntryWithRefs', 'hold:false']);
    expect(hooks.reloadActiveFileFromDisk).not.toHaveBeenCalled();
  });

  test('a batch move holds, flushes, calls the command, reloads, then releases — in that order', async () => {
    mockMoveEntries.mockImplementation(async () => {
      calls.push('moveEntries');
      return { status: 'ok', data: okSummary };
    });

    const ops = priv<{ ops: { moveEntriesTo(paths: string[], targetDirRel: string): Promise<{ status: string }> } }>(fileTree).ops;
    const result = await ops.moveEntriesTo([`${ROOT}/a.md`], '');
    expect(result.status).toBe('ok');

    expect(calls).toEqual([
      'hold:true',
      'flushPendingSave',
      'moveEntries',
      'reloadActiveFileFromDisk',
      'hold:false',
    ]);
  });

  test('undo holds, flushes, calls undoRename, reloads, then releases — in that order', async () => {
    // edited_link_count > 0 so the toast (and its Undo action) actually shows.
    const editedSummary = { ...okSummary, edited_link_count: 1, edited_pages: ['b.md'] };
    mockRenameEntryWithRefs.mockResolvedValue({ status: 'ok', data: editedSummary });
    mockUndoRename.mockImplementation(async () => {
      calls.push('undoRename');
      return { status: 'ok', data: { restored_files: ['a.md'], skipped: [] } };
    });

    await fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`);
    expect(mockShowAck).toHaveBeenCalledTimes(1);
    const [, options] = mockShowAck.mock.calls[0];
    calls.length = 0; // isolate the undo's own sequence from the forward rename's

    options.actions[0].onClick();
    await vi.waitFor(() => expect(mockUndoRename).toHaveBeenCalledTimes(1));
    // The hold cycles once more (true, then false) inside performRenameUndo,
    // after runAction's microtasks settle.
    await vi.waitFor(() => expect(calls).toContain('hold:false'));

    expect(calls).toEqual([
      'hold:true',
      'flushPendingSave',
      'undoRename',
      'reloadActiveFileFromDisk',
      'hold:false',
    ]);
  });

  test('an undo that itself skips stale pages names them in a toast', async () => {
    const editedSummary = { ...okSummary, edited_link_count: 1, edited_pages: ['b.md'] };
    mockRenameEntryWithRefs.mockResolvedValue({ status: 'ok', data: editedSummary });
    mockUndoRename.mockResolvedValue({
      status: 'ok',
      data: { restored_files: [], skipped: [{ file: 'c.md', reason: 'reference text changed since the rename' }] },
    });

    await fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`);
    const onUndoClick = mockShowAck.mock.calls[0][1].actions[0].onClick as () => void;
    mockShowAck.mockClear();

    onUndoClick();
    await vi.waitFor(() => expect(mockShowAck).toHaveBeenCalledTimes(1));
    const [message] = mockShowAck.mock.calls[0];
    expect(message).toContain('c.md');
  });
});

/**
 * The commit hold engages BEFORE `flushPendingSave`, not after: a keystroke
 * landing while the flush's own IPC is in flight would arm an autosave
 * debounce nothing then cancels, and it could clobber the commit's rewrite.
 * This drives the real `commitRename` with fake timers, so it is sensitive
 * to the source order in edit-session.ts. `typeIntoOpenBuffer`'s hold check
 * stands in for editor-main.ts's read-only CM6 and its save guard.
 */
describe('a keystroke during the flush cannot outlive the commit hold (fake timers)', () => {
  let registry: EntryRegistry;
  let fileTree: FileTree;
  let container: HTMLElement;

  beforeEach(async () => {
    vi.clearAllMocks();
    mockGetProjectPath.mockResolvedValue({ status: 'ok', data: ROOT });
    mockListTree.mockResolvedValue({ status: 'ok', data: makeTree(['a.md', 'b.md']) });
    registry = new EntryRegistry();
    container = document.createElement('div');
    document.body.appendChild(container);
  });

  afterEach(() => {
    vi.useRealTimers();
    container.remove();
  });

  test('a rename: a debounce armed while flushPendingSave is in flight never writes', async () => {
    let held = false;
    const writes: string[] = [];
    let content = 'pre-commit content';
    let debounceTimer: ReturnType<typeof setTimeout> | null = null;

    function typeIntoOpenBuffer(text: string): void {
      content = text;
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        debounceTimer = null;
        if (!held) writes.push(content);
      }, 800);
    }

    const flushGate = deferred<void>();
    const hooks = {
      flushPendingSave: vi.fn(async () => { await flushGate.promise; }),
      setCommitHold: vi.fn((h: boolean) => { held = h; }),
      reloadActiveFileFromDisk: vi.fn(async () => {}),
    };

    fileTree = new FileTree(registry, undefined, hooksWithHold(hooks.flushPendingSave, hooks.setCommitHold, hooks.reloadActiveFileFromDisk));
    await fileTree.mount(container, ROOT, false);
    enterDirMode(fileTree);

    const heldCommand = deferred<{ status: 'ok'; data: typeof okSummary }>();
    mockRenameEntryWithRefs.mockReturnValue(heldCommand.promise);

    vi.useFakeTimers();
    try {
      const rename = fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/renamed.md`);
      await vi.advanceTimersByTimeAsync(0); // let commitRename reach the (pending) flush

      // The keystroke: lands while flushPendingSave's own IPC is in flight.
      typeIntoOpenBuffer('typed during the commit');

      await vi.advanceTimersByTimeAsync(900); // the debounce tries to fire
      flushGate.settle();
      heldCommand.settle({ status: 'ok', data: okSummary });
      await rename;
    } finally {
      vi.useRealTimers();
    }

    expect(hooks.setCommitHold).toHaveBeenCalledWith(true);
    expect(writes).toEqual([]); // the debounce never wrote — the hold was already up
  });
});

describe('a page moved while a save and a watcher event arrive', () => {
  test('keeps the page: the listing mid-move carries its identity to the new path, and the hold and echo guard stay up', async () => {
    const registry = new EntryRegistry();
    const moves = new PendingRenames();
    const holds: boolean[] = [];
    moves.subscribe(() => holds.push(moves.isOpen));
    mockGetProjectPath.mockResolvedValue({ status: 'ok', data: ROOT });
    mockListTree.mockResolvedValue({ status: 'ok', data: makeTree(['a.md', 'posts']) });
    const fileTree = new FileTree(registry, undefined, {
      flushPendingSave: async () => {},
      moves,
      reloadActiveFileFromDisk: async () => {},
    });
    const container = document.createElement('div');
    document.body.appendChild(container);
    await fileTree.mount(container, ROOT, false);
    enterDirMode(fileTree);
    const id = registry.getByPath('a.md')!;
    registry.setActive(id);

    const command = deferred<{ status: 'ok'; data: typeof okSummary }>();
    mockRenameEntryWithRefs.mockReturnValue(command.promise);
    const rename = fileTree.renameThroughTree(`${ROOT}/a.md`, `${ROOT}/posts/a.md`);
    await vi.waitFor(() => expect(mockRenameEntryWithRefs).toHaveBeenCalled());

    // The watcher's refresh lists the file at its new path, with a new inode
    // (the rewrite), before the command returns.
    mockListTree.mockResolvedValue({
      status: 'ok',
      data: dir(ROOT, [dir(`${ROOT}/posts`, [file(`${ROOT}/posts/a.md`, { file_id: 'rewritten' })])], { name: 'vault' }),
    });
    await priv<{ refresh: { refreshTree(): Promise<unknown> } }>(fileTree).refresh.refreshTree();

    // A save would be refused (the span is open), and the watcher's echo is swallowed.
    expect(moves.isOpen).toBe(true);
    expect(moves.swallows(['posts/a.md'], [['a.md', 'posts/a.md']])).toBe(true);
    // The page is kept, at its new path, under the same identity.
    expect(registry.getByPath('posts/a.md')).toBe(id);
    expect(registry.activeEntryId).toBe(id);

    command.settle({ status: 'ok', data: { ...okSummary, moved: [{ old_path: 'a.md', new_path: 'posts/a.md', is_dir: false }] } });
    await rename;
    expect(holds).toEqual([true, false]);
  });
});
