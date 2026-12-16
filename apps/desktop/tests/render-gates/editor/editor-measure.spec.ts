import { test, expect } from "../../support/browser-test";
import { pngRows } from "./harness/png";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root

/**
 * RENDER GATE for the editor reading measure (--moss-editor-measure) and the
 * derived inset (--moss-editor-line-inset).
 *
 * The inset is `max(spine + hang gutter, (100% - measure) / 2)`. Two properties
 * carry the whole design and neither is observable in jsdom (no calc()/max()
 * resolution, no layout):
 *
 *   1. INERT BELOW THRESHOLD. At split-action-panel widths the max() must
 *      resolve to exactly spine + hang gutter (the room a hung prefix needs).
 *   2. CAPPED ABOVE THRESHOLD. At full-width / document-mode widths the text
 *      column must stop at the measure and centre, rather than running the full
 *      pane.
 *
 * Also pinned: the three surfaces that share the inset (chip bar, inline title,
 * `.cm-line`) stay MUTUALLY aligned at both widths. They resolve `100%` against
 * three different containing blocks, so a future change that reparents any of
 * them onto a narrower ancestor breaks alignment silently — this is the gate.
 *
 * And: `.cm-content` must stay FULL WIDTH. The inset deliberately lives on
 * `.cm-line` so selection/active-line paint full-bleed and the zero-height
 * comment gutter keeps its glyph coordinates. A future "simplification" to
 * `max-width` + `margin-inline:auto` on `.cm-content` would pass a naive
 * text-width check while breaking both — asserted explicitly below.
 *
 *   npx playwright test -c playwright/editor-measure.config.ts
 */

const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
const editorTokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css"), "utf8");
const editorCss = stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), "utf8"));
// cm-live-preview.css is gone; the `.cm-lp-h1` rule this gate
// exercises lives in cm-markdown-style.css.
const markdownStyleCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-markdown-style.css"), "utf8");
// Through the package's own export, not its path on disk.
const shortcodeCss = readFileSync(
  createRequire(import.meta.url).resolve("@symbiosis-lab/moss-syntax/cm6/cm-shortcode-block.css"),
  "utf8",
);

/** Mirrors the real DOM: the chip bar and the heading are moved INTO
 *  .cm-scroller at mount time (siblings preceding .cm-content, chip bar
 *  first), so both resolve 100% against the scroller, while .cm-line
 *  resolves against .cm-content. */
const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;background:#f6f7f9}</style></head><body>
  <div class="moss-editor" id="moss-editor-root">
    <div class="moss-editor-cm" id="moss-editor-cm">
      <div class="cm-editor">
        <div class="cm-scroller">
          <div class="chip-bar" id="chip-bar"><span class="chip">draft</span></div>
          <div class="editor-heading" id="editor-heading">A title</div>
          <div class="cm-content">
            <div class="cm-line">body text</div>
            <div class="cm-line"><span class="cm-lp-h1" id="lp-h1">An H1</span></div>
          </div>
        </div>
      </div>
    </div>
  </div>
</body></html>`;

/**
 * The layout declarations CM6 injects for `.cm-scroller` / `.cm-content`
 * (@codemirror/view baseTheme). They are `!important`, and reproducing them is
 * the whole point of this fixture: without them `.cm-content` is an ordinary
 * block that fills the pane for free, and the gate proves nothing about the
 * real editor. With them the content box shrink-wraps unless something opts it
 * back into stretching — which is what makes a percentage inset on `.cm-line`
 * collapse to the bare spine on a document whose longest line is short.
 */
const CM6_BASE_THEME = `
  .cm-scroller { display: flex !important; align-items: flex-start !important;
                 font-family: monospace; line-height: 1.4; height: 100%; overflow-x: auto; }
  .cm-content { display: block; flex-grow: 2; flex-shrink: 0; box-sizing: border-box;
                margin: 0; white-space: break-spaces; word-wrap: break-word;
                min-height: 100%; padding: 4px 0; outline: none; }
