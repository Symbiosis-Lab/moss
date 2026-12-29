import { test, expect, type Page, type Locator } from '../../support/browser-test';
import { animationsDone } from '../../../../../tests/support/settled';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the publish receipt's Live row and its state mark
 *
 * The mark is one SVG — a ring, a check polyline, an attention bar — morphed
 * between pending/done/attention/unknown by rewriting `data-state`, never by
 * swapping the node (`PublishReceiptModal.applyLive`). Three facts about that
 * only an engine can answer, which is why this lives here and not in a jsdom
 * unit test (jsdom implements no cascade and resolves no transition):
 *
 *   - The two attention-state live values (`unreachable_here`, `incomplete`)
 *     both render `data-state="attention"`, but "the mark looks the same" is
 *     a paint question, not an attribute question — a rule that sets the
 *     ATTRIBUTE right while failing to paint the bar is invisible to
 *     everything but a real cascade.
 *   - The pending ring's spin is real motion (`moss-spin`, 1.2s linear) gated
 *     to `prefers-reduced-motion: no-preference` — whether that gate actually
 *     holds is a `prefers-reduced-motion` media query, which jsdom does not
 *     evaluate.
 *   - A transition's correctness is not a property of its endpoints: the checking→live morph is sampled mid-flight, not
 *     only before and after, so a rule that jumps straight to the end state
 *     instead of tweening it still fails here.
 *
 * Asked of BOTH engines — moss's own windows are WebKit (WKWebView /
 * WebKitGTK), chromium is where the CSS is authored — and in BOTH themes,
 * since the mark's colors are theme tokens while its geometry is not.
 *
 * The subject is the shipped code: `harness/publish-receipt-live-harness.ts`
 * renders through the real `PublishReceiptModal`, so a row builder that stops
 * emitting a mark, or a stylesheet that stops transitioning one, fails here.
 *
 *   npx playwright test -c playwright/publish-receipt-live.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const tokensCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css');
const primitivesCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css');
const progressCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/progress.css');
const modalCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css');
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'publish-receipt-live-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

type Theme = 'light' | 'dark';
type ReceiptLive = 'checking' | 'live' | 'unreachable_here' | 'offline' | 'incomplete';

async function mount(page: Page, theme: Theme): Promise<void> {
  await page.setContent(
    `<!doctype html><html${theme === 'dark' ? ' data-theme="dark"' : ''}><head><meta charset="utf-8"></head><body></body></html>`,
  );
  for (const content of [tokensCss, primitivesCss, progressCss, modalCss, appCss]) {
    await page.addStyleTag({ content });
  }
  await page.addScriptTag({ content: bundle });
  await page.waitForFunction(() => Boolean((window as never as { receiptHarness?: unknown }).receiptHarness));
}

const openReceipt = (page: Page, live: ReceiptLive) =>
  page.evaluate((l) => (window as never as { receiptHarness: { openReceipt(x: string): void } }).receiptHarness.openReceipt(l), live);

const applyLive = (page: Page, state: ReceiptLive) =>
  page.evaluate((s) => (window as never as { receiptHarness: { applyLive(x: string): void } }).receiptHarness.applyLive(s), state);

const liveRow = (page: Page): Locator => page.locator('[data-row="live"]');
const mark = (page: Page): Locator => liveRow(page).locator('svg.mark');
const ring = (page: Page): Locator => liveRow(page).locator('.mark-ring');
const check = (page: Page): Locator => liveRow(page).locator('.mark-check');
const bar = (page: Page): Locator => liveRow(page).locator('.mark-bar');
const title = (page: Page): Locator => page.locator('.moss-modal-title');

/** The used-value dasharray, as `[on, off]` numbers regardless of engine unit formatting. */
async function dasharray(el: Locator): Promise<[number, number]> {
  const raw = await el.evaluate((e) => getComputedStyle(e).strokeDasharray);
  const [on, off] = raw.match(/[\d.]+/g)!.map(Number);
  return [on, off];
}
async function dashoffset(el: Locator): Promise<number> {
  return Number.parseFloat(await el.evaluate((e) => getComputedStyle(e).strokeDashoffset));
}
async function opacity(el: Locator): Promise<number> {
  return Number.parseFloat(await el.evaluate((e) => getComputedStyle(e).opacity));
}
async function stroke(el: Locator): Promise<string> {
  return el.evaluate((e) => getComputedStyle(e).stroke);
}
async function animationName(el: Locator): Promise<string> {
  return el.evaluate((e) => getComputedStyle(e).animationName);
}

