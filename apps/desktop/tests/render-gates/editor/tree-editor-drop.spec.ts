/**
 * e2e — tree→editor drop
 *
 * HARNESS ARCHITECTURE NOTE
 * ─────────────────────────
 * The editor test harness renders both the file tree and the CM editor in one
 * webview. In "editor mode" the tree shows only breadcrumbs for the currently
 * open file (no draggable sibling rows). Sibling rows (`.seg.leaf:not(.bc)`)
 * only appear in "dir mode" (folder-mode), which UNMOUNTS the CM editor.
 *
 * Cross-pane HTML5 drag-and-drop — where the user drags a sibling file from
 * the tree onto the open CM editor — happens exclusively in the Tauri
 * multi-webview app: the tree webview fires dragstart, the editor webview
 * receives the drop. The test harness cannot replicate this split because both
 * panes share one DOM.
 *
 * WHAT WE TEST INSTEAD
 * ─────────────────────
 * We test the CONTRACT that the Tauri bridge exploits: in a real drag, the
 * browser sets `dataTransfer['application/x-moss-entries'] = {entryIds:[id]}`
 * and the CM editor's dropExtension converts that to an embed. We verify
 * this contract end-to-end by:
 *
 *   1. Reading a real EntryId from the registry (`__moss_debug.registry`) for
 *      a file that IS registered in the mock tree.
 *   2. Building a DataTransfer with that payload.
 *   3. Dispatching drop on the CM contentDOM — the dropExtension reads the
 *      payload, calls resolveDropEntries(ids), and inserts the embed.
 *   4. Asserting the embed appears in the document.
 *
 * This is as close to a full e2e as the single-webview test harness allows.
 * The full Tauri cross-pane scenario is covered by the jsdom integration test
 * in tree-editor-drop-integration.test.ts.
 *
 * `page.dragAndDrop()` does drive the HTML5 DnD pipeline (file-tree-drive.spec.ts
 * reaches the tree's `drop` listener with it on both engines). This spec
 * injects synthetic DragEvents with a DataTransfer
 * payload via `page.evaluate()`, which exercises the same DOM handler code.
 */

import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL, inSite, pageName, PICTURES } from '../mock-site';

test.describe('tree→editor drop (e2e)', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto(ARTICLE_URL);
    // Wait for the CM editor and the registry to be available
    await page.waitForSelector('.cm-editor', { timeout: 8000 });
    await page.waitForSelector('.cm-content', { timeout: 8000 });
    // Wait for __moss_debug.registry to be populated (init runs async)
    await page.waitForFunction(() => {
      const w = window as Window & { __moss_debug?: { registry?: { getByPath?: unknown } } };
      return typeof w.__moss_debug?.registry?.getByPath === 'function';
    }, { timeout: 6000 });
  });

  test('drop event with x-moss-entries payload inserts a page embed into CM editor', async ({ page }) => {
    // This is the core end-to-end contract test:
    //   dataTransfer['application/x-moss-entries'] = {entryIds:[id]}
    //   + drop on .cm-content
    //   → `![[stem]]` inserted: a page is a wikilink embed, while pictures, video
    //     and audio keep `![](path)` (covered by cm-drop.test.ts too)
    //
    // Step 1: look up an EntryId from the live registry for a sibling file.
    // Step 2: build a DataTransfer, dispatch dragover + drop on .cm-content.
    // Step 3: wait for the embed in the doc text.

    const result = await page.evaluate((sibling): { dropped: true } | { error: string } => {
      const w = window as Window & {
        __moss_debug?: { registry?: { getByPath(path: string): number | null | undefined } };
      };
      const entryId = w.__moss_debug!.registry!.getByPath(sibling);
      if (entryId == null) return { error: `${sibling} is not in the registry` };

      // ── Step 2: dispatch drop on .cm-content ────────────────────────────
      const cmContent = document.querySelector<HTMLElement>('.cm-content');
      if (!cmContent) return { error: 'no .cm-content — CM editor not mounted' };

      const payload = JSON.stringify({ entryIds: [entryId] });

      // jsdom-style DataTransfer shim — use the real DataTransfer in Chromium
      let dt: DataTransfer;
      try {
        dt = new DataTransfer();
        dt.setData('application/x-moss-entries', payload);
      } catch {
        return { error: 'DataTransfer not available in this browser context' };
      }

      const rect = cmContent.getBoundingClientRect();
      const cx = rect.left + 20;
      const cy = rect.top + 20;

      cmContent.dispatchEvent(new DragEvent('dragover', {
        bubbles: true, cancelable: true, dataTransfer: dt, clientX: cx, clientY: cy,
      }));
      cmContent.dispatchEvent(new DragEvent('drop', {
        bubbles: true, cancelable: true, dataTransfer: dt, clientX: cx, clientY: cy,
      }));

      return { dropped: true };
    }, inSite(PICTURES));

    if ('error' in result) {
      throw new Error(`tree→editor drop e2e failed: ${result.error}`);
    }

    // The embed is written once the engine has answered for its destination,
    // so the insert lands after the drop event returns.
    await expect
      .poll(() => page.evaluate(() =>
        Array.from(document.querySelectorAll('.cm-line'), (el) => el.textContent ?? '').join('\n')))
      .toContain(`![[${pageName(PICTURES)}]]`);
  });
});
