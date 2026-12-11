import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root

/**
 * RENDER GATE for the consolidated traffic-light inset (--moss-traffic-light-inset).
 *
 * jsdom is blind to computed layout and to var()/custom-property resolution, so
 * this loads the branch's REAL tokens.css + style.css (shell) + editor.css +
 * file-tree.css + email-composer.css against the real class names and measures:
 *   1. windowed: shell spacer, editor breadcrumb, composer titlebar all inset by
 *      the token; the Edit button sits at the spacer edge.
 *   2. fullscreen (body.fullscreen-mode): all three collapse to 0 — including the
 *      composer titlebar, which mounts in #moss-editor-cm (a SIBLING of #nav-grid)
 *      and would stay stuck at 76px if it read the .nav-grid-scoped --ft-tl alias.
 *   3. getComputedStyle(navGrid).getPropertyValue('--moss-traffic-light-inset') is
 *      a CONCRETE px in both modes — the exact contract file-tree.ts's readPxVar
 *      (parseFloat) depends on; an aliased var() would return "var(...)" → NaN.
 *
 *   npx playwright test -c playwright/fullscreen-inset.config.ts
 */

const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
const shellCss = stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8"));
const editorCss = stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), "utf8"));
const fileTreeCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"), "utf8");
const composerCss = readFileSync(resolve(ROOT, "app/editor/email-composer.css"), "utf8");

const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;background:#faf8f5}</style></head><body class="own-titlebar">
  <!-- Shell titlebar (style.css) -->
  <div class="moss-titlebar">
    <div class="moss-titlebar-traffic-light-space"></div>
    <button id="moss-edit-button" type="button">edit</button>
  </div>
  <!-- Editor webview surface (editor.css + file-tree.css) -->
  <div class="moss-editor" id="moss-editor-root">
    <div class="nav-surface" id="nav-surface">
      <div class="nav-grid" id="nav-grid">
        <div class="nav-bc-strip"><span class="seg bc">home</span></div>
      </div>
    </div>
    <!-- Composer mounts here: SIBLING of #nav-grid (email-composer.css) -->
    <div class="moss-editor-cm" id="moss-editor-cm">
      <header class="moss-composer__titlebar">
        <div class="moss-composer__titlebar-spacer"></div>
        <div class="moss-composer__titlebar-actions">
          <button type="button" class="moss-composer__btn moss-composer__btn--secondary" data-action="send-test">Send test</button>
          <button type="button" class="moss-composer__btn moss-composer__btn--primary" data-action="send-now">Send → 1,284</button>
        </div>
      </header>
    </div>
  </div>
