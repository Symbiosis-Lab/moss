import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { watchLayout, expectStill } from './harness/stability';
import { mkdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for a plugin's site settings in its tab: the shipped
 * `PluginSection` over the booking plugin's `site_settings`, in the settings
 * modal's own classes at the 1600×1000 window's size. jsdom has no layout, so
 * none of this is visible to the unit suite: whether an entry's line spans the
 * content, whether an open one's rows share a label column, whether a unit
 * sits beside its input, whether a hidden choice row is really gone, and
 * whether anything pushes the content wider than the modal.
 *
 * `SITE_SETTINGS_SHOTS=<dir>` writes the review screenshots (light and dark,
 * English and Chinese, the modal at its real size and the whole tab).
 *
 *   npx playwright test -c playwright/plugin-site-settings.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/style.css'),
  css('app/style.css'),
];
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'plugin-site-settings-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  alias: {
    '@tauri-apps/api/core': STUB('site-settings-core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const SHOTS = process.env.SITE_SETTINGS_SHOTS;

async function mount(page: Page, query = ''): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--moss-color-bg)}</style></head><body></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.evaluate((q) => ((globalThis as { __mossQuery?: string }).__mossQuery = q), query);
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector('.moss-settings-content[data-mounted]');
  // toBeVisible ignores opacity, so a closed modal would pass every check here and shoot blank.
  await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
}

const box = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  });

const wider = (page: Page) =>
  page.locator('.moss-settings-content').evaluate((el) => {
    const right = el.getBoundingClientRect().right;
    const widest = Math.max(...[...el.querySelectorAll('input, select, .moss-field-unit, .moss-site-settings-secret > *')].map((c) => c.getBoundingClientRect().right));
    return { scroll: el.scrollWidth - el.clientWidth, past: widest - right };
  });

