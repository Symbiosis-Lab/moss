/**
 * Pins the actual bug fix: switching the previewed starter must never
 * reorder, re-append, or reparent a guest wrapper. WebKit destroys an
 * `<iframe>`'s browsing context (reloading the guest page) when it's
 * removed from the document, even for a remove-then-reinsert back to the
 * same spot — a plain `appendChild` on an already-attached node does
 * exactly that. `starter-frame-bridge.test.ts` covers the bridge's own
 * wiring; this file is about `StarterFrame`'s own DOM-mutation contract and
 * its `data-state` bookkeeping.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { PREVIEW_RETRY_MS, StarterFrame } from "../starter-frame";
import type { StarterRow } from "../../../shared/starters/starter-row";
import { createStarterStore, type StarterState } from "../../../shared/starters/starter-store";

const row = (id: string, name: string): StarterRow => ({
  id,
  name,
  line: "",
  credit: "",
  available: true,
  poster_light: null,
  poster_dark: null,
});

const starters = [row("a", "A"), row("b", "B"), row("c", "C")];

function makeFrame() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const store = createStarterStore();
  const previewUrl = vi.fn(async (id: string): Promise<string | null> => `http://localhost:9/${id}/`);
  const previewFailed = vi.fn();
  const frame = new StarterFrame({
    raise: () => container,
    clear: () => container.replaceChildren(),
    onActiveTitle: () => {},
    snapshotRect: async () => { throw new Error("n/a"); },
    store,
    previewUrl,
    previewFailed,
  });
  let rev = 0;
  /** What Rust broadcasts: the starter's whole row, with a rising revision. */
  const setState = (id: string, state: StarterState) => store.apply({ id, rev: ++rev, state });
  return { frame, container, store, previewUrl, previewFailed, setState };
}

const guestEl = (container: HTMLElement, index: number) =>
  container.querySelector<HTMLElement>(`[data-starter-index="${index}"]`)!;

describe("StarterFrame guest stacking", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("switchTo performs no childList mutation on the frame element", () => {
    const { frame, container } = makeFrame();
    frame.show(starters, 0);
    const frameEl = container.querySelector(".moss-starter-frame")!;
    const childrenBefore = Array.from(frameEl.children);

    const observer = new MutationObserver(() => {});
    observer.observe(frameEl, { childList: true });

    frame.switchTo(1);

    // takeRecords() is synchronous — no need to wait for the (micro)task
    // the callback would otherwise run in.
    expect(observer.takeRecords()).toHaveLength(0);
    expect(Array.from(frameEl.children)).toEqual(childrenBefore);
    observer.disconnect();
  });

  it("keeps the same wrapper node identity for every guest across a switch", () => {
    const { frame, container } = makeFrame();
    frame.show(starters, 0);
    const guest0 = guestEl(container, 0);
    const guest1 = guestEl(container, 1);
    const guest2 = guestEl(container, 2);

    frame.switchTo(1);

    expect(guestEl(container, 0)).toBe(guest0);
    expect(guestEl(container, 1)).toBe(guest1);
    expect(guestEl(container, 2)).toBe(guest2);
  });

  it("sets data-state to active/idle on the initial show, then active/leaving/idle after a switch", () => {
    const { frame, container } = makeFrame();
    frame.show(starters, 0);
    expect(guestEl(container, 0).dataset.state).toBe("active");
    expect(guestEl(container, 1).dataset.state).toBe("idle");
    expect(guestEl(container, 2).dataset.state).toBe("idle");

    frame.switchTo(1);

    expect(guestEl(container, 0).dataset.state).toBe("leaving");
    expect(guestEl(container, 1).dataset.state).toBe("active");
    expect(guestEl(container, 2).dataset.state).toBe("idle");
  });

  it("a rapid A -> B -> C burst leaves only the immediately-previous guest leaving, A back to idle", () => {
    const { frame, container } = makeFrame();
    frame.show(starters, 0);

    frame.switchTo(1);
    frame.switchTo(2);

    expect(guestEl(container, 0).dataset.state).toBe("idle");
    expect(guestEl(container, 1).dataset.state).toBe("leaving");
    expect(guestEl(container, 2).dataset.state).toBe("active");
  });

  it("the burst is also mutation-free: three switches, zero childList changes", () => {
    const { frame, container } = makeFrame();
    frame.show(starters, 0);
    const frameEl = container.querySelector(".moss-starter-frame")!;
    const childrenBefore = Array.from(frameEl.children);

    const observer = new MutationObserver(() => {});
    observer.observe(frameEl, { childList: true });

    frame.switchTo(1);
    frame.switchTo(2);
    frame.switchTo(0);

    expect(observer.takeRecords()).toHaveLength(0);
    expect(Array.from(frameEl.children)).toEqual(childrenBefore);
    observer.disconnect();
  });
});

