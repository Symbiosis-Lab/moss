import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the asset-path row (Site tab, [editor].attachment_folder).
 *
 * The row's design is that choosing a placement moves nothing BELOW it — the
 * label, the pill, the example line and everything after them hold still. That
 * is a pixel claim about boxes in a real cascade, and jsdom cannot make it:
 * every box there is 0x0, so the unit tests can prove which nodes exist and
 * nothing about where they sit.
 *
 * A conditional reveal REPARENTED under whichever radio is checked, with its
 * own min-height animating, moves the modal twice per click.
 *
 * The subject is the SHIPPED `ServicesSection`, mounted by the harness with one
 * stubbed backend, so a controller that starts moving a node again fails here.
 *
 * Both engines: moss's windows are WebKit, the CSS is authored in Chromium.
 *
 *   npx playwright test -c playwright/attachment-row.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
];

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'attachment-row-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

const ROW = '.moss-attachments-row';
const LABEL = '.moss-attachments__label';
const SELECT = '.moss-attachments__mode';
const FIELD = 'input.moss-attachments__field';
const EXAMPLE = '.moss-attachments__example';
const PICK = '.moss-attachments__pick';

async function mount(page: Page, variant?: { stored: string; picker: boolean }): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0}</style></head><body></body></html>',
  );
  await page.evaluate((v) => { (window as unknown as { rowVariant?: unknown }).rowVariant = v; }, variant);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector(ROW);
}

/** Every box in the row, rounded to the tenth of a pixel — sub-pixel noise
 *  from font metrics is not a layout shift. */
const geometry = (page: Page) =>
  page.evaluate((sels) => {
    const round = (n: number) => Math.round(n * 10) / 10;
    const out: Record<string, { x: number; y: number; w: number; h: number }> = {};
    for (const sel of sels) {
      const r = document.querySelector(sel)!.getBoundingClientRect();
      out[sel] = { x: round(r.x), y: round(r.y), w: round(r.width), h: round(r.height) };
    }
    return out;
  }, [ROW, LABEL, SELECT, EXAMPLE]);

const choose = async (page: Page, i: number): Promise<void> => {
  await page.evaluate((n) => (window as unknown as { choose(i: number): void }).choose(n), i);
  // Two frames: one for the handler's DOM writes, one for layout to settle.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
};

test.beforeEach(async ({ page }) => {
  // Wide enough that the settings rail stands beside the page, as the harness draws it.
  await page.setViewportSize({ width: 1200, height: 850 });
  await mount(page);
});

test('nothing below the choice moves under any of the three placements', async ({ page }) => {
  // The row, its label, the pill and the example line — every box except the
  // folder field, which is deliberately absent for the placement that names no
  // folder. All three, and back: a shift that only shows on the return trip is
  // still a shift, and the reparenting predecessor had exactly that shape.
  const first = await geometry(page);

  for (const i of [1, 2, 0, 1, 0]) {
    await choose(page, i);
    expect(await geometry(page)).toEqual(first);
  }
});

test('the placement that names no folder shows no folder field', async ({ page }) => {
  // Hidden, not disabled-in-place. A disabled empty box reserved a column to
  // hold a horizontal edge still — an edge nothing below depends on — at the
  // cost of showing a control that does nothing.
  await choose(page, 0);
  await expect(page.locator(FIELD)).toBeHidden();

  await choose(page, 1);
  await expect(page.locator(FIELD)).toBeVisible();
  const box = (await page.locator(FIELD).boundingBox())!;
  expect(box.width).toBeGreaterThan(40);
});

test('label, pill and field share one line, in that order', async ({ page }) => {
  await choose(page, 1);
  const [label, sel, field] = await Promise.all([
    page.locator(LABEL).boundingBox(),
    page.locator(SELECT).boundingBox(),
    page.locator(FIELD).boundingBox(),
  ]);
  expect(sel!.x).toBeGreaterThan(label!.x + label!.width - 1);
  expect(field!.x).toBeGreaterThan(sel!.x + sel!.width - 1);
  expect(Math.abs(sel!.y - label!.y)).toBeLessThan(12);
  expect(Math.abs(field!.y - sel!.y)).toBeLessThan(4);
});