`;

const SPINE = 16;
// spine + --moss-editor-hang-gutter (1.5 x the 17px reading size): the floor of the inset.
const FLOOR = SPINE + 1.5 * 17;

const measure = (page: import("@playwright/test").Page) =>
  page.evaluate(() => {
    const el = (sel: string) => document.querySelector(sel)! as HTMLElement;
    const padLeft = (sel: string) => parseFloat(getComputedStyle(el(sel)).paddingLeft);
    const contentBox = (sel: string) => {
      const n = el(sel);
      const cs = getComputedStyle(n);
      const r = n.getBoundingClientRect();
      return {
        left: r.left + parseFloat(cs.paddingLeft),
        right: r.right - parseFloat(cs.paddingRight),
      };
    };
    return {
      rootWidth: el(".moss-editor").getBoundingClientRect().width,
      lineInset: padLeft(".cm-line"),
      headingInset: padLeft(".editor-heading"),
      chipInset: parseFloat(getComputedStyle(el(".chip-bar")).paddingInlineStart),
      // Text column edges, as actually painted.
      lineBox: contentBox(".cm-line"),
      headingBox: contentBox(".editor-heading"),
      chipBox: contentBox(".chip-bar"),
      // .cm-content must remain the full pane width (gutter + full-bleed highlight).
      contentWidth: el(".cm-content").getBoundingClientRect().width,
      cmWidth: el(".moss-editor-cm").getBoundingClientRect().width,
    };
  });

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: editorTokensCss });
  await page.addStyleTag({ content: CM6_BASE_THEME });
  await page.addStyleTag({ content: editorCss });
  await page.addStyleTag({ content: markdownStyleCss });
  await page.addStyleTag({ content: shortcodeCss });
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
});

test("narrow (split action panel): inset resolves to exactly spine + hang gutter", async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 800 });
  const m = await measure(page);
  // Below the measure threshold the max() must pick spine + hang gutter (the
  // gutter is folded in for every consumer).
  expect(m.lineInset).toBeCloseTo(FLOOR, 1);
  expect(m.headingInset).toBeCloseTo(FLOOR, 1);
  expect(m.chipInset).toBeCloseTo(FLOOR, 1);
});

test("wide (full-width / document mode): text column is capped, not full-bleed", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  const m = await measure(page);

  // The cap engaged: the inset grew well past the spine.
  expect(m.lineInset).toBeGreaterThan(SPINE * 4);

  // The painted text column equals the measure (42 x 1.0625rem = 714px), NOT
  // the pane. Before this fix the column was rootWidth - 32 = 1568px.
  const columnWidth = m.lineBox.right - m.lineBox.left;
  expect(columnWidth).toBeCloseTo(714, 0);
  expect(columnWidth).toBeLessThan(m.rootWidth / 2);

  // ...and it is centred.
  const leftGap = m.lineBox.left;
  const rightGap = m.rootWidth - m.lineBox.right;
  expect(Math.abs(leftGap - rightGap)).toBeLessThan(2);
});

test("inline title and body share one reading column at both widths", async ({ page }) => {
  for (const width of [420, 1600]) {
    await page.setViewportSize({ width, height: 900 });
    const m = await measure(page);
    // Two different containing blocks (.cm-scroller for the heading, .cm-content
    // for the line) must still resolve to the same content edges — this is what
    // makes the title read as the article's first line rather than a banner.
    expect(Math.abs(m.headingBox.left - m.lineBox.left)).toBeLessThan(1);
    expect(Math.abs(m.headingBox.right - m.lineBox.right)).toBeLessThan(1);
  }
});

test("chip bar is content: it follows the measure with the reading column", async ({ page }) => {
  // The chip bar rides
  // inside the CM scroller as document content — frontmatter above the H1 —
  // so it takes the same inset as the title and body and centres with them
  // on a wide window. (A bar that stays left while the text centres would now read as a
  // stray toolbar floating over the margin.)
  await page.setViewportSize({ width: 420, height: 900 });
  const narrow = await measure(page);
  expect(narrow.chipInset).toBeCloseTo(FLOOR, 1); // below threshold: inset = spine + hang gutter
  expect(Math.abs(narrow.chipBox.left - narrow.lineBox.left)).toBeLessThan(1);

  await page.setViewportSize({ width: 1600, height: 900 });
  const wide = await measure(page);
  expect(wide.chipInset).toBeGreaterThan(SPINE * 4); // the cap engaged for the chips too
  expect(Math.abs(wide.chipBox.left - wide.lineBox.left)).toBeLessThan(1);
  expect(Math.abs(wide.chipBox.right - wide.lineBox.right)).toBeLessThan(1);
});

test("the inline title is the document's H1: same face, same size, one voice", async ({ page }) => {
  // Regression guard for the surface disagreeing with itself. The title used to
  // hardcode a Georgia serif stack at a flat 24px while the body rendered in the
  // UI sans — two voices — and 24px is SMALLER than `.cm-lp-h1` (1.75em of the
  // 17px reading size = 29.75px), so the document's title was visually
  // subordinate to the first `#` heading under it. Both now derive from
  // --moss-editor-reading-font / --moss-editor-reading-size.
  await page.setViewportSize({ width: 1600, height: 900 });
  const t = await page.evaluate(() => {
    const cs = (sel: string) => getComputedStyle(document.querySelector(sel)! as HTMLElement);
    return {
      headingFont: cs(".editor-heading").fontFamily,
      headingSize: parseFloat(cs(".editor-heading").fontSize),
      bodyFont: cs(".cm-line").fontFamily,
      h1Size: parseFloat(cs(".cm-lp-h1").fontSize),
    };
  });
  expect(t.headingFont).toBe(t.bodyFont);
  expect(t.headingFont).not.toMatch(/Georgia/i);
  expect(t.headingFont).toMatch(/sans-serif$/);
  expect(t.headingSize).toBeCloseTo(t.h1Size, 1);
  expect(t.headingSize).toBeCloseTo(29.75, 1);
});

