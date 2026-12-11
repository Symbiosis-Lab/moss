import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { mkdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ARTICLE_URL } from '../mock-site';

/**
 * Every menu, dropdown and suggestion list is one surface: a box whose corner
 * and inset are the `--moss-menu-*` tokens, and rows concentric with it (row
 * radius = box radius - inset). A stylesheet test can read the rules; only an
 * engine says which rule won, so each of the six kinds is opened by the code
 * that ships it and its computed box is read, in both engines and both themes.
 * A shadow does not show on the dark ground, so there the box must be lighter
 * than what it floats over and carry a hairline.
 *
 * `MENU_SHOTS=<dir>` also writes a picture of each menu there.
 *
 *   npx playwright test -c playwright/menu-surface.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';
const css = (p: string): string => readFileSync(resolve(ROOT, UI, p), 'utf8').replace(/@import\s+['"][^'"]*['"];/g, '');
const APP_SHEETS = ['styles/shared/tokens.css', 'styles/shared/primitives.css', 'styles/shared/ctx-menu.css', 'style.css'].map(css);
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'menu-surface-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function app(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of [...APP_SHEETS, 'body { margin: 0; background: var(--moss-color-bg); color: var(--moss-color-text); }']) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
}

async function editor(page: Page): Promise<void> {
  await page.goto(ARTICLE_URL);
  await page.locator('.chip-bar .chip').filter({ visible: true }).first().waitFor();
}

/** A new line at the end of the page, with the caret on it. */
async function newLine(page: Page): Promise<void> {
  await page.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.press('Enter');
}

interface Surface {
  name: string;
  box: string;
  /** Absent for a box that holds a field, not rows. */
  row?: string;
  open(page: Page): Promise<void>;
}

const SURFACES: Surface[] = [
  { name: 'context-menu', box: '.ctx-menu:not(.input-popover)', row: '.ctx-item', open: async (page) => { await app(page); await page.evaluate(() => (window as any).menus.context()); } },
  { name: 'input-popover', box: '.input-popover', open: async (page) => { await app(page); await page.evaluate(() => (window as any).menus.input()); } },
  {
    name: 'address-bar',
    box: '.moss-url-autocomplete-dropdown',
    row: '.moss-url-autocomplete-item',
    open: async (page) => {
      await app(page);
      await page.evaluate(() => (window as any).menus.address());
      await page.locator('.moss-url-autocomplete-item').first().waitFor();
    },
  },
  { name: 'slash-menu', box: '.cm-slash-menu', row: '.cm-slash-menu-item', open: async (page) => { await editor(page); await newLine(page); await page.keyboard.press('ControlOrMeta+j'); } },
  { name: 'field-menu', box: '.omenu', row: '.orow', open: async (page) => { await editor(page); await page.click('.chip-unified-btn'); } },
  {
    name: 'completion-list',
    box: '.cm-tooltip-autocomplete',
    row: '.cm-tooltip-autocomplete > ul > li',
    open: async (page) => { await editor(page); await newLine(page); await page.keyboard.type('[[n'); },
  },
];

