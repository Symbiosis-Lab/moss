import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { mkdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { watchLayout, expectStill, itemAt } from './harness/stability';

/**
 * Render gate for the channel picker: the shipped `PluginCatalogSection` in
 * the settings modal, beside the toolbar lifted from index.html.
 *
 * jsdom has no layout and no cascade, so it cannot see any of this: that each
 * tile is a round logo over its name with the install ring round the logo and
 * inside the tile; that the selected ＋ is the same circle as the toolbar's end. The second is two boxes
 * and a clip, and the failure it catches is the circle sitting a few pixels
 * off the end so the two arcs cross.
 *
 * `CHANNEL_PICKER_SHOTS=<dir>` writes the review screenshots, light and dark,
 * per engine.
 *
 *   npx playwright test -c playwright/channel-picker.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/progress.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/style.css'),
];

/** The toolbar as index.html ships it, so the gate measures the real chrome. */
function liftToolbar(): string {
  const html = readFileSync(resolve(ROOT, 'app/index.html'), 'utf8');
  const start = html.indexOf('<div class="moss-control-panel ');
  let depth = 0;
  for (const tag of html.slice(start).matchAll(/<(\/?)div\b/g)) {
    depth += tag[1] ? -1 : 1;
    if (depth === 0) return html.slice(start, start + tag.index! + '</div>'.length);
  }
  throw new Error('index.html has no .moss-control-panel');
}
const toolbar = liftToolbar();

const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'channel-picker-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' },
  alias: {
    '@tauri-apps/api/core': STUB('catalog-core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
    '@tauri-apps/plugin-log': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const SHOTS = process.env.CHANNEL_PICKER_SHOTS;

async function mount(page: Page, query = ''): Promise<void> {
  await page.setContent(
    `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--moss-color-bg)}</style></head><body>${toolbar}</body></html>`,
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.evaluate((q) => ((globalThis as { __mossQuery?: string }).__mossQuery = q), query);
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector('.moss-settings-content[data-mounted]');
  await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
}

// A segment hides the rows outside it; these are the rows a person sees.
const tiles = (page: Page) =>
  page.locator('.moss-plugin-catalog-item:visible').evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.pluginId));

const box = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  });

test('the picker lists channels, added first, and no host or tool', async ({ page }) => {
  await mount(page);
  expect(await tiles(page)).toEqual(['email', 'matters', 'bluesky', 'linkedin', 'mastodon', 'xcom']);
});

// What a theme can break is asked in both.
const THEMES = ['light', 'dark'] as const;

for (const theme of THEMES) test(`${theme}: each tile is a round logo over its name, with the ring round the logo and inside the tile`, async ({ page }) => {
  await mount(page, `theme=${theme}`);
  const drawn = await page.locator('.moss-plugin-catalog-item:visible').evaluateAll((els) =>
    els.map((tile) => {
      const rect = (el: Element) => el.getBoundingClientRect();
      const mid = (el: Element) => { const r = rect(el); return [r.left + r.width / 2, r.top + r.height / 2]; };
      const part = (cls: string) => tile.querySelector(`.moss-plugin-catalog-${cls}`)!;
      const [icon, name, pct] = ['icon', 'name', 'pct'].map(part);
      const ring = tile.querySelector('.install-ring');
      const [t, i, g] = [rect(tile), rect(icon), ring && rect(ring)];
      return {
        text: name.textContent,
        top: t.top,
        target: Math.min(t.width, t.height),
        logo: [i.width, i.height, getComputedStyle(icon).borderRadius],
        offCentre: Math.abs(mid(icon)[0] - mid(tile)[0]),
        stacked: i.bottom <= rect(name).top && rect(name).bottom <= rect(pct).bottom && rect(pct).bottom <= t.bottom,
        ringOff: ring ? Math.max(Math.abs(mid(ring)[0] - mid(icon)[0]), Math.abs(mid(ring)[1] - mid(icon)[1])) : null,
        ringInside: g ? g.left >= t.left && g.right <= t.right && g.top >= t.top && g.bottom <= t.bottom : null,
        listWidth: rect(tile.parentElement!).width,
      };
    }),
  );
  expect(drawn.map((r) => r.text)).toEqual(['Email Newsletter', 'Matters', 'Bluesky', 'LinkedIn', 'Mastodon', 'X']);
  for (const tile of drawn) {
    expect(tile.target, tile.text!).toBeGreaterThanOrEqual(44);
    expect(tile.logo, tile.text!).toEqual([48, 48, '50%']);
    expect(tile.offCentre, tile.text!).toBeLessThanOrEqual(1);
    expect(tile.stacked, tile.text!).toBe(true);
    expect(tile.listWidth, tile.text!).toBeLessThanOrEqual(640);
    if (tile.ringOff === null) continue;
    expect(tile.ringOff, tile.text!).toBeLessThanOrEqual(0.5);
    expect(tile.ringInside, tile.text!).toBe(true);
  }
  expect(drawn.some((tile) => tile.ringOff !== null)).toBe(true);
  // Tiles, not rows: more than one shares a line.
  expect(drawn.filter((tile) => tile.top === drawn.at(-1)!.top).length).toBeGreaterThan(1);
});

