import { describe, it, expect, vi, beforeAll, beforeEach, afterEach } from "vitest";
import { installSelectionSync, isFindable } from "../source-target";

let posted: unknown[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  posted = [];
  document.body.innerHTML = `
    <p data-source-line="3">The beds are covered.</p>
    <div data-source-range="5-9"><span id="in-range">Inside the hero</span></div>
    <nav data-source-none><a id="chrome">Home</a></nav>`;
  vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m));
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  window.getSelection()?.removeAllRanges();
});

// One listener for the file; each test leaves no timer pending.
let sync: ReturnType<typeof installSelectionSync>;
beforeAll(() => { sync = installSelectionSync(window); });

function select(el: Element): void {
  const range = document.createRange();
  range.selectNodeContents(el);
  const sel = window.getSelection()!;
  sel.removeAllRanges();
  sel.addRange(range);
  // jsdom delivers selectionchange on a timer.
  vi.advanceTimersByTime(0);
}

describe("selection sync", () => {
  it("posts the selected words with their line even when the selection collapses before the post", () => {
    select(document.querySelector("p")!);
    // WKWebView collapses the selection on mouse-up, with no selectionchange the handler could act on.
    vi.spyOn(window, "getSelection").mockReturnValue({ isCollapsed: true, rangeCount: 0, toString: () => "" } as unknown as Selection);
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([
      { type: "moss-source-target", target: { kind: "body-line", line: 3, text: "The beds are covered." }, interaction: "select" },
    ]);
  });

  it("a selection that collapses while the user is still dragging posts nothing", () => {
    select(document.querySelector("p")!);
    window.getSelection()!.removeAllRanges();
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([]);
  });

  it("a selection of only spaces, or one long enough to be a copy, posts nothing", () => {
    document.body.insertAdjacentHTML("beforeend", `<p id="blank" data-source-line="11">   </p><p id="long" data-source-line="13">${"word ".repeat(120)}</p>`);
    select(document.getElementById("blank")!);
    vi.advanceTimersByTime(50);
    select(document.getElementById("long")!);
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([]);
  });

  it("names the range around the words, and posts nothing for template chrome", () => {
    select(document.getElementById("in-range")!);
    vi.advanceTimersByTime(50);
    select(document.getElementById("chrome")!);
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([
      { type: "moss-source-target", target: { kind: "body-range", startLine: 5, endLine: 9, text: "Inside the hero" }, interaction: "select" },
    ]);
  });

  // WebKit selects the word under a right-click; the event arrives before or after `contextmenu`.
  it.each(["before", "after"])("the words a right-click selects %s its menu opens post nothing, and the next drag posts again", (order) => {
    const p = document.querySelector("p")!;
    const menu = () => p.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, button: 2 }));
    p.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 2 }));
    if (order === "after") menu();
    select(p);
    if (order === "before") menu();
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([]);

    p.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    window.getSelection()!.removeAllRanges();
    select(p);
    vi.advanceTimersByTime(50);
    expect(posted).toHaveLength(1);
  });

  it("a page that keeps its presses to itself does not end the sync after one right-click", () => {
    const p = document.querySelector("p")!;
    p.addEventListener("mousedown", (e) => e.stopPropagation());
    p.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, button: 2 }));
    p.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    select(p);
    vi.advanceTimersByTime(50);
    expect(posted).toHaveLength(1);
  });

  it("a double-click takes its words, which occurrence they are, and posts no second message", () => {
    const p = document.querySelector("p")!;
    p.textContent = "red blue red";
    document.dispatchEvent(new MouseEvent("mousedown"));
    const range = document.createRange();
    range.setStart(p.firstChild!, 9);
    range.setEnd(p.firstChild!, 12);
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(range);
    vi.advanceTimersByTime(0);
    vi.spyOn(window, "getSelection").mockReturnValue({ isCollapsed: true, rangeCount: 0, toString: () => "" } as unknown as Selection);
    expect(sync.takeWords(p)).toEqual({ block: "red blue red", offset: 9, text: "red", findable: true });
    vi.advanceTimersByTime(50);
    expect(posted).toEqual([]);
    document.dispatchEvent(new MouseEvent("mousedown"));
    expect(sync.takeWords(p)).toBeNull();
    document.dispatchEvent(new MouseEvent("mousedown"));
  });

  it.each([
    ["<p>Overview</p>", "p", true],
    ["<h2>Overview</h2>", "h2", false],
    ["<ul><li>Overview</li></ul>", "li", false],
    ["<ul><li><p>Overview</p></li></ul>", "p", false],
    ["<blockquote><p>Overview</p></blockquote>", "p", false],
    ["<p>Overview</p><p>Overview.</p>", "p", false],
    ["<h2>Overview</h2><p>Overview</p>", "p", true],
  ])("says whether the editor may look elsewhere for the block in %s", (html, block, findable) => {
    document.body.innerHTML = html;
    expect(isFindable(document.querySelector(block)!)).toBe(findable);
  });
});
