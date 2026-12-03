/**
 * An embed's `|WxH` height is the height the reader sees. An HTML `height`
 * attribute reads only pixels and the immersive wrapper's 60vh beat it, so
 * this measures the drawn box, never the attribute.
 *
 * Fixture: playwright/embed-height.config.ts → tests/e2e/helpers/embed-height-site.ts
 * Run via: bash scripts/render-gates.sh embed-height
 */
import { test, expect, type Page } from '../../support/browser-test';

const VIEWPORT_HEIGHT = 800;

const heights = (page: Page) =>
  page.locator('main > article.container iframe').evaluateAll((frames) =>
    frames.map((f) => {
      const box = f.getBoundingClientRect();
      return { width: Math.round(box.width), height: Math.round(box.height) };
    }),
  );

for (const width of [1280, 390]) {
  test.describe(`at ${width}px`, () => {
    test.use({ viewport: { width, height: VIEWPORT_HEIGHT } });

    test('after the script wraps each local embed, an authored height holds', async ({ page }) => {
      await page.goto('/');
      await expect(page.locator('.immersive-iframe-wrapper')).toHaveCount(3);
      const [unsized, px, vh] = await heights(page);
      expect(unsized.height).toBe(Math.round(VIEWPORT_HEIGHT * 0.6));
      expect(px.height).toBe(600);
      expect(vh.height).toBe(VIEWPORT_HEIGHT);
    });

    test('a PDF holds its authored height', async ({ page, browserName }) => {
      test.skip(browserName === 'chromium', 'headless Chromium has no PDF viewer and draws the fallback link');
      await page.goto('/');
      const pdf = page.locator('main > article.container object[data-type="pdf"]');
      expect(Math.round((await pdf.boundingBox())!.height)).toBe(VIEWPORT_HEIGHT);
    });

    test('a theme that sizes a frame by its width and height attributes reaches it', async ({ page }) => {
      await page.route('https://slider.example/**', (route) =>
        route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Slider</title>' }));
      await page.goto('/slider/');
      const [slider] = await heights(page);
      expect(slider.height, "the theme's height for a sized frame, not its 70vh for an unsized one").toBe(320);
    });

    test.describe('before any script runs', () => {
      test.use({ javaScriptEnabled: false });

      test('an authored height holds and an unsized embed is 16:9', async ({ page }) => {
        await page.goto('/');
        const [unsized, px, vh] = await heights(page);
        expect(Math.abs(unsized.height - (unsized.width * 9) / 16)).toBeLessThanOrEqual(1);
        expect(px.height).toBe(600);
        expect(vh.height).toBe(VIEWPORT_HEIGHT);
      });
    });
  });
}
