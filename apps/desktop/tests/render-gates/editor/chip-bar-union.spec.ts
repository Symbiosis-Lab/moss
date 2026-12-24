/**
 * Layout guard for the union chip (Children, Series): the pill states the
 * value once, in words, and the popover is a three-way segmented row
 * [On] [Off] [Folder…] whose folder picker appears only on Folder….
 *
 * Mounts the REAL ChipBar (harness/chip-bar-union-harness.ts) over the real
 * stylesheets and opens the real popover by clicking the real chip, in
 * Chromium AND WebKit (moss ships on WKWebView). Claims that are pixels: one
 * chip height across states; a long folder ellipsizes inside the pill; the
 * three segments share one row and fit the popover in English and zh-hans;
 * the picker sits below the row and only shows for the folder state; the
 * selected segment reads differently.
 *
 * Config: playwright/editor-chrome-geometry.config.ts
 */
import { test, expect, type Page, type TestInfo } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const css = (p: string) => readFileSync(resolve(ROOT, p), 'utf8').replace(/@import\s+['"][^'"]*['"];/g, '');
const sheets = ['shared/tokens.css', 'shared/primitives.css', 'shared/tooltip.css'].map(f => css(`node_modules/@symbiosis-lab/moss-ui/src/ui/styles/${f}`))
  .concat(["node_modules/@symbiosis-lab/moss-ui/src/ui/style.css", "node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"].map(css));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness/chip-bar-union-harness.ts')],
  bundle: true, format: 'iife', platform: 'browser', target: 'safari15', write: false,
}).outputFiles[0].text;

const LONG = '[[content/sections/a-very-long-section-folder-name-that-overflows]]';
const CASES: Record<string, { lang: string; values: Record<string, unknown> }> = {
  on: { lang: 'en', values: { children: true } },
  off: { lang: 'en', values: { children: false } },
  folder: { lang: 'en', values: { children: '[[News]]' } },
  long: { lang: 'en', values: { children: LONG } },
  zhOn: { lang: 'zh-hans', values: { children: true } },
  zhFolder: { lang: 'zh-hans', values: { children: '[[新闻]]' } },
};

async function mountBar(page: Page, c: { lang: string; values: Record<string, unknown> }, width?: number) {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body style="margin:0"></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addStyleTag({ content: '*,*::before,*::after{transition:none!important;animation:none!important}' });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(([l, v, w]) => (window as any).mountUnion(l, v, w), [c.lang, c.values, width] as const);
}

async function mount(page: Page, name: string, openPop = true) {
  await mountBar(page, CASES[name]);
  await page.waitForSelector('.chip[data-key="children"]');
  if (openPop) {
    await page.locator('.chip[data-key="children"]').click();
    await page.waitForSelector('.pop .pop-union-seg');
  }
}

const rect = (page: Page, sel: string) =>
  page.evaluate((s) => {
    const r = document.querySelector(s)!.getBoundingClientRect();
    return { l: r.left, r: r.right, t: r.top, b: r.bottom, w: r.width, h: r.height };
  }, sel);

test('every pill is one chip height; a long folder ellipsizes instead of stretching it', async ({ page }) => {
  const heights: number[] = [];
  for (const n of Object.keys(CASES)) {
    await mount(page, n, false);
    heights.push((await rect(page, '.chip[data-key="children"]')).h);
  }
  expect(Math.max(...heights) - Math.min(...heights)).toBeLessThanOrEqual(1);

  await mount(page, 'long', false);
  const v = await page.evaluate(() => {
    const el = document.querySelector('.chip[data-key="children"] .chip-value') as HTMLElement;
    return { clipped: el.scrollWidth > el.clientWidth, w: el.getBoundingClientRect().width, title: el.title };
  });
  expect(v.clipped).toBe(true);
  expect(v.w).toBeLessThanOrEqual(181);
  expect(v.title).toContain('content/sections/');
});