test('the pill is as wide as its longest option, under every option', async ({ page }) => {
  // A <select> sized by its content answers with its WIDEST option in both
  // engines — which is what this row wants (no wider than the three labels
  // need) and is also why the width does not move as the choice changes.
  const widths: number[] = [];
  for (const i of [0, 1, 2]) {
    await choose(page, i);
    widths.push(await page.locator(SELECT).evaluate((el) => el.getBoundingClientRect().width));
  }
  expect(new Set(widths).size).toBe(1);

  // The longest label ("In a subfolder next to the page") fits without being
  // clipped: the pill's content box is at least the text's own width.
  const fits = await page.locator(SELECT).evaluate((el) => el.scrollWidth <= el.clientWidth + 1);
  expect(fits).toBe(true);
});

test('the pill wears the app\'s pill vocabulary, not a boxed form input', async ({ page }) => {
  // The specific regression: this row shipped in 13px .moss-input--boxed
  // clothes, four-pixel corners and all, next to the Host and Domain pills.
  const pill = await page.locator(SELECT).evaluate((el) => {
    const cs = getComputedStyle(el);
    return {
      radius: parseFloat(cs.borderTopLeftRadius),
      height: parseFloat(cs.height),
      fontSize: parseFloat(cs.fontSize),
    };
  });
  expect(pill.height).toBeCloseTo(36, 0);
  expect(pill.radius).toBeGreaterThanOrEqual(pill.height / 2 - 0.5);
  expect(pill.fontSize).toBeGreaterThanOrEqual(15);
});

test('a validation error does not push the rest of the row down', async ({ page }) => {
  // The error line reserves its own row. Without that, the first refused
  // keystroke reintroduces the shift through a different door.
  await choose(page, 1);
  const before = (await page.locator(EXAMPLE).boundingBox())!.y;

  await page.locator(FIELD).fill('');
  await page.locator(FIELD).dispatchEvent('change');
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));

  await expect(page.locator('.moss-attachments__error')).not.toBeEmpty();
  expect((await page.locator(EXAMPLE).boundingBox())!.y).toBeCloseTo(before, 0);
});



test('a picked site-wide folder is a button in the field\'s slot, and nothing moves', async ({ page }) => {
  await mount(page, { stored: 'Bilder', picker: true });
  const first = await geometry(page);
  await expect(page.locator(PICK)).toBeVisible();
  await expect(page.locator(PICK)).toHaveText('Bilder');
  await expect(page.locator(FIELD)).toBeHidden();

  const [sel, pick] = await Promise.all([page.locator(SELECT).boundingBox(), page.locator(PICK).boundingBox()]);
  expect(pick!.x).toBeGreaterThan(sel!.x + sel!.width - 1);
  expect(Math.abs(pick!.y - sel!.y)).toBeLessThan(4);
  expect(pick!.height).toBeCloseTo(36, 0);

  for (const i of [1, 0, 2]) {
    await choose(page, i);
    expect(await geometry(page)).toEqual(first);
  }
});

// SHOTS=<dir> writes the Site page, light and dark, for a design review.
for (const theme of ['light', 'dark'] as const) {
  test(`screens: the Site page, ${theme}`, async ({ page }, info) => {
    test.skip(!process.env.SHOTS, 'set SHOTS=<dir> to write the screens');
    await page.setViewportSize({ width: 1000, height: 720 });
    await mount(page, { stored: 'Bilder', picker: true });
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
      document.body.style.cssText = 'margin:0;padding:20px;background:var(--moss-color-bg)';
    }, theme);
    await page.locator('.moss-modal').screenshot({
      path: resolve(process.env.SHOTS!, `site-page-${theme}-${info.project.name}.png`),
    });
  });
}

test('the whole Site tab fits the modal without scrolling', async ({ page }) => {
  // The harness mounts the whole Site tab in the 680px modal, so a row added
  // to the tab is measured here.
  const { scroll, client } = await page.evaluate(() => {
    const content = document.querySelector('.moss-settings-content')!;
    return { scroll: content.scrollHeight, client: content.clientHeight };
  });
  expect(scroll).toBeLessThanOrEqual(client);
});

test('the folder control keeps its shape in a narrow row and in a wide one', async ({ page }) => {
  // Squeezed to the padding's width, the pill became an empty circle.
  await mount(page, { stored: 'Bilder', picker: true });
  for (const w of [380, 680]) {
    await page.addStyleTag({ content: `.moss-attachments-row{width:${w}px}` });
    for (const i of [1, 2]) {
      await choose(page, i);
      const box = (await page.locator(i === 1 ? FIELD : PICK).boundingBox())!;
      expect(box.width).toBeGreaterThan(box.height * 2);
    }
  }
});