for (const width of [1600, 390]) {
  for (const secret of ['', 'connected']) {
    test(`nothing in the tab is wider than the settings content at ${width}px${secret && ', calendar connected and being replaced'}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1000 });
      await mount(page, secret && `secret=${secret}`);
      const fits = async () => {
        const overflow = await wider(page);
        expect(overflow.scroll).toBeLessThanOrEqual(0);
        expect(overflow.past).toBeLessThanOrEqual(0);
      };
      await fits();
      if (!secret) return;
      await page.locator('[data-secret="calendar"] [data-action="replace"]').click();
      await expect(page.locator('[data-secret="calendar"] [data-action="cancel"]')).toBeVisible();
      await fits();
    });
  }
}

const calendar = (page: Page) => page.locator('[data-secret="calendar"]');
const LINK = 'https://calendar.google.com/calendar/ical/frontdesk%40example.com/private-0123456789abcdef/basic.ics';
const sets = (page: Page) => page.evaluate(() => (globalThis as { __mossSecretSets?: unknown[] }).__mossSecretSets ?? []);

test('the calendar link starts unconnected: a field, Connect, and no error', async ({ page }) => {
  await mount(page);
  const row = calendar(page);
  await expect(row.locator('input[type="password"]')).toBeVisible();
  await expect(row.locator('input')).toHaveAttribute('placeholder', 'https://calendar.google.com/…/basic.ics');
  await expect(row.locator('[data-action="connect"]')).toHaveText('Connect');
  await expect(row.locator('.moss-input-feedback')).toHaveText('');
  await expect(row.locator('[data-action="replace"], [data-action="disconnect"]')).toHaveCount(0);
});

test('Connect changes on press, then the row lands connected without the link', async ({ page }) => {
  await mount(page, 'secret=held');
  const row = calendar(page);
  const connect = row.locator('[data-action="connect"]');
  await row.locator('input').fill(LINK);
  const before = await connect.screenshot();
  const frame = await connect.boundingBox();
  await connect.click();
  await expect(connect).toHaveAttribute('aria-busy', 'true');
  expect((await connect.screenshot()).equals(before)).toBe(false);
  expect(await connect.boundingBox()).toEqual(frame);
  await page.evaluate(() => (globalThis as { __mossSecretRelease?: () => void }).__mossSecretRelease?.());
  await expect(row.locator('.moss-site-settings-secret__state')).toHaveText(/^calendar\.google\.com · /);
  await expect(row.locator('[data-action="replace"]')).toBeVisible();
  await expect(row.locator('[data-action="disconnect"]')).toBeVisible();
  await expect(row.locator('input')).toHaveCount(0);
  expect(await row.textContent()).not.toContain('private-');
  expect(await sets(page)).toEqual([LINK]);
});

for (const [mode, reason] of [['refused', 'The calendar address answered 404 Not Found'], ['pattern', "Paste the calendar's secret address in iCal format."]] as const) {
  test(`a ${mode} link shows why and keeps what was typed`, async ({ page }) => {
    await mount(page, `secret=${mode}`);
    const row = calendar(page);
    await row.locator('input').fill(LINK);
    await row.locator('[data-action="connect"]').click();
    await expect(row.locator('.moss-input-feedback')).toHaveText(reason);
    await expect(row.locator('.moss-input-feedback')).toHaveClass(/moss-input-feedback--error/);
    await expect(row.locator('input')).toHaveValue(LINK);
    await expect(row.locator('[data-action="connect"]')).not.toHaveAttribute('aria-busy', 'true');
  });
}

test('a status that cannot be read says why, with the field still there', async ({ page }) => {
  await mount(page, 'secret=status-fails');
  const row = calendar(page);
  await expect(row.locator('.moss-input-feedback')).toHaveText('Cannot reach the booking service');
  await expect(row.locator('input')).toBeVisible();
  await expect(row.locator('[data-action="connect"]')).toBeVisible();
});

const service = (page: Page, id: string) => page.locator(`[data-entry="services:${id}"]`);
const head = (page: Page, id: string) => service(page, id).locator('> .moss-disclosure__head');
const row = (page: Page, path: string) => page.locator(`[data-path="${path}"]`);
const siteWrites = (page: Page) => page.evaluate(() => (globalThis as { __mossSiteWrites?: unknown[] }).__mossSiteWrites ?? []);

type Live = { __mossLive?: unknown; __mossLiveAsked?: unknown[]; __mossSiteValues?: Record<string, unknown>; __mossFileChanged?: () => void };
const liveRow = (page: Page) => page.locator('.moss-live-settings');
const said = (page: Page) => liveRow(page).locator('[role="status"]');
async function mountLive(page: Page, answer: unknown): Promise<void> {
  await page.evaluate((a) => ((globalThis as Live).__mossLive = a), answer);
  await mount(page, 'live');
}
const LIVE = 'These settings are live: ';
const CONFLICT = {
  state: 'conflict', hash: 'h2',
  folder: { timezone: 'Europe/Lisbon', open: { mon: ['09:00-17:00'], fri: ['09:00-13:00', '14:00-18:00'] } },
  service: { timezone: 'Europe/Berlin', open: { mon: ['10:00-16:00'], fri: ['09:00-13:00'] } },
};

for (const width of [1600, 390]) {
  for (const [state, answer, words] of [
    ['live', { state: 'live' }, LIVE],
    ['waiting', { state: 'pending', reason: 'unavailable' }, 'Saved, not live yet. moss could not get through'],
    ['refused', { state: 'refused', field: 'open.wed', detail: 'booking.open.wed: windows' }, 'Not accepted: '],
    ['conflict', CONFLICT, 'Different settings are live. Choose which to keep.'],
  ] as const) {
    test(`the live line says ${state} above the fields and inside the content at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1000 });
      await mountLive(page, answer);
      await expect(said(page)).toContainText(words);
      await expect(liveRow(page).locator('button')).toHaveCount(state === 'conflict' ? 2 : 0);
      const [line, form, content] = [await box(page, '.moss-live-settings'), await box(page, '[data-slot="site-settings"]'), await box(page, '.moss-settings-content')];
      expect(line.bottom).toBeLessThan(form.top);
      expect(line.right).toBeLessThanOrEqual(content.right);
      expect(await liveRow(page).evaluate((el) => Math.max(...[...el.querySelectorAll('*')].map((c) => c.getBoundingClientRect().right)) - el.getBoundingClientRect().right)).toBeLessThanOrEqual(0.5);
      expect((await wider(page)).scroll).toBeLessThanOrEqual(0);
    });
  }
}

