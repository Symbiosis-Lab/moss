import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root

/**
 * RENDER GATE for the editor content spine — the left edge shared by the
 * leftmost chip (chip bar), the CM6 body text, and the breadcrumb.
 *
 * The reference is the leftmost chip's pill edge (`.chip-bar` padding-inline-
 * start = 16px), which coincides with the macOS traffic lights. The design
 * intent:
 *   - CM6 body text (`.cm-line`) sits at spine + hang gutter in BOTH window modes
 *     (its inset is fullscreen-agnostic), and its right inset matches.
 *   - The breadcrumb's first glyph aligns to the 16px spine in FULLSCREEN
 *     (where the traffic lights are hidden). Windowed, it stays pushed right to
 *     clear the traffic lights (traffic-light-inset 76px + --ft-base 8px = 84px).
 *
 * The fullscreen breadcrumb shift rides on `--ft-base` (the per-seg content
 * inset), NOT `--moss-traffic-light-inset` — that token stays semantically 0 in
 * fullscreen (see fullscreen-inset.spec.ts) and is read by file-tree.ts's spine
 * allocator. Bumping --ft-base keeps the breadcrumb strip, tree rows, and
 * connector rail coupled (all add --ft-base on top of --ft-tl).
 *
 * jsdom is blind to var()/computed geometry, so this loads the real CSS in
 * WebKit (the moss webview engine) + Chromium.
 *
 *   npx playwright test -c playwright/content-alignment.config.ts
 */

const SPINE = 16; // px — chip pill edge == fullscreen breadcrumb glyph (pane chrome)
// The hang gutter (--moss-editor-hang-gutter = 1.5 x the 17px reading size) is
// folded into the reading inset for every text consumer: below the
// measure threshold CM6 text, the inline title and the quote bar sit at
// spine + gutter, so a hung prefix always has margin room to their left.
const GUTTER = 1.5 * 17;
const INSET = SPINE + GUTTER;
// 76 (traffic-light-inset) + 8 (--ft-base) windowed. --moss-traffic-light-inset
// itself only resolves to 76px under body.own-titlebar — the FIXTURE
// carries that class so "windowed" here means real macOS, matching every other
// gate in this suite (fullscreen-inset.spec.ts, breadcrumb-nav-clearance.spec.ts).
const WINDOWED_BC = 84;

const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
// editor-tokens.css defines --moss-editor-spine / --moss-editor-measure, which
// the inset's max() is built from. stripImports() drops the @import that would
// pull it in, so it MUST be injected by hand: without it the inset is invalid at
// computed-value time and every measurement here silently reads 0 (or a
// declaration's own fallback), which is how this gate sat red unnoticed.
const editorTokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css"), "utf8");
const editorCss = stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), "utf8"));
const fileTreeCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"), "utf8");
// cm-live-preview.css is gone; the blockquote bar rule this
// gate exercises (`.cm-lp-blockquote` + its `::before`) lives in
// cm-markdown-style.css.
const markdownStyleCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-markdown-style.css"), "utf8");

// The editor column: nav-grid (breadcrumb), chip bar, and CM6 are all full-width
// children of .moss-editor, so their content-left values are directly comparable.
// #editor-heading is placed inside .cm-scroller to mirror the RUNTIME DOM (the
// heading is moved into the scroller at mount, per editor.css) — in the static
// editor.html it's a sibling of .moss-editor-cm, but nothing in either chain adds
// a horizontal inset, and --moss-editor-line-inset is defined on the shared
// .moss-editor ancestor, so its left edge is the same in both positions.
// CM6's runtime base theme is NOT injected here. That is safe for the SPINE
// question only because the pane is narrower than the reading measure: below
// that threshold `--moss-editor-line-inset` resolves to the flat spine, so the
// shrink-wrapped `.cm-content` CM6's `align-items: flex-start !important`
// produces changes nothing. It is NOT generally safe — a percentage inset
// measured against that box is exactly what editor-measure.spec.ts exists to
// pin, and that fixture injects the base theme.
//
// The pane width is set by the VIEWPORT, not by the fixture: editor.css's own
// `.moss-editor { width: 100% }` is injected after this <style> at equal
// specificity, so a width declared here loses. 420px is a split-action-panel
// width, deliberately under the ~714px measure — this gate is about the spine,
// and the spine is what the inset resolves to there. Wider, the measure cap
// engages and the text column centres instead: correct behaviour, different
// contract (editor-measure.spec.ts).
const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;background:#faf8f5}</style></head><body class="own-titlebar">
  <div class="moss-editor" id="moss-editor-root">
    <div class="nav-surface"><div class="nav-grid" id="nav-grid">
      <div class="nav-bc-strip"><span class="seg bc" id="bc-seg"><span class="seg-name">home</span></span></div>
    </div></div>
    <div class="chip-bar"><div class="chip-track"><span class="chip" id="first-chip"><span class="chip-key">status</span></span></div></div>
    <div class="moss-editor-cm" id="moss-editor-cm">
      <div class="cm-editor"><div class="cm-scroller">
        <div class="editor-heading" id="editor-heading">The Title</div>
        <div class="cm-content">
          <div class="cm-line" id="cm-line">Body text of the article.</div>
          <div class="cm-line cm-lp-blockquote" id="bq-line">A quoted line.</div>
        </div>
      </div></div>
    </div>
  </div>
