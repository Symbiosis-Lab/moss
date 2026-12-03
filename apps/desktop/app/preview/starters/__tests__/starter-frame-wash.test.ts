/**
 * `StarterFrame` + the real wash driver and the real print cache, with only
 * the GPU side (and the native snapshot) faked: what the frame's DOM looks
 * like once a wash (or a crossfade, or any interrupted mix of the two) has
 * settled, and when the frame captures guests and washes only between exact
 * prints. The at-rest invariant is the contract:
 *
 *   exactly one guest is `active` and it is the panel's latest target; no guest
 *   carries inline `visibility:hidden`; no wash canvas is mounted.
 *
 * The randomized test drives hundreds of seeded sequences of hovers
 * (including unavailable starters), guest navigation and scrolling, wheel input,
 * document visibility flips, context loss, engine errors, slow or failing
 * snapshots and picker close/reopen against it, and additionally holds that
 * every wash started from a fresh capture of the outgoing guest, and from one of
 * the incoming guest too unless it was a one-sided leg (the incoming guest has no
 * capture yet: the old page washes out, the live one fades in).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SceneSide, WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";
import type { Leg } from "../watercolor/recordings";

interface FakeSimHandle { sim: WatercolorSim; raw: Record<string, ReturnType<typeof vi.fn>>; loseContext: () => void }
const chaos = { playThrows: 0, recordThrows: 0 };
/** The fake native snapshot: how long it takes, whether it fails, and how many ran at once. */
const snap = { ms: 0, fail: false, calls: 0, running: 0, maxRunning: 0, rects: [] as { x: number; y: number; w: number; h: number }[] };
/** Where the picker asked the sim to put its canvas (the last `rect` handed to `createPickerSim`). */
let currentRect: (() => { x: number; y: number; w: number; h: number }) | null = null;
/** Every wash that mounted its canvas: was the outgoing print a fresh capture, and was the incoming one either a fresh capture (a full wash) or missing (a one-sided leg)? */
const washes: { ok: boolean; why: string; oneSided: boolean }[] = [];
let currentSim: FakeSimHandle | null = null;
let currentCanvas: HTMLCanvasElement | null = null;

type FakeSide = SceneSide & { n: number };
function makeFakeSim(): FakeSimHandle {
  let lost: (() => void) | null = null;
  const raw = {
    dispose: vi.fn(), setTint: vi.fn(), freeSide: vi.fn(),
    sceneSide: vi.fn((print: HTMLCanvasElement, foot: HTMLCanvasElement): FakeSide => ({ print, foot, look: {}, n: 0 })),
    recordSide: vi.fn((side: FakeSide) => { if (Math.random() < chaos.recordThrows) throw new Error("recordSide failed"); side.n++; }),
    sideRecorded: vi.fn((side: FakeSide) => side.n >= 1),
    playSides: vi.fn((..._args: unknown[]) => { if (Math.random() < chaos.playThrows) throw new Error("gl exploded"); return true; }),
    bake: vi.fn((x: { print: unknown }, _ux: number, y: { print: unknown } | null) => ({ baked: true, A: null, fb: {}, print: (y ?? x).print })),
    onContextLost: vi.fn((handler: () => void) => { lost = handler; return () => { lost = null; }; }),
  };
  return { sim: raw as unknown as WatercolorSim, raw, loseContext: () => lost?.() };
}

vi.mock("../watercolor/create-sim", () => ({
  createPickerSim: vi.fn((canvas: HTMLCanvasElement, rect: () => { x: number; y: number; w: number; h: number }) => { currentCanvas = canvas; currentRect = rect; currentSim = makeFakeSim(); return currentSim.sim; }),
  pickerGround: () => "#faf8f5",
}));

/** The leg the driver composed last: the one a canvas mounting now is about to play. */
let composed: Leg | null = null;
vi.mock("../watercolor/recordings", async (importOriginal) => {
  const real = await importOriginal<typeof import("../watercolor/recordings")>();
  return {
    ...real,
    createRecordings: (...args: Parameters<typeof real.createRecordings>) => {
      const recordings = real.createRecordings(...args);
      return { ...recordings, compose: (...c: Parameters<typeof recordings.compose>) => (composed = recordings.compose(...c)) };
    },
  };
});

vi.mock("../watercolor/driver", async (importOriginal) => {
  const real = await importOriginal<typeof import("../watercolor/driver")>();
  return {
    ...real,
    createWatercolorDriver: (initial: number, deps: import("../watercolor/driver").WatercolorDriverDeps) => {
      const asked: { index: number; print: HTMLCanvasElement | null }[] = [];
      return real.createWatercolorDriver(initial, {
        ...deps,
        printFor: async (index, mayWait) => {
          const print = await deps.printFor(index, mayWait);
          if (mayWait) asked.push({ index, print });
          return print;
        },
        mountCanvas: (canvas) => {
          // The prints of the leg about to play: each must be a guest's current exact capture. A one-sided leg
          // has no incoming one.
          const played = composed ? [composed.x, composed.y].filter((side) => side !== null).map((side) => side.print as HTMLCanvasElement) : [];
          const indexOf = (c: HTMLCanvasElement) => [0, 1, 2, 3, 4].find((i) => currentFrame?.printCache.fresh(i, currentFrame.printKey()) === c);
          const state = played.map((c) => `${indexOf(c) ?? (captured.has(c) ? "stale" : "not-a-capture")}`);
          washes.push({ ok: played.length > 0 && played.every((c) => indexOf(c) !== undefined), why: `playing ${state.join(" ")}`, oneSided: composed?.y === null });
          deps.mountCanvas(canvas);
        },
      });
    },
  };
});

