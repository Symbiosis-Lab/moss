/**
 * Defaults a hand-built design pinned down, each measured in a real engine
 * on a site the CLI built. Fixture: tests/e2e/helpers/type-defaults-site.ts.
 * Run via: bash scripts/render-gates.sh type-defaults
 */
import { test, expect, type Page } from '../../support/browser-test';
import { atWidths, gotoFramed } from "../../support/framed-page";

const CARD_FIGURE = ".moss-grid-card figure.moss-image";

async function open(page: Page, url: string, width = 1280, height = 900): Promise<void> {
  await page.setViewportSize({ width, height });
  await page.goto(url);
  // The site has no header: its row holds only the controls.
  await page.waitForSelector('body > header[data-header="none"] .nav-icons', { state: "attached" });
  await page.evaluate(() => document.fonts.ready);
}

test.describe("a captioned picture in a grid card", () => {
  test("has no block margin, in a plain card and in a link card", async ({ page }) => {
    await open(page, "/cards/");
    const margins = await page.$$eval(CARD_FIGURE, (figs) =>
      figs.map((f) => {
        const cs = getComputedStyle(f);
        return [cs.marginTop, cs.marginBottom];
      }),
    );
    expect(margins.length).toBe(2);
    for (const m of margins) expect(m).toEqual(["0px", "0px"]);
  });
});

test.describe("link colour", () => {
  const link = (page: Page) => page.locator("article p a").first();
  const color = (page: Page) => link(page).evaluate((a) => getComputedStyle(a).color);

  test("rests in the text colour and takes the accent on hover and focus", async ({ page }) => {
    await open(page, "/links/");
    const text = await page.locator("article p").first().evaluate((p) => getComputedStyle(p).color);
    await expect.poll(() => color(page)).toBe(text);
    await link(page).hover();
    await expect.poll(() => color(page)).toBe("rgb(45, 90, 45)");
    await page.mouse.move(0, 0);
    await link(page).focus();
    await expect.poll(() => color(page)).toBe("rgb(45, 90, 45)");
  });

  test("--moss-link-color and --moss-link-hover-color set the resting and the hover colour", async ({ page }) => {
    await open(page, "/links/");
    await page.addStyleTag({ content: ":root { --moss-link-color: rgb(10, 20, 30); --moss-link-hover-color: rgb(200, 100, 50); }" });
    await expect.poll(() => color(page)).toBe("rgb(10, 20, 30)");
    await link(page).hover();
    await expect.poll(() => color(page)).toBe("rgb(200, 100, 50)");
    await page.mouse.move(0, 0);
    await link(page).focus();
    await expect.poll(() => color(page)).toBe("rgb(200, 100, 50)");
  });

  test("the hover token also wins in the dark theme", async ({ page }) => {
    await open(page, "/links/");
    await page.evaluate(() => (document.documentElement.dataset.theme = "dark"));
    const accentHover = await page.evaluate(() => {
      const probe = document.createElement("i");
      probe.style.color = "var(--moss-color-accent-hover)";
      document.body.append(probe);
      return getComputedStyle(probe).color;
    });
    await link(page).hover();
    await expect.poll(() => color(page)).toBe(accentHover);
    await page.addStyleTag({ content: ":root { --moss-link-hover-color: rgb(200, 100, 50); }" });
    await expect.poll(() => color(page)).toBe("rgb(200, 100, 50)");
  });
});

