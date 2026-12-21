/**
 * Render gate: a theme's one line, `@media (max-width: 48rem) { :root {
 * --moss-nav-menu: sheet } }`, gives it moss's phone menu up to 48rem
 * (playwright/nav-menu-sheet.config.ts). The theme writes no sheet rules, so
 * everything asserted at 600px comes from site.css's own sheet block and
 * theme.ts reading whether that block applied.
 */
import { test, expect } from '../../support/browser-test';

test.describe('600px, inside the theme breakpoint', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 600, height: 800 });
    await page.goto('/');
  });

  test('the closed sheet hides its links and makes them inert', async ({ page }) => {
    const navLinks = page.locator('.nav-links');
    await expect(page.locator('.mobile-menu-button')).toBeVisible();
    await expect(navLinks).toHaveCSS('visibility', 'hidden');
    await expect(navLinks).toHaveJSProperty('inert', true);
  });

  test('the button opens and closes the sheet', async ({ page }) => {
    const button = page.locator('.mobile-menu-button');
    const navLinks = page.locator('.nav-links');

    await button.click();
    await expect(navLinks).toHaveClass(/mobile-open/);
    await expect(navLinks).toHaveCSS('visibility', 'visible');
    await expect(navLinks).toHaveCSS('position', 'fixed');
    await expect(navLinks).toHaveJSProperty('inert', false);
    await expect(button).toHaveAttribute('aria-expanded', 'true');

    await page.keyboard.press('Escape');
    await expect(navLinks).not.toHaveClass(/mobile-open/);
    await expect(navLinks).toHaveJSProperty('inert', true);
    await expect(button).toHaveAttribute('aria-expanded', 'false');
  });
});

test.describe('1280px, outside it', () => {
  test('the links sit in the header row and are not inert', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    const navLinks = page.locator('.nav-links');
    await expect(page.locator('.mobile-menu-button')).not.toBeVisible();
    await expect(navLinks).toHaveCSS('visibility', 'visible');
    await expect(navLinks).not.toHaveCSS('position', 'fixed');
    await expect(navLinks).toHaveJSProperty('inert', false);
  });

  test('narrowing into the breakpoint closes nothing open and re-inerts the links', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    await page.setViewportSize({ width: 600, height: 800 });
    await expect(page.locator('.nav-links')).toHaveJSProperty('inert', true);
  });
});

test('leaving the breakpoint with the sheet open closes it', async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 800 });
  await page.goto('/');
  await page.locator('.mobile-menu-button').click();
  await expect(page.locator('.nav-links')).toHaveClass(/mobile-open/);
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(page.locator('.nav-links')).not.toHaveClass(/mobile-open/);
  await expect(page.locator('.nav-links')).toHaveJSProperty('inert', false);
});
