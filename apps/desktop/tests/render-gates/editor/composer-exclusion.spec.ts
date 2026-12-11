/**
 * Leaving people out of one send, end to end in a real engine: the TO pill opens the
 * audience menu, an audience drills into a checklist, unticking moves every count, and
 * the confirm step names who is left out. jsdom has no layout, so it cannot say that the
 * filter field sits flush under the back row or that the menu fits a 690px panel.
 *
 * The harness serves 120 deliverable English subscribers at example.com and stubs every
 * command; `window.__sent` records the request that would have gone out.
 */
import { test, expect, type Page } from '../../support/browser-test';

const URL = '/composer-harness.html?compose=en/on-solitude.md';

async function open(page: Page, width = 690): Promise<void> {
  await page.setViewportSize({ width, height: 900 });
  await page.goto(URL);
  await page.waitForSelector('.moss-composer__to-pill');
}

const pill = (page: Page) => page.locator('.moss-composer__to-pill');
const sendLabel = (page: Page) => page.locator('[data-action="send-now"]');

test.describe('leaving subscribers out', () => {
  test('unticking two people moves the pill, the menu and Send, and the confirm step names them', async ({ page }) => {
    await open(page);
    await expect(pill(page)).toContainText('120');

    await pill(page).click();
    await page.locator('.ctx-menu [data-action="audience:en"] .ctx-chev').click();
    const rows = page.locator('.ctx-menu [role="menuitemcheckbox"]');
    await expect(rows).toHaveCount(120);
    // Past eight people the level has a focused filter field, flush under the back row.
    const filter = page.locator('.ctx-menu [role="combobox"]');
    await expect(filter).toBeFocused();
    const back = await page.locator('.ctx-menu .ctx-back').boundingBox();
    const field = await filter.boundingBox();
    expect(Math.abs(field!.y - (back!.y + back!.height))).toBeLessThanOrEqual(1);

    await rows.nth(0).click();
    await rows.nth(1).click();
    await expect(page.locator('.ctx-back .ctx-detail')).toHaveText('118 of 120');
    await expect(pill(page)).toContainText('118');
    await expect(pill(page)).toContainText('2 left out');
    await expect(sendLabel(page)).toContainText('118');

    // The menu fits the 690px panel.
    const menu = await page.locator('.ctx-menu').boundingBox();
    expect(menu!.x).toBeGreaterThanOrEqual(0);
    expect(menu!.x + menu!.width).toBeLessThanOrEqual(690);

    await page.keyboard.press('Escape');
    await expect(page.locator('.ctx-menu [data-action="audience:en"] .ctx-detail')).toHaveText('118 of 120');
    await page.keyboard.press('Escape');
    await expect(page.locator('.ctx-menu')).toHaveCount(0);

    // The draft save carries the list.
    await expect.poll(() => page.evaluate(() => (window as any).__saved?.leftOut)).toEqual(['reader001@example.com', 'reader002@example.com']);

    await sendLabel(page).click();
    await expect(page.locator('.moss-composer__recap-heading')).toContainText('118');
    await expect(page.locator('[data-role="recap-left-out"]')).toHaveText(['reader001@example.com', 'reader002@example.com']);

    await page.locator('[data-action="recap-send"]').click();
    const sent = await page.evaluate(() => (window as any).__sent);
    expect(sent.kind).toBe('send');
    expect(sent.args.left_out).toEqual(['reader001@example.com', 'reader002@example.com']);
  });

  test('a test send never carries the list', async ({ page }) => {
    await open(page);
    await pill(page).click();
    await page.locator('.ctx-menu [data-action="audience:en"] .ctx-chev').click();
    await page.locator('.ctx-menu [role="menuitemcheckbox"]').first().click();
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.locator('[data-action="send-test"]').click();
    await expect.poll(() => page.evaluate(() => (window as any).__sent?.kind)).toBe('test');
    expect(await page.evaluate(() => (window as any).__sent.args.left_out)).toEqual([]);
  });

  test('the filter narrows the list and the menu still fits at 480px', async ({ page }) => {
    await open(page, 480);
    await pill(page).click();
    await page.locator('.ctx-menu [data-action="audience:en"] .ctx-chev').click();
    await page.keyboard.type('reader05');
    await expect(page.locator('.ctx-menu [role="menuitemcheckbox"]')).toHaveCount(10);
    const menu = await page.locator('.ctx-menu').boundingBox();
    expect(menu!.x).toBeGreaterThanOrEqual(0);
    expect(menu!.x + menu!.width).toBeLessThanOrEqual(480);
  });
});
