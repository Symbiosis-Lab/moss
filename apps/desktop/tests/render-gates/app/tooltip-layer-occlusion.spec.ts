import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the tooltip/toast/progress-panel layering fix (the "log sent"
 * toast copy button whose tooltip painted BEHIND the toast).
 *
 * jsdom (`tooltip.test.ts`, `toast-manager.test.ts`) cannot see this at all:
 * it computes no cascade, so a jsdom assertion of "z-index is 201" would pass
 * or fail without ever proving paint ORDER. `document.elementFromPoint` in a
 * real engine is the only thing that asks the actual question — which element
 * is actually on top at the tooltip's own coordinates.
 *
 * Both cases mount the SHIPPED code (`initTooltips`, `createCopyButton` /
 * `reconcileInlineCopy`, and the same markup `buildFileList` in
 * progress-panel-renderer.ts produces), not a hand-drawn stand-in — see
 * harness/tooltip-layer-occlusion-harness.ts.
 *
 *   npx playwright test -c playwright/tooltip-layer-occlusion.config.ts
 *
 * Ablation: revert the `tooltipEl.style.
 * zIndex = ...` line `show()` writes in tooltip.ts and rerun — both tests
 * below go red, `elementFromPoint` resolving to the toast/panel container
 * instead of `.moss-tooltip`, because the tooltip is back at flat
 * `--z-popup` (100) under its own 200-tier container.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead,
 * same approach as channel-lamp.spec.ts / editor's mount.ts. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/toast.css'),
  // Stripped of its own @import list (already loaded above) — what's left is
  // the shell's own rules, .moss-progress-panel[data-anchor="nav-pill"] among
  // them.
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
];

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'tooltip-layer-occlusion-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addStyleTag({
    content: '*,*::before,*::after{transition:none!important;animation:none!important}',
  });
  // Test-only override, added AFTER the real stylesheets: `.moss-tooltip` is
  // `pointer-events: none` in production (tooltip.css) so it never swallows a
  // click meant for what's under it — correct product behaviour, but it also
  // means `elementFromPoint` excludes it from hit-testing REGARDLESS of
  // z-index (that exclusion is what "pointer-events: none" means, per the
  // CSSOM View spec). Paint order is independent of pointer-events, so this
  // override changes nothing about what's under test — it only lets the
  // hit-test oracle see the same stacking a sighted user does.
  await page.addStyleTag({ content: '.moss-tooltip{pointer-events:auto!important}' });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('.moss-tooltip')).toHaveCount(1);
}

/**
 * Hover/focus a trigger and read what actually paints where the shown
 * tooltip's box overlaps the covering surface's box.
 *
 * NOT the tooltip's own center: `computeTooltipPosition` places it OUTSIDE
 * the trigger by `GAP` on the requested side (the copy button and the
 * notice-file button both request "top"), so most of the tooltip's box sits
 * above the covering surface entirely — z-index decides nothing at a point
 * neither surface paints. Only the edge where the two boxes actually overlap
 * is where "which one is on top" is a real question, so that overlap's own
 * center is the point this asks about — the same sliver a sighted user sees
 * the toast/panel edge slice through the tooltip's arrow.
 */
async function tooltipTopElementAt(page: Page, triggerSelector: string, coveringSelector: string) {
  const trigger = page.locator(triggerSelector);
  // Keyboard focus, not a mouseover: avoids a pointer-position flake in the
  // two engines, and the tooltip opens on focus only when it is :focus-visible.
  await page.keyboard.press('Shift');
  await trigger.focus();
  await expect(page.locator('.moss-tooltip.visible')).toBeVisible();
  return page.evaluate(
    ({ coveringSelector }) => {
      const tooltip = document.querySelector('.moss-tooltip')!;
      const covering = document.querySelector(coveringSelector)!;
      const t = tooltip.getBoundingClientRect();
      const c = covering.getBoundingClientRect();
      const ix1 = Math.max(t.left, c.left);
      const ix2 = Math.min(t.right, c.right);
      const iy1 = Math.max(t.top, c.top);
      const iy2 = Math.min(t.bottom, c.bottom);
      const cx = (ix1 + ix2) / 2;
      const cy = (iy1 + iy2) / 2;
      const top = document.elementFromPoint(cx, cy);
      return {
        overlaps: ix2 > ix1 && iy2 > iy1,
        isTooltip: !!top?.closest('.moss-tooltip'),
        topTag: top ? `${top.tagName}.${top.className}` : null,
      };
    },
    { coveringSelector },
  );
}

test('a toast copy button’s tooltip paints above the toast, not behind it', async ({ page }) => {
  await mount(page);
  const result = await tooltipTopElementAt(page, '.moss-copy-btn', '#moss-toast-container');
  expect(result.overlaps).toBe(true);
  expect(result.isTooltip).toBe(true);
});

test('a progress-panel file link’s tooltip paints above the panel, not behind it', async ({ page }) => {
  await mount(page);
  const result = await tooltipTopElementAt(page, '.moss-notice-file', '.moss-progress-panel');
  expect(result.overlaps).toBe(true);
  expect(result.isTooltip).toBe(true);
});