for (const surface of SURFACES) {
  for (const theme of ['light', 'dark']) {
    test(`${surface.name} wears the menu tokens (${theme})`, async ({ page, browserName }) => {
      await surface.open(page);
      await page.evaluate((t) => Object.assign(document.documentElement.dataset, { theme: t, chromeTheme: t }), theme);
      const box = page.locator(surface.box).first();
      await expect(box).toBeVisible();
      if (surface.row) await expect(page.locator(surface.row).first()).toBeVisible();

      const read = await page.evaluate(({ boxSel, rowSel }) => {
        const px = (v: string) => Math.round(parseFloat(v) * 100) / 100;
        const corners = (cs: CSSStyleDeclaration) => [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius].map(px);
        const sides = (cs: CSSStyleDeclaration) => [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map(px);
        const probe = (style: string) => {
          const el = document.body.appendChild(document.createElement('div'));
          el.style.cssText = style;
          const cs = getComputedStyle(el);
          const out = { radius: corners(cs), padding: sides(cs) };
          el.remove();
          return out;
        };
        const boxEl = document.querySelector(boxSel)!;
        const b = getComputedStyle(boxEl);
        const rgba = (v: string) => {
          if (!/^rgba?\(/.test(v)) throw new Error(`not an rgb colour: ${v}`);
          const [r, g, bl, a = 1] = v.match(/[\d.]+/g)!.map(Number);
          return { c: [r, g, bl], a };
        };
        const luminance = (c: number[]) => {
          const [r, g, bl] = c.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
        };
        let under = boxEl.parentElement!;
        while (rgba(getComputedStyle(under).backgroundColor).a < 1 && under.parentElement) under = under.parentElement;
        const { c: ground, a: opaque } = rgba(getComputedStyle(under).backgroundColor);
        if (opaque < 1) throw new Error('nothing opaque under the menu');
        const fill = rgba(b.backgroundColor);
        const lit = luminance(fill.c.map((v, i) => v * fill.a + ground[i] * (1 - fill.a)));
        const rows = rowSel ? [...document.querySelectorAll(rowSel)].map((el) => getComputedStyle(el)) : [];
        return {
          token: {
            box: probe('border-radius: var(--moss-menu-radius); padding: var(--moss-menu-inset)'),
            row: probe('border-radius: var(--moss-menu-row-radius); padding: var(--moss-menu-row-padding)'),
          },
          box: { radius: corners(b), padding: sides(b), border: px(b.borderTopWidth), shadow: b.boxShadow !== 'none' },
          rows: rows.map((r) => ({ radius: corners(r), padding: sides(r) })),
          contrast: (lit + 0.05) / (luminance(ground) + 0.05),
        };
      }, { boxSel: surface.box, rowSel: surface.row });

      const [radius] = read.token.box.radius;
      const [inset] = read.token.box.padding;
      expect(radius, 'the tokens resolve').toBeGreaterThan(inset);
      expect(read.box, 'the box').toEqual({ radius: read.token.box.radius, padding: read.token.box.padding, border: theme === 'dark' ? 1 : 0, shadow: true });
      for (const row of read.rows) expect(row, 'a row').toEqual(read.token.row);
      if (surface.row) expect(read.token.row.radius[0], 'a row is concentric with its box').toBe(radius - inset);
      if (theme === 'dark') expect(read.contrast, 'lighter than the dark ground').toBeGreaterThan(1.05);

      const dir = process.env.MENU_SHOTS;
      if (dir) {
        mkdirSync(dir, { recursive: true });
        const b = (await box.boundingBox())!;
        const pad = 32;
        const clip = { x: Math.max(0, b.x - pad), y: Math.max(0, b.y - pad - 40), width: b.width + pad * 2, height: b.height + pad * 2 + 40 };
        await page.screenshot({ path: join(dir, `${surface.name}-${theme}-${browserName}.png`), clip, animations: 'disabled' });
      }
    });
  }
}

test("the address bar's list follows the page behind it, not the app: no hairline over a light page in a dark app", async ({ page }) => {
  const bar = SURFACES.find((s) => s.name === 'address-bar')!;
  await bar.open(page);
  await page.evaluate(() => Object.assign(document.documentElement.dataset, { theme: 'dark', chromeTheme: 'light' }));
  expect(await page.locator(bar.box).first().evaluate((el) => parseFloat(getComputedStyle(el).borderTopWidth))).toBe(0);
});

const LIST = '.cm-tooltip-autocomplete > ul';

// Twenty targets and the two Create rows: more than the list shows at once. The short window leaves
// less than the list's full height on either side of the caret.
for (const [name, height] of [['the list stops at the shared height', 800], ['in a short window the list stays inside it', 440]] as const) {
  test(`a long completion list scrolls to its last row: ${name}`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height });
    await editor(page);
    await newLine(page);
    await page.keyboard.type('[[many');
    await expect(page.locator(`${LIST} > li`)).toHaveCount(22);
    await expect(page.locator(`${LIST} > li`).nth(19)).toHaveText('page 20');
    await expect(page.locator(`${LIST} > li`).nth(20)).toHaveText('Create page "many"');
    await page.waitForTimeout(150); // the library ignores keys for 75 ms after the list opens
    for (let i = 0; i < 21; i++) await page.keyboard.press('ArrowDown');
    await expect(page.locator(`${LIST} > li`).last()).toHaveAttribute('aria-selected', 'true');
    const read = await page.locator(LIST).evaluate((ul) => {
      const probe = document.body.appendChild(document.createElement('div'));
      probe.style.maxHeight = 'var(--moss-menu-list-max)';
      const token = parseFloat(getComputedStyle(probe).maxHeight);
      probe.remove();
      const list = ul.getBoundingClientRect();
      const box = ul.parentElement!.getBoundingClientRect();
      const last = ul.lastElementChild!.getBoundingClientRect();
      const caret = document.querySelector('.cm-cursor')!.getBoundingClientRect();
      // WebKit scrolls in whole pixels and a row is not a whole number of them.
      return { token, height: list.height, lastInside: last.top >= list.top - 1 && last.bottom <= list.bottom + 1, boxTop: box.top, boxBottom: box.bottom, window: innerHeight, roomAbove: caret.top, roomBelow: innerHeight - caret.bottom };
    });
    expect(read.token, 'the token resolves').toBeGreaterThan(0);
    expect(read.lastInside, 'the last row is inside the list').toBe(true);
    expect(read.boxTop, 'the box is inside the window').toBeGreaterThanOrEqual(0);
    expect(read.boxBottom, 'the box is inside the window').toBeLessThanOrEqual(read.window);
    if (height === 800) expect(Math.round(read.height), 'the list is as tall as the shared height').toBe(read.token);
    else expect(Math.max(read.roomAbove, read.roomBelow), 'neither side of the caret has room for the whole list').toBeLessThan(read.token);
  });
}

test('a completion row with no kind starts at its label, with no empty glyph box before it', async ({ page }) => {
  await editor(page);
  await newLine(page);
  await page.keyboard.type(':::');
  const row = page.locator(`${LIST} > li`).first();
  await expect(row).toBeVisible();
  const gap = await row.evaluate((li) => li.querySelector('.cm-completionLabel')!.getBoundingClientRect().left - li.getBoundingClientRect().left - parseFloat(getComputedStyle(li).paddingLeft));
  expect(Math.abs(gap)).toBeLessThan(0.5);
});

test('a link target keeps its glyph', async ({ page }) => {
  await editor(page);
  await newLine(page);
  await page.keyboard.type('[[n');
  await expect(page.locator(`${LIST} .cm-completionIcon`).first()).toBeVisible();
});
