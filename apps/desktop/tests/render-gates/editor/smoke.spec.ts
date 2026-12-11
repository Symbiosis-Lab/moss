import { test, expect } from '../../support/browser-test';
import { ARTICLE_TEXT, ARTICLE_URL } from '../mock-site';

test.describe('Editor smoke tests', () => {
  test('page loads without JS errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto(ARTICLE_URL);
    // Wait for editor to initialize
    await page.waitForSelector('#moss-editor-root', { timeout: 5000 });

    expect(errors).toEqual([]);
  });

  test('CM6 editor mounts', async ({ page }) => {
    await page.goto(ARTICLE_URL);
    // CM6 creates a .cm-editor element inside the mount point
    await page.waitForSelector('.cm-editor', { timeout: 5000 });
    const editor = page.locator('.cm-editor');
    await expect(editor).toBeVisible();
  });

  test('editor root exists with expected structure', async ({ page }) => {
    await page.goto(ARTICLE_URL);
    await page.waitForSelector('#moss-editor-root', { timeout: 5000 });

    await expect(page.locator('#moss-editor-root')).toBeVisible();
    await expect(page.locator('#moss-editor-cm')).toBeAttached();
  });

  test('CM6 editor contains expected body text', async ({ page }) => {
    await page.goto(ARTICLE_URL);
    await page.waitForSelector('.cm-editor', { timeout: 5000 });

    const content = page.locator('.cm-content');
    await expect(content).toContainText(ARTICLE_TEXT);
  });

  test('chip bar contains at least one chip after init', async ({ page }) => {
    await page.goto(ARTICLE_URL);
    await page.locator('.chip-bar .chip').filter({ visible: true }).first().waitFor({ timeout: 5000 });

    const chips = page.locator('.chip-bar .chip');
    const count = await chips.count();
    expect(count).toBeGreaterThanOrEqual(1);
  });
});
