import { test, expect } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: Alt-ArrowDown / Alt-ArrowUp move the block under the caret with
 * its children (cm-block-move.ts), on the REAL editor with the app's real
 * stylesheet, in Chromium and WebKit. The unit tests drive the keymap through
 * runScopeHandlers; this one proves a real keypress reaches it ahead of
 * `defaultKeymap`'s moveLineDown, which would have moved one line and left the
 * children behind.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts
 */

const DOC = '- alpha\n  - beta\n    - gamma\n  - delta\n- omega\n';

test('Alt-ArrowDown moves a nested item with its children; the caret goes with it; Alt-ArrowUp puts it back', async ({ page }) => {
  await mountCaretMotion(page, DOC);
  const at = DOC.indexOf('beta') + 2; // inside "beta"
  await page.evaluate((p) => { window.__view.dispatch({ selection: { anchor: p } }); window.__view.focus(); }, at);

  await page.keyboard.press('Alt+ArrowDown');
  const moved = await page.evaluate(() => ({ doc: window.__view.state.doc.toString(), head: window.__view.state.selection.main.head }));
  expect(moved.doc).toBe('- alpha\n  - delta\n  - beta\n    - gamma\n- omega\n');
  // The caret kept its place inside "beta", now one sibling further down.
  expect(moved.doc.slice(moved.head - 2, moved.head + 2)).toBe('beta');

  await page.keyboard.press('Alt+ArrowUp');
  expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(DOC);
});
