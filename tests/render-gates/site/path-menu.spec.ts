/**
 * A folder's word in the path opens the folder: its own page, then its listing.
 *
 * Which rows a panel has is asked of the script in path-menu.test.ts and of the
 * build in folder_index_test.rs. This asks a real engine what opening, focus
 * and the plain link do, in the header at rest and in the row it returns as.
 */
import { test, expect, type Locator, type Page } from "../../support/browser-test";
import { gatePort } from "../../../playwright/gate-ports";

/** The header at rest, or the same header returned as a row on scroll up:
 *  one trail and one set of panels, in two states. */
type Bar = "header" | "row";
const TRAIL: Record<Bar, string> = { header: ".nav-left", row: "body > header .nav-left" };
const PANEL: Record<Bar, string> = { header: ".moss-breadcrumb-menu", row: ".moss-breadcrumb-menu" };

const word = (page: Page, bar: Bar, name: string): Locator =>
  page.locator(`${TRAIL[bar]} a.breadcrumb-segment`, { hasText: name });
const panel = (page: Page, bar: Bar): Locator => page.locator(PANEL[bar]);

async function scrollTo(page: Page, y: number): Promise<void> {
  await page.evaluate(
    (top) =>
      new Promise<void>((done) => {
        scrollTo(0, top);
        requestAnimationFrame(() => requestAnimationFrame(() => done()));
      }),
    y,
  );
}

/** Open `path` with `bar` on screen. */
async function visit(page: Page, path: string, bar: Bar): Promise<void> {
  await page.goto(path);
  if (bar === "header") return;
  await scrollTo(page, 900);
  await scrollTo(page, 500);
  await expect(page.locator("body > header")).toHaveAttribute("data-row", "shown");
}

/** The site paths a page's listing links to, in order, each once. */
async function listing(page: Page, path: string): Promise<string[]> {
  const html = await (await page.request.get(path)).text();
  return page.evaluate((text) => {
    const doc = new DOMParser().parseFromString(text, "text/html");
    const hrefs = [...doc.querySelectorAll("main a[href^='/']")].map((a) => a.getAttribute("href")!);
    return [...new Set(hrefs)];
  }, html);
}

const hrefs = (rows: Locator): Promise<(string | null)[]> =>
  rows.evaluateAll((links) => links.map((a) => new URL((a as HTMLAnchorElement).href).pathname));