for (const keep of ['folder', 'service'] as const) {
  test(`keeping the ${keep}'s settings sends that choice, and the fields show what was kept`, async ({ page }) => {
    await mountLive(page, CONFLICT);
    const zone = row(page, 'timezone').locator('input');
    await expect(zone).toHaveValue('Europe/Lisbon');
    await page.evaluate((k) => {
      const g = globalThis as Live;
      g.__mossLive = { state: 'live' };
      if (k === 'service') g.__mossSiteValues = { ...g.__mossSiteValues, timezone: 'Europe/Berlin' };
    }, keep);
    await liveRow(page).locator(`[data-action="keep-${keep}"]`).click();
    await expect(said(page)).toContainText(LIVE);
    await expect(liveRow(page).locator('button')).toHaveCount(0);
    expect(await page.evaluate(() => (globalThis as Live).__mossLiveAsked)).toEqual([null, { keep, hash: 'h2' }]);
    await expect(zone).toHaveValue(keep === 'service' ? 'Europe/Berlin' : 'Europe/Lisbon');
  });
}

test('text being typed stays when the file changes under it, and the other fields follow the file', async ({ page }) => {
  await mountLive(page, { state: 'live' });
  await expect(said(page)).toContainText(LIVE);
  const [zone, notice] = [row(page, 'timezone').locator('input'), row(page, 'notice_hours')];
  await expect(notice).toContainText('24');
  await zone.click();
  await zone.fill('Europe/Ber');
  await page.evaluate(() => {
    const g = globalThis as Live;
    g.__mossSiteValues = { ...g.__mossSiteValues, timezone: 'Asia/Tokyo', notice_hours: 48 };
    g.__mossFileChanged!();
  });
  await expect.poll(() => page.evaluate(() => (globalThis as Live).__mossLiveAsked!.length)).toBe(2);
  await expect(zone).toBeFocused();
  await expect(zone).toHaveValue('Europe/Ber');
  await zone.blur();
  await expect(notice).toContainText('48');
  await expect(zone).toHaveValue('Europe/Ber');
});

test('at rest the page asks for no id and no format, and every service is one closed line', async ({ page }) => {
  await mount(page);
  // The calendar's address is the only thing that is typed here.
  const form = page.locator('[data-slot="site-settings"]');
  await expect(form.locator('input:visible')).toHaveCount(1);
  await expect(form.locator('input:visible')).toHaveAttribute('type', 'password');
  await expect(form.locator('[data-entry] > .moss-disclosure__head[aria-expanded="true"]')).toHaveCount(0);
  await expect(head(page, 'walk')).toHaveText('Guided walk$40 per hour · 2–6 h · Deposit 25%');
  const size = await page.locator('.moss-settings-content').evaluate((el) => {
    // What is seen, without what a select holds.
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let words = 0;
    while (walker.nextNode()) {
      const parent = walker.currentNode.parentElement!;
      if (!parent.closest('select') && parent.offsetParent) words += (walker.currentNode.textContent!.match(/\S+/g) ?? []).length;
    }
    return { screens: el.scrollHeight / el.clientHeight, words };
  });
  console.log('booking at rest', JSON.stringify(size));
  expect(size.screens).toBeLessThan(2.2);
  expect(size.words).toBeLessThan(90);
});

test('a closed line spans the form, and gives up its summary before its name', async ({ page }) => {
  await mount(page);
  const grid = await box(page, '[data-slot="site-settings"]');
  const line = await box(page, '[data-entry="services:walk"]');
  expect(Math.abs(line.width - grid.width)).toBeLessThan(2);
  await page.setViewportSize({ width: 390, height: 844 });
  const cut = (part: string) => head(page, 'walk').locator(`.moss-disclosure__${part}`).evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(await cut('name')).toBeLessThanOrEqual(0);
});

for (const width of [1280, 390]) {
  test(`an open service keeps inside the content at ${width}px, its labels in one column or above their controls`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await mount(page);
    await head(page, 'walk').click();
    const overflow = await wider(page);
    expect(overflow.scroll).toBeLessThanOrEqual(0);
    expect(overflow.past).toBeLessThanOrEqual(0);
    const labels = await service(page, 'walk')
      .locator('> .moss-disclosure__body > .moss-info-grid > .moss-field--inline > .moss-label')
      .evaluateAll((els) => els.filter((e) => (e as HTMLElement).offsetParent).map((e) => Math.round(e.getBoundingClientRect().left)));
    expect(new Set(labels).size).toBe(1);
    if (width > 600) return;
    const label = await row(page, 'services/walk/per_hour').locator('.moss-label').boundingBox();
    const control = await row(page, 'services/walk/per_hour').locator('input').boundingBox();
    expect(control!.y).toBeGreaterThan(label!.y + label!.height - 1);
  });
}