const captured = new Set<HTMLCanvasElement>();
const realSet = PrintCache.prototype.set;
/** The frame under test, with the two private members the audit reads. */
let currentFrame: { printCache: PrintCache; printKey(): string } | null = null;
vi.mock("@symbiosis-lab/moss-ui/ui/log", () => ({ error: vi.fn(async () => {}), warn: vi.fn(async () => {}), info: vi.fn(async () => {}), debug: vi.fn(async () => {}) }));

import { StarterFrame } from "../starter-frame";
import { PrintCache } from "../watercolor/prints";
import type { StarterRow } from "../../../shared/starters/starter-row";
import { createStarterStore, type StarterState } from "../../../shared/starters/starter-store";

const row = (id: string, available = true): StarterRow => ({ id, name: id, line: "", credit: "", available, poster_light: "/p.png", poster_dark: null });
/** Three available starters, then two unavailable ones (needing a newer moss). */
const STARTERS = [row("a"), row("b"), row("c"), row("future", false), row("later", false)];

const TIMERS: Parameters<typeof vi.useFakeTimers>[0] = {
  toFake: ["requestAnimationFrame", "cancelAnimationFrame", "performance", "Date", "setTimeout", "clearTimeout"],
};

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  document.dispatchEvent(new Event("visibilitychange"));
}

function makeFrame({ nativeSnapshot = true } = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const store = createStarterStore();
  const previewUrl = vi.fn(async (id: string) => `http://localhost:9/${id}/`);
  let rev = 0;
  const setState = (id: string, state: StarterState) => store.apply({ id, rev: ++rev, state });
  const frame = new StarterFrame({
    store,
    previewUrl,
    previewFailed: () => {},
    raise: () => container,
    clear: () => container.replaceChildren(),
    onActiveTitle: () => {},
    snapshotRect: !nativeSnapshot ? undefined : async (rect) => {
      snap.rects.push(rect);
      snap.calls++;
      snap.maxRunning = Math.max(snap.maxRunning, ++snap.running);
      await new Promise((resolve) => setTimeout(resolve, snap.ms));
      snap.running--;
      if (snap.fail) throw new Error("no native snapshot");
      return new ArrayBuffer(8);
    },
  });
  currentFrame = frame as unknown as typeof currentFrame;
  return { frame, container, previewUrl, setState };
}

/** What the guest's bridge posts: its page loaded / it scrolled or re-laid-out. */
function guestSays(container: HTMLElement, index: number, type: "moss-navigation" | "moss-iframe-scroll") {
  const iframe = container.querySelector<HTMLIFrameElement>(`[data-starter-index="${index}"] .moss-starter-guest__iframe`);
  window.dispatchEvent(new MessageEvent("message", { data: { type, title: "t" }, source: iframe?.contentWindow }));
}

const guests = (c: HTMLElement) => [...c.querySelectorAll<HTMLElement>(".moss-starter-guest")];

/** The at-rest contract; returns the first violation, or null. */
function restViolation(container: HTMLElement, panelTarget: number): string | null {
  const gs = guests(container);
  const active = gs.filter((g) => g.dataset.state === "active").map((g) => Number(g.dataset.starterIndex));
  if (active.length !== 1 || active[0] !== panelTarget) return `active guests ${JSON.stringify(active)}, panel target ${panelTarget}`;
  const hidden = gs.filter((g) => g.style.visibility === "hidden").map((g) => g.dataset.starterIndex);
  if (hidden.length) return `hidden guests ${JSON.stringify(hidden)}`;
  if (container.querySelector(".moss-starter-wash-canvas")) return "wash canvas still mounted";
  if (container.querySelector(".moss-starter-frame")?.hasAttribute("data-washing")) return "frame still marked washing (its border stays hidden)";
  if (gs.some((g) => g.style.transition)) return "inline transition left behind";
  return null;
}

/** While a leg runs the canvas draws the frame's border, so the CSS one is hidden exactly as long as the canvas is mounted. */
function washingViolation(container: HTMLElement): string | null {
  const frameEl = container.querySelector(".moss-starter-frame");
  if (!frameEl) return null;
  const canvas = !!container.querySelector(".moss-starter-wash-canvas"), washing = frameEl.hasAttribute("data-washing");
  return canvas === washing ? null : `canvas mounted ${canvas} but frame washing ${washing}`;
}

/** Both timers and the fake native layer, fresh per test. */
function useHarness() {
  beforeEach(() => {
    vi.useFakeTimers(TIMERS);
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
    vi.stubGlobal("createImageBitmap", async () => ({ width: 960, height: 880, close: () => {} }));
    chaos.playThrows = 0; chaos.recordThrows = 0; composed = null;
    Object.assign(snap, { ms: 0, fail: false, calls: 0, running: 0, maxRunning: 0, rects: [] });
    washes.length = 0; captured.clear();
    vi.spyOn(PrintCache.prototype, "set").mockImplementation(function (this: PrintCache, ...args) {
      const canvas = realSet.apply(this, args);
      captured.add(canvas);
      return canvas;
    });
    currentSim = null; currentCanvas = null; currentRect = null;
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    localStorage.clear();
    Reflect.deleteProperty(document, "visibilityState");
    vi.restoreAllMocks();
    document.body.innerHTML = "";
  });
}

/** Every guest reports its page painted, and the frame is walked through all
 *  three so each has been captured at rest; ends resting on guest 0 with a
 *  fresh print for all of them. */
