/**
 * The position a browser computes for a picture with a marked area is the one written for the
 * frame it is drawn in. The build test sees property names in HTML and the stylesheet test sees
 * rules as text; neither can tell which rule wins. Each case reads the picture's own
 * `--moss-at-*` declaration and compares it with the computed `object-position`, which must
 * also differ from the area's centre (`--moss-at`) so a rule that falls back to it is red.
 */
import { test, expect, type Locator } from "../../support/browser-test";

const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 375, height: 812 };

async function expectFramed(img: Locator, property: string) {
  await expect(img).toBeAttached();
  const { computed, written, centre } = await img.evaluate((el, prop) => {
    const style = (el as HTMLElement).style;
    return {
      computed: getComputedStyle(el).objectPosition,
      written: style.getPropertyValue(prop).trim(),
      centre: style.getPropertyValue("--moss-at").trim(),
    };
  }, property);
  expect(written, `${property} is written on the picture`).not.toBe("");
  expect(computed).toBe(written);
  expect(computed).not.toBe(centre);
}

for (const [name, viewport, hero] of [
  ["desktop", WIDE, "--moss-at-hero"],
  ["phone", PHONE, "--moss-at-hero-phone"],
] as const) {
  test.describe(`a marked area at ${name} width`, () => {
    test.beforeEach(async ({ page }) => {
      await page.setViewportSize(viewport);
    });

    test("an opening hero with words over it", async ({ page }) => {
      await page.goto("/");
      const img = page.locator(".moss-hero[data-overlay]:not(.moss-hero-closing) img").first();
      await expectFramed(img, hero);
    });

    test("an opening hero with no words", async ({ page }) => {
      await page.goto("/plain/");
      await expectFramed(page.locator(".moss-hero:not(.moss-hero-closing) img").first(), hero);
    });

    test("a capped closing hero with align=top", async ({ page }) => {
      await page.goto("/plain/");
      await expectFramed(page.locator(".moss-hero-closing[data-align='top'] img").first(), hero);
    });

    test("a picture in a grid cell", async ({ page }) => {
      await page.goto("/");
      await expectFramed(page.locator(".moss-grid-card img[style*='--moss-at']").first(), "--moss-at-cell");
    });
  });
}

test("a card in a wide grid", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await page.goto("/cards/");
  await expectFramed(page.locator('.moss-cards[data-layout="grid"] .moss-card-cover img').first(), "--moss-at-card");
});

test("a card in a narrow grid", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/cards/");
  await expectFramed(page.locator('.moss-cards[data-layout="grid"] .moss-card-cover img').first(), "--moss-at-card-narrow");
});

test("the lead card on a wide screen", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await page.goto("/lead/");
  await expectFramed(page.locator(".moss-cards[data-lead] > .moss-card:first-child .moss-card-cover img").first(), "--moss-at-card-lead");
});

test("the lead card on a phone", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/lead/");
  await expectFramed(page.locator(".moss-cards[data-lead] > .moss-card:first-child .moss-card-cover img").first(), "--moss-at-card");
});

for (const [name, viewport] of [["wide", WIDE], ["narrow", PHONE]] as const) {
  test(`a theme's own cover shape in a ${name} grid sits on the area's centre`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/themed/");
    const img = page.locator(".moss-card-cover img").first();
    await expect(img).toBeAttached();
    const { computed, centre, card } = await img.evaluate((el) => ({
      computed: getComputedStyle(el).objectPosition,
      centre: (el as HTMLElement).style.getPropertyValue("--moss-at").trim(),
      card: (el as HTMLElement).style.getPropertyValue("--moss-at-card").trim(),
    }));
    expect(centre).not.toBe("");
    expect(computed).toBe(centre);
    expect(computed).not.toBe(card);
  });
}
