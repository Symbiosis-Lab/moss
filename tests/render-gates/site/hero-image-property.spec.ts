/**
 * Render gate: `--moss-hero-image` names the file the hero's picture loaded,
 * so the fixture theme, which paints that picture again as the page's ground,
 * costs no second download. Without scripts the property is unset and the
 * page still reads over its background colour.
 *
 *   npx playwright test -c playwright/hero-image-property.config.ts
 */
import { test, expect, newPage } from "../../support/browser-test";

const HERO_FILE = /\/cover\.(?:w\d+\.)?(?:webp|png)(?:\?|$)/;

for (const width of [390, 768, 1280]) {
  test(`at ${width} px the hero's picture is fetched once and the property names it`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const fetched: string[] = [];
    page.on("request", (r) => {
      if (HERO_FILE.test(new URL(r.url()).pathname)) fetched.push(r.url());
    });
    await page.goto("/", { waitUntil: "networkidle" });
    const { prop, current, ground } = await page.evaluate(() => ({
      prop: getComputedStyle(document.documentElement).getPropertyValue("--moss-hero-image").trim(),
      current: document.querySelector<HTMLImageElement>("body > section.moss-hero img")!.currentSrc,
      ground: getComputedStyle(document.body).backgroundImage,
    }));
    expect(prop).toBe(`url(${JSON.stringify(current)})`);
    expect(ground).toContain(new URL(current).pathname);
    expect(fetched, fetched.join("\n")).toHaveLength(1);
  });
}

test("without scripts the property is unset and the page reads over the ground colour", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await newPage(context);
  await page.goto(test.info().project.use.baseURL!);
  await expect(page.getByRole("heading", { name: "A season of films" })).toBeVisible();
  await expect(page.getByText("The programme follows.")).toBeVisible();
  expect(await page.evaluate(() => getComputedStyle(document.body).backgroundImage)).toBe("none");
  expect(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe("rgb(22, 35, 43)");
  await context.close();
});
