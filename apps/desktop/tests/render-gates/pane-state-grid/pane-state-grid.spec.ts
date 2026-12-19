import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/**
 * RENDER GATE for the editor pane-state blueprint-grid background.
 *
 * The vitest/jsdom unit tests assert DOM structure + the grid lifecycle, but
 * jsdom has NO layout or stacking engine — it cannot prove the canvas actually
 * fills the pane and sits BEHIND the text (the exact class of bug the repo has
 * shipped before). This spec loads the branch's real editor.css against the
 * pane-state DOM and measures geometry + paint order. Run:
 *   npx playwright test -c playwright/pane-state-grid.config.ts
 * (Runs in CI via `pnpm run test:render-gates`; run it by hand on any change
 * to the .moss-pane-state CSS or the pane-state mount.)
 */

const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const tokensCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"),
  "utf8",
);
// editor.css @imports siblings that can't resolve under setContent; the
// pane-state rules live directly in editor.css, so strip the imports and inject
// tokens separately.
const editorCss = readFileSync(
  (import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"),
  "utf8",
).replace(/@import\s+['"][^'"]*['"];/g, "");

const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;background:#faf8f5}#cm{width:380px;height:600px;position:relative}</style>
</head><body>
  <div id="cm">
    <div data-pane-state class="moss-pane-state">
      <canvas id="blueprint-canvas" aria-hidden="true"></canvas>
      <div class="moss-pane-state__inner">
        <h2 class="moss-pane-state__title">Home page</h2>
        <p class="moss-pane-state__desc">This is your site's home.</p>
        <button class="moss-editor-cta moss-pane-state__cta">Create home page</button>
      </div>
    </div>
  </div>
</body></html>`;

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: editorCss });
});

test("blueprint canvas fills the pane", async ({ page }) => {
  const pane = await page.locator(".moss-pane-state").boundingBox();
  const canvas = await page.locator("#blueprint-canvas").boundingBox();
  expect(pane).not.toBeNull();
  expect(canvas).not.toBeNull();
  // Canvas covers the whole pane (≤1px tolerance for sub-pixel rounding).
  expect(Math.abs(canvas!.x - pane!.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(canvas!.y - pane!.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(canvas!.width - pane!.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(canvas!.height - pane!.height)).toBeLessThanOrEqual(1);
});

test("content paints ABOVE the canvas (text on top, not occluded)", async ({ page }) => {
  // Hit-test the title's center: the topmost element there must be the title
  // (or its inner wrapper), never the canvas. This is the stacking guarantee
  // jsdom cannot verify — a wrong z-index would put the canvas on top.
  const titleBox = await page.locator(".moss-pane-state__title").boundingBox();
  expect(titleBox).not.toBeNull();
  const cx = titleBox!.x + titleBox!.width / 2;
  const cy = titleBox!.y + titleBox!.height / 2;
  const topClass = await page.evaluate(
    ([x, y]) => (document.elementFromPoint(x as number, y as number) as HTMLElement | null)?.className ?? "",
    [cx, cy],
  );
  expect(topClass).toContain("moss-pane-state__title");
  expect(topClass).not.toContain("blueprint");

  // And the CTA button is clickable (hit-test resolves to the button, not the
  // canvas) — the grid must never swallow pointer events.
  const btnBox = await page.locator(".moss-pane-state__cta").boundingBox();
  const onButton = await page.evaluate(
    ([x, y]) => (document.elementFromPoint(x as number, y as number) as HTMLElement | null)?.tagName ?? "",
    [btnBox!.x + btnBox!.width / 2, btnBox!.y + btnBox!.height / 2],
  );
  expect(onButton).toBe("BUTTON");
});

test("content stays horizontally centered over the grid", async ({ page }) => {
  const pane = await page.locator(".moss-pane-state").boundingBox();
  const inner = await page.locator(".moss-pane-state__inner").boundingBox();
  const paneCenter = pane!.x + pane!.width / 2;
  const innerCenter = inner!.x + inner!.width / 2;
  expect(Math.abs(innerCenter - paneCenter)).toBeLessThanOrEqual(1);
});
