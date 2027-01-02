import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { test, expect, type Page } from '../../support/browser-test';
import { crateDir } from '../../../../../scripts/asset-aliases.mjs';
import { EDITOR_BUNDLE, mountCaretMotion } from './harness/mount-caret-motion';
import { mountFileTree } from './harness/mount-file-tree';

/**
 * RENDER GATE: Cut and Copy take the selected words and nothing else.
 *
 * The real bridge in a preview frame, the real editor beside it, the browser's own
 * double-click selection and its own clipboard: jsdom has none of these, and only an engine
 * shows whether a declined Cut leaves the clipboard as it was. The menu item is
 * `execCommand`, which reaches the page as the Edit menu's action does, with no keydown.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts 'editor/cut\.spec'
 */

const BRIDGE = readFileSync(resolve(crateDir('moss-build'), 'src/ops/serve/js/iframe-bridge.js'), 'utf8');
const KEPT = 'KEPT ON THE CLIPBOARD';
const FIRST = 'ALPHAWORD stands on the front page.';

type Command = 'cut' | 'copy';
const WAYS = {
  shortcut: (page: Page, command: Command) => page.keyboard.press(`ControlOrMeta+${command === 'cut' ? 'x' : 'c'}`),
  menu: (page: Page, command: Command) => page.evaluate((c) => { document.execCommand(c); }, command),
};
const ways = Object.keys(WAYS) as (keyof typeof WAYS)[];

const doc = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());

/** Runs `act` with the focus in a field of its own, then puts the focus back. */
const inField = async <T>(page: Page, value: string, act: () => Promise<T>): Promise<T> => {
  await page.evaluate((v) => {
    const field = document.body.appendChild(document.createElement('textarea'));
    field.id = 'field';
    field.value = v;
    field.select();
  }, value);
  const result = await act();
  await page.evaluate(() => document.getElementById('field')!.remove());
  return result;
};
const fillClipboard = (page: Page) => inField(page, KEPT, () => page.keyboard.press('ControlOrMeta+c'));
const clipboard = (page: Page) => inField(page, '', async () => {
  await page.keyboard.press('ControlOrMeta+v');
  return page.locator('#field').inputValue();
});

/** The editor on `source`, and a preview of its line 3 drawn as `html`, wired as the shell wires them. */
async function mountWithPreview(page: Page, source: string, html: string): Promise<void> {
  await mountCaretMotion(page, source);
  await fillClipboard(page);
  await page.evaluate(([body, bridge]) => {
    addEventListener('message', ({ data }) => {
      if (data?.type !== 'moss-source-target') return;
      const { line, endLine = line, text, span } = data.target;
      if (data.interaction === 'select') window.__selectTextNearLine(window.__view, line, endLine, text);
      if (data.interaction === 'dblclick') { window.__gotoLine(window.__view, line, true, span); document.body.dataset.jumped = 'true'; }
    });
    const frame = document.createElement('iframe');
    frame.name = 'moss-preview';
    frame.style.cssText = 'position:fixed;left:0;bottom:0;width:600px;height:120px;background:white';
    document.body.appendChild(frame);
    const inner = frame.contentDocument!;
    inner.body.innerHTML = body;
    const script = inner.createElement('script');
    script.textContent = bridge;
    inner.body.appendChild(script);
  }, [html, BRIDGE]);
}

/** A real double-click on the last `word` in the preview; `held` is how long each press lasts. */
async function doubleClick(page: Page, word: string, held: number): Promise<void> {
  const at = await page.evaluate((w) => {
    const frame = document.querySelector('iframe')!;
    const text = frame.contentDocument!.querySelector('[data-source-line]')!.firstChild as Text;
    const range = frame.contentDocument!.createRange();
    const from = text.data.lastIndexOf(w);
    range.setStart(text, from);
    range.setEnd(text, from + w.length);
    const box = range.getBoundingClientRect();
    const outer = frame.getBoundingClientRect();
    return { x: outer.left + frame.clientLeft + box.left + box.width / 2, y: outer.top + frame.clientTop + box.top + box.height / 2 };
  }, word);
  await page.mouse.dblclick(at.x, at.y, { delay: held });
  await expect(page.locator('body[data-jumped]')).toHaveCount(1);
  // Past the selection's own debounce, so a late second message would have landed.
  await page.waitForTimeout(150);
}

