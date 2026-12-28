/**
 * Tests for the scroll-position message emitted by iframe-bridge.ts.
 *
 * The bridge observes user scroll in the preview and posts
 * `{ type: 'moss-scroll-position', url, line }` to the parent window.
 * The `url` field is required so the parent can validate that the
 * reported line belongs to the currently-active page (and not a page
 * that was just superseded by a navigation).
 *
 * iframe-bridge.ts is an IIFE injected into the preview iframe and cannot be
 * imported, so what it computes lives in scroll-interpolate.ts and is tested
 * here directly; what only the bridge does (the message literal, the RPC case)
 * is asserted against the shipped bundle.
 */
import { describe, it, test, expect, beforeEach, afterEach, vi } from "vitest";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { anchorsAround, FOCUS_FRACTION, INPUT_REACH_MS, interpolatedScrollTop, isAlreadyShowing, readScrollPosition, scrollToSourceLine, trackReaderInput, type ScrollRequest } from "../scroll-interpolate";
import { getSourceLine } from "../source-target";

const BUNDLE_PATH = resolve(
  __dirname,
  "../../../ops/serve/js/iframe-bridge.js"
);
const bundleExists = existsSync(BUNDLE_PATH);
if (!bundleExists) {
  // eslint-disable-next-line no-console
  console.warn(
    `[iframe-bridge-scroll-sync] Skipping bundle regression test: ${BUNDLE_PATH} not found. Run \`pnpm run frontend:build\` to generate it.`
  );
}

describe("readScrollPosition (what a scroll reports, and what the editor gets when it asks)", () => {
  /** Lay out annotated paragraphs at the given viewport tops. */
  function page(tops: Record<string, number>, scrollY: number, scrollHeight = 5000): Window {
    document.body.innerHTML = Object.keys(tops)
      .map((line) => `<p data-source-line="${line}" id="l${line}">x</p>`)
      .join("");
    for (const [line, top] of Object.entries(tops)) {
      vi.spyOn(document.getElementById(`l${line}`)!, "getBoundingClientRect")
        .mockReturnValue({ top } as DOMRect);
    }
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 800 });
    Object.defineProperty(window, "scrollY", { configurable: true, value: scrollY });
    Object.defineProperty(document.documentElement, "scrollHeight", { configurable: true, value: scrollHeight });
    return window;
  }

  it("reports the line on the focus line, not the first one visible", () => {
    // Focus line is 400px down an 800px viewport: 12 sits on it, 9 above.
    expect(readScrollPosition(page({ 9: 50, 12: 380, 20: 700 }, 1500)))
      .toEqual({ line: 12, atTop: false, atBottom: false });
  });

  it("near the page top, the topmost visible line stands in for the focus line", () => {
    expect(readScrollPosition(page({ 3: 600 }, 200)).line).toBe(3);
  });

  it("at the very top with nothing annotated in view, reports line 1 and atTop", () => {
    expect(readScrollPosition(page({}, 0))).toEqual({ line: 1, atTop: true, atBottom: false });
  });

  it("past the top with nothing annotated in view, reports no line", () => {
    expect(readScrollPosition(page({}, 200)).line).toBe(0);
  });

  it("at the page bottom, reports atBottom within the 4px slack", () => {
    // 5000px page, 800px viewport: the bottom is 4200.
    expect(readScrollPosition(page({ 90: 300 }, 4198)).atBottom).toBe(true);
    expect(readScrollPosition(page({ 90: 300 }, 1000)).atBottom).toBe(false);
  });

  it("a page too short to scroll is at both edges; the receiver resolves atTop first", () => {
    expect(readScrollPosition(page({ 1: 20 }, 0, 600))).toMatchObject({ atTop: true, atBottom: true });
  });

  it("a block embedded from another file reports the page's line of its embed, not its own", () => {
    const win = page({ 2: 100, 9: 700 }, 1500);
    document.getElementById("l2")!.insertAdjacentHTML("afterend",
      '<p id="part" data-source-file="notes/part.md" data-source-line="30" data-source-host="5">x</p>');
    vi.spyOn(document.getElementById("part")!, "getBoundingClientRect").mockReturnValue({ top: 380 } as DOMRect);
    expect(readScrollPosition(win).line).toBe(5);
  });

  it("a range annotation reports its first line", () => {
    document.body.innerHTML = '<div data-source-range="18-42" id="g">grid</div>';
    expect(getSourceLine(document.getElementById("g")!)).toBe(18);
  });
});

