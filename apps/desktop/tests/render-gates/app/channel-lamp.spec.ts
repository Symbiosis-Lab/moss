import { test, expect, type Page } from '@playwright/test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the publish rail's channel lamp.
 *
 * The lamp is four states — no badge, hollow ring, filled green dot, filled
 * amber dot — and three of the four are the SAME `<circle>` element. `dot` and
 * `circle` differ only by `fill-opacity` and `stroke-width`; `current` and
 * `attention` differ only by `fill`. So every one of these facts is a paint,
 * and a paint is exactly what jsdom does not have: it reports no computed fill,
 * resolves no custom property, and applies no cascade, so a unit test can say
 * which classes were set but never whether they produced a different picture.
 * A lamp that renders identically in two states is worse than no lamp, because
 * it is still trusted.
 *
 * Asked of BOTH engines — moss's own windows are WebKit (WKWebView /
 * WebKitGTK), chromium is where the CSS is authored — and in BOTH themes,
 * because amber and green are theme-fixed while everything around them flips.
 *
 * The subject is the shipped code: `harness/channel-lamp-harness.ts` renders
 * through `channelBadge()` + `createChannelIcon()`, so a resolver that stops
 * emitting a tone, or a stylesheet that stops painting one, fails here.
 *
 *   npx playwright test -c playwright/channel-lamp.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const tokensCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css');
const primitivesCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css');
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'channel-lamp-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

type Theme = 'light' | 'dark';

async function mount(page: Page, theme: Theme): Promise<void> {
  await page.setContent(
    `<!doctype html><html data-theme="${theme}" data-chrome-theme="${theme}"><head><meta charset="utf-8"></head><body></body></html>`,
  );
  for (const content of [tokensCss, primitivesCss, appCss]) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('[data-lamp]')).toHaveCount(6);
}

const disc = (page: Page, lamp: string) =>
  page.locator(`[data-lamp="${lamp}"] .icon-morph-disc`);

/** Computed paint of one lamp's disc, as the engine resolved it. */
async function paint(page: Page, lamp: string) {
  return disc(page, lamp).evaluate((el) => {
    const s = getComputedStyle(el);
    return {
      fill: s.fill,
      fillOpacity: Number.parseFloat(s.fillOpacity),
      strokeWidth: Number.parseFloat(s.strokeWidth),
    };
  });
}