test('one service is open at a time', async ({ page }) => {
  await mount(page);
  await head(page, 'walk').click();
  await head(page, 'intro').click();
  await expect(head(page, 'walk')).toHaveAttribute('aria-expanded', 'false');
  await expect(service(page, 'walk').locator('> .moss-disclosure__body')).toBeHidden();
});

test('an amount shows in its currency, and a unit sits on its input line', async ({ page }) => {
  await mount(page);
  await head(page, 'walk').click();
  await expect(row(page, 'services/walk/per_hour').locator('input')).toHaveValue('40.00');
  const input = await box(page, '[data-path="services/walk/per_hour"] input');
  const units = await row(page, 'services/walk/per_hour').locator('.moss-field-unit').evaluateAll((els) => els.map((e) => ({ text: e.textContent, left: e.getBoundingClientRect().left, right: e.getBoundingClientRect().right })));
  expect(units.map((u) => u.text)).toEqual(['$', 'per hour']);
  expect(units[0]!.right).toBeLessThan(input.left + 1);
  expect(units[1]!.left).toBeGreaterThan(input.right - 1);
});

test('a yen price is stored as it is typed', async ({ page }) => {
  await mount(page);
  await row(page, 'currency').locator('select').selectOption('jpy');
  await head(page, 'walk').click();
  await row(page, 'services/walk/per_hour').locator('input').fill('3500');
  await row(page, 'services/walk/per_hour').locator('input').blur();
  await expect.poll(() => siteWrites(page)).toEqual([[['currency'], 'jpy'], [['services', 'walk', 'per_hour'], 3500]]);
});

test('a fixed-price service shows its length and price and none of the hourly rows', async ({ page }) => {
  await mount(page);
  await head(page, 'intro').click();
  await expect(row(page, 'services/intro/charge').getByRole('radio', { name: 'Fixed' })).toHaveAttribute('aria-checked', 'true');
  await expect(row(page, 'services/intro/minutes').locator('select')).toBeVisible();
  await expect(row(page, 'services/intro/per_hour')).toBeHidden();
  await expect(row(page, 'services/intro/hours')).toBeHidden();
});

test('switching a service to hourly writes the kind, drops the fixed keys and shows the hourly rows', async ({ page }) => {
  await mount(page);
  await head(page, 'intro').click();
  await row(page, 'services/intro/charge').getByRole('radio', { name: 'Per hour' }).click();
  await expect(row(page, 'services/intro/hours').locator('.moss-label').first()).toBeVisible();
  await expect(row(page, 'services/intro/charge').getByRole('radio', { name: 'Per hour' })).toBeFocused();
  expect(await siteWrites(page)).toEqual([
    [['services', 'intro', 'charge'], 'hourly'],
    [['services', 'intro', 'minutes'], null],
    [['services', 'intro', 'price'], null],
    [['services', 'intro', 'hours'], { min: 1, max: 4 }],
  ]);
});

test('a service is added by its name alone, and opens', async ({ page }) => {
  await mount(page);
  await page.locator('[data-map="services"] [data-action="add"]').click();
  await page.getByRole('textbox', { name: 'Name' }).fill('Night tour');
  await page.keyboard.press('Enter');
  await expect(head(page, 'night-tour')).toHaveAttribute('aria-expanded', 'true');
  expect(await page.evaluate(() => (globalThis as { __mossSiteAdds?: unknown[] }).__mossSiteAdds)).toEqual([[['services'], 'Night tour', { charge: 'hourly', hours: { min: 1, max: 4 } }]]);
});

test('a day is a switch and choices, its ranges one under another', async ({ page }) => {
  await mount(page);
  const friday = row(page, 'open/fri');
  await expect(friday.locator('select')).toHaveCount(4);
  const tops = await friday.locator('.moss-time-ranges__rows > .moss-setting-line').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().top));
  expect(tops[1]!).toBeGreaterThan(tops[0]!);
  const sunday = row(page, 'open/sun');
  await expect(sunday.locator('select')).toHaveCount(0);
  await sunday.getByRole('switch').click();
  await expect(sunday.locator('select')).toHaveCount(2);
  expect(await siteWrites(page)).toEqual([[['open', 'sun'], ['09:00-17:00']]]);
});

