/**
 * The Copy button: which code has one, where it stands, and what it copies.
 */
import { test, expect, newPage, type BrowserContext, type BrowserHolder, type Locator, type Page } from "../../support/browser-test";

const BLOCK = `first --line "<a> & b"

  third --line that is long enough to scroll sideways on every window this gate opens, however wide the column is drawn, and on`;
const LINE = "Build a site: example.com/start.md, then read every word it says before you begin";

const block = (page: Page) => page.locator(".moss-code > .moss-copy");
const line = (page: Page) => page.locator(".moss-code-line > .moss-copy");

/** What a paste gives, through the engine's own clipboard. */
async function pasted(page: Page): Promise<string> {
  await page.evaluate(() => {
    const area = document.createElement("textarea");
    area.id = "paste-here";
    document.body.append(area);
    area.focus();
  });
  await page.keyboard.press("ControlOrMeta+V");
  const area = page.locator("#paste-here");
  try {
    await expect(area).not.toHaveValue("", { timeout: 1000 });
    return await area.inputValue();
  } finally {
    await area.evaluate((a) => a.remove());
  }
}

/**
 * A press puts `text` on the clipboard. Tests running side by side can share
 * the system's one clipboard, so another's copy between press and paste means
 * pressing again.
 */
const copies = (page: Page, press: () => Promise<void>, text: string) =>
  expect(async () => {
    await press();
    expect(await pasted(page)).toBe(text);
  }).toPass({ timeout: 20_000 });

/**
 * Presses a button and gives how many milliseconds its "Copied" stood drawn.
 * The page itself watches every frame: a look from the test's process can come
 * after the word has gone.
 */
async function answerTo(button: Locator, press: () => Promise<void>): Promise<number> {
  type Watched = HTMLElement & { __drawn: Promise<number> };
  await button.evaluate((b) => {
    (b as Watched).__drawn = new Promise((done) => {
      let since: number | undefined;
      const look = () => {
        // Not the frame's own time: after a hold Chromium dates a frame from before it.
        const now = performance.now();
        if (getComputedStyle(b, "::after").visibility === "visible") since ??= now;
        else if (since !== undefined) return done(now - since);
        requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    });
  });
  await press();
  return button.evaluate((b) => (b as Watched).__drawn);
}

/** Long enough to read. The word has 1600 ms, less the wait for its first frame on a busy machine. */
const READABLE = 1000;

/** The clipboard holds the page while it is asked, as WebKit's does on a busy machine. */
const holdingClipboard = () => {
  const write = navigator.clipboard.writeText.bind(navigator.clipboard);
  Object.defineProperty(navigator.clipboard, "writeText", {
    configurable: true,
    value: (text: string) => {
      const end = performance.now() + 1200;
      while (performance.now() < end);
      return write(text);
    },
  });
};

/** The clipboard refuses, but only when the page calls `__refuse`. */
const refusingClipboard = () => {
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: {
      writeText: () =>
        new Promise<void>((_, reject) => {
          (window as unknown as { __refuse: () => void }).__refuse = () => reject(new Error("refused"));
        }),
    },
  });
};

