/**
 * A page whose own script runs is merged in place from a hidden copy of itself: what counts as the site's
 * script, what the merge keeps of what the page and its reader did, and when it gives up and says why.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stackIsSite } from "../scripted/author-address";
import { mergePage, resetBase, takeBase, type Scripted } from "../scripted/morph-merge";
import { loadScripted, whenQuiet, SCRIPTED_ATTR } from "../scripted/scripted-load";
import type { Watch } from "../scripted/morph-watcher";

const HERE = { origin: "http://127.0.0.1:4100", pathname: "/notes/" };
const at = (path: string) => `    at draw (http://127.0.0.1:4100${path}:12:5)`;

describe("which scripts count as the site's", () => {
  it.each([
    ["the theme's script", ["Error", at("/_moss/theme/script.ab12.js")], true],
    ["one of the site's own files", ["Error", at("/notes/essay.js")], true],
    ["a library the site's script calls, below moss's own frame", ["Error", at("/_moss/js/theme.ab12.js"), at("/vendor/lib.js")], true],
    ["moss's own script", ["Error", at("/_moss/js/theme.ab12.js")], false],
    ["an inline script, which has the page's address", ["Error", `    at http://127.0.0.1:4100/notes/:3:9`], false],
    ["another origin's tag", ["Error", "    at https://stats.example.com/tag.js:1:1"], false],
    ["frames with no address (an evaluated string)", ["Error", "    at eval (eval at run (:1:1), <anonymous>:2:3)"], false],
    ["a stack that cannot be read", [""], true],
    ["a WebKit stack", ["draw@http://127.0.0.1:4100/_moss/theme/script.ab12.js:12:5", "global code@http://127.0.0.1:4100/notes/:3:9"], true],
  ])("%s", (_, lines, site) => {
    expect(stackIsSite(lines.join("\n"), HERE)).toBe(site);
  });
});

const watch = (over: Partial<Watch> = {}): Watch => ({
  listeners: new WeakSet(), observers: new WeakSet(), original: new WeakMap(), hosts: new WeakSet(), written: new WeakSet(),
  registered: 0, mutationObservers: 0, forgetWrites: () => {}, ...over,
});
const page = (body: string) => new DOMParser().parseFromString(`<html><head></head><body>${body}</body></html>`, "text/html");
const live = (body: string) => { document.head.innerHTML = ""; document.body.innerHTML = body; };

describe("the merge keeps what the page and its reader did", () => {
  beforeEach(() => resetBase());
  const framed = (html: string) => {
    const frame = document.documentElement.appendChild(document.createElement("iframe"));
    const doc = frame.contentDocument!;
    doc.body.innerHTML = html;
    return doc;
  };
  afterEach(() => document.querySelectorAll("html > iframe").forEach(frame => frame.remove()));

  it("keeps reader state on both roots until the source changes it", () => {
    live("<main>one</main>");
    const roots = [document.documentElement, document.body];
    const next = (slide: string) => {
      const doc = framed("<main>two</main>");
      for (const el of [doc.documentElement, doc.body]) {
        el.dataset.slide = slide;
        el.className = "closed";
      }
      return doc;
    };
    try {
      for (const el of roots) { el.dataset.slide = "1"; el.className = "closed"; }
      takeBase();
      for (const el of roots) { el.dataset.slide = "3"; el.className = "reading"; }
      for (const slide of ["1", "1", "2"]) {
        mergePage(next(slide), { live: watch(), next: watch() });
        for (const el of roots) {
          expect(el.dataset.slide).toBe(slide === "1" ? "3" : "2");
          expect(el.className).toBe("reading");
        }
      }
    } finally {
      for (const el of roots) { delete el.dataset.slide; el.removeAttribute("class"); }
    }
  });

  it("keeps image stamps without starting a request in the hidden page", () => {
    live('<picture><source srcset="a.webp?_t=42 800w"><img src="a.png?_t=42"></picture>');
    takeBase();
    const next = page('<picture><source srcset="a.webp 800w"><img src="a.png"></picture>');
    const original = next.body.innerHTML;
    mergePage(next, { next: watch(), live: watch() });
    expect(next.body.innerHTML).toBe(original);
    expect(document.querySelector("source")!.srcset).toBe("a.webp?_t=42 800w");
    expect(document.images[0].getAttribute("src")).toBe("a.png?_t=42");
  });

  it("leaves a class the reader's click set, and takes the edit beside it", () => {
    live(`<p id="a">one</p><button id="b" class="q">ask</button>`);
    takeBase();
    document.getElementById("b")!.classList.add("open");
    mergePage(page(`<p id="a">one two</p><button id="b" class="q">ask</button>`), { next: watch(), live: watch() });
    expect(document.getElementById("b")!.className).toBe("q open");
    expect(document.getElementById("a")!.textContent).toBe("one two");
  });

  it("changes an attribute only when the new page holds a value it did not hold before", () => {
    live(`<a id="l" href="/a/" title="t">x</a>`);
    takeBase();
    mergePage(page(`<a id="l" href="/b/" title="t">x</a>`), { next: watch(), live: watch() });
    expect(document.getElementById("l")!.getAttribute("href")).toBe("/b/");
    document.getElementById("l")!.setAttribute("title", "set by the page");
    mergePage(page(`<a id="l" href="/b/" title="t">x</a>`), { next: watch(), live: watch() });
    expect(document.getElementById("l")!.getAttribute("title")).toBe("set by the page");
  });

  it("keeps text a script wrote and a node it made, and a disclosure the reader closed", () => {
    live(`<details open id="d"><summary>s</summary>t</details><p id="made-by-script"></p>`);
    takeBase();
    document.body.append(Object.assign(document.createElement("i"), { id: "runtime", textContent: "drawn" }));
    (document.getElementById("d") as HTMLDetailsElement).open = false;
    mergePage(page(`<details open id="d"><summary>s</summary>t</details><p id="made-by-script"></p>`), { next: watch(), live: watch() });
    expect(document.getElementById("runtime")?.textContent).toBe("drawn");
    expect((document.getElementById("d") as HTMLDetailsElement).open).toBe(false);
  });

  it("keeps what the reader typed in a field the page did not change", () => {
    live(`<input id="n" value="">`);
    takeBase();
    (document.getElementById("n") as HTMLInputElement).value = "hello";
    mergePage(page(`<input id="n" value="">`), { next: watch(), live: watch() });
    expect((document.getElementById("n") as HTMLInputElement).value).toBe("hello");
  });

  describe("what only a reload can keep", () => {
    const merge = (next: string, scripted: Scripted, before = `<ul><li id="a">a</li></ul>`) => { live(before); takeBase(); return mergePage(page(next), scripted); };

    it("an element added whose copy in the hidden page (another window, as a frame's is) holds a listener", () => {
      const next = framed(`<ul><li id="a">a</li><li id="b">b</li></ul>`);
      const w = watch(); w.listeners.add(next.getElementById("b")!);
      live(`<ul><li id="a">a</li></ul>`); takeBase();
      expect(mergePage(next, { next: w, live: watch() }).risk).toBe("listener");
      expect(document.getElementById("b")).toBeNull();
    });

    it.each([["class", "seen", "highlight"], ["style", "opacity:1", "color:red"]])("keeps observed %s across scroll drift but reloads for a source edit", (name, mark, edit) => {
      live(`<p ${name}="${mark}">one</p>`);
      const p = document.querySelector("p")!;
      const reader = watch();
      reader.observers.add(p);
      reader.original.set(p, new Map([[name, null]]));
      takeBase();
      const mergeObserved = (body: string) => mergePage(page(body), { live: reader, next: watch() });
      expect(mergeObserved("<p>two</p>").risk).toBeNull();
      expect(p.textContent).toBe("two");
      expect(p.getAttribute(name)).toBe(mark);
      expect(mergeObserved(`<p ${name}="${edit}">three</p>`).risk).toBe("observed-style");
    });

    it("a canvas, whatever added it", () => {
      expect(merge(`<ul><li id="a">a</li></ul><canvas></canvas>`, { next: watch(), live: watch() }).risk).toBe("canvas");
    });

    it("an element the script wrote to, only while the script has a listener anywhere", () => {
      const next = page(`<ul><li id="a">a</li><li id="b">b</li></ul>`);
      const w = watch({ registered: 1 }); w.written.add(next.getElementById("b")!);
      live(`<ul><li id="a">a</li></ul>`); takeBase();
      expect(mergePage(next, { next: w, live: watch() }).risk).toBe("script-wrote");
      const quiet = page(`<ul><li id="a">a</li><li id="b">b</li></ul>`);
      const w2 = watch({ registered: 0 }); w2.written.add(quiet.getElementById("b")!);
      live(`<ul><li id="a">a</li></ul>`); takeBase();
      expect(mergePage(quiet, { next: w2, live: watch() }).risk).toBeNull();
    });

    it("an element removed that holds a listener in the live page", () => {
      live(`<ul><li id="a">a</li><li id="b">b</li></ul>`); takeBase();
      const w = watch(); w.listeners.add(document.getElementById("b")!);
      expect(mergePage(page(`<ul><li id="a">a</li></ul>`), { next: watch(), live: w }).risk).toBe("listener");
      expect(document.getElementById("b")).not.toBeNull();
    });

    it("a plain paragraph merges even where the script has listeners", () => {
      const result = merge(`<ul><li id="a">a</li></ul><p id="new">new</p>`, { next: watch({ registered: 3 }), live: watch({ registered: 3 }) });
      expect(result.risk).toBeNull();
      expect(document.getElementById("new")).not.toBeNull();
    });
  });
});

describe("the hidden copy", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => { vi.useRealTimers(); document.documentElement.querySelectorAll(`iframe[${SCRIPTED_ATTR}]`).forEach((f) => f.remove()); });

  it.each([false, true])("disconnects while fonts are pending (cancelled: %s)", async (cancelled) => {
    const doc = document.implementation.createHTMLDocument();
    Object.defineProperty(doc, "fonts", { value: { ready: new Promise(() => {}) } });
    const controller = new AbortController();
    const done = vi.fn();
    const disconnect = vi.spyOn(MutationObserver.prototype, "disconnect");
    try {
      void whenQuiet(doc, 100, 3000, controller.signal).then(done);
      await vi.advanceTimersByTimeAsync(200);
      expect(done).not.toHaveBeenCalled();
      if (cancelled) controller.abort();
      await vi.advanceTimersByTimeAsync(cancelled ? 0 : 2800);
      expect(done).toHaveBeenCalledWith(false);
      expect(disconnect).toHaveBeenCalledOnce();
      expect(vi.getTimerCount()).toBe(0);
    } finally { disconnect.mockRestore(); }
  });

  it("is quiet after the window with nothing changing, and not before", async () => {
    const quiet = vi.fn();
    void whenQuiet(document, 300, 3000).then(quiet);
    await vi.advanceTimersByTimeAsync(200);
    expect(quiet).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    expect(quiet).toHaveBeenCalledWith(true);
  });

  it("is never quiet while something keeps changing, and stops at the cap", async () => {
    const quiet = vi.fn();
    const tick = setInterval(() => document.body.append(document.createElement("i")), 50);
    void whenQuiet(document, 300, 3000).then(quiet);
    await vi.advanceTimersByTimeAsync(3100);
    clearInterval(tick);
    expect(quiet).toHaveBeenCalledWith(false);
  });

  it("hangs on <html>, inert and hidden, and gives up at the cap", async () => {
    const result = loadScripted("http://localhost/notes/", 120);
    const frame = document.documentElement.querySelector<HTMLIFrameElement>(`:scope > iframe[${SCRIPTED_ATTR}]`)!;
    expect(frame).not.toBeNull();
    expect(frame.inert).toBe(true);
    expect(frame.style.visibility).toBe("hidden");
    expect(frame.getAttribute("allow")).toBe("autoplay 'none'");
    expect(frame.getAttribute("src")).toBe("http://localhost/notes/");
    await vi.advanceTimersByTimeAsync(3100);
    await expect(result).resolves.toBe("never-settled");
    expect(document.querySelector(`iframe[${SCRIPTED_ATTR}]`)).toBeNull();
  });

  it("is one at most: a newer load ends the older", async () => {
    const first = loadScripted("http://localhost/notes/", 0);
    const second = loadScripted("http://localhost/notes/", 0);
    await expect(first).resolves.toBe("superseded");
    expect(document.querySelectorAll(`iframe[${SCRIPTED_ATTR}]`)).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(3100);
    await second;
  });
});