test.describe("a year range in a heading", () => {
  test("is never split across lines, at 390px, under a long name", async ({ page }) => {
    await open(page, "/range/", 390);
    const runs = await page.$$eval("article .moss-nobreak", (spans) =>
      spans.map((s) => ({ text: s.textContent, boxes: s.getClientRects().length, heading: s.closest("h1, h2")!.tagName })),
    );
    expect(runs.map((r) => r.text)).toEqual(["1626–1705", "1626–1705", "1558-1603"]);
    for (const r of runs) expect(r.boxes, `${r.text} in ${r.heading}`).toBe(1);
  });

  test("leaves a heading without a range as it was", async ({ page }) => {
    await open(page, "/range/", 390);
    expect(await page.locator("h2#plain-heading .moss-nobreak").count()).toBe(0);
  });

  test("revealing the anchor moves no line, so a heading wraps the same hovered or not", async ({ page }) => {
    // The anchor's room is always laid out and only its opacity changes; the
    // room only matters on the width where the last line is just full, so
    // sweep every width a phone-to-tablet heading wraps at.
    const frame = await gotoFramed(page, "/range/");
    await frame.evaluate(() => document.fonts.ready.then(() => {}));
    const widths = Array.from({ length: 101 }, (_, i) => 240 + 2 * i);
    const measure = () => {
      const h = document.querySelector("h2")!;
      return { height: h.getBoundingClientRect().height, hovered: h.matches(":hover") };
    };
    const rest = await atWidths(frame, widths, measure);
    await frame.locator("h2").first().hover();
    const hovered = await atWidths(frame, widths, measure);
    widths.forEach((width, i) => {
      expect(rest[i].hovered, `${width}px at rest`).toBe(false);
      expect(hovered[i], `${width}px`).toEqual({ height: rest[i].height, hovered: true });
    });
  });

  test("the anchor still shows a # on hover", async ({ page }) => {
    await open(page, "/range/", 390);
    const h = page.locator("h2").first();
    await h.hover();
    const anchor = h.locator(".moss-heading-anchor");
    await expect.poll(() => anchor.evaluate((a) => getComputedStyle(a).opacity)).toBe("1");
    const shown = await anchor.evaluate((a) => ({ glyph: getComputedStyle(a, "::after").content, box: parseFloat(getComputedStyle(a, "::after").width) }));
    expect(shown.glyph).toBe('"#"');
    expect(shown.box).toBeGreaterThan(0);
  });
});

test.describe("a subtitle beside the title", () => {
  const shapes = ["inline-block"] as const;

  async function geometry(page: Page) {
    return page.evaluate(() => {
      const title = document.querySelector("article > h1")!;
      const sub = document.querySelector(".moss-subtitle")!;
      const range = document.createRange();
      range.selectNodeContents(title);
      const text = range.getBoundingClientRect();
      const controls = document.querySelector(".nav-icons")!.getBoundingClientRect();
      // Line boxes only: an inline-block title's own rect is its whole multi-line block, not a line.
      const lines = [...sub.getClientRects(), ...range.getClientRects()];
      return {
        gap: sub.getBoundingClientRect().left - text.right,
        sameLine: Math.abs(sub.getBoundingClientRect().top - text.top) < 40,
        controls: { left: controls.left, right: controls.right, top: controls.top, bottom: controls.bottom },
        lines: lines.map((r) => ({ left: r.left, right: r.right, top: r.top, bottom: r.bottom })),
      };
    });
  }

  for (const shape of shapes) {
    test(`a short title and its ${shape} subtitle sit together, with no gap for the controls`, async ({ page }) => {
      for (const width of [390, 1360]) {
        await open(page, "/short/", width);
        await page.addStyleTag({ content: `.moss-folder-title, .moss-article-title, .moss-subtitle { display: ${shape}; }` });
        const g = await geometry(page);
        expect(g.sameLine, `${shape} at ${width}px`).toBe(true);
        expect(g.gap, `${shape} at ${width}px`).toBeLessThan(16);
      }
    });

    test(`a long title and its ${shape} subtitle wrap before the controls`, async ({ page }) => {
      for (const width of [390, 1360]) {
        await open(page, "/long/", width);
        await page.addStyleTag({ content: `.moss-folder-title, .moss-article-title, .moss-subtitle { display: ${shape}; }` });
        const g = await geometry(page);
        const c = g.controls;
        for (const r of g.lines) {
          // The controls' box is taller than one line, so it reaches into the next line's box by
          // an amount that follows the face's line height; a shared row is a line at least half under it.
          const overlap = Math.min(r.bottom, c.bottom) - Math.max(r.top, c.top);
          const sharesRow = overlap > (r.bottom - r.top) / 2;
          if (sharesRow && r.right > 0) expect(r.right, `${shape} at ${width}px, line at y=${r.top}`).toBeLessThanOrEqual(c.left + 0.5);
        }
      }
    });
  }
});