describe("shipped bundle", () => {
  test.skipIf(!bundleExists)(
    "moss-scroll-position carries url alongside the line",
    () => {
      const region = readFileSync(BUNDLE_PATH, "utf8").match(/"moss-scroll-position"[\s\S]{0,200}/);
      expect(region).not.toBeNull();
      expect(region![0]).toMatch(/url\s*:\s*[a-zA-Z_$][\w$.]*\.href|location\.href/);
      expect(region![0]).toMatch(/line\s*:/);
      expect(region![0]).toMatch(/atBottom\s*:/);
    }
  );

  test.skipIf(!bundleExists)(
    "answers the scrollPosition RPC",
    () => {
      expect(readFileSync(BUNDLE_PATH, "utf8")).toMatch(/case\s*"scrollPosition"/);
    }
  );
});

describe("scrollToSourceLine (what the editor asks the preview to do)", () => {
  let scrollToCalls: Array<{ top: number; behavior: string }>;
  let intoViewCalls: number;

  beforeEach(() => {
    scrollToCalls = [];
    intoViewCalls = 0;
    document.body.innerHTML =
      '<h1 data-source-line="3" id="h3">Title</h1>' +
      '<p data-source-line="7" id="p7">body</p>';
    (window as unknown as { scrollTo: (opts: { top: number; behavior: string }) => void }).scrollTo =
      vi.fn((opts: { top: number; behavior: string }) => { scrollToCalls.push(opts); });
    for (const id of ["h3", "p7"]) {
      document.getElementById(id)!.scrollIntoView = vi.fn(() => { intoViewCalls++; });
    }
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 800 });
    Object.defineProperty(window, "scrollY", { configurable: true, value: 1000 });
  });

  const request = (over: Partial<ScrollRequest> = {}): ScrollRequest =>
    ({ atTop: false, atBottom: false, onlyIfOffscreen: false, ...over });

  it("the file ends above generated content, whatever lines a footer from another file carries", () => {
    document.body.insertAdjacentHTML("beforeend", '<footer data-source-file="footer.md"><p id="foot" data-source-line="99">Footer</p></footer>');
    Object.defineProperty(document.documentElement, "scrollHeight", { configurable: true, value: 5000 });
    for (const [id, y] of [["h3", 20], ["p7", 160], ["foot", 4900]] as const) {
      vi.spyOn(document.getElementById(id)!, "getBoundingClientRect").mockImplementation(
        () => new DOMRect(0, y - window.scrollY, 400, 40));
    }
    scrollToSourceLine(window, 8, request({ atBottom: true, onlyIfOffscreen: true }));
    expect(scrollToCalls[0].top).toBe(0);
  });

  it.each([
    ["shows it above the middle", 326 / 672, 4200],
    ["leaves it at the top edge", 0.1, 3880],
  ])("a page end that %s", (_, fraction, top) => {
    Object.defineProperty(document.documentElement, "scrollHeight", { configurable: true, value: 5000 });
    const bottom = 4200 + 800 * fraction;
    vi.spyOn(document.getElementById("p7")!, "getBoundingClientRect")
      .mockReturnValue(new DOMRect(0, bottom - 40 - window.scrollY, 400, 40));
    scrollToSourceLine(window, 8, request({ atBottom: true }));
    expect(scrollToCalls[0].top).toBeCloseTo(top);
  });

  it("scrolling below the last authored block does not pull the editor to EOF", () => {
    Object.defineProperty(document.documentElement, "scrollHeight", { configurable: true, value: 1800 });
    for (const el of document.querySelectorAll("h1,p")) {
      vi.spyOn(el, "getBoundingClientRect").mockReturnValue(new DOMRect(0, -900, 400, 40));
    }
    expect(readScrollPosition(window)).toEqual({ line: 0, atTop: false, atBottom: false });
  });

  it("atTop goes to the top whatever the line, without scrollIntoView", () => {
    expect(scrollToSourceLine(window, 5, request({ atTop: true }))).toEqual({ line: 0, scrolled: true });
    expect(scrollToCalls).toEqual([{ top: 0, behavior: "smooth" }]);
    expect(intoViewCalls).toBe(0);
  });

  it("line 1 without atTop is a line like any other, not a jump to the top", () => {
    // No anchor at or before line 1 here, so nothing moves.
    expect(scrollToSourceLine(window, 1, request())).toEqual({ line: 0, scrolled: false });
    expect(scrollToCalls).toHaveLength(0);
  });

  it("between two anchors it spans to the next anchor's top, across a tall gap", () => {
    // Line 5 is halfway from 3 (top 100) to 7 (top 900), with 800px of
    // unannotated embed between them: scrollY 1000 + 100 + (900 - 100)·0.5 = 1500.
    vi.spyOn(document.getElementById("h3")!, "getBoundingClientRect").mockReturnValue({ top: 100 } as DOMRect);
    vi.spyOn(document.getElementById("p7")!, "getBoundingClientRect").mockReturnValue({ top: 900 } as DOMRect);
    expect(scrollToSourceLine(window, 5, request())).toEqual({ line: 3, scrolled: true });
    expect(scrollToCalls).toEqual([{ top: 1500 - 800 * FOCUS_FRACTION, behavior: "smooth" }]);
    expect(intoViewCalls).toBe(0);
  });
});