/**
 * Every block tint / rule that backs TEXT must end where the text column ends.
 *
 * A `.cm-line` box spans the whole pane — the reading inset is the line's own
 * padding — so `background` or `border-bottom` on the line, or an inset ::before
 * with `right: 0`, paints full-bleed. Below the measure threshold that is
 * invisible (the inset is a flat 16px, so the overhang is 16px). Above it the
 * inset is ~440px on a 1600px pane, and a grid block's grey wash then runs 440px
 * past its own last glyph while a legacy `---` divider's warm marker draws a
 * bar across the entire window. Which is why this test is wide-only and lives in an engine:
 * jsdom resolves neither the `max()` inset nor a pseudo-element's used box.
 */
// No block line but the legacy divider paints a ::before of its own.
const COLUMN_BACKED = ["#sc-legacy-divider", "#callout"];
// The block's own lines paint the shade, the rails and the divider rule as layers of their own background.
const LINE_PAINTED = ["#sc-body", "#sc-fence", "#sc-divider"];

/** One decorated `.cm-line` per shape, appended rather than baked into FIXTURE:
 *  the extra rows overflow the scroller and WebKit's 6px scrollbar would shift
 *  every measurement the tests above make. */
const addDecoratedLines = (page: import("@playwright/test").Page) =>
  page.evaluate(() => {
    document.querySelector(".cm-content")!.insertAdjacentHTML(
      "beforeend",
      `<div class="cm-line cm-sc-line cm-sc-line-body cm-sc-rail cm-sc-shaded" style="--sc-depth:1;--sc-shade:1;--sc-from:1" id="sc-body">grid cell text</div>
       <div class="cm-line cm-sc-line cm-sc-line-divider cm-sc-rail cm-sc-shaded" style="--sc-depth:1;--sc-shade:1;--sc-from:1" id="sc-divider">+++</div>
       <div class="cm-line cm-sc-line cm-sc-line-fence cm-sc-rail cm-sc-shaded" style="--sc-depth:1;--sc-shade:1;--sc-from:1" id="sc-fence">:::</div>
       <div class="cm-line cm-sc-line cm-sc-line-fence cm-sc-rail" style="--sc-depth:1;--sc-shade:0;--sc-from:0" id="sc-bare-fence">:::</div>
       <div class="cm-line cm-sc-line cm-sc-line-legacy-divider cm-sc-rail cm-sc-shaded" style="--sc-depth:1;--sc-shade:1;--sc-from:1" id="sc-legacy-divider">---</div>
       <div class="cm-line cm-callout-block cm-callout-info" id="callout">a callout line</div>`,
    );
  });

