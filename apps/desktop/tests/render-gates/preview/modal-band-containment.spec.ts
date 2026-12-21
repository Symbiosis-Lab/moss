import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/**
 * RENDER GATE: modal is fully contained within the visible preview band when
 * an action panel (e.g. the Matters login browser-panel) is open.
 *
 * Why this exists: When `body.moss-action-panel-open` is set and
 * `--action-panel-width` is a large value (InsetLeft mode for the Matters login
 * browser-panel, or Tiled mode for the editor), the modal's `left:` centering is
 * already adjusted to the visible band, but its width rule (`min(80%, 960px)` on
 * `.moss-modal--settings`) is computed against the FULL viewport width, so it
 * overflows the band unless a `max-width` gated on `body.moss-action-panel-open`
 * constrains it.
 *
 * Pattern: load the real modal.css + style.css + tokens.css into a minimal
 * fixture HTML (no Tauri, no vite), set the body class + CSS var in-page, then
 * measure the modal bounding box with getBoundingClientRect().
 *
 *   npx playwright test -c playwright/modal-band-containment.config.ts
 */

const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const tokensCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"),
  "utf8",
);
// Drop relative @imports (they can't resolve under setContent); sheets are
// injected separately below.
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(
  /@import\s+['"][^'"]*\.css['"];/g,
  "",
);
// style.css @imports this one, and the line above drops the @import. Loading it
// is not optional here: BOTH the base `.moss-modal { position:fixed; left:50%;
// transform }` and the very rule this gate exists to defend —
// `body.moss-action-panel-open .moss-modal { left; max-width }` — live in
// modal.css, not style.css. Without it the fixture measured a static,
// unpositioned <div>, so all three assertions below passed no matter what the
// panel-aware rule said. A gate that cannot go red is not a gate.
const modalCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css"),
  "utf8",
).replace(/@import\s+['"][^'"]*\.css['"];/g, "");

// A minimal fixture that has the body class + a .moss-modal.visible of the
// settings variant — the concrete modal that is open when the Matters login
// browser-panel opens. The modal is position:fixed so it doesn't need real
// parent DOM.
const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>
  html, body { margin: 0; padding: 0; }
</style>
</head>
<body class="moss-action-panel-open">
  <div class="moss-modal moss-modal--settings visible" id="test-modal">
    <div style="width:100%;height:100%">Settings content</div>
  </div>
