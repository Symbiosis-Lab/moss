import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { expect, it } from 'vitest';

/**
 * Only `overlay-layer.ts` adds a floating element to `body`, so nothing floats
 * without the placement that holds it inside the window. It cannot see an
 * absolutely placed box inside a component; the `overlay-edge` render gate
 * measures those.
 */
const REPO = resolve(__dirname, '../../../..');
const ROOTS = ['apps/desktop/app', 'packages/moss-ui/src'];
const OWNER = 'packages/moss-ui/src/ui/shared/overlay-layer.ts';

/** Overlays still to move onto the shared layer. This list only shrinks. */
const PENDING = [
  'apps/desktop/app/login-failure-overlay.ts',
  'apps/desktop/app/settings/settings-modal.ts',
  'packages/moss-ui/src/browser/device-panel.ts',
  'packages/moss-ui/src/ui/editor/cm-comment.ts',
  'packages/moss-ui/src/ui/editor/cm-slash-menu.ts',
  'packages/moss-ui/src/ui/editor/cm/block-options.ts',
  'packages/moss-ui/src/ui/editor/cm/embed/popover/popover-shell.ts',
  'packages/moss-ui/src/ui/editor/editor-main.ts',
  'packages/moss-ui/src/ui/editor/overlay.ts',
  'packages/moss-ui/src/ui/shared/ui/base-modal.ts',
  'packages/moss-ui/src/ui/shared/ui/ctx-menu.ts',
  'packages/moss-ui/src/ui/shared/ui/input-popover.ts',
];

/** Things on `body` that are not overlays, and why. */
const NOT_OVERLAYS: Record<string, string> = {
  'apps/desktop/app/divider.ts': 'a shield that holds the pointer during a drag',
  'apps/desktop/app/editor/closing-drop.ts': 'a drop target laid over the closing editor',
  'apps/desktop/app/platform/upload.ts': 'a hidden file input',
  'apps/desktop/app/shared/csv.ts': 'a download link',
  'packages/moss-ui/src/browser/upload.ts': 'a hidden file input',
  'packages/moss-ui/src/ui/editor/edge-restore.ts': 'a strip fixed along the window edge',
  'packages/moss-ui/src/ui/editor/tree/dnd.ts': 'the row under the pointer during a drag',
  'packages/moss-ui/src/ui/preview/marks/frame-overlay.ts': 'a layer the size of the preview frame',
  'packages/moss-ui/src/ui/preview/navigation-manager.ts': 'a hidden probe',
};

const ADDS_TO_BODY = /\b(?:document|doc|ownerDocument)\.body\.(?:append|appendChild|prepend|insertBefore|insertAdjacentElement)\(/;

it('a floating element reaches body only through the overlay layer', () => {
  const found = ROOTS.flatMap((root) =>
    readdirSync(join(REPO, root), { recursive: true, withFileTypes: true })
      .filter((f) => f.isFile() && /\.tsx?$/.test(f.name) && !/\.test\.tsx?$/.test(f.name))
      .map((f) => join(f.parentPath, f.name))
      .filter((path) => !/__tests__|node_modules/.test(path))
      .filter((path) => ADDS_TO_BODY.test(readFileSync(path, 'utf8')))
      .map((path) => relative(REPO, path))
  ).sort();
  expect(found, 'use mountOverlay and placeOverlay, or delete the line of a file that now does')
    .toEqual([OWNER, ...PENDING, ...Object.keys(NOT_OVERLAYS)].sort());
});
