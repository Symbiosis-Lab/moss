/**
 * The starter picker's cards keep one height whatever their starter is doing.
 *
 * A card's status slot (a download's progress, a failure with Retry, the moss
 * version a starter needs) is reserved on every card, shown or not. When it
 * appeared only once there was something to show, a download starting on the
 * hover dwell grew the card about 20 px and pushed the cards under the pointer
 * down. jsdom has no layout, so this measures the real stylesheet in Chromium
 * through the onboarding harness: four starters with the same words, each in a
 * different state, must lay out at the same height.
 */
import { test, expect } from "../../support/browser-test";

type Harness = { ready?: boolean; reset(): void; mountEmpty(): void; setLocale(locale: string): void; starterRows: unknown[]; starterDemo: boolean; starterListEmpty: boolean };

test("every starter card is the same height whatever its status shows", async ({ page }) => {
  page.on("pageerror", (err) => console.log(`[browser:error]`, err.message));
  await page.goto("/app/editor/onboarding-harness.html");
  await page.waitForFunction(() => (window as unknown as { __onbHarness?: Harness }).__onbHarness?.ready === true);
  await page.evaluate(() => {
    const h = (window as unknown as { __onbHarness: Harness }).__onbHarness;
    h.reset();
    h.starterRows = [
      { id: "a", rev: 1, state: { kind: "poster" } },
      { id: "b", rev: 2, state: { kind: "downloading", done: 4, total: 4 } },
      { id: "c", rev: 3, state: { kind: "failed", reason: "connection", retry_after: 5 } },
      { id: "d", rev: 4, state: { kind: "unavailable", needs: "9.9.9" } },
    ];
    h.mountEmpty();
  });
  await page.locator('[data-folder-mode-card="try-example"]').click();
  await expect(page.locator("[data-starter-card]")).toHaveCount(4);
  await expect(page.locator('[data-starter-status="2"] [data-starter-retry]')).toBeVisible();
  await expect(page.locator('[data-starter-status="1"]')).toContainText("Preparing");

  const heights = await page.locator("[data-starter-card]").evaluateAll((cards) => cards.map((c) => c.getBoundingClientRect().height));
  // Linux's system face rounds a status row's line box one pixel differently.
  const allowance = process.platform === "linux" ? 1.5 : 0;
  expect(Math.max(...heights) - Math.min(...heights), `card heights ${heights.join(", ")}`).toBeLessThanOrEqual(allowance);
});

test("with no starters the picker says to connect, shows no card, and Back returns to the four cards", async ({ page }) => {
  await page.goto("/app/editor/onboarding-harness.html");
  await page.waitForFunction(() => (window as unknown as { __onbHarness?: Harness }).__onbHarness?.ready === true);
  await page.evaluate(() => {
    const h = (window as unknown as { __onbHarness: Harness }).__onbHarness;
    h.reset();
    h.starterListEmpty = true;
    h.mountEmpty();
  });
  await page.locator('[data-folder-mode-card="try-example"]').click();
  await expect(page.locator("[data-starter-empty]")).toHaveText("Connect to see starter folders");
  await expect(page.locator("[data-starter-card]")).toHaveCount(0);
  await expect(page.locator("[data-starter-back]")).toBeVisible();
  await page.locator("[data-starter-back]").click();
  await expect(page.locator('[data-folder-mode-card="try-example"]')).toBeVisible();
});

for (const width of [900, 480]) {
  test(`the demo link sits closer to the fill line than the fill line does to the purpose line (${width}px wide)`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/app/editor/onboarding-harness.html");
    await page.waitForFunction(() => (window as unknown as { __onbHarness?: Harness }).__onbHarness?.ready === true);
    await page.evaluate(() => {
      const h = (window as unknown as { __onbHarness: Harness }).__onbHarness;
      h.reset();
      h.starterDemo = true;
      h.mountEmpty();
    });
    await page.locator('[data-folder-mode-card="try-example"]').click();
    await expect(page.locator("[data-starter-card]")).toHaveCount(4);

    const m = await page.locator('[data-starter-card="0"]').evaluate((card) => {
      const desc = card.querySelector(".moss-starter-card__desc")!.getBoundingClientRect();
      const unit = card.querySelector(".moss-starter-card__meta")!;
      const range = document.createRange();
      range.selectNodeContents(unit.firstChild!);
      const fill = range.getBoundingClientRect();
      const link = unit.querySelector("[data-starter-demo]")!.getBoundingClientRect();
      const box = card.getBoundingClientRect();
      return {
        purposeToFill: fill.top - desc.bottom,
        fillToLink: link.top - fill.bottom,
        overflowX: card.scrollWidth - card.clientWidth,
        linkInside: link.right <= box.right + 0.5 && link.left >= box.left - 0.5,
      };
    });
    expect(m.purposeToFill, JSON.stringify(m)).toBeGreaterThanOrEqual(6);
    expect(m.fillToLink, JSON.stringify(m)).toBeLessThan(m.purposeToFill);
    expect(m.overflowX, JSON.stringify(m)).toBeLessThanOrEqual(0);
    expect(m.linkInside, JSON.stringify(m)).toBe(true);
  });
}

for (const locale of ["en", "de", "zh-hans", "zh-hant"]) {
  test(`in a narrow pane no word leaves its card and no Chinese title is cut in two (${locale})`, async ({ page }) => {
    await page.setViewportSize({ width: 480, height: 720 });
    await page.goto("/app/editor/onboarding-harness.html");
    await page.waitForFunction(() => (window as unknown as { __onbHarness?: Harness }).__onbHarness?.ready === true);
    await page.evaluate((l) => {
      const h = (window as unknown as { __onbHarness: Harness }).__onbHarness;
      h.setLocale(l);
      h.reset();
      h.mountEmpty();
    }, locale);
    const cards = await page.locator(".moss-folder-mode__card--small").evaluateAll((els) =>
      els.map((card) => {
        const range = document.createRange();
        range.selectNodeContents(card);
        const pad = parseFloat(getComputedStyle(card).paddingRight);
        const title = card.querySelector(".moss-folder-mode__card-title")!;
        const line = document.createRange();
        line.selectNodeContents(title);
        return {
          title: title.textContent,
          spill: range.getBoundingClientRect().right - (card.getBoundingClientRect().right - pad),
          titleLines: new Set([...line.getClientRects()].map((r) => Math.round(r.top))).size,
        };
      }),
    );
    expect(cards).toHaveLength(3);
    for (const card of cards) {
      expect(card.spill, JSON.stringify(card)).toBeLessThanOrEqual(1);
      if (locale.startsWith("zh")) expect(card.titleLines, JSON.stringify(card)).toBe(1);
    }
    const grid = await page.locator(".moss-folder-mode__cards-grid").evaluate((g) => g.scrollWidth - g.clientWidth);
    expect(grid).toBeLessThanOrEqual(0);
  });
}