for (const width of [390, 1280]) {
  for (const bar of ["header", "row"] as const) {
    test.describe(`${bar} at ${width}`, () => {
      test.use({ viewport: { width, height: 700 } });

      test("a press opens the folder's page, then its listing, two levels, with the current page marked", async ({ page }) => {
        const own = await listing(page, "/guide/");
        const below = await listing(page, "/guide/write/");
        await visit(page, "/guide/hosting/", bar);
        await word(page, bar, "Guide").click();
        const menu = panel(page, bar);
        await expect(menu).toBeVisible();
        expect(new URL(page.url()).pathname).toBe("/guide/hosting/");

        expect(own).toHaveLength(5);
        // The folder's own page heads the columns, outside the list.
        expect(await hrefs(menu.locator("> a"))).toEqual(["/guide/"]);
        expect(await hrefs(menu.locator("> ul > li > a"))).toEqual(own);
        await expect(menu.locator("a").first()).toHaveText("Get started");
        expect(below).toContain("/guide/write/links/");
        expect(await hrefs(menu.locator("> ul > li ul a"))).toEqual(below);
        const current = menu.locator("[aria-current]");
        await expect(current).toHaveCount(1);
        await expect(current).toHaveAttribute("aria-current", "page");
        await expect(current).toHaveText("Hosting");

        // Nothing is focused in the panel, so no row draws a ring.
        await expect(menu.locator(":focus")).toHaveCount(0);
        const box = (await menu.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(width);
        expect(await menu.evaluate((m) => m.scrollWidth - m.clientWidth), "no sideways scroll").toBeLessThanOrEqual(0);

        // A second press closes; so does a press elsewhere.
        await word(page, bar, "Guide").click();
        await expect(menu).toBeHidden();
        await word(page, bar, "Guide").click();
        await page.mouse.click(width / 2, 680);
        await expect(menu).toBeHidden();
        await word(page, bar, "Guide").click();
        await menu.getByText("Share", { exact: true }).click();
        await page.waitForURL("**/guide/share/");
      });

      test("Cmd, Shift and middle click are the link's own", async ({ page }) => {
        await visit(page, "/guide/hosting/", bar);
        await word(page, bar, "Guide").hover();
        await expect(word(page, bar, "Guide")).toHaveAttribute("aria-expanded", "false");
        // Read what the page left of the click, and stop the engine acting on it.
        await page.evaluate(() => {
          const seen: string[] = ((window as unknown as { __left: string[] }).__left = []);
          for (const type of ["click", "auxclick"]) {
            window.addEventListener(type, (e) => {
              seen.push(`${type} ${e.defaultPrevented ? "taken" : "left"}`);
              e.preventDefault();
            });
          }
        });
        await word(page, bar, "Guide").click({ modifiers: ["Meta"] });
        await word(page, bar, "Guide").click({ modifiers: ["Shift"] });
        await word(page, bar, "Guide").click({ button: "middle" });
        const left = await page.evaluate(() => (window as unknown as { __left: string[] }).__left);
        expect(left).toEqual(["click left", "click left", "auxclick left"]);
        await expect(panel(page, bar)).toBeHidden();
      });

      test("Enter, Space and Down open on the current row, arrows move, Esc returns", async ({ page }) => {
        await visit(page, "/guide/hosting/", bar);
        const guide = word(page, bar, "Guide");
        const menu = panel(page, bar);
        for (const key of ["Enter", "Space", "ArrowDown"]) {
          await guide.focus();
          await page.keyboard.press(key);
          await expect(menu, key).toBeVisible();
          await expect(guide).toHaveAttribute("aria-expanded", "true");
          await expect(menu.locator(":focus"), key).toHaveText("Hosting");
          const ring = await menu.locator(":focus").evaluate((a) => getComputedStyle(a).outlineStyle);
          expect(ring, "a row reached by key has a ring").not.toBe("none");
          await page.keyboard.press("ArrowUp");
          await expect(menu.locator(":focus")).toHaveText("Share");
          await page.keyboard.press("ArrowDown");
          await expect(menu.locator(":focus")).toHaveText("Hosting");
          await page.keyboard.press("Home");
          await expect(menu.locator(":focus")).toHaveText("Get started");
          await page.keyboard.press("ArrowUp");
          await expect(menu.locator(":focus")).toHaveText("Get started");
          await page.keyboard.press("End");
          await expect(menu.locator(":focus")).toHaveText("Bare");
          await page.keyboard.press("Escape");
          await expect(menu).toBeHidden();
          await expect(guide).toBeFocused();
          await expect(guide).toHaveAttribute("aria-expanded", "false");
        }
        expect(new URL(page.url()).pathname).toBe("/guide/hosting/");
      });

      test("a folded trail's levels are plain links", async ({ page }) => {
        test.skip(width > 390, "the trail does not fold");
        await visit(page, "/guide/write/forms/request/", bar);
        const menu = panel(page, bar);
        await page.locator(`${TRAIL[bar]} > button`).click();
        // In the row the page's word keeps its floor, so the name folds too, as the first row.
        if (bar === "row") await expect(menu.locator("a").first()).toHaveText("The Harbour Handbook");
        const guideLink = menu.locator("a", { hasText: /^Guide$/ });
        await expect(guideLink).toBeVisible();
        await expect(menu.locator("[aria-expanded]")).toHaveCount(0);
        await guideLink.click();
        await page.waitForURL("**/guide/");
      });
    });
  }
}

/** Where the panel hangs: its box, the frame's, and the opening word's text. */
async function hang(page: Page, menu: Locator) {
  return menu.evaluate((m) => {
    const box = (e: Element) => e.getBoundingClientRect();
    const textX = (e: Element) => {
      const range = document.createRange();
      range.selectNodeContents(e);
      return range.getBoundingClientRect().left;
    };
    const word = document.querySelector("body > header [aria-expanded=true]")!;
    const row = document.querySelector("header[data-row] > .main-nav");
    const first = m.querySelector("ul a") ?? m.querySelector("a")!;
    return {
      panel: box(m), frame: box(document.querySelector("body > header .nav-content")!), word: box(word),
      wordText: textX(word), rowText: textX(first), rowEdge: row ? box(row).bottom : null,
      height: innerHeight, scrolls: m.scrollHeight > m.clientHeight,
    };
  });
}

for (const [width, height] of [[1280, 700], [390, 700], [1280, 330]] as const) {
  for (const bar of ["header", "row"] as const) {
    test(`a panel hangs from its word's line, the book across the frame, at ${width}x${height} in the ${bar}`, async ({ page }) => {
      test.skip(bar === "row" && width === 390, "in the row at 390 only the page's word and the … show");
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ reducedMotion: "reduce" });
      const menu = panel(page, bar);
      for (const [name, path, book] of [["Guide", "/guide/hosting/", true], ["Forms and answers", "/guide/write/forms/request/", false]] as const) {
        await visit(page, path, bar);
        await word(page, bar, name).click();
        await expect(menu).toBeVisible();
        const at = await hang(page, menu);
        const top = at.rowEdge ?? at.word.bottom + 8;
        expect(Math.abs(at.panel.top - top), `${name}: the panel's top is on the line`).toBeLessThanOrEqual(1);
        expect(at.panel.bottom, `${name}: the panel ends inside the window`).toBeLessThanOrEqual(at.height - 24 + 1);
        if (book) {
          expect(Math.abs(at.panel.left - at.frame.left), "the book's left edge is the frame's").toBeLessThanOrEqual(1);
          expect(Math.abs(at.panel.right - at.frame.right), "the book's right edge is the frame's").toBeLessThanOrEqual(1);
          if (height < 400) expect(at.scrolls, "a short window scrolls the book inside").toBe(true);
        } else {
          // Unless the frame's right edge holds it back, as near the end of a phone's trail.
          const held = Math.abs(at.panel.right - at.frame.right) <= 1 && at.rowText < at.wordText;
          if (!held) expect(Math.abs(at.rowText - at.wordText), "a list's rows start under the word").toBeLessThanOrEqual(1);
          expect(at.panel.right, "a list stays inside the frame").toBeLessThanOrEqual(at.frame.right + 1);
        }
      }
    });
  }
}

