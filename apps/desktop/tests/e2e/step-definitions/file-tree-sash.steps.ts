/**
 * Step definitions for the file-tree sash-model drag interactions
 * (file-tree-sash.feature).
 *
 * The editor's file tree lives in its own native webview (title "moss
 * Editor", url tauri://localhost/editor/editor.html...), addressable as a
 * separate WebDriver window handle alongside the main "moss" window and the
 * launcher. Every step here that touches the tree first switches into that
 * window; steps that toggle the panel itself (open/close via the titlebar
 * Edit button) switch back to the main window first.
 */
import { Given, When, Then, After } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as fs from 'fs';
import { INDEX_FILE } from './common.steps.js';
import { MAIN_WINDOW_URL } from '../helpers/preview-switch';

let indexFileRemoved = false;

async function isEditorOpenInMainWindow(): Promise<boolean> {
  return await browser.execute(() => {
    const container = document.querySelector('.moss-preview-container');
    return container?.classList.contains('action-panel-open') ?? false;
  });
}

async function clickEditButton(): Promise<void> {
  await browser.execute(() => {
    (document.getElementById('moss-edit-button') as HTMLElement | null)?.click();
  });
}

export async function switchToMainWindow(): Promise<void> {
  const handles = await browser.getWindowHandles();
  for (const h of handles) {
    await browser.switchToWindow(h);
    const title = await browser.getTitle();
    const url = await browser.getUrl();
    if (title === 'moss' && url === MAIN_WINDOW_URL) return;
  }
  throw new Error('main webview window not found');
}

export async function switchToEditorWindow(): Promise<void> {
  const handles = await browser.getWindowHandles();
  for (const h of handles) {
    await browser.switchToWindow(h);
    const title = await browser.getTitle();
    if (title === 'moss Editor') return;
  }
  throw new Error('editor webview window not found');
}

/**
 * Close the editor panel if open, then reopen it fresh. Every editor open
 * this suite exercises is a warm reopen (the action-panel webview is a
 * persistent shell) so `collapseForReopen()` always wipes
 * `overrides` and parks at minimum height — this is what makes each
 * scenario start from a genuinely empty open-forest instead of leaking the
 * previous scenario's opened folders.
 */
export async function reopenEditorPanel(): Promise<void> {
  await switchToMainWindow();
  if (await isEditorOpenInMainWindow()) {
    await clickEditButton();
    await browser.waitUntil(async () => !(await isEditorOpenInMainWindow()), {
      timeout: 10000,
      timeoutMsg: 'editor panel did not close',
    });
  }
  await clickEditButton();
  await browser.waitUntil(async () => isEditorOpenInMainWindow(), {
    timeout: 10000,
    timeoutMsg: 'editor panel did not open',
  });
  await switchToEditorWindow();
  // Let the editor bootstrap (listTree + resolveAndApplyRootSurface) settle.
  await browser.pause(800);
}

async function getDividerRect(): Promise<{ centerX: number; centerY: number }> {
  const rect = await browser.execute(() => {
    const divider = document.getElementById('divider');
    if (!divider) return null;
    const r = divider.getBoundingClientRect();
    return { centerX: r.left + r.width / 2, centerY: r.top + r.height / 2 };
  });
  if (!rect) throw new Error('#divider not found in the editor webview');
  return rect;
}

async function openRowCount(): Promise<number> {
  return await browser.execute(
    () => document.querySelectorAll('.nav-body [data-path]:not(.bc), .nav-body .nav-state-row').length,
  );
}

/**
 * Every path currently open — body rows AND breadcrumb-ancestor levels. Both
 * render with `aria-expanded="true"` (mkSeg sets it for any folder segment,
 * .nav-body or .nav-bc-strip alike), so this scopes to the whole #nav-surface
 * rather than just `.nav-body`. Scoping to `.nav-body` alone missed every
 * level a drag-fill gesture opens (rule 3 opens ancestors on the active path,
 * which render in the breadcrumb strip, not the body), which made the "open
 * folders unchanged" assertions compare [] to [] — vacuously true regardless
 * of what the gesture actually did.
 */
async function openFolderPaths(): Promise<string[]> {
  return await browser.execute(() =>
    Array.from(document.querySelectorAll<HTMLElement>('#nav-surface [data-path][aria-expanded="true"]'))
      .map((el) => el.dataset.path || '')
      .sort(),
  );
}

/** Minimum sash height (breadcrumb-only, no tree rows) — TITLEBAR_H, mirrored
 *  from tree/spine-projection.ts's navH(0) since e2e specs can't import it. */
