/**
 * The wait/loading screen names the folder it is opening, and the real
 * titlebar shows nothing while it does — but stays draggable.
 *
 * jsdom (surface.test.ts) already proves the markup shape: which kind gets
 * which title, that the location line carries a tooltip, that the drag band
 * exists exactly when `ownsWindow` does. What jsdom cannot see is the
 * ATTRIBUTE surviving into a real rendered DOM the way the production
 * fixture builds it (imported modules, real CSS cascade, real locale
 * strings) — this gate is the one place that runs the actual production
 * code path end to end and reads the result back as an engine would.
 *
 * Harness: playwright/fixtures/waiting-screen/index.html (shared with
 * waiting-screen-grid.spec.ts) — the real FullWindowScreen, never
 * hand-copied markup.
 */
import { test, expect, type Page } from "../../support/browser-test";

const HARNESS = "/playwright/fixtures/waiting-screen/index.html";

async function open(page: Page): Promise<void> {
  await page.goto(HARNESS);
  await page.waitForFunction(() => (window as any).__harnessReady === true);
}

async function render(page: Page, args: Record<string, unknown>): Promise<void> {
  await page.evaluate((a) => (window as any).renderWaiting(a), args);
  await page.evaluate(() => new Promise(requestAnimationFrame));
}

test.describe("wait screen — names the folder", () => {
  test("the title names the folder and the location line names the parent, once, with no tooltip repeating it", async ({ page }) => {
    await open(page);
    await render(page, { state: "opening", folderName: "潮汐", parentDisplay: "~/Documents/Sites" });

    await expect(page.locator("[data-title]")).toHaveText("Opening 潮汐");
    const location = page.locator(".moss-waiting-screen__location-text");
    await expect(location).toHaveText("~/Documents/Sites");
    await expect(location).not.toHaveAttribute("data-tooltip", /.*/);
    await expect(location).not.toHaveAttribute("title", /.+/);
  });

  test("building names the folder too, with its own verb", async ({ page }) => {
    await open(page);
    await render(page, { state: "building", folderName: "潮汐", parentDisplay: "~/Documents/Sites", stageText: "" });
    await expect(page.locator("[data-title]")).toHaveText("Building 潮汐");
  });

  test("a detected cloud provider reads as a friendly place, not a technical container path", async ({ page }) => {
    await open(page);
    await render(page, {
      state: "opening",
      folderName: "Obsidian Vault",
      parentDisplay: "~/Library/Mobile Documents/iCloud~md~obsidian/Documents",
      cloudProviderLabel: "iCloud Drive",
    });
    await expect(page.locator(".moss-waiting-screen__location-text")).toHaveText("iCloud Drive › Obsidian Vault");
  });

  test("The reveal button sits next to the location line and nothing overflows the overlay", async ({ page }) => {
    await open(page);
    await page.setViewportSize({ width: 520, height: 620 });
    await render(page, {
      state: "opening",
      folderName: "blog",
      parentDisplay: "~/Library/CloudStorage/GoogleDrive-someone@example.com/My Drive/Sites",
    });
    const button = page.locator(".moss-waiting-screen__location #moss-waiting-reveal-folder");
    await expect(button).toBeVisible();
    const overflow = await page.evaluate(() => {
      const overlay = document.getElementById("moss-preview-overlay")!;
      const or = overlay.getBoundingClientRect();
      return [...overlay.querySelectorAll<HTMLElement>(".moss-waiting-screen__location *")].some((el) => {
        const r = el.getBoundingClientRect();
        return r.left < or.left - 0.5 || r.right > or.right + 0.5;
      });
    });
    expect(overflow).toBe(false);
  });

  test("a long single-segment folder name wraps instead of overflowing the overlay", async ({ page }) => {
    // moss does not control what a real folder is named — a long name with
    // no spaces (no natural wrap point) must still stay inside the overlay
    // rather than spilling past it silently clipped. Without the rule,
    // a bare 120-char name renders 1341px against a 1280px overlay.
    await open(page);
    const longName = "a".repeat(120);
    await render(page, { state: "opening", folderName: longName });
    const { titleWidth, overlayWidth } = await page.evaluate(() => {
      const overlay = document.getElementById("moss-preview-overlay")!;
      const title = overlay.querySelector("[data-title]")!;
      return {
        titleWidth: title.getBoundingClientRect().width,
        overlayWidth: overlay.getBoundingClientRect().width,
      };
    });
    expect(titleWidth).toBeLessThanOrEqual(overlayWidth);
  });
});
