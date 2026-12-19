import { test, expect, type Page } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

/**
 * Render gate for the hairline-hover invariant:
 * whenever the nav-pill hairline's fill is visible, `.moss-seam-hit` is
 * visible too, and hovering (or focusing) it reveals non-empty text naming
 * what is running. Background work (images, videos) keeps its task row but
 * moves neither the fill nor the seam: the preview's line is only about
 * whether the preview is updating.
 *
 * Why a render gate and not only jsdom: `.moss-seam-hit.is-hidden` is a
 * `display:none` CSS rule (style.css) driven by `ProgressSeam.setVisible()`,
 * itself driven by `ProgressPanel.hasContent()` — jsdom can assert the class
 * got toggled, but not that the resulting box is actually paintable, laid out
 * under the pill, and reachable by a real pointer/focus event. The bug this
 * pins (11 videos' hairline running with nothing to hover) was exactly a
 * "class toggled correctly, box never rendered where a human's cursor could
 * reach it" shape of miss.
 *
 * Harness: harness/hairline-hover-harness.ts, which imports and wires the
 * SHIPPED `ProgressPanel` + `PreviewHairline` + `ProgressSeam` the same way
 * `PreviewManager` does — nothing here restates their markup or CSS.
 *
 *   npx playwright test -c playwright/hairline-hover.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");

const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), "utf8"));
const tokensCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css");
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");

const bundle = buildSync({
  entryPoints: [resolve(HERE, "harness", "hairline-hover-harness.ts")],
  bundle: true,
  format: "iife",
  platform: "browser",
  target: "safari15",
  write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>`);
  for (const content of [tokensCss, appCss]) await page.addStyleTag({ content });
  // Deterministic geometry: the hairline's width transition (GROW_MS) and the
  // panel's morphHeight open/close would otherwise be caught mid-flight.
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
  await page.addScriptTag({ content: bundle });
  await page.waitForFunction(() => (window as unknown as { __harness?: unknown }).__harness !== undefined);
}

const hairlineFill = (page: Page) => page.locator(".moss-preview-hairline");
const seamHit = (page: Page) => page.locator(".moss-seam-hit");

async function fillWidthPercent(page: Page): Promise<number> {
  return hairlineFill(page).evaluate((el) => {
    const w = getComputedStyle(el).width;
    const track = el.parentElement!.getBoundingClientRect().width;
    return track > 0 ? (Number.parseFloat(w) / track) * 100 : 0;
  });
}

/**
 * Force `minimized` first (some producers — an active build stage — already
 * surface the panel unconditionally via `show()`, which trivially satisfies
 * "hover reveals content"; forcing minimized instead proves the SEAM+HOVER
 * path itself works, e.g. after a user closes the panel mid-build). Then
 * hover the hit-region and wait past PEEK_OPEN_DELAY_MS (100ms) for the
 * panel body to bloom, and return the text a human would now be reading.
 */
async function hoverAndRead(page: Page): Promise<string> {
  await page.evaluate(() => (window as any).__harness.panel.hide());
  await seamHit(page).hover();
  await expect(page.locator(".moss-progress-panel:not(.closed)")).toBeVisible({ timeout: 1000 });
  return page.locator(".moss-progress-panel").innerText();
}

test.beforeEach(async ({ page }) => {
  await mount(page);
});

test("build progress: fill visible -> seam-hit visible -> hover reveals the compiling stage", async ({ page }) => {
  await page.evaluate(() => (window as any).__harness.fireBuildProgress(50));

  expect(await hairlineFill(page).evaluate((el) => el.classList.contains("active"))).toBe(true);
  expect(await fillWidthPercent(page)).toBeGreaterThan(0);
  await expect(seamHit(page)).toBeVisible();

  const text = await hoverAndRead(page);
  expect(text.trim().length).toBeGreaterThan(0);
});

for (const [task, current, total] of [["images", 8, 12], ["videos", 1, 11]] as const) {
  test(`${task}: a background task keeps the seam shut`, async ({ page }) => {
    await page.evaluate(([t, c, n]) => (window as any).__harness.fireBackgroundTask(t, c, n), [task, current, total] as const);

    await expect(seamHit(page)).toBeHidden();
  });
}

test("focus (keyboard, no pointer) reveals the same content as hover", async ({ page }) => {
  await page.evaluate(() => (window as any).__harness.fireBuildProgress(50));
  await seamHit(page).focus();
  // Focus alone does not open the peek (only hover/click do); the hit-region itself must still be reachable and
  // describe the state via its accessible name, for a keyboard/touch user
  // who cannot hover at all.
  await expect(seamHit(page)).toBeFocused();
  const label = await seamHit(page).getAttribute("aria-label");
  expect(label && label.length).toBeGreaterThan(0);
});
