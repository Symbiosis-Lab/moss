import { test, expect } from "../../support/browser-test";
import { PICTURES_URL } from "../mock-site";

/**
 * The room below a file's last line. A jump from the preview puts its line a
 * third of the way down the editor, so the end of a long file needs room to
 * rise there. A file that fits gets none: the room would make it scroll, and
 * WebKit's scrollbar would narrow the reading measure. Both claims are layout,
 * which jsdom cannot produce.
 */

/** The jump's reveal line, as a fraction of the editor's height (REVEAL_FRACTION). */
const REVEAL_FRACTION = 1 / 3;

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto(PICTURES_URL);
  await page.waitForSelector(".cm-editor");
});

/** Replace the document and wait until the editor has measured it. */
const load = (page: import("@playwright/test").Page, doc: string) =>
  page.evaluate(async (d) => {
    (window as any).__harness.setContent(d);
    for (let i = 0; i < 3; i++) await new Promise((r) => requestAnimationFrame(r));
  }, doc);

test("a note that fits the editor does not scroll", async ({ page }) => {
  await load(page, "# A short note\n\nOne paragraph.\n");
  const g = await page.evaluate(() => {
    const sd = (window as any).__harness.view.scrollDOM as HTMLElement;
    return { scroll: sd.scrollHeight, client: sd.clientHeight };
  });
  expect(g.scroll, "the note's scroll height").toBeLessThanOrEqual(g.client);
});

test("a long note's last line can rise to a third of the way down", async ({ page }) => {
  const lines = Array.from({ length: 200 }, (_, i) => `Line ${i + 1} of a long note.`);
  await load(page, lines.join("\n\n") + "\n");
  const g = await page.evaluate(async (fraction) => {
    const view = (window as any).__harness.view;
    const sd = view.scrollDOM as HTMLElement;
    const lastTop = () =>
      view.lineBlockAt(view.state.doc.line(view.state.doc.lines - 1).from).top + view.documentTop - sd.getBoundingClientRect().top;
    // Twice: the first scroll draws lines whose heights were estimated, and
    // the second corrects for what they measure.
    for (let i = 0; i < 2; i++) {
      sd.scrollTop += lastTop() - sd.clientHeight * fraction;
      await new Promise((r) => requestAnimationFrame(r));
    }
    return { top: lastTop(), client: sd.clientHeight };
  }, REVEAL_FRACTION);
  expect(Math.abs(g.top - g.client * REVEAL_FRACTION), "the last line's distance from the reveal line, px").toBeLessThanOrEqual(2);
});
