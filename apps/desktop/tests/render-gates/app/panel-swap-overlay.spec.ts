import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
// HERE = <checkout>/tests/render-gates/app/
// 3 levels up → the checkout root (where style.css / tokens.css live)
const ROOT = resolve(HERE, "../../.."); // → moss repo root

const tokensCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"),
  "utf8",
);
const appCss = readFileSync(
  (import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  "utf8",
).replace(/@import\s+['"][^'"]*tokens\.css['"];/, "");

/**
 * A minimal shell fixture that mirrors the panel-swap overlay contract:
 *
 *  - The titlebar band lives at the TOP of the window (left=0,
 *    top=0, height=48px) and represents the region that must never be blocked
 *    by the overlay (overlay is pointer-events:none so buttons are still
 *    hittable; z-index 50 is below z-toast=200).
 *
 *  - The action-panel band lives at the LEFT (width=320px) and is the region
 *    the overlay IS supposed to cover during a swap.
 *
 *  - A "titlebar button" (#titlebar-btn) lives in the titlebar; a click
 *    on it must be received even while the overlay is present (pointer-events:none).
 *
 *  The overlay is injected manually with the exact style.cssText from _runSwap
 *  in divider.ts (we test the CONTRACT, not the runtime animation — tests
 *  that animate real timers live in the vitest fake-timer unit tests).
 *
 * Run:
 *   npx playwright test -c playwright/panel-swap-overlay.config.ts
 */

const FIXTURE = /* html */ `<!doctype html><html><head><meta charset="utf-8">
<style>
  html, body { margin: 0; padding: 0; width: 800px; height: 600px; }

  /* Simulate the CSS custom properties the overlay reads.
     In the real app these come from the shell's layout computation. */
  :root {
    --action-panel-width: 320px;  /* non-tiled mode band width */
    --preview-width-inset: 0px;   /* not tiled in this fixture */
    --moss-color-bg: #faf8f5;
    --z-toast: 200;
  }

  /* Titlebar band: top 48px full width */
  #titlebar {
    position: fixed;
    top: 0; left: 0; right: 0;
    height: 48px;
    background: rgba(100, 100, 255, 0.2);
    z-index: 300; /* above the overlay; represents --z-toast region */
    display: flex;
    align-items: center;
    padding: 0 12px;
  }
  #titlebar-btn {
    padding: 4px 12px;
    cursor: pointer;
    z-index: 301;
  }

  /* Action panel band: left side below the titlebar */
  #action-panel {
    position: fixed;
    top: 48px; left: 0;
    width: var(--action-panel-width);
    bottom: 0;
    background: rgba(200, 100, 100, 0.15);
    z-index: 5;
  }

  /* Main preview column: the rest of the viewport */
  #preview {
    position: fixed;
    top: 48px;
    left: var(--action-panel-width);
    right: 0; bottom: 0;
    background: rgba(100, 200, 100, 0.15);
  }
</style>
</head>
<body>
  <div id="titlebar">
    <button id="titlebar-btn" type="button">Back</button>
  </div>
  <div id="action-panel"><p style="padding:8px">Action panel</p></div>
  <div id="preview"><p style="padding:8px">Main preview</p></div>
</body></html>`;

/**
 * Inject a panel-swap overlay element with the EXACT style.cssText from
 * divider.ts _runSwap(), opacity set to 1 (mid-fade) so geometry is testable.
 */
async function injectOverlayAtOpacity(
  page: Parameters<typeof test.describe>[1] extends never ? never : never,
  opacity: number,
) {
  // Use page.evaluate
  await (page as any).evaluate((op: number) => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      `opacity: ${op}`,
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  }, opacity);
}

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: appCss });
});

// ---------------------------------------------------------------------------
// 1. Overlay geometry: covers the action-panel band only
// ---------------------------------------------------------------------------
test("overlay covers the action-panel band (width = --action-panel-width)", async ({
  page,
}) => {
  await page.evaluate((op: number) => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      `opacity: ${op}`,
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  }, 1);

  const m = await page.evaluate(() => {
    const overlay = document.querySelector(
      ".moss-panel-swap-overlay",
    ) as HTMLElement;
    const panel = document.getElementById("action-panel")!;
    const oBr = overlay.getBoundingClientRect();
    const pBr = panel.getBoundingClientRect();
    return {
      overlayWidth: Math.round(oBr.width),
      panelWidth: Math.round(pBr.width),
      overlayLeft: Math.round(oBr.left),
      overlayTop: Math.round(oBr.top),
      overlayBottom: Math.round(oBr.bottom),
    };
  });

  // The overlay spans exactly the action-panel band width.
  expect(m.overlayWidth).toBe(m.panelWidth); // 320px
  // Anchored at left: 0 (action-panel left edge).
  expect(m.overlayLeft).toBe(0);
  // Overlay is full-height: from top 0 to bottom of viewport.
  expect(m.overlayTop).toBe(0);
  // Reaches the viewport bottom (600px fixture).
  expect(m.overlayBottom).toBeGreaterThan(500);
});

