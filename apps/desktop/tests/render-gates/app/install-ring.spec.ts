import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the plugin tile's install ring
 * (`node_modules/@symbiosis-lab/moss-ui/src/ui/components/install-ring.ts`).
 *
 * Every claim here needs a real engine, for two different reasons.
 *
 * The first is measurement. The morph's whole correctness is "where does the
 * ink go on each frame", and the answer comes from `getBBox()` and
 * `getTotalLength()` — path geometry that jsdom does not implement at all. 
 * The failure it catches: mid-uncurl the two strokes swing far outside the box
 * when the tangent angle runs on a different clock from the curvature. Here it
 * is one number.
 *
 * The second is paint. The track recedes to 22% opacity as it BECOMES a ring
 * and is full strength as a bar — a value derived from the pose and applied as
 * a custom property, so it is a cascade question, and jsdom resolves no custom
 * properties.
 *
 * Asked of BOTH engines: moss's own windows are WebKit (WKWebView /
 * WebKitGTK), and chromium is where the CSS was authored. `d` is rewritten
 * from JS on purpose — CSS `d: path()` is unshipped in stable Safari — so a
 * regression that reintroduces a CSS-driven morph animates in chromium and
 * jump-cuts in the app, which is precisely the split only this pairing sees.
 *
 *   npx playwright test -c playwright/install-ring.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const tokensCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css');
const primitivesCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css');
const progressCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/progress.css');

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'install-ring-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of [tokensCss, primitivesCss, progressCss]) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('.install-ring')).toHaveCount(2);
}

type Named = 'plus' | 'minus' | 'ring0' | 'ring50' | 'ring100' | 'check' | 'fail';

/** The union bbox of both strokes of the frame ring, in viewBox units. */
async function extent(page: Page) {
  return page.evaluate(() => {
    const mk = document.querySelector('[data-tile="frames"]')!
      .querySelectorAll<SVGPathElement>('.install-ring__mk');
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const p of mk) {
      if (!p.getAttribute('d')) continue;
      const b = p.getBBox();
      x0 = Math.min(x0, b.x); y0 = Math.min(y0, b.y);
      x1 = Math.max(x1, b.x + b.width); y1 = Math.max(y1, b.y + b.height);
    }
    return { x0, y0, x1, y1 };
  });
}

async function lengths(page: Page): Promise<[number, number]> {
  return page.evaluate(() => {
    const mk = document.querySelector('[data-tile="frames"]')!
      .querySelectorAll<SVGPathElement>('.install-ring__mk');
    return [...mk].map((p) => (p.getAttribute('d') ? p.getTotalLength() : 0)) as [number, number];
  });
}

const poseAs = (page: Page, name: Named) => page.evaluate((n) => window.poseAs(n as never), name);
const frameAt = (page: Page, from: Named, to: Named, t: number) =>
  page.evaluate(([f, o, tt]) => window.frameAt(f as never, o as never, tt as number),
    [from, to, t] as const);

