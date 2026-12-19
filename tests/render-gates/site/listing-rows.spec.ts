/**
 * Plain listings of rows, and the guide's recipe for centring a card grid's
 * short last row. Only a real engine can say where a row's title is drawn.
 */
import { test, expect } from "../../support/browser-test";

const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 390, height: 844 };

const overflow = (page: import("@playwright/test").Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

test("on a phone an event row's title keeps a readable width and the page does not scroll sideways", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/events/");
  const titles = page.locator(".moss-prefix-link-title");
  await expect(titles).toHaveCount(4);
  // The reported row: weekday, date, time and place before the title.
  await expect(page.locator(".moss-prefix-link-prefix").first()).toContainText("Riverside Community Hall");
  // A folder row carries the same date and place after its title.
  await expect(page.locator(".moss-prefix-link-suffix")).toContainText("Riverside Community Hall");
  for (const box of await titles.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().width))) {
    expect(box).toBeGreaterThan(150);
  }
  // The page clips sideways overflow, so a prefix wider than its row would only show as cut-off text.
  const spill = await page.locator(".moss-prefix-link").evaluateAll((rows) =>
    rows.flatMap((row) => {
      const edge = row.getBoundingClientRect().right;
      return [...row.children].map((child) => child.getBoundingClientRect().right - edge);
    }),
  );
  for (const px of spill) expect(px).toBeLessThanOrEqual(1);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
});

test("text after an embedded list has space above it", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await page.goto("/");
  const list = (await page.locator(".moss-cards-container").boundingBox())!;
  const after = (await page.locator(".moss-cards-container + p").boundingBox())!;
  const before = page.locator("article p").first();
  const space = await before.evaluate((p) => parseFloat(getComputedStyle(p).fontSize));
  expect(after.y - (list.y + list.height)).toBeGreaterThanOrEqual(space);
});

test("the guide's flex recipe centres a short last row of cards of one width", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await page.goto("/season/");
  const grid = (await page.locator('.moss-cards[data-layout="grid"]').boundingBox())!;
  const cards = await page.locator('.moss-cards[data-layout="grid"] > .moss-card').evaluateAll((els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height };
    }),
  );
  expect(cards).toHaveLength(5);
  const last = cards[cards.length - 1];
  expect(last.y).toBeGreaterThan(cards[0].y);
  const lastRow = cards.filter((c) => Math.abs(c.y - last.y) <= 1);
  const left = lastRow[0].x - grid.x;
  const right = grid.x + grid.width - (lastRow[lastRow.length - 1].x + lastRow[lastRow.length - 1].width);
  expect(Math.abs(left - right)).toBeLessThanOrEqual(2);
  for (const c of cards) {
    expect(Math.abs(c.width - cards[0].width)).toBeLessThanOrEqual(1);
    expect(c.height).toBeGreaterThan(40);
  }
});
