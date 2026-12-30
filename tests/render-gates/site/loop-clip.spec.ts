/**
 * A `![[clip.mp4|loop]]` clip in the text is written without `autoplay` and
 * with `preload="none"`; the site script plays it while it is near the window
 * and pauses it when it is away. Claims only a real engine can make, at a
 * phone's width and a desktop's:
 *
 *  - a clip far below is not fetched, and plays once scrolled to;
 *  - the clip that was near pauses when it is gone;
 *  - a clip the person paused stays paused when it comes back;
 *  - under reduced motion, and with no script, a clip stays its poster.
 */
import { test, expect, newPage, type Page } from "../../support/browser-test";

const FAR = /\/far\.mp4(?:\?|$)/;

function paused(page: Page, name: string): Promise<boolean> {
  return page.evaluate((n) => document.querySelector<HTMLVideoElement>(`video[src$="${n}"]`)!.paused, name);
}

for (const width of [390, 1280]) {
  test.describe(`at ${width} px`, () => {
    test.beforeEach(async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
    });

    test("a clip far below is not fetched, plays when near, and pauses when away", async ({ page }) => {
      const fetched: string[] = [];
      page.on("request", (r) => {
        if (FAR.test(new URL(r.url()).pathname)) fetched.push(r.url());
      });
      await page.goto("/", { waitUntil: "networkidle" });
      await expect.poll(() => paused(page, "near.mp4")).toBe(false);
      expect(fetched, "far clip fetched before it was near").toHaveLength(0);

      await page.locator('video[src$="far.mp4"]').scrollIntoViewIfNeeded();
      await expect.poll(() => paused(page, "far.mp4")).toBe(false);
      await expect.poll(() => paused(page, "near.mp4")).toBe(true);

      await page.evaluate(() => window.scrollTo(0, 0));
      await expect.poll(() => paused(page, "far.mp4")).toBe(true);
      await expect.poll(() => paused(page, "near.mp4")).toBe(false);
    });

    test("a clip the person paused stays paused when it comes back", async ({ page }) => {
      await page.goto("/", { waitUntil: "networkidle" });
      await expect.poll(() => paused(page, "near.mp4")).toBe(false);
      await page.locator(".moss-ambient-video", { has: page.locator('video[src$="near.mp4"]') }).locator(".moss-ambient-toggle").click();
      expect(await paused(page, "near.mp4")).toBe(true);
      await page.locator('video[src$="far.mp4"]').scrollIntoViewIfNeeded();
      await expect.poll(() => paused(page, "far.mp4")).toBe(false);
      await page.evaluate(() => window.scrollTo(0, 0));
      await expect.poll(() => paused(page, "far.mp4")).toBe(true);
      await page.waitForTimeout(500);
      expect(await paused(page, "near.mp4")).toBe(true);
    });

    test("under reduced motion nothing plays and the far clip is not fetched", async ({ page }) => {
      const fetched: string[] = [];
      page.on("request", (r) => {
        if (FAR.test(new URL(r.url()).pathname)) fetched.push(r.url());
      });
      await page.emulateMedia({ reducedMotion: "reduce" });
      await page.goto("/", { waitUntil: "networkidle" });
      await page.locator('video[src$="far.mp4"]').scrollIntoViewIfNeeded();
      await page.waitForTimeout(500);
      expect(await paused(page, "far.mp4")).toBe(true);
      expect(await paused(page, "near.mp4")).toBe(true);
      expect(fetched).toHaveLength(0);
    });
  });
}

test("with no script a clip is its poster", async ({ holder }) => {
  const context = await holder.newContext({ javaScriptEnabled: false });
  const page = await newPage(context);
  await page.goto(test.info().project.use.baseURL!);
  expect(await paused(page, "near.mp4")).toBe(true);
  expect(await page.locator('video[src$="near.mp4"]').getAttribute("poster")).toBeTruthy();
  await context.close();
});
