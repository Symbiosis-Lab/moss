/**
 * In vertical text the grid's tracks run down the page, so an embedded folder's
 * cards stand in a column as a `:::grid 3` of the same three links does, with
 * the block margin before and after it rather than above it.
 */
import { test, expect, type Page } from "../../support/browser-test";

const HEIGHTS = [
  { width: 1280, height: 800 },
  { width: 1280, height: 1080 },
  { width: 1280, height: 600 },
  { width: 390, height: 844 },
];

function measure(page: Page) {
  return page.evaluate(() => {
    const boxes = (selector: string) =>
      [...document.querySelectorAll(selector)].map((e) => {
        const r = e.getBoundingClientRect();
        return { left: r.left, right: r.right, top: r.top, height: r.height };
      });
    const embed = document.querySelector(".moss-cards-container[data-embed]")!;
    return {
      authored: boxes(".moss-grid > *"),
      cards: boxes(".moss-cards-container[data-embed] .moss-card"),
      // Vertical text runs right to left: what comes before is on the right.
      before: document.querySelector(".moss-grid")!.getBoundingClientRect().left - embed.getBoundingClientRect().right,
      after: embed.getBoundingClientRect().left - embed.nextElementSibling!.getBoundingClientRect().right,
    };
  });
}

for (const viewport of HEIGHTS) {
  test.describe(`${viewport.width}x${viewport.height}`, () => {
    test.beforeEach(async ({ page }) => {
      await page.setViewportSize(viewport);
      await page.goto("/");
    });

    test("three embedded cards share a column, sized like :::grid 3", async ({ page }) => {
      const { authored, cards } = await measure(page);
      expect(cards).toHaveLength(3);
      expect(new Set(cards.map((c) => Math.round(c.right))).size, "one column").toBe(1);
      for (const [i, card] of cards.entries()) {
        // The two grids differ by their gaps alone.
        expect(Math.abs(card.height - authored[i].height)).toBeLessThanOrEqual(8);
        expect(Math.abs(card.top - authored[i].top)).toBeLessThanOrEqual(16);
      }
    });

    test("the space around the cards is on the block sides", async ({ page }) => {
      const { authored, cards, before, after } = await measure(page);
      expect(before).toBeGreaterThanOrEqual(20);
      expect(after).toBeGreaterThanOrEqual(20);
      expect(Math.abs(cards[0].top - authored[0].top), "no margin above").toBeLessThanOrEqual(1);
    });
  });
}

test("a theme's card minimum still decides", async ({ page }) => {
  await page.setViewportSize(HEIGHTS[0]);
  await page.goto("/");
  await page.addStyleTag({ content: ":root { --moss-card-min: 100rem; }" });
  const { cards } = await measure(page);
  expect(new Set(cards.map((c) => Math.round(c.right))).size).toBe(3);
});