// The catalog's own filter: the rail beside it has a Channels part of its own.
const segment = (page: Page, name: string) => page.getByRole('tablist', { name: 'Plugins' }).getByRole('tab', { name, exact: false }).filter({ hasText: name });

test('at rest a tile says in words what pressing it does', async ({ page }) => {
  await mount(page);
  await expect(page.locator('[data-plugin-id="email"]')).toHaveAccessibleName('Remove Email Newsletter');
  await expect(page.locator('[data-plugin-id="bluesky"]')).toHaveAccessibleName('Add Bluesky');
});

test('the filter offers every kind on one line above the list, the one shown selected', async ({ page }) => {
  await mount(page);
  const tabs = page.getByRole('tablist', { name: 'Plugins' }).getByRole('tab');
  await expect(tabs).toHaveText(['All', 'Channels', 'Hosts', 'Tools']);
  await expect(segment(page, 'Channels')).toHaveAttribute('aria-selected', 'true');
  const boxes = await tabs.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().toJSON() as DOMRect));
  for (const b of boxes) {
    expect(b.top).toBeCloseTo(boxes[0].top, 0);
    expect(b.height).toBeGreaterThanOrEqual(28);
  }
  const bar = await box(page, '.moss-plugin-catalog-views');
  const list = await box(page, '.moss-plugin-catalog-list:visible');
  expect(bar.bottom).toBeLessThanOrEqual(list.top);
});

for (const [name, ids] of [
  ['All', ['email', 'matters', 'github', 'onionpress', 'bluesky', 'ipfs', 'linkedin', 'mastodon', 'pdf-ocr', 'xcom']],
  ['Hosts', ['github', 'onionpress', 'ipfs']],
  ['Tools', ['pdf-ocr']],
] as const) test(`the ${name} segment shows its kind`, async ({ page }) => {
  await mount(page);
  await segment(page, name).click();
  await expect.poll(async () => [...(await tiles(page))].sort()).toEqual([...ids].sort());
  await expect(segment(page, name)).toHaveAttribute('aria-selected', 'true');
  await expect(segment(page, name)).toBeFocused();
  await expect(page.getByRole('tabpanel', { name })).toBeVisible();
});

for (const [door, name, ids] of [
  ['toolbar', 'Channels', ['email', 'matters', 'bluesky', 'linkedin', 'mastodon', 'xcom']],
  ['editor', 'Channels', ['email', 'matters', 'bluesky', 'linkedin', 'mastodon', 'xcom']],
  ['add-host', 'Hosts', ['github', 'onionpress', 'ipfs']],
  ['rail', 'All', ['email', 'matters', 'github', 'onionpress', 'bluesky', 'ipfs', 'linkedin', 'mastodon', 'pdf-ocr', 'xcom']],
] as const) test(`opened by the ${door} door, the catalog shows ${name} and only its rows`, async ({ page }) => {
  await mount(page, `door=${door}`);
  await expect(segment(page, name)).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name })).toBeVisible();
  expect([...(await tiles(page))].sort()).toEqual([...ids].sort());
});

