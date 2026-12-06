/**
 * `style:poster`: each cover fills its card and the words sit over its lower
 * edge on a shade. Whether the words stay readable over an all-white picture
 * is a paint question (the gradient's stops against the line boxes), and
 * whether one poster spans the listing is a layout question; only a real
 * engine answers either.
 */
import { test, expect, Page } from "../../support/browser-test";
import { decodePng } from "../../e2e/helpers/decode-png";
import { contrastRatio, luminanceOfCss } from "../../e2e/helpers/wcag-contrast";

const PHONE = { width: 390, height: 844 };
const covered = ".moss-cards[data-poster] > .moss-card:has(> .moss-card-cover:not(.moss-card-no-cover, [data-cover]))";

/** The painted colour of a 2x2 square inside `box` (page coordinates: the page is unscrolled), below its top edge, with the words made transparent. */
async function groundAt(page: Page, box: { x: number; y: number }) {
  const png = await page.screenshot({ fullPage: true, clip: { x: Math.ceil(box.x) + 2, y: Math.ceil(box.y) + 1, width: 2, height: 2 } });
  const [r, g, b] = decodePng(png).at(0, 0);
  return `rgb(${r}, ${g}, ${b})`;
}

test("over an all-white cover at phone width, the first line of words is 4.5:1 or better", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/films/");
  const cards = page.locator(covered);
  await expect(cards).toHaveCount(2);
  const firsts = [];
  for (let i = 0; i < 2; i++) {
    const card = cards.nth(i);
    const first = card.locator(".moss-card-content > :is(.moss-card-meta, .moss-card-title):not(:empty)").first();
    const box = (await first.boundingBox())!;
    const cover = (await card.locator(".moss-card-cover").boundingBox())!;
    expect(box.y, "the words sit over the picture").toBeGreaterThan(cover.y);
    expect(box.y + box.height, "the words end on the picture").toBeLessThanOrEqual(cover.y + cover.height + 1);
    firsts.push({ box, ink: await first.evaluate((el) => getComputedStyle(el).color) });
  }
  await page.addStyleTag({ content: ".moss-card-content, .moss-card-content * { color: transparent !important; border-color: transparent !important; }" });
  for (const [i, { box, ink }] of firsts.entries()) {
    const ground = await groundAt(page, box);
    const ratio = contrastRatio(luminanceOfCss(ink), luminanceOfCss(ground));
    expect(ratio, `card ${i}: ${ink} over ${ground}`).toBeGreaterThanOrEqual(4.5);
  }
});

test("every line of a poster card's words takes the poster ink, the subtitle too", async ({ page }) => {
  await page.goto("/films/");
  const content = page.locator(`${covered} .moss-card-content`).filter({ has: page.locator(".moss-card-subtitle") });
  const colors = await content.evaluate((el) => {
    const ink = getComputedStyle(el.querySelector(".moss-card-title")!).color;
    return { ink, subtitle: getComputedStyle(el.querySelector(".moss-card-subtitle")!).color };
  });
  expect(colors.subtitle).toBe(colors.ink);
});

test("a poster card's action link takes the poster ink, its rule too", async ({ page }) => {
  await page.goto("/films/");
  const content = page.locator(`${covered} .moss-card-content`).filter({ has: page.locator(".moss-card-action") });
  const colors = await content.evaluate((el) => {
    const action = getComputedStyle(el.querySelector(".moss-card-action")!);
    return { ink: getComputedStyle(el.querySelector(".moss-card-title")!).color, color: action.color, rule: action.borderBottomColor };
  });
  expect(colors.color).toBe(colors.ink);
  expect(colors.rule).toBe(colors.ink);
});

test("a card with no picture keeps its quote and its words below it", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/films/");
  const bare = page.locator('.moss-cards[data-poster] > .moss-card:has(> .moss-card-cover[data-cover="quote"]) .moss-card-content');
  expect(await bare.evaluate((el) => getComputedStyle(el).position)).toBe("static");
});

for (const width of [390, 1280]) {
  test(`at ${width} px one poster spans the listing`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/");
    const list = (await page.locator(".moss-cards[data-poster]").boundingBox())!;
    const card = (await page.locator(".moss-cards[data-poster] > .moss-card").boundingBox())!;
    expect(Math.abs(card.width - list.width)).toBeLessThanOrEqual(1);
  });
}
