/**
 * The series nav paints only an arrow and the neighbour's title: arrow and
 * placement say which way a link goes, so the words "Previous" / "Next" are
 * never painted. They stay in the link's name for screen readers. The arrow
 * sits on the title's first line, a word's gap from it.
 */
import { test, expect, type Page } from "../../support/browser-test";

/** The arrow's gap needs to read as a space between words at least. */
const MIN_GAP = 8;

async function sides(page: Page) {
  return page.evaluate(() => {
    const ink = (el: Element) => {
      const r = document.createRange();
      r.selectNodeContents(el);
      return r.getClientRects();
    };
    return [...document.querySelectorAll("a.moss-series-nav-link")].map((a) => {
      const arrow = a.querySelector(".moss-series-nav-arrow")!;
      const title = a.querySelector(".moss-series-nav-title")!;
      // Text is painted unless its element is clipped to a 1px box (visually hidden).
      const painted: string[] = [];
      const walker = document.createTreeWalker(a, NodeFilter.SHOW_TEXT);
      for (let n = walker.nextNode(); n; n = walker.nextNode()) {
        const box = n.parentElement!.getBoundingClientRect();
        if (n.textContent!.trim() && (box.width > 1 || box.height > 1)) painted.push(n.textContent!.trim());
      }
      const arrowLine = ink(arrow)[0];
      const titleLines = ink(title);
      const firstLine = titleLines[0];
      const prev = a.classList.contains("moss-series-nav-prev");
      const titleRight = Math.max(...[...titleLines].map((r) => r.right));
      return {
        side: prev ? "prev" : "next",
        painted,
        expected: prev ? [arrow.textContent!.trim(), title.textContent!.trim()] : [title.textContent!.trim(), arrow.textContent!.trim()],
        gap: prev ? firstLine.left - arrowLine.right : arrowLine.left - titleRight,
        centreOff: Math.abs((arrowLine.top + arrowLine.bottom) / 2 - (firstLine.top + firstLine.bottom) / 2),
        // The title's own box, not its glyph range, which sits half the leading lower.
        textBelowLinkTop: title.getBoundingClientRect().top - a.getBoundingClientRect().top,
      };
    });
  });
}

const PAGES = [
  { path: "/course/one/", prev: "Previous", next: "Next" },
  { path: "/course/two/", prev: "Previous", next: "Next" },
  { path: "/course/three/", prev: "Previous", next: "Next" },
  { path: "/ke/one/", prev: "上一个", next: "下一个" },
  { path: "/ke/two/", prev: "上一个", next: "下一个" },
  { path: "/ke/three/", prev: "上一个", next: "下一个" },
];

for (const { path, prev, next } of PAGES) {
  for (const width of [390, 1280]) {
    test(`${path} at ${width}px: each link paints its arrow and title only`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(path);
      const found = await sides(page);
      expect(found.length).toBeGreaterThan(0);
      for (const s of found) {
        expect(s.painted, `${s.side}: painted text`).toEqual(s.expected);
        expect(s.gap, `${s.side}: gap between the arrow and the title`).toBeGreaterThanOrEqual(MIN_GAP);
        expect(s.centreOff, `${s.side}: arrow off the title's first line`).toBeLessThanOrEqual(1);
        expect(s.textBelowLinkTop, `${s.side}: link box above its text`).toBeLessThanOrEqual(1);
      }
      for (const [cls, word] of [["prev", prev], ["next", next]] as const) {
        const link = page.locator(`a.moss-series-nav-${cls}`);
        if ((await link.count()) === 0) continue;
        const title = (await link.locator(".moss-series-nav-title").textContent())!.trim();
        await expect(link, `${cls}: rel`).toHaveAttribute("rel", cls);
        await expect(link, `${cls}: name a screen reader hears`).toHaveAccessibleName(`${word} ${title}`);
      }
    });
  }
}