</body></html>`;

const measure = (page: import("@playwright/test").Page) =>
  page.evaluate(() => {
    const rectLeft = (sel: string) =>
      document.querySelector(sel)!.getBoundingClientRect().left;
    const padPx = (sel: string, prop: string) =>
      parseFloat(getComputedStyle(document.querySelector(sel)!).getPropertyValue(prop));

    // Content-left of each element (absolute, same container origin):
    const chipLeft = rectLeft("#first-chip"); // pill box left = chip-bar padding
    const cmTextLeft = rectLeft("#cm-line") + padPx("#cm-line", "padding-left");
    const headingTextLeft = rectLeft("#editor-heading") + padPx("#editor-heading", "padding-left");
    const seg = document.querySelector("#bc-seg")!;
    const bcGlyphLeft =
      seg.getBoundingClientRect().left + padPx("#bc-seg", "padding-inline-start");

    return {
      chipLeft: Math.round(chipLeft),
      cmTextLeft,
      headingTextLeft,
      cmPadRight: padPx("#cm-line", "padding-right"),
      bcGlyphLeft: Math.round(bcGlyphLeft),
      // Strip padding must stay at the raw traffic-light inset (the shift rides
      // on --ft-base, inside the seg) — guards the fullscreen-inset.spec contract.
      stripInset: Math.round(padPx(".nav-bc-strip", "padding-inline-start")),
    };
  });

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 800 });
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: editorTokensCss });
  await page.addStyleTag({ content: editorCss });
  await page.addStyleTag({ content: fileTreeCss });
  await page.addStyleTag({ content: markdownStyleCss });
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
});

test("chip pill sits at the 16px spine (the reference)", async ({ page }) => {
  const m = await measure(page);
  expect(m.chipLeft).toBe(SPINE);
});

test("windowed: CM6 text aligns to the chip spine; breadcrumb stays clear of traffic lights", async ({ page }) => {
  const m = await measure(page);
  expect(m.cmTextLeft).toBeCloseTo(INSET, 1);
  expect(m.headingTextLeft).toBeCloseTo(INSET, 1); // inline title shares the body's left edge
  expect(m.cmPadRight).toBeCloseTo(INSET, 1); // right inset matches the left
  // Breadcrumb is deliberately pushed right to clear the traffic lights.
  expect(m.bcGlyphLeft).toBe(WINDOWED_BC);
  expect(m.bcGlyphLeft).toBeGreaterThan(m.chipLeft);
  expect(m.stripInset).toBe(76);
});

test("blockquote bar sits on the body edge; its text indents a fixed 12px past it", async ({ page }) => {
  const geom = await page.evaluate(() => {
    const bq = document.querySelector("#bq-line")!;
    const barLeft = parseFloat(getComputedStyle(bq, "::before").left); // bar pinned to content edge
    const textLeft = parseFloat(getComputedStyle(bq).paddingLeft); // quote text inset
    return { barLeft, textLeft };
  });
  expect(geom.barLeft).toBeCloseTo(INSET, 1); // bar on the body-text edge (tracks --moss-editor-line-inset)
  expect(geom.textLeft).toBeCloseTo(INSET + 12, 1); // 12px indent past the bar, tracked off the same var
});

test("fullscreen: the breadcrumb glyph aligns to the chip spine; CM6 text stays at spine + gutter", async ({ page }) => {
  await page.evaluate(() => document.body.classList.add("fullscreen-mode"));
  const m = await measure(page);
  expect(m.chipLeft).toBe(SPINE); // unchanged
  expect(m.cmTextLeft).toBeCloseTo(INSET, 1); // its inset is fullscreen-agnostic
  expect(m.bcGlyphLeft).toBe(SPINE); // the fix: was 8px (0 inset + 8 base)
  expect(m.bcGlyphLeft).toBe(m.chipLeft);
  // The traffic-light token itself still collapses to 0 (semantics preserved).
  expect(m.stripInset).toBe(0);
});
