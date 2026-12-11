import { test, expect, type Page, type Locator } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the plugin settings form's row grammar (one control
 * family, aligned rows, grouped headings).
 *
 * jsdom has no layout engine and no cascade, so none of this is visible to
 * the unit suite: a class-name assertion passes on a select carrying
 * `moss-select moss-select--pill` whether the stylesheet actually paints it
 * as a 36px glass pill or as the bare UA box, and `.moss-field--inline[hidden]`
 * beating `display:contents` is a specificity fact no DOM diff shows. This
 * gate mounts the SHIPPED `SchemaFieldRenderer` (the harness bundles it with
 * esbuild and inlines the real stylesheets into `page.setContent`) so a
 * control that stops using the pill primitives, or a stylesheet that stops
 * styling one, fails here rather than in a screenshot.
 *
 * Asked of both engines — moss's windows are WebKit, the CSS is authored in
 * Chromium.
 *
 *   npx playwright test -c playwright/plugin-settings-form-controls.config.ts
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

/**
 * Stub the Tauri IPC boundary and nothing else — the three stub modules under
 * `harness/tauri-stub/` (shared with the launcher-settings gate) stand in for
 * the commands and the cross-webview event bus. Everything inside that
 * boundary — the renderer, the row primitives, i18n — is the shipped module.
 * `alias` rather than a plugin because `buildSync` refuses plugins.
 */
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'plugin-settings-form-controls-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  alias: {
    '@tauri-apps/api/core': STUB('core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const GRID = '.moss-info-grid';
/* The control a person sees: a segmented choice keeps a hidden select for when its words do not fit. */
const CONTROLS = ['select:not([hidden])', 'input', '.moss-toggle__switch', '.moss-segmented__group'];
const NODE_RPC_ROW = '[data-field="node_rpc"]';
const DESCRIBED_KEYS = ['provider', 'node_rpc', 'use_ipns', 'gateway', 'co_pin'];

async function mount(page: Page): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;padding:24px}</style></head><body></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector(GRID);
}

/** Picks "local" on the segmented choice, then waits for the round trip
 *  through the stubbed `writePluginFile` to reveal the `when`-gated row. */
async function selectLocalProvider(page: Page): Promise<void> {
  await page.locator('[data-field="provider"]').getByRole('radio', { name: 'Local node' }).click();
  await expect(page.locator(NODE_RPC_ROW)).toBeVisible();
}

const rect = (locator: Locator) =>
  locator.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  });

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await mount(page);
});

/* The vocabulary rule this closes: a full-width settings form uses the same
   glass pills a row-beside-its-label uses elsewhere in the app — 36px,
   fully rounded, `--moss-glass-pill-bg` — never the bare UA control.
   Checked via getComputedStyle
   rather than boundingBox: node_rpc's row is `[hidden]` at mount (provider
   defaults to "pinata"), and a display:none element still resolves fixed
   CSS lengths/colors, so this also proves the pill rules are not themselves
   gated behind visibility. */
test('every select and text/password input is the glass pill, not the UA box', async ({ page }) => {
  const probeBg = await page.evaluate(() => {
    const probe = document.createElement('span');
    probe.style.cssText = 'background: var(--moss-glass-pill-bg)';
    document.body.appendChild(probe);
    const bg = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return bg;
  });

  const controls = page.locator(`${GRID} select, ${GRID} input[type="text"], ${GRID} input[type="password"]`);
  // provider (select) + node_rpc + gateway (text) + the credential (password).
  await expect(controls).toHaveCount(4);

  const styles = await controls.evaluateAll((els) =>
    els.map((el) => {
      const cs = getComputedStyle(el);
      return { height: parseFloat(cs.height), radius: cs.borderRadius, bg: cs.backgroundColor };
    }),
  );
  for (const s of styles) {
    expect(s.height).toBeCloseTo(36, 0);
    expect(s.radius).toBe('18px');
    expect(s.bg).toBe(probeBg);
  }
});