// The wide page's date starts left of the menu: the indent brings its control under it.
// The header spans the site width, so the menu opens left of the column; the wide page's indent is measured from the open menu.
for (const [width, indent] of [[390, false], [1280, true]] as const) {
  test(`an open menu covers the text-size control under it at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 700 });
    await page.goto("/guide/dated/");
    await word(page, "header", "Guide").click();
    const menu = panel(page, "header");
    await expect(menu).toBeVisible();
    if (indent) {
      const [m, c] = [(await menu.boundingBox())!, (await page.locator(".font-trigger").boundingBox())!];
      const shift = Math.max(0, m.x + m.width / 2 - (c.x + c.width / 2));
      await page.addStyleTag({ content: `.date-line { padding-inline-start: ${shift}px; }` });
    }
    const control = (await page.locator(".font-trigger").boundingBox())!;
    const box = (await menu.boundingBox())!;
    const [x, y] = [control.x + control.width / 2, control.y + control.height / 2];
    expect(x > box.x && x < box.x + box.width && y > box.y && y < box.y + box.height, "the menu lies over the control").toBe(true);
    expect(await menu.evaluate((el, [x, y]) => el.contains(document.elementFromPoint(x, y)), [x, y])).toBe(true);
  });
}

test("without scripts a word is its link", async ({ holder, baseURL }) => {
  const context = await holder.newContext({ javaScriptEnabled: false, baseURL });
  const page = await context.newPage();
  await page.goto("/guide/hosting/");
  await word(page, "header", "Guide").click();
  await page.waitForURL("**/guide/");
  await context.close();
});

test("a page with a path has the row, with no contents button where there is nothing to list", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await visit(page, "/guide/hosting/", "row");
  const row = page.locator("body > header > .main-nav");
  await expect(row).toBeVisible();
  await expect(row.locator("[aria-current=page]")).toHaveText("Hosting");
  await expect(page.locator(".moss-nav-island-sections")).toBeHidden();
  await scrollTo(page, 900);
  await expect(page.locator("body > header")).toHaveAttribute("data-row", "hidden");

  await visit(page, "/guide/long/", "row");
  await expect(page.locator(".moss-nav-island-sections")).toBeVisible();

  await page.goto("/guide/bare/");
  await scrollTo(page, 900);
  await scrollTo(page, 500);
  await expect(page.locator("header")).toHaveCount(0);
});

test("the row stands on the column where margin notes move it", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await page.goto("/guide/unlisted/");
  const edges = () =>
    page.locator("body > header .nav-content").evaluate((e) => [e.getBoundingClientRect().left, e.getBoundingClientRect().right].map(Math.round));
  const column = await edges();
  expect(column[0] + column[1], "the note moved the column").toBeLessThan(1280 - 20);
  await visit(page, "/guide/unlisted/", "row");
  expect(await edges()).toEqual(column);
});

test("a press waits for the list of folders, and follows the link when it does not come", async ({ page }) => {
  let answer: () => void = () => {};
  const asked = new Promise<void>((done) => {
    answer = done;
  });
  await page.route("**/_moss/folders.json", async (route) => {
    await asked;
    await route.continue();
  });
  await page.goto("/guide/hosting/");
  const guide = word(page, "header", "Guide");
  await guide.click();
  await expect(guide).toHaveAttribute("aria-busy", "true");
  await expect(guide).not.toHaveAttribute("aria-expanded");
  answer();
  await expect(panel(page, "header")).toBeVisible();
  await expect(guide).not.toHaveAttribute("aria-busy");

  await page.unroute("**/_moss/folders.json");
  await page.route("**/_moss/folders.json", (route) => route.abort());
  await page.goto("/guide/share/");
  await guide.click();
  await page.waitForURL("**/guide/");
});

test("a press on a row of a panel the keyboard opened follows the row", async ({ page }) => {
  await page.goto("/guide/hosting/");
  await word(page, "header", "Guide").focus();
  await page.keyboard.press("Enter");
  await panel(page, "header").getByRole("link", { name: "Share" }).click();
  await page.waitForURL("**/guide/share/");
});

test("a word opens after the preview has patched the page", async ({ page }) => {
  await page.goto("/guide/hosting/");
  await word(page, "header", "Guide").click();
  await expect(panel(page, "header")).toBeVisible();
  // As a morph leaves it: the header as the build wrote it, new to the script.
  await page.evaluate(async () => {
    const built = new DOMParser().parseFromString(await (await fetch(location.href)).text(), "text/html");
    document.querySelector("header")!.replaceWith(built.querySelector("header")!);
    document.dispatchEvent(new CustomEvent("moss-morph-patched"));
  });
  await expect(panel(page, "header")).toBeHidden();
  await word(page, "header", "Guide").click();
  await expect(panel(page, "header")).toHaveCount(1);
  await expect(panel(page, "header")).toBeVisible();
});

test("a site under a path opens its folders there", async ({ page }) => {
  const origin = `http://localhost:${gatePort("path-menu:mount")}`;
  await page.route(`${origin}/~alice/**`, async (route) => {
    const response = await route.fetch({ url: route.request().url().replace("/~alice/", "/") });
    await route.fulfill({ response });
  });
  await page.goto(`${origin}/~alice/guide/hosting/`);
  await word(page, "header", "Guide").click();
  const menu = panel(page, "header");
  await expect(menu).toBeVisible();
  expect((await hrefs(menu.locator("a"))).slice(0, 2)).toEqual(["/~alice/guide/", "/~alice/guide/write/"]);
  await expect(menu.locator("[aria-current=page]")).toHaveText("Hosting");
});
