// @ts-check
import { test, expect } from '../../support/browser-test';

/**
 * Regression tests for immersive mode (fullscreen + new-window buttons).
 *
 * The fullscreen button (.immersive-fullscreen-btn) and new-window button
 * (.immersive-new-window-btn) are injected by initImmersiveMode() when the
 * runtime structural query finds a direct-child iframe in the article
 * container (`main > article.container > :scope > iframe`). The gate is
 * purely client-side — the server emits no marker class.
 *
 * Two src patterns must produce a wrapped, button-decorated iframe:
 *
 *   1. HTML-extension:    <iframe src="./particle.html" ...>
 *   2. Directory-style:   <iframe src="./my-app/" ...>
 *      - An extension-only check would silently reject a directory URL.
 *
 * MANUAL TEST SETUP (same pattern as nav-single-row.spec.js):
 * Serve crates/moss-build/tests/fixtures/snapshot-sites/immersive-site/expected on port 8766 before running.
 * NOTE: This does NOT run in CI without webServer config (see TODO comment).
 *
 *   cd ../../crates/moss-build/tests/fixtures/snapshot-sites/immersive-site/expected && python3 -m http.server 8766 &
 *   npx playwright test tests/e2e/immersive-mode.spec.js
 *
 * TODO: Add webServer entry to playwright.config.ts for automated fixture serving.
 */

const BASE = 'http://localhost:8766';

test.describe('Immersive mode — HTML-extension iframe', () => {
  test('fullscreen button is present on page with .html iframe', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    // Button is injected by JS after page load; wait for it
    await expect(page.locator('.immersive-fullscreen-btn')).toBeVisible({ timeout: 5000 });
  });

  test('fullscreen button is positioned over the iframe', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    const btn = page.locator('.immersive-fullscreen-btn');
    await expect(btn).toBeVisible({ timeout: 5000 });
    const btnBox = await btn.boundingBox();
    const wrapper = page.locator('.immersive-iframe-wrapper');
    const wrapperBox = await wrapper.boundingBox();
    expect(btnBox).not.toBeNull();
    expect(wrapperBox).not.toBeNull();
    // Button must be inside the wrapper bounds
    expect(btnBox.x).toBeGreaterThanOrEqual(wrapperBox.x - 1);
    expect(btnBox.y).toBeGreaterThanOrEqual(wrapperBox.y - 1);
    expect(btnBox.x + btnBox.width).toBeLessThanOrEqual(wrapperBox.x + wrapperBox.width + 1);
    expect(btnBox.y + btnBox.height).toBeLessThanOrEqual(wrapperBox.y + wrapperBox.height + 1);
  });

  test('new-window button is present and visible', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    await expect(page.locator('.immersive-new-window-btn')).toBeVisible({ timeout: 5000 });
  });

  test('buttons are positioned in opposite corners', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    const fullscreenBtn = page.locator('.immersive-fullscreen-btn');
    const newWindowBtn = page.locator('.immersive-new-window-btn');
    await expect(fullscreenBtn).toBeVisible({ timeout: 5000 });
    await expect(newWindowBtn).toBeVisible({ timeout: 5000 });
    const fsBox = await fullscreenBtn.boundingBox();
    const nwBox = await newWindowBtn.boundingBox();
    expect(fsBox).not.toBeNull();
    expect(nwBox).not.toBeNull();
    // Fullscreen should be bottom-right, new-window should be top-left (non-WebKit)
    expect(fsBox.y + fsBox.height).toBeGreaterThan(nwBox.y + nwBox.height);
    expect(fsBox.x + fsBox.width).toBeGreaterThan(nwBox.x + nwBox.width);
  });

  test('new-window button opens iframe.src with security flags when clicked', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    await expect(page.locator('.immersive-new-window-btn')).toBeVisible({ timeout: 5000 });
    // Set up spy for window.open to capture all parameters
    await page.evaluate(() => {
      window.openCalls = [];
      window.open = function(url, target, features) {
        window.openCalls.push({url, target, features});
        return null;
      };
    });
    await page.locator('.immersive-new-window-btn').click();
    const calls = await page.evaluate(() => window.openCalls);
    expect(calls.length).toBe(1);
    expect(calls[0].url).toBeTruthy();
    expect(calls[0].url).toMatch(/^http/);
    // Verify security flags are set
    expect(calls[0].target).toBe("_blank");
    expect(calls[0].features).toBe("noopener,noreferrer");
  });

  test('buttons stay in opposite corners during fullscreen transition', async ({ page }) => {
    await page.goto(`${BASE}/interactive/article/`);
    const fullscreenBtn = page.locator('.immersive-fullscreen-btn');
    const newWindowBtn = page.locator('.immersive-new-window-btn');
    await expect(fullscreenBtn).toBeVisible({ timeout: 5000 });
    await expect(newWindowBtn).toBeVisible({ timeout: 5000 });

    // Get initial positions (inline mode)
    const fsInline = await fullscreenBtn.boundingBox();
    const nwInline = await newWindowBtn.boundingBox();

    // Trigger fullscreen
    await fullscreenBtn.click();

    // Wait for immersive-fs-active class to be set
    await expect(page.locator('body.immersive-fs-active')).toBeVisible({ timeout: 5000 });

    // Get fullscreen positions
    const fsFullscreen = await fullscreenBtn.boundingBox();
    const nwFullscreen = await newWindowBtn.boundingBox();

    // Verify buttons are in opposite corners in fullscreen mode
    // Fullscreen button should still be bottom-right
    expect(fsFullscreen.y + fsFullscreen.height).toBeGreaterThan(nwFullscreen.y + nwFullscreen.height);
    expect(fsFullscreen.x + fsFullscreen.width).toBeGreaterThan(nwFullscreen.x + nwFullscreen.width);

    // z-index should be elevated
    const fsZIndex = await fullscreenBtn.evaluate(el => window.getComputedStyle(el).zIndex);
    expect(parseInt(fsZIndex)).toBe(10001);
  });
});

