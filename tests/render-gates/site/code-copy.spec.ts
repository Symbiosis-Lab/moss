/**
 * The Copy button: which code has one, where it stands, and what it copies.
 */
import { test, expect, newPage, type BrowserContext, type Page } from "../../support/browser-test";

const BLOCK = `first --line "<a> & b"

  third --line that is long enough to scroll sideways on every window this gate opens, however wide the column is drawn, and on`;
const LINE = "Build a site: example.com/start.md, then read every word it says before you begin";

const block = (page: Page) => page.locator(".moss-code > .moss-copy");
const line = (page: Page) => page.locator(".moss-code-line > .moss-copy");

/** What a paste gives, through the engine's own clipboard. */
async function pasted(page: Page): Promise<string> {
  await page.evaluate(() => {
    const area = document.createElement("textarea");
    area.id = "paste-here";
    document.body.append(area);
    area.focus();
  });
  await page.keyboard.press("ControlOrMeta+V");
  const area = page.locator("#paste-here");
  await expect(area).not.toHaveValue("");
  const text = await area.inputValue();
  await area.evaluate((a) => a.remove());
  return text;
}

/** The clipboard refuses, but only when the page calls `__refuse`. */
const refusingClipboard = () => {
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: {
      writeText: () =>
        new Promise<void>((_, reject) => {
          (window as unknown as { __refuse: () => void }).__refuse = () => reject(new Error("refused"));
        }),
    },
  });
};

/** Headless Chromium refuses a page the clipboard until it is granted. */
async function grantClipboard(context: BrowserContext): Promise<void> {
  if (context.browser()?.browserType().name() === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
}
test.beforeEach(({ context }) => grantClipboard(context));

for (const width of [390, 1280]) {
  test.describe(`at ${width}`, () => {
    test.use({ viewport: { width, height: 800 } });

    test("a block and a lone line have the button; inline code and a list's term don't", async ({ page }) => {
      await page.goto("/");
      await expect(page.locator(".moss-copy")).toHaveCount(2);
      await expect(block(page)).toHaveAccessibleName("Copy");
      await expect(line(page)).toHaveAccessibleName("Copy");
      const term = page.locator("li > .moss-code-line").first();
      await expect(term).toHaveCSS("display", "block");
      await expect(term).toHaveCSS("border-top-width", "0px");
    });

    test("a press puts exactly the source text on the clipboard", async ({ page }) => {
      await page.goto("/");
      await page.locator(".moss-code").hover();
      await block(page).click();
      await expect(block(page)).toHaveAttribute("data-copied");
      await expect(page.getByRole("status")).toHaveText("Copied");
      expect(await pasted(page)).toBe(BLOCK);
      await line(page).click();
      await expect(line(page)).toHaveAttribute("data-copied");
      await expect.poll(() => pasted(page)).toBe(LINE);
    });

    test("Enter and Space press it, and focus shows it", async ({ page }) => {
      await page.goto("/");
      await page.mouse.move(0, 0);
      await expect(block(page)).toHaveCSS("opacity", "0");
      await page.locator(".moss-code > pre").focus();
      await expect(block(page)).toHaveCSS("opacity", "1");
      await block(page).focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("status")).toHaveText("Copied");
      expect(await pasted(page)).toBe(BLOCK);
      await line(page).focus();
      await page.keyboard.press("Space");
      await expect.poll(() => pasted(page)).toBe(LINE);
    });

    test("it covers no code, stays put while the block scrolls, and its answer moves nothing", async ({ page }) => {
      await page.goto("/");
      await page.locator(".moss-code").hover();
      const boxes = () =>
        page.evaluate(() => {
          const rect = (s: string) => {
            const r = document.querySelector(s)!.getBoundingClientRect();
            return { top: r.top, right: r.right, bottom: r.bottom, left: r.left, width: r.width };
          };
          return { button: rect(".moss-code > .moss-copy"), code: rect(".moss-code code"), pre: rect(".moss-code > pre"), line: rect(".moss-code-line"), page: document.documentElement.scrollWidth };
        });
      const rest = await boxes();
      expect(rest.button.bottom).toBeLessThanOrEqual(rest.code.top + 1);
      expect(rest.button.right).toBeLessThanOrEqual(rest.pre.right);
      expect(rest.page).toBeLessThanOrEqual(width);
      await page.locator(".moss-code > pre").evaluate((pre) => (pre.scrollLeft = 80));
      expect(await page.locator(".moss-code > pre").evaluate((pre) => pre.scrollLeft)).toBe(80);
      expect((await boxes()).button).toEqual(rest.button);
      await block(page).click();
      const copied = await boxes();
      expect(copied.button).toEqual(rest.button);
      expect(copied.line).toEqual(rest.line);
    });
  });
}

test("the button turns on the press and goes back when the clipboard refuses", async ({ page }) => {
  await page.addInitScript(refusingClipboard);
  await page.goto("/");
  const shown = () => line(page).evaluate((b) => [getComputedStyle(b, "::before").visibility, getComputedStyle(b, "::after").visibility]);
  expect(await shown()).toEqual(["visible", "hidden"]);
  await line(page).click();
  expect(await shown()).toEqual(["hidden", "visible"]);
  await page.evaluate(() => (window as unknown as { __refuse: () => void }).__refuse());
  expect(await shown()).toEqual(["visible", "hidden"]);
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("its words are in the page's language", async ({ page }) => {
  await page.goto("/zh/");
  await expect(line(page)).toHaveAccessibleName("复制");
  await expect(line(page)).toHaveAttribute("data-done", "已复制");
});

test("selecting across a block and a line copies neither word", async ({ page }) => {
  await page.goto("/");
  const selected = await page.evaluate(() => {
    getSelection()!.selectAllChildren(document.querySelector("article")!);
    return getSelection()!.toString();
  });
  expect(selected).toContain(LINE);
  expect(selected).not.toContain("Cop");
});

test("on a touch screen the button shows at rest, 44 px both ways", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true });
  await grantClipboard(context);
  const page = await newPage(context);
  await page.goto(test.info().project.use.baseURL!);
  expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
  for (const button of [block(page), line(page)]) {
    await expect(button).toHaveCSS("opacity", "1");
    const box = (await button.boundingBox())!;
    expect(box.width).toBeGreaterThanOrEqual(44);
    expect(box.height).toBeGreaterThanOrEqual(44);
    await button.tap();
    await expect(button).toHaveAttribute("data-copied");
  }
  await context.close();
});

test("without scripts there is no button, and one click selects the whole line", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await newPage(context);
  await page.goto(test.info().project.use.baseURL!);
  await expect(page.locator(".moss-copy")).toHaveCount(0);
  // `evaluate` is the test's, not the page's, so it still answers here.
  await page.locator("p.moss-code-line:not(li > *) > code").click();
  expect(await page.evaluate(() => getSelection()!.toString().trim())).toBe(LINE);
  await context.close();
});
