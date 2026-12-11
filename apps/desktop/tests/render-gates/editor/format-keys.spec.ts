import { test, expect } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: every inline-format key the insert bar advertises reaches the
 * format keymap on the REAL editor, ahead of `minimalSetup`'s `defaultKeymap`
 * (which binds Mod-i to selectParentSyntax). The unit tests build a bare state
 * with only the format keymap, so they cannot see a competing binding.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts format-keys
 */

const KEYS: Array<[string, string]> = [
  ['ControlOrMeta+b', '**word**'],
  ['ControlOrMeta+i', '*word*'],
  ['ControlOrMeta+Shift+s', '~~word~~'],
];

for (const [key, want] of KEYS) {
  test(`${key} formats the selected word`, async ({ page }) => {
    await mountCaretMotion(page, 'one word here\n');
    await page.evaluate(() => { window.__view.dispatch({ selection: { anchor: 4, head: 8 } }); window.__view.focus(); });
    await page.keyboard.press(key);
    expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(`one ${want} here\n`);
  });
}
