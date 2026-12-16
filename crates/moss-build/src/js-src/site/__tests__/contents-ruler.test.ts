/**
 * The contents ruler and the header's contents button, as wired by
 * `initHeaderRow()`.
 *
 * jsdom does no layout, so what is asserted here is wiring: who exists, who is
 * told what, and what is undone on a morph. Where the ruler sits, whether its
 * labels clear the text and whether it hides the button is geometry, asserted
 * in tests/render-gates/site/contents-ruler.spec.ts; the row's return on a
 * scroll up in header-scroll.spec.ts.
 */

import { afterEach, beforeEach, describe, expect, onTestFinished, test, vi } from "vitest";

import { SECTION_SYNC_EVENT } from "../nav/section-event";
import { initHeaderRow } from "../nav/header-row";

const HEADER = `
  <header>
    <nav class="main-nav">
      <div class="nav-content">
        <div class="nav-left"><a href="/" class="site-name">Home</a></div>
        <div class="nav-icons">
          <button type="button" class="moss-nav-island-sections"
                  aria-expanded="false" aria-label="Sections on this page"><svg></svg></button>
        </div>
        <div class="moss-nav-island-menu" data-island-menu="sections" hidden></div>
      </div>
    </nav>
  </header>`;

const header = () => document.querySelector<HTMLElement>("body > header")!;
const button = () => document.querySelector<HTMLButtonElement>(".moss-nav-island-sections")!;
const rulers = () => [...document.querySelectorAll<HTMLElement>(".moss-contents-ruler")];
const rulerTitles = () =>
  [...document.querySelectorAll<HTMLElement>(".moss-contents-ruler a")].map((a) =>
    a.getAttribute("aria-label"),
  );

function setPage(titles: string[]): void {
  document.querySelector("main")!.innerHTML = titles
    .map((t, i) => `<h2 id="s${i}">${t}</h2><p>…</p>`)
    .join("");
}

const nextFrame = (): Promise<void> => new Promise((resolve) => requestAnimationFrame(() => resolve()));

/** Put heading `i` at the scrollspy line and the rest above or below it, and
 *  let the frame that scroll schedules run. */
async function scrollTo(current: number): Promise<void> {
  placeHeadings(current);
  window.dispatchEvent(new Event("scroll"));
  await nextFrame();
}

function placeHeadings(current: number): void {
  document.querySelectorAll<HTMLElement>("main h2").forEach((h, i) => {
    h.getBoundingClientRect = () => ({ top: i <= current ? 0 : 900 }) as DOMRect;
  });
}

beforeEach(() => {
  // A test that marks the page (pictures, vertical) must not mark the next.
  for (const name of document.body.getAttributeNames()) document.body.removeAttribute(name);
  document.body.innerHTML = `${HEADER}<main></main><footer></footer>`;
});

describe("the contents ruler", () => {
  test("lists the page's sections by their full titles, beside main", () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    expect(rulers()).toHaveLength(1);
    expect(rulerTitles()).toEqual(["一", "二", "三"]);
    // Inside `main` it would be positioned against the article, not the window.
    expect(rulers()[0].parentElement).toBe(document.body);
    expect(rulers()[0].previousElementSibling).toBe(document.querySelector("main"));
    expect(rulers()[0].getAttribute("aria-label")).toBe("Sections on this page");
  });

  test("a morph leaves exactly one ruler, and none on a page without a contents table", () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    setPage(["甲", "乙"]);
    initHeaderRow();
    expect(rulers()).toHaveLength(1);
    expect(rulerTitles()).toEqual(["甲", "乙"]);

    setPage(["only"]);
    initHeaderRow();
    expect(rulers()).toHaveLength(0);
  });

  test("it follows the header's scrollspy, with the sections panel closed", async () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    await scrollTo(1);
    const links = [...document.querySelectorAll(".moss-contents-ruler a")];
    expect(links.map((a) => a.getAttribute("aria-current"))).toEqual([null, "true", null]);
    expect(links.map((a) => a.hasAttribute("data-read"))).toEqual([true, false, false]);
    // …and the panel's rows carry the same index once it opens.
    button().click();
    const rows = [...document.querySelectorAll('[data-island-menu="sections"] a')];
    expect(rows.map((a) => a.getAttribute("aria-current"))).toEqual([null, "true", null]);
    expect(rows.map((a) => a.hasAttribute("data-read"))).toEqual([true, false, false]);
  });

  test("a section is current once its heading passes 35% of the window's height", async () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    const at = async (top: number): Promise<number> => {
      document.querySelectorAll<HTMLElement>("main h2").forEach((h, i) => {
        h.getBoundingClientRect = () => ({ top: i < 1 ? -400 : i === 1 ? top : top + 900 }) as DOMRect;
      });
      window.dispatchEvent(new Event("scroll"));
      await nextFrame();
      return [...document.querySelectorAll(".moss-contents-ruler a")].findIndex((a) => a.getAttribute("aria-current") === "true");
    };
    expect(await at(window.innerHeight * 0.3)).toBe(1);
    expect(await at(window.innerHeight * 0.4)).toBe(0);
  });

  test("it asks nothing of the page itself: the event is its only input", () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    header().dispatchEvent(new CustomEvent(SECTION_SYNC_EVENT, { detail: { index: 2 } }));
    const links = [...document.querySelectorAll(".moss-contents-ruler a")];
    expect(links.map((a) => a.getAttribute("aria-current"))).toEqual([null, null, "true"]);
  });
});

