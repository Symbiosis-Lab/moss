/**
 * Render gate: a masthead whose long name wraps ends row 2 at the end edge,
 * under the toggles, packs its links there, and wraps the name instead of
 * clipping it.
 *
 * Four links keep row 2 mostly empty, so spreading would show: the gaps would
 * grow past the normal link gap. The name shares row 1 only with the toggles,
 * so it wraps within the room they leave; few links then share its last line
 * at the end edge, across at least the name gap.
 *
 * A name never breaks inside a word that fits the row: where the toggles leave
 * too little room for it they take a row of their own.
 *
 * Run via:
 *   npx playwright test -c playwright/nav-split-pack.config.ts
 */

import { test, expect, type Page } from "../../support/browser-test";
import { gatePort } from "../../../playwright/gate-ports";

/** Whether the links left row 1, and whether the name runs under the toggles or past the end edge. */
async function geometry(page: Page) {
  return page.evaluate(() => {
    const icons = document.querySelector(".nav-icons")!.getBoundingClientRect();
    const firstLink = document.querySelector(".nav-links a")!.getBoundingClientRect();
    const name = [...document.querySelector(".nav-left .site-name")!.getClientRects()];
    return {
      split: firstLink.top >= icons.bottom,
      nameUnderToggles: name.some((r) => r.right > icons.left && r.left < icons.right && r.bottom > icons.top && r.top < icons.bottom),
      nameRight: Math.max(...name.map((r) => r.right)),
      contentRight: document.querySelector(".nav-content")!.getBoundingClientRect().right,
    };
  });
}

/** Row 2 in inline coordinates (distance from the start edge), so one check reads LTR and RTL. */
async function rowTwo(page: Page) {
  return page.evaluate(() => {
    const rtl = getComputedStyle(document.documentElement).direction === "rtl";
    const content = document.querySelector(".nav-content") as HTMLElement;
    const c = content.getBoundingClientRect();
    const span = (r: DOMRect) => {
      const start = rtl ? c.right - r.right : r.left - c.left;
      return { start, end: start + r.width, top: r.top, bottom: r.bottom };
    };
    const icons = span(document.querySelector(".nav-icons")!.getBoundingClientRect());
    const links = [...document.querySelectorAll(".nav-links a")].map((a) => span(a.getBoundingClientRect()));
    const text = document.createRange();
    text.selectNodeContents(document.querySelector(".site-name")!);
    const glyphs = [...text.getClientRects()].map(span);
    const last = glyphs[glyphs.length - 1];
    return {
      split: links[0].top >= icons.bottom,
      linksEndToIconsEnd: Math.max(...links.map((l) => l.end)) - icons.end,
      sharesNameLine: links[0].top < last.bottom && links[0].bottom > last.top,
      nameToLinks: links[0].start - last.end,
      linkGap: links[1].start - links[0].end,
      iconsEnd: c.width - icons.end,
    };
  });
}

// 820px, not 1280: the header now spans the site width, so the name no longer wraps to a short last line beside the links there.
for (const dir of ["ltr", "rtl"]) {
  for (const width of [820, 768]) {
    test(`a wrapped masthead ends row 2 at the end edge and packs the links at ${width}px, ${dir}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/", { waitUntil: "load" });
      await page.evaluate((d) => { document.documentElement.dir = d; }, dir);
      await page.evaluate(() => document.fonts.ready);
      const g = await rowTwo(page);
      const where = JSON.stringify(g);
      // Precondition: the geometry below only means something once the links leave row 1.
      expect(g.split, `the links must sit below the toggles at ${width}px: ${where}`).toBe(true);
      // Four links share the name's last line, a name gap from its tail, and end under the toggles' end.
      expect(g.sharesNameLine, where).toBe(true);
      expect(g.nameToLinks, where).toBeGreaterThanOrEqual(24);
      expect(Math.abs(g.linksEndToIconsEnd), where).toBeLessThanOrEqual(1);
      // The links are not spread: the gap between the first two is a normal gap.
      expect(g.linkGap, where).toBeLessThan(64);
      // The toggles end on the end edge.
      expect(Math.abs(g.iconsEnd), where).toBeLessThanOrEqual(4);
    });
  }
}

for (const width of [768, 390]) {
  test(`a long site name wraps instead of clipping at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/", { waitUntil: "load" });
    await page.evaluate(() => document.fonts.ready);
    const g = await geometry(page);
    expect(g.split, `masthead must split at ${width}px`).toBe(true);
    const where = JSON.stringify(g);
    // Clipped or overrun, the name would run under the toggles or past the edge.
    expect(g.nameUnderToggles, where).toBe(false);
    expect(g.nameRight, where).toBeLessThanOrEqual(g.contentRight);
  });
}

