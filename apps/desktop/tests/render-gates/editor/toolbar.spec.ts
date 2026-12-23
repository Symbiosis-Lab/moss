import { test, expect, type Page } from "../../support/browser-test";
import { ARTICLE_URL } from "../mock-site";

// The persistent bottom toolbar (cm-insert-bar.ts) is the format page and
// nothing else; inserting is the margin `+` of an empty line, a `/` typed on one
// and Cmd-J, which open one menu.

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector(".cm-editor");
});

test("caret in text shows the format page with the eight actions", async ({ page }) => {
  await page.click(".cm-line");
  const bar = page.locator(".insert-bar");
  await expect(bar).toHaveClass(/\bvisible\b/);
  await expect(page.locator(".insert-bar-page")).toHaveClass(/\bactive\b/);
  const actions = await page
    .locator(".insert-bar-page button[data-fmt]")
    .evaluateAll((btns) => btns.map((b) => (b as HTMLElement).dataset.fmt));
  expect(actions).toEqual(["heading", "quote", "bold", "italic", "strike", "code", "link", "comment"]);
});

async function emptyLine(page: Page) {
  await page.click(".cm-line");
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
}

test("an empty line leaves the bar on the format page: inserting is not its job", async ({ page }) => {
  await emptyLine(page);
  await expect(page.locator(".insert-bar")).toHaveClass(/\bvisible\b/);
  await expect(page.locator(".insert-bar-page button[data-fmt]")).toHaveCount(8);
  await expect(page.locator(".insert-bar button[data-cmd], .insert-bar-more, .insert-bar-chip")).toHaveCount(0);
});

test("the margin + of the caret's empty line is a mark, not text, and opens the insert menu", async ({ page }) => {
  await emptyLine(page);
  const plus = page.locator(".cm-plus");
  await expect(plus).toHaveCount(1);
  expect(await plus.evaluate((el) => el.textContent)).toBe("");
  await expect(plus.locator("svg")).toHaveCount(1);
  await expect(page.locator(".cm-plus--open")).toHaveCount(0);
  await plus.dispatchEvent("mousedown");
  await expect(page.locator(".cm-slash-menu")).toBeVisible();
  await expect(page.locator(".cm-plus--open")).toHaveCount(1);
  // The bar steps aside while the menu is open.
  await expect(page.locator(".insert-bar")).not.toHaveClass(/\bvisible\b/);
});

test("Cmd-J opens the insert menu, and Escape closes it without leaving its trigger in the text", async ({ page }) => {
  await emptyLine(page);
  const before = await page.locator(".cm-content").innerText();
  await page.keyboard.press("ControlOrMeta+j");
  await expect(page.locator(".cm-slash-menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".cm-slash-menu")).toHaveCount(0);
  expect(await page.locator(".cm-content").innerText()).toBe(before);
});

test("a slash typed on an empty line opens the insert menu, and Escape closes it and keeps the slash", async ({ page }) => {
  await emptyLine(page);
  const slashes = async () => (await page.locator(".cm-content").innerText()).split("/").length;
  const before = await slashes();
  await page.keyboard.type("/");
  await expect(page.locator(".cm-slash-menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".cm-slash-menu")).toHaveCount(0);
  expect(await slashes()).toBe(before + 1);
});

test("a slash typed after text opens no menu", async ({ page }) => {
  await emptyLine(page);
  await page.keyboard.type("and/");
  await expect(page.locator(".cm-line", { hasText: /^and\/$/ })).toHaveCount(1);
  await expect(page.locator(".cm-slash-menu")).toHaveCount(0);
});

test("picking a heading from the insert menu writes one at the caret", async ({ page }) => {
  await emptyLine(page);
  await page.keyboard.press("ControlOrMeta+j");
  await expect(page.locator(".cm-slash-menu")).toBeVisible();
  await page.keyboard.type("head");
  await page.keyboard.press("Enter");
  const text = await page.locator(".cm-content").innerText();
  expect(text).toContain("##");
});

test("bold button wraps the selected word (formatMark parity)", async ({ page }) => {
  const firstLine = page.locator(".cm-line").first();
  await firstLine.dblclick();
  await expect(page.locator(".insert-bar-page")).toHaveClass(/\bactive\b/);
  await page.click('.insert-bar button[data-fmt="bold"]');
  const text = await page.locator(".cm-content").innerText();
  expect(text).toContain("**");
});
