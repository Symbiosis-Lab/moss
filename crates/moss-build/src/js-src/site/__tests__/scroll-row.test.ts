/**
 * Tests for scroll-row.ts — the dots are built from the row's own cards,
 * named for assistive tech, bring their card into view on click, and survive
 * a preview morph without compounding their listeners (idiomorph reuses the
 * row but drops the injected dots, so `moss-morph-patched` re-inits it).
 */
import { afterEach, describe, expect, test, vi } from "vitest";
import { __resetWheelGestureForTests, initScrollDots, onWheel } from "../scroll-row";

function row(cards: number, label?: string): HTMLElement {
  const g = document.createElement("div");
  g.className = "moss-grid";
  g.setAttribute("data-scroll", "");
  // The base `.moss-grid[data-scroll]` rule (site.css) always declares this;
  // real rows never see anything else on the horizontal axis, so it is the
  // default here too, not something each horizontal test restates.
  g.style.overflowX = "auto";
  if (label) g.setAttribute("aria-label", label);
  for (let i = 0; i < cards; i++) {
    const c = document.createElement("a");
    c.className = "moss-grid-card";
    c.scrollIntoView = vi.fn();
    g.appendChild(c);
  }
  document.body.appendChild(g);
  return g;
}

/** jsdom never lays anything out, so overflow has to be stubbed by hand. */
function setOverflow(g: HTMLElement, max: number): void {
  Object.defineProperty(g, "scrollWidth", { value: 1000 + max, configurable: true });
  Object.defineProperty(g, "clientWidth", { value: 1000, configurable: true });
}

/** The vertical-typesetting counterpart of `setOverflow`: a row whose inline
 * axis (the one it scrolls on under `writing-mode: vertical-rl`) is vertical. */
function setVerticalOverflow(g: HTMLElement, max: number): void {
  g.style.writingMode = "vertical-rl";
  g.style.overflowY = "auto";
  Object.defineProperty(g, "scrollHeight", { value: 1000 + max, configurable: true });
  Object.defineProperty(g, "clientHeight", { value: 1000, configurable: true });
}

const wheel = (init: WheelEventInit) => new WheelEvent("wheel", { cancelable: true, ...init });

afterEach(() => {
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  // jsdom doesn't implement matchMedia at all, so a test that wants
  // prefers-reduced-motion assigns it directly rather than spying on an
  // existing method; undo that by hand since restoreAllMocks won't.
  Reflect.deleteProperty(window, "matchMedia");
  // A test that dispatches real wheel events to exercise gesture latching
  // would otherwise leak which row "owns" the gesture into the next test.
  __resetWheelGestureForTests();
});