test.describe('install ring', () => {
  test.beforeEach(async ({ page }) => { await mount(page); });

  /*
   * The containment claim, and the reason this file exists. A morph whose
   * intermediate frames leave the tile is not a slightly-wrong animation; it
   * paints over its neighbours in the grid. 64 is the viewBox; the only slack
   * a correct tween needs is half the 2.5-unit stroke.
   */
  test('no frame of any transition leaves the tile', async ({ page }) => {
    const legs: Array<[Named, Named]> = [
      ['plus', 'ring0'], ['minus', 'ring0'],     // uncurl (growing: shape leads)
      ['ring100', 'check'], ['ring100', 'plus'], // collapse (length leads)
      ['ring100', 'fail'], ['fail', 'ring0'],    // fail, and the retry out of it
      ['check', 'minus'],
    ];
    for (const [from, to] of legs) {
      for (let i = 0; i <= 20; i++) {
        await frameAt(page, from, to, i / 20);
        const e = await extent(page);
        expect(
          e.x0 > -1.3 && e.y0 > -1.3 && e.x1 < 65.3 && e.y1 < 65.3,
          `${from} → ${to} at t=${i / 20} escaped the ring box: ${JSON.stringify(e)}`,
        ).toBe(true);
      }
    }
  });

  /*
   * "Never long and wrong at the same time." Collapsing out of the ring
   * shortens first and straightens second, so the frames in the middle are
   * short — if the shape led instead, a full-circumference stroke would
   * straighten into a bar several tiles wide before shrinking. Measured as
   * arc length, which is the quantity that rule is about.
   */
  test('collapsing out of the ring shortens before it straightens', async ({ page }) => {
    await poseAs(page, 'ring100');
    const [track] = await lengths(page);
    await frameAt(page, 'ring100', 'check', 0.5);
    const [halfway] = await lengths(page);
    expect(halfway).toBeLessThan(track * 0.5);
  });

  /*
   * The four states have to be four pictures. Three of them are the same two
   * strokes differing only in length and curvature, which is the family of
   * difference that survives every non-rendering test.
   */
  test('the poses are visually distinct', async ({ page }) => {
    const seen: string[] = [];
    for (const name of ['plus', 'minus', 'ring50', 'ring100', 'check', 'fail'] as Named[]) {
      await poseAs(page, name);
      const [a, b] = await lengths(page);
      const e = await extent(page);
      seen.push(`${a.toFixed(1)}/${b.toFixed(1)}/${(e.x1 - e.x0).toFixed(1)}x${(e.y1 - e.y0).toFixed(1)}`);
    }
    expect(new Set(seen).size).toBe(seen.length);
  });

  /* The check is one bent line, not two crossing ones: its arms share the
     elbow, so the drawn ink is a single connected run. In an engine that is
     the cheapest possible statement — the union bbox of the two arms is no
     bigger than the longer arm's own reach. */
  test('the check reads as a check, not a cross', async ({ page }) => {
    await poseAs(page, 'check');
    const check = await extent(page);
    await poseAs(page, 'fail');
    const cross = await extent(page);
    // A cross is symmetric about its centre; a check is wider than it is tall.
    expect(check.x1 - check.x0).toBeGreaterThan((check.y1 - check.y0) * 1.2);
    expect(Math.abs((cross.x1 - cross.x0) - (cross.y1 - cross.y0))).toBeLessThan(1);
  });

  /* The circle round the sign sits on the ring's lower-left point over a disc
     of the page colour, and leaves while the ring runs. */
  test('the badge circle rests at the lower left and leaves as the ring forms', async ({ page }) => {
    const badge = () => page.evaluate(() => {
      const g = document.querySelector<SVGGElement>('[data-tile="frames"] .install-ring__badge')!;
      const b = g.querySelector<SVGCircleElement>('.install-ring__circle')!.getBBox();
      return { cx: b.x + b.width / 2, cy: b.y + b.height / 2, d: b.width, op: getComputedStyle(g).opacity };
    });
    const q = 28.5 * Math.SQRT1_2;
    for (const rest of ['plus', 'minus', 'check'] as const) {
      await poseAs(page, rest);
      const c = await badge();
      expect(Math.abs(c.cx - (32 - q))).toBeLessThan(0.1);
      expect(Math.abs(c.cy - (32 + q))).toBeLessThan(0.1);
      expect(c.d).toBeCloseTo(14, 1);
      expect(c.op).toBe('1');
    }
    await poseAs(page, 'ring50');
    expect((await badge()).op).toBe('0');
  });

  /* Paint: the track recedes only once it IS a ring. As a bar (the plus) both
     strokes are equally inked — a plus with one pale arm was shipped once,
     from the days when this was an argument each call site had to remember. */
  test('the track recedes as a ring and is full strength as a bar', async ({ page }) => {
    const trackOpacity = () => page.locator('[data-tile="frames"] .install-ring__mk--track')
      .evaluate((el) => Number.parseFloat(getComputedStyle(el).strokeOpacity));

    await poseAs(page, 'plus');
    expect(await trackOpacity()).toBeCloseTo(1, 2);
    await poseAs(page, 'ring50');
    expect(await trackOpacity()).toBeLessThan(0.4);
  });

  /* Weight, like the fade above it, is a property of the pose — light while
     the stroke is a straight mark, full while it is the progress ring. Both
     ends have to be measured in an engine: the value reaches CSS through a
     custom property, and a `stroke-width: var(--install-ring-w, 2.5)` whose
     var never arrives computes to the fallback and looks entirely correct
     while the resting plus is silently back to the heavy weight this test
     exists to prevent. jsdom resolves no custom properties and computes no
     stroke width, so nowhere else can ask. */
  test('the resting mark is lighter than the progress ring', async ({ page }) => {
    const width = () => page.locator('[data-tile="frames"] .install-ring__mk').first()
      .evaluate((el) => Number.parseFloat(getComputedStyle(el).strokeWidth));

    await poseAs(page, 'plus');
    const rest = await width();
    await poseAs(page, 'ring50');
    const ring = await width();

    expect(rest).toBeLessThan(ring * 0.8);
    // Neither end may collapse to the fallback: that is exactly how a missing
    // custom property would present.
    expect(rest).toBeGreaterThan(1);
    expect(ring).toBeGreaterThan(2);
  });

  /* Tone is a cascade fact: three states of the live ring differ by computed
     stroke alone, which is the same trap `channel-lamp` guards. The settle
     wait is not padding — the ink CROSSFADES (`transition: stroke 180ms`), so
     reading it on the same tick reports the colour being left behind, and both
     engines were happy to call three tones one. */
  test('rest, busy and error inks are three different colours', async ({ page }) => {
    const stroke = async () => {
      await page.waitForTimeout(250);
      return page.locator('[data-tile="live"] .install-ring__mk').first()
        .evaluate((el) => getComputedStyle(el).stroke);
    };

    const accent = await stroke();
    await page.evaluate(() => window.setLive('minus'));
    const muted = await stroke();
    await page.evaluate(() => {
      document.querySelector<SVGElement>('[data-tile="live"] .install-ring')!.dataset.tone = 'error';
    });
    const error = await stroke();

    expect(new Set([accent, muted, error]).size).toBe(3);
    for (const c of [accent, muted, error]) expect(c).not.toBe('rgba(0, 0, 0, 0)');
  });
});