describe("StarterFrame guest loading follows the starter's state", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  const iframeOf = (container: HTMLElement, index: number) => guestEl(container, index).querySelector("iframe")!;

  it("a guest stays its poster, and asks for no URL, until its starter is ready", async () => {
    const { frame, container, previewUrl, setState } = makeFrame();
    frame.show(starters, 0);
    setState("a", { kind: "downloading", done: 1, total: 4 });
    setState("b", { kind: "failed", reason: "connection", retry_after: null });
    setState("c", { kind: "unavailable", needs: "9.9.9" });
    await Promise.resolve();
    expect(previewUrl).not.toHaveBeenCalled();
    for (const i of [0, 1, 2]) expect(iframeOf(container, i).getAttribute("src")).toBeNull();
  });

  it("loads the iframe with the URL starter_preview returns once the starter turns ready", async () => {
    const { frame, container, previewUrl, setState } = makeFrame();
    frame.show(starters, 0);
    setState("b", { kind: "ready" });
    await vi.waitFor(() => expect(iframeOf(container, 1).src).toBe("http://localhost:9/b/"));
    expect(previewUrl).toHaveBeenCalledWith("b");
    expect(previewUrl).toHaveBeenCalledTimes(1);
    expect(iframeOf(container, 0).getAttribute("src")).toBeNull();
  });

  it("a starter already ready when the picker opens loads as its guest is created, and later rows do not ask again", async () => {
    const { frame, container, previewUrl, setState } = makeFrame();
    setState("a", { kind: "ready" });
    frame.show(starters, 0);
    await vi.waitFor(() => expect(iframeOf(container, 0).src).toBe("http://localhost:9/a/"));
    setState("a", { kind: "ready" });
    expect(previewUrl).toHaveBeenCalledTimes(1);
  });

  describe("a URL that does not come", () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it("is asked for once more after a short wait, and loads then", async () => {
      vi.useFakeTimers();
      const { frame, container, previewUrl, previewFailed, setState } = makeFrame();
      frame.show(starters, 0);
      previewUrl.mockResolvedValueOnce(null);
      setState("a", { kind: "ready" });
      await vi.advanceTimersByTimeAsync(PREVIEW_RETRY_MS - 1);
      expect(previewUrl).toHaveBeenCalledTimes(1);
      await vi.advanceTimersByTimeAsync(1);
      expect(previewUrl).toHaveBeenCalledTimes(2);
      expect(iframeOf(container, 0).src).toBe("http://localhost:9/a/");
      expect(previewFailed).not.toHaveBeenCalled();
    });

    it("twice fails the starter in Rust, and the guest loads once Retry has made it ready again", async () => {
      vi.useFakeTimers();
      const { frame, container, previewUrl, previewFailed, setState } = makeFrame();
      frame.show(starters, 0);
      previewUrl.mockRejectedValueOnce(new Error("ipc")).mockResolvedValueOnce(null);
      setState("a", { kind: "ready" });
      await vi.advanceTimersByTimeAsync(PREVIEW_RETRY_MS);
      expect(previewFailed).toHaveBeenCalledWith("a");
      expect(iframeOf(container, 0).getAttribute("src")).toBeNull();
      // What Rust sends then: the failure, and after Retry the starter readied again from disk.
      setState("a", { kind: "failed", reason: "other", retry_after: 1 });
      setState("a", { kind: "poster" });
      setState("a", { kind: "ready" });
      await vi.advanceTimersByTimeAsync(0);
      expect(previewUrl).toHaveBeenCalledTimes(3);
      expect(iframeOf(container, 0).src).toBe("http://localhost:9/a/");
    });

    it("is not asked for again after the picker closed", async () => {
      vi.useFakeTimers();
      const { frame, previewUrl, previewFailed, setState } = makeFrame();
      frame.show(starters, 0);
      previewUrl.mockResolvedValueOnce(null);
      setState("a", { kind: "ready" });
      await vi.advanceTimersByTimeAsync(0);
      frame.hide();
      await vi.advanceTimersByTimeAsync(PREVIEW_RETRY_MS);
      expect(previewUrl).toHaveBeenCalledTimes(1);
      expect(previewFailed).not.toHaveBeenCalled();
    });
  });

  it("shows a quiet progress hairline over a downloading starter's poster, and takes it away after", () => {
    const { frame, container, setState } = makeFrame();
    frame.show([{ ...starters[0], poster_light: "/a.png" }, starters[1], starters[2]], 0);
    setState("a", { kind: "downloading", done: 1, total: 4 });
    const bar = guestEl(container, 0).querySelector<HTMLElement>(".moss-starter-guest__progress")!;
    expect(bar.getAttribute("aria-hidden")).toBe("true");
    expect(bar.firstElementChild!.getAttribute("style")).toBe("width:25%");
    setState("a", { kind: "failed", reason: "other", retry_after: null });
    expect(guestEl(container, 0).querySelector(".moss-starter-guest__progress")).toBeNull();
  });
});

