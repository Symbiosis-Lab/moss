import { test, expect, type Page } from "../../support/browser-test";

// Where a float lands is a live-layout question, and the margin notes are made
// by the site script, so this builds a real site and measures it.

interface Box {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

const WIDTHS = [1280, 1440];

async function open(page: Page, width: number, path: string): Promise<void> {
  await page.setViewportSize({ width, height: 900 });
  await page.goto(path);
  await page.waitForFunction(() => {
    const aside = document.querySelector("aside.moss-sidenote");
    return aside !== null && getComputedStyle(aside).display === "block";
  });
}

/** Page-absolute border boxes of every element `selector` matches. */
async function boxes(page: Page, selector: string): Promise<Box[]> {
  return page.$$eval(selector, (els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return {
        top: r.top + scrollY,
        bottom: r.bottom + scrollY,
        left: r.left + scrollX,
        right: r.right + scrollX,
      };
    }),
  );
}

async function one(page: Page, selector: string): Promise<Box> {
  const found = await boxes(page, selector);
  expect(found, `exactly one ${selector}`).toHaveLength(1);
  return found[0];
}

for (const width of WIDTHS) {
  test.describe(`at ${width}px`, () => {
    for (const kind of ["h2", "h3", "hr"]) {
      test(`a ${kind} does not wait for a long note above it`, async ({ page }) => {
        await open(page, width, `/plain-${kind}/`);
        const baseline = await one(page, `article.container > ${kind}`);

        await open(page, width, `/long-${kind}/`);
        const brk = await one(page, `article.container > ${kind}`);
        const [note] = await boxes(page, "aside.moss-sidenote");
        expect(note.bottom, "the note must reach past the break, or this proves nothing").toBeGreaterThan(brk.top);
        expect(Math.abs(brk.top - baseline.top)).toBeLessThanOrEqual(1);
      });
    }

    test("notes either side of a heading stack without overlapping", async ({ page }) => {
      await open(page, width, "/stack/");
      const heading = await one(page, "article.container > h2");
      const [first, second] = await boxes(page, "aside.moss-sidenote");
      expect(second, "the page must carry both notes").toBeDefined();
      expect(first.bottom, "the first note must run past the heading").toBeGreaterThan(heading.top);
      expect(second.top).toBeGreaterThanOrEqual(first.bottom - 0.5);
    });

    test("a heading clears a wrap picture on either side", async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/wrap/");
      const [afterLeft, afterRight] = await boxes(page, "article.container > h2");
      const left = await one(page, "article .moss-align-left");
      const right = await one(page, "article .moss-align-right");
      expect(afterLeft.top).toBeGreaterThanOrEqual(left.bottom);
      expect(afterRight.top).toBeGreaterThanOrEqual(right.bottom);
    });

    test("a heading after a right wrap picture clears it even with a note beside it", async ({ page }) => {
      await open(page, width, "/mixed/");
      const heading = await one(page, "article.container > h2");
      const picture = await one(page, "article .moss-align-right");
      expect(heading.top).toBeGreaterThanOrEqual(picture.bottom);
    });

    test("a wide band starts below a note that would reach it", async ({ page }) => {
      await open(page, width, "/band/");
      const band = await one(page, 'article.container > [data-width="wide"]');
      const [note] = await boxes(page, "aside.moss-sidenote");
      expect(band.right, "the band must reach under the note, or this proves nothing").toBeGreaterThan(note.left);
      expect(band.top).toBeGreaterThanOrEqual(note.bottom);
    });

    test("the article holds its last note", async ({ page }) => {
      await open(page, width, "/end/");
      const article = await one(page, "article.container");
      const [note] = await boxes(page, "aside.moss-sidenote");
      const last = (await boxes(page, "article.container > p")).at(-1)!;
      expect(note.bottom, "the note must run past the last paragraph, or this proves nothing").toBeGreaterThan(last.bottom);
      expect(article.bottom).toBeGreaterThanOrEqual(note.bottom);
    });

    // A heading may stop clearing the right side only because the nav-controls
    // float is never taller than the title it sits beside; a page with no
    // visible title gets no such float.
    test("the nav-controls float ends above the first heading", async ({ page }) => {
      await open(page, width, "/title/");
      const floatBottom = await page.$eval("article.container", (article) => {
        const style = getComputedStyle(article, "::before");
        if (style.float === "none") return null;
        // The float starts at the article's content edge.
        return article.getBoundingClientRect().top + scrollY + parseFloat(getComputedStyle(article).paddingTop) + parseFloat(style.height);
      });
      expect(floatBottom, "the page must carry the nav-controls float, or this proves nothing").not.toBeNull();
      const heading = await one(page, "article.container > h2");
      expect(heading.top).toBeGreaterThanOrEqual(floatBottom!);
    });
  });
}

for (const width of [390, 1280]) {
  test(`only ordinary Chinese prose is justified at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/passages/");
    await expect(page.locator("html")).toHaveAttribute("lang", "zh-Hans");
    const prose = page.getByText("这段中文谈论河流", { exact: false });
    const english = page.getByText("This English paragraph", { exact: false });
    const address = page.getByText("更多资料见", { exact: false });
    await expect(prose).toHaveCSS("text-align", "justify");
    await expect(english).toHaveCSS("text-align", "start");
    await expect(address).toHaveCSS("text-align", "start");
  });
}
