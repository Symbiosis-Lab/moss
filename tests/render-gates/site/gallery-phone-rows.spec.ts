/**
 * A photo set on a phone: two 4:3 photos share a row and every row fills the
 * gallery's width, the last one included. No photo stands taller than a 4:3
 * photo alone on the screen, so a portrait left alone at the end may sit centred,
 * and the photos of one row are level. Wider screens keep justified rows whose
 * last row holds the row height.
 */
import { test, expect, type Page } from "../../support/browser-test";
import { GALLERY_PHONE_SETS } from "../../e2e/helpers/gate-sites";

const PHONES = [320, 360, 375, 390, 430, 600];
const NAMES = Object.keys(GALLERY_PHONE_SETS);
const PORTRAIT_LAST = ["lone", "tallOne", "tallFive", "portraits"];

/** Each gallery's rows: the space at both ends and every item's height. */
function rows(page: Page) {
  return page.locator('.moss-gallery[data-layout="rows"]').evaluateAll((galleries) =>
    galleries.map((gallery) => {
      const box = gallery.getBoundingClientRect();
      const byTop = new Map<number, DOMRect[]>();
      for (const item of gallery.children) {
        const r = item.getBoundingClientRect();
        byTop.set(Math.round(r.top), [...(byTop.get(Math.round(r.top)) ?? []), r]);
      }
      return [...byTop.values()].map((items) => ({
        count: items.length,
        lead: Math.round(items[0].left - box.left),
        short: Math.round(box.right - items[items.length - 1].right),
        height: items[0].height,
        spread: Math.max(...items.map((r) => r.height)) - Math.min(...items.map((r) => r.height)),
      }));
    }));
}

async function open(page: Page, width: number) {
  await page.setViewportSize({ width, height: 800 });
  await page.goto("/");
  await expect(page.locator('.moss-gallery[data-layout="rows"]')).toHaveCount(NAMES.length);
}

for (const width of PHONES) {
  test(`at ${width}px no row of photos stops short`, async ({ page }) => {
    await open(page, width);
    for (const [i, gallery] of (await rows(page)).entries()) {
      const alone = PORTRAIT_LAST.includes(NAMES[i]) ? gallery.pop()! : null;
      for (const row of gallery) expect(row.short, NAMES[i]).toBeLessThanOrEqual(1);
      if (alone) {
        expect(Math.abs(alone.lead - alone.short), `${NAMES[i]} centred`).toBeLessThanOrEqual(1);
        expect(alone.height, `${NAMES[i]} height`).toBeLessThanOrEqual(0.75 * width + 1);
      }
    }
  });

  test(`at ${width}px the photos of a row are level`, async ({ page }) => {
    await open(page, width);
    for (const [i, gallery] of (await rows(page)).entries()) {
      for (const row of gallery) expect(row.spread, NAMES[i]).toBeLessThanOrEqual(1);
    }
  });

  test(`at ${width}px landscape photos sit two to a row`, async ({ page }) => {
    await open(page, width);
    const counts = (await rows(page)).map((gallery) => gallery.map((row) => row.count));
    const expected = { one: [1], two: [2], three: [2, 1], four: [2, 2], five: [2, 2, 1], broad: [2, 1] };
    for (const [name, want] of Object.entries(expected)) {
      expect(counts[NAMES.indexOf(name)], name).toEqual(want);
    }
  });
}

// Wider phones reach the 9rem maximum, where the fifth portrait wraps alone.
for (const width of [320, 360, 390, 430]) {
  test(`at ${width}px five portraits sit three and two`, async ({ page }) => {
    await open(page, width);
    const portraits = (await rows(page))[NAMES.indexOf("portraits")];
    expect(portraits.map((row) => row.count)).toEqual([3, 2]);
    for (const row of portraits) expect(row.short).toBeLessThanOrEqual(1);
  });
}

test("on a wide screen the last row keeps the row height", async ({ page }) => {
  await open(page, 1280);
  const five = (await rows(page))[NAMES.indexOf("five")];
  const last = five[five.length - 1];
  expect(last.height).toBeCloseTo(256, 0);
  expect(last.short).toBeGreaterThan(100);
});

test("a theme's row height on the gallery still decides on a phone", async ({ page }) => {
  await open(page, 390);
  await page.addStyleTag({ content: ".moss-gallery { --moss-gallery-row-height: 4rem; }" });
  const five = (await rows(page))[NAMES.indexOf("five")];
  expect(five.map((row) => row.count)).toEqual([3, 2]);
});

test("a theme's taller phone rows are not capped", async ({ page }) => {
  await open(page, 390);
  await page.addStyleTag({ content: ".moss-gallery { --moss-gallery-row-height: 20rem; }" });
  const [only] = (await rows(page))[NAMES.indexOf("tallOne")];
  expect(only.height).toBeGreaterThan(300);
});