describe("scroll dots", () => {
  test("one labelled dot per card, in a group named after the row", () => {
    const g = row(4, "Related");
    initScrollDots();
    const nav = g.nextElementSibling as HTMLElement;
    expect(nav.className).toBe("moss-scroll-dots");
    expect(nav.getAttribute("role")).toBe("group");
    expect(nav.getAttribute("aria-label")).toBe("Related");
    const labels = Array.from(nav.querySelectorAll("button")).map((b) => b.getAttribute("aria-label"));
    expect(labels).toEqual(["1 / 4", "2 / 4", "3 / 4", "4 / 4"]);
    expect(nav.dataset.indicator).toBe("dots");
  });

  test.each([7, 8])("up to seven cards get dots; a longer row gets a count and two buttons", (count) => {
    const g = row(count, "Related");
    initScrollDots();
    const nav = g.nextElementSibling as HTMLElement;
    expect(nav.getAttribute("role")).toBe("group");
    expect(nav.getAttribute("aria-label")).toBe("Related");
    expect(nav.dataset.count).toBe(String(count));
    if (count <= 7) {
      expect(nav.dataset.indicator).toBe("dots");
      expect(nav.querySelectorAll(".moss-scroll-dots-viewport button")).toHaveLength(count);
      expect(nav.querySelectorAll("button[tabindex=\"0\"]")).toHaveLength(1);
    } else {
      expect(nav.dataset.indicator).toBe("count");
      expect(Array.from(nav.querySelectorAll("button")).map((b) => b.className)).toEqual(["moss-scroll-dots-prev", "moss-scroll-dots-next"]);
      expect(nav.querySelector(".moss-scroll-dots-count")?.textContent).toBe(`1 / ${count}${count} / ${count}`);
      expect(nav.querySelector(".moss-scroll-dots-count-size")?.textContent).toBe(`${count} / ${count}`);
    }
  });

  test("the count shows one number, the first card in view, and only the buttons that can move are live", () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    const nav = g.nextElementSibling as HTMLElement;
    const now = () => nav.querySelector(".moss-scroll-dots-count > span:first-child")?.textContent;
    const prev = nav.querySelector(".moss-scroll-dots-prev") as HTMLButtonElement;
    const next = nav.querySelector(".moss-scroll-dots-next") as HTMLButtonElement;
    expect([now(), prev.getAttribute("aria-disabled"), next.getAttribute("aria-disabled")]).toEqual(["1 / 20", "true", "false"]);
    intersectionCallback?.([5, 6, 7, 8].map((i) => ({ target: g.children[i], isIntersecting: true }) as IntersectionObserverEntry), {} as IntersectionObserver);
    expect([now(), nav.dataset.current, prev.getAttribute("aria-disabled")]).toEqual(["6 / 20", "6", "false"]);
  });

  test("next moves one view and says where it landed; previous comes back", async () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    const title = document.createElement("span");
    title.className = "moss-card-title";
    const kicker = document.createElement("span");
    kicker.className = "moss-card-kicker";
    kicker.textContent = "Essay";
    title.append(kicker, "Pier Ten");
    g.children[9].append(title, " a long description the reader does not need to hear");
    initScrollDots();
    intersectionCallback?.([5, 6, 7, 8].map((i) => ({ target: g.children[i], isIntersecting: true }) as IntersectionObserverEntry), {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    (nav.querySelector(".moss-scroll-dots-next") as HTMLButtonElement).click();
    expect(g.children[9].scrollIntoView).toHaveBeenCalled();
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(nav.querySelector("[aria-live]")?.textContent).toBe("Pier Ten, 10 / 20");
    (nav.querySelector(".moss-scroll-dots-prev") as HTMLButtonElement).click();
    expect(g.children[5].scrollIntoView).toHaveBeenCalled();
  });

  test("once the last card is in view the count reads the last card", () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([15, 16, 17, 18, 19].map((i) => ({ target: g.children[i], isIntersecting: true }) as IntersectionObserverEntry), {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    expect(nav.querySelector(".moss-scroll-dots-count > span:first-child")?.textContent).toBe("20 / 20");
    expect(nav.querySelector(".moss-scroll-dots-next")?.getAttribute("aria-disabled")).toBe("true");
  });

  test("the press that reaches the end shows, disables and says the last card at once, and keeps it while the row glides", async () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    const see = (cards: number[], isIntersecting = true) =>
      intersectionCallback?.(cards.map((i) => ({ target: g.children[i], isIntersecting }) as IntersectionObserverEntry), {} as IntersectionObserver);
    see([12, 13, 14, 15]);
    const nav = g.nextElementSibling as HTMLElement;
    const now = () => nav.querySelector(".moss-scroll-dots-count > span:first-child")?.textContent;
    const next = nav.querySelector(".moss-scroll-dots-next") as HTMLButtonElement;
    next.click();
    expect([now(), next.getAttribute("aria-disabled")]).toEqual(["20 / 20", "true"]);
    see([12, 13], false);
    see([16, 17]);
    expect(now(), "a frame of the glide").toBe("20 / 20");
    see([14, 15], false);
    expect(now(), "a frame with fewer cards in view").toBe("20 / 20");
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(nav.querySelector("[aria-live]")?.textContent).toBe("20 / 20");
  });

  test("two quick presses of next move two views, not one", () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([0, 1, 2, 3].map((i) => ({ target: g.children[i], isIntersecting: true }) as IntersectionObserverEntry), {} as IntersectionObserver);
    const next = g.nextElementSibling!.querySelector(".moss-scroll-dots-next") as HTMLButtonElement;
    next.click();
    next.click();
    expect(g.children[8].scrollIntoView).toHaveBeenCalled();
  });

  test("on a right-to-left row the buttons swap sides and point the way they move; on a vertical row they turn", () => {
    const rtl = row(9);
    rtl.style.direction = "rtl";
    const vertical = row(9);
    setVerticalOverflow(vertical, 500);
    initScrollDots();
    const rtlNav = rtl.nextElementSibling as HTMLElement;
    expect([rtlNav.dir, rtlNav.querySelector(".moss-scroll-dots-prev")?.textContent, rtlNav.querySelector(".moss-scroll-dots-next")?.textContent]).toEqual(["rtl", "›", "‹"]);
    expect((vertical.nextElementSibling as HTMLElement).dataset.axis).toBe("block");
  });

  test("the count is read by a screen reader; only its sizing copy is hidden", () => {
    const g = row(9);
    initScrollDots();
    const count = g.nextElementSibling!.querySelector(".moss-scroll-dots-count") as HTMLElement;
    expect(count.hasAttribute("aria-hidden")).toBe(false);
    expect(count.querySelector(".moss-scroll-dots-count-size")?.getAttribute("aria-hidden")).toBe("true");
  });

  test("a disabled button does nothing", () => {
    const g = row(20);
    initScrollDots();
    (g.nextElementSibling!.querySelector(".moss-scroll-dots-prev") as HTMLButtonElement).click();
    expect(Array.from(g.children).some((c) => vi.mocked((c as HTMLElement).scrollIntoView).mock.calls.length > 0)).toBe(false);
  });

  test.each([
    ["de", "Zurück", "Weiter"],
    ["deu", "Zurück", "Weiter"],
    ["zh-Hans-HK", "上一个", "下一个"],
    ["yue-HK", "上一個", "下一個"],
    ["cmn-Hant", "上一個", "下一個"],
  ])("the buttons are named in the page's language (%s)", (lang, previous, next) => {
    document.documentElement.lang = lang;
    try {
      const g = row(9);
      initScrollDots();
      const names = Array.from(g.nextElementSibling!.querySelectorAll("button")).map((b) => b.getAttribute("aria-label"));
      expect(names).toEqual([previous, next]);
    } finally {
      document.documentElement.lang = "";
    }
  });

  test("the row tells listeners its position once per change, so a theme can draw its own indicator", () => {
    const g = row(20);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    const seen: unknown[] = [];
    g.addEventListener("moss-scroll-position", (e) => seen.push((e as CustomEvent).detail));
    initScrollDots();
    intersectionCallback?.([5, 6, 7].map((i) => ({ target: g.children[i], isIntersecting: true }) as IntersectionObserverEntry), {} as IntersectionObserver);
    intersectionCallback?.([{ target: g.children[8], isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver);
    intersectionCallback?.([{ target: g.children[8], isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver);
    expect(seen, "every change of the range is reported, and only changes").toEqual([
      { current: 1, first: 1, last: 1, count: 20 },
      { current: 6, first: 6, last: 8, count: 20 },
      { current: 6, first: 6, last: 9, count: 20 },
    ]);
    const nav = g.nextElementSibling as HTMLElement;
    expect([nav.dataset.current, nav.dataset.first, nav.dataset.last], "a listener that arrives late reads the same").toEqual(["6", "6", "9"]);
  });

  test("dragging the indicator scrubs without smooth per-card animation", () => {
    const g = row(7);
    initScrollDots();
    const viewport = g.nextElementSibling!.querySelector(".moss-scroll-dots-viewport") as HTMLElement;
    Object.defineProperty(viewport, "getBoundingClientRect", { value: () => ({ width: 168 }) });
    const pointer = (type: string, clientX: number) => {
      const event = new MouseEvent(type, { button: 0, clientX, bubbles: true });
      Object.defineProperty(event, "pointerId", { value: 7 });
      return event;
    };
    viewport.dispatchEvent(pointer("pointerdown", 40));
    viewport.dispatchEvent(pointer("pointermove", 208));
    expect(g.children[6].scrollIntoView).toHaveBeenCalledWith(expect.objectContaining({ behavior: "auto" }));
    expect(g.nextElementSibling!.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("7 / 7");
    expect((g.nextElementSibling as HTMLElement).dataset.scrubbing).toBe("");
    viewport.dispatchEvent(pointer("pointerup", 208));
    (g.nextElementSibling!.querySelector("button[data-card-index=\"5\"]") as HTMLButtonElement).click();
    expect(g.children[5].scrollIntoView).not.toHaveBeenCalled();
    expect((g.nextElementSibling as HTMLElement).hasAttribute("data-scrubbing")).toBe(false);
  });

  test("End moves the dots' single tab stop to the last card", () => {
    const g = row(7);
    initScrollDots();
    const nav = g.nextElementSibling as HTMLElement;
    const current = nav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement;
    current.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("7 / 7");
    expect(nav.querySelectorAll("button[tabindex=\"0\"]")).toHaveLength(1);
    expect((document.activeElement as HTMLElement)?.getAttribute("aria-label")).toBe("7 / 7");
    expect(g.children[6].scrollIntoView).toHaveBeenCalled();
  });

  test("observer updates do not pull keyboard navigation back during a smooth scroll", () => {
    const g = row(7);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    const current = nav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement;
    current.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("7 / 7");
    expect((document.activeElement as HTMLElement)?.getAttribute("aria-label")).toBe("7 / 7");
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[6], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("7 / 7");
    intersectionCallback?.([
      { target: g.children[6], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[5], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("6 / 7");
  });

  test("pointer scrolling cancels a requested card that never reaches the viewport", () => {
    const g = row(7);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    const current = nav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement;
    current.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    g.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[4], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("5 / 7");
  });

  test("native keyboard scrolling cancels a requested card", () => {
    const g = row(7);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    const current = nav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement;
    current.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    g.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[4], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("5 / 7");
  });

  test("a requested card already in view may later leave", () => {
    const g = row(7);
    let intersectionCallback: IntersectionObserverCallback | undefined;
    class FakeIntersectionObserver {
      constructor(observerCallback: IntersectionObserverCallback) {
        intersectionCallback = observerCallback;
      }
      observe = vi.fn();
      disconnect = vi.fn();
    }
    vi.stubGlobal("IntersectionObserver", FakeIntersectionObserver);
    initScrollDots();
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: true } as IntersectionObserverEntry,
      { target: g.children[1], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    const nav = g.nextElementSibling as HTMLElement;
    (nav.querySelector("button[data-card-index=\"1\"]") as HTMLButtonElement).click();
    intersectionCallback?.([
      { target: g.children[0], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[1], isIntersecting: false } as IntersectionObserverEntry,
      { target: g.children[4], isIntersecting: true } as IntersectionObserverEntry,
    ], {} as IntersectionObserver);
    expect(nav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("5 / 7");
  });

  test("arrow keys follow the row's visual axis and direction", () => {
    const rtl = row(3);
    rtl.style.direction = "rtl";
    const vertical = row(3);
    vertical.style.writingMode = "vertical-rl";
    initScrollDots();

    const rtlNav = rtl.nextElementSibling as HTMLElement;
    (rtlNav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement).dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }),
    );
    expect(rtlNav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("2 / 3");

    const verticalNav = vertical.nextElementSibling as HTMLElement;
    const verticalCurrent = verticalNav.querySelector("button[aria-current=\"true\"]") as HTMLButtonElement;
    verticalCurrent.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    expect(verticalNav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("1 / 3");
    verticalCurrent.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(verticalNav.querySelector("button[aria-current=\"true\"]")?.getAttribute("aria-label")).toBe("2 / 3");
  });

  test("clicking a dot brings its card to the start of the row", () => {
    const g = row(3);
    initScrollDots();
    (g.nextElementSibling!.querySelectorAll("button")[2] as HTMLButtonElement).click();
    const third = g.children[2] as HTMLElement;
    expect(third.scrollIntoView).toHaveBeenCalledWith(expect.objectContaining({ inline: "start", block: "nearest" }));
    expect((g.children[0] as HTMLElement).scrollIntoView).not.toHaveBeenCalled();
  });

  test("a grid without the scroll flag gets no dots", () => {
    const g = row(3);
    g.removeAttribute("data-scroll");
    initScrollDots();
    expect(document.querySelectorAll(".moss-scroll-dots")).toHaveLength(0);
  });

  test("the dots hide when the row doesn't overflow, and show when it does", () => {
    const flush = row(3);
    setOverflow(flush, 0);
    const overflowing = row(3);
    setOverflow(overflowing, 400);
    initScrollDots();
    expect((flush.nextElementSibling as HTMLElement).hidden).toBe(true);
    expect((overflowing.nextElementSibling as HTMLElement).hidden).toBe(false);
  });

  test("a row whose computed overflow-x is visible keeps its dots hidden even though it overflows", () => {
    // The shape of the originally reported bug: a size mismatch alone
    // (scrollWidth > clientWidth) used to be read as "scrollable", even on
    // an axis the row was never declared to scroll on.
    const g = row(3);
    g.style.overflowX = "visible";
    setOverflow(g, 400);
    initScrollDots();
    expect((g.nextElementSibling as HTMLElement).hidden).toBe(true);
  });

  test("a vertical row shows its dots once it actually overflows on its own (inline/vertical) axis", () => {
    const g = row(4);
    setVerticalOverflow(g, 400);
    initScrollDots();
    expect((g.nextElementSibling as HTMLElement).hidden).toBe(false);
  });

  test("a vertical row whose computed overflow-y isn't auto/scroll keeps its dots hidden, even though scrollHeight exceeds clientHeight", () => {
    const g = row(4);
    g.style.writingMode = "vertical-rl";
    g.style.overflowY = "visible";
    Object.defineProperty(g, "scrollHeight", { value: 1400, configurable: true });
    Object.defineProperty(g, "clientHeight", { value: 1000, configurable: true });
    initScrollDots();
    expect((g.nextElementSibling as HTMLElement).hidden).toBe(true);
  });
});

describe("keyboard reachability follows the dots", () => {
  // A `data-fits` row ships `tabindex="0"` in the HTML so a no-JS narrow view
  // stays keyboard-scrollable, but once the script can see it isn't actually
  // scrollable at the current width it shouldn't be a pointless tab stop —
  // `fit()` toggles `tabIndex` off the same `isScrollableRow` check that
  // hides the dots, so the two never disagree.
  test("a row that doesn't overflow is pulled out of the tab order", () => {
    const g = row(3);
    setOverflow(g, 0);
    initScrollDots();
    expect(g.tabIndex).toBe(-1);
  });

  test("a row that overflows stays a tab stop", () => {
    const g = row(3);
    setOverflow(g, 400);
    initScrollDots();
    expect(g.tabIndex).toBe(0);
  });

  test("a vertical row follows the same rule on its own (block) axis", () => {
    const flush = row(4);
    setVerticalOverflow(flush, 0);
    const overflowing = row(4);
    setVerticalOverflow(overflowing, 400);
    initScrollDots();
    expect(flush.tabIndex).toBe(-1);
    expect(overflowing.tabIndex).toBe(0);
  });
});

describe("re-init after a preview morph", () => {
  test("a morph that drops the dots gets exactly one set back, and one wheel event still asks the row to scroll", () => {
    const g = row(4);
    setOverflow(g, 400);
    g.scrollTo = vi.fn();
    initScrollDots();
    // idiomorph reuses `g` (it matches the served row) but removes the
    // injected `.moss-scroll-dots`, which has no counterpart in the served
    // HTML — that is the actual shape of a morph, not a second initScrollDots() call.
    g.nextElementSibling!.remove();
    document.dispatchEvent(new CustomEvent("moss-morph-patched"));

    expect(document.querySelectorAll(".moss-scroll-dots")).toHaveLength(1);
    g.dispatchEvent(wheel({ deltaY: 100 }));
    expect(g.scrollTo).toHaveBeenCalledWith({ left: 100, behavior: "smooth" });
  });
});

describe("wheel over the row", () => {
  function scroller(pos: number, max = 400): HTMLElement {
    const g = row(4);
    setOverflow(g, max);
    g.scrollLeft = pos;
    // jsdom implements neither scrollTo nor scrollBy on elements at all, so
    // every test stubs whichever one onWheel actually calls.
    g.scrollTo = vi.fn();
    return g;
  }

  test("a vertical wheel scrolls the row sideways via a smooth scrollTo, never a direct scrollLeft write", () => {
    const g = scroller(0);
    const e = wheel({ deltaY: 100 });
    onWheel(g, e);
    expect(e.defaultPrevented).toBe(true);
    expect(g.scrollTo).toHaveBeenCalledWith({ left: 100, behavior: "smooth" });
    expect(g.scrollLeft).toBe(0);
  });

  test("prefers-reduced-motion swaps the glide for an instant jump", () => {
    const g = scroller(0);
    window.matchMedia = vi.fn().mockReturnValue({ matches: true }) as typeof window.matchMedia;
    onWheel(g, wheel({ deltaY: 100 }));
    expect(g.scrollTo).toHaveBeenCalledWith({ left: 100, behavior: "auto" });
  });

  test("at the end of the row the wheel passes through to the page", () => {
    const g = scroller(400);
    const down = wheel({ deltaY: 100 });
    onWheel(g, down);
    expect(down.defaultPrevented).toBe(false);
    expect(g.scrollTo).not.toHaveBeenCalled();
    const start = scroller(0);
    const up = wheel({ deltaY: -100 });
    onWheel(start, up);
    expect(up.defaultPrevented).toBe(false);
    expect(start.scrollTo).not.toHaveBeenCalled();
  });

  test("a trackpad's sideways gesture and pinch-zoom are left to the browser", () => {
    const g = scroller(100);
    const sideways = wheel({ deltaX: 80, deltaY: 10 });
    onWheel(g, sideways);
    expect(sideways.defaultPrevented).toBe(false);
    const pinch = wheel({ deltaY: 50, ctrlKey: true });
    onWheel(g, pinch);
    expect(pinch.defaultPrevented).toBe(false);
    expect(g.scrollTo).not.toHaveBeenCalled();
  });

  test("a row with nothing to scroll never takes the wheel", () => {
    const g = scroller(0, 0);
    const e = wheel({ deltaY: 100 });
    onWheel(g, e);
    expect(e.defaultPrevented).toBe(false);
    expect(g.scrollTo).not.toHaveBeenCalled();
  });

  test("deltaMode 1 reports lines, converted to pixels at 16px each", () => {
    const g = scroller(0);
    onWheel(g, wheel({ deltaY: 5, deltaMode: 1 }));
    expect(g.scrollTo).toHaveBeenCalledWith({ left: 80, behavior: "smooth" });
  });

  test("an RTL row moves the scroll target the other way", () => {
    const g = scroller(0);
    g.style.direction = "rtl";
    onWheel(g, wheel({ deltaY: 100 }));
    expect(g.scrollTo).toHaveBeenCalledWith({ left: -100, behavior: "smooth" });
  });

  test("a target that overshoots the end is clamped, so reversing right after moves back immediately", () => {
    // A single large notch (a fast wheel, or OS scroll acceleration) can add
    // more than the remaining distance in one step. Without clamping the
    // running target itself overshoots past `max`, and every reversed notch
    // afterward has to "unwind" that overshoot before the row visibly moves
    // — it would take two reversed notches here to undo an unclamped 790px
    // overshoot, instead of one.
    const g = scroller(390); // 10px from the end (max = 400)
    onWheel(g, wheel({ deltaY: 800 }));
    expect(g.scrollTo).toHaveBeenLastCalledWith({ left: 400, behavior: "smooth" });
    onWheel(g, wheel({ deltaY: -100 }));
    expect(g.scrollTo).toHaveBeenLastCalledWith({ left: 300, behavior: "smooth" });
  });
});

describe("wheel gesture latching", () => {
  function scroller(pos: number, max = 400): HTMLElement {
    const g = row(4);
    setOverflow(g, max);
    g.scrollLeft = pos;
    g.scrollTo = vi.fn();
    return g;
  }

  test("a gesture that began on the page is not taken by the row even once it passes under the cursor", () => {
    const g = scroller(0);
    document.body.dispatchEvent(wheel({ deltaY: 50 })); // the gesture starts on the page
    const e = wheel({ deltaY: 100 });
    onWheel(g, e); // <200ms later, cursor now over the row
    expect(e.defaultPrevented).toBe(false);
    expect(g.scrollTo).not.toHaveBeenCalled();
  });

  test("a fresh gesture, starting more than 200ms after the last wheel event anywhere, is taken by the row", async () => {
    const g = scroller(0);
    document.body.dispatchEvent(wheel({ deltaY: 50 })); // an old, unrelated page gesture
    await new Promise((resolve) => setTimeout(resolve, 220));
    const e = wheel({ deltaY: 100 });
    onWheel(g, e);
    expect(e.defaultPrevented).toBe(true);
    expect(g.scrollTo).toHaveBeenCalledWith({ left: 100, behavior: "smooth" });
  });
});

describe("wheel over a vertical row", () => {
  test("a vertical wheel is left to the browser's own native scroll, but kept from theme.ts's page-wide handler", () => {
    const g = row(4);
    setVerticalOverflow(g, 400);
    const stop = vi.spyOn(WheelEvent.prototype, "stopPropagation");
    const e = wheel({ deltaY: 100 });
    onWheel(g, e);
    // Neither preventDefault (the browser's native scroll is what should
    // move the row) nor a manual scrollTop write (there is none in onWheel).
    expect(e.defaultPrevented).toBe(false);
    expect(g.scrollTop).toBe(0);
    expect(stop).toHaveBeenCalled();
  });

  test("at the end of a vertical row the wheel passes all the way through, uncancelled and unstopped", () => {
    const g = row(4);
    setVerticalOverflow(g, 400);
    g.scrollTop = 400;
    const stop = vi.spyOn(WheelEvent.prototype, "stopPropagation");
    const down = wheel({ deltaY: 100 });
    onWheel(g, down);
    expect(down.defaultPrevented).toBe(false);
    expect(stop).not.toHaveBeenCalled();

    const top = row(4);
    setVerticalOverflow(top, 400);
    const stop2 = vi.spyOn(WheelEvent.prototype, "stopPropagation");
    const up = wheel({ deltaY: -100 });
    onWheel(top, up);
    expect(up.defaultPrevented).toBe(false);
    expect(stop2).not.toHaveBeenCalled();
  });

  test("a vertical row with nothing to scroll never intervenes", () => {
    const g = row(2);
    setVerticalOverflow(g, 0);
    const stop = vi.spyOn(WheelEvent.prototype, "stopPropagation");
    const e = wheel({ deltaY: 100 });
    onWheel(g, e);
    expect(e.defaultPrevented).toBe(false);
    expect(stop).not.toHaveBeenCalled();
  });

  test("a trackpad's sideways gesture over a vertical row is left alone", () => {
    const g = row(4);
    setVerticalOverflow(g, 400);
    const stop = vi.spyOn(WheelEvent.prototype, "stopPropagation");
    const sideways = wheel({ deltaX: 80, deltaY: 10 });
    onWheel(g, sideways);
    expect(sideways.defaultPrevented).toBe(false);
    expect(stop).not.toHaveBeenCalled();
  });
});
