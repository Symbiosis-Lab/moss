import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * The browser panel's toolbar in a real engine: which end of a long host the
 * ellipsis takes, and where the identity sits, are cascade questions jsdom
 * cannot answer.
 */

const HERE = import.meta.dirname;
const ROOT = resolve(HERE, '../../..');
const UI = resolve(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const sheets = [
  readFileSync(resolve(UI, 'styles/shared/tokens.css'), 'utf8'),
  stripImports(readFileSync(resolve(UI, 'styles/shared/primitives.css'), 'utf8')),
  stripImports(readFileSync(resolve(UI, 'styles/shared/toast.css'), 'utf8')),
  stripImports(readFileSync(resolve(UI, 'style.css'), 'utf8')),
  stripImports(readFileSync(resolve(ROOT, 'app/style.css'), 'utf8')),
];
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'panel-chrome-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

const LONG = 'accounts.verylongsubdomain.matters.town';
const address = (host: string) => ({ host, secure: true, display: `https://${host}/login` });

async function mount(page: Page, width: number, host: string | null, login: 'matters' | 'ghost' | null = null) {
  await page.setContent('<!doctype html><html lang="en"><head><meta charset="utf-8"></head><body class="own-titlebar"></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(([w, a, l]) => (window as any).__panelChrome.mount(w, a, l), [width, host ? address(host) : null, login] as const);
  // The side width is published from a ResizeObserver callback.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** Horizontal boxes of the toolbar's parts, and whether a host's first and last characters are painted inside the label. */
function measure(page: Page) {
  return page.evaluate(() => {
    const q = (s: string) => document.querySelector(s)!.getBoundingClientRect();
    const label = document.querySelector('.moss-panel-chrome__label')!;
    const box = label.getBoundingClientRect();
    const text = label.firstChild as Text;
    const charBox = (i: number) => { const r = document.createRange(); r.setStart(text, i); r.setEnd(text, i + 1); return r.getBoundingClientRect(); };
    // WebKit reports a character under the ellipsis as a zero-width box.
    const inside = (r: DOMRect) => r.width > 0 && r.left >= box.left - 0.5 && r.right <= box.right + 0.5;
    return {
      toolbar: q('.moss-panel-chrome'), reserve: q('.moss-panel-chrome__reserve'),
      identity: q('.moss-panel-chrome__identity'), actions: q('.moss-panel-chrome__actions'),
      firstShown: inside(charBox(0)), lastShown: inside(charBox(text.length - 1)),
    };
  });
}

test('a long host keeps its registrable end and loses its start', async ({ page }) => {
  await mount(page, 360, LONG);
  const m = await measure(page);
  expect(m.lastShown).toBe(true);
  expect(m.firstShown).toBe(false);
});

test('at the narrowest split the identity stays clear of the traffic lights and the buttons', async ({ page }) => {
  await mount(page, 360, LONG);
  const m = await measure(page);
  expect(m.reserve.width).toBe(76);
  expect(m.identity.left).toBeGreaterThanOrEqual(m.reserve.right);
  expect(m.identity.right).toBeLessThanOrEqual(m.actions.left);
  expect(m.actions.right).toBeLessThanOrEqual(m.toolbar.right);
});

for (const width of [360, 560, 800]) {
  test(`the identity is centred on the panel at ${width} px`, async ({ page }) => {
    await mount(page, width, width === 800 ? 'matters.town' : LONG);
    const m = await measure(page);
    const centre = (r: { left: number; right: number }) => (r.left + r.right) / 2;
    expect(Math.abs(centre(m.identity) - centre(m.toolbar))).toBeLessThan(1);
  });
}

test('Ghost at the minimum split: the public-only link fits beside the host without overlap', async ({ page }) => {
  await mount(page, 420, 'myblog.ghost.io', 'ghost');
  const m = await measure(page);
  expect(m.identity.right).toBeLessThanOrEqual(m.actions.left);
  expect(m.actions.right).toBeLessThanOrEqual(m.toolbar.right);
  expect(m.lastShown).toBe(true);
});

for (const [width, offered] of [[779, false], [780, true], [1280, true]] as const) {
  test(`a page covering the preview at ${width}px ${offered ? 'offers' : 'does not offer'} the way back`, async ({ page }) => {
    await page.setViewportSize({ width, height: 600 });
    await mount(page, width, 'matters.town');
    await page.evaluate(() => {
      const divider = document.createElement('div');
      divider.id = 'moss-webview-divider';
      divider.className = 'moss-webview-divider';
      document.body.append(divider);
    });
    const button = page.locator('[data-action="show-preview"]');
    await expect(button).toBeHidden();

    await page.evaluate(() => document.body.classList.add('moss-panel-fills'));
    if (!offered) return expect(button).toBeHidden();
    await expect(button).toBeVisible();
    const m = await measure(page);
    expect(m.identity.right).toBeLessThanOrEqual(m.actions.left);
    const edge = await page.evaluate(() => {
      const el = document.getElementById('moss-webview-divider')!;
      const r = el.getBoundingClientRect();
      return { left: innerWidth - r.left, top: r.top, titlebar: parseFloat(getComputedStyle(document.body).getPropertyValue('--moss-titlebar-height')), painted: getComputedStyle(el).backgroundColor, hairline: getComputedStyle(el, '::before').display };
    });
    expect(edge.left).toBe(12);
    expect(edge.top).toBe(edge.titlebar);
    expect(edge.hairline).toBe('none');
    expect(edge.painted, 'nothing of the preview shows through').toMatch(/^rgb\(/);

    // The page draws nothing for the line, so its light is here, against the page.
    const light = () => page.evaluate(() => {
      const s = getComputedStyle(document.getElementById('moss-webview-divider')!, '::after');
      return { display: s.display, left: s.left, width: s.width, lit: s.backgroundColor !== 'rgba(0, 0, 0, 0)' };
    });
    expect(await light()).toEqual({ display: 'block', left: '0px', width: '2px', lit: false });
    await page.mouse.move(width - 6, 300);
    await expect.poll(async () => (await light()).lit).toBe(true);
  });
}

const toast = (page: Page, what: string | { longest: string }, id: string) =>
  page.evaluate(([w, i]) => (window as any).__panelChrome.toast(w, i), [what, id] as const);

for (const width of [779, 780, 1280]) {
  for (const login of ['matters', 'ghost'] as const) {
    test(`over a covering page at ${width}px with ${login}, a toast is one line in the titlebar, clear of the name and the buttons`, async ({ page }) => {
      await page.setViewportSize({ width, height: 600 });
      await mount(page, width, LONG, login);
      await page.evaluate(() => document.body.classList.add('moss-panel-fills'));
      for (const locale of ['en', 'de', 'zh-hans', 'zh-hant']) {
        await toast(page, 'An older one', 'older');
        await toast(page, { longest: locale }, locale);
        await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished)));
        await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
        const m = await measure(page);
        const boxes = await page.evaluate(() => [...document.querySelectorAll('.moss-toast')].filter((e) => e.getClientRects().length)
          .map((e) => ({ toast: e.getBoundingClientRect(), id: (e as HTMLElement).dataset.toastId, go: e.querySelector('.moss-toast-action--primary')!.getBoundingClientRect(), message: e.querySelector('.moss-toast-message')!.getBoundingClientRect() })));
        expect(boxes.map((b) => b.id), 'newest only').toEqual([locale]);
        const [{ toast: box, go, message }] = boxes;
        expect(box.top).toBeGreaterThanOrEqual(0);
        expect(box.bottom, 'inside the 48 px titlebar').toBeLessThanOrEqual(48);
        expect(m.identity.right, 'clear of the name').toBeLessThanOrEqual(box.left);
        expect(box.right, 'clear of the buttons').toBeLessThanOrEqual(m.actions.left);
        expect(message.height, 'one line').toBeLessThan(24);
        expect(message.width, 'some of it is read').toBeGreaterThan(60);
        expect(go.right).toBeLessThanOrEqual(box.right);
        expect(m.lastShown, 'the name keeps its registrable end').toBe(true);
      }
    });
  }
}

test('a cut toast in the covered titlebar: its action is pressable, and a press on its words brings the split back', async ({ page }) => {
  await page.setViewportSize({ width: 780, height: 600 });
  await mount(page, 780, 'matters.town');
  await page.evaluate(() => document.body.classList.add('moss-panel-fills'));
  const counts = () => page.evaluate(() => (window as any).__panelChrome.counts);
  await toast(page, 'Short', 'short');
  await page.locator('[data-toast-id="short"] .moss-toast-message').click();
  expect(await counts(), 'a toast read whole is not a way back').toEqual([0, 0]);
  await toast(page, { longest: 'en' }, 'long');
  await page.locator('[data-toast-id="long"] .moss-toast-action--primary').click();
  expect(await counts()).toEqual([1, 0]);
  await page.locator('[data-toast-id="long"] .moss-toast-message').click();
  expect(await counts()).toEqual([1, 1]);
});

for (const [width, cursor] of [[779, 'auto'], [780, 'pointer']] as const) {
  test(`at ${width}px a cut toast names its whole text, and only a press that does something gets a hand`, async ({ page }) => {
    await page.setViewportSize({ width, height: 600 });
    await mount(page, width, 'matters.town');
    await page.evaluate(() => document.body.classList.add('moss-panel-fills'));
    const message = (id: string) => page.locator(`[data-toast-id="${id}"] .moss-toast-message`);
    await toast(page, 'Short', 'short');
    await message('short').hover();
    expect(await message('short').getAttribute('title')).toBeNull();
    await expect(message('short')).toHaveCSS('cursor', 'auto');
    await toast(page, { longest: 'en' }, 'long');
    await message('long').hover();
    expect(await message('long').getAttribute('title')).toBe(await message('long').textContent());
    await expect(message('long')).toHaveCSS('cursor', cursor);
  });
}
