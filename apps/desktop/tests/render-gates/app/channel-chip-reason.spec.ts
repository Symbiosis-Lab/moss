import { test, expect, type Page } from '@playwright/test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * A channel the engine says cannot take the page (a page reached only by its
 * link) reads as dimmed, says the engine's reason in the tooltip a person
 * hovers, and a click on it writes nothing. jsdom sees attributes; whether the
 * reason reaches the tooltip layer and the chip paints dimmed is the engine's.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const stripImports = (s: string): string => s.replace(/@import\s+['"][^'"]*['"];/g, '');
const sheets = [
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/style.css',
].map((p) => stripImports(readFileSync(resolve(ROOT, p), 'utf8')));

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'channel-chip-reason-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  alias: {
    '@tauri-apps/api/core': STUB('channel-chips-core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const REASON = 'Matters · the page is reached only by its link (`search_engines: false`)';
const chip = (page: Page, id: string) => page.locator(`.moss-syndication-button[data-platform="${id}"]`);

async function mount(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html data-theme="light"><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(chip(page, 'bluesky')).toHaveAttribute('aria-pressed', 'true');
}

test('a hidden page: the chip that cannot take it is dimmed and says why on hover', async ({ page }) => {
  await mount(page);
  const matters = chip(page, 'matters');
  await expect(matters).toHaveClass(/syndicator-disabled/);
  const opacity = (id: string) => chip(page, id).evaluate((el) => Number(getComputedStyle(el).opacity));
  expect(await opacity('matters')).toBeLessThan(await opacity('bluesky'));

  await matters.hover();
  const tip = page.locator('.moss-tooltip');
  await expect(tip).toBeVisible();
  await expect(tip).toHaveText(REASON);
  await expect(tip).toHaveClass(/muted/);
  await expect(matters).toHaveAttribute('aria-label', REASON);

  await chip(page, 'bluesky').hover();
  await expect(tip).not.toContainText('search_engines');
});

test('a click on the chip that cannot take the page writes nothing', async ({ page }) => {
  await mount(page);
  await chip(page, 'matters').click();
  await expect(chip(page, 'matters')).toHaveAttribute('aria-pressed', 'false');
  const calls = await page.evaluate(() => (window as unknown as { __ipcCalls: string[] }).__ipcCalls);
  expect(calls).not.toContain('set_post_channel');
});