describe("the sections button", () => {
  test("is its glyph alone, named by the label it was emitted with, in every section", async () => {
    setPage(["一", "二"]);
    placeHeadings(-1);
    initHeaderRow();
    for (const k of [0, 1]) {
      await scrollTo(k);
      expect(button().getAttribute("aria-label")).toBe("Sections on this page");
      expect(button().textContent!.trim()).toBe("");
    }
  });
});

/**
 * jsdom has no layout, so every box is empty and the ruler never finds room.
 * Give it some: the article's text far to the right of the labels, an article
 * that ends well below the middle of the window. After this the ruler is on
 * screen.
 */
function giveItRoom(): void {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    return {
      left: this.closest("main") ? 600 : 0,
      top: 0,
      bottom: 5000,
      height: 0,
      width: 0,
    } as DOMRect;
  });
}

describe("the contents button while the ruler is up", () => {
  afterEach(() => vi.restoreAllMocks());

  test("is hidden wherever the ruler is the contents list, whatever the scroll", async () => {
    giveItRoom();
    setPage(["一", "二"]);
    initHeaderRow();
    expect(header().dataset.ruler).toBe("on");
    const place = (rect: (el: Element) => Partial<DOMRect>): Promise<void> => {
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
        return { left: 600, top: 0, bottom: 0, height: 0, width: 0, ...rect(this) } as DOMRect;
      });
      window.dispatchEvent(new Event("scroll"));
      return nextFrame();
    };

    // Scrolled past the article, to the foot of the page: still the ruler's.
    await place(() => ({ top: -4000, bottom: -3000 }));
    expect([header().dataset.ruler, rulers()[0].hasAttribute("data-away")]).toEqual(["on", false]);

    // Over the opening the ruler fades, and the header still has no contents button.
    await place((el) => (el.matches("main h2") ? { top: 900 } : { top: 300 }));
    expect([header().dataset.ruler, rulers()[0].hasAttribute("data-away")]).toEqual(["away", true]);
  });

  test("an open contents panel closes on a scroll", async () => {
    giveItRoom();
    setPage(["一", "二"]);
    initHeaderRow();
    expect(header().dataset.ruler).toBe("on");
    const scrollToY = async (y: number): Promise<void> => {
      Object.defineProperty(window, "scrollY", { value: y, configurable: true });
      window.dispatchEvent(new Event("scroll"));
      await nextFrame();
    };
    const panel = document.querySelector<HTMLElement>('[data-island-menu="sections"]')!;
    button().click();
    expect(panel.hidden).toBe(false);
    await scrollToY(1700);
    expect([panel.hidden, button().getAttribute("aria-expanded")]).toEqual([true, "false"]);
    await scrollToY(0);
  });

  test("keeps its button when a site switches the ruler off with CSS", () => {
    giveItRoom();
    const style = document.createElement("style");
    style.textContent = ".moss-contents-ruler { display: none; }";
    document.head.append(style);
    setPage(["一", "二"]);
    initHeaderRow();
    expect(header().dataset.ruler).toBe("off");
    style.remove();
  });

  test("a morph to a page without a contents table gives the button back", () => {
    giveItRoom();
    setPage(["一", "二"]);
    initHeaderRow();
    setPage(["only"]);
    initHeaderRow();
    expect(header().dataset.ruler).toBeUndefined();
  });
});

test("a morph to a header that stays leaves no progress written on the fill", () => {
  header().insertAdjacentHTML(
    "beforeend",
    `<div class="moss-nav-island-progress"><div class="moss-nav-island-progress-fill"></div></div>`,
  );
  const fill = header().querySelector<HTMLElement>(".moss-nav-island-progress-fill")!;
  document.body.style.writingMode = "horizontal-tb";
  document.body.dataset.headerScroll = "hide";
  // jsdom has no matchMedia; the hide row asks it for reduced motion.
  vi.stubGlobal("matchMedia", (media: string) => ({ matches: false, media, addEventListener() {}, removeEventListener() {} }));
  onTestFinished(() => vi.unstubAllGlobals());
  initHeaderRow();
  expect(fill.style.inlineSize).not.toBe("");

  delete document.body.dataset.headerScroll;
  initHeaderRow();
  expect(fill.style.inlineSize).toBe("");
});

