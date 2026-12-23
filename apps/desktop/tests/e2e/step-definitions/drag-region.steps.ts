/**
 * Window drag-region step definitions.
 *
 * Verifies the allowlist model in the REAL app webview: window drag is opt-in
 * via the `data-tauri-drag-region` attribute, and Tauri matches the exact
 * mousedown target — so only bare titlebar surfaces carry it, while the nav pill
 * and the advisory/progress cluster never do (and therefore can never drag the
 * window, regardless of what dynamic content mounts inside them).
 *
 * We assert the attribute's presence/absence rather than performing a physical
 * window drag: on the headless xvfb CI there is no real window manager, so a
 * "did the window move" check would be flaky, whereas the attribute IS the whole
 * mechanism that decides draggability under Tauri's exact-target handler.
 */

import { Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';

const DRAG_ATTR = 'data-tauri-drag-region';

/** Wait for `selector` to exist, then report whether it carries the drag attribute.
 *  Returns null only if the element never appears (treated as a failure by callers,
 *  since every selector here names chrome that must exist). */
async function hasDragAttr(selector: string): Promise<boolean | null> {
  try {
    await browser.waitUntil(
      async () => browser.execute((sel) => !!document.querySelector(sel), selector),
      { timeout: 10000, interval: 100, timeoutMsg: `element "${selector}" never appeared` },
    );
  } catch {
    return null;
  }
  return browser.execute(
    (sel, attr) => {
      const node = document.querySelector(sel);
      return node ? node.hasAttribute(attr) : null;
    },
    selector,
    DRAG_ATTR,
  );
}

Then('the {string} element should be a window drag region', async function (selector: string) {
  const has = await hasDragAttr(selector);
  expect(has).toBe(true);
});

Then('the {string} element should not be a window drag region', async function (selector: string) {
  const has = await hasDragAttr(selector);
  // A missing element yields null → this assertion fails, which is correct:
  // the chrome under test must exist AND must not be a drag region.
  expect(has).toBe(false);
});