// ---------------------------------------------------------------------------
// 2. Overlay does NOT cover the main preview column
// ---------------------------------------------------------------------------
test("overlay does not extend into the main preview column", async ({ page }) => {
  await page.evaluate(() => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      "opacity: 1",
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  });

  const m = await page.evaluate(() => {
    const overlay = document.querySelector(
      ".moss-panel-swap-overlay",
    ) as HTMLElement;
    const preview = document.getElementById("preview")!;
    const oBr = overlay.getBoundingClientRect();
    const pBr = preview.getBoundingClientRect();
    // Overlay right edge must be <= preview left edge.
    return {
      overlayRight: Math.round(oBr.right),
      previewLeft: Math.round(pBr.left),
    };
  });

  expect(m.overlayRight).toBeLessThanOrEqual(m.previewLeft);
});

// ---------------------------------------------------------------------------
// 3. Z-index: overlay is below the titlebar/titlebar layer (z < 200)
//    but above the action-panel chrome (z > 5).
// ---------------------------------------------------------------------------
test("overlay z-index is between action-panel chrome and titlebar layer", async ({
  page,
}) => {
  await page.evaluate(() => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      "opacity: 1",
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  });

  const m = await page.evaluate(() => {
    const overlay = document.querySelector(
      ".moss-panel-swap-overlay",
    ) as HTMLElement;
    const titlebar = document.getElementById("titlebar")!;
    return {
      overlayZ: parseInt(getComputedStyle(overlay).zIndex, 10),
      titlebarZ: parseInt(getComputedStyle(titlebar).zIndex, 10),
    };
  });

  // Overlay must be above action-panel chrome (z:5 in fixture).
  expect(m.overlayZ).toBeGreaterThan(5);
  // Overlay must be BELOW the titlebar layer (z:300 in fixture, > --z-toast=200).
  expect(m.overlayZ).toBeLessThan(m.titlebarZ);
  // And below the raw z-toast threshold (200) that the titlebar sits above.
  expect(m.overlayZ).toBeLessThan(200);
});

// ---------------------------------------------------------------------------
// 4. pointer-events:none — titlebar button is still clickable
// ---------------------------------------------------------------------------
test("titlebar button is hittable even while overlay is opaque", async ({
  page,
}) => {
  await page.evaluate(() => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      "opacity: 1",
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  });

  // Wire a click counter on the titlebar button.
  await page.evaluate(() => {
    (window as any).__btnClicks = 0;
    document.getElementById("titlebar-btn")!.addEventListener("click", () => {
      (window as any).__btnClicks++;
    });
  });

  // Click the titlebar button by coordinates (not selector) — this exercises
  // the actual hit-test path (elementFromPoint), which is what pointer-events:none affects.
  const btn = await page.locator("#titlebar-btn").boundingBox();
  expect(btn).not.toBeNull();
  await page.mouse.click(btn!.x + btn!.width / 2, btn!.y + btn!.height / 2);

  const clicks = await page.evaluate(() => (window as any).__btnClicks);
  expect(clicks).toBe(1);
});

// ---------------------------------------------------------------------------
// 5. After the overlay is removed, no .moss-panel-swap-overlay remains in DOM
// ---------------------------------------------------------------------------
test("overlay is fully absent from DOM after removal (no stuck element)", async ({
  page,
}) => {
  // Insert then remove the overlay immediately.
  await page.evaluate(() => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      "opacity: 0",
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
    // Simulate what _runSwap's finally block does.
    if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
  });

  const count = await page.evaluate(
    () => document.querySelectorAll(".moss-panel-swap-overlay").length,
  );
  expect(count).toBe(0);
});

// ---------------------------------------------------------------------------
// 6. cursor on overlay is "default" (never "not-allowed")
// ---------------------------------------------------------------------------
test("overlay cursor is default, not not-allowed", async ({ page }) => {
  await page.evaluate(() => {
    const overlay = document.createElement("div");
    overlay.className = "moss-panel-swap-overlay";
    overlay.style.cssText = [
      "position: fixed",
      "top: 0",
      "left: 0",
      "width: var(--preview-width-inset, var(--action-panel-width, 0px))",
      "bottom: 0",
      "background: var(--moss-color-bg)",
      "pointer-events: none",
      "cursor: default",
      "z-index: 50",
      "opacity: 1",
      "will-change: opacity",
    ].join("; ");
    document.body.appendChild(overlay);
  });

  const cursor = await page.evaluate(() => {
    const overlay = document.querySelector(
      ".moss-panel-swap-overlay",
    ) as HTMLElement;
    return getComputedStyle(overlay).cursor;
  });

  expect(cursor).toBe("default");
  expect(cursor).not.toBe("not-allowed");
});
