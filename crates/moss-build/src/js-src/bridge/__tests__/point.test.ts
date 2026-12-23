/**
 * Pointing at the page from the frame: the mode a held Alt and the shell's
 * toggle make, the walk over source owners, and what a pick or hover posts.
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { installPoint, isInteractive, nextMode, ownerNode, ownerOfLine, ownerTree, pointing, walk, widened, type PointInput, type PointMode, type Tree } from "../point";

const run = (inputs: PointInput[], from: PointMode = { available: false, held: false }) => inputs.reduce(nextMode, from);
const on: PointInput = { kind: "shell", available: true };

describe("the pointing mode", () => {
  it("points while the shell says it is available, and not otherwise", () => {
    expect(pointing(run([]))).toBe(false);
    expect(pointing(run([on]))).toBe(true);
    expect(pointing(run([on, { kind: "shell", available: false }]))).toBe(false);
  });

  it("widens to every element only while Alt is held over the frame, never while unavailable", () => {
    expect(widened(run([on, { kind: "key", alt: true }]))).toBe(false);
    expect(widened(run([on, { kind: "pointer", alt: true }]))).toBe(true);
    expect(widened(run([on, { kind: "pointer", alt: true }, { kind: "key", alt: false }]))).toBe(false);
    expect(widened(run([on, { kind: "pointer", alt: true }, { kind: "leave" }]))).toBe(false);
    const held = run([{ kind: "pointer", alt: true }]);
    expect(widened(held)).toBe(false);
    expect(widened(nextMode(held, on))).toBe(true);
  });
});

describe("what the page keeps the click of", () => {
  const html = (markup: string) => { document.body.innerHTML = markup; return document.getElementById("t")!; };
  it.each([
    '<a id="t" href="/x">link</a>', '<a href="/x"><b id="t">inside a link</b></a>', '<button id="t">b</button>', '<input id="t">',
    '<label id="t">l</label>', '<details><summary id="t">s</summary></details>', '<video id="t" controls></video>', '<audio id="t"></audio>',
    '<iframe id="t"></iframe>', '<div id="t" contenteditable="true">x</div>', '<span id="t" role="tab">x</span>',
    // An ARIA widget role counts whatever the tabindex; so does a pointer cursor, which is how the country map's paths and an equation show they take a click.
    '<div id="t" role="button" tabindex="-1">x</div>', '<svg><path id="t" style="cursor:pointer" d="M0 0"/></svg>',
    '<svg id="t" class="moss-math" style="cursor:pointer"></svg>',
  ])("%s is interactive", (markup) => expect(isInteractive(html(markup))).toBe(true));
  it.each([
    '<p id="t">words</p>', '<a id="t">no href</a>', '<video id="t"></video>', '<div id="t" tabindex="-1">x</div>', '<input id="t" type="hidden">',
    '<div id="t" contenteditable="false">x</div>', '<div id="t" role="region">x</div>', '<img id="t" src="x.png">',
    '<svg><path id="t" class="moss-country" d="M0 0"/></svg>',
    // Focusable for scrolling or opening, while the text inside stays plain content.
    '<details open><summary>s</summary><p id="t">callout text</p></details>', '<div tabindex="0"><table><tr><td id="t">cell</td></tr></table></div>',
    '<figure tabindex="0"><svg><text id="t">diagram</text></svg></figure>',
  ])("%s is plain content", (markup) => expect(isInteractive(html(markup))).toBe(false));
});

describe("the walk", () => {
  // a ─ b ─ d
  //   └ c
  // e (a second root)
  const parents: Record<string, string | null> = { a: null, b: "a", c: "a", d: "b", e: null };
  const tree: Tree<string> = {
    parent: (n) => parents[n],
    children: (n) => Object.keys(parents).filter((k) => parents[k] === n),
  };

  it("goes to the parent, the first child and each sibling, and stays put at an edge", () => {
    expect(walk(tree, "d", "parent")).toBe("b");
    expect(walk(tree, "a", "parent")).toBe("a");
    expect(walk(tree, "a", "child")).toBe("b");
    expect(walk(tree, "d", "child")).toBe("d");
    expect(walk(tree, "b", "next")).toBe("c");
    expect(walk(tree, "c", "next")).toBe("c");
    expect(walk(tree, "c", "prev")).toBe("b");
    expect(walk(tree, "a", "next")).toBe("e");
  });

  it("chrome inside a sourced footer is no one's: the walk stops at it", () => {
    document.body.innerHTML = '<footer id="f" data-source-file="footer.md"><p id="t">Words</p><div id="c" data-source-none><a id="a">moss</a></div></footer>';
    const $ = (id: string) => document.getElementById(id)!;
    expect(ownerNode($("t"))).toBe($("f"));
    expect(ownerNode($("a"))).toBeNull();
  });

  it("walks the page's owners: an element's owner is the nearest element carrying a target", () => {
    document.body.innerHTML =
      '<section id="hero" class="moss-hero" data-source-range="1-3"><h1 id="h" data-source-line="2"><b id="w">Hi</b></h1></section>' +
      '<p id="p" data-source-line="5">Text</p><footer data-source-none><span id="chrome">c</span></footer>';
    const $ = (id: string) => document.getElementById(id)!;
    expect(ownerNode($("w"))).toBe($("h"));
    expect(ownerNode($("chrome"))).toBeNull();
    const owners = ownerTree(document.body);
    expect(owners.children(null)).toEqual([$("hero"), $("p")]);
    expect(walk(owners, $("h"), "parent")).toBe($("hero"));
    expect(walk(owners, $("hero"), "child")).toBe($("h"));
    expect(walk(owners, $("hero"), "next")).toBe($("p"));
  });

  it("owns a node only for a target its nearest annotated ancestor does not carry, another file's line included", () => {
    document.body.innerHTML =
      '<div id="grid" data-source-range="3-5"><div id="col" data-source-range="3-5"><p id="in" data-source-line="4">x</p></div></div>' +
      '<div data-source-file="a.md"><p id="mine" data-source-line="7"><a id="card" data-source-file="b.md" data-source-line="7">y</a></p></div>';
    const $ = (id: string) => document.getElementById(id)!;
    expect(ownerNode($("col"))).toBe($("grid"));
    expect(ownerTree(document.body).children($("grid"))).toEqual([$("in")]);
    expect(ownerNode($("card"))).toBe($("card"));
    expect(ownerTree(document.body).parent($("card"))).toBe($("mine"));
  });
});

describe("the element a source line produced", () => {
  it("does not cross out of an embedded file when its line has no owner", () => {
    document.body.innerHTML = '<div data-source-range="1-9"><aside data-source-file="aside.md"><p data-source-line="2">x</p></aside></div>';
    expect(ownerOfLine(document, 4, "aside.md")).toBeNull();
  });

  it("is the owner of the nearest element that starts at or above the line and still covers it", () => {
    document.body.innerHTML =
      '<p id="p" data-source-line="4">a</p><div id="grid" data-source-range="8-12"><p id="in" data-source-line="9">b</p><p id="in2" data-source-line="11">c</p></div>' +
      '<footer data-source-file="footer.md"><p id="f" data-source-line="2">f</p></footer>';
    const $ = (id: string) => document.getElementById(id)!;
    expect(ownerOfLine(document, 4, null)).toBe($("p"));
    expect(ownerOfLine(document, 6, null)).toBeNull();
    expect(ownerOfLine(document, 9, null)).toBe($("in"));
    expect(ownerOfLine(document, 10, null)).toBe($("grid"));
    expect(ownerOfLine(document, 2, "footer.md")).toBe($("f"));
    expect(ownerOfLine(document, 2, null)).toBeNull();
  });
});

describe("installPoint", () => {
  let posted: { type: string; [k: string]: unknown }[];
  // installPoint listens on the window for good; earlier installs would answer too.
  const added: [string, EventListenerOrEventListenerObject, unknown][] = [];
  beforeEach(() => {
    const add = window.addEventListener.bind(window);
    vi.spyOn(window, "addEventListener").mockImplementation((type, fn, opts) => { added.push([type, fn, opts]); add(type, fn, opts); });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    for (const [type, fn, opts] of added.splice(0)) window.removeEventListener(type, fn, opts as never);
    window.getSelection()?.removeAllRanges();
  });
  beforeEach(() => {
    posted = [];
    document.body.innerHTML =
      '<h2 id="h" data-source-line="4">Head</h2><p id="p" data-source-line="6">words <a id="a" href="#x">link</a></p><div id="inert">no owner</div>';
    Element.prototype.scrollIntoView = () => {};
  });
  const fire = (el: Element, type: string, init: MouseEventInit & KeyboardEventInit = {}) => {
    const Ctor = type.startsWith("key") ? KeyboardEvent : MouseEvent;
    const e = new Ctor(type, { bubbles: true, cancelable: true, ...init });
    el.dispatchEvent(e);
    return e;
  };
  const shell = (data: object) => window.dispatchEvent(new MessageEvent("message", { source: window.parent, data }));
  const $ = (id: string) => document.getElementById(id)!;
  const picks = () => posted.filter((m) => m.type === "moss-point-pick");
  const hovers = () => posted.filter((m) => m.type === "moss-point-hover");
  /** Install the bridge in a page whose editor is open. */
  function open() {
    vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    installPoint(window);
    shell({ type: "moss-point-available", on: true });
  }

  it("asks the shell, and points at nothing until it says the editor is open", () => {
    vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    installPoint(window);
    expect(posted.at(-1)).toMatchObject({ type: "moss-point-request" });
    fire($("p"), "pointermove", { altKey: true });
    expect(fire($("p"), "click", { altKey: true }).defaultPrevented).toBe(false);
    expect(posted.filter((m) => m.type !== "moss-point-request")).toEqual([]);
    expect(document.documentElement.className).toBe("");
  });

  it("keeps ordinary hover quiet and clears Alt-hover on release without another move", () => {
    open();
    expect(posted.find((m) => m.type === "moss-point")).toEqual({ type: "moss-point", on: true });
    fire($("a"), "pointermove");
    expect(hovers()).toEqual([]);
    fire($("p"), "pointermove", { altKey: true });
    expect(hovers().at(-1)).toMatchObject({ at: { target: { line: 6 } } });
    fire(document.body, "keyup", { key: "Alt" });
    expect(hovers().at(-1)).toMatchObject({ at: null, pin: null });
    expect(document.documentElement.className).toBe("");
  });

  it("puts a plain click on text on its line, and leaves the click itself to the page", () => {
    open();
    const click = fire($("p"), "click");
    expect(picks().at(-1)).toMatchObject({ target: { line: 6 } });
    expect(hovers().at(-1)).toMatchObject({ at: null, pin: null });
    expect(click.defaultPrevented).toBe(false);
  });

  it("leaves a plain click on a link to the page", () => {
    open();
    const seen = vi.fn();
    document.addEventListener("click", seen);
    const click = fire($("a"), "click");
    document.removeEventListener("click", seen);
    expect(seen).toHaveBeenCalled();
    expect(click.defaultPrevented).toBe(false);
    expect(picks()).toEqual([]);
  });

  it("points at a link on an Alt-click and keeps the page from following it", () => {
    open();
    fire($("a"), "pointermove", { altKey: true });
    expect(document.documentElement.classList.contains("moss-pointing")).toBe(true);
    const click = fire($("a"), "click", { altKey: true });
    expect(click.defaultPrevented).toBe(true);
    expect(picks().at(-1)).toMatchObject({ target: { line: 6 } });
  });

  it("does nothing for a click that ends a drag with text selected", () => {
    open();
    const range = document.createRange();
    range.selectNodeContents($("h"));
    window.getSelection()!.addRange(range);
    fire($("p"), "click");
    expect(picks()).toEqual([]);
  });

  it("leaves a click on content no source owns to the page, and says so with the cursor while Alt is held", () => {
    open();
    expect(fire($("inert"), "click").defaultPrevented).toBe(false);
    expect(picks()).toEqual([]);
    fire($("p"), "pointermove", { altKey: true });
    fire($("inert"), "pointermove", { altKey: true });
    expect(hovers().at(-1)).toMatchObject({ at: null });
    expect(document.documentElement.classList.contains("moss-point-inert")).toBe(true);
  });

  it("walks from the pick while Alt is held, and not on a bare arrow key, which scrolls", () => {
    open();
    fire($("p"), "click");
    const before = picks().length;
    const bare = fire(document.body, "keydown", { key: "ArrowLeft" });
    expect(bare.defaultPrevented).toBe(false);
    expect(picks().length).toBe(before);
    fire(document.body, "keydown", { key: "ArrowLeft", altKey: true });
    expect(picks().at(-1)).toMatchObject({ target: { line: 4, element: "h2" } });
  });

  it("ends a held Alt when the pointer leaves the frame, where Alt may come up unseen", () => {
    open();
    fire($("inert"), "pointermove", { altKey: true });
    expect(document.documentElement.classList.contains("moss-point-inert")).toBe(true);
    document.documentElement.dispatchEvent(new MouseEvent("pointerleave"));
    expect(document.documentElement.className).toBe("");
    expect(posted.filter((m) => m.type === "moss-point").at(-1)).toMatchObject({ on: true });
  });

  it("flashes without inspecting or intercepting the normal click, then clears on close", () => {
    open();
    shell({ type: "moss-point-available", on: false, editorOpen: true });
    const click = vi.fn();
    $("p").addEventListener("click", click);
    fire($("p"), "pointermove", { altKey: true });
    fire($("p"), "click");
    expect(click).toHaveBeenCalledTimes(1);
    expect(picks()).toHaveLength(0);
    expect(hovers()).toHaveLength(0);
    expect(fire($("a"), "click", { altKey: true }).defaultPrevented).toBe(false);
    shell({ type: "moss-point-line", line: 6 });
    expect(document.querySelector(".moss-fm-flash")).toBe($("p"));
    shell({ type: "moss-point-available", on: false, editorOpen: false });
    shell({ type: "moss-point-line", line: 4 });
    expect(document.querySelector(".moss-fm-flash")).toBeNull();
  });

  it("ends everything when the editor closes, whatever is held", () => {
    open();
    fire($("p"), "pointermove", { altKey: true });
    fire($("p"), "click", { altKey: true });
    shell({ type: "moss-point-available", on: false });
    expect(posted.filter((m) => m.type === "moss-point").at(-1)).toMatchObject({ on: false });
    expect(document.documentElement.className).toBe("");
    const before = posted.length;
    fire($("p"), "pointermove", { altKey: true });
    expect(fire($("a"), "click", { altKey: true }).defaultPrevented).toBe(false);
    expect(posted.length).toBe(before);
  });

  it("does not confirm ambiguous rendered text at a possibly stale line", () => {
    open();
    document.body.insertAdjacentHTML("beforeend", '<p data-source-line="9">words   link</p>');
    shell({ type: "moss-point-check", line: 6, id: 7 });
    expect(posted.at(-1)?.type).toBe("moss-point-checked");
    expect(posted.at(-1)?.text).toBeUndefined();
  });

  it("reports the rendered owner text without flashing a stale line", () => {
    open();
    shell({ type: "moss-point-check", line: 6, id: 3 });
    expect(posted.at(-1)).toMatchObject({ type: "moss-point-checked", id: 3, text: "words link" });
    expect(document.querySelector(".moss-fm-flash")).toBeNull();
  });

  it("washes only the requested owner once, never a gap or a scroll echo", () => {
    vi.useFakeTimers();
    try {
      open();
      const flash = () => document.querySelector(".moss-fm-flash");
      shell({ type: "moss-point-line", line: 6 });
      expect(flash()).toBe($("p"));
      expect(hovers()).toHaveLength(0);
      vi.advanceTimersByTime(1000);
      window.dispatchEvent(new Event("scroll"));
      vi.advanceTimersByTime(500);
      expect(flash()).toBeNull();
      shell({ type: "moss-point-line", line: 5 });
      expect(flash()).toBeNull();
      shell({ type: "moss-point-line", line: 4 });
      expect(flash()).toBe($("h"));
      fire($("p"), "click");
      expect(flash()).toBeNull();
      expect(picks()).toHaveLength(1);
      shell({ type: "moss-point-available", on: false });
      shell({ type: "moss-point-line", line: 6 });
      expect(flash()).toBeNull();
    } finally { vi.useRealTimers(); }
  });

  describe("an Alt pick pins the label", () => {
    function pinned() {
      open();
      fire($("p"), "pointermove");
      fire($("p"), "click", { altKey: true });
    }

    it("keeps the label on the picked owner while only Alt-hover outlines another", () => {
      pinned();
      expect(hovers().at(-1)).toMatchObject({ at: null, pin: { target: { line: 6 } } });
      fire($("h"), "pointermove");
      expect(hovers().at(-1)).toMatchObject({ at: null, pin: { target: { line: 6 } } });
      fire($("h"), "pointermove", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ at: { target: { line: 4 } }, pin: { target: { line: 6 } } });
      shell({ type: "moss-point-release" });
      expect(hovers().at(-1)).toMatchObject({ at: null, pin: { target: { line: 6 } } });
    });

    it("ends on Escape, and on another pick", () => {
      pinned();
      fire(document.body, "keydown", { key: "Escape" });
      expect(hovers().at(-1)).toMatchObject({ pin: null });

      fire($("h"), "click", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ pin: { target: { line: 4 } } });
      fire($("p"), "click");
      expect(hovers().at(-1)).toMatchObject({ at: null, pin: null });
    });
  });
});