test("the visitor's words rest folded after the calendar, each with its default shown", async ({ page }) => {
  await mount(page);
  const words = page.locator('[data-field="words"]');
  expect((await words.boundingBox())!.y).toBeGreaterThan((await calendar(page).locator('input').boundingBox())!.y);
  await words.locator('.moss-disclosure__head').click();
  await expect(row(page, 'words/continue').locator('input')).toHaveAttribute('placeholder', 'Continue');
  expect((await wider(page)).scroll).toBeLessThanOrEqual(0);
});

test('every control has an accessible name', async ({ page }) => {
  await mount(page);
  await head(page, 'walk').click();
  const unnamed = await page.locator('[data-slot="site-settings"] :is(input, select, button, [role="switch"], [role="radiogroup"])').evaluateAll((els) =>
    els.filter((e) => (e as HTMLElement).offsetParent && !e.getAttribute('aria-label') && !e.textContent?.trim()).map((e) => e.outerHTML.slice(0, 160)));
  expect(unnamed).toEqual([]);
});

// The version row is empty while the catalog's answer is on its way and on a failed one; nothing else on the line may move when it fills.
for (const offer of ['', '&update=2.0.0']) test(`the version arriving late moves nothing on the catalog line${offer && ', with an update offered'}`, async ({ page }) => {
  await mount(page, `line&version=1.2.0${offer}`);
  await page.locator('.moss-plugin-catalog-line, .moss-plugin-catalog-line :not(.moss-settings-version-row, .moss-settings-version-row *)').evaluateAll((els) =>
    els.forEach((el, i) => el.setAttribute('data-stable', String(i))));
  const watch = await watchLayout(page, { items: '[data-stable]', key: 'data-stable' });
  await page.evaluate(() => (globalThis as unknown as { __mossRelease: () => void }).__mossRelease());
  const status = page.locator('.moss-plugin-catalog-line .moss-settings-version-status');
  expectStill(await watch.settle({ until: async () => (await status.isVisible()) && /1\.2\.0/.test((await status.textContent()) ?? '') }));
});

test('review screenshots', async ({ page }, info) => {
  test.skip(!SHOTS || info.project.name !== 'chromium', 'only when SITE_SETTINGS_SHOTS names a folder');
  mkdirSync(SHOTS!, { recursive: true });
  for (const theme of ['light', 'dark']) {
    for (const locale of ['en', 'zh-hans']) {
      const name = `${theme}-${locale === 'en' ? 'en' : 'zh'}`;
      await page.setViewportSize({ width: 1600, height: 1000 });
      await mount(page, `theme=${theme}&locale=${locale}`);
      await page.locator('.moss-modal--settings').screenshot({ path: join(SHOTS!, `${name}-modal.png`) });
      // The whole tab at the modal's own width, laid out in the page (the app pins html and body to
      // the window, and a fixed, centred modal taller than the window runs off both edges), with the
      // window grown to it, since chromium paints only within the window.
      await page.addStyleTag({
        content:
          'html,body{height:auto!important;overflow:visible!important}body{display:block!important}' +
          '.moss-modal--settings{position:static!important;transform:none!important;height:auto!important;margin:0 auto}' +
          '.moss-settings-content{overflow:visible!important}',
      });
      const height = await page.locator('.moss-modal--settings').evaluate((el) => Math.ceil(el.getBoundingClientRect().bottom));
      await page.setViewportSize({ width: 1600, height });
      await page.locator('.moss-modal--settings').screenshot({ path: join(SHOTS!, `${name}-full.png`) });
    }
  }
  for (const [width, height] of [[1280, 900], [390, 844]] as const) {
    await page.setViewportSize({ width, height });
    await mount(page, 'theme=light&locale=en');
    await page.screenshot({ path: join(SHOTS!, `light-en-${width}.png`) });
    await head(page, 'walk').click();
    await head(page, 'walk').scrollIntoViewIfNeeded();
    await page.screenshot({ path: join(SHOTS!, `light-en-${width}-open.png`) });
  }
});

