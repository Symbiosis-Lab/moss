/**
 * Render gate: the explorer opened on a region (`?place=`) shows the whole
 * region, closer than its one town's ten-degree fit would.
 *
 *   npx playwright test -c playwright/places-explorer-region.config.ts
 */
import { test, expect } from "../../support/browser-test";
import { worldToScreen } from "../../../crates/moss-build/src/js-src/site/maps/places-explorer/camera";
import { project } from "../../../crates/moss-build/src/js-src/site/maps/places-explorer/projection";

const FIGURE = "figure[data-moss-places-explorer]";
// Sachsen's outline: west, south, east, north.
const SACHSEN = [11.87, 50.17, 15.04, 51.69];

for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 860 }]) {
  test(`the explorer opens on the whole region, at ${size.width}px`, async ({ page }, testInfo) => {
    await page.setViewportSize(size);
    await page.goto("places/?place=places/sachsen", { waitUntil: "domcontentloaded" });
    await expect(page.locator(FIGURE)).toHaveAttribute("data-moss-places-explorer-ready", "ready", { timeout: 10000 });
    await expect.poll(() => new URL(page.url()).searchParams.get("z")).not.toBeNull();
    await page.waitForTimeout(800);

    const viewport = (await page.locator(".moss-places-viewport").boundingBox())!;
    const at = new URL(page.url()).searchParams;
    const camera = { x: Number(at.get("x")), y: Number(at.get("y")), zoom: Number(at.get("z")) };
    const [west, south, east, north] = SACHSEN;
    const topLeft = worldToScreen(project(north, west), camera, viewport);
    const bottomRight = worldToScreen(project(south, east), camera, viewport);
    const seen = `${JSON.stringify({ topLeft, bottomRight, viewport })}`;
    await testInfo.attach("map", { body: await page.screenshot({ path: testInfo.outputPath("map.png") }), contentType: "image/png" });

    expect(topLeft.x, seen).toBeGreaterThan(0);
    expect(topLeft.y, seen).toBeGreaterThan(0);
    expect(bottomRight.x, seen).toBeLessThan(viewport.width);
    expect(bottomRight.y, seen).toBeLessThan(viewport.height);
    const share = Math.max((bottomRight.x - topLeft.x) / viewport.width, (bottomRight.y - topLeft.y) / viewport.height);
    expect(share, `the region fills the map ${seen}`).toBeGreaterThan(0.45);
  });
}