/** Headless Chromium refuses a page the clipboard until it is granted. */
async function grantClipboard(context: BrowserContext): Promise<void> {
  if (context.browser()?.browserType().name() === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
}
test.beforeEach(({ context }) => grantClipboard(context));

for (const width of [390, 1280]) {
  test.describe(`at ${width}`, () => {
    test.use({ viewport: { width, height: 800 } });

    test("a block and a lone line have the button; inline code and a list's term don't", async ({ page }) => {
      await page.goto("/");
      await expect(page.locator(".moss-copy")).toHaveCount(2);
      await expect(block(page)).toHaveAccessibleName("Copy");
      await expect(line(page)).toHaveAccessibleName("Copy");
      const term = page.locator("li > .moss-code-line").first();
      await expect(term).toHaveCSS("display", "block");
      await expect(term).toHaveCSS("border-top-width", "0px");
    });

    test("a press puts exactly the source text on the clipboard", async ({ page }) => {
      await page.goto("/");
      await page.locator(".moss-code").hover();
      await copies(page, () => block(page).click(), BLOCK);
      await expect(page.getByRole("status")).toHaveText("Copied");
      await copies(page, () => line(page).click(), LINE);
    });

    test("Enter and Space press it, and focus shows it", async ({ page }) => {
      await page.goto("/");
      await page.mouse.move(0, 0);
      await expect(block(page)).toHaveCSS("opacity", "0");
      await page.locator(".moss-code > pre").focus();
      await expect(block(page)).toHaveCSS("opacity", "1");
      await copies(page, () => block(page).press("Enter"), BLOCK);
      await expect(page.getByRole("status")).toHaveText("Copied");
      await copies(page, () => line(page).press("Space"), LINE);
    });

    test("it covers no code, stays put while the block scrolls, and its answer moves nothing", async ({ page }) => {
      await page.goto("/");
      await page.locator(".moss-code").hover();
      const boxes = () =>
        page.evaluate(() => {
          const rect = (s: string) => {
            const r = document.querySelector(s)!.getBoundingClientRect();
            return { top: r.top, right: r.right, bottom: r.bottom, left: r.left, width: r.width };
          };
          return { button: rect(".moss-code > .moss-copy"), code: rect(".moss-code code"), pre: rect(".moss-code > pre"), line: rect(".moss-code-line"), page: document.documentElement.scrollWidth };
        });
      const rest = await boxes();
      expect(rest.button.bottom).toBeLessThanOrEqual(rest.code.top + 1);
      expect(rest.button.right).toBeLessThanOrEqual(rest.pre.right);
      expect(rest.page).toBeLessThanOrEqual(width);
      await page.locator(".moss-code > pre").evaluate((pre) => (pre.scrollLeft = 80));
      expect(await page.locator(".moss-code > pre").evaluate((pre) => pre.scrollLeft)).toBe(80);
      expect((await boxes()).button).toEqual(rest.button);
      await block(page).click();
      const copied = await boxes();
      expect(copied.button).toEqual(rest.button);
      expect(copied.line).toEqual(rest.line);
    });
  });
}

test("the button turns on the press and goes back when the clipboard refuses", async ({ page }) => {
  await page.addInitScript(refusingClipboard);
  await page.goto("/");
  // In one turn of the page, so the word's own time cannot run out between two looks.
  const looks = await line(page).evaluate(async (b) => {
    const shown = () => ["::before", "::after"].map((word) => getComputedStyle(b, word).visibility);
    const rest = shown();
    (b as HTMLElement).click();
    const pressed = shown();
    (window as unknown as { __refuse: () => void }).__refuse();
    await Promise.resolve();
    return [rest, pressed, shown()];
  });
  expect(looks).toEqual([["visible", "hidden"], ["hidden", "visible"], ["visible", "hidden"]]);
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("its words are in the page's language", async ({ page }) => {
  await page.goto("/zh/");
  await expect(line(page)).toHaveAccessibleName("复制");
  await expect(line(page)).toHaveAttribute("data-done", "已复制");
});

test("selecting across a block and a line copies neither word", async ({ page }) => {
  await page.goto("/");
  const selected = await page.evaluate(() => {
    getSelection()!.selectAllChildren(document.querySelector("article")!);
    return getSelection()!.toString();
  });
  expect(selected).toContain(LINE);
  expect(selected).not.toContain("Cop");
});

/** The page on a phone; `init` runs before its scripts. */
async function onPhone(holder: BrowserHolder, init: () => void = () => {}): Promise<Page> {
  const context = await holder.newContext({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true });
  await grantClipboard(context);
  const page = await newPage(context);
  await page.addInitScript(init);
  await page.goto(test.info().project.use.baseURL!);
  return page;
}

test("on a touch screen the button shows at rest, 44 px both ways", async ({ holder }) => {
  const page = await onPhone(holder);
  expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
  for (const button of [block(page), line(page)]) {
    await expect(button).toHaveCSS("opacity", "1");
    const box = (await button.boundingBox())!;
    expect(box.width).toBeGreaterThanOrEqual(44);
    expect(box.height).toBeGreaterThanOrEqual(44);
    expect(await answerTo(button, () => button.tap())).toBeGreaterThan(READABLE);
  }
  await page.context().close();
});

test("a tap is answered long enough to read when the clipboard holds the page", async ({ holder }) => {
  const page = await onPhone(holder, holdingClipboard);
  expect(await answerTo(block(page), () => block(page).tap())).toBeGreaterThan(READABLE);
  await page.context().close();
});

test("without scripts there is no button, and one click selects the whole line", async ({ holder }) => {
  const context = await holder.newContext({ javaScriptEnabled: false });
  const page = await newPage(context);
  await page.goto(test.info().project.use.baseURL!);
  await expect(page.locator(".moss-copy")).toHaveCount(0);
  // `evaluate` is the test's, not the page's, so it still answers here.
  await page.locator("p.moss-code-line:not(li > *) > code").click();
  expect(await page.evaluate(() => getSelection()!.toString().trim())).toBe(LINE);
  await context.close();
});