const NAMES: Record<string, string> = { xcom: 'X', substack: 'Substack', linkedin: 'LinkedIn', bluesky: 'Bluesky', mastodon: 'Mastodon', threads: 'Threads', matters: 'Matters' };
const ACCOUNT_SHOTS = process.env.PLUGIN_ACCOUNT_SHOTS;
// How many fields each channel asks at sign-in, from the manifests the harness draws.
type Field = { key: string; at_sign_in?: boolean };
const accounts = JSON.parse(readFileSync(join(HERE, 'harness/fixtures/plugin-accounts.json'), 'utf8')) as { manifest: { name: string; contributes: { channel: { setup: { settings: Field[] } } } } }[];
const ASKS = Object.fromEntries(accounts.map(({ manifest }) => [manifest.name, manifest.contributes.channel.setup.settings.filter((f) => f.at_sign_in === true).length]));
test('some channel asks a field at sign-in, so the asked-field checks below run', () => {
  expect(Object.keys(NAMES).filter((plugin) => ASKS[plugin] > 0)).not.toEqual([]);
});
for (const viewport of [{ width: 1280, height: 800 }, { width: 640, height: 600 }]) {
  for (const theme of ['light', 'dark']) {
    for (const plugin of Object.keys(NAMES)) {
      test(`shared account layout ${plugin} ${theme} ${viewport.width}`, async ({ page }) => {
        await page.setViewportSize(viewport);
        await mount(page, `plugin=${plugin}&theme=${theme}`);
        const account = page.locator('[data-slot="plugin-account"]');
        const button = account.getByRole('button');
        await expect(page.locator('.moss-settings-content h2')).toHaveCount(0);
        const icon = account.getByRole('img');
        await expect(icon).toHaveAccessibleName(NAMES[plugin]);
        expect((await icon.boundingBox())!.width).toBe(32);
        expect((await icon.boundingBox())!.height).toBe(32);
        await expect(icon.locator('svg')).toHaveCount(1);
        const initial = await box(page, '[data-slot="plugin-fields"]');
        const initialAccount = await box(page, '[data-slot="plugin-account"]');
        const checkGeometry = async () => {
          const now = await box(page, '[data-slot="plugin-account"]');
          if (viewport.width >= 1280) {
            expect(await box(page, '[data-slot="plugin-fields"]')).toEqual(initial);
            expect(now).toEqual(initialAccount);
          } else {
            // At the narrowest window the reason a sign-in failed wraps inside the line: the line
            // grows downward, and its settings keep their place beneath it.
            expect({ ...now, bottom: 0, height: 0 }).toEqual({ ...initialAccount, bottom: 0, height: 0 });
            const fields = await box(page, '[data-slot="plugin-fields"]');
            if (initial.height > 0) expect(fields.top - now.bottom).toBe(initial.top - initialAccount.bottom);
          }
          const overflow = await page.locator('.moss-settings-content').evaluate((el) => el.scrollWidth - el.clientWidth);
          expect(overflow).toBe(0);
        };
        const shot = async (state: string) => {
          await checkGeometry();
          if (!ACCOUNT_SHOTS) return;
          mkdirSync(ACCOUNT_SHOTS, { recursive: true });
          await page.locator('.moss-modal--settings').screenshot({ path: join(ACCOUNT_SHOTS, `${plugin}-${theme}-${viewport.width}x${viewport.height}-${state}.png`) });
        };
        // The row is all a channel draws: no field, toggle or hint.
        await expect(page.locator('.moss-settings-content :is(input, select, textarea, [role="switch"])').filter({ visible: true })).toHaveCount(0);
        const finish = (name?: string, fail?: boolean) => page.evaluate(([n, f]) =>
          (globalThis as unknown as { __mossFinishLogin: (name?: string, fail?: boolean) => void }).__mossFinishLogin(n as string | undefined, f as boolean), [name, fail]);
        const press = async () => {
          const asked = account.getByRole('textbox');
          // A field left open by a refusal is sent by the press; a closed one is opened by it.
          const open = await asked.count();
          await button.click();
          if (!open) await expect(asked).toHaveCount(ASKS[plugin]);
          if (!open && ASKS[plugin]) {
            await asked.fill('social.example');
            await asked.press('Enter');
          }
          // A spinning Sign in stays pressable: a second press restarts the sign-in.
          await expect(button).toBeEnabled();
          await expect(button).toHaveAttribute('aria-busy', 'true');
          await expect(button).toHaveText('Signing in…');
          await expect(button.locator('[data-slot="plugin-login-spinner"]')).toBeVisible();
        };
        await expect(button).toHaveText('Sign in');
        await shot('signed-out');
        await press();
        await finish(undefined, true);
        await expect(button).toHaveText('Try again');
        await expect(account.getByRole('status')).toHaveText(`Couldn't sign in to ${NAMES[plugin]}`);
        // A plugin that asks a field leaves it open, its whole answer selected, so typing replaces it.
        const askedAfterRefusal = account.getByRole('textbox');
        await expect(askedAfterRefusal).toHaveCount(ASKS[plugin]);
        if (ASKS[plugin]) {
          await expect(askedAfterRefusal).toBeVisible();
          const { start, end, length } = await askedAfterRefusal.evaluate((el: HTMLInputElement) => ({ start: el.selectionStart, end: el.selectionEnd, length: el.value.length }));
          expect({ start, end }).toEqual({ start: 0, end: length });
          expect(length).toBeGreaterThan(0);
        }
        await shot('refused');
        await press();
        await shot('signing-in');
        await finish();
        await expect(button).toHaveText('Sign in');
        await expect(account.locator('[data-slot="plugin-login-error"]')).toHaveText('');
        await press();
        await finish('Ana Rivera');
        await expect(account.locator('.moss-settings-connection-status')).toHaveText('Ana Rivera');
        await expect(button).toHaveText('Sign out');
        await shot('signed-in');
        // From the keyboard: WebKit focuses no button on a mouse click.
        await button.press('Enter');
        await expect(button).toHaveText('Sign in');
        await expect(button).toBeFocused();
        await page.evaluate(() => { (globalThis as { __mossAccountFails?: boolean }).__mossAccountFails = true; });
        await press();
        await finish();
        await expect(button).toHaveText('Try again');
        await expect(account.getByRole('status')).toHaveText(`Couldn't check ${NAMES[plugin]}`);
        await shot('unread');
        await button.click();
        await expect(button).toHaveText('Sign in');
        await checkGeometry();
      });
    }
  }
}