async function warm(frame: StarterFrame, container: HTMLElement) {
  frame.show(STARTERS, 0);
  for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
  await vi.advanceTimersByTimeAsync(700); // poster fade, then guest 0's capture
  for (const i of [1, 2, 0]) {
    frame.switchTo(i);
    await vi.advanceTimersByTimeAsync(3000); // a crossfade (no print yet) or a wash, then the settle capture
  }
}

const fresh = (i: number) => currentFrame!.printCache.fresh(i, currentFrame!.printKey());
const stateOf = (container: HTMLElement, i: number) => container.querySelector<HTMLElement>(`[data-starter-index="${i}"]`)!.dataset.state;

describe("StarterFrame where the wash cannot run", () => {
  useHarness();

  /** A guest painted and left to rest long enough for every capture timer to have fired. */
  async function restPainted(frame: StarterFrame, container: HTMLElement) {
    frame.show(STARTERS, 0);
    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(2000);
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(2000);
  }

  it("takes no snapshot, and never creates a sim, on a platform with no native snapshot", async () => {
    const { frame, container } = makeFrame({ nativeSnapshot: false });
    await restPainted(frame, container);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(snap.calls).toBe(0);
    expect(currentSim).toBeNull();
    expect(restViolation(container, 1)).toBeNull(); // still switches, by crossfade
    frame.hide();
  });

  it("takes no snapshot once the engine proves unavailable (no WebGL2), and crossfades", async () => {
    const { createPickerSim } = await import("../watercolor/create-sim");
    vi.mocked(createPickerSim).mockReturnValueOnce(null);
    const { frame, container } = makeFrame();
    await restPainted(frame, container);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(snap.calls).toBe(0);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("does snapshot where the engine runs (the gate is not simply always shut)", async () => {
    const { frame, container } = makeFrame();
    await restPainted(frame, container);
    expect(snap.calls).toBeGreaterThan(0);
    frame.hide();
  });
});

describe("StarterFrame with the wash on", () => {
  useHarness();

  it("warming leaves every starter captured, so the next hover washes", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    expect([0, 1, 2].map((i) => fresh(i) !== null)).toEqual([true, true, true]);
    expect(restViolation(container, 0)).toBeNull();
    washes.length = 0;
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes.map((w) => w.ok)).toEqual([true]);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("plays the leg for its whole length when the stylesheet writes it in seconds, as the release build's minifier does", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    container.querySelector<HTMLElement>(".moss-starter-frame")!.style.setProperty("--moss-starter-wash-ms", ".5s");
    currentSim!.raw.playSides.mockClear();
    frame.switchTo(1);
    for (let t = 0; t < 2000 && (t < 100 || container.querySelector(".moss-starter-wash-canvas")); t += 16) await vi.advanceTimersByTimeAsync(16);
    // 500 ms of 16 ms frames; read as 0.5 ms, the leg ended after one or two
    expect(currentSim!.raw.playSides.mock.calls.length).toBeGreaterThanOrEqual(28);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("a finished wash leaves the destination active and everything else idle, applied with transitions off", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull();

    // At the flush, the new states must already be set and every transition off.
    const frameEl = container.querySelector<HTMLElement>(".moss-starter-frame")!;
    const atFlush: { states: string[]; transitions: string[] }[] = [];
    Object.defineProperty(frameEl, "offsetHeight", {
      configurable: true,
      get: () => { atFlush.push({ states: guests(container).map((g) => g.dataset.state!), transitions: guests(container).map((g) => g.style.transition) }); return 0; },
    });
    await vi.advanceTimersByTimeAsync(1500);

    expect(restViolation(container, 1)).toBeNull();
    expect(atFlush.length).toBeGreaterThan(0);
    expect(atFlush[0].states.slice(0, 3)).toEqual(["idle", "active", "idle"]);
    expect(atFlush[0].transitions.every((t) => t === "none")).toBe(true);
    frame.hide();
  });

  it("hovering an unavailable starter crossfades and the frame keeps its content", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    currentSim!.raw.playSides.mockClear();
    frame.switchTo(3);
    await vi.advanceTimersByTimeAsync(1500);
    expect(currentSim!.raw.playSides).not.toHaveBeenCalled();
    expect(currentCanvas!.isConnected).toBe(false);
    expect(restViolation(container, 3)).toBeNull();
    frame.hide();
  });

  it("an interrupted wash (hover, hover back, input) rests on the latest hover", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(700);
    frame.switchTo(2);
    await vi.advanceTimersByTimeAsync(100);
    frame.switchTo(0);
    await vi.advanceTimersByTimeAsync(100);
    currentCanvas!.dispatchEvent(new Event("wheel"));
    await vi.advanceTimersByTimeAsync(2000);
    expect(restViolation(container, 0)).toBeNull();
    frame.hide();
  });
});

