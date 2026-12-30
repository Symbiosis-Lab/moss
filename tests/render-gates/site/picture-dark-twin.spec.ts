/**
 * `![[window.png|dark:window-dark.png]]` writes two pictures in one figure,
 * one hidden by the theme, both lazy: one picture is fetched in each theme,
 * also when the pair is the first picture on the page. One figure, one
 * caption, one alt; each picture keeps its own width and height.
 */
import { test, expect, type Page } from "../../support/browser-test";

const LIGHT = /\/window(?:\.[^/]*)?\.(?:webp|png|jpg)(?:\?|$)/;
const DARK = /\/window-dark(?:\.[^/]*)?\.(?:webp|png|jpg)(?:\?|$)/;

async function fetchedIn(page: Page, theme: "light" | "dark") {
  const light: string[] = [];
  const dark: string[] = [];
  page.on("request", (r) => {
    const path = new URL(r.url()).pathname;
    if (DARK.test(path)) dark.push(path);
    else if (LIGHT.test(path)) light.push(path);
  });
  await page.goto("/", { waitUntil: "networkidle" });
  return { light, dark };
}

for (const theme of ["light", "dark"] as const) {
  test.describe(`${theme} theme`, () => {
    test.use({ colorScheme: theme });

    test("one picture is fetched, the other is hidden", async ({ page }) => {
      const { light, dark } = await fetchedIn(page, theme);
      const [wanted, other] = theme === "light" ? [light, dark] : [dark, light];
      // A lazy picture can be asked for after the network first goes idle.
      await expect.poll(() => wanted.length, { message: `${theme} picture` }).toBeGreaterThan(0);
      expect(other, `the ${theme === "light" ? "dark" : "light"} picture was fetched`).toHaveLength(0);
      const shown = await page.evaluate(() =>
        [...document.querySelectorAll<HTMLImageElement>("figure img")].filter((i) => getComputedStyle(i).display !== "none").length,
      );
      expect(shown).toBe(1);
    });
  });
}

test("one figure, one caption, one alt, and each picture has its own size", async ({ page }) => {
  await page.goto("/");
  const facts = await page.evaluate(() => ({
    figures: document.querySelectorAll("figure").length,
    captions: document.querySelectorAll("figcaption").length,
    alts: [...document.querySelectorAll<HTMLImageElement>("figure img")].filter((i) => getComputedStyle(i).display !== "none").map((i) => i.getAttribute("alt") ?? ""),
    sizes: [...document.querySelectorAll("figure img")].map((i) => [i.getAttribute("width"), i.getAttribute("height")]),
    lazy: [...document.querySelectorAll("figure img")].map((i) => i.getAttribute("loading")),
  }));
  expect(facts.figures).toBe(1);
  expect(facts.captions).toBe(1);
  expect(facts.alts, "the shown picture has the one name").toHaveLength(1);
  expect(facts.sizes).toEqual([["1200", "700"], ["1201", "700"]]);
  expect(facts.lazy).toEqual(["lazy", "lazy"]);
});