describe("StarterFrame poster hand-off", () => {
  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = "";
  });

  const withPoster = [{ ...starters[0], poster_light: "/a.png" }, starters[1], starters[2]];
  const say = (container: HTMLElement, type: string, extra: object = {}) =>
    window.dispatchEvent(new MessageEvent("message", { data: { type, title: "t", ...extra }, source: guestEl(container, 0).querySelector("iframe")!.contentWindow }));
  const posterOf = (container: HTMLElement) => guestEl(container, 0).querySelector<HTMLElement>(".moss-starter-guest__poster");

  it("asks for the poster with CORS, before it has a src, so a canvas drawn from it can still be uploaded to WebGL", () => {
    const { frame, container } = makeFrame();
    const srcWhenAttributeSet: Array<string | null> = [];
    const desc = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "crossOrigin")!;
    Object.defineProperty(HTMLImageElement.prototype, "crossOrigin", { configurable: true, get: desc.get, set(v) { srcWhenAttributeSet.push(this.getAttribute("src")); desc.set!.call(this, v); } });
    try { frame.show(withPoster, 0); } finally { Object.defineProperty(HTMLImageElement.prototype, "crossOrigin", desc); }
    expect(posterOf(container)!.getAttribute("crossorigin")).toBe("anonymous");
    expect(srcWhenAttributeSet).toEqual([null]);
    frame.hide();
  });

  it("keeps the poster up after the guest's first navigation message, and fades it once the guest has been quiet", async () => {
    vi.useFakeTimers();
    const { frame, container } = makeFrame();
    frame.show(withPoster, 0);
    say(container, "moss-navigation");
    await vi.advanceTimersByTimeAsync(100);
    expect(posterOf(container)!.style.opacity).toBe(""); // the bridge is up; fonts and first paint are not known to be
    await vi.advanceTimersByTimeAsync(200);
    expect(posterOf(container)!.style.opacity).toBe("0");
    frame.hide();
  });

  it("a layout change reported meanwhile (a late font resizing the page) restarts the wait", async () => {
    vi.useFakeTimers();
    const { frame, container } = makeFrame();
    frame.show(withPoster, 0);
    say(container, "moss-navigation");
    await vi.advanceTimersByTimeAsync(200);
    say(container, "moss-iframe-scroll", { scrollTop: 0 });
    await vi.advanceTimersByTimeAsync(200);
    expect(posterOf(container)!.style.opacity).toBe("");
    await vi.advanceTimersByTimeAsync(100);
    expect(posterOf(container)!.style.opacity).toBe("0");
    frame.hide();
  });

  it("a guest that never goes quiet loses its poster anyway", async () => {
    vi.useFakeTimers();
    const { frame, container } = makeFrame();
    frame.show(withPoster, 0);
    const poster = posterOf(container)!;
    say(container, "moss-navigation");
    for (let i = 0; i < 30; i++) {
      await vi.advanceTimersByTimeAsync(100);
      say(container, "moss-iframe-scroll", { scrollTop: 0 });
    }
    expect(poster.style.opacity).toBe("0");
    frame.hide();
  });

  it("a guest is laid out at the posters' 1600px width and scaled to the frame, which the poster's own width matches", () => {
    const { frame, container } = makeFrame();
    frame.show(withPoster, 0);
    const el = container.querySelector<HTMLElement>(".moss-starter-frame")!;
    const scale = parseFloat(el.style.getPropertyValue("--moss-starter-scale"));
    expect(el.style.getPropertyValue("--moss-starter-design-w")).toBe("1600px");
    expect(scale * 1600).toBeCloseTo(parseFloat(el.style.width), 3); // jsdom has no border or layout: the inside is the frame
    expect(parseFloat(el.style.getPropertyValue("--moss-starter-design-h")) * scale).toBeCloseTo(parseFloat(el.style.height), 0);
    frame.hide();
  });
});