/**
 * The mark's own box, in coordinates relative to its row rather than the
 * viewport. `.moss-modal` is centred with `top: 50%` + `transform:
 * translate(-50%, -50%)` (modal.css), so any row's text reflowing to a
 * different number of lines resizes the modal and re-centres the whole
 * thing — moving every row in viewport space even though nothing about the
 * mark itself changed. That is a real, expected effect of `applyLive`
 * swapping the Live row's detail text (`"Checking…"` to `"Home page served
 * the new version"`, publish-verify-strings.ts): on WebKitGTK's wider
 * fallback fonts (CI) that string wraps to a second line where
 * it didn't locally, growing the modal ~15px and shifting viewport
 * coordinates by half that. The mark's own box — position within its row,
 * width, height — is what the "never swapped, only stroke
 * properties change" actually claims, so that is what this measures.
 */
async function markOffset(page: Page): Promise<{ x: number; y: number; width: number; height: number }> {
  return page.evaluate(() => {
    const row = document.querySelector('[data-row="live"]')!.getBoundingClientRect();
    const svg = document.querySelector('[data-row="live"] svg.mark')!.getBoundingClientRect();
    return { x: svg.x - row.x, y: svg.y - row.y, width: svg.width, height: svg.height };
  });
}

const RING_C = 34.56;