describe("one pass per frame", () => {
  afterEach(() => vi.restoreAllMocks());

  test("a burst of scroll and resize events is one pass, not one each", async () => {
    setPage(["一", "二", "三"]);
    initHeaderRow();
    let passes = 0;
    header().addEventListener(SECTION_SYNC_EVENT, () => passes++);
    for (let i = 0; i < 5; i++) {
      window.dispatchEvent(new Event("scroll"));
      window.dispatchEvent(new Event("resize"));
    }
    expect(passes, "nothing runs inside the event").toBe(0);
    await nextFrame();
    expect(passes).toBe(1);
  });

  test("the button comes back when a site hides the ruler later, on the next pass", async () => {
    giveItRoom();
    setPage(["一", "二"]);
    initHeaderRow();
    expect(header().dataset.ruler).toBe("on");
    const style = document.createElement("style");
    style.textContent = ".moss-contents-ruler { visibility: hidden; display: none; }";
    document.head.append(style);
    window.dispatchEvent(new Event("scroll"));
    await nextFrame();
    expect(header().dataset.ruler).toBe("off");
    style.remove();
  });
});

/**
 * A block a theme pushes into the margin, as rects: the text column at 600,
 * the labels from 0 (so 576px of room), a `data-at` block at its own left
 * edge and 800 wide (as is a `.wide` one at 300), a `data-zero` node with no
 * box. Everything shares the
 * ruler's height, so every band sits beside it.
 */
function widenedPage(blocks: string): void {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const at = this.getAttribute("data-at") ?? (this.classList.contains("wide") ? "300" : null);
    const left = at !== null ? Number(at) : this.closest("main") && !this.hasAttribute("data-zero") ? 600 : 0;
    const width = at !== null ? 800 : this.closest("main") && !this.hasAttribute("data-zero") ? 400 : 0;
    return { left, right: left + width, width, top: 0, bottom: 5000, height: 0 } as DOMRect;
  });
  document.querySelector("main")!.innerHTML = `<h2 id="s0">一</h2><p>…</p>${blocks}<h2 id="s1">二</h2><p>…</p>`;
}

const labelWidth = () => document.querySelector<HTMLElement>(".moss-contents-ruler-label")!.style.maxWidth;

describe("the labels beside a block the theme widens", () => {
  afterEach(() => vi.restoreAllMocks());

  test("stop one gutter short of a widened block's text, not of a link inside it", () => {
    widenedPage(`<div data-at="300">Figures <a href="#">in full</a></div>`);
    initHeaderRow();
    expect(labelWidth()).toBe("276px");
  });

  test("stop short of a widened block with no content of its own, such as a rule", () => {
    widenedPage(`<hr data-at="300">`);
    initHeaderRow();
    expect(labelWidth()).toBe("276px");
  });

  test("keep the text's gutter beside a band whose content stays in the column", () => {
    widenedPage(`<div data-at="0"><p>in the column</p></div>`);
    initHeaderRow();
    expect(labelWidth()).toBe("576px");
  });

  test("ignore a node that has no box", () => {
    widenedPage(`<script data-zero>void 0</script>`);
    initHeaderRow();
    expect([labelWidth(), rulers()[0].hasAttribute("data-away")]).toEqual(["576px", false]);
  });

  test("stop short of a widened block script adds after load, on the next pass", async () => {
    widenedPage("");
    initHeaderRow();
    expect(labelWidth()).toBe("576px");
    document.querySelector("main h2")!.insertAdjacentHTML("afterend", `<div data-at="300">Figures</div>`);
    await Promise.resolve();
    window.dispatchEvent(new Event("scroll"));
    await nextFrame();
    expect(labelWidth()).toBe("276px");
  });

  test("stop short of a block a class change widens after load, on the next pass", async () => {
    widenedPage(`<div id="figures">Figures</div>`);
    initHeaderRow();
    expect(labelWidth()).toBe("576px");
    document.getElementById("figures")!.classList.add("wide");
    await Promise.resolve();
    window.dispatchEvent(new Event("scroll"));
    await nextFrame();
    expect(labelWidth()).toBe("276px");
  });
});

