/**
 * Copying a heading copies the heading, not "Heading#".
 *
 * See tests/e2e/helpers/gate-sites.ts → HEADING_ANCHOR_GATE for why this needs
 * a browser, and why it needs both of them.
 *
 * Every section heading carries a permalink, whatever the page's length
 * (`/short/`), the home page's included; a level-1 title never does.
 */
import { test, expect, type Page } from "../../support/browser-test";
import { atWidths, gotoFramed } from "../../support/framed-page";
import { gatePort } from "../../../playwright/gate-ports";

/** The link is empty: its glyph is ::after and its press area ::before. */
const drawn = (a: Element, part: "::after" | "::before") => {
  const cs = getComputedStyle(a, part);
  const left = a.getBoundingClientRect().left + parseFloat(cs.left);
  const top = a.getBoundingClientRect().top + parseFloat(cs.top);
  return { left, right: left + parseFloat(cs.width), x: left + parseFloat(cs.width) / 2, y: top + parseFloat(cs.height) / 2, width: parseFloat(cs.width), height: parseFloat(cs.height), ring: cs.outlineStyle, ringWidth: parseFloat(cs.outlineWidth) };
};
const withDrawn = (page: Page) => page.addInitScript(`window.drawn = ${drawn.toString()}`);
declare global {
  interface Window {
    drawn: typeof drawn;
  }
}

