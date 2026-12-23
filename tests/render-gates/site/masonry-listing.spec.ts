/**
 * `style:masonry`: with grid lanes, a card goes under the shortest column, so
 * the card after the first row starts above the tall first card's foot; without
 * them, the listing is the plain grid and that card starts below the whole row.
 * Each engine checks the side it supports. Only a real engine places either.
 */
import { test, expect } from "../../support/browser-test";

for (const width of [390, 1280]) {
  test(`at ${width} px the cards keep reading order and pack only where lanes exist`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/");
    const lanes = await page.evaluate(() => CSS.supports("display", "grid-lanes"));
    const cards = page.locator(".moss-cards[data-masonry] > .moss-card");
    await expect(cards).toHaveCount(6);
    const boxes = await cards.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().toJSON() as DOMRect));
    const titles = await cards.locator(".moss-card-title").allTextContents();
    expect(titles.map((t) => t.trim())).toEqual(["A tall one", "B", "C", "D", "E", "F"]);
    const columns = boxes.filter((b) => Math.abs(b.y - boxes[0].y) < 1).length;
    if (columns < 2) return; // one column: nothing to pack
    const next = boxes[columns];
    const tallFoot = boxes[0].y + boxes[0].height;
    if (lanes) {
      expect(next.y, "the next card fills a short column").toBeLessThan(tallFoot);
    } else {
      expect(next.y, "without lanes, the next card starts a new row").toBeGreaterThanOrEqual(tallFoot);
    }
  });
}

test("with lanes, a picture cover keeps its own shape", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  test.skip(!(await page.evaluate(() => CSS.supports("display", "grid-lanes"))), "this engine has no grid lanes");
  const cover = (await page.locator(".moss-cards[data-masonry] > .moss-card:first-child > .moss-card-cover").boundingBox())!;
  expect(cover.width / cover.height).toBeCloseTo(600 / 900, 1);
});
