// @ts-check
import { test, expect } from '../../support/browser-test';

const BASE = 'http://localhost:8767';

test.describe('Footer Link Active State', () => {

  test('footer link is active on corresponding page (News)', async ({ page }) => {
    await page.goto(`${BASE}/news/`);
    const newsLink = page.locator('footer a.footer-link', { hasText: 'News' });
    await expect(newsLink).toHaveClass(/active/);
  });

  test('other footer links are NOT active (Resources on News page)', async ({ page }) => {
    await page.goto(`${BASE}/news/`);
    const resourcesLink = page.locator('footer a.footer-link', { hasText: 'Resources' });
    await expect(resourcesLink).not.toHaveClass(/active/);
  });

  test('footer link is active on resources page', async ({ page }) => {
    await page.goto(`${BASE}/resources/`);
    const resourcesLink = page.locator('footer a.footer-link', { hasText: 'Resources' });
    await expect(resourcesLink).toHaveClass(/active/);
  });

  test('no footer link active on homepage', async ({ page }) => {
    await page.goto(`${BASE}/`);
    const activeLinks = page.locator('footer a.footer-link.active');
    await expect(activeLinks).toHaveCount(0);
  });

  test('no footer link active on nav-only page', async ({ page }) => {
    await page.goto(`${BASE}/faculty/`);
    const activeLinks = page.locator('footer a.footer-link.active');
    await expect(activeLinks).toHaveCount(0);
  });

  test('active footer link has accent color styling', async ({ page }) => {
    await page.goto(`${BASE}/news/`);
    const newsLink = page.locator('footer a.footer-link.active');
    const color = await newsLink.evaluate(el => getComputedStyle(el).color);
    // Active footer link should NOT be the default text color (typically near-black)
    // It should be the accent color
    expect(color).not.toBe('rgb(0, 0, 0)');
    expect(color).not.toBe('rgb(55, 53, 47)'); // --moss-color-text default
  });

});
