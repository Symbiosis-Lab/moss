/**
 * Pointing at the page from the frame: the mode a held Alt and the shell's
 * toggle make, the walk over source owners, and what a pick or hover posts.
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { installPoint, nextMode, ownerNode, ownerTree, pointing, walk, type PointInput, type PointMode, type Tree } from "../point";

const run = (inputs: PointInput[], from: PointMode = { sticky: false, held: false, available: true }) => inputs.reduce(nextMode, from);

describe("the pointing mode", () => {
  it("engages a held Alt only when the pointer moves, and releases it on any event without Alt", () => {
    expect(pointing(run([{ kind: "key", alt: true }]))).toBe(false);
    expect(pointing(run([{ kind: "pointer", alt: true }]))).toBe(true);
    expect(pointing(run([{ kind: "pointer", alt: true }, { kind: "key", alt: false }]))).toBe(false);
    expect(pointing(run([{ kind: "pointer", alt: true }, { kind: "pointer", alt: false }]))).toBe(false);
    expect(pointing(run([{ kind: "pointer", alt: true }, { kind: "leave" }]))).toBe(false);
  });

  it("stays on through a release while the toggle is on", () => {
    const on = run([{ kind: "shell", sticky: true, available: true }, { kind: "pointer", alt: true }, { kind: "key", alt: false }, { kind: "leave" }]);
    expect(pointing(on)).toBe(true);
    expect(pointing(nextMode(on, { kind: "shell", sticky: false, available: true }))).toBe(false);
  });

  it("stays off, Alt held or not, while the shell says pointing is unavailable", () => {
    const off = run([{ kind: "shell", sticky: false, available: false }, { kind: "pointer", alt: true }]);
    expect(pointing(off)).toBe(false);
    expect(pointing(nextMode(off, { kind: "shell", sticky: false, available: true }))).toBe(true);
  });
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

describe("installPoint", () => {
  let posted: { type: string; [k: string]: unknown }[];
  // installPoint listens on the window for good; earlier installs would answer too.
  const added: [string, EventListenerOrEventListenerObject, unknown][] = [];
  beforeEach(() => {
    const add = window.addEventListener.bind(window);
    vi.spyOn(window, "addEventListener").mockImplementation((type: string, fn: never, opts?: never) => { added.push([type, fn, opts]); add(type, fn, opts); });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    for (const [type, fn, opts] of added.splice(0)) window.removeEventListener(type, fn, opts as never);
  });
  beforeEach(() => {
    posted = [];
    document.body.innerHTML =
      '<h2 id="h" data-source-line="4">Head</h2><p id="p" data-source-line="6"><a id="a" href="#x">link</a></p><div id="inert">no owner</div>';
  });
  const fire = (el: Element, type: string, init: MouseEventInit & KeyboardEventInit = {}) => {
    const Ctor = type.startsWith("key") ? KeyboardEvent : MouseEvent;
    const e = new Ctor(type, { bubbles: true, cancelable: true, ...init });
    el.dispatchEvent(e);
    return e;
  };

  it("hovers, picks and walks while Alt is held, and leaves a plain click to the page", () => {
    const win = window;
    Element.prototype.scrollIntoView = () => {};
    vi.spyOn(win.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    installPoint(win);
    const $ = (id: string) => document.getElementById(id)!;

    const plain = fire($("a"), "click");
    expect(plain.defaultPrevented).toBe(false);

    fire($("a"), "pointermove", { altKey: true });
    expect(posted.find((m) => m.type === "moss-point")).toMatchObject({ on: true });
    expect(posted.filter((m) => m.type === "moss-point-hover").at(-1)).toMatchObject({ at: { target: { kind: "body-line", line: 6, element: "p" } } });
    expect(document.documentElement.classList.contains("moss-pointing")).toBe(true);

    fire($("inert"), "pointermove", { altKey: true });
    expect(posted.filter((m) => m.type === "moss-point-hover").at(-1)).toMatchObject({ at: null });
    expect(document.documentElement.classList.contains("moss-point-inert")).toBe(true);

    const pick = fire($("a"), "click", { altKey: true });
    expect(pick.defaultPrevented).toBe(true);
    expect(posted.filter((m) => m.type === "moss-point-pick").at(-1)).toMatchObject({ target: { line: 6 } });

    fire(document.body, "keydown", { key: "ArrowLeft", altKey: true });
    expect(posted.filter((m) => m.type === "moss-point-pick").at(-1)).toMatchObject({ target: { line: 4, element: "h2" } });

    fire(document.body, "keyup", { key: "Alt" });
    expect(posted.filter((m) => m.type === "moss-point").at(-1)).toMatchObject({ on: false });
    expect(document.documentElement.className).toBe("");
    expect(fire($("a"), "click").defaultPrevented).toBe(false);
  });

  it("ends a held point when the pointer leaves the frame, where Alt may come up unseen", () => {
    vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    installPoint(window);
    fire(document.getElementById("inert")!, "pointermove", { altKey: true });
    expect(document.documentElement.classList.contains("moss-point-inert")).toBe(true);

    document.documentElement.dispatchEvent(new MouseEvent("pointerleave"));
    expect(posted.filter((m) => m.type === "moss-point").at(-1)).toMatchObject({ on: false });
    expect(document.documentElement.className).toBe("");
  });

  it("answers neither a held Alt nor a click once the shell replies to its request that pointing is unavailable", () => {
    vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    installPoint(window);
    expect(posted.at(-1)).toMatchObject({ type: "moss-point-request" });
    window.dispatchEvent(new MessageEvent("message", { source: window.parent, data: { type: "moss-point-sticky", on: false, available: false } }));

    const a = document.getElementById("a")!;
    fire(a, "pointermove", { altKey: true });
    expect(fire(a, "click", { altKey: true }).defaultPrevented).toBe(false);
    expect(posted.filter((m) => m.type === "moss-point" || m.type === "moss-point-pick")).toEqual([]);
    expect(document.documentElement.className).toBe("");
  });

  describe("a pick pins the label", () => {
    const hovers = () => posted.filter((m) => m.type === "moss-point-hover");
    function pinned() {
      vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
      installPoint(window);
      fire(document.getElementById("a")!, "pointermove", { altKey: true });
      fire(document.getElementById("a")!, "click", { altKey: true });
    }

    it("keeps the label on the picked owner while hover outlines another", () => {
      pinned();
      expect(hovers().at(-1)).toMatchObject({ at: null, pin: { target: { line: 6 } } });
      fire(document.getElementById("h")!, "pointermove", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ at: { target: { line: 4 } }, pin: { target: { line: 6 } } });
    });

    it("ends on Escape, and on another pick", () => {
      pinned();
      fire(document.body, "keydown", { key: "Escape", altKey: true });
      expect(hovers().at(-1)).toMatchObject({ pin: null });

      fire(document.getElementById("h")!, "click", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ pin: { target: { line: 4 } } });
      fire(document.getElementById("a")!, "click", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ pin: { target: { line: 6 } } });
    });

    it("ends with pointing, without a hover message that would pull the label from the pointer", () => {
      pinned();
      const before = hovers().length;
      document.documentElement.dispatchEvent(new MouseEvent("pointerleave"));
      expect(posted.filter((m) => m.type === "moss-point").at(-1)).toMatchObject({ on: false });
      expect(hovers().length).toBe(before);
      fire(document.getElementById("a")!, "pointermove", { altKey: true });
      expect(hovers().at(-1)).toMatchObject({ pin: null });
    });
  });
});
