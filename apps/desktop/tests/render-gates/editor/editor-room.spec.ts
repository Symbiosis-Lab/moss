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

/** Where the last line sits in the pane after the person has scrolled as far as the editor goes: a whole line in view, or not. */
const atTheEnd = (page: import("@playwright/test").Page) =>
  page.evaluate(async () => {
    const view = (window as any).__harness.view;
    const sd = view.scrollDOM as HTMLElement;
    for (let i = 0; i < 3; i++) {
      sd.scrollTop = sd.scrollHeight;
      await new Promise((r) => requestAnimationFrame(r));
    }
    const pane = sd.getBoundingClientRect();
    const last = view.lineBlockAt(view.state.doc.length);
    const top = last.top + view.documentTop - pane.top;
    return { top, bottom: top + last.height, pane: sd.clientHeight };
  });

/** The editor's height, as a share of the window the file tree leaves it. */
const setPane = (page: import("@playwright/test").Page, px: number) =>
  page.evaluate(async (h) => {
    const host = document.querySelector(".cm-editor")!.parentElement as HTMLElement;
    host.style.height = `${h}px`;
    host.style.flex = "none";
    for (let i = 0; i < 3; i++) await new Promise((r) => requestAnimationFrame(r));
  }, px);

const LONG = Array.from({ length: 200 }, (_, i) => `Line ${i + 1} of a long note.`).join("\n\n") + "\n";

for (const pane of [300, 240]) {
  test(`at the very end of a long note in a pane ${pane}px high its last line is in view`, async ({ page }) => {
    await load(page, LONG);
    await setPane(page, pane);
    const g = await atTheEnd(page);
    expect(g.pane, "the pane is as set").toBeLessThanOrEqual(pane);
    expect(g.top, "the last line starts inside the pane").toBeGreaterThanOrEqual(0);
    expect(g.bottom, "the last line ends inside the pane").toBeLessThanOrEqual(g.pane);
  });
}

test("the room follows the pane when it is resized and the window is not", async ({ page }) => {
  await load(page, LONG);
  await setPane(page, 500);
  await setPane(page, 260);
  const room = () => page.evaluate(() => parseFloat(getComputedStyle((window as any).__harness.view.contentDOM).marginBottom));
  // Nothing scrolls or types: only the pane's own size reaches the room.
  await expect.poll(room, "the room, from the pane alone").toBeLessThanOrEqual(260 * (2 / 3));
  const g = await atTheEnd(page);
  expect(g.top, "after the pane shrank, the last line starts inside it").toBeGreaterThanOrEqual(0);
  expect(g.bottom, "and ends inside it").toBeLessThanOrEqual(g.pane);
});

test("the room is the same before the editor has the focus, with it and after it is lost", async ({ page }) => {
  await load(page, LONG);
  await setPane(page, 300);
  const room = () => page.evaluate(() => parseFloat(getComputedStyle((window as any).__harness.view.contentDOM).marginBottom));
  await expect.poll(room, "the room is set before any focus").toBeGreaterThan(0);
  const before = await room();
  await page.locator(".cm-content").click();
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => (window as any).__harness.view.hasFocus), "the editor has the focus").toBe(true);
  expect(await room(), "with the focus").toBe(before);
  await page.evaluate(() => (window as any).__harness.view.contentDOM.blur());
  await page.waitForTimeout(300);
  expect(await room(), "after the focus is lost").toBe(before);
});
