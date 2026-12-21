import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the special-file confirm dialog. jsdom has no layout: whether
 * the checkbox sits on the first line of its (wrapping) label, whether both
 * buttons stay on screen with the longest wording, and how it reads in each
 * theme and language are engine questions.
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
  entryPoints: [resolve(HERE, 'harness', 'special-file-modal-harness.ts')],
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

type Kind = 'agent-instructions' | 'welcome-email' | 'footer' | 'not-found' | 'page-settings';
type Locale = 'en' | 'de' | 'zh-hans' | 'zh-hant';
const KINDS: Kind[] = ['agent-instructions', 'welcome-email', 'footer', 'not-found', 'page-settings'];
const LOCALES: Locale[] = ['en', 'de', 'zh-hans', 'zh-hant'];

async function mount(page: Page, kind: Kind, locale: Locale, theme: 'light' | 'dark'): Promise<void> {
  await page.setContent(
    `<!doctype html><html data-theme="${theme}" data-chrome-theme="${theme}"><head><meta charset="utf-8"></head><body></body></html>`,
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(
    ([k, l]) => (window as unknown as { specialFileHarness: { show(k: string, l: string): void } }).specialFileHarness.show(k, l),
    [kind, locale],
  );
  await page.locator('.moss-modal--special-file.visible').waitFor();
}

const box = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height };
  });

for (const locale of LOCALES) {
  for (const kind of KINDS) {
    test(`${kind} in ${locale}: both buttons on screen, box level with the label's first line`, async ({ page }) => {
      await page.setViewportSize({ width: 900, height: 560 });
      await mount(page, kind, locale, 'light');
      const modal = await box(page, '.moss-modal--special-file');
      expect(modal.top).toBeGreaterThanOrEqual(0);
      expect(modal.bottom).toBeLessThanOrEqual(560);
      await expect(page.locator('[data-action="open"]')).toBeInViewport();
      await expect(page.locator('[data-action="cancel"]')).toBeInViewport();
      const input = await box(page, '.moss-modal-check input');
      const label = await box(page, '.moss-modal-check span');
      // The box's centre sits within 3px of the middle of the label's first line (21px tall).
      const centre = (input.top + input.bottom) / 2;
      expect(Math.abs(centre - (label.top + 10.5))).toBeLessThanOrEqual(3);
    });
  }
}

test('clicking the label text ticks the box', async ({ page }) => {
  await mount(page, 'footer', 'en', 'light');
  await page.locator('.moss-modal-check span').click();
  await expect(page.locator('.moss-modal-check input')).toBeChecked();
});

test('frames for the design: every locale, both themes', async ({ page }, info) => {
  for (const theme of ['light', 'dark'] as const) {
    for (const locale of LOCALES) {
      await mount(page, 'welcome-email', locale, theme);
      await page.screenshot({ path: info.outputPath(`special-file-welcome-${locale}-${theme}-${info.project.name}.png`) });
    }
  }
});