describe("scrollToSourceLine for a restore after a reload (onlyIfOffscreen with an edge)", () => {
  let scrolls: number;
  beforeEach(() => {
    scrolls = 0;
    document.body.innerHTML = '<p data-source-line="3" id="a">a</p>';
    window.scrollTo = vi.fn(() => { scrolls++; }) as unknown as typeof window.scrollTo;
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 800 });
    Object.defineProperty(document.documentElement, "scrollHeight", { configurable: true, value: 3000 });
  });
  const at = (scrollY: number, lineTop: number) => {
    Object.defineProperty(window, "scrollY", { configurable: true, value: scrollY });
    vi.spyOn(document.getElementById("a")!, "getBoundingClientRect").mockReturnValue({ top: lineTop } as DOMRect);
  };
  const restore = (over: Partial<ScrollRequest>) => scrollToSourceLine(window, 3, { atTop: false, atBottom: false, onlyIfOffscreen: true, ...over });

  it("stays when the page already rests at the end it was asked for, though the line is off screen", () => {
    at(2200, -900);
    expect(restore({ atBottom: true }).scrolled).toBe(false);
    expect(scrolls).toBe(0);
  });

  it("stays at the top the same way", () => {
    at(0, 1500);
    expect(restore({ atTop: true }).scrolled).toBe(false);
    expect(scrolls).toBe(0);
  });

  it("stays when the line is showing, though the edge is far", () => {
    at(1000, 400);
    expect(restore({ atBottom: true }).scrolled).toBe(false);
    expect(scrolls).toBe(0);
  });

  it("follows, edge included, when neither holds", () => {
    at(1000, -500);
    expect(restore({ atBottom: true }).scrolled).toBe(true);
    expect(window.scrollTo).toHaveBeenCalledWith({ top: 2200, behavior: "smooth" });
  });
});

describe("iframe-bridge atTop bundle regression", () => {
  test.skipIf(!bundleExists)(
    "bundle emits atTop in moss-scroll-position payload",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf8");
      // postMessage object literal keys survive minification.
      const region = bundle.match(/"moss-scroll-position"[\s\S]{0,200}/);
      expect(region).not.toBeNull();
      expect(region![0]).toMatch(/atTop\s*:/);
    }
  );

  test.skipIf(!bundleExists)(
    "bundle scrollToSourceLine handler reads args[1] for atTop",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf8");
      const region = bundle.match(/case\s*"scrollToSourceLine"[\s\S]{0,400}/);
      expect(region).not.toBeNull();
      // Minifier may inline `=== true` as `===!0`; cover both.
      expect(region![0]).toMatch(/\[1\]\s*===?\s*(?:!0|true)/);
    }
  );

  test.skipIf(!bundleExists)(
    "bundle holds a line-only-if-off-screen request until the page has loaded",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf8");
      // The request waits for the load event, where the browser puts a reloaded page back.
      expect(bundle).toMatch(/readyState!?==?=?"complete"[\s\S]{0,60}addEventListener\("load"/);
    }
  );
});

describe("anchorsAround (the bridge's search for a line of the page)", () => {
  it("places a block embedded from another file at its embed's line, never at its own", () => {
    document.body.innerHTML =
      '<h1 id="h" data-source-line="1">Title</h1>' +
      '<div data-source-file="notes/part.md" data-source-host="4"><p id="a" data-source-line="3">a</p><p id="b" data-source-line="5">b</p></div>' +
      '<p id="own" data-source-line="6">after</p>' +
      '<article data-source-file="posts/one.md"><p data-source-line="2">a card</p></article>';
    const ids = (found: ReturnType<typeof anchorsAround>) => [found.best?.id, found.bestLine, found.next?.id, found.nextLine];
    expect(ids(anchorsAround(document, 3))).toEqual(["h", 1, "a", 4]);
    expect(ids(anchorsAround(document, 5))).toEqual(["a", 4, "own", 6]);
    expect(ids(anchorsAround(document, 2))).toEqual(["h", 1, "a", 4]);
  });
});

