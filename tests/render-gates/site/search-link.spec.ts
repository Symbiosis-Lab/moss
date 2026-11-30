/**
 * A link to `#search` opens moss's search panel; on a page with its own
 * `#search` it is an ordinary link to that heading.
 *
 * Fixture: playwright/search-link.config.ts → tests/e2e/helpers/search-link-site.ts
 * Run via: bash scripts/render-gates.sh search-link
 */
import { test, expect } from '../../support/browser-test';

test('a link to #search opens the search panel', async ({ page }) => {
  await page.goto('/');
  const link = page.getByRole('link', { name: 'Search every letter' });
  await link.click();
  await expect(page.locator('.moss-search')).toBeVisible();
  await expect(page.locator('.moss-search__input')).toBeFocused();
  expect(new URL(page.url()).hash).toBe('');
  await page.keyboard.press('Escape');
  await expect(link).toBeFocused();
});

test('on a page with its own #search the link scrolls to it', async ({ page }) => {
  await page.goto('/guide/');
  await page.getByRole('link', { name: 'the search notes' }).click();
  await expect(page).toHaveURL(/#search$/);
  await expect(page.locator('.moss-search')).toHaveCount(0);
  await expect(page.locator('#search')).toBeInViewport();
});