test.describe("the room kept for the controls", () => {
  for (const width of [1280, 390]) {
    test(`a hero page's hidden title keeps none, at ${width}px`, async ({ page }) => {
      await open(page, "/hero/", width);
      const w = await page.evaluate(() => {
        const grid = document.querySelector(".moss-grid")!.getBoundingClientRect().width;
        const after = [...document.querySelectorAll("article > p")].pop()!.getBoundingClientRect().width;
        return { grid, after };
      });
      expect(w.grid).toBeCloseTo(w.after, 0);
    });
  }
});

test.describe("equal rows", () => {
  const tops = (page: Page, grid: number) =>
    page.locator(".moss-grid").nth(grid).evaluate((g) => {
      const read = (sel: string) => [...g.querySelectorAll(`:scope > .moss-grid-card ${sel}`)].map((e) => Math.round(e.getBoundingClientRect().top));
      return {
        title: [...g.querySelectorAll(":scope > .moss-grid-card")].map((c) => Math.round(c.querySelector("h3")!.getBoundingClientRect().top)),
        text: read("> p:not(:has(img))"),
        height: [...g.querySelectorAll(":scope > .moss-grid-card")].map((c) => Math.round(c.getBoundingClientRect().height)),
      };
    });

  test("{rows=equal} lines the titles and the texts of cards with different shapes up across the row", async ({ page }) => {
    await open(page, "/rows/", 1280);
    const grid = await page.locator(".moss-grid").first().getAttribute("data-rows");
    expect(grid).toBe("equal");
    const t = await tops(page, 0);
    // Card two's title runs to several lines, so without shared tracks its text starts lower than card one's.
    expect(t.title[0]).toBe(t.title[1]);
    expect(t.text[0]).toBe(t.text[1]);
    expect(t.height[0]).toBe(t.height[1]);
    expect(t.height[1]).toBe(t.height[2]);
  });

  test("a collection card among prose cards shares the row's tracks", async ({ page }) => {
    await open(page, "/mixed/", 1280);
    const g = await page.locator(".moss-grid").evaluate((grid) => {
      const prose = grid.querySelector(":scope > .moss-grid-card")!;
      const card = grid.querySelector(":scope > .moss-card")!;
      const top = (e: Element | null) => Math.round(e!.getBoundingClientRect().top);
      return {
        display: getComputedStyle(card).display,
        cover: top(card.querySelector(".moss-card-cover")),
        picture: top(prose.querySelector("figure")),
        content: top(card.querySelector(".moss-card-body")),
        title: top(prose.querySelector("h3")) - parseFloat(getComputedStyle(prose.querySelector("h3")!).marginTop),
        heights: [...grid.children].map((c) => Math.round(c.getBoundingClientRect().height)),
      };
    });
    expect(g.display).toBe("grid");
    expect(Math.abs(g.content - g.title)).toBeLessThanOrEqual(1);
    expect(new Set(g.heights).size).toBe(1);
  });

  test("a part that is a fenced div around one paragraph adds no margin of its own", async ({ page }) => {
    await open(page, "/divparts/", 1280);
    const parts = await page.locator(".moss-grid").first().evaluate((g) =>
      [...g.querySelectorAll(":scope > .moss-grid-card > :is(.label, .facts)")].map((part) => ({
        part: part.getBoundingClientRect().height,
        p: part.querySelector("p")!.getBoundingClientRect().height,
      })),
    );
    expect(parts.length).toBe(4);
    // A margin inside the part would make its track taller than its text.
    for (const m of parts) expect(m.part).toBe(m.p);
  });

  test("a long unbroken word wraps inside its card at 390px", async ({ page }) => {
    await open(page, "/divparts/", 390);
    const cards = await page.locator(".moss-grid").nth(1).evaluate((g) =>
      [...g.children].map((c) => ({ box: c.clientWidth, content: c.scrollWidth })),
    );
    for (const c of cards) expect(c.content).toBeLessThanOrEqual(c.box);
    const page_ = await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
    expect(page_).toBe(true);
  });

  test("counts the children each card renders, so a wrapped card adds no empty tracks", async ({ page }) => {
    await open(page, "/wrapped/", 1280);
    const parts = await page.locator(".moss-grid").evaluate((g) => g.style.getPropertyValue("--moss-grid-parts"));
    expect(parts).toBe("3");
  });

  test("the parts of a card sit 10px apart and --moss-grid-card-gap is the space between cards", async ({ page }) => {
    await open(page, "/wrapped/", 1280);
    await page.addStyleTag({ content: ":root { --moss-grid-card-gap: 30px; }" });
    const m = await page.locator(".moss-grid").evaluate((g) => {
      const cards = [...g.querySelectorAll(":scope > .moss-grid-card")];
      // The second row, so the first card's wrapped neighbour does not set the track heights.
      const parts = [...cards[2].querySelectorAll(":scope > .part")].map((e) => e.getBoundingClientRect());
      return {
        inside: [parts[1].top - parts[0].bottom, parts[2].top - parts[1].bottom],
        between: cards[2].getBoundingClientRect().top - cards[0].getBoundingClientRect().bottom,
      };
    });
    expect(m.inside).toEqual([10, 10]);
    expect(m.between).toBe(30);
  });

  const cardGap = (page: Page) => page.addStyleTag({ content: ":root { --moss-grid-card-gap: 44px; }" });
  const cardTops = (page: Page) =>
    page.locator(".moss-grid").evaluate((g) => {
      const cards = [...g.querySelectorAll(":scope > .moss-grid-card")].map((c) => c.getBoundingClientRect());
      return { cards, rows: [...new Set(cards.map((c) => Math.round(c.top)))] };
    });

  test("a short part keeps its height however far apart the cards are", async ({ page }) => {
    await open(page, "/gap/", 1280);
    await cardGap(page);
    const m = await page.locator(".moss-grid").evaluate((g) => {
      const cards = [...g.querySelectorAll(":scope > .moss-grid-card")];
      return {
        labels: cards.map((c) => c.querySelector("p")!.getBoundingClientRect().height),
        lineHeight: parseFloat(getComputedStyle(cards[0].querySelector("p")!).lineHeight),
        between: cards[2].getBoundingClientRect().top - cards[0].getBoundingClientRect().bottom,
      };
    });
    for (const h of m.labels) expect(h).toBeCloseTo(m.lineHeight, 0);
    expect(m.between).toBe(44);
  });

  test("rows of cards are the card gap apart for a short last row and on a phone", async ({ page }) => {
    await open(page, "/gap3/", 1280);
    await cardGap(page);
    let t = await cardTops(page);
    expect(t.rows.length).toBe(2);
    expect(t.cards[3].top - t.cards[0].bottom).toBe(44);
    expect(t.cards[4].top - t.cards[1].bottom).toBe(44);
    await open(page, "/gap/", 390);
    await cardGap(page);
    t = await cardTops(page);
    for (let i = 1; i < t.cards.length; i++) expect(t.cards[i].top - t.cards[i - 1].bottom).toBe(44);
  });

  test("mid= sets the columns between 48rem and 64rem, and the card gap follows them", async ({ page }) => {
    await open(page, "/gapmid/", 900);
    await cardGap(page);
    let t = await cardTops(page);
    expect(t.rows.length).toBe(2);
    expect(t.cards[2].top).toBe(t.cards[3].top);
    expect(t.cards[2].top - t.cards[0].bottom).toBe(44);
    await open(page, "/gapmid/", 1280);
    expect((await cardTops(page)).rows.length).toBe(2);
    expect(await page.locator(".moss-grid").evaluate((g) => getComputedStyle(g).gridTemplateColumns.split(" ").length)).toBe(3);
  });

  test("a hidden card takes no place and is not counted", async ({ page }) => {
    await open(page, "/gap/", 1280);
    await cardGap(page);
    await page.locator(".moss-grid > .moss-grid-card").first().evaluate((c) => c.setAttribute("hidden", ""));
    const t = await cardTops(page);
    expect(t.cards[0].height).toBe(0);
    expect(t.cards[3].top - t.cards[1].bottom).toBe(44);
  });

  test("the card gap follows the emitted column count, so a theme's column override misplaces it", async ({ page }) => {
    await open(page, "/gap3/", 1280);
    await cardGap(page);
    await page.addStyleTag({ content: ".moss-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }" });
    const t = await cardTops(page);
    // Cards 3 and 4 share a row, but only card 4 is past the third column.
    expect(t.cards[3].top - t.cards[2].top).toBe(34);
  });

  test("the default card gap is the grid's own, whatever size the cards' text is", async ({ page }) => {
    await open(page, "/gap/", 1280);
    const between = async () => (await cardTops(page)).cards[2].top - (await cardTops(page)).cards[0].bottom;
    const plain = await between();
    await page.addStyleTag({ content: ".moss-grid-card { font-size: 13px; line-height: 1; }" });
    expect(await between()).toBe(plain);
  });

  test("a ratio grid gets the card gap too", async ({ page }) => {
    await open(page, "/gapratio/", 1280);
    await cardGap(page);
    const t = await cardTops(page);
    expect(t.cards[2].top - t.cards[0].bottom).toBe(44);
  });

  test("the grid keeps its own margins: a heading after it sits as far away as after a plain grid", async ({ page }) => {
    const after = async (url: string) => {
      await open(page, url, 1280);
      return page.evaluate(() => document.querySelector("article h2")!.getBoundingClientRect().top - document.querySelector(".moss-grid")!.getBoundingClientRect().bottom);
    };
    const plain = await after("/gapplain/");
    expect(await after("/gap/")).toBe(plain);
    await cardGap(page);
    expect(await page.evaluate(() => document.querySelector("article h2")!.getBoundingClientRect().top - document.querySelector(".moss-grid")!.getBoundingClientRect().bottom)).toBe(plain);
  });

  test("a theme's grid gap does not set the parts apart", async ({ page }) => {
    await open(page, "/wrapped/", 1280);
    await page.addStyleTag({ content: ".moss-grid { gap: 48px 24px; }" });
    const inside = await page.locator(".moss-grid").evaluate((g) => {
      const parts = [...g.querySelectorAll(":scope > .moss-grid-card")[2].querySelectorAll(":scope > .part")].map((e) => e.getBoundingClientRect());
      return [parts[1].top - parts[0].bottom, parts[2].top - parts[1].bottom];
    });
    expect(inside).toEqual([10, 10]);
  });

  test("a part sits one part gap from the one before it, whatever the paragraphs around it", async ({ page }) => {
    await open(page, "/margins/", 1280);
    const gaps = await page.locator(".moss-grid").evaluate((g) =>
      [...g.querySelectorAll(":scope > .moss-grid-card")].map((c) => {
        const kids = [...c.children].map((k) => k.getBoundingClientRect());
        return kids.slice(1).map((r, i) => r.top - kids[i].bottom);
      }),
    );
    for (const row of gaps) for (const g of row) expect(g).toBe(10);
  });

  test("a grid without it keeps each card's own height", async ({ page }) => {
    await open(page, "/rows/", 1280);
    const t = await tops(page, 1);
    expect(t.text[0], `texts ${t.text}`).not.toBe(t.text[1]);
  });

  test("the rows stay equal on a phone, one card per row", async ({ page }) => {
    await open(page, "/rows/", 390);
    const rects = await page.locator(".moss-grid").first().evaluate((g) =>
      [...g.querySelectorAll(":scope > .moss-grid-card")].map((c) => {
        const r = c.getBoundingClientRect();
        return { top: r.top, bottom: r.bottom };
      }),
    );
    for (let i = 1; i < rects.length; i++) expect(rects[i].top).toBeGreaterThanOrEqual(rects[i - 1].bottom - 0.5);
  });
});

