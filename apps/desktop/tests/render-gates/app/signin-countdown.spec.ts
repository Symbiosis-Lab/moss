import { test, expect, type Page } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the drop moss draws over the browser panel's own page while
 * it closes the panel or hands it to the next channel: the committed
 * `panel_drop.js`, wrapped as `transition.rs` evaluates it, on a page moss does
 * not own, in real time on a real engine. The test keeps the closed shadow
 * root the drop attaches, to read its canvas. Both engines; the panel is WebKit.
 *
 *   npx playwright test -c playwright/signin-countdown.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const DROP = readFileSync(resolve(ROOT, '../../crates/moss-desktop/src/plugins/runtime/browser/panel_drop.js'), 'utf8');
const script = (options: object) => `((__mossDrop)=>{${DROP}})(${JSON.stringify({ ms: 2700, ...options })});`;

const PANEL = { width: 440, height: 700 };
const PAPER = [244, 239, 230];

declare global { interface Window { dropRoot?: ShadowRoot } }
/** A signed-in page, with styles that would hide a drop drawn in its DOM. */
const SIGNED_IN = `<!doctype html><html><head><meta charset="utf-8"><style>
  body { margin: 0; background: rgb(${PAPER}); font: 16px Georgia, serif; }
  div, canvas, span, p { display: none !important; }
  header { padding: 16px; background: #2a6f4e; color: white; }
</style></head><body><header>Welcome back, Ada</header></body></html>`;

async function open(page: Page): Promise<void> {
  await page.setViewportSize(PANEL);
  await page.setContent(SIGNED_IN);
  await page.evaluate(() => {
    const attach = Element.prototype.attachShadow;
    Element.prototype.attachShadow = function (init) { return (window.dropRoot = attach.call(this, init)); };
  });
}
const draw = (page: Page, options: object = {}) =>
  page.evaluate((s) => { (0, eval)(s); return performance.now(); }, script(options));

/** The drop's painted pixels. */
const inked = (page: Page) => page.evaluate(() => {
  const c = window.dropRoot!.querySelector('canvas')!;
  const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
  let n = 0;
  for (let i = 3; i < d.length; i += 4) if (d[i] > 20) n++;
  return n;
});
const words = (page: Page) => page.evaluate(() => window.dropRoot?.querySelector('[role="timer"]')?.textContent ?? '');
const centre = (page: Page) => page.evaluate(() => {
  const r = window.dropRoot!.querySelector('canvas')!.getBoundingClientRect();
  return [r.x + r.width / 2, r.y + r.height / 2];
});

test('lies over the page, which stays in view, and dries to a dot at its centre in 2.7 s', async ({ page }) => {
  await open(page);
  const header = await page.locator('header').screenshot();
  const t0 = await draw(page, { words: 'Signed in · closing in {n}' });
  expect(await page.locator('moss-panel-drop').boundingBox()).toMatchObject({ x: 0, y: 0, ...PANEL });
  expect(await page.locator('header').screenshot(), 'the page beyond the drop is untouched').toEqual(header);
  const [x, y] = await centre(page);
  expect(x).toBeCloseTo(PANEL.width / 2, 0);
  expect(y).toBeCloseTo(PANEL.height / 2, 0);

  const seen: string[] = [];
  let wet = 0;
  await expect.poll(async () => {
    const m = (await words(page)).match(/closing in \d/);
    if (m && seen.at(-1) !== m[0]) seen.push(m[0]);
    if (!wet) wet = await inked(page);
    return page.evaluate((t) => performance.now() - t, t0);
  }, { intervals: [40], timeout: 5000 }).toBeGreaterThan(2900);
  expect(seen).toEqual(['closing in 3', 'closing in 2', 'closing in 1']);
  expect(wet, 'the drop is painted').toBeGreaterThan(1000);
  const dot = await inked(page);
  expect(dot, 'a dot, not a smaller drop').toBeLessThan(wet / 20);
  expect(dot, 'still there until the page goes').toBeGreaterThan(20);
});

test('a second drop on the page replaces the first, and a reduced-motion drop steps once a second', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page);
  await draw(page);
  const t0 = await draw(page);
  await expect(page.locator('moss-panel-drop')).toHaveCount(1);
  const sizes: number[] = [];
  for (const at of [400, 800, 1300, 1700, 2200, 2600]) {
    await page.waitForFunction(([t, at]) => performance.now() - t > at, [t0, at]);
    sizes.push(await inked(page));
  }
  expect(sizes[0]).toBe(sizes[1]);
  expect(sizes[2]).toBe(sizes[3]);
  expect(sizes[4]).toBe(sizes[5]);
  expect(sizes[2]).toBeLessThan(sizes[0]);
  expect(sizes[4]).toBeLessThan(sizes[2]);
});

test('takes its ink and pool from the page it lies on, whatever moss\'s theme', async ({ page }) => {
  const look = () => page.evaluate(() => {
    const c = window.dropRoot!.querySelector('canvas')!;
    const d = c.getContext('2d')!.getImageData(c.width / 2, c.height / 2, 1, 1).data;
    const pool = (window.dropRoot!.firstElementChild!.firstElementChild as HTMLElement).style.background;
    return { ink: d[0] + d[1] + d[2], pool };
  });
  await open(page);
  await draw(page);
  const light = await look();
  expect(light.ink, 'dark ink on a light page').toBeLessThan(3 * 90);
  expect(light.pool).toContain(`rgb(${PAPER.join(', ')})`);

  await page.evaluate(() => { document.body.style.background = 'rgb(17, 17, 17)'; });
  await draw(page);
  const dark = await look();
  expect(dark.ink, 'light ink on a dark page').toBeGreaterThan(3 * 170);
  expect(dark.pool).toContain('rgb(17, 17, 17)');
});