test("every control shares one left edge, and every label another", async ({ page }) => {
  await selectLocalProvider(page); // so node_rpc's row counts too

  const controlLefts = await page
    .locator(GRID)
    .locator(CONTROLS.join(', '))
    .evaluateAll((els) => els.map((el) => el.getBoundingClientRect().left));
  expect(controlLefts).toHaveLength(6); // provider, node_rpc, use_ipns, gateway, co_pin, credential
  for (const left of controlLefts) expect(Math.abs(left - controlLefts[0])).toBeLessThanOrEqual(1);

  const labelLefts = await page
    .locator(`${GRID} .moss-label`)
    .evaluateAll((els) => els.map((el) => el.getBoundingClientRect().left));
  expect(labelLefts).toHaveLength(6);
  for (const left of labelLefts) expect(Math.abs(left - labelLefts[0])).toBeLessThanOrEqual(1);
});

/* The baseline defect the prototype exposed: a text-less 22px switch has no
   baseline of its own, so the grid's own `align-items: baseline` sinks it
   below the label it names unless `.moss-field--switch` overrides both
   cells to `start` and gives the label a matching 22px line
   (primitives.css, "Row grammar additions"). */
test('toggle switches are 40x22 and centred on their row label', async ({ page }) => {
  for (const key of ['use_ipns', 'co_pin']) {
    const row = `[data-field="${key}"]`;
    const switchBox = await rect(page.locator(`${row} .moss-toggle__switch`));
    expect(switchBox.width).toBeCloseTo(40, 0);
    expect(switchBox.height).toBeCloseTo(22, 0);

    const labelBox = await rect(page.locator(`${row} .moss-label`));
    const switchCenterY = switchBox.top + switchBox.height / 2;
    const labelCenterY = labelBox.top + labelBox.height / 2;
    expect(Math.abs(switchCenterY - labelCenterY)).toBeLessThanOrEqual(2);
  }
});

test('node_rpc hides under pinata and appears once local is picked', async ({ page }) => {
  // The row itself (`.moss-field--inline`) is `display: contents` once
  // revealed — no box of its own, by design (its label/body are the grid's
  // real items) — so `boundingBox()` on the ROW is engine-dependent
  // (chromium reports a zero-area box for a `display:contents` element even
  // once its children paint; webkit does not). `toBeVisible()`/`toBeHidden()`
  // read the cascade instead of a box and agree in both; the literal
  // "boundingBox null" the design asks for is checked on the CONTROL, which
  // always owns a real box (or none, once `[hidden]` forces `display:none`
  // on the whole row, control included).
  const row = page.locator(NODE_RPC_ROW);
  const control = page.locator(`${NODE_RPC_ROW} input`);
  await expect(row).toBeHidden();
  expect(await control.boundingBox()).toBeNull();

  await selectLocalProvider(page);
  await expect(row).toBeVisible();
  expect(await control.boundingBox()).not.toBeNull();
});

/* A run of consecutive fields sharing a `group` draws one heading before
   it, spanning the grid (`grid-column: 1 / -1`) rather than landing in the
   label column `.moss-field--inline`'s `display: contents` would otherwise
   confine a bare heading `<div>` to. */
test('exactly three group headings, each spanning the grid', async ({ page }) => {
  const headings = page.locator(`${GRID} > h3.moss-settings-section-title`);
  await expect(headings).toHaveCount(3);
  await expect(headings).toHaveText(['Provider', 'Publishing', 'Advanced']);

  const gridWidth = (await rect(page.locator(GRID))).width;
  for (const heading of await headings.all()) {
    const width = (await rect(heading)).width;
    expect(Math.abs(width - gridWidth)).toBeLessThanOrEqual(1);
  }
});

/* The manifest's description is drawn every time as a `.moss-field-caption`
   under the control, in the same body column the control itself occupies —
   never only for the fields a plugin happened to also style by hand. */
test('a caption sits below each described control, sharing its left edge', async ({ page }) => {
  await selectLocalProvider(page); // node_rpc has a description too

  for (const key of DESCRIBED_KEYS) {
    const row = `[data-field="${key}"]`;
    const caption = page.locator(`${row} .moss-field-caption`);
    await expect(caption).toHaveCount(1);

    const control = page.locator(row).locator(CONTROLS.join(', ')).first();
    const [controlBox, captionBox] = await Promise.all([rect(control), rect(caption)]);

    expect(Math.abs(captionBox.left - controlBox.left)).toBeLessThanOrEqual(1);
    expect(captionBox.top).toBeGreaterThanOrEqual(controlBox.bottom - 1);
  }
});
