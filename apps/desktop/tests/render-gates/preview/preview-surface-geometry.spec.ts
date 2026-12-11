import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/**
 * RENDER GATE for the preview progress surface (pill + hairline/seam + panel).
 *
 * Why this exists: the unit tests (vitest/jsdom) assert CSS rule *strings* and
 * DOM structure, but jsdom has NO layout or stacking engine. Two kinds of bug
 * sit in that blind spot:
 *   1. the anchored panel rendered 270px (0.9 × surface-width) because the base
 *      rule's `max-width:90%` was inherited inside the fit-content cluster, so
 *      the window was narrower than the pill;
 *   2. the seam/hairline (z:2/3/4) was painted OVER by the panel (z:var(--z-toast))
 *      so the hairline vanished when the panel opened.
 * Neither is visible in CSS source text — only a real render shows them. This
 * spec loads the branch's actual style.css + tokens.css against the real cluster
 * DOM and measures geometry + stacking. Run:
 *   npx playwright test -c playwright/preview-surface.config.ts
 */

const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
// Drop the relative @import (it can't resolve under setContent); tokens are
// injected separately below.
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(
  /@import\s+['"][^'"]*tokens\.css['"];/,
  "",
);

const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;background:#faf8f5}.moss-titlebar{position:relative;height:48px}body{height:460px}</style>
</head><body>
  <div class="moss-titlebar">
    <div class="moss-pill-cluster">
      <div class="moss-nav-pill moss-glass-pill">
        <button class="moss-nav-button" type="button">&lsaquo;</button>
        <span class="moss-url-text">北岸灯塔国家公园 - 潮汐</span>
        <div class="moss-url-autocomplete-container" style="display:none">
          <div class="moss-url-autocomplete">
            <input class="moss-url-autocomplete-input" type="text" value="/photography/olympic" />
            <div class="moss-url-autocomplete-dropdown" role="listbox">
              <div class="moss-url-autocomplete-item" role="option">
                <span class="moss-url-autocomplete-title">北岸灯塔国家公园</span>
                <span class="moss-url-autocomplete-path">/photography/olympic</span>
              </div>
            </div>
          </div>
        </div>
        <button class="moss-nav-button" type="button">&rsaquo;</button>
      </div>
      <div class="moss-progress-seam"></div>
      <div class="moss-preview-hairline-track"><div class="moss-preview-hairline"></div></div>
      <span class="moss-severity-dot moss-severity-dot--degraded" aria-hidden="true"></span>
      <div class="moss-progress-panel" data-anchor="nav-pill">
        <div class="moss-status-line" data-kind="progress">
          <span class="moss-status-line__verb">Optimizing</span>
          <span class="moss-status-line__subject">a-very-long-video-filename-that-must-ellipsize-not-the-verb.mov</span>
          <span class="moss-status-line__count">3 / 12</span>
        </div>
        <div class="moss-progress-task-list">
          <div class="moss-progress-task">
            <div class="moss-progress-task-info">
              <span class="moss-progress-task-label">12 articles already up to date</span>
            </div>
          </div>
        </div>
        <div class="moss-notices">
          <div class="moss-notice">
            <span class="moss-severity-dot moss-severity-dot--broken" aria-hidden="true"></span>
            <span class="moss-notice-reason">Not found</span>
            <span class="moss-notice-files">hero.png, about.jpg</span>
          </div>
        </div>
        <button class="moss-surface-handle" type="button">▾</button>
      </div>
    </div>
  </div>
