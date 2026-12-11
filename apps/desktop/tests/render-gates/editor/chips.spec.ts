import { test, expect, type Page } from "../../support/browser-test";
import { ARTICLE_TAGS, ARTICLE_URL } from "../mock-site";

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector("#moss-editor-root");
  // Wait for chips to render (async init).
  await page.locator(".chip-bar .chip").filter({ visible: true }).first().waitFor();
});

/**
 * The bar sits in the reading column and hides its lowest-priority chips
 * first, so draft and tags wait in "+N" behind title, date and cover. A person
 * brings one forward from that menu, which opens its editor, and closes it.
 */
async function bringForward(page: Page, key: string, label: string) {
  const chip = page.locator(`.chip-bar .chip[data-key="${key}"]`);
  await expect(chip).toBeHidden();
  await page.locator(".chip-bar .chip-unified-btn").click();
  await page.locator(".orow", { has: page.locator(".ok", { hasText: label }) }).click();
  await page.locator(".pop .pop-x").click();
  await expect(page.locator(".pop")).not.toBeVisible();
  await expect(chip).toBeVisible();
  return chip;
}

test("Chip bar renders chips for frontmatter fields with values", async ({
  page,
}) => {
  const chips = page.locator(".chip-bar .chip");
  const count = await chips.count();
  // The article has title, date, tags, cover and draft.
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
  const draftChip = await bringForward(page, "draft", "Draft");
  await expect(draftChip).toHaveClass(/\bbool-off\b/);
});

test("Boolean chip toggles on click", async ({ page }) => {
  const draftChip = await bringForward(page, "draft", "Draft");
  await expect(draftChip).toHaveClass(/\bbool-off\b/);

  await draftChip.click();
  await expect(draftChip).toHaveClass(/\bbool-on\b/);
});

test("Tag chip shows tag values", async ({ page }) => {
  const tagsChip = await bringForward(page, "tags", "Tags");

  const accents = tagsChip.locator(".chip-accent");
  const count = await accents.count();
  expect(count).toBe(ARTICLE_TAGS.length);
});

test("Clicking a non-boolean chip opens a popover", async ({ page }) => {
  await (await bringForward(page, "tags", "Tags")).click();

  const pop = page.locator(".pop");
  await expect(pop).toBeVisible();

  // Popover has a header with the field's label
  await expect(pop.locator(".pop-title")).toHaveText("Tags");

  // Popover has an input
  const input = pop.locator(".pop-input");
  await expect(input).toBeVisible();
});

test("Clicking chip close button (×) closes popover", async ({ page }) => {
  await (await bringForward(page, "tags", "Tags")).click();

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
