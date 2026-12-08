import { test, expect, newPage } from "../../support/browser-test";

test.describe("footnote number returns to text", () => {
  test("pressing the number in the endnote list navigates to #fnref-1", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 820, height: 700 });
    await page.goto("/notes/");

    const numberLink = page.locator("#fn-1 > a.moss-footnote-number");
    await expect(numberLink).toHaveCount(1);
    await expect(numberLink).toHaveAttribute("href", "#fnref-1");
    await expect(numberLink).toHaveAttribute("tabindex", "-1");
    await expect(numberLink).toHaveAttribute("aria-hidden", "true");

    // Scroll down to the endnote list so returning to #fnref-1 is a real jump.
    await numberLink.scrollIntoViewIfNeeded();
    const depthBefore = await page.evaluate(() => window.scrollY);
    expect(depthBefore).toBeGreaterThan(200);

    await numberLink.click();

    await expect
      .poll(() => page.evaluate(() => window.location.hash))
      .toBe("#fnref-1");
    await expect
      .poll(() => page.evaluate(() => window.scrollY))
      .toBeLessThan(depthBefore - 100);
    await expect(page.locator("#fnref-1")).toBeInViewport();
  });

  test("pressing the number in the lifted phone sheet jumps to #fnref-1 and keeps the sheet up", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/notes/");

    const sheet = page.locator(".moss-footnotes-lifted");
    // Lift the sheet from the last marker (deep in the document), expand it,
    // and press note 1's number.
    await page.evaluate(() => {
      const refs = document.querySelectorAll<HTMLElement>(
        ".moss-footnote-ref a",
      );
      const last = refs[refs.length - 1];
      last.scrollIntoView({ block: "center" });
      last.click();
    });
    await page.locator(".moss-footnote-grab").click();
    await expect
      .poll(async () => (await sheet.boundingBox())!.height)
      .toBeGreaterThan(0.5 * 844);

    const depthBefore = await page.evaluate(() => window.scrollY);
    const number = page.locator("#fn-1 > a.moss-footnote-number");
    await expect(number).toHaveCount(1);
    await number.click();

    await expect(page.locator("#fnref-1")).toHaveClass(/moss-footnote-landed/);
    await expect(sheet).toHaveCount(1);
    await expect
      .poll(() => page.evaluate(() => window.scrollY))
      .toBeLessThan(depthBefore - 50);

    const mark = (await page.locator("#fnref-1").boundingBox())!;
    const sheetTop = (await sheet.boundingBox())!.y;
    expect(mark.y).toBeGreaterThanOrEqual(0);
    expect(mark.y + mark.height).toBeLessThan(sheetTop);
  });

  test("pressing the number works with scripts off", async ({ browser, baseURL }) => {
    const context = await browser.newContext({
      javaScriptEnabled: false,
      viewport: { width: 390, height: 844 },
    });
    const page = await newPage(context);
    try {
      await page.goto(`${baseURL}notes/`);
      const numberLink = page.locator("#fn-1 > a.moss-footnote-number");
      await expect(numberLink).toHaveCount(1);
      await numberLink.scrollIntoViewIfNeeded();
      const depthBefore = await page.evaluate(() => window.scrollY);
      expect(depthBefore).toBeGreaterThan(200);

      await numberLink.click();

      await expect
        .poll(() => page.evaluate(() => window.location.hash))
        .toBe("#fnref-1");
      await expect
        .poll(() => page.evaluate(() => window.scrollY))
        .toBeLessThan(depthBefore - 100);
      await expect(page.locator("#fnref-1")).toBeInViewport();
    } finally {
      await context.close();
    }
  });

  for (const width of [390, 820]) {
    test(`visual look, >=24x24 press area, no neighbour overlap, and non-paragraph notes at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 844 });
      await page.goto("/notes/");

      const n1 = page.locator("#fn-1 > .moss-footnote-number");
      const n2 = page.locator("#fn-2 > .moss-footnote-number");
      const n3 = page.locator("#fn-3 > .moss-footnote-number");
      const n4 = page.locator("#fn-4 > .moss-footnote-number");
      const n5 = page.locator("#fn-5 > .moss-footnote-number");
      const n7 = page.locator("#fn-7 > span.moss-footnote-number");

      // Uncited note is a span, never a link.
      await expect(n7).toHaveCount(1);
      await expect(page.locator("#fn-7 > a.moss-footnote-number")).toHaveCount(0);

      // Visual style matches the hanging-indent footnote number (12px, 600,
      // ui-accent, no underline) and sits at the li's top-left corner.
      const style = await n1.evaluate((el) => {
        const cs = getComputedStyle(el);
        const before = getComputedStyle(el, "::before");
        const liRect = el.parentElement!.getBoundingClientRect();
        const elRect = el.getBoundingClientRect();
        const accent = document.createElement("span");
        accent.style.color = "var(--moss-color-ui-accent)";
        el.parentElement!.append(accent);
        const usesAccent = before.color === getComputedStyle(accent).color;
        accent.remove();
        return {
          fontSize: parseFloat(cs.fontSize),
          fontWeight: Number(cs.fontWeight),
          textDecorationLine: cs.textDecorationLine,
          usesAccent,
          beforeContent: before.content,
          dx: Math.abs(elRect.left - liRect.left),
          dy: Math.abs(elRect.top - liRect.top),
        };
      });
      expect(style.fontSize).toBeCloseTo(12, 0.5);
      expect(style.fontWeight).toBe(600);
      expect(style.textDecorationLine).toBe("none");
      expect(style.usesAccent).toBe(true);
      expect(style.beforeContent).toMatch(/^(counter\(moss-fn\)|"1")$/);
      expect(style.dx).toBeLessThan(1);
      expect(style.dy).toBeLessThan(1);

      // Press area >= 24x24 px for cited notes.
      for (const loc of [n1, n2, n3, n4, n5]) {
        const box = (await loc.boundingBox())!;
        expect(box.width).toBeGreaterThanOrEqual(24);
        expect(box.height).toBeGreaterThanOrEqual(24);
      }

      // Two adjacent one-line notes (#fn-2 and #fn-3): press areas must not overlap.
      const box2 = (await n2.boundingBox())!;
      const box3 = (await n3.boundingBox())!;
      expect(box2.y + box2.height).toBeLessThanOrEqual(box3.y);

      // Notes starting with a list (#fn-4) or code block (#fn-5) get numbered.
      for (const [loc, expected] of [
        [n4, '"4"'],
        [n5, '"5"'],
      ] as const) {
        const content = await loc.evaluate(
          (el) => getComputedStyle(el, "::before").content,
        );
        expect(["counter(moss-fn)", expected]).toContain(content);
      }
      expect(await page.locator("#fn-4 ul li").first().evaluate(
        (el) => getComputedStyle(el).counterIncrement,
      )).toBe("none");
    });
  }

  test("vertical typesetting keeps the return arrow working", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 820, height: 700 });
    await page.goto("/vertical/");

    const backref = page.locator("#fn-1 .moss-footnote-backref");
    await expect(backref).toHaveCount(1);
    await backref.scrollIntoViewIfNeeded();
    await backref.click();

    await expect
      .poll(() => page.evaluate(() => window.location.hash))
      .toBe("#fnref-1");
    await expect(page.locator("#fnref-1")).toBeInViewport();
  });
});
