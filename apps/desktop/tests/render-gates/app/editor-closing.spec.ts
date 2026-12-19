import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the editor while it closes (`app/editor/closing-drop.ts`):
 * the breathing drop at the panel's centre from the first frame, carried by the
 * panel's width as it slides shut. The page is the editor's own webview, so
 * the viewport is the panel. Both engines.
 *
 *   npx playwright test -c playwright/signin-countdown.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';

const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [`${UI}/styles/shared/tokens.css`, `${UI}/styles/editor-tokens.css`, 'app/editor/editor.css'].map(css);

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'editor-closing-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

const PANEL = { width: 440, height: 700 };

declare global { interface Window { rafCalls: number } }

async function load(page: Page): Promise<void> {
  await page.setViewportSize(PANEL);
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body><p>Some page text.</p></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
}

/** Painted pixels and the canvas box, read in the same task as `show`, so before any frame. */
const showAndRead = (page: Page) => page.evaluate(() => {
  window.showClosingDrop();
  const c = document.querySelector<HTMLCanvasElement>('.moss-editor-closing__drop')!;
  const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
  let inked = 0;
  for (let i = 3; i < d.length; i += 4) if (d[i] > 0) inked++;
  const r = c.getBoundingClientRect();
  return { inked, cx: r.x + r.width / 2, cy: r.y + r.height / 2, width: r.width };
});

const pixels = (page: Page) => page.evaluate(() => {
  const c = document.querySelector<HTMLCanvasElement>('.moss-editor-closing__drop')!;
  return c.toDataURL();
});

test('the drop lies over the page at its centre at once, the page in view, and the narrowing panel carries it', async ({ page }) => {
  await load(page);
  const text = await page.locator('body > p').screenshot();
  const first = await showAndRead(page);
  expect(await page.locator('body > p').screenshot(), 'the page stays in view').toEqual(text);
  expect(first.inked, 'painted before the next frame').toBeGreaterThan(1000);
  expect(first.cx).toBeCloseTo(PANEL.width / 2, 0);
  expect(first.cy).toBeCloseTo(PANEL.height / 2, 0);
  expect(await page.locator('.moss-editor-closing').boundingBox()).toMatchObject({ x: 0, y: 0, ...PANEL });

  // Mid-slide: the panel's webview is narrower, and the drop is still at its centre, smaller.
  await page.setViewportSize({ width: 120, height: PANEL.height });
  const box = (await page.locator('.moss-editor-closing__drop').boundingBox())!;
  expect(box.x + box.width / 2).toBeCloseTo(60, 0);
  expect(box.width).toBeLessThanOrEqual(48);

  await page.evaluate(() => window.hideClosingDrop());
  await expect(page.locator('.moss-editor-closing')).toHaveCount(0);
});

test('when the panel starts to slide, the drop dries to a dot and goes while the panel still holds it', async ({ page }) => {
  await load(page);
  const first = await showAndRead(page);
  // The slide is 0.3 s; this page lays out behind the narrowing panel, so a drop
  // still there late in the slide would be cut by the panel's edge.
  const run = await page.evaluate(() => new Promise<{ late: number; goneAt: number }>((done) => {
    const c = document.querySelector<HTMLCanvasElement>('.moss-editor-closing__drop')!;
    const t0 = performance.now();
    window.dryClosingDrop();
    let late = -1;
    const tick = () => {
      const t = performance.now() - t0;
      if (!c.isConnected) return done({ late, goneAt: t });
      if (late < 0 && t > 150) {
        const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
        late = 0;
        for (let i = 3; i < d.length; i += 4) if (d[i] > 0) late++;
      }
      if (t > 1000) return done({ late, goneAt: Infinity });
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }));
  expect(run.late, 'drying, not scaled away at once').toBeGreaterThan(0);
  expect(run.late, 'smaller as it dries').toBeLessThan(first.inked * 0.6);
  expect(run.goneAt, 'gone before the slide\'s last frames').toBeLessThanOrEqual(250);
  await expect(page.locator('.moss-editor-closing'), 'the cover stays until the panel hides').toHaveCount(1);
  await page.evaluate(() => window.hideClosingDrop());
});

test('it breathes, and with reduced motion it holds one shape', async ({ page }) => {
  await load(page);
  await showAndRead(page);
  const a = await pixels(page);
  await page.waitForTimeout(400);
  expect(await pixels(page)).not.toBe(a);
  await page.evaluate(() => window.hideClosingDrop());

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.evaluate(() => {
    const raf = window.requestAnimationFrame.bind(window);
    window.rafCalls = 0;
    window.requestAnimationFrame = (cb) => { window.rafCalls++; return raf(cb); };
  });
  expect((await showAndRead(page)).inked, 'the one shape is painted').toBeGreaterThan(1000);
  const still = await pixels(page);
  await page.waitForTimeout(400);
  expect(await pixels(page)).toBe(still);
  expect(await page.evaluate(() => window.rafCalls), 'the one shape asks for no frames').toBe(0);
});
