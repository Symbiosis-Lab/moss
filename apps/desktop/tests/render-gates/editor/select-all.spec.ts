import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: Select All in the editor takes the whole page, not the drawn part.
 *
 * The system's select-all makes WebKit select the DOM the editor has drawn (the lines
 * near the screen); `document.execCommand('selectAll')` is the same action, and jsdom
 * draws no viewport. The menu then sends a signal the editor answers by selecting the
 * whole document, and the native selection may reach the editor before or after it:
 * both orders are tested. Controls: a person's own drag and keyboard extension, and a
 * field outside the editor, stay as made.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts 'editor/select-all\.spec'
 */

const para = (i: number) => `Paragraph ${i}: ` + 'lorem ipsum dolor sit amet, '.repeat(8);
const DOC = Array.from({ length: 61 }, (_, i) => para(i + 1)).join('\n\n');
const SCREEN = { width: 900, height: 600 };

type Where = 'top' | 'middle' | 'end';
const mount = async (page: Page, where: Where) => {
  await mountCaretMotion(page, DOC, SCREEN);
  await page.evaluate((c) => {
    const len = window.__view.state.doc.length;
    window.__view.dispatch({ selection: { anchor: c === 'top' ? 5 : c === 'end' ? len : len >> 1 }, scrollIntoView: true });
    window.__view.focus();
  }, where);
  // The setup is not the person's gesture: let it go quiet.
  await page.waitForTimeout(400);
};
const selection = (page: Page) => page.evaluate(() => {
  const { from, to } = window.__view.state.selection.main;
  return { from, to, len: window.__view.state.doc.length };
});
const doc = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());
const whole = async (page: Page) => {
  const len = (await selection(page)).len;
  await expect.poll(() => selection(page)).toEqual({ from: 0, to: len, len });
};
// Edit ▸ Select All: the desktop sends the system's select-all (`execCommand` is the same
// action in the page), then the signal the editor answers (`__selectWholePage`). Either
// can reach the page first.
const nativeSelectAll = (page: Page) => page.evaluate(() => document.execCommand('selectAll'));
const signal = (page: Page) => page.evaluate(() => window.__selectWholePage());
const menuSelectAll = async (page: Page, order: 'native-first' | 'signal-first') => {
  if (order === 'native-first') { await nativeSelectAll(page); await signal(page); }
  else { await signal(page); await nativeSelectAll(page); }
  // The native selection reaches the editor afterwards; it must not shrink the page again.
  await page.waitForTimeout(300);
};

test.describe('Select All on a page longer than the screen', () => {
  for (const where of ['top', 'middle', 'end'] as const) {
    for (const order of ['native-first', 'signal-first'] as const) {
      test(`the menu's select-all (${order}), caret at the ${where}, takes the whole page`, async ({ page }) => {
        await mount(page, where);
        expect(await page.evaluate(() => window.__view.viewport.to < window.__view.state.doc.length || window.__view.viewport.from > 0)).toBe(true);
        await menuSelectAll(page, order);
        await whole(page);
      });
    }
  }

  test('⌘ pressed just before it does not matter', async ({ page }) => {
    await mount(page, 'middle');
    await page.keyboard.down('Meta');
    await page.waitForTimeout(80);
    await menuSelectAll(page, 'native-first');
    await page.keyboard.up('Meta');
    await whole(page);
  });

  test('a click just before it does not matter', async ({ page }) => {
    await mount(page, 'top');
    const box = (await page.locator('.cm-content').boundingBox())!;
    await page.mouse.click(box.x + 40, box.y + 40);
    await menuSelectAll(page, 'native-first');
    await whole(page);
  });

  test('copy after it holds every character', async ({ page }) => {
    await mount(page, 'top');
    await menuSelectAll(page, 'native-first');
    await whole(page);
    expect(await page.evaluate(() => window.__view.state.sliceDoc(window.__view.state.selection.main.from, window.__view.state.selection.main.to))).toBe(DOC);
  });

  test('cut removes the whole page and one Undo restores it', async ({ page }) => {
    await mount(page, 'middle');
    await menuSelectAll(page, 'signal-first');
    await whole(page);
    await page.keyboard.press('ControlOrMeta+x');
    expect(await doc(page)).toBe('');
    await page.keyboard.press('ControlOrMeta+z');
    expect(await doc(page)).toBe(DOC);
  });

  test('typing replaces the whole page', async ({ page }) => {
    await mount(page, 'end');
    await menuSelectAll(page, 'native-first');
    await whole(page);
    await page.keyboard.type('x');
    expect(await doc(page)).toBe('x');
  });

  test('Ctrl/Cmd-A from the keyboard takes the whole page', async ({ page }) => {
    await mount(page, 'middle');
    await page.keyboard.press('ControlOrMeta+a');
    await whole(page);
  });

  test('a drag over the drawn part stays a drag', async ({ page }) => {
    await mount(page, 'top');
    const box = (await page.locator('.cm-content').boundingBox())!;
    await page.mouse.move(box.x + 5, box.y + 5);
    await page.mouse.down();
    await page.mouse.move(box.x + 300, SCREEN.height - 2, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(400);
    const s = await selection(page);
    expect(s.to - s.from).toBeGreaterThan(0);
    expect(s.to - s.from).toBeLessThan(s.len);
  });

  test('Shift-PageDown stays a keyboard extension of one screen', async ({ page }) => {
    await mount(page, 'top');
    await page.keyboard.press('Shift+PageDown');
    await page.waitForTimeout(400);
    const s = await selection(page);
    expect(s.to - s.from).toBeGreaterThan(0);
    expect(s.to - s.from).toBeLessThan(s.len);
  });

  test('a field outside the editor keeps its own Select All', async ({ page }) => {
    await mount(page, 'top');
    await page.evaluate(() => {
      const input = document.createElement('input');
      input.id = 'probe-field'; input.value = 'some field text';
      document.body.append(input); input.focus();
    });
    await nativeSelectAll(page);
    // The editor's text has no focus: the signal does nothing.
    expect(await signal(page)).toBe(false);
    expect(await page.evaluate(() => { const i = document.getElementById('probe-field') as HTMLInputElement; return i.value.slice(i.selectionStart!, i.selectionEnd!); })).toBe('some field text');
    const s = await selection(page);
    expect(s.to - s.from).toBe(0);
  });
});
