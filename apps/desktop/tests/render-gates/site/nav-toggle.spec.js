// @ts-check
import { test, expect } from '../../support/browser-test';

// These tests verify the theme toggle stays right-aligned across breakpoints.
// Serve crates/moss-build/tests/fixtures/snapshot-sites/collection-site/expected on port 8767 before running.
// This fixture has NO nav links — only site-name and toggle.

const BASE = 'http://localhost:8767/';

test.describe('Toggle alignment — no nav links (800px, tablet breakpoint)', () => {
  test.beforeEach(async ({ page }) => {
    // 800px is within the 64rem (1024px) media query
    await page.setViewportSize({ width: 800, height: 600 });
    await page.goto(BASE);
  });

  test('toggle is right-aligned when no nav links present', async ({ page }) => {
    const navContent = page.locator('.nav-content');
    const navIcons = page.locator('.nav-icons');

    const navBox = await navContent.boundingBox();
    const iconsBox = await navIcons.boundingBox();

    expect(navBox).not.toBeNull();
    expect(iconsBox).not.toBeNull();

    // Toggle should be near the right edge of the nav (within 20px of right padding)
    const navRight = navBox.x + navBox.width;
    const iconsRight = iconsBox.x + iconsBox.width;
    expect(navRight - iconsRight).toBeLessThan(20);
  });
});

test.describe('Toggle alignment — no nav links (1200px, desktop)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 800 });
    await page.goto(BASE);
  });

  test('toggle is right-aligned on desktop', async ({ page }) => {
    const navContent = page.locator('.nav-content');
    const navIcons = page.locator('.nav-icons');

    const navBox = await navContent.boundingBox();
    const iconsBox = await navIcons.boundingBox();

    expect(navBox).not.toBeNull();
    expect(iconsBox).not.toBeNull();

    const navRight = navBox.x + navBox.width;
    const iconsRight = iconsBox.x + iconsBox.width;
    expect(navRight - iconsRight).toBeLessThan(20);
  });
});

test.describe('Toggle alignment — no nav links (375px, mobile)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 812 });
    await page.goto(BASE);
  });

  test('toggle is right-aligned on mobile', async ({ page }) => {
    const navContent = page.locator('.nav-content');
    const navIcons = page.locator('.nav-icons');

    const navBox = await navContent.boundingBox();
    const iconsBox = await navIcons.boundingBox();

    expect(navBox).not.toBeNull();
    expect(iconsBox).not.toBeNull();

    const navRight = navBox.x + navBox.width;
    const iconsRight = iconsBox.x + iconsBox.width;
    expect(navRight - iconsRight).toBeLessThan(20);
  });
});