/** Where the one line's three cells fall, against the nav's text column. */
async function line(page: Page) {
  return page.evaluate(() => {
    const nav = document.querySelector(".moss-series-nav")!;
    const pad = getComputedStyle(nav);
    const box = nav.getBoundingClientRect();
    const left = box.left + parseFloat(pad.paddingLeft);
    const right = box.right - parseFloat(pad.paddingRight);
    const text = (sel: string) => {
      const el = nav.querySelector(sel);
      if (!el) return null;
      const r = document.createRange();
      r.selectNodeContents(el);
      const rects = [...r.getClientRects()];
      return { top: rects[0].top, bottom: Math.max(...rects.map((x) => x.bottom)), left: Math.min(...rects.map((x) => x.left)), right: Math.max(...rects.map((x) => x.right)) };
    };
    return {
      left,
      right,
      width: box.width,
      prev: text("a.moss-series-nav-prev .moss-series-nav-title"),
      next: text("a.moss-series-nav-next .moss-series-nav-title"),
      group: text(".moss-series-nav-collection")!,
      overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      rule: getComputedStyle(nav, "::before").borderTopWidth,
    };
  });
}

type Variant = { name: string; apply: (page: Page) => Promise<unknown> };
const VARIANTS: Variant[] = [
  { name: "as built", apply: async () => {} },
  {
    name: "a long group name",
    apply: (page) =>
      page.evaluate(() => {
        document.querySelector(".moss-series-nav-collection")!.textContent = "Letters from a walking tour along the northern coast";
      }),
  },
  {
    name: "long titles",
    apply: (page) =>
      page.evaluate(() => {
        for (const el of document.querySelectorAll("a.moss-series-nav-link .moss-series-nav-title"))
          el.textContent = "It was disappointing not to have brought back in the evening some important statement";
      }),
  },
  { name: "a sidebar", apply: (page) => page.evaluate(() => document.querySelector("main")!.classList.add("has-sidebar")) },
  { name: "right to left", apply: (page) => page.evaluate(() => document.documentElement.setAttribute("dir", "rtl")) },
];

for (const path of ["/course/one/", "/course/two/", "/course/three/", "/ke/two/"]) {
  for (const { name, apply } of VARIANTS) {
    for (const width of [320, 390, 600, 601, 1280]) {
      test(`${path} at ${width}px, ${name}: the group sits centred, on the links' line or a phone's next`, async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(path);
        await apply(page);
        const l = await line(page);
        expect(l.overflow, "sideways scroll").toBeLessThanOrEqual(0);
        expect(l.rule, "the line above, drawn once").toBe("1px");
        expect(Math.abs((l.group.left + l.group.right) / 2 - (l.left + l.right) / 2), "group off centre").toBeLessThanOrEqual(2);
        const [first, last] = name === "right to left" ? [l.next, l.prev] : [l.prev, l.next];
        if (width <= 600) {
          const middle = (l.left + l.right) / 2;
          if (first) expect(first.right, "text past its column").toBeLessThanOrEqual(middle);
          if (last) expect(last.left, "text past its column").toBeGreaterThanOrEqual(middle);
          for (const side of [l.prev, l.next]) if (side) expect(side.bottom, "the group beside a link").toBeLessThan(l.group.top);
          return;
        }
        for (const side of [l.prev, l.next]) {
          if (side) expect(Math.abs(side.top - l.group.top), "link off the group's line").toBeLessThanOrEqual(1);
        }
        if (first) expect(first.right, "a link runs into the group").toBeLessThan(l.group.left);
        if (last) expect(last.left, "a link runs into the group").toBeGreaterThan(l.group.right);
      });
    }
  }
}

test("the arrows point along the reading direction", async ({ page }) => {
  await page.goto("/course/two/");
  const flip = () => page.locator(".moss-series-nav-next .moss-series-nav-arrow").evaluate((el) => getComputedStyle(el).transform);
  expect(await flip()).toBe("none");
  await page.evaluate(() => document.documentElement.setAttribute("dir", "rtl"));
  expect(await flip()).toBe("matrix(-1, 0, 0, 1, 0, 0)");
});

