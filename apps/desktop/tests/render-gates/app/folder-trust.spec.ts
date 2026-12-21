import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the folder-trust question, the "Plugins off" chip and the
 * Settings → Plugins trust row (`app/workflows/folder-trust/`).
 * jsdom has no layout: whether the question's buttons stay on screen in a
 * short window and whether the chip takes the titlebar's pill height are
 * engine questions.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const stripImports = (s: string): string => s.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (path: string): string => stripImports(readFileSync(resolve(ROOT, path), 'utf8'));
const sheets = [
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css',
  "node_modules/@symbiosis-lab/moss-ui/src/ui/style.css",
].map(css);

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'folder-trust-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  alias: {
    '@tauri-apps/api/core': STUB('core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

type Frame = 'asked' | 'declined' | 'trusted';

async function mount(page: Page, frame: Frame, theme: 'light' | 'dark' = 'light'): Promise<void> {
  await page.setContent(
    `<!doctype html><html data-theme="${theme}" data-chrome-theme="${theme}"><head><meta charset="utf-8"></head><body></body></html>`,
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.evaluate((f) => (window as unknown as { folderTrustHarness: Record<string, () => void> }).folderTrustHarness[f](), frame);
}

const box = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height };
  });

test('the question at first open keeps both buttons on screen in a short window', async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 400 });
  await mount(page, 'asked');
  const modal = await box(page, '.moss-modal--confirm.visible');
  expect(modal.top).toBeGreaterThanOrEqual(0);
  expect(modal.bottom).toBeLessThanOrEqual(400);
  await expect(page.locator('.moss-modal-title')).toHaveText('Trust “The Old Harbor”?');
  await expect(page.locator('.moss-modal-body')).toHaveText(
    'Its plugins run code on this computer: Projektschau and Mastodon Cross-poster.',
  );
  await expect(page.locator('[data-action="confirm"]')).toBeInViewport();
  await expect(page.locator('[data-action="cancel"]')).toBeInViewport();
});

test('the Plugins off chip waits out the question, takes the titlebar pill height and says why on hover', async ({ page }) => {
  await mount(page, 'asked');
  await expect(page.locator('#moss-plugins-chip')).toBeHidden();
  await mount(page, 'declined');
  const chip = page.locator('#moss-plugins-chip');
  await expect(chip).toBeVisible();
  const r = await box(page, '#moss-plugins-chip');
  const pill = await page.evaluate(() =>
    parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--moss-pill-size')),
  );
  expect(r.height).toBe(pill);
  await chip.hover();
  await expect(page.locator('.moss-tooltip.visible')).toHaveText('Off until you trust this folder');
});

test('the Settings row puts its answer and its one action on one line', async ({ page }) => {
  await mount(page, 'declined');
  const row = page.locator('.moss-folder-trust-row');
  await expect(row).toHaveText('Not trusted · Trust');
  const [label, action] = await Promise.all([box(page, '.moss-folder-trust-row span'), box(page, '.moss-folder-trust-row button')]);
  expect(Math.abs(label.top - action.top)).toBeLessThan(4);
  await mount(page, 'trusted');
  await expect(row).toHaveText('Trusted · Stop trusting');
  await expect(page.locator('#moss-plugins-chip')).toBeHidden();
});

for (const theme of ['light', 'dark'] as const) {
  test(`frames for comparison (${theme})`, async ({ page }, info) => {
    await page.setViewportSize({ width: 900, height: 600 });
    await mount(page, 'asked', theme);
    await page.screenshot({ path: info.outputPath(`1-question-${theme}.png`) });
    await mount(page, 'declined', theme);
    await page.locator('#moss-plugins-chip').hover();
    await expect(page.locator('.moss-tooltip.visible')).toHaveCSS('opacity', '1');
    await page.screenshot({ path: info.outputPath(`2-declined-${theme}.png`) });
    await mount(page, 'trusted', theme);
    await page.screenshot({ path: info.outputPath(`3-trusted-${theme}.png`) });
  });
}