/** The name's words (a hyphen ends one) that run over more than one line, and whether a control covers the name. */
async function nameWords(page: Page, rename?: string) {
  if (rename) {
    await page.evaluate((to) => {
      document.querySelector(".nav-left .site-name")!.textContent = to;
      window.dispatchEvent(new Event("resize"));
    }, rename);
  }
  return page.evaluate(() => {
    const name = document.querySelector(".nav-left .site-name")!;
    const walker = document.createTreeWalker(name, NodeFilter.SHOW_TEXT);
    const broken: string[] = [];
    let words = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      for (const m of node.nodeValue!.matchAll(/[^\s-]+-?/g)) {
        words += 1;
        const range = document.createRange();
        range.setStart(node, m.index!);
        range.setEnd(node, m.index! + m[0].length);
        const tops = new Set([...range.getClientRects()].filter((r) => r.width > 0).map((r) => Math.round(r.top)));
        if (tops.size > 1) broken.push(m[0]);
      }
    }
    const range = document.createRange();
    range.selectNodeContents(name);
    const boxes = [...range.getClientRects()];
    const icons = document.querySelector(".nav-icons")!.getBoundingClientRect();
    return {
      words,
      broken,
      covered: boxes.some((r) => r.right > icons.left + 1 && r.left < icons.right - 1 && r.bottom > icons.top + 1 && r.top < icons.bottom - 1),
      pastEnd: Math.max(...boxes.map((r) => r.right)) - document.querySelector(".nav-content")!.getBoundingClientRect().right,
      overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      langLinks: [...document.querySelectorAll<HTMLElement>(".nav-icons a[hreflang], .nav-icons .nav-lang-link")].map((a) => {
        const r = a.getBoundingClientRect();
        return a.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
      }),
    };
  });
}

for (const [kind, key] of [["moss's own", "nav-split-pack:words"], ["a themed", "nav-split-pack:words-themed"]]) {
  for (const width of [320, 321, 375, 430]) {
    test(`no word of the site name breaks beside four languages in ${kind} masthead at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(`http://localhost:${gatePort(key)}/`, { waitUntil: "load" });
      await page.evaluate(() => document.fonts.ready);
      const g = await nameWords(page);
      const where = JSON.stringify(g);
      expect(g.words, where).toBe(3);
      expect(g.broken, where).toEqual([]);
      expect(g.covered, where).toBe(false);
      expect(g.overflow, where).toBeLessThanOrEqual(0);
      expect(g.langLinks, where).toEqual([true, true, true]);
    });

    test(`a word that fills most of the row stays whole, and one wider than it breaks, in ${kind} masthead at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(`http://localhost:${gatePort(key)}/`, { waitUntil: "load" });
      await page.evaluate(() => document.fonts.ready);
      const whole = await nameWords(page, "Buchsenhausenkirche");
      expect(whole.broken, JSON.stringify(whole)).toEqual([]);
      expect(whole.covered, JSON.stringify(whole)).toBe(false);
      const wide = await nameWords(page, "Donaudampfschifffahrtsgesellschaftskapitänsmütze");
      expect(wide.pastEnd, JSON.stringify(wide)).toBeLessThanOrEqual(1);
      expect(wide.covered, JSON.stringify(wide)).toBe(false);
    });
  }
}