test.describe('Immersive mode — directory-style iframe (regression)', () => {
  test('fullscreen button is present on page with directory-style iframe src', async ({ page }) => {
    // Regression: an earlier extension-only check required .html/.htm,
    // silently skipping <iframe src="./my-app/"> (no extension → no wrapper).
    // The structural client-side gate now wraps it regardless of extension.
    await page.goto(`${BASE}/interactive/dir-app/`);
    await expect(page.locator('.immersive-fullscreen-btn')).toBeVisible({ timeout: 5000 });
  });

  test('new-window button is present on directory-style iframe', async ({ page }) => {
    await page.goto(`${BASE}/interactive/dir-app/`);
    await expect(page.locator('.immersive-new-window-btn')).toBeVisible({ timeout: 5000 });
  });

  test('new-window button opens directory-style iframe.src with security flags', async ({ page }) => {
    await page.goto(`${BASE}/interactive/dir-app/`);
    await expect(page.locator('.immersive-new-window-btn')).toBeVisible({ timeout: 5000 });
    // Set up spy for window.open to capture all parameters
    await page.evaluate(() => {
      window.openCalls = [];
      window.open = function(url, target, features) {
        window.openCalls.push({url, target, features});
        return null;
      };
    });
    await page.locator('.immersive-new-window-btn').click();
    const calls = await page.evaluate(() => window.openCalls);
    expect(calls.length).toBe(1);
    // Directory-style src should resolve to absolute
    expect(calls[0].url).toMatch(/^http/);
    expect(calls[0].url).toMatch(/my-app\/?$/);
    // Verify security flags are set
    expect(calls[0].target).toBe("_blank");
    expect(calls[0].features).toBe("noopener,noreferrer");
  });
});