test("a pictures ruler on a vertical page is not sent away by where its text begins", () => {
  // The lane is reserved and the dashes end at 40. Every block starts at 100
  // except the first heading, whose left edge a vertical page puts left of the
  // dashes, on a line above the ruler's span.
  document.body.dataset.contents = "pictures";
  document.body.dataset.typesetting = "vertical";
  document.body.style.setProperty("--moss-contents-lane", "8rem");
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const inMain = this.closest("main") !== null;
    const heading = this.matches("main h2#s0");
    const left = heading ? 0 : inMain ? 100 : 0;
    const width = inMain ? 400 : this.tagName === "OL" ? 40 : 0;
    const [top, bottom] = heading ? [-600, -500] : [0, 5000];
    return { left, right: left + width, width, top, bottom, height: 0 } as DOMRect;
  });
  setPage(["一", "二"]);
  initHeaderRow();
  expect([header().dataset.ruler, rulers()[0].hasAttribute("data-away")]).toEqual(["on", false]);
  vi.restoreAllMocks();
});

describe("a section's short name", () => {
  test("names it on the ruler, the button and the panel; the heading keeps its text", async () => {
    setPage(["Opening hours of the reading room", "Two", "Three"]);
    const first = document.querySelector<HTMLElement>("main h2")!;
    first.dataset.contentsLabel = "Opening hours";
    first.insertAdjacentHTML("beforeend", '<a class="moss-heading-anchor" href="#s0"></a>');
    initHeaderRow();
    expect(rulerTitles()).toEqual(["Opening hours", "Two", "Three"]);
    expect(document.querySelector(".moss-contents-ruler-label")!.textContent).toBe("Opening hours");
    button().dispatchEvent(new MouseEvent("click", { detail: 1, bubbles: true }));
    const rows = [...document.querySelectorAll('[data-island-menu="sections"] a')].map((a) => a.textContent);
    expect(rows).toEqual(["Opening hours", "Two", "Three"]);
    expect(first.textContent).toBe("Opening hours of the reading room");
  });
});

describe("two heading levels", () => {
  afterEach(() => vi.restoreAllMocks());

  const twoLevels = (top: string, sub: string): void => {
    document.querySelector("main")!.innerHTML =
      `<${top} id="a">A</${top}><${sub} id="a1">A1</${sub}><${sub} id="a2">A2</${sub}>` +
      `<${top} id="b">B</${top}><${sub} id="b1">B1</${sub}><h6 id="deep">deep</h6>`;
  };
  const subs = (selector: string) =>
    [...document.querySelectorAll(selector)].map((a) => a.hasAttribute("data-sub"));

  test("the ruler and the panel list the shallowest level and the next, sub-sections marked", () => {
    twoLevels("h2", "h3");
    initHeaderRow();
    expect(rulerTitles()).toEqual(["A", "A1", "A2", "B", "B1"]);
    expect(subs(".moss-contents-ruler a")).toEqual([false, true, true, false, true]);
    expect(subs('[data-island-menu="sections"] a')).toEqual([false, true, true, false, true]);
  });

  test("a body that starts at ### lists ### and ####", () => {
    twoLevels("h3", "h4");
    initHeaderRow();
    expect(rulerTitles()).toEqual(["A", "A1", "A2", "B", "B1"]);
  });

  test("a page with pictures keeps its sections only", () => {
    document.body.dataset.contents = "pictures";
    twoLevels("h2", "h3");
    initHeaderRow();
    expect(rulerTitles()).toEqual(["A", "B"]);
  });

  test("one section with sub-sections is still a list of one", () => {
    document.querySelector("main")!.innerHTML = `<h2 id="a">A</h2><h3 id="a1">A1</h3><h3 id="a2">A2</h3>`;
    initHeaderRow();
    expect(rulers()).toHaveLength(0);
    expect(button().hidden).toBe(true);
  });

  test("where the whole list doesn't fit, the sub-sections go and the current one is its section", () => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const rows = this.tagName === "OL" ? this.querySelectorAll("li:not([hidden])").length : 0;
      // Headings A and A1 have passed the reading line; the rest are below.
      const passed = ["a", "a1"].includes(this.id);
      return {
        left: this.closest("main") ? 600 : 0,
        top: this.closest("main") && !passed ? 5000 : 0,
        bottom: 5000,
        height: rows * 24,
        width: 0,
      } as DOMRect;
    });
    vi.spyOn(window, "innerHeight", "get").mockReturnValue(24 * 4);
    twoLevels("h2", "h3");
    initHeaderRow();
    header().dispatchEvent(new CustomEvent(SECTION_SYNC_EVENT, { detail: { index: 1 } }));
    const items = [...document.querySelectorAll<HTMLElement>(".moss-contents-ruler li")];
    expect(items.map((li) => li.hidden)).toEqual([false, true, true, false, true]);
    const links = [...document.querySelectorAll(".moss-contents-ruler a")];
    expect(links[0].getAttribute("aria-current")).toBe("true");
    expect(header().dataset.ruler).toBe("on");
  });
});
