import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * The Subscribers panel's Reply-to field and its "Updated" line, in the shipped
 * section over a bridge that answers from a table, in both engines and both
 * colour schemes: the field's label, placeholder and save rules; the update time
 * as plain text followed by a refresh button that names itself, shows focus and
 * answers at once.
 *
 *   npx playwright test -c playwright/settings-rail.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = ['tokens.css', 'primitives.css', 'modal.css'].map((f) => css(`node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/${f}`))
  .concat(css('node_modules/@symbiosis-lab/moss-ui/src/ui/style.css'), css('app/style.css'));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'subscribers-reply-to-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' },
  write: false,
}).outputFiles[0].text;

type Call = { cmd: string; args?: Record<string, unknown> };
const FIELD = '#moss-subscribers-reply-to';

async function mount(page: Page, scheme: 'light' | 'dark'): Promise<void> {
  await page.setContent(`<!doctype html><html${scheme === 'dark' ? ' data-theme="dark"' : ''}><head><meta charset="utf-8"><style>body{margin:0;padding:24px;background:var(--moss-color-bg)}</style></head><body></body></html>`);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector(FIELD);
}

const calls = (page: Page, cmd: string): Promise<Call[]> =>
  page.evaluate((c) => ((globalThis as { __mossCalls?: Call[] }).__mossCalls ?? []).filter((call) => call.cmd === c), cmd);

for (const scheme of ['light', 'dark'] as const) {
  test(`${scheme}: the field is named Reply-to and shows the login email as its placeholder`, async ({ page }, info) => {
    await mount(page, scheme);
    await expect(page.locator('label[for="moss-subscribers-reply-to"]')).toHaveText('Reply-to');
    await expect(page.locator(FIELD)).toHaveAttribute('placeholder', 'owner@harbor-mail.example');
    const box = await page.locator(FIELD).boundingBox();
    expect(box!.height).toBeGreaterThan(20);
    const bg = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--moss-color-bg'));
    expect(bg.trim() === '#faf8f5').toBe(scheme === 'light');
    await page.locator('.moss-subscribers__reply-to').screenshot({ path: info.outputPath(`reply-to-${scheme}.png`) });
  });

  test(`${scheme}: the update time is plain text, then a refresh button with a name, a tooltip and a focus ring`, async ({ page }, info) => {
    await mount(page, scheme);
    const row = page.locator('.moss-subscribers__stamp-row');
    const text = row.locator('.moss-subscribers__stamp');
    const button = row.locator('button.moss-subscribers__refresh');
    await expect(text).toHaveText(/^Updated /);
    expect(await text.evaluate((el) => [getComputedStyle(el).textDecorationLine, getComputedStyle(el).cursor, !!el.closest('a, button')]))
      .toEqual(['none', 'auto', false]);
    await expect(row.locator('button, a')).toHaveCount(1);
    await expect(button).toHaveAccessibleName('Reload');
    const box = (await button.boundingBox())!;
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(24);

    await button.hover();
    await expect(page.locator('.moss-tooltip')).toHaveText('Reload');
    await page.mouse.move(0, 0);

    // WebKit's Tab reaches buttons only with full keyboard access on; a key press then focus() is keyboard focus in both engines.
    await page.keyboard.press('Shift');
    await button.focus();
    await expect(button).toBeFocused();
    expect(await button.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('solid');
    await page.locator('.moss-section__header').screenshot({ path: info.outputPath(`updated-line-${scheme}.png`) });
  });
}

test('pressing refresh syncs at once and stays busy until the list returns', async ({ page }) => {
  await mount(page, 'light');
  await expect.poll(async () => (await calls(page, 'email_sync_subscribers')).length).toBeGreaterThan(0);
  const before = (await calls(page, 'email_sync_subscribers')).length;
  await page.evaluate(() => (globalThis as { __mossHold?: (c: string) => void }).__mossHold!('email_sync_subscribers'));
  const button = page.locator('.moss-subscribers__refresh');
  await button.click();
  await expect(button).toHaveAttribute('aria-busy', 'true');
  expect(await calls(page, 'email_sync_subscribers')).toHaveLength(before + 1);
  await page.evaluate(() => (globalThis as { __mossRelease?: () => void }).__mossRelease!());
  await expect(page.locator('.moss-subscribers__refresh')).not.toHaveAttribute('aria-busy', 'true');
});

test('an address is saved on change', async ({ page }) => {
  await mount(page, 'light');
  await page.locator(FIELD).fill('hello@studio.example');
  await page.locator(FIELD).blur();
  await expect.poll(() => calls(page, 'email_set_reply_to')).toHaveLength(1);
  expect((await calls(page, 'email_set_reply_to'))[0].args).toEqual({ projectPath: '/gate/folder', replyTo: 'hello@studio.example' });
});

test('text that is not an address is not saved', async ({ page }) => {
  await mount(page, 'light');
  await page.locator(FIELD).fill('not an address');
  await page.locator(FIELD).blur();
  await page.waitForTimeout(200);
  expect(await calls(page, 'email_set_reply_to')).toEqual([]);
});
