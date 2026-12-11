import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * A channel the engine says cannot take the page (a page reached only by its
 * link) reads as dimmed, says the engine's reason in the tooltip a person
 * hovers, and a click on it writes nothing. A dimmed chip's logo still reads
 * against the rail on a light page and a dark one, whatever colours the logo
 * carries. jsdom sees attributes; whether the reason reaches the tooltip layer
 * and how the chip paints is the engine's.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const stripImports = (s: string): string => s.replace(/@import\s+['"][^'"]*['"];/g, '');
const sheets = [
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/style.css',
].map((p) => stripImports(readFileSync(resolve(ROOT, p), 'utf8')));

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'channel-chip-reason-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  alias: {
    '@tauri-apps/api/core': STUB('channel-chips-core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const REASON = 'Matters · the page is reached only by its link (`search_engines: false`)';
const chip = (page: Page, id: string) => page.locator(`.moss-syndication-button[data-platform="${id}"]`);

async function mount(page: Page, theme: 'light' | 'dark' = 'light'): Promise<void> {
  await page.setContent(`<!doctype html><html data-theme="${theme}" data-chrome-theme="${theme}"><head><meta charset="utf-8"></head><body></body></html>`);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(chip(page, 'bluesky')).toHaveAttribute('aria-pressed', 'true');
}

test('a hidden page: the chip that cannot take it is dimmed and says why on hover', async ({ page }) => {
  await mount(page);
  const matters = chip(page, 'matters');
  await expect(matters).toHaveClass(/syndicator-disabled/);
  const opacity = (id: string) => chip(page, id).evaluate((el) => Number(getComputedStyle(el).opacity));
  expect(await opacity('matters')).toBeLessThan(await opacity('bluesky'));

  await matters.hover();
  const tip = page.locator('.moss-tooltip');
  await expect(tip).toBeVisible();
  await expect(tip).toHaveText(REASON);
  await expect(tip).toHaveClass(/muted/);
  await expect(matters).toHaveAttribute('aria-label', REASON);

  await chip(page, 'bluesky').hover();
  await expect(tip).not.toContainText('search_engines');
});

test('a click on the chip that cannot take the page writes nothing', async ({ page }) => {
  await mount(page);
  await chip(page, 'matters').click();
  await expect(chip(page, 'matters')).toHaveAttribute('aria-pressed', 'false');
  const calls = await page.evaluate(() => (window as unknown as { __ipcCalls: string[] }).__ipcCalls);
  expect(calls).not.toContain('set_post_channel');
});

/** WCAG 2.2 non-text contrast (1.4.11): a control's glyph against what is beside it. */
const NON_TEXT_CONTRAST = 3;

/**
 * The highest contrast any pixel of a chip's picture has against the picture's
 * most common colour, the rail behind the glyph. Decoded in the page's own
 * canvas, so the measure is of what was painted.
 */
function glyphContrast(pngBase64: string): Promise<number> {
  return new Promise((done, fail) => {
    const img = new Image();
    img.onerror = () => fail(new Error('picture did not decode'));
    img.onload = () => {
      const canvas = document.createElement('canvas');
      canvas.width = img.width;
      canvas.height = img.height;
      const ctx = canvas.getContext('2d')!;
      ctx.drawImage(img, 0, 0);
      const px = ctx.getImageData(0, 0, img.width, img.height).data;
      const lin = (v: number): number => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);
      const lum = (r: number, g: number, b: number): number => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
      const counts = new Map<number, number>();
      for (let i = 0; i < px.length; i += 4) {
        const key = (px[i] << 16) | (px[i + 1] << 8) | px[i + 2];
        counts.set(key, (counts.get(key) ?? 0) + 1);
      }
      const bg = [...counts].sort((x, y) => y[1] - x[1])[0][0];
      const bgLum = lum((bg >> 16) & 255, (bg >> 8) & 255, bg & 255);
      let best = 1;
      for (let i = 0; i < px.length; i += 4) {
        const l = lum(px[i], px[i + 1], px[i + 2]);
        best = Math.max(best, (Math.max(l, bgLum) + 0.05) / (Math.min(l, bgLum) + 0.05));
      }
      done(best);
    };
    img.src = `data:image/png;base64,${pngBase64}`;
  });
}

for (const theme of ['light', 'dark'] as const) {
  test(`a dimmed chip's logo reads against the rail on a ${theme} page`, async ({ page }) => {
    await mount(page, theme);
    for (const id of ['matters', 'substack', 'threads']) {
      await expect(chip(page, id)).toHaveClass(/syndicator-disabled/);
      await expect(chip(page, id).locator('svg')).toBeVisible();
      const shot = await chip(page, id).screenshot({ animations: 'disabled' });
      const ratio = await page.evaluate(glyphContrast, shot.toString('base64'));
      expect(ratio, `${id} on a ${theme} page`).toBeGreaterThanOrEqual(NON_TEXT_CONTRAST);
    }
  });
}
