import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the Search & AI settings tab. The settings modal has a fixed
 * height and every tab but Analytics must fit it with no scrollbar. Off the
 * default its foot carries one more link, its tallest state. jsdom has no
 * layout, so only an engine can answer.
 *
 *   npx playwright test -c playwright/settings-rail.config.ts search-ai-tab
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
];

/** Answers the tab's two commands where Tauri would: the IPC global
    `@tauri-apps/api/core` calls, so the real seam and bindings are exercised. */
const ipc = `
const view = (search, answers, training) => ({ search, answers, training });
window.__TAURI__ = { core: {} }; // what platform/in-tauri.ts reads
window.__TAURI_INTERNALS__ = {
  transformCallback: () => 0,
  invoke: async (cmd, args) => {
    if (cmd === 'get_ai_settings') return view(false, false, false);
    if (cmd === 'save_ai_settings') return view(args.search, args.answers, args.training);
    throw new Error('unexpected command ' + cmd);
  },
};`;

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'search-ai-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function mount(page: Page, theme: 'light' | 'dark'): Promise<void> {
  await page.setContent(`<!doctype html><html data-theme="${theme}"><head><meta charset="utf-8"><style>body{margin:0;padding:24px;background:var(--moss-color-surface)}</style></head><body></body></html>`);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: ipc });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(() => (window as unknown as { mountAi(): Promise<void> }).mountAi());
  await page.waitForSelector('.moss-search-ai__foot');
}

const scroll = (page: Page) => page.locator('.moss-settings-content').evaluate((el) => ({
  over: el.scrollHeight - el.clientHeight,
  sideways: document.documentElement.scrollWidth - window.innerWidth,
}));

test('the tab fits the modal with no scrollbar and no panel beside the switches', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await mount(page, 'light');
  expect(await scroll(page)).toEqual({ over: 0, sideways: 0 });
  await expect(page.getByRole('switch')).toHaveCount(3);
  await expect(page.locator('pre, dl, [role="tab"]:not(.moss-settings-tabs *)')).toHaveCount(0);
  expect((await page.locator('.moss-settings-content').innerText()).trim().split(/\s+/).length).toBeLessThan(45);
  await expect(page.getByRole('button', { name: "Back to moss's default" })).toBeVisible();
});

test('screens at 390 and 1280, light and dark', async ({ page }, info) => {
  const out = resolve(ROOT, 'target/test-tmp/search-ai-screens');
  mkdirSync(out, { recursive: true });
  for (const [w, h] of [[390, 844], [1280, 900]] as const) {
    for (const theme of ['light', 'dark'] as const) {
      await page.setViewportSize({ width: w, height: h });
      await mount(page, theme);
      expect((await scroll(page)).sideways).toBeLessThanOrEqual(0);
      await page.locator('.moss-modal').screenshot({ path: `${out}/${info.project.name}-${w}-${theme}.png` });
    }
  }
});