describe("StarterFrame wash: the frame's border dissolves with the page", () => {
  useHarness();

  const frameOf = (container: HTMLElement) => container.querySelector<HTMLElement>(".moss-starter-frame")!;

  it("photographs the border box, border included", async () => {
    // jsdom lays nothing out: stand in for the browser's border box (the frame's own CSS size, at its 40px inset)
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const w = parseFloat(this.style.width) || 0, h = parseFloat(this.style.height) || 0;
      return { x: 40, y: 40, left: 40, top: 40, width: w, height: h, right: 40 + w, bottom: 40 + h, toJSON: () => ({}) } as DOMRect;
    });
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(700);
    expect(snap.rects.length).toBeGreaterThan(0);
    const el = frameOf(container);
    expect(snap.rects[0]).toEqual({ x: 40, y: 40, w: parseFloat(el.style.width), h: parseFloat(el.style.height) });
    frame.hide();
  });

  it("puts the canvas over the same box: out past the border by its width", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    const el = frameOf(container);
    el.style.border = "1px solid"; // style.css's rule is not loaded here
    expect(currentRect!()).toEqual({ x: -1, y: -1, w: parseFloat(el.style.width), h: parseFloat(el.style.height) });
    el.style.border = "3px solid";
    expect(currentRect!().x).toBe(-3);
    frame.hide();
  });

  /** Starts a wash from a warm frame and returns once the canvas is up. */
  async function washing() {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull();
    return { frame, container };
  }

  it("hides the CSS border for the length of a leg and puts it back at the handoff", async () => {
    const { frame, container } = await washing();
    expect(frameOf(container).hasAttribute("data-washing")).toBe(true);
    await vi.advanceTimersByTimeAsync(2000);
    expect(frameOf(container).hasAttribute("data-washing")).toBe(false);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  const exits: [string, (frame: StarterFrame, container: HTMLElement) => void | Promise<void>][] = [
    ["input on the canvas", () => { currentCanvas!.dispatchEvent(new Event("wheel")); }],
    ["a hover onto an unavailable starter", (frame) => frame.switchTo(3)],
    ["a lost context", () => currentSim!.loseContext()],
    ["the document going hidden", () => setVisibility("hidden")],
    ["the engine throwing", () => { chaos.playThrows = 1; }],
  ];
  for (const [name, exit] of exits) {
    it(`restores the border when the run ends by ${name}`, async () => {
      const { frame, container } = await washing();
      expect(frameOf(container).hasAttribute("data-washing")).toBe(true);
      await exit(frame, container);
      await vi.advanceTimersByTimeAsync(2000);
      expect(frameOf(container).hasAttribute("data-washing")).toBe(false);
      expect(container.querySelector(".moss-starter-wash-canvas")).toBeNull();
      frame.hide();
    });
  }
});