describe("interpolatedScrollTop (real bridge geometry)", () => {
  it("spans the FULL distance to the next anchor across a tall unannotated gap", () => {
    // Repro of zh-hans/文档/文档.md: p@line9 (top 100, ~40px tall) then a ~450px
    // folder-to-site.html iframe with NO data-source-line, then p@line13 (top
    // 590). Target line 11 is the midpoint of lines 9→13.
    const fraction = (11 - 9) / (13 - 9); // 0.5
    const y = interpolatedScrollTop(/*scrollY*/ 0, /*bestTop*/ 100, /*nextTop*/ 590, fraction);
    // Correct: 0 + 100 + (590-100)*0.5 = 345 — i.e. INSIDE the iframe gap.
    expect(y).toBe(345);
    // The old best.offsetHeight math would have been 0 + 100 + 40*0.5 = 120,
    // undershooting to just below p@9 and never crossing the iframe.
    expect(y).toBeGreaterThan(120);
  });

  it("adds the current scrollY offset (viewport-relative rects → absolute top)", () => {
    const y = interpolatedScrollTop(1000, 50, 250, 0.5);
    expect(y).toBe(1000 + 50 + (250 - 50) * 0.5); // 1150
  });

  it("lands at best (fraction 0) and at next (fraction 1)", () => {
    expect(interpolatedScrollTop(0, 100, 590, 0)).toBe(100);
    expect(interpolatedScrollTop(0, 100, 590, 1)).toBe(590);
  });

  it("clamps a degenerate/inverted anchor pair to best (no upward scroll)", () => {
    // next visually at or above best → span floored to 0, land at best.
    expect(interpolatedScrollTop(0, 300, 200, 0.5)).toBe(300);
  });
});

// ── The caret half of the sync (2026-08-21) ────────────────────────────────
//
// Before it, the preview followed the editor only when the SCROLLBAR moved:
// clicking, jumping with a keystroke, or typing on a line already on screen
// moved nothing, so the preview could sit on a different part of the page than
// the one being edited until a scroll shook it loose. The caret trigger fixes
// that, and this predicate is what keeps it from being unbearable — it fires on
// every keystroke, so a sync that always centred would twitch the page
// continuously while the author typed.

describe('isAlreadyShowing (the caret sync\'s quiet band)', () => {
  const H = 1000;

  test('the middle of the viewport is already showing — do not move', () => {
    expect(isAlreadyShowing(500, H)).toBe(true);
    expect(isAlreadyShowing(150, H)).toBe(true);   // exactly the top edge of the band
    expect(isAlreadyShowing(850, H)).toBe(true);   // exactly the bottom edge
  });

  test('the extreme edges are not — a target there is about to leave', () => {
    expect(isAlreadyShowing(149, H)).toBe(false);
    expect(isAlreadyShowing(851, H)).toBe(false);
  });

  test('off screen either way is not', () => {
    expect(isAlreadyShowing(-200, H)).toBe(false);  // scrolled past above
    expect(isAlreadyShowing(1400, H)).toBe(false);  // below the fold
  });

  test('the band scales with the viewport, not a fixed pixel count', () => {
    // A short preview pane keeps the same proportion; a fixed margin would
    // leave a tall pane twitchy and a short one permanently quiet.
    expect(isAlreadyShowing(40, 200)).toBe(true);
    expect(isAlreadyShowing(40, 1000)).toBe(false);
  });
});

