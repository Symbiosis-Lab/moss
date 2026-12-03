import { test, expect } from "@playwright/test";
import { ARTICLE_TAGS, ARTICLE_URL } from "../mock-site";

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector("#moss-editor-root");
  // Wait for chips to render (async init). The bar sits in the reading column,
  // so the widest chips (here title and date) wait in the more menu.
  await page.locator(".chip-bar .chip").filter({ visible: true }).first().waitFor();
});

test("Chip bar renders chips for frontmatter fields with values", async ({
  page,
}) => {
  const chips = page.locator(".chip-bar .chip");
  const count = await chips.count();
  // Mock data has: title, date, tags, cover, draft → 5 fields with values
  expect(count).toBeGreaterThanOrEqual(3);
});

test("Each chip has data-key attribute", async ({ page }) => {
  const chips = page.locator(".chip-bar .chip");
  const count = await chips.count();
  for (let i = 0; i < count; i++) {
    const key = await chips.nth(i).getAttribute("data-key");
    expect(key).toBeTruthy();
  }
});

test("Boolean chip (draft) has bool-off class when false", async ({
  page,
}) => {
  const draftChip = page.locator('.chip-bar .chip[data-key="draft"]');
  await expect(draftChip).toBeVisible();
  await expect(draftChip).toHaveClass(/\bbool-off\b/);
});

test("Boolean chip toggles on click", async ({ page }) => {
  const draftChip = page.locator('.chip-bar .chip[data-key="draft"]');
  await expect(draftChip).toHaveClass(/\bbool-off\b/);

  await draftChip.click();
  await expect(draftChip).toHaveClass(/\bbool-on\b/);
});

test("Tag chip shows tag values", async ({ page }) => {
  const tagsChip = page.locator('.chip-bar .chip[data-key="tags"]');
  await expect(tagsChip).toBeVisible();

  const accents = tagsChip.locator(".chip-accent");
  const count = await accents.count();
  expect(count).toBe(ARTICLE_TAGS.length);
});

test("Clicking a non-boolean chip opens a popover", async ({ page }) => {
  await page.locator('.chip-bar .chip[data-key="tags"]').click();

  const pop = page.locator(".pop");
  await expect(pop).toBeVisible();

  // Popover has a header with the field's label
  await expect(pop.locator(".pop-title")).toHaveText("Tags");

  // Popover has an input
  const input = pop.locator(".pop-input");
  await expect(input).toBeVisible();
});

test("Clicking chip close button (×) closes popover", async ({ page }) => {
  await page.locator('.chip-bar .chip[data-key="tags"]').click();

  const pop = page.locator(".pop");
  await expect(pop).toBeVisible();

  await pop.locator(".pop-x").click();
  await expect(pop).not.toBeVisible();
});

test("Chips have 32px height", async ({ page }) => {
  const chip = page.locator(".chip-bar .chip").filter({ visible: true }).first();
  const box = await chip.boundingBox();
  expect(box).not.toBeNull();
  expect(box!.height).toBe(32);
});