</body></html>`;

const measure = (page: import("@playwright/test").Page) =>
  page.evaluate(() => {
    const px = (sel: string, prop: string) =>
      Math.round(parseFloat(getComputedStyle(document.querySelector(sel)!).getPropertyValue(prop)));
    const grid = document.querySelector("#nav-grid")!;
    const titlebar = getComputedStyle(document.querySelector(".moss-titlebar")!);
    return {
      spacerWidth: px(".moss-titlebar-traffic-light-space", "width"),
      spacerDisplay: getComputedStyle(document.querySelector(".moss-titlebar-traffic-light-space")!).display,
      breadcrumbInset: px(".nav-bc-strip", "padding-inline-start"),
      composerInset: px(".moss-composer__titlebar", "padding-inline-start"),
      editBtnLeft: Math.round(document.querySelector("#moss-edit-button")!.getBoundingClientRect().left),
      titlebarPadLeft: Math.round(parseFloat(titlebar.paddingLeft)),
      // The exact value file-tree.ts reads — must be a concrete px, not "var(...)".
      jsToken: getComputedStyle(grid).getPropertyValue("--moss-traffic-light-inset").trim(),
    };
  });

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: shellCss });
  await page.addStyleTag({ content: editorCss });
  await page.addStyleTag({ content: fileTreeCss });
  await page.addStyleTag({ content: composerCss });
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
});

test("windowed: shell spacer, breadcrumb, and composer all share one non-zero inset", async ({ page }) => {
  const m = await measure(page);
  expect(m.spacerWidth).toBeGreaterThan(0);
  // One token → all three surfaces share the exact same inset value.
  expect(m.breadcrumbInset).toBe(m.spacerWidth);
  expect(m.composerInset).toBe(m.spacerWidth);
  // Concrete px for the JS spine allocator (file-tree.ts readPxVar/parseFloat).
  expect(m.jsToken).toMatch(/^\d+px$/);
});

test("fullscreen: breadcrumb + composer insets collapse to 0 (incl. composer outside .nav-grid)", async ({ page }) => {
  await page.evaluate(() => document.body.classList.add("fullscreen-mode"));
  const m = await measure(page);
  expect(m.breadcrumbInset).toBe(0);
  expect(m.composerInset).toBe(0); // the blocker: sibling subtree must still collapse
  expect(m.jsToken).toBe("0px"); // concrete 0px, not "var(...)" → readPxVar gets 0
  // Shell spacer is REMOVED (display:none), not merely width:0 — .moss-titlebar has
  // gap:8px, so a 0-width flex item would leave an 8px gap and shift the Edit button.
  expect(m.spacerDisplay).toBe("none");
});

test("non-macOS (body:not(.own-titlebar)): breadcrumb + composer insets collapse to 0", async ({ page }) => {
  await page.evaluate(() => document.body.classList.remove("own-titlebar"));
  const m = await measure(page);
  expect(m.spacerDisplay).toBe("none");
  expect(m.breadcrumbInset).toBe(0);
  expect(m.composerInset).toBe(0); // the blocker: sibling subtree must still collapse
  expect(m.jsToken).toBe("0px"); // concrete 0px, not "var(...)" → readPxVar gets 0
});

test("Windows (body.own-titlebar.controls-trailing): inset still 0px not 76px", async ({ page }) => {
  await page.evaluate(() => {
    document.body.classList.add("controls-trailing");
  });
  const m = await measure(page);
  // Windows owns a titlebar but controls sit trailing (right), so the 76px
  // macOS inset is not needed — the token resolves 0px via the
  // body.own-titlebar.controls-trailing override (tokens.css).
  expect(m.jsToken).toBe("0px");
  // THE BLOCKER: own-titlebar alone (unchanged) still shows the spacer, so
  // once Windows carries own-titlebar too it needs its OWN display:none
  // override the same way fullscreen-mode gets one (line ~101 above) — a
  // 0-width flex item still eats .moss-titlebar's gap:8px and shifts the Edit
  // button right by 8px on every Windows window, with no caption to justify the
  // gap.
  expect(m.spacerDisplay).toBe("none");
});

test("entering fullscreen moves BOTH the Edit button and the breadcrumb to the left edge", async ({ page }) => {
  const windowed = await measure(page);
  await page.evaluate(() => document.body.classList.add("fullscreen-mode"));
  const full = await measure(page);
  // Edit button returns to the titlebar's content edge (spacer + its gap both gone).
  expect(full.editBtnLeft).toBe(full.titlebarPadLeft);
  expect(full.editBtnLeft).toBeLessThan(windowed.editBtnLeft);
  // Breadcrumb content origin moves left by the full reserved inset.
  expect(full.breadcrumbInset).toBeLessThan(windowed.breadcrumbInset);
});

// Composer-only chrome: the composer's titlebar IS the panel's bar. The editor
// hides #nav-surface on the compose path (hideBreadcrumbForComposer), so the
// titlebar must start at the top of the panel and Send test / Send must fit
// beside the traffic-light inset at the narrowest panel width.
for (const width of [690, 480]) {
  test(`composer titlebar is the only bar and its buttons fit at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 600 });
    await page.evaluate(() => {
      document.querySelector<HTMLElement>("#nav-surface")!.style.display = "none";
    });
    const m = await page.evaluate(() => {
      const r = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
      const bar = r(".moss-composer__titlebar");
      const a = r('[data-action="send-test"]');
      const b = r('[data-action="send-now"]');
      return {
        barTop: bar.top - r("#moss-editor-root").top,
        barRight: bar.right,
        testRight: a.right,
        nowLeft: b.left,
        nowRight: b.right,
        testLeft: a.left,
        testHeight: a.height,
        insetEdge: parseFloat(getComputedStyle(document.querySelector(".moss-composer__titlebar")!).paddingInlineStart),
      };
    });
    expect(m.barTop).toBeLessThanOrEqual(1);
    expect(m.testLeft).toBeGreaterThanOrEqual(m.insetEdge); // clears the traffic lights
    expect(m.nowLeft - m.testRight).toBeGreaterThanOrEqual(4); // not touching
    expect(m.nowRight).toBeLessThanOrEqual(m.barRight); // not clipped
    expect(m.testHeight).toBeLessThan(40); // labels did not wrap onto two lines
  });
}
