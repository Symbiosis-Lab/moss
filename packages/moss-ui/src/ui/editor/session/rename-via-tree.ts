// The one rename the heading and the create flow both issue. With a tree it
// goes through `commitRename`, which registers the move; without one it
// registers the move itself, so no rename runs unregistered.

import { engine } from '../../engine';
import { toRelative } from '../path-domain';
import type { PendingRenames } from './pending-renames';

export interface RenameTree {
  renameThroughTree(oldAbs: string, newAbs: string): Promise<void>;
}

export type RenameResult = { status: 'ok'; data: null } | { status: 'error'; error: string };

export function createRenameViaTree(deps: {
  tree: () => RenameTree | null;
  moves: PendingRenames;
  projectRoot: () => string | null;
}): (oldAbs: string, newAbs: string) => Promise<RenameResult> {
  return async (oldAbs, newAbs) => {
    const tree = deps.tree();
    try {
      if (tree) {
        await tree.renameThroughTree(oldAbs, newAbs);
      } else {
        // Always the link-updating command: the plain rename skips reference rewriting.
        const root = deps.projectRoot() ?? '';
        const pair = { from: toRelative(oldAbs, root), to: toRelative(newAbs, root) };
        const result = await deps.moves.during([pair], () => engine.renameEntryWithRefs(oldAbs, newAbs), (r) => r.status === 'ok');
        if (result.status !== 'ok') return { status: 'error', error: result.error };
      }
      return { status: 'ok', data: null };
    } catch (e) {
      return { status: 'error', error: e instanceof Error ? e.message : String(e) };
    }
  };
}