test("a host installed from the Add a host door becomes the site's host", async ({ page }) => {
  await mount(page, 'door=add-host');
  await page.locator('[data-plugin-id="github"]').click();
  await expect.poll(() => page.evaluate(() => (globalThis as { __mossDeployTarget?: unknown }).__mossDeployTarget)).toBe('github');
});

for (const theme of THEMES) for (const [state, mark, words] of [
  ['withdrawn', 'attention', /withdrawn.*it sends pages to a server/],
  ['offered', 'offer', /PDF OCR: Update to 2\.0\.0/],
] as const) {
  test(`${theme}: a tool that is ${state} is marked on its segment, in a lamp and in words`, async ({ page }) => {
    await mount(page, `theme=${theme}&tool=${state}`);
    const tools = segment(page, 'Tools');
    await expect(tools).toHaveAccessibleName('Tools');
    await expect(tools).toHaveAccessibleDescription(words);
    const lamp = tools.locator('.moss-settings-tabs-dot');
    const paint = await lamp.evaluate((el) => {
      const style = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      const host = el.parentElement!.getBoundingClientRect();
      return {
        width: r.width,
        height: r.height,
        filled: style.backgroundColor !== 'rgba(0, 0, 0, 0)',
        rim: parseFloat(style.borderTopWidth),
        inside: r.left >= host.left && r.right <= host.right && r.top >= host.top && r.bottom <= host.bottom,
      };
    });
    expect(paint.width).toBe(8);
    expect(paint.height).toBe(8);
    expect(paint.inside).toBe(true);
    // Filled says it will not run; the same disc unfilled says an update waits.
    expect(paint.filled).toBe(mark === 'attention');
    expect(paint.rim > 0).toBe(mark === 'offer');
    // On the segment it opens the mark moves to the tool's own tile.
    await tools.click();
    const badge = page.locator(`[data-plugin-id="pdf-ocr"] .channel-icon-badge--attention[data-shape="${mark === 'attention' ? 'dot' : 'circle'}"]`);
    await expect(badge).toBeVisible();
    // On its own icon: an unpositioned icon box sent every badge to the modal's corner.
    const [b, icon] = await Promise.all([badge, page.locator('[data-plugin-id="pdf-ocr"] .moss-plugin-catalog-icon')].map((l) => l.boundingBox()));
    expect(b!.x).toBeGreaterThanOrEqual(icon!.x - 4);
    expect(b!.x + b!.width).toBeLessThanOrEqual(icon!.x + icon!.width + 4);
    expect(b!.y).toBeGreaterThanOrEqual(icon!.y - 4);
    expect(b!.y + b!.height).toBeLessThanOrEqual(icon!.y + icon!.height + 4);
    await expect(tools.locator('.moss-settings-tabs-dot')).toHaveCount(0);
  });
}

test('with nothing to say no segment wears a lamp', async ({ page }) => {
  await mount(page);
  await expect(page.locator('.moss-plugin-catalog-view .moss-settings-tabs-dot')).toHaveCount(0);
});

test('an added row changes in place, so a second press lands on the same row', async ({ page }) => {
  await mount(page);
  const mastodon = page.locator('[data-plugin-id="mastodon"]');
  const b = (await mastodon.boundingBox())!;
  await mastodon.focus();
  const watch = await watchLayout(page, { items: '.moss-plugin-catalog-item', key: 'data-plugin-id' });
  await mastodon.press('Enter');
  const s = await watch.settle({
    until: async () => (await mastodon.getAttribute('aria-label')) === 'Remove Mastodon' && (await mastodon.getAttribute('aria-busy')) === null,
  });
  expectStill(s, { resizes: ['mastodon'] });
  expect(await itemAt(page, { x: b.x + b.width / 2, y: b.y + b.height / 2 }, '.moss-plugin-catalog-item', 'data-plugin-id')).toBe('mastodon');
});