for (const theme of ['light', 'dark'] as const) {
  test.describe(theme, () => {
    test.beforeEach(async ({ page }) => {
      await mount(page, theme);
    });

    /**
     * AN UNSELECTED CHANNEL PAINTS NOTHING.
     *
     * Not a transparent badge, not a zero-size one — no element. The rail's
     * quietest state has to actually be quiet, and a badge that is merely
     * invisible still takes its corner and still animates on the next change.
     */
    test('off renders no badge element at all', async ({ page }) => {
      await expect(page.locator('[data-lamp="off"] .channel-icon-badge')).toHaveCount(0);
      // The chip itself is still there — this is a missing badge, not a
      // missing channel.
      await expect(page.locator('[data-lamp="off"] .channel-icon-glyph')).toHaveCount(1);
      // And it keeps its colour: off is the missing badge and nothing else.
      await expect(page.locator('[data-lamp="off"] .channel-icon-glyph')).toHaveCSS('filter', 'none');
      await expect(page.locator('[data-lamp="off"] .channel-icon-glyph')).toHaveCSS('opacity', '1');
    });

    /**
     * A FILLED LOGO HAS NO OUTLINE.
     *
     * Stroke inherits, so one set on the glyph's `<svg>` draws a 1px contour
     * round every shape of a logo that declares none.
     */
    test('a fill-only logo is not outlined; a line icon takes the rail ink', async ({ page }) => {
      await expect(page.locator('[data-lamp="logo"] .channel-icon-svg path')).toHaveCSS('stroke', 'none');
      await expect(page.locator('[data-lamp="off"] .channel-icon-svg path')).toHaveCSS(
        'stroke',
        theme === 'dark' ? 'rgb(200, 195, 188)' : 'rgb(93, 88, 83)',
      );
    });

    /**
     * THE RING IS HOLLOW AND THE DOT IS NOT.
     *
     * They are one `<circle>`: `pending` empties it with `fill-opacity: 0` and
     * stands a 3px rim on it, `current` fills it back in. Both are declared on
     * the same element in the same rule block, so a specificity accident, a
     * `@layer` reorder, or a stray `fill: transparent` collapses the two into
     * the same picture without failing anything else in the suite.
     */
    test('pending is a hollow rim; current is a filled disc', async ({ page }) => {
      const pending = await paint(page, 'pending');
      const current = await paint(page, 'current');

      expect(pending.fillOpacity).toBe(0);
      expect(pending.strokeWidth).toBeGreaterThanOrEqual(2);

      expect(current.fillOpacity).toBeGreaterThan(0.9);
      expect(current.strokeWidth).toBeLessThan(pending.strokeWidth);

      // Same hue, opposite fill — that difference IS the state.
      expect(current.fill).toBe(pending.fill);
    });

    /**
     * AMBER IS A DIFFERENT COLOUR FROM GREEN, IN BOTH THEMES.
     *
     * `--moss-warning-amber` was defined in tokens.css for months and consumed
     * by nothing, so the token existing proves nothing about the lamp. What
     * matters is that the two filled states resolve to different paint after
     * the cascade — if the tone class fails to land, `attention` silently
     * renders as "everything is fine".
     */
    test('attention resolves to a different fill than current', async ({ page }) => {
      const current = await paint(page, 'current');
      const attention = await paint(page, 'attention');

      expect(attention.fillOpacity).toBeGreaterThan(0.9);
      expect(attention.fill).not.toBe(current.fill);
      // Both are real colours, not the initial black an unresolved custom
      // property would fall back to.
      expect(attention.fill).not.toBe('rgb(0, 0, 0)');
      expect(current.fill).not.toBe('rgb(0, 0, 0)');
    });

    /**
     * THE BADGE IS ONE NODE, RE-POSED.
     *
     * ring → dot is meant to read as the ring filling in, which only happens
     * if the element survives the state change. It also means a stale tone
     * class is a stale colour: a channel that fails and is then published
     * again must not stay amber. Both are properties of the live element, so
     * neither is observable without an engine.
     *
     * The paint is polled rather than read once, and deliberately so — the
     * disc TWEENS its fill (that is the whole point of keeping one node), so a
     * single read lands on a blend of the two colours and would fail against
     * either end. Polling asserts what the user is left looking at.
     */
    test('a lamp change re-poses the same element and drops the old tone', async ({ page }) => {
      const badge = page.locator('[data-lamp="morph"] .channel-icon-badge');
      await badge.evaluate((el) => el.setAttribute('data-witness', '1'));

      const setLamp = (state: string) =>
        page.evaluate((s) => (window as never as { setLamp(x: string): void }).setLamp(s), state);
      const settledFill = async (lamp: string) => {
        let last = '';
        await expect
          .poll(async () => {
            const now = (await paint(page, lamp)).fill;
            const settled = now === last;
            last = now;
            return settled;
          })
          .toBe(true);
        return last;
      };

      const green = await settledFill('current');
      const amber = await settledFill('attention');
      expect(amber).not.toBe(green);

      await setLamp('attention');
      expect(await settledFill('morph')).toBe(amber);

      // Recovery: the tone class has to come back off, or a channel that was
      // fixed keeps wearing the failure.
      await setLamp('current');
      expect(await settledFill('morph')).toBe(green);

      // Through all of it, the same node — the tween above only happens
      // because nothing was swapped out from under it.
      await expect(badge).toHaveAttribute('data-witness', '1');
    });
  });
}
