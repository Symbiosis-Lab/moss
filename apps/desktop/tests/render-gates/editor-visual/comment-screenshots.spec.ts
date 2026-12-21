import { test } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// Visual-verification capture for the comment feature (real CmEditor harness).
// Produces PNGs under target/test-tmp/.
const H = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

async function boot(page: import('@playwright/test').Page, doc: string) {
  await page.goto(H);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  // Let the async source-file load settle FIRST so it cannot race over our setContent.
  await page.waitForTimeout(400);
  await page.evaluate((d) => (window as any).__harness.setContent(d), doc);
  // Wait until the doc actually reflects our content (not the source file).
  await page.waitForFunction(
    (needle) => (window as any).__harness.view.state.doc.toString().includes(needle),
    doc.slice(0, 12),
    { timeout: 3000 },
  );
  // Force a real browser paint: a programmatic dispatch alone does not repaint
  // the CM6 content in headless chromium. A real click does.
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  await page.evaluate(() => { const v = (window as any).__harness.view; v.dispatch({ selection: { anchor: v.state.doc.length - 1 } }); });
  await page.waitForTimeout(150);
}

test('capture: span comment (highlight, faint markup and note, gutter glyph)', async ({ page }) => {
  await boot(page, 'The quick {==brown fox==}{>>revisit this phrasing — maybe "leaps"?<<} jumps over the lazy dog.\n\nA second paragraph with no comments, for contrast.\n');
  // Park the cursor off the comment.
  await page.evaluate(() => { const v = (window as any).__harness.view; v.dispatch({ selection: { anchor: v.state.doc.length - 1 } }); });
  await page.waitForTimeout(60);
  await page.screenshot({ path: 'target/test-tmp/comment-span.png' });
});

test('capture: popover open (note + Resolve)', async ({ page }) => {
  await boot(page, 'The quick {==brown fox==}{>>revisit this phrasing — maybe "leaps"?<<} jumps over the lazy dog.\n');
  // Open the popover by clicking the note (renders in headless; the gutter
  // glyph needs a measure pass that headless chromium skips).
  await page.locator('.cm-comment-note-text').first().click();
  await page.waitForSelector('.cm-comment-popover', { timeout: 2000 }).catch(() => {});
  await page.waitForTimeout(100);
  await page.screenshot({ path: 'target/test-tmp/comment-popover.png' });
});

test('capture: point comment (faint markup and note + gutter glyph)', async ({ page }) => {
  await boot(page, 'A note to self goes right here{>>fact-check this date before publishing<<} in the prose.\n\nNothing to see in this paragraph.\n');
  await page.evaluate(() => { const v = (window as any).__harness.view; v.dispatch({ selection: { anchor: v.state.doc.length - 1 } }); });
  await page.waitForTimeout(60);
  await page.screenshot({ path: 'target/test-tmp/comment-point.png' });
});
