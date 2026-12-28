import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: a .csv on the REAL editor with the app's real stylesheet. The table is a
 * second view over the one document: keys edit cells, each commit lands as text, the
 * switch shows the CodeMirror text with a monospace face and a heavier header line.
 */

const DOC = 'name,note\nAda,"one, two"\nBen,\n';

async function mountCsv(page: Page, doc = DOC) {
  await page.addInitScript(() => { window.__editorPath = 'people.csv'; });
  await mountCaretMotion(page, doc);
}
const text = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());
const cell = (page: Page, r: number, c: number) => page.locator(`td[data-r="${r}"][data-c="${c}"]`);

test('arrows and Enter edit a cell, Enter commits and moves down', async ({ page }) => {
  await mountCsv(page);
  await cell(page, 1, 0).click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Grace');
  await page.keyboard.press('Enter');
  expect(await text(page)).toBe('name,note\nGrace,"one, two"\nBen,\n');
  await expect(cell(page, 2, 0)).toHaveClass(/csv-selected/);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await page.keyboard.type('late');
  await page.keyboard.press('Tab');
  expect(await text(page)).toBe('name,note\nGrace,"one, two"\nBen,late\n');
});

test('Escape cancels, Backspace clears, Enter on the last row adds a row', async ({ page }) => {
  await mountCsv(page);
  await cell(page, 1, 0).click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('nope');
  await page.keyboard.press('Escape');
  expect(await text(page)).toBe(DOC);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Backspace');
  expect(await text(page)).toBe('name,note\nAda,""\nBen,\n');
  await cell(page, 2, 0).click();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  expect(await text(page)).toBe('name,note\nAda,""\nBen,\n,\n');
});

test('the switch shows the text in monospace with a heavier header line, and back', async ({ page }) => {
  await mountCsv(page);
  await expect(page.locator('.moss-csv-grid')).toBeVisible();
  await expect(page.locator('.cm-editor')).toBeHidden();
  await page.locator('.moss-csv-switch [data-mode="text"]').click();
  await expect(page.locator('.moss-csv-grid')).toBeHidden();
  const header = page.locator('.cm-line.cm-csv-header');
  expect(Number(await header.evaluate((e) => getComputedStyle(e).fontWeight))).toBeGreaterThanOrEqual(600);
  expect(await page.locator('.cm-content').evaluate((e) => getComputedStyle(e).fontFamily)).toMatch(/mono|menlo/i);
  await expect(page.locator('.cm-csv-delimiter').first()).toBeVisible();
  await page.locator('.moss-csv-switch [data-mode="table"]').click();
  await expect(page.locator('.moss-csv-grid')).toBeVisible();
  await expect(page.locator('.cm-editor')).toBeHidden();
});

test('a quote that never closes opens as text and says where', async ({ page }) => {
  await mountCsv(page, 'a,b\n"open,c\n');
  await expect(page.locator('.moss-csv-grid')).toBeHidden();
  await expect(page.locator('.moss-csv-band')).toContainText('A quote on line 2 never closes');
});

test('a long table draws the rows in view as it scrolls, and the scrollbar keeps the full size', async ({ page }) => {
  const rows = Array.from({ length: 3000 }, (_, i) => `r${i},x`);
  await mountCsv(page, `name,note\n${rows.join('\n')}\n`);
  expect(await page.locator('.moss-csv-grid tr[role="row"]').count()).toBeLessThan(200);
  expect(await page.locator('.moss-csv-grid').evaluate((e) => e.scrollHeight)).toBeGreaterThan(3000 * 20);
  await page.locator('.moss-csv-grid').evaluate((e) => { e.scrollTop = e.scrollHeight; });
  await expect(cell(page, 3000, 0)).toBeVisible();
  expect(await page.locator('.moss-csv-grid tr[role="row"]').count()).toBeLessThan(200);
  await cell(page, 3000, 0).click();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowUp');
  await expect(cell(page, 2999, 0)).toHaveClass(/csv-selected/);
});

test('one commit on a 5,000 by 10 table is drawn in under 100 ms', async ({ page, browserName }) => {
  test.skip(browserName !== 'webkit', 'the budget is measured in webkit, the app on macOS');
  const line = (r: number) => Array.from({ length: 10 }, (_, c) => `r${r}c${c}`).join(',');
  const rows = Array.from({ length: 4999 }, (_, i) => line(i + 1));
  await mountCsv(page, `${line(0)}\n${rows.join('\n')}\n`);
  await cell(page, 1, 0).click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('x');
  const ms = await page.evaluate(() => new Promise<number>((done) => {
    const start = performance.now();
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    requestAnimationFrame(() => done(performance.now() - start));
  }));
  expect((await text(page)).split('\n')[1]).toBe(`x,${line(1).split(',').slice(1).join(',')}`);
  expect(ms).toBeLessThan(100);
});
