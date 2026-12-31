import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the publish pill's resting ring and its hover summary.
 * The removed-address arc is only true if it paints in the deleted-verb
 * colour, which is a cascade question jsdom cannot answer; the tooltip text is
 * the shipped formatter's own output, read back off the portal tooltip.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (path: string): string => stripImports(readFileSync(resolve(ROOT, path), 'utf8'));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'publish-pill-ring-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

type Counts = Record<string, number | boolean>;
const counts = (over: Counts): Counts => ({
  classified: true, added: 0, edited: 0, deleted: 0, restyled: 0,
  flatUpload: 0, flatRemove: 0, assets: 0, removedAssets: 0, removedAddresses: 0, ...over,
});

async function mount(page: Page, c: Counts): Promise<void> {
  await page.setViewportSize({ width: 520, height: 120 });
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const sheet of [
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css'),
    css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  ]) await page.addStyleTag({ content: sheet });
  await page.addStyleTag({ content: '*,*::before,*::after{transition:none!important;animation:none!important}' });
  await page.addScriptTag({ content: bundle });
  await page.evaluate((counts) => (window as unknown as { pillRingHarness: { show(c: unknown): void } }).pillRingHarness.show(counts), c);
}

test('the removed arc paints in the deleted-verb colour and the tooltip names the removal', async ({ page }, info) => {
  await mount(page, counts({ added: 1, edited: 2, deleted: 1, removedAddresses: 1 }));
  const ring = await page.evaluate(() => {
    const stroke = (sel: string) => {
      const el = document.querySelector(sel) as SVGElement | null;
      return el ? getComputedStyle(el).stroke : null;
    };
    return {
      arcs: document.querySelectorAll('.moss-composition-ring__arc').length,
      removed: stroke('.moss-composition-ring__arc--removed'),
      deleted: getComputedStyle(document.documentElement).getPropertyValue('--moss-verb-deleted').trim(),
      added: stroke('.moss-composition-ring__arc--added'),
    };
  });
  expect(ring.arcs).toBe(4);
  expect(ring.removed).not.toBeNull();
  expect(ring.removed).not.toBe(ring.added);
  // Resolve the token through a probe element, so both engines compare computed colours.
  const deletedComputed = await page.evaluate(() => {
    const probe = document.createElement('i');
    probe.style.color = 'var(--moss-verb-deleted)';
    document.body.appendChild(probe);
    return getComputedStyle(probe).color;
  });
  expect(ring.removed).toBe(deletedComputed);

  await page.keyboard.press('Shift');
  await page.locator('.moss-publish-button').focus();
  await expect(page.locator('.moss-tooltip.visible')).toHaveText('新增 1 项 · 修改 2 项 · 删除 1 项 · 待删除 1 个');
  await page.screenshot({ path: info.outputPath(`publish-pill-tooltip-zh-hans-${info.project.name}.png`) });
});

test('removals alone still draw one arc', async ({ page }) => {
  await mount(page, counts({ removedAddresses: 2 }));
  await expect(page.locator('.moss-composition-ring__arc')).toHaveCount(1);
  await expect(page.locator('.moss-composition-ring__arc--removed')).toHaveCount(1);
});