// WebKit on a Mac has no clipboard of its own: these tests would overwrite the person's.
test.skip(({ browserName }) => browserName === 'webkit' && process.platform === 'darwin', 'WebKit here writes the system clipboard');

for (const way of ways) {
  for (const [press, held] of [['quick', 0], ['slow', 120]] as const) {
    test(`after a ${press} double-click in the preview, Cut by ${way} takes the word that was clicked`, async ({ page }) => {
      const source = `${FIRST}\n\nred blue red\n`;
      await mountWithPreview(page, source, '<p data-source-line="3">red blue red</p>');
      await doubleClick(page, 'red', held);
      await WAYS[way](page, 'cut');
      expect(await doc(page)).toBe(`${FIRST}\n\nred blue \n`);
      await page.keyboard.press('ControlOrMeta+z');
      expect(await doc(page)).toBe(source);
      expect(await clipboard(page)).toBe('red');
    });

    test(`after a ${press} double-click on a word the source does not hold, Cut by ${way} takes nothing`, async ({ page }) => {
      const source = `${FIRST}\n\nIt is delta today.\n`;
      await mountWithPreview(page, source, '<p data-source-line="3">It is epsilon today.</p>');
      // Words chosen earlier in the same line are not the word that was clicked.
      await page.evaluate((from) => window.__view.dispatch({ selection: { anchor: from, head: from + 5 } }), source.indexOf('delta'));
      await doubleClick(page, 'epsilon', held);
      await WAYS[way](page, 'cut');
      expect(await doc(page)).toBe(source);
      expect(await clipboard(page)).toBe(KEPT);
    });
  }

  for (const command of ['cut', 'copy'] as const) {
    test(`${command} by ${way} with nothing selected leaves the page and the clipboard alone`, async ({ page }) => {
      await mountCaretMotion(page, `${FIRST}\n\nSecond.\n`);
      await fillClipboard(page);
      await page.evaluate(() => { window.__view.dispatch({ selection: { anchor: 4 } }); window.__view.focus(); });
      await WAYS[way](page, command);
      expect(await doc(page)).toBe(`${FIRST}\n\nSecond.\n`);
      expect(await clipboard(page)).toBe(KEPT);
    });

    test(`${command} by ${way} after a click on the page's name in the strip leaves the selected text alone`, async ({ page }) => {
      await mountFileTree(page);
      await page.addScriptTag({ content: EDITOR_BUNDLE });
      await page.evaluate((d) => window.mountEditor(d, undefined, undefined, true), `${FIRST}\n`);
      await fillClipboard(page);
      await page.locator('.cm-line').first().dblclick({ position: { x: 20, y: 8 } });
      expect(await page.evaluate(() => window.__view.state.selection.main.empty)).toBe(false);
      await page.locator('.nav-bc-strip .bc-current').click();
      await WAYS[way](page, command);
      expect(await doc(page)).toBe(`${FIRST}\n`);
      expect(await clipboard(page)).toBe(KEPT);
    });
  }

  test(`copy by ${way} takes the selected word when the focus is nowhere`, async ({ page }) => {
    await mountCaretMotion(page, `${FIRST}\n`);
    await fillClipboard(page);
    await page.locator('.cm-line').first().dblclick({ position: { x: 20, y: 8 } });
    await page.evaluate(() => window.__view.contentDOM.blur());
    expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
    await WAYS[way](page, 'copy');
    expect(await clipboard(page)).toBe('ALPHAWORD');
  });
}