test('the three segments share one row and fit the popover, in English and zh-hans', async ({ page }) => {
  for (const n of ['on', 'long', 'zhOn', 'zhFolder']) {
    await mount(page, n);
    const pop = await rect(page, '.pop');
    const segs = await page.evaluate(() =>
      Array.from(document.querySelectorAll('.pop .pop-union-seg')).map(e => {
        const r = e.getBoundingClientRect();
        return { l: r.left, r: r.right, t: r.top };
      }));
    expect(segs).toHaveLength(3);
    expect(Math.max(...segs.map(s => s.t)) - Math.min(...segs.map(s => s.t))).toBeLessThanOrEqual(1);
    expect(segs[0].l).toBeGreaterThanOrEqual(pop.l);
    expect(segs[2].r).toBeLessThanOrEqual(pop.r);
  }
});

test('the picker shows only for Folder…, below the row and inside the popover', async ({ page }) => {
  for (const n of ['on', 'off', 'zhOn']) {
    await mount(page, n);
    expect(await page.locator('.pop .pop-union-picker').isVisible()).toBe(false);
  }
  for (const n of ['folder', 'long', 'zhFolder']) {
    await mount(page, n);
    const row = await rect(page, '.pop .pop-union-row');
    const inp = await rect(page, '.pop .pop-union-folder');
    const pop = await rect(page, '.pop');
    expect(inp.t).toBeGreaterThanOrEqual(row.b);
    expect(inp.l).toBeGreaterThanOrEqual(pop.l);
    expect(inp.r).toBeLessThanOrEqual(pop.r);
  }
});

test('the selected segment reads differently from the others', async ({ page }) => {
  await mount(page, 'off');
  const bg = await page.evaluate(() =>
    Array.from(document.querySelectorAll('.pop .pop-union-seg')).map(e => getComputedStyle(e).backgroundColor));
  expect(bg[1]).not.toBe(bg[0]);
  expect(bg[0]).toBe(bg[2]);
});

test('screenshots: pill + popover in each state', async ({ page }, info: TestInfo) => {
  await page.setViewportSize({ width: 460, height: 190 });
  for (const n of Object.keys(CASES)) {
    await mount(page, n);
    await page.screenshot({ path: info.outputPath(`union-${n}-${info.project.name}.png`) });
  }
});

const FOLDING = ['alpha', 'bravo', 'charlie', 'delta', 'echo'];
// From most chips in the bar down to a bar no single chip fits in.
for (const width of [600, 480, 360, 240, 150]) {
  test(`a property opened from the +N menu stays by its chip in a ${width}px bar`, async ({ page }) => {
    await mountBar(page, { lang: 'en', values: Object.fromEntries(FOLDING.map(k => [k, 'a value of some length'])) }, width);
    const settle = () => page.evaluate(() => new Promise<void>(done =>
      requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => done())))));
    for (let opened = 0; opened < 3; opened++) {
      await settle();
      const key = await page.evaluate((keys) => keys.find(k =>
        (document.querySelector(`.chip[data-key="${k}"]`) as HTMLElement).style.display === 'none'), FOLDING);
      expect(key, 'the bar folds').toBeTruthy();
      await page.locator('.chip-unified-btn').click();
      await page.locator('.omenu .orow', { hasText: new RegExp(key!, 'i') }).click();
      await page.waitForSelector('.pop');
      await settle();

      const at = await page.evaluate((k) => {
        const chip = document.querySelector(`.chip[data-key="${k}"]`) as HTMLElement;
        const shown = chip.style.display !== 'none';
        chip.style.display = '';
        const fits = chip.offsetWidth <= document.querySelector('.chip-track')!.clientWidth;
        if (!shown) chip.style.display = 'none';
        return { shown, fits };
      }, key!);
      expect(at.shown, `${key} is in the bar when it fits there`).toBe(at.fits);
      if (width === 600 || width === 150) expect(at.fits, 'the sweep reaches both cases').toBe(width === 600);
      const [pop, bar, track] = [await rect(page, '.pop'), await rect(page, '.chip-bar'), await rect(page, '.chip-track')];
      expect(pop.t, 'the field opens under the bar').toBeGreaterThanOrEqual(bar.b - 8);
      const left = at.shown ? (await rect(page, `.chip[data-key="${key}"]`)).l : track.l;
      expect(Math.abs(pop.l - left), 'and by its chip, or where the chip was').toBeLessThanOrEqual(1);

      await page.keyboard.press('Escape');
      await settle();
      const focused = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement;
        return el.dataset.key ?? el.className;
      });
      expect(focused, 'the keyboard stays in the bar').toContain(at.fits ? key! : 'chip-unified-btn');
    }
  });
}