const VERSIONS = { xcom: '0.5.2', substack: '0.2.3', linkedin: '0.4.2', bluesky: '0.3.1' } as const;
for (const plugin of Object.keys(VERSIONS) as (keyof typeof VERSIONS)[]) {
  test(`${plugin}'s version and Remove are on its catalog line, and Channels draws neither`, async ({ page }) => {
    await mount(page, `plugin=${plugin}&update=9.0.0`);
    await expect(page.locator('.moss-settings-channel[data-plugin-id] [data-slot="plugin-account"]')).toBeVisible();
    await expect(page.locator('.moss-settings-version-row, .moss-settings-version-status')).toHaveCount(0);
    await expect(page.getByRole('button', { name: /^Remove/ })).toHaveCount(0);

    await mount(page, `plugin=${plugin}&update=9.0.0&line`);
    const line = page.locator('.moss-plugin-catalog-line');
    await expect(line.locator('.moss-settings-version-status')).toHaveText(`Version ${VERSIONS[plugin]}`);
    await expect(line.getByRole('button', { name: 'Update to 9.0.0', exact: true })).toBeVisible();
    await expect(line.getByRole('button', { name: 'Channels', exact: true })).toBeVisible();
    await expect(line.getByRole('button', { name: /^Remove/ })).toBeVisible();
    const overflow = await page.locator('.moss-settings-content').evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow).toBe(0);
  });
}

for (const theme of ['light', 'dark']) test(`the email channel's line on Channels is a channel line with a link to Subscribers, ${theme}`, async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 600 });
  await mount(page, `plugin=substack&email&theme=${theme}`);
  const email = page.locator('.moss-settings-channel[data-plugin-id="email"] [data-slot="plugin-account"]');
  const substack = page.locator('.moss-settings-channel[data-plugin-id="substack"] [data-slot="plugin-account"]');
  await expect(email.getByRole('img')).toHaveAccessibleName('Email Newsletter');
  await expect(email.getByRole('button')).toHaveText('Subscribers');
  const [e, s] = [await email.getByRole('img').boundingBox(), await substack.getByRole('img').boundingBox()];
  expect([e!.width, e!.height]).toEqual([32, 32]);
  expect(e!.x).toBe(s!.x);
  const [eb, sb] = [await email.getByRole('button').boundingBox(), await substack.getByRole('button').boundingBox()];
  expect(eb!.x + eb!.width).toBeCloseTo(sb!.x + sb!.width, 0);
  if (ACCOUNT_SHOTS) {
    mkdirSync(ACCOUNT_SHOTS, { recursive: true });
    await page.locator('.moss-modal--settings').screenshot({ path: join(ACCOUNT_SHOTS, `channels-email-${theme}-640x600.png`) });
  }
});
