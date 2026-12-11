import { test, expect } from "../../support/browser-test";
import { PICTURES_URL } from "../mock-site";

/**
 * A `:::` fence body keeps every embed's source line, and draws a picture small
 * below its line. The
 * picture is always there so that nothing moves when the caret reaches the line
 * and the focus point has something to sit on; it is small because a fence body
 * is structure, and the preview shows the real layout.
 *
 * The density claim is a NUMBER no jsdom test can produce: a grid's cells must
 * not each grow into a full-column picture, which would turn six cells into
 * thousands of pixels of scrolling. jsdom implements no layout, so the heights
 * below are measured in the real engines.
 *
 * The images 404: the harness hands back `moss-source://` URLs no browser can
 * fetch. Deliberate: the property under test is a box, not a picture.
 */

/** The editor's cap on a fence picture's height, in px. */
const SMALL = 120;

test.beforeEach(async ({ page }) => {
  await page.goto(PICTURES_URL);
  await page.waitForSelector(".cm-editor");
  // `.cm-editor` mounts before the first decoration pass runs, so waiting on it
  // alone leaves the tests racing the picture they count — a raw `evaluate`
  // does not retry the way a locator does.
  await page.waitForSelector(".cm-lp-image-block");
});

test("a fence body's image keeps its source line, one line tall, with a small picture below", async ({ page }) => {
  const m = await page.evaluate(() => {
    const lines = [...document.querySelectorAll(".cm-line")] as HTMLElement[];
    const img = lines.find((l) => l.textContent === "![](dumplings.jpg)")!;
    const plain = lines.find((l) => !l.className.includes("cm-sc-line") && l.textContent!.length > 0)!;
    const below = img?.nextElementSibling;
    return {
      found: !!img,
      imgHeight: img?.getBoundingClientRect().height,
      plainHeight: plain.getBoundingClientRect().height,
      tokens: document.querySelectorAll(".cm-media-token").length,
      picture: below?.matches(".cm-lp-image-row") ? below.querySelector(".cm-lp-image-block")!.getBoundingClientRect().height : null,
      handle: !!below?.querySelector(".cm-lp-image-handle"),
    };
  });
  expect(m.found, "the fence body's source characters are on screen").toBe(true);
  expect(m.tokens, "no one-line token stands in for them").toBe(0);
  // Compared against a sibling rather than a constant, so the assertion
  // survives a change to the editor's line height.
  expect(m.imgHeight).toBeLessThanOrEqual(m.plainHeight + 1);
  expect(m.picture, "a picture is drawn below the line").not.toBeNull();
  expect(m.picture!).toBeLessThanOrEqual(SMALL + 1);
  expect(m.handle, "a cell's width is the grid's, so there is nothing to resize").toBe(false);
});

test("a six-cell grid stays under half the height of the same six pictures outside a fence", async ({ page }) => {
  // The decision behind the small picture, as a measurement: with a full block
  // picture under each source line the grid would grow like the free-standing
  // stack does.
  const six = (sep: string) => Array.from({ length: 6 }, () => "![](dumplings.jpg)").join(sep);
  const measure = (doc: string) =>
    page.evaluate((d) => {
      (window as any).__harness.setContent(d);
      const v = (window as any).__harness.view;
      return v.contentDOM.scrollHeight as number;
    }, doc);
  const inFence = await measure(`:::grid\n${six("\n+++\n")}\n:::\n`);
  const outside = await measure(`${six("\n\n")}\n`);
  expect(inFence).toBeLessThan(outside / 2);
});

test("the same image outside a fence is drawn at reading size", async ({ page }) => {
  // The rule is about the container, not about images: two small pictures in
  // the grid's cells, one body picture that may be taller and can be resized.
  await expect(page.locator(".cm-lp-image-block")).toHaveCount(3);
  await expect(page.locator(".cm-lp-image-handle")).toHaveCount(1);
});
