import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the marks on the publish rail's channels: no mark, a green
 * disc, a check on a gray logo, an amber disc with "!". The parts are one SVG
 * posed by CSS, so which of them shows and in what colour is paint, which jsdom
 * has not. Both engines: moss's windows are WebKit, the CSS is authored in
 * chromium. Both themes: the marks' hues are fixed and what is around them flips.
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
const modalCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css');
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
  for (const content of [tokensCss, primitivesCss, modalCss, appCss]) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('[data-lamp]')).toHaveCount(7);
}

const part = (page: Page, lamp: string, name: 'disc' | 'check' | 'cut' | 'bang') =>
  page.locator(`[data-lamp="${lamp}"] .icon-morph-${name}`);

/** Which parts of a mark are drawn. By `display`: an upright stroke has no width, which Playwright calls hidden. */
async function shown(page: Page, lamp: string): Promise<string[]> {
  const parts: string[] = [];
  for (const name of ['disc', 'check', 'cut', 'bang'] as const) {
    if ((await part(page, lamp, name).evaluate((el) => getComputedStyle(el).display)) !== 'none') parts.push(name);
  }
  return parts;
}

/** The disc's fill once its tween has ended. */
async function settledFill(page: Page, lamp: string): Promise<string> {
  let last = '';
  await expect
    .poll(async () => {
      const now = await part(page, lamp, 'disc').evaluate((el) => getComputedStyle(el).fill);
      const settled = now === last;
      last = now;
      return settled;
    })
    .toBe(true);
  return last;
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

    test('green is a filled disc and nothing else', async ({ page }) => {
      expect(await shown(page, 'pending')).toEqual(['disc']);
      await expect(part(page, 'pending', 'disc')).toHaveCSS('fill-opacity', '1');
      await expect(part(page, 'pending', 'disc')).not.toHaveCSS('fill', 'rgb(0, 0, 0)');
    });

    test('already out is a bare check on a gray logo', async ({ page }) => {
      for (const lamp of ['current', 'logo-out']) {
        expect(await shown(page, lamp)).toEqual(['check', 'cut']);
        await expect(page.locator(`[data-lamp="${lamp}"] .channel-icon-badge`)).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
        await expect(page.locator(`[data-lamp="${lamp}"] .channel-icon-badge`)).toHaveCSS('box-shadow', 'none');
        await expect(page.locator(`[data-lamp="${lamp}"] .channel-icon-glyph`)).toHaveCSS('filter', /grayscale\(1\)/);
      }
      await expect(page.locator('[data-lamp="pending"] .channel-icon-glyph')).toHaveCSS('filter', 'none');
      // The check is told from the cut under it, or there is no check to see.
      const ink = await part(page, 'current', 'check').evaluate((el) => getComputedStyle(el).stroke);
      await expect(part(page, 'current', 'cut')).not.toHaveCSS('stroke', ink);
    });

    test('amber is a disc of its own colour with a "!"', async ({ page }) => {
      expect(await shown(page, 'attention')).toEqual(['disc', 'bang']);
      const amber = await settledFill(page, 'attention');
      expect(amber).not.toBe(await settledFill(page, 'pending'));
      expect(amber).not.toBe('rgb(0, 0, 0)');
      await expect(part(page, 'attention', 'bang')).not.toHaveCSS('stroke', amber);
    });

    test('a change of state re-poses the same element and leaves nothing of the old one', async ({ page }) => {
      const badge = page.locator('[data-lamp="morph"] .channel-icon-badge');
      await badge.evaluate((el) => el.setAttribute('data-witness', '1'));
      const green = await settledFill(page, 'pending');
      for (const [state, parts] of [
        ['attention', ['disc', 'bang']],
        ['current', ['check', 'cut']],
        ['pending', ['disc']],
      ] as const) {
        await page.evaluate((s) => (window as never as { setLamp(x: string): void }).setLamp(s), state);
        expect(await shown(page, 'morph')).toEqual(parts);
      }
      expect(await settledFill(page, 'morph')).toBe(green);
      await expect(badge).toHaveAttribute('data-witness', '1');
    });

    for (const locale of ['en', 'de', 'zh-hans', 'zh-hant']) {
      test(`the question's three answers stay inside it (${locale})`, async ({ page }) => {
        await page.evaluate((l) => (window as never as { ask(l: string, a: object): void }).ask(l, {
          about: 'site', url: 'https://example.com', since: '2026-12-03T10:00:00Z',
        }), locale);
        const buttons = page.locator('.moss-alert-modal .moss-modal-actions button');
        await expect(buttons).toHaveCount(3);
        const spill = await page.locator('.moss-alert-modal').evaluate((root) => {
          const box = root.getBoundingClientRect();
          return [...root.querySelectorAll('button')].filter((b) => {
            const r = b.getBoundingClientRect();
            const lines = document.createRange();
            lines.selectNodeContents(b);
            return r.left < box.left - 0.5 || r.right > box.right + 0.5 || b.scrollWidth > b.clientWidth || lines.getClientRects().length > 1;
          }).map((b) => b.textContent);
        });
        expect(spill).toEqual([]);
      });
    }
  });
}