for (const theme of ['light', 'dark'] as const) {
  test.describe(theme, () => {
    test.beforeEach(async ({ page }) => {
      await mount(page, theme);
    });

    /**
     * FIVE LIVE VALUES, FOUR PAINTED GROUPINGS.
     *
     * `unreachable_here`/`incomplete` both render `data-state="attention"`
     * and must both actually paint the bar — asserted per state, not once
     * for the grouping, so a regression naming only one of the two states
     * still fails here.
     */
    test('the address reads as a link, with no button box around it', async ({ page }) => {
      await openReceipt(page, 'live');
      const host = page.locator('.receipt-host').first();
      const box = await host.evaluate((e) => {
        const cs = getComputedStyle(e);
        return { bg: cs.backgroundColor, border: cs.borderTopWidth, pad: cs.paddingLeft };
      });
      expect(box).toEqual({ bg: 'rgba(0, 0, 0, 0)', border: '0px', pad: '0px' });
    });

    const cases: Array<[ReceiptLive, 'pending' | 'done' | 'attention' | 'unknown']> = [
      ['checking', 'pending'],
      ['live', 'done'],
      ['unreachable_here', 'attention'],
      ['incomplete', 'attention'],
      ['offline', 'unknown'],
    ];
    for (const [live, markState] of cases) {
      test(`live="${live}" paints the mark as "${markState}"`, async ({ page }) => {
        await openReceipt(page, live);
        await expect(mark(page)).toHaveAttribute('data-state', markState);

        const [ringOn] = await dasharray(ring(page));
        const ringColor = await stroke(ring(page));
        expect(ringColor).not.toBe('rgb(0, 0, 0)'); // a real token, not an unresolved fallback

        if (markState === 'pending') {
          // The static 3/4-open arc — the sweep the spin (below) rotates.
          expect(ringOn).toBeCloseTo(RING_C * 0.75, 1);
          expect(await opacity(check(page))).toBe(0);
          expect(await opacity(bar(page))).toBe(0);
        } else {
          // done/attention/unknown all close the ring to a full circle —
          // only the check, the bar and the color tell them apart.
          expect(ringOn).toBeCloseTo(RING_C, 1);
        }

        if (markState === 'done') {
          expect(await dashoffset(check(page))).toBe(0);
          expect(await opacity(check(page))).toBe(1);
          expect(await opacity(bar(page))).toBe(0);
        }

        // The exact rule this gate exists to protect: comment out
        // `.mark[data-state="attention"] .mark-bar { stroke-dashoffset: 0;
        // opacity: 1; }` and unreachable_here/incomplete fail here.
        if (markState === 'attention') {
          expect(await dashoffset(bar(page))).toBe(0);
          expect(await opacity(bar(page))).toBe(1);
          expect(await opacity(check(page))).toBe(0);
        }

        if (markState === 'unknown') {
          expect(await opacity(check(page))).toBe(0);
          expect(await opacity(bar(page))).toBe(0);
        }
      });
    }

    /**
     * The amber attention color and the neutral unknown color have to
     * actually differ, in both themes — the channel-lamp precedent for why
     * this needs an engine: a token that resolves to the same value as its
     * neighbour reads as "everything is fine" either way.
     */
    test('attention resolves to a different ring stroke than unknown', async ({ page }) => {
      await openReceipt(page, 'unreachable_here');
      const attentionColor = await stroke(ring(page));
      await openReceipt(page, 'offline');
      const unknownColor = await stroke(ring(page));
      expect(attentionColor).not.toBe(unknownColor);
    });

    /**
     * THE PENDING RING SPINS, UNLESS THE VIEWER ASKED IT NOT TO.
     *
     * `.mark[data-state="pending"] .mark-ring { animation: moss-spin … }`
     * lives inside `@media (prefers-reduced-motion: no-preference)` — this
     * page's default context carries no motion preference, so the animation
     * should be live; switching the context's preference live (Playwright's
     * `emulateMedia`) should drop it to `none` with no reload needed, which
     * is the media query actually re-evaluating, not a one-time read.
     */
    test('the pending ring spins outside reduced motion, and holds still under it', async ({ page }) => {
      await openReceipt(page, 'checking');
      expect(await animationName(ring(page))).toBe('moss-spin');

      await page.emulateMedia({ reducedMotion: 'reduce' });
      expect(await animationName(ring(page))).toBe('none');
    });

    /**
     * THE CHECKING→LIVE MORPH: sampled mid-flight, settled, and measured for
     * layout shift — the correctness of a transition is not a
     * property of its endpoints — plus the title's own fade-through
     * (`.fading`) settling in step with the mark rather than
     * jumping ahead of or behind it.
     */
    test('checking morphs into live without a layout shift, mid-transition included', async ({ page }) => {
      await openReceipt(page, 'checking');
      const bboxBefore = await markOffset(page);
      const [startOn] = await dasharray(ring(page));
      expect(startOn).toBeCloseTo(RING_C * 0.75, 1);

      // Sample inside the rendering loop, starting before the mutation. The
      // title's JS timer and the SVG's CSS transitions have independent clocks;
      // requiring their intermediate states in one remote poll races WebKit.
      //
      // A loaded machine can draw no frame for longer than the ring's 250ms or
      // the check's 100ms transition lasts. So their mid-flight values are read
      // by pausing each transition at its own midpoint through the Web
      // Animations API — a value that exists whatever the frame rate — instead
      // of hoping a rAF lands inside the window.
      const { samples, mid } = await page.evaluate(() => new Promise<{
        samples: { x: number; y: number }[];
        mid: { ring: number; opacity: number; fading: boolean };
      }>((resolve) => {
        const row = document.querySelector('[data-row="live"]')!;
        const svg = document.querySelector('[data-row="live"] svg.mark')!;
        const samples: { x: number; y: number }[] = [];
        const mid = { ring: NaN, opacity: NaN, fading: false };
        /** The value halfway through the transition of `property`, which then runs on; NaN when it snaps. */
        const halfway = (selector: string, property: 'opacity' | 'stroke-dasharray') => {
          const style = getComputedStyle(svg.querySelector(selector)!);
          // Reading a computed value flushes style, which is what starts the
          // transition; only then does getAnimations() have it to return.
          style.getPropertyValue(property);
          const transition = svg.querySelector(selector)!.getAnimations().find((a) => (a as CSSTransition).transitionProperty === property);
          if (!transition) return NaN;
          transition.pause();
          transition.currentTime = Number(transition.effect!.getComputedTiming().duration) / 2;
          const value = Number.parseFloat(style.getPropertyValue(property));
          transition.play();
          return value;
        };
        let start: number;
        function frame(now: number) {
          start ??= now;
          // Relative to the row's own box, not the viewport: the title's
          // fade-through and the Live row's own detail text (`"Checking…"`
          // to `"The pages you changed show the new version"`) are both mid-flight
          // here too, and either can reflow to a different line count on a
          // loaded engine's fonts, resizing the centred `.moss-modal` and
          // moving every row in viewport space with it. None of that is the
          // mark moving.
          const rowRect = row.getBoundingClientRect();
          const rect = svg.getBoundingClientRect();
          samples.push({ x: rect.x - rowRect.x, y: rect.y - rowRect.y });
          if (now - start < 600) requestAnimationFrame(frame);
          else resolve({ samples, mid });
        }
        requestAnimationFrame((now) => {
          frame(now);
          (window as never as { receiptHarness: { applyLive(x: string): void } }).receiptHarness.applyLive('live');
          // The title's fade is a 100ms JS timer, the same window a slow frame
          // steps over (WebKitGTK on CI: no rAF sample ever saw
          // `.fading`). The class goes on synchronously with the morph, so it
          // is read here; its removal is asserted with the settled state below.
          mid.fading = document.querySelector('.moss-modal-title')!.classList.contains('fading');
          mid.ring = halfway('.mark-ring', 'stroke-dasharray');
          mid.opacity = halfway('.mark-check', 'opacity');
        });
      }));
      // One run should list every failing assertion, so mid-flight and settled
      // checks report together.
      expect.soft(mid.ring, 'the ring must close through a real transition, not snap').toBeGreaterThan(RING_C * 0.75);
      expect.soft(mid.ring).toBeLessThan(RING_C);
      expect.soft(mid.opacity, 'the check mark must fade through a real opacity transition, not snap').toBeGreaterThan(0);
      expect.soft(mid.opacity).toBeLessThan(1);
      expect.soft(mid.fading, 'the title must enter its fade-through with the morph').toBe(true);
      for (const sample of samples) {
        expect.soft(sample.x).toBeCloseTo(bboxBefore.x, 1);
        expect.soft(sample.y).toBeCloseTo(bboxBefore.y, 1);
      }

      // Settled: the ring closed, the check landed, the title swapped and
      // faded back in — and the mark's own box never moved relative to its
      // row, because only stroke properties changed.
      await expect(mark(page)).toHaveAttribute('data-state', 'done');
      await animationsDone(mark(page), { subtree: true });
      const [endOn, endOff] = await dasharray(ring(page));
      expect.soft(endOn).toBeCloseTo(RING_C, 1);
      expect.soft(endOff).toBeCloseTo(0, 1);
      expect.soft(await dashoffset(check(page))).toBe(0);
      expect.soft(await opacity(check(page))).toBe(1);
      await expect.soft(title(page)).not.toHaveClass(/fading/);

      const bboxAfter = await markOffset(page);
      expect.soft(bboxAfter.x).toBeCloseTo(bboxBefore.x, 1);
      expect.soft(bboxAfter.y).toBeCloseTo(bboxBefore.y, 1);
      expect.soft(bboxAfter.width).toBeCloseTo(bboxBefore.width, 1);
      expect.soft(bboxAfter.height).toBeCloseTo(bboxBefore.height, 1);
    });
  });
}

test('a removed file still served turns the Website row amber, the bar painted', async ({ page }, info) => {
  await mount(page, 'light');
  await page.evaluate(() =>
    (window as never as { receiptHarness: { openRemovedAddresses(l: string): void } }).receiptHarness.openRemovedAddresses('zh-hans'));

  await expect(page.locator('[data-row^="page:"]')).toHaveCount(0);
  const row = liveRow(page);
  await expect(row.locator('svg.mark')).toHaveAttribute('data-state', 'attention');
  await expect(row.locator('.receipt-detail')).toHaveText('旧地址仍可访问');
  await expect.poll(() => row.locator('.mark-bar').evaluate((e) => Number.parseFloat(getComputedStyle(e).opacity))).toBeGreaterThan(0.9);

  // Let the mark morph settle so the picture shows the end state.
  await page.waitForTimeout(800);
  await page.screenshot({
    path: info.outputPath(`receipt-removed-address-zh-hans-${info.project.name}.png`),
  });
});