</body></html>`;

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: appCss });
  // Measure the SETTLED state: addStyleTag injects CSS after setContent, so
  // any transitioned property (e.g. the pill's border-radius, which animates
  // over --moss-drawer-dur as the drawer opens) would be caught mid-flight and
  // read its start value. Disabling transitions/animations makes geometry deterministic.
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
});

test("pill and anchored panel are equal width and edge-aligned (regression: window not narrower)", async ({ page }) => {
  const m = await page.evaluate(() => {
    const pill = document.querySelector(".moss-nav-pill")!.getBoundingClientRect();
    const panel = document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]')!.getBoundingClientRect();
    return {
      pill: Math.round(pill.width),
      panel: Math.round(panel.width),
      leftDelta: Math.abs(pill.left - panel.left),
      rightDelta: Math.abs(pill.right - panel.right),
    };
  });
  expect(m.panel).toBe(m.pill);
  expect(m.leftDelta).toBeLessThan(1);
  expect(m.rightDelta).toBeLessThan(1);
});

/**
 * Width invariance. `.moss-nav-pill.editing` must not set
 * `width:auto; max-width:480px; min-width:0`, so the pill shrink-wrapped the
 * bare <input> to ~245px while the panel below stayed at 300px — the panel's
 * shoulders stuck out on both sides. Only a real render sees this: the jsdom
 * gate can read the declarations but not the box they produce.
 */
test("editing pill keeps the resting width and edges (regression: pill shrank to fit the input)", async ({ page }) => {
  const m = await page.evaluate(() => {
    const pill = document.querySelector(".moss-nav-pill") as HTMLElement;
    const container = document.querySelector(".moss-url-autocomplete-container") as HTMLElement;
    const box = (el: Element) => {
      const r = el.getBoundingClientRect();
      return { width: r.width, left: r.left, right: r.right };
    };
    const resting = box(pill);

    // Exactly what enterAutocompleteMode() does: hide the URL text, show the
    // container, add .editing.
    (document.querySelector(".moss-url-text") as HTMLElement).style.display = "none";
    container.style.display = "block";
    pill.classList.add("editing");

    const editing = box(pill);
    const panel = box(document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]')!);
    const arrows = [...document.querySelectorAll(".moss-nav-button")].map(box);
    const input = box(document.querySelector(".moss-url-autocomplete-input")!);

    // The invariant must not rest on the input's ~20ch intrinsic floor: widen
    // the input's intrinsic size and the pill must not move. Without
    // `min-width:0` on the flex container this overflows (worse than the
    // original shrink, since .editing sets overflow:visible).
    (document.querySelector(".moss-url-autocomplete-input") as HTMLInputElement).size = 90;
    const wideInput = box(pill);
    return { resting, editing, panel, arrows, input, wideInput };
  });

  expect(Math.round(m.editing.width)).toBe(Math.round(m.resting.width));
  expect(Math.abs(m.editing.left - m.resting.left)).toBeLessThan(1);
  expect(Math.abs(m.editing.right - m.resting.right)).toBeLessThan(1);
  // …and the panel below still shares those edges.
  expect(Math.round(m.panel.width)).toBe(Math.round(m.editing.width));
  expect(Math.abs(m.editing.left - m.panel.left)).toBeLessThan(1);
  expect(Math.abs(m.editing.right - m.panel.right)).toBeLessThan(1);
  // The arrows are the shipped .moss-nav-button (36px) and the input fills the
  // gap between them — proving the width held by flexing, not by overflowing.
  expect(m.arrows.map((a) => Math.round(a.width))).toEqual([36, 36]);
  expect(m.input.left).toBeGreaterThanOrEqual(m.arrows[0].right - 1);
  expect(m.input.right).toBeLessThanOrEqual(m.arrows[1].left + 1);
  expect(Math.round(m.wideInput.width)).toBe(Math.round(m.resting.width));
});

test("seam + rebuild-fill paint ABOVE the anchored panel (regression: hairline not blocked)", async ({ page }) => {
  const m = await page.evaluate(() => {
    // seam/track are pointer-events:none, so elementFromPoint skips them; probe
    // PAINT order by temporarily enabling hit-testing on each.
    const probe = (sel: string) => {
      const el = document.querySelector(sel) as HTMLElement;
      const prev = el.style.pointerEvents;
      el.style.pointerEvents = "auto";
      const r = el.getBoundingClientRect();
      const top = document.elementFromPoint(r.left + 4, r.top + r.height / 2);
      el.style.pointerEvents = prev;
      return (top && (top.className as string)) || "";
    };
    return { seam: probe(".moss-progress-seam"), track: probe(".moss-preview-hairline-track") };
  });
  expect(m.seam).toContain("moss-progress-seam");
  expect(m.track).toContain("moss-preview-hairline");
});

test("suggestions paint ABOVE the anchored advisory panel (regression: upload panel occluded the list)", async ({ page }) => {
  const top = await page.evaluate(() => {
    (document.querySelector(".moss-url-text") as HTMLElement).style.display = "none";
    (document.querySelector(".moss-url-autocomplete-container") as HTMLElement).style.display = "block";
    document.querySelector(".moss-nav-pill")!.classList.add("editing");
    // The dropdown hangs into the panel's band; whichever wins the point is on top.
    const r = document.querySelector(".moss-url-autocomplete-item")!.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return (hit && (hit.className as string)) || "";
  });
  expect(top).toContain("moss-url-autocomplete");
});

test("notice mark sits at the spine (18px) and text at the rail (34px)", async ({ page }) => {
  const m = await page.evaluate(() => {
    const panelL = document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]')!.getBoundingClientRect().left;
    const dot = document.querySelector(".moss-notice .moss-severity-dot")!.getBoundingClientRect();
    const reason = document.querySelector(".moss-notice .moss-notice-reason")!.getBoundingClientRect();
    return { dot: Math.round(dot.left - panelL), reason: Math.round(reason.left - panelL) };
  });
  expect(m.dot).toBe(18);
  expect(m.reason).toBe(34);
});

test("status-line verb never shrinks/ellipsizes; only the subject does", async ({ page }) => {
  const m = await page.evaluate(() => {
    const verb = getComputedStyle(document.querySelector(".moss-status-line__verb")!);
    const subject = getComputedStyle(document.querySelector(".moss-status-line__subject")!);
    return { verbFlexShrink: verb.flexShrink, verbTextOverflow: verb.textOverflow, subjectMinWidth: subject.minWidth };
  });
  expect(m.verbFlexShrink).toBe("0");
  expect(m.verbTextOverflow).toBe("clip");
  expect(m.subjectMinWidth).toBe("0px");
});

// ── Surface polish ──────────

test("pill bottom corners square WHILE the panel is open (sides straight)", async ({ page }) => {
  const r = await page.evaluate(() => {
    const cs = getComputedStyle(document.querySelector(".moss-nav-pill")!);
    return { bl: cs.borderBottomLeftRadius, br: cs.borderBottomRightRadius, tl: cs.borderTopLeftRadius };
  });
  expect(r.bl).toBe("0px");
  expect(r.br).toBe("0px");
  expect(r.tl).toBe("18px"); // top stays rounded — only the lower half is "pulled down"
});

test("pill stays a FULL capsule when the panel is hidden (no bare squared pill)", async ({ page }) => {
  const r = await page.evaluate(() => {
    // Closed drawer → :has(:not(.closed)) must NOT match → pill re-rounds.
    document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]')!.classList.add("closed");
    const cs = getComputedStyle(document.querySelector(".moss-nav-pill")!);
    return { tl: cs.borderTopLeftRadius, bl: cs.borderBottomLeftRadius, br: cs.borderBottomRightRadius };
  });
  expect(r.tl).toBe("18px");
  expect(r.bl).toBe("18px");
  expect(r.br).toBe("18px");
});

/**
 * The closed drawer must be a ZERO box, not merely a `height:0` declaration.
 * With `box-sizing:border-box` the border box floors at padding+border, so the
 * panel's own top padding made `height:0` measure 10px in Chromium: opening
 * painted an opaque band under the pill before it grew, and closing dropped the
 * last 10px in one step when `visibility` flipped. jsdom returns 0 for every
 * box, so this render is the only layer that can see it . `overflow:hidden` is what makes the zero box a clip rather than
 * a spill, and the band must take no clicks.
 */
test("closed drawer is a zero box that clips and takes no clicks", async ({ page }) => {
  const m = await page.evaluate(() => {
    const panel = document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]') as HTMLElement;
    panel.classList.add("closed");
    const rect = panel.getBoundingClientRect();
    const cs = getComputedStyle(panel);
    const pill = document.querySelector(".moss-nav-pill")!.getBoundingClientRect();
    // A point in the band the drawer used to occupy, just under the pill.
    const hit = document.elementFromPoint(pill.left + pill.width / 2, pill.bottom + 4);
    // The first frame of an OPEN: `morphHeight` writes an inline `height` while
    // the class is already off. Any block padding on the panel floors this the
    // same way, so fixing only `.closed` would still flash the band.
    panel.classList.remove("closed");
    panel.style.height = "0px";
    const morphStart = panel.getBoundingClientRect().height;
    return { height: rect.height, morphStart, overflow: cs.overflow, hit: (hit && String(hit.className)) || "" };
  });
  expect(m.height).toBe(0);
  expect(m.morphStart).toBe(0);
  expect(m.overflow).toBe("hidden");
  expect(m.hit).not.toContain("moss-progress-panel");
});

test("status line is NOT overlapped by the hairline (hairline is the top rule of content)", async ({ page }) => {
  const gap = await page.evaluate(() => {
    const seam = document.querySelector(".moss-progress-seam")!.getBoundingClientRect();
    const status = document.querySelector(".moss-status-line")!.getBoundingClientRect();
    return Math.round(status.top - seam.bottom);
  });
  expect(gap).toBeGreaterThanOrEqual(6); // breathing room below the seam, before the detail
});

test("surface handle: NO top divider, SUBTLE ▾ persist glyph, LARGER ▴ collapse glyph", async ({ page }) => {
  const h = await page.evaluate(() => {
    const el = document.querySelector(".moss-surface-handle")! as HTMLElement;
    // Default (non-pinned) = the ▾ "keep open" persist glyph.
    el.setAttribute("aria-expanded", "false");
    const persist = getComputedStyle(el);
    const borderTop = persist.borderTopStyle;
    const persistSize = parseFloat(persist.fontSize);
    const minH = parseInt(persist.minHeight);
    // Pinned/open = the ▴ collapse glyph — aria-expanded drives the larger size.
    el.setAttribute("aria-expanded", "true");
    const collapseSize = parseFloat(getComputedStyle(el).fontSize);
    return { borderTop, persistSize, collapseSize, minH };
  });
  expect(h.borderTop).toBe("none");
  // The ▾ persist hint stays subtle (smaller arrow)…
  expect(h.persistSize).toBeLessThanOrEqual(9);
  // …but the ▴ collapse affordance is a bigger, obvious up-arrow.
  expect(h.collapseSize).toBeGreaterThanOrEqual(14);
  expect(h.collapseSize).toBeGreaterThan(h.persistSize);
  expect(h.minH).toBeGreaterThanOrEqual(24); // hit-target floor preserved
});

test("task-row label shares the status line's left edge (the spine, 18px) — regression: task list no longer indented 4px past the status line", async ({ page }) => {
  const m = await page.evaluate(() => {
    const panelL = document.querySelector('.moss-progress-panel[data-anchor="nav-pill"]')!.getBoundingClientRect().left;
    const verb = document.querySelector(".moss-status-line__verb")!.getBoundingClientRect();
    const taskLabel = document.querySelector(".moss-progress-task-label")!.getBoundingClientRect();
    return {
      taskFromPanel: Math.round(taskLabel.left - panelL),
      taskVsVerb: Math.round(taskLabel.left - verb.left),
    };
  });
  expect(m.taskFromPanel).toBe(18);            // the spine (= --moss-pill-radius token), NOT 22
  expect(Math.abs(m.taskVsVerb)).toBeLessThanOrEqual(1); // same column as the status verb
});

test("task row carries NO per-row state glyph (the hairline is the sole progress encoding)", async ({ page }) => {
  const glyphCount = await page.evaluate(
    () => document.querySelectorAll(".moss-progress-task-state").length,
  );
  expect(glyphCount).toBe(0);
});

test("seam stays content-aligned (inset = pill radius), NOT full-width", async ({ page }) => {
  const m = await page.evaluate(() => {
    const cluster = document.querySelector(".moss-pill-cluster")!.getBoundingClientRect();
    const seam = document.querySelector(".moss-progress-seam")!.getBoundingClientRect();
    const verb = document.querySelector(".moss-status-line__verb")!.getBoundingClientRect();
    return { leftInset: Math.round(seam.left - cluster.left), seamToStatus: Math.round(seam.left - verb.left) };
  });
  expect(m.leftInset).toBe(18);                     // still inset by the radius (the spine)
  expect(Math.abs(m.seamToStatus)).toBeLessThanOrEqual(1); // aligned with the status text
});