test.describe("a collage quote in Chinese or Japanese", () => {
  const quote = (page: Page, text: string) =>
    page.locator(".moss-quote blockquote", { hasText: text }).evaluate((b) => {
      const cs = getComputedStyle(b);
      return { size: parseFloat(cs.fontSize), spacing: cs.letterSpacing, line: parseFloat(cs.lineHeight), face: cs.fontFamily, lang: b.closest("[lang]")?.getAttribute("lang") ?? "" };
    });

  test("is set in the CJK face at the design's size, line height and tracking", async ({ page }) => {
    await open(page, "/quotes/", 1360);
    for (const text of ["海天一色", "朝の港に"]) {
      const q = await quote(page, text);
      expect(q.size).toBeCloseTo(Math.min(21, Math.max(17, 13.6 * 1.5)), 1);
      expect(parseFloat(q.spacing)).toBeCloseTo(q.size * 0.08, 1);
      expect(q.line).toBeCloseTo(q.size * 1.6, 1);
      expect(q.face).toContain("Source Han Serif");
    }
    // On this English page too: the Han stack leads, not the page's Latin-first heading stack.
    expect((await quote(page, "海天一色")).face).toMatch(/^"?Source Han Serif SC/);
    expect((await quote(page, "朝の港に")).lang).toBe("ja");
    expect((await quote(page, "朝の港に")).face).toMatch(/^"?Hiragino Mincho ProN/);
  });

  test("a long one keeps the smaller size, scaling with its tile", async ({ page }) => {
    await open(page, "/quotes/", 1360);
    const short = await quote(page, "海天一色，燈塔獨明。");
    const long = await page.locator(".moss-quote[data-length='long'] blockquote").evaluate((b) => parseFloat(getComputedStyle(b).fontSize));
    expect(long).toBeLessThan(short.size);
    expect(long).toBeLessThanOrEqual(15);
  });

  test("is 16px on a phone", async ({ page }) => {
    await open(page, "/quotes/", 390);
    expect((await quote(page, "海天一色")).size).toBe(16);
  });

  test("--moss-font-cjk sets the face, and a Latin quote is left alone", async ({ page }) => {
    await open(page, "/quotes/", 1360);
    const before = await quote(page, "Communication is health");
    expect(before.face).not.toContain("Source Han Serif");
    expect(before.spacing).toBe("normal");
    await page.addStyleTag({ content: ":root { --moss-font-cjk: 'Invented Face', serif; }" });
    expect((await quote(page, "海天一色")).face).toContain("Invented Face");
    expect((await quote(page, "Communication is health")).face).toBe(before.face);
  });
});

test.describe("text rendering in the dark theme", () => {
  const smoothing = (page: Page) => page.evaluate(() => getComputedStyle(document.body).getPropertyValue("-webkit-font-smoothing"));

  test("light text on a dark page is smoothed, by the system setting and by the toggle", async ({ page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page, "/cards/");
    expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe("dark");
    expect(await smoothing(page)).toBe("antialiased");

    await page.emulateMedia({ colorScheme: "light" });
    await page.evaluate(() => localStorage.setItem("moss-theme", "dark"));
    await open(page, "/cards/");
    expect(await smoothing(page)).toBe("antialiased");
  });

  test("a light page keeps the platform's subpixel rendering", async ({ page }) => {
    await page.emulateMedia({ colorScheme: "light" });
    await open(page, "/cards/");
    expect(await smoothing(page)).toBe("auto");

    await page.emulateMedia({ colorScheme: "dark" });
    await page.evaluate(() => localStorage.setItem("moss-theme", "light"));
    await open(page, "/cards/");
    expect(await smoothing(page)).toBe("auto");
  });
});

test.describe("the page title's size", () => {
  const title = (page: Page) => page.locator("h1.moss-article-title, h1.moss-folder-title").evaluate((h) => parseFloat(getComputedStyle(h).fontSize));

  test("a phone's title is no larger than a desktop's, for a folder and for an article", async ({ page }) => {
    for (const url of ["/", "/divparts/"]) {
      await open(page, url, 1360);
      const desktop = await title(page);
      await open(page, url, 390);
      expect(await title(page), url).toBeLessThanOrEqual(desktop);
    }
  });

  test("the folder title keeps 32px on a desktop and the article title 40px", async ({ page }) => {
    await open(page, "/", 1360);
    expect(await title(page)).toBe(32);
    await open(page, "/divparts/", 1360);
    expect(Math.round(await title(page))).toBe(40);
  });

  test("--moss-read-title still sizes a folder title from 48rem up", async ({ page }) => {
    await open(page, "/", 1360);
    await page.addStyleTag({ content: ":root { --moss-read-title: 20px; }" });
    expect(await title(page)).toBe(20);
  });

  test("--moss-title-size sets both titles at both widths", async ({ page }) => {
    for (const url of ["/", "/divparts/"]) {
      for (const width of [390, 1360]) {
        await open(page, url, width);
        await page.addStyleTag({ content: ":root { --moss-title-size: 26px; }" });
        expect(await title(page), `${url} at ${width}`).toBe(26);
      }
    }
  });
});

test.describe("headings in languages of compound words", () => {
  const hyphens = (page: Page) => page.locator("article h2").first().evaluate((h) => getComputedStyle(h).hyphens);

  test("keep whole words, in German as on an English page", async ({ page }) => {
    await open(page, "/hyphens-de/", 390);
    expect(await hyphens(page)).toBe("manual");
    await open(page, "/hyphens-en/", 390);
    expect(await hyphens(page)).toBe("manual");
  });
});

test.describe("fonts for the page's script", () => {
  const HAN = /Source Han|Noto Serif CJK|Songti|STSong|SimSun|PingFang|Hiragino|YaHei|Noto Sans SC|WenQuanYi/;
  const firstHan = (fs: string[]) => fs.findIndex((f) => HAN.test(f));
  const type = (page: Page) =>
    page.evaluate(() => {
      const t = getComputedStyle(document.querySelector(".moss-article-title")!);
      const b = getComputedStyle(document.body);
      const families = (f: string) => f.split(",").map((x) => x.trim().replace(/^["']|["']$/g, ""));
      return {
        heading: families(t.fontFamily),
        body: families(b.fontFamily),
        weight: b.fontWeight,
        titleLeading: parseFloat(t.lineHeight) / parseFloat(t.fontSize),
      };
    });

  for (const [path, lang] of [["/range/", "English"], ["/hyphens-de/", "German"]]) {
    test(`a page in ${lang} sets its title and text in Latin faces, the Han faces behind them`, async ({ page }) => {
      await open(page, path);
      const t = await type(page);
      expect(t.heading[0]).not.toMatch(HAN);
      expect(firstHan(t.heading)).toBeGreaterThan(t.heading.indexOf("Georgia"));
      expect(t.heading.indexOf("Georgia")).toBeGreaterThan(-1);
      expect(firstHan(t.body)).toBeGreaterThan(t.body.indexOf("Segoe UI"));
      expect(t.body.indexOf("Segoe UI")).toBeGreaterThan(-1);
      expect(t.weight).toBe("400");
      expect(t.titleLeading).toBeCloseTo(1.2, 1);
    });
  }

  for (const [path, lead] of [["/han-sc/", "Source Han Serif SC"], ["/han-tc/", "Source Han Serif TC"], ["/kana/", "Source Han Serif SC"]]) {
    test(`${path} leads with the Han faces (${lead}), at weight 320, with room between title lines`, async ({ page }) => {
      await open(page, path);
      const t = await type(page);
      expect(t.heading[0]).toBe(lead);
      expect(t.body).not.toContain("Segoe UI");
      expect(firstHan(t.body)).toBeGreaterThan(-1);
      expect(t.weight).toBe("320");
      expect(t.titleLeading).toBeCloseTo(1.5, 1);
    });
  }
});

test.describe("a quotation in running text", () => {
  for (const width of [390, 1280]) {
    test(`fills the text column at ${width}px, its rule on the paragraph's edge`, async ({ page }) => {
      await open(page, "/quoted/", width);
      const edges = (selector: string) =>
        page.locator(selector).first().evaluate((el) => {
          const r = el.getBoundingClientRect();
          return [r.left, r.right];
        });
      const [left, right] = await edges("article p");
      const [quoteLeft, quoteRight] = await edges("article blockquote");
      expect(quoteLeft).toBeCloseTo(left, 0);
      expect(quoteRight).toBeCloseTo(right, 0);
    });
  }
});

test.describe("justified Chinese prose", () => {
  for (const width of [390, 1280]) {
    test(`leaves prose holding inline code ragged at ${width}px, and cards as they were`, async ({ page }) => {
      await open(page, "/quoted/", width);
      const align = await page.evaluate(() => {
        document.documentElement.lang = "zh-Hans";
        const host = document.createElement("div");
        host.innerHTML = `
          <p data-t="plain">正文</p><p data-t="code">写 <code>![](photos/a.jpg)</code> 就是</p>
          <ul><li data-t="item">一项</li><li data-t="code-item">写 <code>a</code></li>
          <li data-t="block-item">一项<pre><code>a</code></pre></li>
          <li><p data-t="loose-code-item">写 <code>a</code></p><p data-t="loose-item">其余</p></li></ul>
          <blockquote><p data-t="quoted-code">写 <code>a</code></p></blockquote>
          <div class="moss-cards-container"><p data-t="card">卡片</p><p data-t="card-code"><code>a</code></p></div>
          <div class="moss-grid"><p data-t="cell">格子</p><p data-t="cell-code"><code>a</code></p></div>`;
        document.querySelector("article")!.append(host);
        // WebKit gives a list item `match-parent`, which computes to `left`.
        return Object.fromEntries([...host.querySelectorAll<HTMLElement>("[data-t]")].map((el) => [el.dataset.t, getComputedStyle(el).textAlign.replace("left", "start")]));
      });
      expect(align).toEqual({
        plain: "justify", code: "start", item: "justify", "code-item": "start", "block-item": "justify", "loose-code-item": "start", "loose-item": "justify",
        "quoted-code": "start", card: "start", "card-code": "start", cell: "start", "cell-code": "start",
      });
    });
  }

  for (const width of [390, 1280]) {
    test(`leaves an English passage and one with an address ragged at ${width}px`, async ({ page }) => {
      await open(page, "/passages/", width);
      const align = await page.$$eval("article :is(p, li)", (els) =>
        els.map((el) => [el.textContent!.trim().slice(0, 4), getComputedStyle(el).textAlign.replace("left", "start")]));
      expect(align).toEqual([
        ["秋季海灣", "justify"], ["The ", "start"], ["參加者可", "justify"], ["Cont", "start"],
        ["我們期待", "justify"], ["We l", "start"], ["投稿方式", "start"],
      ]);
    });
  }
});
