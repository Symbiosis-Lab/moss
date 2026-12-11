import { test, expect } from '../../support/browser-test';
import type { EditorView } from '@codemirror/view';
import { ARTICLE_URL } from '../mock-site';

type HarnessWindow = Window & {
  __harness?: { view: EditorView; setContent(content: string): void };
  followed?: string;
};

const PIXEL = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';

test('a hero media path whose picture is drawn below it opens no hover card, and follows on the first press', async ({ page }) => {
  await page.addInitScript(() => {
    document.addEventListener('editor:file-selected', (event) => {
      const file = (event as CustomEvent<{ filePath: string }>).detail.filePath;
      if (!file.endsWith('cover.jpg')) return;
      (window as HarnessWindow).followed = file;
      event.stopImmediatePropagation();
    }, true);
  });
  // The harness has no handler for the editor's own scheme; answer it with a real picture.
  await page.route('moss-source://**/cover.jpg', (route) => route.fulfill({ contentType: 'image/png', body: Buffer.from(PIXEL, 'base64') }));
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as HarnessWindow).__harness));
  await page.evaluate(() => {
    const harness = (window as HarnessWindow).__harness;
    if (!harness) throw new Error('Editor harness has not initialized');
    harness.view.focus();
    harness.setContent(':::hero {image="assets/cover.jpg|cover top"}\n# Title\n:::');
  });
  const path = page.locator('.cm-content');
  await expect(path).toContainText('assets/cover.jpg');
  const point = await page.evaluate(() => {
    const harness = (window as HarnessWindow).__harness;
    if (!harness) throw new Error('Editor harness has not initialized');
    const view = harness.view;
    const pos = view.state.doc.toString().indexOf('cover.jpg') + 2;
    const rect = view.coordsAtPos(pos);
    if (!rect) throw new Error('Hero media path is not visible');
    return { x: rect.left + 1, y: (rect.top + rect.bottom) / 2 };
  });
  // The picture is drawn below the line, so a card would only repeat it.
  await expect(page.locator('.cm-lp-image-row img')).toBeVisible();
  await page.mouse.move(point.x, point.y);
  await page.mouse.move(point.x + 1, point.y);
  await page.waitForTimeout(800);
  await expect(page.locator('.cm-reference-card')).toHaveCount(0);
  await page.keyboard.down('Meta');
  await expect(page.locator('.cm-link-clickable').filter({ hasText: 'assets/cover.jpg' })).toHaveCSS('cursor', 'pointer');
  await page.mouse.click(point.x, point.y);
  await page.keyboard.up('Meta');
  await expect.poll(() => page.evaluate(() => (window as HarnessWindow).followed)).toContain('cover.jpg');
});