describe("StarterFrame follows the device toggle", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  const withPoster = [{ ...starters[0], poster_light: "/a.png" }, starters[1], starters[2]];

  /** `makeFrame`'s container, inside the preview container the device toggle's class lives on. */
  function inPreview() {
    const made = makeFrame();
    const preview = document.createElement("div");
    preview.className = "moss-preview-container";
    preview.appendChild(made.container);
    document.body.appendChild(preview);
    Object.defineProperty(made.container, "clientWidth", { value: 1400, configurable: true });
    Object.defineProperty(made.container, "clientHeight", { value: 1100, configurable: true });
    made.frame.show(withPoster, 0);
    const el = made.container.querySelector<HTMLElement>(".moss-starter-frame")!;
    const toggle = async (mobile: boolean) => {
      preview.classList.toggle("mobile-mode", mobile);
      await Promise.resolve(); // MutationObserver callbacks run as a microtask
    };
    return { ...made, preview, el, toggle, poster: () => made.container.querySelector<HTMLImageElement>(".moss-starter-guest__poster")! };
  }

  it("the desktop frame is the grid-inset pane; switching to mobile makes it a centred phone, and back restores it", async () => {
    const { el, toggle } = inPreview();
    const desktop = { w: el.style.width, h: el.style.height };
    expect(desktop).toEqual({ w: "1320px", h: "1040px" });
    expect(el.style.left).toBe("");

    await toggle(true);
    expect(el.style.width).toBe("392px");
    expect(el.style.height).toBe("846px");
    expect(el.style.left).toBe(`${(1400 - 392) / 2}px`);
    expect(el.style.top).toBe(`${(1100 - 846) / 2}px`);

    await toggle(false);
    expect({ w: el.style.width, h: el.style.height }).toEqual(desktop);
    expect(el.style.left).toBe("");
    expect(el.style.top).toBe("");
  });

  it("re-snaps the guest: the page is laid out 390px wide in mobile and 1600px wide on desktop", async () => {
    const { el, toggle } = inPreview();
    expect(el.style.getPropertyValue("--moss-starter-design-w")).toBe("1600px");
    await toggle(true);
    expect(el.style.getPropertyValue("--moss-starter-design-w")).toBe("390px");
    await toggle(false);
    expect(el.style.getPropertyValue("--moss-starter-design-w")).toBe("1600px");
  });

  it("shows no desktop poster in the phone: the poster element loses its src, and gets it back on desktop", async () => {
    const { toggle, poster } = inPreview();
    expect(poster().getAttribute("src")).toBe("/a.png");
    await toggle(true);
    expect(poster().hasAttribute("src")).toBe(false);
    await toggle(false);
    expect(poster().getAttribute("src")).toBe("/a.png");
  });

  it("a guest created while in mobile mode starts without a poster image", async () => {
    const { frame, toggle, poster } = inPreview();
    await toggle(true);
    frame.show(withPoster, 0); // a fresh render in mobile mode
    expect(poster().hasAttribute("src")).toBe(false);
    frame.hide();
  });

  it("an unrelated class change leaves the frame alone", async () => {
    const { el, preview } = inPreview();
    const before = el.style.cssText;
    preview.classList.add("action-panel-open");
    await Promise.resolve();
    expect(el.style.cssText).toBe(before);
  });
});