describe("StarterFrame captures guests at rest and washes only between exact prints", () => {
  useHarness();

  it("crossfades, never washes, while no guest has a capture: a poster is not a print", async () => {
    snap.fail = true; // the native snapshot is unavailable
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
    await vi.advanceTimersByTimeAsync(1000);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes).toEqual([]);
    expect(currentSim === null || currentSim.raw.playSides.mock.calls.length === 0).toBe(true);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("captures when the guest first paints, when it navigates, after a scroll goes idle, and when a switch settles", async () => {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(700);
    expect(snap.calls).toBe(1); // painted, poster gone

    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(100);
    expect(snap.calls).toBe(2); // navigated

    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(150);
    expect(snap.calls).toBe(2); // still scrolling
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(150);
    expect(snap.calls).toBe(2); // the second scroll restarted the idle timer
    await vi.advanceTimersByTimeAsync(100);
    expect(snap.calls).toBe(3); // idle: one capture for the whole scroll

    guestSays(container, 1, "moss-navigation");
    await vi.advanceTimersByTimeAsync(700);
    expect(snap.calls).toBe(3); // a guest that is not on screen is never captured
    frame.switchTo(1); // no print for guest 1 yet: crossfades, then settles
    await vi.advanceTimersByTimeAsync(300);
    expect(snap.calls).toBe(3); // not while the crossfade is running
    await vi.advanceTimersByTimeAsync(700);
    expect(snap.calls).toBe(4);
    expect(fresh(1)).not.toBeNull();
    frame.hide();
  });

  it("never has more than one capture in flight, however many triggers arrive", async () => {
    snap.ms = 300;
    const { frame, container } = makeFrame();
    await warm(frame, container);
    snap.maxRunning = 0;
    for (let i = 0; i < 6; i++) {
      guestSays(container, 0, i % 2 ? "moss-navigation" : "moss-iframe-scroll");
      await vi.advanceTimersByTimeAsync(120);
    }
    await vi.advanceTimersByTimeAsync(3000);
    expect(snap.maxRunning).toBe(1);
    expect(fresh(0)).not.toBeNull();
    frame.hide();
  });

  it("a scroll after a capture makes the print stale, so a hover straight after it crossfades", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    washes.length = 0;
    guestSays(container, 0, "moss-iframe-scroll");
    expect(fresh(0)).toBeNull();
    frame.switchTo(1); // before the scroll-idle capture could have started
    await vi.advanceTimersByTimeAsync(0);
    expect(stateOf(container, 1)).toBe("active"); // the crossfade took the switch at once
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes).toEqual([]);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("a stale mark is cleared only by a capture that started after the change", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    snap.ms = 300;
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(200); // idle: the capture starts
    expect(snap.running).toBe(1);
    await vi.advanceTimersByTimeAsync(50);
    guestSays(container, 0, "moss-iframe-scroll"); // scrolls again while it is in flight
    await vi.advanceTimersByTimeAsync(250); // the first capture lands, started before the change
    expect(fresh(0)).toBeNull();
    await vi.advanceTimersByTimeAsync(1000); // the follow-up capture started after it
    expect(fresh(0)).not.toBeNull();
    frame.hide();
  });

  it("a hover during a capture waits for it, then washes", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    washes.length = 0;
    snap.ms = 300;
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(250); // capture in flight, started after the change
    expect(snap.running).toBe(1);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(100);
    expect(container.querySelector(".moss-starter-wash-canvas")).toBeNull(); // still waiting
    expect(stateOf(container, 1)).toBe("idle"); // and not crossfading either
    await vi.advanceTimersByTimeAsync(700);
    expect(washes.map((w) => w.ok)).toEqual([true]);
    await vi.advanceTimersByTimeAsync(3000);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("gives up waiting after 400 ms and crossfades", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    washes.length = 0;
    snap.ms = 3000;
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(250);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(stateOf(container, 1)).toBe("idle");
    await vi.advanceTimersByTimeAsync(200);
    expect(stateOf(container, 1)).toBe("active");
    await vi.advanceTimersByTimeAsync(6000);
    expect(washes).toEqual([]);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("drops a capture that straddled a view change instead of storing a photograph of the transition", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    snap.ms = 300;
    guestSays(container, 0, "moss-iframe-scroll");
    await vi.advanceTimersByTimeAsync(250);
    const before = captured.size;
    frame.switchTo(3); // an unavailable starter: the crossfade starts under the in-flight snapshot
    await vi.advanceTimersByTimeAsync(300);
    expect(captured.size).toBe(before);
    expect(fresh(0)).toBeNull();
    frame.hide();
  });
});

describe("StarterFrame: which leg a switch gets", () => {
  useHarness();

  /** Only guest 0 painted and captured, so its print is exact and nobody else's exists yet: a first visit. */
  async function firstVisit() {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(700);
    expect(fresh(0)).not.toBeNull();
    expect(fresh(1)).toBeNull();
    return { frame, container };
  }
  /** Each frame drawn: the leg's incoming side, its position and whether it ends on nothing. */
  const shows = () => currentSim!.raw.playSides.mock.calls.map((c) => ({ y: c[2], p: c[5] as number, toNothing: (c[6] as { toNothing?: boolean } | undefined)?.toNothing }));
  const frameEl = (container: HTMLElement) => container.querySelector<HTMLElement>(".moss-starter-frame")!;
  const hiddenGuests = (container: HTMLElement) => guests(container).filter((g) => g.style.visibility === "hidden").map((g) => Number(g.dataset.starterIndex));

  it("both prints exact: the full wash, a leg with an incoming side and no fade-in of the live page", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    currentSim!.raw.playSides.mockClear();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(600);
    expect(shows().length).toBeGreaterThan(0);
    expect(shows().every((f) => f.y !== null && f.toNothing === false)).toBe(true);
    expect(frameEl(container).style.getPropertyValue("--moss-starter-fade-in-ms")).toBe("");
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("only the outgoing print exact: a one-sided leg whose live page fades in, and the frame is at rest within 500 ms", async () => {
    const { frame, container } = await firstVisit();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(100); // the leg's start waits for no capture of guest 1
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull();
    expect(shows().every((f) => f.y === null && f.toNothing === true)).toBe(true);
    expect(stateOf(container, 1)).toBe("idle"); // the live page is not shown while the canvas still has pigment
    expect(hiddenGuests(container)).toEqual([0]);
    const frameNode = frameEl(container);
    const atFlush: { states: string[]; transitions: string[] }[] = [];
    Object.defineProperty(frameNode, "offsetHeight", {
      configurable: true,
      get: () => { atFlush.push({ states: guests(container).map((g) => g.dataset.state!), transitions: guests(container).map((g) => g.style.transition) }); return 0; },
    });
    const started = Date.now();
    // the fade starts once the canvas is clear, with the rest of the leg as its length
    while (stateOf(container, 1) !== "active" && Date.now() - started < 1000) await vi.advanceTimersByTimeAsync(16);
    expect(shows().at(-1)!.p).toBe(0.5);
    expect(frameEl(container).style.getPropertyValue("--moss-starter-fade-in-ms")).toBe("200ms");
    // before the fade began every guest was at opacity 0 (all idle, transitions off for that flush), so it starts from the grid
    expect(atFlush[0]).toEqual({ states: guests(container).map(() => "idle"), transitions: guests(container).map(() => "none") });
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull(); // still up, clear, drawing the border's absence
    expect(frameEl(container).hasAttribute("data-washing")).toBe(true);
    await vi.advanceTimersByTimeAsync(500 - (Date.now() - started) - 100 + 40);
    expect(restViolation(container, 1)).toBeNull();
    expect(frameEl(container).style.getPropertyValue("--moss-starter-fade-in-ms")).toBe("");
    frame.hide();
  });

  it("never shows half live and half print: the page fades in only once the canvas has drawn its clear frame, and the outgoing page stays out of sight", async () => {
    const { frame, container } = await firstVisit();
    frame.switchTo(1);
    for (let t = 0; t < 520; t += 16) {
      await vi.advanceTimersByTimeAsync(16);
      const lastP = shows().at(-1)?.p;
      if (stateOf(container, 1) === "active" && container.querySelector(".moss-starter-wash-canvas")) expect(lastP, `at ${t}ms`).toBe(0.5);
      if (t >= 48 && lastP !== undefined && lastP > 0 && container.querySelector(".moss-starter-wash-canvas")) expect(hiddenGuests(container), `at ${t}ms`).toEqual([0]);
    }
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("the crossfade fallback settles after 400 ms of fade, not 600", async () => {
    const { frame, container } = makeFrame();
    await warm(frame, container);
    guestSays(container, 0, "moss-iframe-scroll"); // guest 0's print goes stale: the hover crossfades
    snap.calls = 0;
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(440); // fade 400 + paint 50 would settle at 450
    expect(snap.calls).toBe(0);
    await vi.advanceTimersByTimeAsync(130); // the capture of guest 1 follows
    expect(snap.calls).toBe(1);
    frame.hide();
  });

  it("neither print exact (or the incoming one alone): the crossfade", async () => {
    snap.fail = true;
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
    await vi.advanceTimersByTimeAsync(1000);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(currentSim === null || currentSim.raw.playSides.mock.calls.length === 0).toBe(true);
    expect(stateOf(container, 1)).toBe("active");
    frame.hide();
  });

  it("a hover onto a third page during the wash-out fades that one in; the first is never shown", async () => {
    const { frame, container } = await firstVisit();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(100);
    frame.switchTo(2);
    const seen = new Set<string>();
    for (let t = 0; t < 700; t += 16) {
      await vi.advanceTimersByTimeAsync(16);
      seen.add(`${stateOf(container, 1)}`);
    }
    expect([...seen]).toEqual(["idle"]);
    expect(restViolation(container, 2)).toBeNull();
    frame.hide();
  });

  it("a hover back onto the page being washed out brings it back, visible", async () => {
    const { frame, container } = await firstVisit();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(100);
    frame.switchTo(0);
    await vi.advanceTimersByTimeAsync(0);
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull();
    await vi.advanceTimersByTimeAsync(700);
    expect(restViolation(container, 0)).toBeNull();
    frame.hide();
  });

  it("a hover while the page is fading in crossfades from it to the new target", async () => {
    const { frame, container } = await firstVisit();
    frame.switchTo(1);
    while (stateOf(container, 1) !== "active") await vi.advanceTimersByTimeAsync(16);
    frame.switchTo(2);
    expect(container.querySelector(".moss-starter-wash-canvas")).toBeNull();
    expect(stateOf(container, 2)).toBe("active");
    expect(stateOf(container, 1)).toBe("leaving"); // holds its partial opacity under the incoming one
    await vi.advanceTimersByTimeAsync(3000);
    expect(restViolation(container, 2)).toBeNull();
    frame.hide();
  });
});

/** mulberry32: small, fixed-seed PRNG so a failing sequence replays exactly. */
function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const RANDOM_SEED = 20261002;
export const RANDOM_SEQUENCES = 300;

/** A guest iframe without a page, since jsdom builds a whole window for every attached `<iframe>`. The frame
 *  only needs each guest's `contentWindow` to be its own. */
function useBareGuestFrames() {
  beforeEach(() => {
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string, options?: ElementCreationOptions) => {
      if (tag !== "iframe") return create(tag, options);
      const el = create("moss-test-iframe");
      Object.defineProperty(el, "contentWindow", { value: { postMessage() {} } });
      return el;
    });
  });
}

describe("StarterFrame wash: randomized sequences", () => {
  useHarness();
  useBareGuestFrames();

  it(`rests on the latest target with membership restored (seed ${RANDOM_SEED}, ${RANDOM_SEQUENCES} sequences)`, async () => {
    const random = rng(RANDOM_SEED);
    const pick = (n: number) => Math.floor(random() * n);
    // The sim's own randomness (throws) must replay too.
    vi.spyOn(Math, "random").mockImplementation(random);

    let totalWashes = 0, oneSidedWashes = 0;
    for (let seq = 0; seq < RANDOM_SEQUENCES; seq++) {
      chaos.playThrows = random() < 0.3 ? 0.05 : 0;
      chaos.recordThrows = random() < 0.2 ? 0.1 : 0;
      snap.ms = [0, 0, 50, 200, 500][pick(5)];
      snap.fail = random() < 0.1;
      currentSim = null; currentCanvas = null;
      washes.length = 0;
      setVisibility("visible");

      document.body.innerHTML = "";
      const { frame, container } = makeFrame();
      let target = pick(STARTERS.length);
      const painted = new Set<number>();
      const paint = (i: number) => { painted.add(i); guestSays(container, i, "moss-navigation"); };
      const log: string[] = [];
      if (random() < 0.6) {
        // Most sequences start warm (every starter captured), or washes would be too rare to test.
        await warm(frame, container);
        target = 0;
        for (const i of [0, 1, 2]) painted.add(i);
        log.push("warm");
      } else {
        frame.show(STARTERS, target);
        log.push(`show ${target}`);
        if (random() < 0.85) for (const i of [0, 1, 2]) paint(i);
      }
      const settleAndCheck = async (why: string) => {
        setVisibility("visible"); // a hidden document is a state the run must survive, not one the test can wait out
        await vi.advanceTimersByTimeAsync(6000);
        const bad = restViolation(container, target);
        expect(bad, `seed ${RANDOM_SEED} sequence ${seq} after ${why}: ${bad}\n${log.join(" | ")}`).toBeNull();
        // Quiet for six seconds: a painted guest on screen has been captured again.
        if (!snap.fail && painted.has(target)) {
          expect(fresh(target), `seed ${RANDOM_SEED} sequence ${seq}: guest ${target} on screen but not freshly captured\n${log.join(" | ")}`).not.toBeNull();
        }
      };

      const ops = 5 + pick(20);
      for (let n = 0; n < ops; n++) {
        const roll = random();
        if (roll < 0.35) {
          target = pick(STARTERS.length);
          log.push(`hover ${target}`);
          frame.switchTo(target);
        } else if (roll < 0.45) {
          const i = pick(3);
          log.push(`navigate ${i}`);
          paint(i);
        } else if (roll < 0.58) {
          const i = random() < 0.7 ? target : pick(3);
          log.push(`scroll ${i}`);
          guestSays(container, i, "moss-iframe-scroll");
        } else if (roll < 0.65) {
          log.push("wheel");
          (currentCanvas as HTMLCanvasElement | null)?.dispatchEvent(new Event("wheel"));
        } else if (roll < 0.72) {
          const state = random() < 0.5 ? "hidden" : "visible";
          log.push(`visibility ${state}`);
          setVisibility(state);
        } else if (roll < 0.77) {
          log.push("context lost");
          (currentSim as FakeSimHandle | null)?.loseContext();
        } else if (roll < 0.82) {
          log.push("close+reopen");
          frame.hide();
          painted.clear();
          target = pick(STARTERS.length);
          frame.show(STARTERS, target);
        } else if (roll < 0.87) {
          await settleAndCheck(log.join(" | "));
          log.push("(settled)");
        }
        await vi.advanceTimersByTimeAsync([0, 0, 16, 50, 300, 900][pick(6)]);
        const mismatch = washingViolation(container);
        expect(mismatch, `seed ${RANDOM_SEED} sequence ${seq}: ${mismatch}\n${log.join(" | ")}`).toBeNull();
      }
      await settleAndCheck("final settle");
      const unexact = washes.filter((w) => !w.ok);
      expect(unexact, `seed ${RANDOM_SEED} sequence ${seq}: wash started without a fresh outgoing capture: ${unexact.map((w) => w.why).join("; ")}\n${log.join(" | ")}`).toEqual([]);
      totalWashes += washes.length;
      oneSidedWashes += washes.filter((w) => w.oneSided).length;
      frame.hide();
    }
    // The invariant above is vacuous if nothing ever washes.
    expect(totalWashes).toBeGreaterThan(50);
    expect(oneSidedWashes).toBeGreaterThan(10);
  }, 120_000);
});

describe("StarterFrame with posters as prints", () => {
  useHarness();

  /** jsdom never loads an image: say the posters have, at the bundled size. */
  beforeEach(() => {
    vi.spyOn(HTMLImageElement.prototype, "complete", "get").mockReturnValue(true);
    vi.spyOn(HTMLImageElement.prototype, "naturalWidth", "get").mockReturnValue(1600);
    vi.spyOn(HTMLImageElement.prototype, "naturalHeight", "get").mockReturnValue(1000);
  });

  it("washes between two starters that are still their posters, each poster being the print", async () => {
    const { frame } = makeFrame();
    frame.show(STARTERS, 0);
    await vi.advanceTimersByTimeAsync(700);
    expect([0, 1, 2].map((i) => fresh(i) !== null)).toEqual([true, true, true]);
    expect(snap.calls).toBe(0); // nothing was photographed: these are the posters
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes.map((w) => w.ok && !w.oneSided)).toEqual([true]);
    frame.hide();
  });

  it("a poster is the print only in the theme it was drawn for: a dark frame with only a light poster crossfades", async () => {
    const { frame, container } = makeFrame();
    frame.setTheme(true); // STARTERS ship `poster_light` only
    frame.show(STARTERS, 0);
    await vi.advanceTimersByTimeAsync(700);
    expect(fresh(0)).toBeNull();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes).toEqual([]);
    expect(restViolation(container, 1)).toBeNull();
    frame.hide();
  });

  it("once its layer is gone, a poster is no print for a page it does not reach the bottom of (a frame taller than 1.6:1)", async () => {
    snap.fail = true; // and no photograph to replace it
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    guestSays(container, 0, "moss-navigation");
    await vi.advanceTimersByTimeAsync(700); // poster 0 has faded and gone
    expect(fresh(0)).toBeNull();
    expect(fresh(1)).not.toBeNull(); // poster 1 is still the visible layer: whatever the frame's shape, it is what is on screen
    frame.switchTo(1); // out of a page with no print: crossfade
    await vi.advanceTimersByTimeAsync(3000);
    expect(washes).toEqual([]);
    frame.hide();
  });

  describe("a neighbour that went live in the background, its poster layer gone", () => {
    /** A frame wide enough for the poster to reach its bottom (a 1700x900 pane: frame 1620x820, 1.97:1). */
    function wideFrame(host?: HTMLElement) {
      const made = makeFrame();
      if (host) host.appendChild(made.container);
      Object.defineProperty(made.container, "clientWidth", { value: 1700, configurable: true });
      Object.defineProperty(made.container, "clientHeight", { value: 900, configurable: true });
      return made;
    }

    it("is still printed by its poster while it has not left that page, so the first visit is a full wash", async () => {
      snap.fail = true; // no photograph of anything: every print is a poster
      const { frame, container } = wideFrame();
      frame.show(STARTERS, 0);
      for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
      await vi.advanceTimersByTimeAsync(700);
      for (const i of [0, 1, 2]) expect(container.querySelector(`[data-starter-index="${i}"] .moss-starter-guest__poster`)).toBeNull(); // every layer is gone
      frame.switchTo(1);
      await vi.advanceTimersByTimeAsync(3000);
      expect(washes.map((w) => w.ok && !w.oneSided)).toEqual([true]);
      frame.hide();
    });

    it("is not, once it navigated again or scrolled: that is not the page the poster shows", async () => {
      snap.fail = true;
      const { frame, container } = wideFrame();
      frame.show(STARTERS, 0);
      for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
      await vi.advanceTimersByTimeAsync(700);
      guestSays(container, 1, "moss-navigation"); // a link followed inside guest 1
      expect(fresh(1)).toBeNull();
      frame.switchTo(1);
      await vi.advanceTimersByTimeAsync(3000);
      expect(washes.every((w) => !w.ok || w.oneSided)).toBe(true);
      expect(washes.some((w) => w.ok && !w.oneSided)).toBe(false);
      frame.hide();
    });

    /** A phone-mode host, the pane wide enough that the phone is a 390x844 box centred in it. */
    function mobileFrame() {
      snap.fail = false;
      // jsdom lays nothing out: the frame's border box is its inline box
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        const w = parseFloat(this.style.width) || 0, h = parseFloat(this.style.height) || 0;
        const x = parseFloat(this.style.left) || 0, y = parseFloat(this.style.top) || 0;
        return { x, y, left: x, top: y, width: w, height: h, right: x + w, bottom: y + h, toJSON: () => ({}) } as DOMRect;
      });
      const host = document.createElement("div");
      host.className = "moss-preview-container mobile-mode";
      document.body.appendChild(host);
      return { host, ...wideFrame(host) };
    }

    it("mobile mode takes the native photographs and washes between two phone-sized pages", async () => {
      const { frame, container } = mobileFrame();
      frame.show(STARTERS, 0);
      expect(snap.calls).toBe(0); // the plain surface is still up: nothing to photograph yet
      for (const i of [0, 1, 2]) guestSays(container, i, "moss-navigation");
      await vi.advanceTimersByTimeAsync(700);
      expect(fresh(0)).not.toBeNull();
      await warm(frame, container);
      expect(fresh(1)).not.toBeNull();
      washes.length = 0;
      frame.switchTo(1);
      await vi.advanceTimersByTimeAsync(3000);
      expect(washes.map((w) => w.ok && !w.oneSided)).toEqual([true]);
      expect(restViolation(container, 1)).toBeNull();
      frame.hide();
    });

    it("mobile photographs the phone's own box, not the pane", async () => {
      const { frame, container } = mobileFrame();
      frame.show(STARTERS, 0);
      guestSays(container, 0, "moss-navigation");
      await vi.advanceTimersByTimeAsync(700);
      const el = container.querySelector<HTMLElement>(".moss-starter-frame")!;
      const box = { x: parseFloat(el.style.left), y: parseFloat(el.style.top), w: parseFloat(el.style.width), h: parseFloat(el.style.height) };
      expect(box.w).toBeLessThan(1700 / 2);
      expect(box.x).toBe(Math.round((1700 - box.w) / 2)); // centred by placeFrame
      expect(snap.rects.length).toBeGreaterThan(0);
      for (const r of snap.rects) expect(r).toEqual(box);
      frame.hide();
    });

    it("toggling desktop to mobile never reuses a desktop print, and takes new ones at the phone's size", async () => {
      const { frame, container, host } = mobileFrame();
      host.classList.remove("mobile-mode"); // start on desktop
      await warm(frame, container);
      expect(fresh(0)).not.toBeNull();
      const desktopPrint = fresh(0);
      host.classList.add("mobile-mode");
      await vi.advanceTimersByTimeAsync(0); // the class mutation lands; no capture has run yet
      expect(fresh(0)).toBeNull();
      expect(fresh(1)).toBeNull();
      await vi.advanceTimersByTimeAsync(3000);
      const phonePrint = fresh(0);
      expect(phonePrint).not.toBeNull();
      expect(phonePrint).not.toBe(desktopPrint);
      expect(phonePrint!.width).toBe(parseFloat(container.querySelector<HTMLElement>(".moss-starter-frame")!.style.width));
      frame.hide();
    });

    it("a mobile guest that has no print (its page never spoke, the snapshot failing) crossfades, with nothing left behind", async () => {
      const { frame, container } = mobileFrame();
      snap.fail = true;
      frame.show(STARTERS, 0);
      await vi.advanceTimersByTimeAsync(700);
      expect(fresh(0)).toBeNull();
      expect(fresh(1)).toBeNull();
      frame.switchTo(1);
      await vi.advanceTimersByTimeAsync(3000);
      expect(washes.every((w) => !w.ok || w.oneSided)).toBe(true);
      expect(restViolation(container, 1)).toBeNull();
      frame.hide();
    });

    it("is not, in mobile mode: the page is 390px wide and no poster shows it", async () => {
      snap.fail = true;
      const host = document.createElement("div");
      host.className = "moss-preview-container mobile-mode";
      document.body.appendChild(host);
      const { frame, container } = wideFrame(host);
      frame.show(STARTERS, 0);
      await vi.advanceTimersByTimeAsync(700);
      expect(fresh(0)).toBeNull();
      expect(fresh(1)).toBeNull();
      frame.switchTo(1);
      await vi.advanceTimersByTimeAsync(3000);
      expect(washes).toEqual([]);
      expect(restViolation(container, 1)).toBeNull();
      frame.hide();
    });
  });

  it("a starter turning ready mid-leg leaves the leg's prints alone and loads its page after the handoff", async () => {
    const { frame, container, previewUrl, setState } = makeFrame();
    frame.show(STARTERS, 0);
    await vi.advanceTimersByTimeAsync(700);
    const before = [fresh(0), fresh(1)];
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(container.querySelector(".moss-starter-wash-canvas")).not.toBeNull(); // a leg is running

    setState("a", { kind: "ready" }); // the outgoing guest's starter
    setState("b", { kind: "ready" }); // and the incoming one's
    await vi.advanceTimersByTimeAsync(0);
    expect(previewUrl).not.toHaveBeenCalled();
    expect([fresh(0), fresh(1)]).toEqual(before); // the same print objects the leg was slotted with

    await vi.advanceTimersByTimeAsync(3000); // the leg finishes and hands off
    expect(restViolation(container, 1)).toBeNull();
    expect(previewUrl).toHaveBeenCalledWith("a");
    expect(previewUrl).toHaveBeenCalledWith("b");
    frame.hide();
  });
});