const MIN_SASH_HEIGHT_PX = 48;

async function wrapperHeightPx(): Promise<number> {
  return await browser.execute(() => document.getElementById('nav-surface')?.getBoundingClientRect().height ?? 0);
}

/** Start a drag gesture (pointerdown + move) WITHOUT releasing — a later
 *  step (`I release the file-tree divider`) sends the `up`. WebDriver input
 *  device state persists across separate `.perform()` calls within a
 *  session, so splitting a drag across Gherkin steps is safe. */
async function dragDividerBy(deltaY: number): Promise<void> {
  const rect = await getDividerRect();
  const x = Math.round(rect.centerX);
  const startY = Math.round(rect.centerY);
  const endY = Math.round(startY + deltaY);
  await browser
    .action('pointer')
    .move({ duration: 0, x, y: startY })
    .down({ button: 0 })
    .pause(50)
    .move({ duration: 150, x, y: endY })
    .perform();
  await browser.pause(200);
}

async function releaseDivider(): Promise<void> {
  await browser.action('pointer').up({ button: 0 }).perform();
  await browser.pause(300);
}

Given('the editor panel is open', async function () {
  await reopenEditorPanel();
});

Given('the file tree is parked at minimum height', async function () {
  // Key this on the wrapper's actual geometry (collapsed is not a
  // state — a rows-as-collapsed inference is a known trap). A degenerate open level renders a state
  // row instead of zero rows, so `openRowCount() === 0` no longer implies
  // "parked" even in the non-degenerate case this Given targets.
  if ((await wrapperHeightPx()) > MIN_SASH_HEIGHT_PX) {
    const divider = await $('#divider');
    await divider.doubleClick();
    await browser.pause(300);
  }
  await browser.waitUntil(async () => (await wrapperHeightPx()) <= MIN_SASH_HEIGHT_PX, {
    timeout: 5000,
    timeoutMsg: 'file tree did not park at minimum height',
  });
});

Given('the site\'s root index file is temporarily removed', async function () {
  if (fs.existsSync(INDEX_FILE)) {
    fs.renameSync(INDEX_FILE, `${INDEX_FILE}.e2e-bak`);
    indexFileRemoved = true;
  }
});

Given('the editor panel is reopened at the site root', async function () {
  await reopenEditorPanel();
});

After({ tags: '@generated-home' }, async function () {
  if (indexFileRemoved && fs.existsSync(`${INDEX_FILE}.e2e-bak`)) {
    fs.renameSync(`${INDEX_FILE}.e2e-bak`, INDEX_FILE);
    indexFileRemoved = false;
  }
});

When('I drag the file-tree divider down by {int} pixels', async function (pixels: number) {
  await dragDividerBy(pixels);
});

When('I drag the file-tree divider up by {int} pixels', async function (pixels: number) {
  // Capture the pre-drag baseline for the "unchanged"/"shrunk" assertions
  // that follow, then start a fresh gesture moving upward.
  (this as any).__preDragUpHeight = await wrapperHeightPx();
  (this as any).__preDragUpFolders = await openFolderPaths();
  await dragDividerBy(-pixels);
});

When('I release the file-tree divider', async function () {
  (this as any).__preReleaseFolders = await openFolderPaths();
  await releaseDivider();
});

Then('the file tree should show at least one open row', async function () {
  const count = await openRowCount();
  console.log(`[file-tree-sash] open row count: ${count}`);
  expect(count).toBeGreaterThan(0);
  // Checkpoint used by later "unchanged" assertions in the same scenario.
  (this as any).__openFoldersCheckpoint = await openFolderPaths();
});

Then('the file tree should still show at least one open row', async function () {
  const count = await openRowCount();
  console.log(`[file-tree-sash] open row count after release: ${count}`);
  expect(count).toBeGreaterThan(0);
});

Then('the file tree open folders should be unchanged by the release', async function () {
  const before = (this as any).__preReleaseFolders as string[];
  const after = await openFolderPaths();
  expect(after).toEqual(before);
});

Then('the file tree wrapper height should have shrunk', async function () {
  const before = (this as any).__preDragUpHeight as number;
  const after = await wrapperHeightPx();
  console.log(`[file-tree-sash] wrapper height before=${before} after=${after}`);
  expect(after).toBeLessThan(before);
});

Then('the file tree open folders should be unchanged by the drag', async function () {
  const before = (this as any).__preDragUpFolders as string[];
  const after = await openFolderPaths();
  expect(after).toEqual(before);
});