test("block tints and rules stop at the reading column, on BOTH sides", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await addDecoratedLines(page);
  const rows = await page.evaluate((sels) => {
    const px = (v: string) => Math.round(parseFloat(v));
    return sels.map((sel) => {
      const line = document.querySelector(sel)! as HTMLElement;
      const before = getComputedStyle(line, "::before");
      return {
        sel,
        pad: px(getComputedStyle(line).paddingLeft),
        left: px(before.left),
        right: px(before.right),
        // The tint/rule must live on the pseudo — never on the line box.
        lineBg: getComputedStyle(line).backgroundColor,
        lineBorderBottom: px(getComputedStyle(line).borderBottomWidth),
        lineBorderLeft: px(getComputedStyle(line).borderLeftWidth),
      };
    });
  }, [...LINE_PAINTED, ...COLUMN_BACKED]);

  // The column inset, read off a plain shortcode line (the CSS var itself
  // computes to an unresolved max() expression).
  const inset = rows.find((r) => r.sel === "#sc-body")!.pad;
  expect(inset, "measure cap must be engaged for this to mean anything")
    .toBeGreaterThan(SPINE * 4);
  for (const r of rows) {
    expect(r.pad, `${r.sel}: text inset`).toBe(inset + (r.sel === "#callout" ? 12 : 0));
    expect(r.lineBg, `${r.sel}: the line's own background colour is clear; fills are layers`)
      .toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
    expect(r.lineBorderBottom, `${r.sel}: no rule on the full-width line box`).toBe(0);
    expect(r.lineBorderLeft, `${r.sel}: no bar on the full-width line box`).toBe(0);
    if (!COLUMN_BACKED.includes(r.sel)) continue;
    if (r.sel === "#callout") expect(r.left, `${r.sel}: ::before left edge`).toBe(inset);
    else expect([r.left < inset - 20, r.left >= inset - 70], `${r.sel}: ::before starts at its block's rail, left of the text and near it`).toEqual([true, true]);
    expect(r.right, `${r.sel}: ::before right edge — was 0 (full-bleed)`).toBe(inset);
    // A callout's text clears its 3px bar by 12px while the bar and tint stay pinned to the column.
  }
});

test("the shade and the divider rule of a block line end 8px past the reading column and start at their own rail on the left", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await addDecoratedLines(page);
  for (const sel of LINE_PAINTED) {
    const line = page.locator(sel);
    const box = (await line.boundingBox())!;
    const inset = await line.evaluate((el) => parseFloat(getComputedStyle(el).paddingLeft));
    const bg = pngRows(await page.screenshot({ scale: 'css', clip: { x: 0, y: box.y + 0.5, width: 1600, height: 1 } }));
    const painted = Array.from({ length: bg.w }, (_, x) => x).filter((x) => bg.px(x, 0).join() !== bg.px(1599, 0).join());
    expect(painted.length, `${sel}: paints something`).toBeGreaterThan(0);
    expect(Math.abs(painted.at(-1)! + 1 - (box.x + box.width - inset + 8)), `${sel}: the right edge is 8px past the column's (line ${box.x}..${box.x + box.width}, inset ${inset}, painted ${painted[0]}..${painted.at(-1)})`).toBeLessThanOrEqual(1);
    expect(painted[0], `${sel}: starts left of the text, at its rail`).toBeLessThan(inset - 20);
  }
});

test("the legacy-divider bar and the callout bar are drawn on the inset pseudo; a nameless block's fence paints nothing of its own", async ({ page }) => {
  // The shapes the previous test only proves ABSENT from the line box: they
  // must still be painted, and painted inside the column. A nameless block's
  // fence is the opposite claim: no shade of its own, so no ::before.
  await page.setViewportSize({ width: 1600, height: 900 });
  await addDecoratedLines(page);
  const g = await page.evaluate(() => {
    const before = (sel: string) =>
      getComputedStyle(document.querySelector(sel)!, "::before");
    return {
      fenceContent: before("#sc-bare-fence").content,
      dividerRule: getComputedStyle(document.querySelector("#sc-divider")!).backgroundImage.includes("repeating-linear-gradient(90deg"),
      dividerPseudo: before("#sc-divider").content,
      legacyBar: Math.round(parseFloat(before("#sc-legacy-divider").borderLeftWidth)),
      legacyTint: before("#sc-legacy-divider").backgroundColor,
      calloutBar: Math.round(parseFloat(before("#callout").borderLeftWidth)),
      calloutBarColor: before("#callout").borderLeftColor,
      calloutTint: before("#callout").backgroundColor,
    };
  });
  expect(g.fenceContent, "the fence of a nameless block paints no ::before at all").toBe("none");
  expect(g.dividerRule, "the dashed cell rule is the line's own background, inset to the column").toBe(true);
  expect(g.dividerPseudo, "no ::before without a cell label").toBe("none");
  expect(g.legacyBar).toBe(2); // the deprecated `---` divider's warm nudge marker
  expect(g.calloutBar).toBe(3);
  expect(g.calloutBarColor).toBe("rgb(59, 130, 246)"); // .cm-callout-info's blue
  expect(g.calloutTint).not.toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
});

test(".cm-content stays full width so highlights and the gutter are unaffected", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  const m = await measure(page);
  // The inset lives on .cm-line, never as a max-width/auto-margin on the
  // content box — see the .moss-editor comment in editor.css.
  expect(m.contentWidth).toBeCloseTo(m.cmWidth, 0);
});
