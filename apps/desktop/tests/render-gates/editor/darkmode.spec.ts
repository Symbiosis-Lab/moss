import { test, expect, type BrowserHolder } from "../../support/browser-test";
import { ARTICLE_URL } from "../mock-site";

/**
 * CM6 paints with moss's editor tokens (editor-tokens.css), not its own default
 * theme. Each token is resolved through a probe in the same cascade, so the
 * gate holds when the palette is retuned.
 */
async function paint(holder: BrowserHolder, colorScheme: "light" | "dark") {
  const context = await holder.newContext({ colorScheme });
  const page = await context.newPage();
  await page.goto(ARTICLE_URL);
  await page.waitForSelector(".cm-editor", { timeout: 5000 });
  const result = await page.evaluate(() => {
    const editor = document.querySelector(".cm-editor") as HTMLElement;
    const probe = document.createElement("div");
    probe.style.cssText = "background: var(--moss-color-bg); color: var(--moss-editor-body-color)";
    editor.appendChild(probe);
    const token = getComputedStyle(probe);
    const out = {
      bg: getComputedStyle(editor).backgroundColor,
      text: getComputedStyle(document.querySelector(".cm-content")!).color,
      tokenBg: token.backgroundColor,
      tokenText: token.color,
    };
    probe.remove();
    return out;
  });
  await context.close();
  return result;
}

const luminance = (rgb: string) =>
  rgb.match(/\d+/g)!.slice(0, 3).map(Number).reduce((a, b) => a + b, 0);

test.describe("Editor dark mode", () => {
  test("CM6 editor paints the theme's background and prose tokens in both schemes", async ({ holder }) => {
    const light = await paint(holder, "light");
    const dark = await paint(holder, "dark");
    for (const p of [light, dark]) {
      expect(p.bg).toBe(p.tokenBg);
      expect(p.text).toBe(p.tokenText);
    }
    expect(luminance(dark.bg)).toBeLessThan(luminance(light.bg));
    expect(luminance(dark.text)).toBeGreaterThan(luminance(dark.bg));
    expect(luminance(light.text)).toBeLessThan(luminance(light.bg));
  });
});