test("comments above the nav keep the tighter gap", async ({ page }) => {
  await page.goto("/course/two/");
  const gap = () => page.locator(".moss-series-nav").evaluate((el) => parseFloat(getComputedStyle(el).marginTop));
  const alone = await gap();
  await page.evaluate(() => document.querySelector(".moss-series-nav")!.insertAdjacentHTML("beforebegin", '<div class="moss-comments"></div>'));
  expect(await gap()).toBeLessThan(alone);
});

for (const width of [390, 1280]) {
  test(`links a theme draws boxes round share one height at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/course/two/");
    await page.addStyleTag({ content: "@layer themes { .moss-series-nav-link { padding: 1rem; border: 1px solid; } }" });
    const [prev, next] = await page.evaluate(() => {
      document.querySelector(".moss-series-nav-next .moss-series-nav-title")!.textContent = "Letters from a walking tour along the northern coast, in two parts";
      return ["prev", "next"].map((side) => document.querySelector(`a.moss-series-nav-${side}`)!.getBoundingClientRect().toJSON());
    });
    expect(next.height, "the long title wraps").toBeGreaterThan(60);
    expect(Math.abs(prev.top - next.top)).toBeLessThanOrEqual(0.5);
    expect(Math.abs(prev.height - next.height)).toBeLessThanOrEqual(0.5);
  });
}

test("the count takes the group's first line when a theme hides the series link", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/course/two/");
  await page.addStyleTag({ content: "@layer themes { .moss-series-nav-collection { display: none; } }" });
  const [count, title] = await page.evaluate(() =>
    [".moss-series-nav-position", ".moss-series-nav-prev .moss-series-nav-title"].map((s) => document.querySelector(s)!.getBoundingClientRect().toJSON()),
  );
  expect(Math.abs(count.top - title.top)).toBeLessThanOrEqual(3);
});

test("in vertical text the count stands a gap away from the series link", async ({ page }) => {
  await page.goto("/ke/two/");
  await page.addStyleTag({ content: "@layer themes { .moss-series-nav { writing-mode: vertical-rl; } }" });
  const [link, count] = await page.evaluate(() => {
    document.querySelector(".moss-series-nav-next .moss-series-nav-title")!.textContent = "一段很長的標題，要佔去好幾行。".repeat(12);
    return [".moss-series-nav-collection", ".moss-series-nav-position"].map((s) => document.querySelector(s)!.getBoundingClientRect().toJSON());
  });
  expect(link.left - count.right).toBeGreaterThanOrEqual(4);
  expect(link.left - count.right, "a long title beside it does not spread the group").toBeLessThanOrEqual(12);
  expect(Math.abs((link.top + link.bottom) / 2 - (count.top + count.bottom) / 2), "centred on the link").toBeLessThanOrEqual(1);
});

for (const columns of ["1fr 1fr", "1fr"]) {
  test(`a theme that lays the links out itself (${columns}) keeps the full line`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto("/course/two/");
    await page.addStyleTag({ content: `@layer themes { .moss-series-nav-links { display: grid; grid-template-columns: ${columns}; } }` });
    const boxes = await page.evaluate(() => {
      const rect = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
      const [links, prev, next, group] = ["-links", "-prev", "-next", "-collection"].map((s) => rect(`.moss-series-nav${s}`));
      return { width: links.width, sides: [prev.left - links.left, links.right - next.right], groupGap: group.top - links.bottom, nav: document.querySelector("article")!.getBoundingClientRect().width };
    });
    expect(boxes.width, "links narrower than half the column").toBeGreaterThan(boxes.nav / 2);
    for (const off of boxes.sides) expect(Math.abs(off)).toBeLessThanOrEqual(1);
    expect(boxes.groupGap, "the gap above the group").toBeGreaterThanOrEqual(8);
  });
}