</body></html>`;

// Scenario helper: set --action-panel-width on :root and viewport size, then
// measure the modal's left/right edges vs the visible band.
async function measureModalContainment(
  page: import("@playwright/test").Page,
  {
    viewportWidth,
    actionPanelWidthPx,
    dividerWidthPx,
  }: { viewportWidth: number; actionPanelWidthPx: number; dividerWidthPx: number },
) {
  await page.setViewportSize({ width: viewportWidth, height: 900 });
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: modalCss });
  await page.addStyleTag({ content: appCss });
  // Freeze transitions so geometry is measured at the settled state.
  await page.addStyleTag({
    content: "*,*::before,*::after{transition:none!important;animation:none!important}",
  });
  // Apply --action-panel-width as an inline style on :root (simulating what
  // applyPreviewTiling / showDivider does in the real app).
  await page.evaluate(
    ({ panelPx, dividerPx }) => {
      document.documentElement.style.setProperty(
        "--action-panel-width",
        `${panelPx}px`,
      );
      // --moss-divider-width comes from tokens.css but override it for
      // determinism in the test, matching the real 20px token value.
      document.documentElement.style.setProperty(
        "--moss-divider-width",
        `${dividerPx}px`,
      );
    },
    { panelPx: actionPanelWidthPx, dividerPx: dividerWidthPx },
  );

  return page.evaluate(
    ({ vw, panelPx, dividerPx }) => {
      const modal = document.getElementById("test-modal")!;
      const box = modal.getBoundingClientRect();
      // First pixel of the visible band is the SEAM — `--action-panel-width` —
      // not seam + divider. The divider is an absolutely-positioned drag handle
      // straddling the seam, not reserved space (the layout zones, "Non-zones"),
      // and modal.css's recenter is deliberately by half the panel inset with
      // "no --moss-divider-width bias" (it was dropped alongside the backdrop's
      // stale inset, which had left an undarkened strip beside the divider).
      // This spec was written against that older model and kept asserting it —
      // silently, because it wasn't loading modal.css, so nothing here could
      // disagree with anything.
      const bandLeft = panelPx; // first pixel of the visible band
      const bandRight = vw; // right edge of the viewport
      void dividerPx; // set on :root above for determinism; not part of the band
      return {
        modalLeft: box.left,
        modalRight: box.right,
        modalWidth: box.width,
        bandLeft,
        bandRight,
        overflowsLeft: box.left < bandLeft - 1, // 1px tolerance for sub-pixel
        overflowsRight: box.right > bandRight + 1,
      };
    },
    { vw: viewportWidth, panelPx: actionPanelWidthPx, dividerPx: dividerWidthPx },
  );
}

// ── Scenario A: InsetLeft (Matters login browser-panel) at 1100×900 ──────────
// Panel 420px → visible band 680px (x=[420, 1100]); the divider straddles the
// seam and reserves nothing. Before fix: modal width = min(80%×1100, 960) =
// 880px, centred on the full viewport, so it starts at x=320 — 100px inside the
// region the panel webview paints over. After fix: max-width caps it at
// 1100-420-32 = 648px and the recentre puts it at [436, 1084].

test("(InsetLeft, 1100px) modal left edge is at or right of the panel seam", async ({
  page,
}) => {
  const m = await measureModalContainment(page, {
    viewportWidth: 1100,
    actionPanelWidthPx: 420,
    dividerWidthPx: 20,
  });
  // left edge must not be occluded by the panel webview
  expect(
    m.modalLeft,
    `left edge ${m.modalLeft.toFixed(1)}px < band start ${m.bandLeft}px — modal is occluded by the action panel`,
  ).toBeGreaterThanOrEqual(m.bandLeft - 1);
});

test("(InsetLeft, 1100px) modal right edge does not clip past the window boundary", async ({
  page,
}) => {
  const m = await measureModalContainment(page, {
    viewportWidth: 1100,
    actionPanelWidthPx: 420,
    dividerWidthPx: 20,
  });
  // right edge must not be clipped by the window edge
  expect(
    m.modalRight,
    `right edge ${m.modalRight.toFixed(1)}px > viewport right ${m.bandRight}px — modal clips past window`,
  ).toBeLessThanOrEqual(m.bandRight + 1);
});

// ── Scenario B: InsetLeft at 900px (narrow-ish window) ───────────────────────
// Panel 360px → visible band 540px (x=[360, 900]).

test("(InsetLeft, 900px) modal is fully within the visible band", async ({
  page,
}) => {
  const m = await measureModalContainment(page, {
    viewportWidth: 900,
    actionPanelWidthPx: 360,
    dividerWidthPx: 20,
  });
  expect(
    m.overflowsLeft,
    `left overflow: modal left ${m.modalLeft.toFixed(1)} < band ${m.bandLeft}`,
  ).toBe(false);
  expect(
    m.overflowsRight,
    `right overflow: modal right ${m.modalRight.toFixed(1)} > viewport ${m.bandRight}`,
  ).toBe(false);
});

// ── Scenario B: Tiled (editor) placement — `body.moss-action-panel-open` is
//    set but `--action-panel-width` is 0 (the editor shifts the preview webview
//    natively, not via the CSS var). The gated max-width rule applies but must
//    be NON-binding (modal unaffected). Guards against a future divider-token
//    change making max-width clip the modal in editor mode. ────────────────────

test("(Tiled, 1100px) modal is unaffected when --action-panel-width is 0 (editor split)", async ({
  page,
}) => {
  const m = await measureModalContainment(page, {
    viewportWidth: 1100,
    actionPanelWidthPx: 0,
    dividerWidthPx: 20,
  });
  // Must stay within the viewport, and the max-width rule must NOT shrink the
  // modal (it should keep its normal ~880px width — the rule is non-binding).
  expect(m.overflowsRight, `right overflow in Tiled mode`).toBe(false);
  expect(
    m.modalWidth,
    `modal width ${m.modalWidth.toFixed(1)}px shrank in Tiled mode — the max-width rule should be non-binding when --action-panel-width is 0`,
  ).toBeGreaterThan(800);
});

// ── Scenario C: no panel open (control) — modal should stay centred in the
//    full viewport and the fix must not break the baseline behaviour. ──────────

test("(no panel, 1100px) modal is centred in the full viewport — fix is a no-op when no panel", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1100, height: 900 });
  // Use a fixture WITHOUT the body class so the gated rule doesn't apply.
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;padding:0}</style>
</head><body>
  <div class="moss-modal moss-modal--settings visible" id="test-modal">
    <div>Settings content</div>
  </div>
</body></html>`);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: modalCss });
  await page.addStyleTag({ content: appCss });
  await page.addStyleTag({
    content: "*,*::before,*::after{transition:none!important;animation:none!important}",
  });
  const m = await page.evaluate(() => {
    const modal = document.getElementById("test-modal")!;
    const box = modal.getBoundingClientRect();
    const vw = window.innerWidth;
    const midpoint = box.left + box.width / 2;
    return { left: box.left, right: box.right, midpoint, vw };
  });
  // Modal must stay within [0, viewportWidth]
  expect(m.left).toBeGreaterThanOrEqual(-1);
  expect(m.right).toBeLessThanOrEqual(m.vw + 1);
  // And must be horizontally centered (midpoint near 50% of viewport)
  expect(Math.abs(m.midpoint - m.vw / 2)).toBeLessThan(5);
});

// ── Publish modals dim only the preview and leave the splitter reachable ─────
// The scrim must start at the seam so the action panel and its chrome stay
// undimmed, and the divider must sit above it so the drag still lands.
const shellCss = readFileSync(resolve(ROOT, "app/style.css"), "utf8").replace(
  /@import\s+['"][^'"]*['"];/g,
  "",
);

for (const variant of ["moss-modal--publish", "moss-modal--publish-preflight", "moss-modal--receipt"]) {
  test(`${variant}: scrim starts at the seam and the divider stays on top`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 900 });
    await page.setContent(`<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;padding:0}</style></head>
<body class="moss-action-panel-open">
  <div class="moss-modal-backdrop visible" id="scrim"></div>
  <div class="moss-modal ${variant} visible"></div>
  <div class="moss-webview-divider" id="moss-webview-divider" style="display:block"></div>
</body></html>`);
    for (const content of [tokensCss, modalCss, appCss, shellCss]) await page.addStyleTag({ content });
    await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important}" });
    await page.evaluate(() =>
      document.documentElement.style.setProperty("--action-panel-width", "420px"),
    );
    const m = await page.evaluate(() => {
      const scrim = document.getElementById("scrim")!.getBoundingClientRect();
      const divider = document.getElementById("moss-webview-divider")!.getBoundingClientRect();
      const hit = document.elementFromPoint(divider.left + divider.width / 2, 450);
      return { scrimLeft: scrim.left, hitId: hit?.id };
    });
    expect(m.scrimLeft).toBe(420);
    expect(m.hitId).toBe("moss-webview-divider");
  });
}
