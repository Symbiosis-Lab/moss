import { describe, it, expect, vi } from 'vitest';

vi.mock('../../../engine', () => ({ engine: { renameEntryWithRefs: vi.fn() } }));

import { engine } from '../../../engine';
import { PendingRenames } from '../pending-renames';
import { createRenameViaTree } from '../rename-via-tree';

describe('createRenameViaTree without a tree', () => {
  it('still registers the move while the link-updating command runs', async () => {
    const moves = new PendingRenames();
    const seen: boolean[] = [];
    vi.mocked(engine.renameEntryWithRefs).mockImplementation(async () => {
      seen.push(moves.isInFlight('a.md') && moves.isInFlight('b.md') && moves.isOpen);
      return { status: 'ok', data: {} } as never;
    });
    const rename = createRenameViaTree({ tree: () => null, moves, projectRoot: () => '/root' });

    expect(await rename('/root/a.md', '/root/b.md')).toEqual({ status: 'ok', data: null });
    expect(seen).toEqual([true]);
  });

  it('reports a refusal and leaves nothing registered', async () => {
    const moves = new PendingRenames();
    vi.mocked(engine.renameEntryWithRefs).mockResolvedValue({ status: 'error', error: 'refused' } as never);
    const rename = createRenameViaTree({ tree: () => null, moves, projectRoot: () => '/root' });

    expect(await rename('/root/a.md', '/root/b.md')).toEqual({ status: 'error', error: 'refused' });
    expect(moves.isInFlight('b.md')).toBe(false);
    expect(moves.isOpen).toBe(false);
  });
});

describe('createRenameViaTree with a tree', () => {
  it('renames through the tree and leaves the move registration to it', async () => {
    const moves = new PendingRenames();
    const during = vi.spyOn(moves, 'during');
    const renameThroughTree = vi.fn(async () => {});
    const rename = createRenameViaTree({ tree: () => ({ renameThroughTree }), moves, projectRoot: () => '/root' });
    const result = await rename('/root/a.md', '/root/b.md');
    expect(result).toEqual({ status: 'ok', data: null });
    expect(renameThroughTree).toHaveBeenCalledWith('/root/a.md', '/root/b.md');
    expect(during).not.toHaveBeenCalled();
  });
});