test.describe("heading anchor", () => {
  test.beforeEach(({ page }) => withDrawn(page));

  test("selecting a heading does not select its permalink", async ({
    page,
  }) => {
    await page.goto("/page/");

    const selected = await page.evaluate(() => {
      const h = document.querySelector<HTMLElement>("h2#introduction")!;
      const range = document.createRange();
      range.selectNodeContents(h);
      const sel = getSelection()!;
      sel.removeAllRanges();
      sel.addRange(range);
      return sel.toString();
    });

    // The whole point. Before the glyph moved into `::after` this read
    // "Introduction#" in WebKit.
    expect(selected.trim()).toBe("Introduction");
    expect(selected).not.toContain("#");
  });

  test("a drag across the heading and the body below it copies neither", async ({
    page,
  }) => {
    // selectNodeContents above is the tidy case. A reader drags, and a drag
    // that starts above the heading and ends in the paragraph produces a range
    // the engine serializes differently — this is the case the original
    // `user-select: none` was written for and the one WebKit got wrong.
    await page.goto("/page/");

    const selected = await page.evaluate(() => {
      const h = document.querySelector<HTMLElement>("h2#introduction")!;
      const p = h.nextElementSibling!;
      const range = document.createRange();
      range.setStartBefore(h);
      range.setEndAfter(p);
      const sel = getSelection()!;
      sel.removeAllRanges();
      sel.addRange(range);
      return sel.toString();
    });

    expect(selected).toContain("Introduction");
    expect(selected).not.toContain("#");
  });

  test("the permalink is still there, and still paints a #", async ({
    page,
  }) => {
    // Removing the glyph from the document must not remove the affordance —
    // this is what stops the fix above from being "delete the anchor".
    await page.goto("/page/");

    const anchor = page.locator("h2#introduction .moss-heading-anchor");
    await expect(anchor).toHaveCount(1);
    await expect(anchor).toHaveAttribute("href", "#introduction");

    const painted = await page.evaluate(() =>
      getComputedStyle(
        document.querySelector("h2#introduction .moss-heading-anchor")!,
        "::after",
      ).content,
    );
    expect(painted).toBe('"#"');
  });

  test("a home-page section carries a permalink, like any page's", async ({
    page,
  }) => {
    await page.goto("/");

    const h = page.locator("h2#introduction");
    await expect(h).toHaveCount(1);
    await expect(
      page.locator("h2#introduction .moss-heading-anchor"),
    ).toHaveCount(1);
  });

  test("a grid cell's heading is a card title and carries no permalink", async ({
    page,
  }) => {
    await page.goto("/");

    const cellHeadings = page.locator(".moss-grid-card h3");
    await expect(cellHeadings).toHaveCount(2);
    await expect(
      page.locator(".moss-grid-card .moss-heading-anchor"),
    ).toHaveCount(0);
  });

  test("the permalink adds no sideways scroll and moves no line, hidden, on hover and on focus", async ({
    page,
  }) => {
    // Headings that end in a year range at a large size fill their last line at
    // some width, so sweep phone widths rather than trusting two lucky ones.
    const frame = await gotoFramed(page, "/edge/");
    await frame.addStyleTag({ content: "h2 { font-size: 2.6rem; }" });
    // This heading fills its last line at some of these widths, so a mark that takes room moves a line.
    const heading = frame.locator("h2").nth(8);
    const anchor = heading.locator(".moss-heading-anchor");
    const widths = Array.from({ length: 81 }, (_, i) => 340 + i);
    const measure = () => {
      const h = document.querySelectorAll("h2")[8];
      const a = h.querySelector(".moss-heading-anchor")!;
      const g = window.drawn(a, "::after");
      return {
        scroll: document.documentElement.scrollWidth,
        height: h.getBoundingClientRect().height,
        hovered: h.matches(":hover"),
        focused: a.matches(":focus-visible"),
        ring: { style: g.ring, width: g.ringWidth, left: g.left, right: g.right },
      };
    };
    const rest = await atWidths(frame, widths, measure);

    await heading.hover();
    const hovered = await atWidths(frame, widths, measure);

    await page.mouse.move(0, 0);
    await page.keyboard.press("Tab");
    await anchor.focus();
    const focused = await atWidths(frame, widths, measure);
    await anchor.blur();

    widths.forEach((width, i) => {
      const [r, h, f] = [rest[i], hovered[i], focused[i]];
      expect([r.hovered, r.focused], `${width}px at rest`).toEqual([false, false]);
      expect(r.scroll, `${width}px at rest`).toBeLessThanOrEqual(width);

      expect(h.hovered, `${width}px hovered`).toBe(true);
      expect(h.scroll, `${width}px hovered`).toBeLessThanOrEqual(width);
      expect(h.height, `${width}px: hover moves no line`).toBe(r.height);

      expect([f.hovered, f.focused], `${width}px focused`).toEqual([false, true]);
      expect(f.scroll, `${width}px focused`).toBeLessThanOrEqual(width);
      expect(f.height, `${width}px: focus moves no line`).toBe(r.height);
      expect(f.ring.style, `${width}px: a focus ring`).not.toBe("none");
      expect(f.ring.width).toBeGreaterThan(0);
      expect(f.ring.left, `${width}px: the mark's start is in the window`).toBeGreaterThanOrEqual(0);
      expect(f.ring.right, `${width}px: the mark's end is in the window`).toBeLessThanOrEqual(width);
    });
    await heading.hover();
    await expect(anchor).toHaveCSS("opacity", "1");
  });

  /** Each heading's height with its mark, then with the mark gone. Runs in the page. */
  const markedAndBare = () => {
    const heights = () => [...document.querySelectorAll("article h2")].map((h) => h.getBoundingClientRect().height);
    const marked = heights();
    const off = document.createElement("style");
    off.textContent = ".moss-heading-anchor { display: none !important; }";
    document.head.append(off);
    const bare = heights();
    off.remove();
    return { marked, bare };
  };

  test("a heading wraps as it would with no mark", async ({ page }) => {
    const frame = await gotoFramed(page, "/edge/");
    const widths = [...Array.from({ length: 81 }, (_, i) => 340 + i), 1280];
    for (const size of ["1.6rem", "2.6rem"]) {
      await frame.addStyleTag({ content: `h2 { font-size: ${size}; }` });
      await frame.evaluate(() => document.fonts.ready.then(() => {}));
      (await atWidths(frame, widths, markedAndBare)).forEach(({ marked, bare }, i) => {
        expect(marked.length).toBeGreaterThan(0);
        expect(marked, `${size} at ${widths[i]}px`).toEqual(bare);
      });
    }
  });

  test("a heading that ends in a wide closing mark wraps as it would with no mark", async ({ page }) => {
    // Chromium 149 (not 153) narrows the closing mark to fit its line only where
    // nothing but an inline box follows it, and only in a font that has the
    // narrow form: the system's default CJK font may not, so the test names two.
    const frame = await gotoFramed(page, "/wide-end/");
    const widths = Array.from({ length: 111 }, (_, i) => 320 + i);
    const taller: string[] = [];
    for (const rule of ["font-size: 20px", "font-size: 22.6px", "font-size: 22.6px; text-wrap: balance"]) {
      await frame.addStyleTag({ content: `article h2 { font-family: "Hiragino Sans", "Noto Sans CJK SC"; text-wrap: wrap; ${rule}; }` });
      await frame.evaluate(() => document.fonts.ready.then(() => {}));
      (await atWidths(frame, widths, markedAndBare)).forEach(({ marked, bare }, w) => {
        expect(marked.length).toBeGreaterThan(0);
        marked.forEach((height, i) => height === bare[i] || taller.push(`${rule}, ${widths[w]}px, heading ${i}: ${height} for ${bare[i]}`));
      });
    }
    expect(taller).toEqual([]);
  });

  test("a heading stands as tall as it would with no mark, however tight its lines or long its word", async ({ page }) => {
    const boxes = () =>
      page.locator("article h2").evaluateAll((hs) =>
        hs.map((h) => {
          const cs = getComputedStyle(h);
          const b = h.getBoundingClientRect();
          const size = cs.writingMode === "horizontal-tb" ? b.height : b.width;
          return { size, lines: Math.round(size / parseFloat(cs.lineHeight)) };
        }),
      );
    const seen = new Set<number>();
    for (const mode of ["horizontal-tb", "vertical-rl"]) {
      for (const font of ["46px/0.82", "88px/0.82", "48px/48px", "30px/1"]) {
        await page.goto("/edge/");
        await page.addStyleTag({ content: `article { writing-mode: ${mode}; block-size: auto; max-block-size: none; } article h2 { font: 400 ${font} var(--moss-font-heading); }` });
        for (const width of [390, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          const marked = await boxes();
          const off = await page.addStyleTag({ content: ".moss-heading-anchor { display: none !important; }" });
          expect(marked, `${mode} ${font} at ${width}px`).toEqual(await boxes());
          await off.evaluate((style) => (style as Element).remove());
          marked.forEach((m) => seen.add(Math.min(m.lines, 2)));
        }
      }
    }
    expect([...seen].sort(), "headings of one line and of more").toEqual([1, 2]);
  });

  /** Opens a page whose theme has `css`, there before any script runs. */
  const openThemed = async (page: Page, path: string, css: string) => {
    await page.route(`**${path}`, async (route) => {
      const response = await route.fetch();
      const body = (await response.text()).replace("</head>", `<style>${css}</style></head>`);
      await route.fulfill({ response, body });
    });
    await page.goto(path);
  };
  const headingBoxes = (page: Page) =>
    page.locator("article h2").evaluateAll((hs) => hs.map((h) => h.getBoundingClientRect().height));
  /** The boxes with no mark, and without the empty span that answers a heading's old id.
   *  Not `addStyleTag`, which never returns on a page without JavaScript. */
  const bareBoxes = (page: Page) =>
    page.evaluate(() => {
      const off = document.createElement("style");
      off.textContent = ".moss-heading-anchor, article h2 > span:empty { display: none !important; }";
      document.head.append(off);
      const boxes = [...document.querySelectorAll("article h2")].map((h) => h.getBoundingClientRect().height);
      off.remove();
      return boxes;
    });

  for (const layout of ["display: flex", "display: inline-flex", "display: flex; flex-direction: column", "display: grid"]) {
    for (const path of ["/ends/", "/edge/"]) {
      test(`a heading a theme lays out with ${layout} and a gap stands as it would with no mark, on ${path}`, async ({ page }) => {
        await openThemed(page, path, `article h2 { ${layout}; gap: 10px; font-size: 30px; }`);
        for (const width of [390, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          expect(await headingBoxes(page), `at ${width}px`).toEqual(await bareBoxes(page));
        }
      });
    }
  }

  test("the mark after an author's element is shown where the heading is no flex box, and only there", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 800 });
    await openThemed(page, "/ends/", "@media (min-width: 768px) { article h2 { display: flex; gap: 10px; } }");
    const shown = () =>
      page.locator("article h2").evaluateAll((hs) =>
        hs.map((h) => h.querySelector(".moss-heading-anchor")!.getClientRects().length > 0),
      );
    await expect.poll(shown).toEqual([true, true, true, true]);
    await page.setViewportSize({ width: 1280, height: 800 });
    await expect.poll(shown).toEqual([true, false, false, false]);
    await page.setViewportSize({ width: 390, height: 800 });
    await expect.poll(shown).toEqual([true, true, true, true]);
  });

  test("a heading's old id lands where its id does, however a theme lays the heading out", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 300 });
    for (const layout of ["block", "flex", "grid"]) {
      await openThemed(page, "/ends/", `article h2 { display: ${layout}; gap: 10px; align-items: center; font-size: 30px; }`);
      const landed = await page.locator("article h2:has(> span:empty)").evaluateAll((hs) =>
        hs.map((h) => {
          const at = (id: string) => {
            scrollTo(0, 0);
            location.hash = encodeURIComponent(id);
            return Math.round(scrollY);
          };
          return [at(h.querySelector("span")!.id), at(h.id)];
        }),
      );
      expect(landed.length).toBeGreaterThan(1);
      for (const [old, now] of landed) {
        expect(now).toBeGreaterThan(0);
        expect(Math.abs(old - now), layout).toBeLessThanOrEqual(1);
      }
      await page.unrouteAll();
    }
  });

  for (const layout of ["display: block", "display: flex"]) {
    test(`a ${layout} heading that fills its line widens no page whose gutter is narrower than the token`, async ({ page }) => {
      for (const direction of ["ltr", "rtl"]) {
        await openThemed(page, "/ends/", `html { direction: ${direction}; } article.container { --moss-container-padding: 16px; padding-inline: 12px; } article h2 { ${layout}; justify-content: end; text-align: end; }`);
        for (const width of [390, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          await expect
            .poll(() => page.evaluate(() => document.documentElement.scrollWidth), { message: `${direction} at ${width}px` })
            .toBeLessThanOrEqual(width);
        }
        await page.unrouteAll();
      }
    });
  }

  test.describe("without JavaScript", () => {
    test.use({ javaScriptEnabled: false });
    test("every heading stands as it does with it", async ({ page }) => {
      for (const css of ["", "article h2 { display: grid; gap: 10px; font-size: 30px; }"]) {
        await openThemed(page, "/ends/", css);
        for (const width of [390, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          expect(await headingBoxes(page), `${css} at ${width}px`).toEqual(await bareBoxes(page));
        }
        await page.unrouteAll();
      }
    });
  });

  test("the mark covers no letter, in either direction", async ({ page }) => {
    await page.goto("/edge/");
    for (const direction of ["ltr", "rtl"]) {
      const style = await page.addStyleTag({ content: `article h2 { direction: ${direction}; }` });
      for (const width of [390, 1280]) {
        await page.setViewportSize({ width, height: 800 });
        const covered = await page.locator("article h2").evaluateAll((hs) =>
          hs.flatMap((h) => {
            const a = h.querySelector(".moss-heading-anchor")!;
            const glyph = window.drawn(a, "::after");
            const top = glyph.y - glyph.height / 2;
            const r = document.createRange();
            r.setStart(h, 0);
            r.setEndBefore(a);
            return [...r.getClientRects()]
              .filter((b) => b.left < glyph.right && b.right > glyph.left && b.top < top + glyph.height && b.bottom > top)
              .map(() => h.textContent);
          }),
        );
        expect(covered, `${direction}, at ${width}px`).toEqual([]);
      }
      await style.evaluate((s) => (s as Element).remove());
    }
  });

  test("the mark trails the heading text on the same baseline, wrapped or not", async ({ page }) => {
    // A zero-size inline-block's bottom edge is its line's baseline, so a
    // probe after the heading's last word and one inside the permalink give
    // the two baselines without reading glyph metrics. The text's probe is gone
    // before the mark is read: the link is styled by the element before it.
    const baselines = (selector: string) =>
      page.locator(selector).evaluateAll((headings) =>
        headings.map((h) => {
          const probe = () => {
            const p = document.createElement("span");
            p.style.cssText = "display:inline-block;width:0;height:0";
            return p;
          };
          const a = h.querySelector(".moss-heading-anchor")!;
          const text = probe();
          const mark = probe();
          // The glyph's box is ::after, so its baseline is read in a twin of it.
          const twin = document.createElement("span");
          const drawn = getComputedStyle(a, "::after");
          twin.style.cssText = `position:absolute;top:${drawn.top};line-height:${drawn.lineHeight};white-space:nowrap`;
          twin.append("#", mark);
          a.before(text);
          const { bottom, right } = text.getBoundingClientRect();
          text.remove();
          a.append(twin);
          const out = {
            text: bottom,
            mark: mark.getBoundingClientRect().bottom,
            markLeft: a.getBoundingClientRect().left,
            textRight: right,
          };
          twin.remove();
          return out;
        }),
      );

    // A ruled heading, as a theme draws one: padding and a border above the text.
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/page/");
    await page.addStyleTag({
      content: "h2{padding-block-start:1.25rem;border-block-start:2px solid #888;line-height:1.4}",
    });
    for (const b of await baselines("h2#introduction")) {
      expect(Math.abs(b.mark - b.text), "ruled h2").toBeLessThanOrEqual(1);
      expect(b.markLeft, "the mark follows the text").toBeGreaterThanOrEqual(b.textRight);
    }

    // Headings that wrap on a phone: the mark stays on the last line.
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/edge/");
    const wrapped = await baselines("article h2:has(.moss-heading-anchor)");
    expect(wrapped.length).toBeGreaterThan(3);
    for (const b of wrapped) {
      expect(Math.abs(b.mark - b.text), "wrapped h2").toBeLessThanOrEqual(1);
    }
  });

  test("the mark stays beside the last letter at every phone width, where a theme balances its headings", async ({ page }) => {
    await page.goto("/edge/");
    await page.addStyleTag({ content: "h2 { text-wrap: balance; }" });
    const astray: string[] = [];
    for (let width = 320; width <= 430; width++) {
      await page.setViewportSize({ width, height: 800 });
      const found = await page.locator("article h2").evaluateAll((hs) =>
        hs.flatMap((h) => {
          const a = h.querySelector(".moss-heading-anchor")!;
          const range = document.createRange();
          range.setStart(h, 0);
          range.setEndBefore(a);
          const last = [...range.getClientRects()].pop()!;
          const mark = a.getBoundingClientRect();
          const middle = (mark.top + mark.bottom) / 2;
          const beside = Math.abs(mark.left - last.right) <= 1 && middle > last.top && middle < last.bottom;
          return beside ? [] : [h.textContent!];
        }),
      );
      astray.push(...found.map((heading) => `${width}px ${heading}`));
    }
    expect(astray).toEqual([]);
  });

  test("a CJK heading keeps its mark on the last line, beside the last character", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.goto("/edge/");
    const heading = page.locator("article h2", { hasText: "港口" });
    const lines = await heading.evaluate((h) => {
      const a = h.querySelector(".moss-heading-anchor")!.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(h.querySelector(".moss-heading-end")!.firstChild!);
      const text = [...range.getClientRects()];
      const last = text[text.length - 1];
      return { lines: new Set(text.map((r) => Math.round(r.top))).size, markMiddle: (a.top + a.bottom) / 2, lastTop: last.top, lastBottom: last.bottom };
    });
    expect(lines.lines, "the heading wraps at 360px").toBeGreaterThan(1);
    expect(lines.markMiddle).toBeGreaterThan(lines.lastTop);
    expect(lines.markMiddle).toBeLessThan(lines.lastBottom);
  });

  test("revealing the mark changes no heading's box", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/edge/");
    const boxes = () =>
      page.evaluate(() =>
        [...document.querySelectorAll("article h2")].map((h) => {
          const r = h.getBoundingClientRect();
          const a = h.querySelector(".moss-heading-anchor")!.getBoundingClientRect();
          return [r.width, r.height, a.left - r.left, a.top - r.top, a.height];
        }),
      );
    await page.mouse.move(0, 0);
    const rest = await boxes();
    const headings = page.locator("article h2");
    for (let i = 0; i < (await headings.count()); i++) {
      await headings.nth(i).hover();
      expect((await boxes())[i], `heading ${i} hovered`).toEqual(rest[i]);
    }
  });

  test("the mark's hit area is at least 24 by 24 px, whatever the glyph's size", async ({ page }) => {
    await page.goto("/page/");
    const anchor = page.locator("h2#introduction .moss-heading-anchor");
    const target = await anchor.evaluate((a) => {
      const { x: cx, y: cy } = window.drawn(a, "::after");
      const press = window.drawn(a, "::before");
      const hit = (x: number, y: number) => document.elementFromPoint(x, y) === a;
      return {
        width: press.width,
        height: press.height,
        edges: [hit(cx - 11, cy), hit(cx + 11, cy), hit(cx, cy - 11), hit(cx, cy + 11)],
      };
    });
    expect(target.width).toBeGreaterThanOrEqual(24);
    expect(target.height).toBeGreaterThanOrEqual(24);
    expect(target.edges, "points 11px from the glyph's centre reach the link").toEqual([true, true, true, true]);
  });

  for (const width of [390, 1280]) {
    test(`a short page's headings show the mark on hover and focus, a card's and the footer's never, at ${width}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/short/");
      const mark = page.locator("h2#introduction .moss-heading-anchor");
      await expect(page.locator("h2#background .moss-heading-anchor")).toHaveCount(1);
      await expect(page.locator("h3#plain-card .moss-heading-anchor")).toHaveCount(0);
      await expect(page.locator("h3#named-card .moss-heading-anchor")).toHaveCount(1);
      await expect(page.locator("footer h2")).toHaveCount(1);
      await expect(page.locator("footer .moss-heading-anchor")).toHaveCount(0);

      await expect(mark).toHaveCSS("opacity", "0");
      await page.locator("h2#introduction").hover();
      await expect(mark).toHaveCSS("opacity", "1");
      await page.mouse.move(0, 0);
      await expect(mark).toHaveCSS("opacity", "0");
      await page.keyboard.press("Tab");
      await mark.focus();
      await expect(mark).toHaveCSS("opacity", "1");
    });
  }

  for (const [size, gutter] of [["1.6rem", "16px"], ["64px", "40px"]]) {
    test(`the glyph ends inside the gutter, at ${size} beside ${gutter}`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto("/edge/");
      await page.addStyleTag({ content: `article.container { --moss-container-padding: ${gutter}; } article h2 { font-size: ${size}; }` });
      const marks = await page.locator("article h2 .moss-heading-anchor").evaluateAll((as) =>
        as.map((a) => {
          const glyph = window.drawn(a, "::after");
          const text = a.getBoundingClientRect().left;
          return { gap: glyph.left - text, past: glyph.right - text, gutter: parseFloat(getComputedStyle(a.closest("article")!).paddingRight) };
        }),
      );
      expect(marks.length).toBeGreaterThan(3);
      for (const m of marks) {
        expect(m.gap).toBeCloseTo(4, 0);
        expect(m.past, "a full line's glyph, past the column").toBeLessThanOrEqual(m.gutter + 0.5);
      }
    });
  }

  test("`heading_anchors = false` leaves every mark off and keeps the ids", async ({ page }) => {
    for (const path of ["/short/", "/named/", "/page/"]) {
      await page.goto(`http://localhost:${gatePort("heading-anchor:off")}${path}`);
      expect(await page.locator("article h2[id]").count()).toBeGreaterThan(0);
      await expect(page.locator(".moss-heading-anchor")).toHaveCount(0);
    }
  });

  test.describe("the press", () => {
    /** Records what is written; the clipboard answers when the page calls `__answer`. */
    const heldClipboard = () => {
      const w = window as unknown as { __written: string[]; __answer: (ok: boolean) => void };
      w.__written = [];
      Object.defineProperty(navigator, "clipboard", {
        configurable: true,
        value: {
          writeText: (text: string) =>
            new Promise<void>((resolve, reject) => {
              w.__written.push(text);
              w.__answer = (ok) => (ok ? resolve() : reject(new Error("refused")));
            }),
        },
      });
    };
    const answer = (ok: boolean) => (window as unknown as { __answer: (ok: boolean) => void }).__answer(ok);
    const glyph = (a: Element) => getComputedStyle(a, "::after").content;

    test("copies the heading's address, goes there, and shows a check before the clipboard answers", async ({ page }) => {
      await page.addInitScript(heldClipboard);
      await page.goto("/short/");
      const mark = page.locator("h2#background .moss-heading-anchor");
      await page.locator("h2#background").hover();
      const at = await mark.evaluate((a) => window.drawn(a, "::after"));
      await page.mouse.click(at.x, at.y);
      expect(await mark.evaluate(glyph)).toBe('"✓"');
      const address = new URL("/short/#background", page.url()).href;
      expect(await page.evaluate(() => (window as unknown as { __written: string[] }).__written)).toEqual([address]);
      expect(page.url()).toBe(address);
      await expect(page.getByRole("status")).toHaveCount(0);

      await page.evaluate(answer, true);
      await expect(page.getByRole("status")).toHaveText("Copied");
      await expect(page.locator(".share-toast")).toHaveCount(0);
      await expect(mark).not.toHaveAttribute("data-copied");
      expect(await mark.evaluate(glyph)).toBe('"#"');
    });

    test("goes back, unannounced, when the clipboard refuses", async ({ page }) => {
      await page.addInitScript(heldClipboard);
      await page.goto("/short/");
      const mark = page.locator("h2#background .moss-heading-anchor");
      await mark.focus();
      await page.keyboard.press("Enter");
      await expect(mark).toHaveAttribute("data-copied");
      await page.evaluate(answer, false);
      expect(await mark.getAttribute("data-copied")).toBeNull();
      await expect(page.getByRole("status")).toHaveCount(0);
    });
  });

  test("a grid cell heading whose id the author named carries the mark, clear of the next card", async ({ page }) => {
    await page.goto("/named/");
    await expect(page.locator("h2#hours .moss-heading-anchor")).toHaveCount(1);
    await expect(page.locator(".moss-grid-card h3#reading-room .moss-heading-anchor")).toHaveCount(1);
    await expect(page.locator(".moss-grid-card .moss-heading-anchor")).toHaveCount(1);

    const heading = page.locator("h3#reading-room");
    const anchor = heading.locator(".moss-heading-anchor");
    const state = () =>
      page.evaluate(() => {
        const h = document.querySelector("h3#reading-room")!;
        const card = h.closest(".moss-grid-card")!.getBoundingClientRect();
        const mark = window.drawn(h.querySelector(".moss-heading-anchor")!, "::after");
        const gap = parseFloat(getComputedStyle(h.closest(".moss-grid")!).columnGap);
        return { scroll: document.documentElement.scrollWidth, inner: window.innerWidth, card, gap, mark, height: h.getBoundingClientRect().height };
      });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      await page.mouse.move(0, 0);
      const rest = await state();
      await heading.hover();
      await expect(anchor).toHaveCSS("opacity", "1");
      const hovered = await state();
      expect(hovered.scroll, `${width}px: no sideways scroll`).toBeLessThanOrEqual(hovered.inner);
      expect(hovered.height, `${width}px: hover moves no line`).toBe(rest.height);
      expect(hovered.card.height, `${width}px: the card keeps its height`).toBe(rest.card.height);
      expect(hovered.mark.left, `${width}px: the mark starts inside its card`).toBeGreaterThanOrEqual(hovered.card.left);
      expect(hovered.mark.right, `${width}px: the mark ends before the next card`).toBeLessThan(hovered.card.right + hovered.gap);
    }
  });

  test.describe("on a touch screen", () => {
    test.use({ hasTouch: true, isMobile: true });

    test("the mark is visible at rest, faintly", async ({ page }) => {
      await page.goto("/page/");
      expect(await page.evaluate(() => matchMedia("(hover: none)").matches)).toBe(true);
      const opacity = await page
        .locator("h2#introduction .moss-heading-anchor")
        .evaluate((a) => parseFloat(getComputedStyle(a).opacity));
      expect(opacity).toBeGreaterThan(0.2);
      expect(opacity).toBeLessThan(0.7);
    });
  });
});