for (const theme of THEMES) test(`${theme}: the selected ＋ is the same circle as the toolbar's end`, async ({ page }) => {
  await mount(page, `theme=${theme}`);
  await expect(page.locator('#moss-add-plugin-button')).toHaveClass(/settings-active/);
  const pill = await box(page, '.moss-control-panel');
  const plus = await box(page, '#moss-add-plugin-button');
  const gear = await box(page, '#moss-settings-button');
  for (const [name, edge] of [
    ['＋ bottom', plus.bottom - pill.bottom],
    ['＋ left', plus.left - pill.left],
    ['＋ right', plus.right - pill.right],
    ['＋ is round', plus.width - plus.height],
    ['＋ spans the toolbar', plus.width - pill.width],
    ['gear top', gear.top - pill.top],
    ['gear left', gear.left - pill.left],
  ] as const) {
    expect(Math.abs(edge), name).toBeLessThanOrEqual(0.5);
  }
  // Both ends are half-circles of the same radius, so equal boxes are equal arcs.
  const radius = (selector: string) =>
    page.locator(selector).evaluate((el) => parseFloat(getComputedStyle(el).borderBottomLeftRadius));
  expect(await radius('.moss-control-panel')).toBeGreaterThanOrEqual(pill.width / 2);
  expect(await radius('#moss-add-plugin-button')).toBeGreaterThanOrEqual(plus.width / 2);
});

for (const theme of THEMES) test(`${theme}: an unselected channel in the toolbar keeps its colour and has no badge`, async ({ page }) => {
  await mount(page, `theme=${theme}&chips`);
  const chip = (platform: string) => page.locator(`.moss-control-panel [data-platform="${platform}"]`);
  const paint = (platform: string) =>
    chip(platform).locator('.channel-icon-glyph').evaluate((el) => {
      const style = getComputedStyle(el);
      return { filter: style.filter, opacity: style.opacity, buttonOpacity: getComputedStyle(el.closest('button')!).opacity };
    });
  expect(await paint('mastodon')).toEqual(await paint('bluesky'));
  expect(await paint('mastodon')).toEqual({ filter: 'none', opacity: '1', buttonOpacity: '1' });
  await expect(chip('mastodon').locator('.channel-icon-badge')).toHaveCount(0);
  await expect(chip('bluesky').locator('.channel-icon-badge')).toBeVisible();
});

test('review screenshots', async ({ page }, info) => {
  test.skip(!SHOTS, 'only when CHANNEL_PICKER_SHOTS names a folder');
  mkdirSync(SHOTS!, { recursive: true });
  // A segment switch fades its tabs' fill; a shot waits for it to settle.
  const shot = async (name: string, locator = page.locator('.moss-modal--settings')) => {
    await page.waitForFunction(() => document.getAnimations().length === 0);
    await locator.screenshot({ path: join(SHOTS!, `${info.project.name}-${name}.png`) });
  };
  for (const theme of ['light', 'dark']) {
    await mount(page, `theme=${theme}`);
    await shot(`${theme}-channels`);
    await page.screenshot({
      path: join(SHOTS!, `${info.project.name}-${theme}-toolbar.png`),
      clip: await page.locator('.moss-control-panel').evaluate((el) => {
        const r = el.getBoundingClientRect();
        return { x: r.left - 12, y: r.top - 12, width: r.width + 24, height: r.height + 24 };
      }),
    });
    for (const name of ['All', 'Hosts', 'Tools']) {
      await segment(page, name).click();
      await expect(segment(page, name)).toHaveAttribute('aria-selected', 'true');
      await shot(`${theme}-${name.toLowerCase()}`);
    }
    for (const state of ['withdrawn', 'offered']) {
      await mount(page, `theme=${theme}&tool=${state}`);
      await shot(`${theme}-segment-${state}`);
    }
    await mount(page, `theme=${theme}&added=mastodon`);
    await shot(`${theme}-channel-added`);
    await mount(page, `theme=${theme}&chips`);
    await shot(`${theme}-toolbar-chips`, page.locator('.moss-control-panel'));
  }
});