describe.skipIf(!bundleExists)("the shipped bridge holds the restore after a reload until the page has loaded", () => {
  let state: string;
  const call = (args: unknown[]) => window.dispatchEvent(new MessageEvent("message", { data: { type: "moss-rpc-call", id: Math.random(), method: "scrollToSourceLine", args } }));
  const frames = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

  beforeEach(async () => {
    vi.resetModules();
    state = "loading";
    Object.defineProperty(document, "readyState", { configurable: true, get: () => state });
    document.body.innerHTML = '<p data-source-line="1">a</p><p data-source-line="50">b</p>';
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 800 });
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    const inert = class { observe() {} unobserve() {} disconnect() {} };
    for (const name of ["ResizeObserver", "MutationObserver", "IntersectionObserver"]) if (!(name in window)) (window as unknown as Record<string, unknown>)[name] = inert;
    Object.defineProperty(window, "top", { configurable: true, value: {} });
    // The bridge is a script for the page it serves: run it as one, and take its listeners off afterwards.
    (window as unknown as { EventSource: unknown }).EventSource = class { addEventListener() {} close() {} };
    const add = window.addEventListener.bind(window);
    vi.spyOn(window, "addEventListener").mockImplementation(((...a: Parameters<typeof add>) => { added.push(a); add(...a); }) as typeof add);
    new Function(readFileSync(BUNDLE_PATH, "utf8"))();
    vi.mocked(window.addEventListener).mockRestore();
  });
  const added: Parameters<typeof window.addEventListener>[] = [];
  afterEach(() => { for (const a of added.splice(0)) window.removeEventListener(...(a as [string, EventListener, boolean])); });

  const loaded = async () => { state = "complete"; window.dispatchEvent(new Event("load")); await frames(); };

  it("judges the restore after the load, not before", async () => {
    call([50, false, false, true, true]);
    await frames();
    expect(window.scrollTo).not.toHaveBeenCalled();
    await loaded();
    expect(window.scrollTo).toHaveBeenCalledTimes(1);
  });

  it("acts at once for a caret follow, which carries no after-load flag", () => {
    call([50, false, false, true]);
    expect(window.scrollTo).toHaveBeenCalledTimes(1);
  });

  it("drops a held restore when a newer request arrives", async () => {
    call([50, false, false, true, true]);
    call([1, false, false, false]);
    expect(window.scrollTo).toHaveBeenCalledTimes(1);
    await loaded();
    expect(window.scrollTo).toHaveBeenCalledTimes(1);
  });

  it("drops a held restore when the person scrolls or presses", async () => {
    call([50, false, false, true, true]);
    window.dispatchEvent(new Event("pointerdown"));
    await loaded();
    expect(window.scrollTo).not.toHaveBeenCalled();
  });

  it("never acts if the load never comes", async () => {
    vi.useFakeTimers();
    call([50, false, false, true, true]);
    vi.advanceTimersByTime(60_000);
    vi.useRealTimers();
    await loaded();
    expect(window.scrollTo).not.toHaveBeenCalled();
  });
});

// Whether a scroll report claims the place for the reader: a wheel, touch, key or press must come with it.
describe("trackReaderInput", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("is no one's hand before any input", () => {
    expect(trackReaderInput(new EventTarget() as unknown as Window).isHand()).toBe(false);
  });

  it.each(["wheel", "touchmove", "keydown"])("a %s makes the scroll after it the reader's, for a moment", (type) => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    win.dispatchEvent(new Event(type));
    expect(input.isHand()).toBe(true);
    vi.advanceTimersByTime(INPUT_REACH_MS + 1);
    expect(input.isHand()).toBe(false);
  });

  const press = (win: Window, type: string, buttons: number) => win.dispatchEvent(Object.assign(new Event(type), { buttons }));

  it("a press holds for as long as the buttons say it is down (a scrollbar drag), and a moment past it", () => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    press(win, "pointerdown", 1);
    vi.advanceTimersByTime(5_000);
    expect(input.isHand()).toBe(true);
    press(win, "pointerup", 0);
    vi.advanceTimersByTime(INPUT_REACH_MS + 1);
    expect(input.isHand()).toBe(false);
  });

  it("a press whose release was swallowed ends at the next event that says no button is down", () => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    press(win, "pointerdown", 2);
    win.dispatchEvent(new Event("contextmenu"));
    vi.advanceTimersByTime(INPUT_REACH_MS + 1);
    expect(input.isHand()).toBe(false);

    press(win, "pointerdown", 1);
    press(win, "pointermove", 0);
    vi.advanceTimersByTime(INPUT_REACH_MS + 1);
    expect(input.isHand()).toBe(false);
  });

  it("a mouse crossing the page with no button down is no input", () => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    press(win, "pointermove", 0);
    expect(input.isHand()).toBe(false);
    expect(input.since(Date.now())).toBe(false);
    expect(input.since(0)).toBe(false);
  });

  it("knows whether the reader acted since a time, so a scroll inside the editor's lock can still be theirs", () => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    win.dispatchEvent(new Event("wheel"));
    vi.advanceTimersByTime(100);
    const lockedAt = Date.now();
    expect(input.since(lockedAt)).toBe(false);
    vi.advanceTimersByTime(50);
    win.dispatchEvent(new Event("wheel"));
    expect(input.since(lockedAt)).toBe(true);
  });

  it("a scroll lasting past the moment, with no input since, is no one's", () => {
    const win = new EventTarget() as unknown as Window;
    const input = trackReaderInput(win);
    vi.advanceTimersByTime(10_000);
    expect(input.isHand()).toBe(false);
  });

  it("the shell's scrollbar message touches it", () => {
    const input = trackReaderInput(new EventTarget() as unknown as Window);
    input.touch();
    expect(input.isHand()).toBe(true);
  });
});
