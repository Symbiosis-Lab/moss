/**
 * Frame-level tests for the leg driver — `createSim` is mocked (jsdom has no
 * WebGL2). These exercise the DOM-facing
 * seams: fallback selection, the full leg -> handoff run, membership
 * ordering, input-wins, retarget continuity, and pre-recording.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_PRESET, type BakedSide, type SceneSide, type WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";
import { legAt } from "@symbiosis-lab/moss-watercolor/model";
import { PICKER_BOUNDS } from "../picker-bounds";
import * as platformLog from "@symbiosis-lab/moss-ui/ui/log";
import { createWatercolorDriver, type WatercolorDriverDeps } from "../driver";

type FakeSide = SceneSide & { n: number };
type Side = SceneSide | BakedSide;

function fakeSim(recordFrames = 1) {
  let lost: (() => void) | null = null;
  const sim = {
    dispose: vi.fn(),
    setTint: vi.fn(),
    sceneSide: vi.fn((print: HTMLCanvasElement, foot: HTMLCanvasElement): FakeSide => ({ print, foot, look: {}, n: 0 })),
    // each recordSide call is one frame's budget; a print needs `recordFrames` of them
    recordSide: vi.fn((side: FakeSide) => { side.n++; }),
    sideRecorded: vi.fn((side: FakeSide) => side.n >= recordFrames),
    playSides: vi.fn((_x: Side, _ux: number, _y: SceneSide | null, _uy: number, _k: number, _p: number, _options?: { toNothing?: boolean }) => true),
    bake: vi.fn((x: Side, _ux: number, y: SceneSide | null, _uy: number, _k: number, _p: number): BakedSide => ({ baked: true, A: null, fb: {} as WebGLFramebuffer, print: (y ?? x).print }) as BakedSide),
    freeSide: vi.fn(),
    onContextLost: vi.fn((handler: () => void) => { lost = handler; return () => { lost = null; }; }),
  };
  return { sim: sim as unknown as WatercolorSim, raw: sim, loseContext: () => lost?.() };
}

type Raw = ReturnType<typeof fakeSim>["raw"];
/** Every frame the driver drew, as it handed it to `playSides`. */
const frames = (raw: Raw) => raw.playSides.mock.calls.map(([x, ux, y, uy, k, p, options]) => ({ x, ux, y, uy, k, p, toNothing: options?.toNothing }));
const drawnPs = (raw: Raw) => frames(raw).map((f) => f.p);

function makeDeps(overrides: Partial<WatercolorDriverDeps> = {}, recordFrames = 1) {
  const canvas = document.createElement("canvas");
  const fake = fakeSim(recordFrames);
  // one stable print per index, so a recording keyed by canvas identity is reusable
  const prints = new Map<number, HTMLCanvasElement>();
  const printOf = (i: number) => {
    let c = prints.get(i);
    if (!c) { c = document.createElement("canvas"); c.dataset.index = String(i); prints.set(i, c); }
    return c;
  };
  const hiddenNow = new Set<number>();
  const deps: WatercolorDriverDeps = {
    createCanvas: vi.fn(() => canvas),
    mountCanvas: vi.fn(),
    removeCanvas: vi.fn(),
    rect: () => ({ x: 0, y: 0, w: 800, h: 600 }),
    legMs: () => 1000,
    reducedMotion: () => false,
    printFor: vi.fn(async (i: number) => printOf(i)),
    recordable: vi.fn(() => [0, 1, 2]),
    washable: () => true,
    setGuestVisible: vi.fn((i: number, v: boolean) => { if (v) hiddenNow.delete(i); else hiddenNow.add(i); }),
    fallbackSwitchTo: vi.fn(),
    settleTo: vi.fn(),
    fadeIn: vi.fn(),
    createSim: vi.fn(() => fake.sim),
    ground: () => "#1a1816",
    ...overrides,
  };
  return { deps, canvas, ...fake, printOf, prints, hiddenNow };
}

const FAKE_TIMER_APIS: Parameters<typeof vi.useFakeTimers>[0] = {
  toFake: ["requestAnimationFrame", "cancelAnimationFrame", "performance", "Date", "setTimeout", "clearTimeout"],
};

describe("watercolor driver: fallback selection", () => {
  it("falls back to the crossfade when the sim is unavailable (null), never touching the live frame", () => {
    const { deps } = makeDeps({ createSim: vi.fn(() => null) });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    // The canvas is created (off-DOM) to probe the sim, but since the probe
    // failed it must never be mounted — and therefore never needs removing.
    expect(deps.mountCanvas).not.toHaveBeenCalled();
    expect(deps.removeCanvas).not.toHaveBeenCalled();
  });

  it("falls back without ever probing the sim under prefers-reduced-motion", () => {
    const { deps } = makeDeps({ reducedMotion: () => true });
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    driver.switchTo(1);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(deps.createCanvas).not.toHaveBeenCalled();
  });

  it("says it is available until the sim proves it cannot run, then not, so the frame stops taking captures", () => {
    const { deps } = makeDeps({ createSim: vi.fn(() => null) });
    const driver = createWatercolorDriver(0, deps);
    expect(driver.available()).toBe(true); // no verdict yet
    driver.prepare();
    expect(driver.available()).toBe(false);
  });

  it("is available with a working sim, unless reduced motion is asked for or the driver is disposed", () => {
    let reduced = false;
    const { deps } = makeDeps({ reducedMotion: () => reduced });
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    expect(driver.available()).toBe(true);
    reduced = true;
    expect(driver.available()).toBe(false);
    reduced = false;
    driver.dispose();
    expect(driver.available()).toBe(false);
  });

  it("falls back when no canvas container is available yet", () => {
    const { deps } = makeDeps({ createCanvas: vi.fn(() => null) });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(deps.createSim).not.toHaveBeenCalled();
  });

  it("falls back, keeping the sim, when the outgoing print is unavailable (an incoming one alone is no start)", async () => {
    vi.useFakeTimers(FAKE_TIMER_APIS);
    try {
      const { deps, raw } = makeDeps({ printFor: vi.fn(async (i: number) => (i === 0 ? null : document.createElement("canvas"))) });
      const driver = createWatercolorDriver(0, deps);
      driver.switchTo(1);
      await vi.advanceTimersByTimeAsync(0);
      expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
      expect(raw.dispose).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("watercolor driver: a full leg run", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  it("reaches handoff and shows the destination guest, hides the origin guest first", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);

    expect(deps.setGuestVisible).toHaveBeenCalledWith(0, false);
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    expect(hiddenNow.size).toBe(0);
    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();

    const calls = (deps.setGuestVisible as ReturnType<typeof vi.fn>).mock.calls;
    const hideAt = calls.findIndex(([i, v]) => i === 0 && v === false);
    const showAt = calls.findIndex(([i, v]) => i === 0 && v === true);
    expect(hideAt).toBeGreaterThanOrEqual(0);
    expect(showAt).toBeGreaterThan(hideAt);
  });

  it("never shows the destination guest before the leg reaches handoff", async () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(200);
    expect(deps.settleTo).not.toHaveBeenCalled();
  });

  it("plays the composed leg through the package: p rises from 0 to 1 over the leg, eased", async () => {
    const { deps, raw, printOf } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);

    expect(frames(raw).every((f) => f.x.print === printOf(0) && f.y?.print === printOf(1))).toBe(true);
    const ps = drawnPs(raw);
    expect(ps[0]).toBeCloseTo(0, 1);
    expect(ps.at(-1)).toBe(1);
    for (let i = 1; i < ps.length; i++) expect(ps[i]).toBeGreaterThanOrEqual(ps[i - 1]);
    // ease-in-out, not linear: a quarter of the way in has barely started
    const quarter = ps[Math.floor(ps.length / 4)];
    expect(quarter).toBeLessThan(0.2);
  });

  it("draws every frame with the picker's own phase bounds, the ones its sim was created with", async () => {
    const { deps, raw } = makeDeps();
    createWatercolorDriver(0, deps).switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);
    expect(frames(raw).length).toBeGreaterThan(10);
    for (const f of frames(raw)) expect({ ux: f.ux, uy: f.uy, k: f.k }).toEqual(legAt(f.p, PICKER_BOUNDS));
  });

  it("mounts the canvas at the first drawn frame, not before the prints resolve", async () => {
    let resolveFrom!: (c: HTMLCanvasElement) => void;
    let fromPrint: HTMLCanvasElement | null = null;
    const toPrint = document.createElement("canvas");
    const { deps } = makeDeps({
      // the first ask for guest 0 is the one still loading; asking again (the re-check) finds the print it resolved to
      printFor: vi.fn((i: number, mayWait: boolean) => (i === 0 ? (mayWait ? new Promise<HTMLCanvasElement>((r) => { resolveFrom = (c) => r((fromPrint = c)); }) : Promise.resolve(fromPrint)) : Promise.resolve(toPrint))),
    });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(100);
    // a native snapshot of A must not photograph the wash canvas
    expect(deps.mountCanvas).not.toHaveBeenCalled();
    resolveFrom(document.createElement("canvas"));
    await vi.advanceTimersByTimeAsync(50);
    expect(deps.mountCanvas).toHaveBeenCalledTimes(1);
  });

  it("every leg asks for both exact prints and may wait for a capture in flight; the idle pass never waits", async () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100);
    expect(deps.printFor).toHaveBeenCalledWith(0, true);
    expect(deps.printFor).toHaveBeenCalledWith(1, true);

    (deps.printFor as ReturnType<typeof vi.fn>).mockClear();
    driver.switchTo(2); // a retarget leg needs its own exact pair too
    await vi.advanceTimersByTimeAsync(0);
    const calls = (deps.printFor as ReturnType<typeof vi.fn>).mock.calls;
    expect(calls.length).toBeGreaterThan(0);
    expect(calls.filter(([, mayWait]) => mayWait === true).map(([i]) => i).sort()).toEqual([0, 2]); // the retarget leg's two prints; each one's first ask may wait; the re-check never does
  });

  it("the idle pre-recording pass never waits for a capture", async () => {
    const { deps } = makeDeps();
    createWatercolorDriver(0, deps).prepare();
    await vi.advanceTimersByTimeAsync(100);
    const calls = (deps.printFor as ReturnType<typeof vi.fn>).mock.calls;
    expect(calls.length).toBeGreaterThan(0);
    expect(calls.every(([, mayWait]) => mayWait === false)).toBe(true);
  });

  it("two runs in a row reuse one sim and one canvas, and both reach their destination", async () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);

    expect(deps.createCanvas).toHaveBeenCalledTimes(1);
    expect(deps.createSim).toHaveBeenCalledTimes(1);
    expect(deps.mountCanvas).toHaveBeenCalledTimes(2);
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
    expect(deps.settleTo).toHaveBeenCalledWith(2);
  });
});

describe("watercolor driver: a leg keeps its length however its frames come", () => {
  // Animation frames are delivered by hand, each with the timestamp a browser would give it.
  let queued = new Map<number, FrameRequestCallback>();
  let handle = 0;
  beforeEach(() => {
    queued = new Map();
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { queued.set(++handle, cb); return handle; });
    vi.stubGlobal("cancelAnimationFrame", (h: number) => { queued.delete(h); });
  });
  afterEach(() => vi.unstubAllGlobals());

  /** Starts a 500 ms leg and runs frames at `gaps` ms apart (the first gap: from the prints resolving to the first frame)
   *  until it hands off; returns the position every frame drew. */
  async function play(gaps: (i: number) => number): Promise<number[]> {
    const { deps, raw } = makeDeps({ legMs: () => 500 });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await new Promise((done) => setTimeout(done, 0)); // the prints resolve, the first frame is requested
    let t = performance.now();
    for (let i = 0; i < 400 && !(deps.settleTo as ReturnType<typeof vi.fn>).mock.calls.length; i++) {
      t += gaps(i);
      const due = [...queued.values()];
      queued.clear();
      for (const cb of due) cb(t);
    }
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    return drawnPs(raw);
  }
  const biggestStep = (ps: number[]) => Math.max(...ps.slice(1).map((p, i) => p - ps[i]));

  it("a first frame 300 ms late starts the wash from its beginning instead of skipping into it", async () => {
    const ps = await play((i) => (i === 0 ? 300 : 16));
    expect(ps[0]).toBeCloseTo(0, 3);
    expect(ps.length).toBeGreaterThanOrEqual(30); // 500 ms of 16 ms frames
    expect(biggestStep(ps)).toBeLessThan(0.1);
  });

  it.each([120, 30])("at %d frames a second the leg still lasts 500 ms", async (hz) => {
    const ps = await play(() => 1000 / hz);
    // the first frame advances nothing, so a leg is one frame longer than 500 ms of them
    expect(ps.length).toBeGreaterThanOrEqual(Math.floor((500 * hz) / 1000));
    expect(ps.length).toBeLessThanOrEqual(Math.ceil((500 * hz) / 1000) + 2);
  });

  it("a stall mid-leg delays the wash rather than jumping over it", async () => {
    const ps = await play((i) => (i === 10 ? 400 : 16));
    expect(biggestStep(ps)).toBeLessThan(0.2);
    expect(ps.length).toBeGreaterThanOrEqual(28);
  });
});

describe("watercolor driver: input wins over animation", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  for (const type of ["wheel", "pointerdown", "keydown"]) {
    it(`a ${type} event mid-leg hands off immediately`, async () => {
      const { deps, canvas } = makeDeps();
      const driver = createWatercolorDriver(0, deps);
      driver.switchTo(1);
      await vi.advanceTimersByTimeAsync(0);
      await vi.advanceTimersByTimeAsync(16);

      canvas.dispatchEvent(new Event(type));

      expect(deps.settleTo).toHaveBeenCalledWith(1);
      expect(deps.removeCanvas).toHaveBeenCalled();
    });
  }

  it("prints going stale mid-leg (theme, size, device mode) hands off at once, restoring the guests", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(hiddenNow.has(0)).toBe(true);

    driver.printsStale();

    expect(deps.settleTo).toHaveBeenCalledWith(1);
    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(hiddenNow.size).toBe(0);
  });

  it("a new capture mid-leg does not cut the leg", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);

    driver.printsChanged();

    expect(deps.settleTo).not.toHaveBeenCalled();
    expect(deps.removeCanvas).not.toHaveBeenCalled();
    expect(hiddenNow.has(0)).toBe(true);
  });

  it("prints going stale retints the sim to the new ground before the handoff, so no frame is drawn against the old one", async () => {
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);

    driver.printsStale();

    expect(raw.setTint).toHaveBeenCalledWith("#1a1816");
    expect(raw.setTint.mock.invocationCallOrder[0]).toBeLessThan((deps.settleTo as ReturnType<typeof vi.fn>).mock.invocationCallOrder[0]);
  });

  it("prints going stale while idle re-records like a changed print", async () => {
    let generation = 0;
    const prints = new Map<string, HTMLCanvasElement>();
    const { deps, raw } = makeDeps({
      printFor: vi.fn(async (i: number) => {
        const k = `${i}:${i === 1 ? generation : 0}`;
        if (!prints.has(k)) prints.set(k, document.createElement("canvas"));
        return prints.get(k)!;
      }),
    });
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(100);
    const sides = raw.sceneSide.mock.calls.length;
    generation = 1;
    driver.printsStale();
    await vi.advanceTimersByTimeAsync(100);
    expect(raw.sceneSide.mock.calls.length).toBe(sides + 1);
  });

  it("input before any leg has started is a no-op", () => {
    const { deps, canvas } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    canvas.dispatchEvent(new Event("wheel"));
    expect(deps.setGuestVisible).not.toHaveBeenCalled();
  });
});

describe("watercolor driver: full disposal", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  it("releases the sim's GPU resources and every recording, not just the canvas", async () => {
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100);

    driver.dispose();

    expect(raw.freeSide).toHaveBeenCalled();
    expect(raw.dispose).toHaveBeenCalled();
  });

  it("disposing before any leg ever ran (no sim created) is a harmless no-op", () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    expect(() => driver.dispose()).not.toThrow();
  });
});

describe("watercolor driver: context loss mid-leg", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  it("restores the hidden origin guest's visibility before falling back, via the package's onContextLost", async () => {
    const { deps, loseContext } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100); // mid-leg, guest 0 already hidden

    loseContext();

    expect(deps.setGuestVisible).toHaveBeenCalledWith(0, true);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    const calls = (deps.setGuestVisible as ReturnType<typeof vi.fn>).mock.calls;
    const restoreAt = calls.findIndex(([i, v]) => i === 0 && v === true);
    const restoreOrder = (deps.setGuestVisible as ReturnType<typeof vi.fn>).mock.invocationCallOrder[restoreAt];
    expect(restoreOrder).toBeLessThan((deps.fallbackSwitchTo as ReturnType<typeof vi.fn>).mock.invocationCallOrder[0]);
  });

  it("the next leg after a lost context gets a fresh sim", async () => {
    const { deps, loseContext } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(100);
    loseContext();
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(0);
    expect(deps.createSim).toHaveBeenCalledTimes(2);
  });
});

describe("watercolor driver: hover retarget mid-leg", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  it("retargeting mid-leg ends the run at the NEW target, never the original one", async () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100);

    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);

    expect(deps.settleTo).toHaveBeenCalledWith(2);
    expect(deps.settleTo).not.toHaveBeenCalledWith(1);
  });

  it("the origin guest hidden at run start stays the same across a retarget", async () => {
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100);
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);

    expect(deps.setGuestVisible).toHaveBeenCalledWith(0, false);
    expect(deps.setGuestVisible).not.toHaveBeenCalledWith(1, false);
  });

  it("a retarget while the incoming print gathers alone dissolves again from it, never restarting", async () => {
    const { deps, raw, printOf } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(950); // eased p past the picker's inStart: B gathers alone

    const before = frames(raw).at(-1)!;
    expect(before.p).toBeGreaterThan(PICKER_BOUNDS.inStart);

    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(16);

    // B is now the outgoing side at the dissolve it was showing, and C the incoming one
    const after = frames(raw).at(-1)!;
    expect(after.x.print).toBe(printOf(1));
    expect(after.y?.print).toBe(printOf(2));
    expect(after.ux).toBeCloseTo(before.uy, 1);
    expect(raw.bake).not.toHaveBeenCalled();
  });

  it("a retarget in the outgoing phase keeps the outgoing print and p, swapping only the destination", async () => {
    const { deps, raw, printOf } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(150);
    const before = frames(raw).at(-1)!;
    expect(before.p).toBeLessThan(PICKER_BOUNDS.outEnd);

    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(16);

    const after = frames(raw).at(-1)!;
    expect(after.x.print).toBe(printOf(0));
    expect(after.y?.print).toBe(printOf(2));
    expect(Math.abs(after.p - before.p)).toBeLessThan(0.05);
    expect(raw.bake).not.toHaveBeenCalled();
  });

  it("a retarget mid-mix bakes the mix on screen and continues from it toward the new print", async () => {
    const { deps, raw, printOf } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(500);
    const before = frames(raw).at(-1)!;
    expect(before.k).toBeGreaterThan(0);
    expect(before.k).toBeLessThan(1);

    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(16);

    // the old leg as it was last drawn, at its own p: the bake keeps that p's envelope
    const { ux, uy, k } = legAt(before.p, PICKER_BOUNDS);
    expect(raw.bake).toHaveBeenCalledTimes(1);
    expect(raw.bake).toHaveBeenCalledWith(before.x, ux, before.y, uy, k, before.p);
    const after = frames(raw).at(-1)!;
    expect(after.x).toBe(raw.bake.mock.results[0].value);
    expect(after.y?.print).toBe(printOf(2));
    expect(after.p).toBeCloseTo(PICKER_BOUNDS.outEnd, 6); // the baked mix is the leg's outgoing side at its mixed end
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
  });

  it("a second turn through the mix bakes from the first bake, then frees it; the run's end frees the last", async () => {
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(500);
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(16);
    await vi.advanceTimersByTimeAsync(300);
    const first = raw.bake.mock.results[0].value as BakedSide;
    expect(frames(raw).at(-1)!.k).toBeGreaterThan(0);

    driver.switchTo(0);
    await vi.advanceTimersByTimeAsync(16);

    expect(raw.bake).toHaveBeenCalledTimes(2);
    expect(raw.bake.mock.calls[1][0]).toBe(first);
    const freedFirst = raw.freeSide.mock.calls.findIndex(([side]) => side === first);
    expect(freedFirst).toBeGreaterThanOrEqual(0);
    expect(raw.bake.mock.invocationCallOrder[1]).toBeLessThan(raw.freeSide.mock.invocationCallOrder[freedFirst]);

    const second = raw.bake.mock.results[1].value as BakedSide;
    expect(raw.freeSide).not.toHaveBeenCalledWith(second);
    await vi.advanceTimersByTimeAsync(1100);
    expect(deps.settleTo).toHaveBeenCalledWith(0);
    expect(raw.freeSide).toHaveBeenCalledWith(second);
  });

  it("a leg from a baked mix records only its incoming print's side", async () => {
    const { deps, raw } = makeDeps({}, 40); // still recording when the run starts, so every frame records something
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(500);
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(16);
    raw.recordSide.mockClear();
    await vi.advanceTimersByTimeAsync(100);
    const recorded = new Set(raw.recordSide.mock.calls.map(([side]) => side.print));
    expect([...recorded]).toEqual([frames(raw).at(-1)!.y!.print]);
  });
});

describe("watercolor driver: pre-recording", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  it("records every recordable print, the visible guest's included (its at-rest capture is its next leg's start), one frame's budget per animation frame", async () => {
    const { deps, raw, printOf } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(100);

    expect(raw.sceneSide).toHaveBeenCalledTimes(3);
    expect(raw.recordSide).toHaveBeenCalledTimes(3);
    expect(raw.recordSide).toHaveBeenCalledWith(expect.anything(), DEFAULT_PRESET.stepsPerFrame);
    expect(new Set(raw.recordSide.mock.calls.map(([side]) => side.print))).toEqual(new Set([printOf(0), printOf(1), printOf(2)]));
  });

  it("the first leg after pre-recording starts with nothing left to record for the destination", async () => {
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(100);
    const sidesBefore = raw.sceneSide.mock.calls.length;
    raw.recordSide.mockClear();

    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(50);

    // both prints were recorded while idle (the origin's at-rest capture too): the leg records nothing new
    expect(raw.sceneSide.mock.calls.length).toBe(sidesBefore);
    expect(raw.recordSide).not.toHaveBeenCalled();
    expect(raw.playSides).toHaveBeenCalled();
  });

  it("records only the leg's own sides while a run is using the sim, and picks the other recordings back up after handoff", async () => {
    const { deps, raw, printOf } = makeDeps({}, 40); // each print needs 40 frames: still mid-recording when the run starts
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(50);
    expect(raw.recordSide).toHaveBeenCalled();
    raw.recordSide.mockClear();

    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(900); // mid-run: each frame records the leg's unfinished side, nothing else
    const during = raw.recordSide.mock.calls.map(([side]) => side.print);
    expect(during.length).toBeGreaterThan(0);
    expect(during.every((print) => print === printOf(0) || print === printOf(1))).toBe(true);
    raw.recordSide.mockClear();

    await vi.advanceTimersByTimeAsync(400); // handoff, then idle again
    expect(raw.recordSide.mock.calls.some(([side]) => side.print === printOf(2))).toBe(true);
  });

  it("re-records a print that changed, freeing the stale recording", async () => {
    let generation = 0;
    const prints = new Map<string, HTMLCanvasElement>();
    const { deps, raw } = makeDeps({
      printFor: vi.fn(async (i: number) => {
        const k = `${i}:${i === 1 ? generation : 0}`;
        if (!prints.has(k)) prints.set(k, document.createElement("canvas"));
        return prints.get(k)!;
      }),
    });
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(100);
    const sides = raw.sceneSide.mock.calls.length;
    const frees = raw.freeSide.mock.calls.length;

    generation = 1; // guest 1's stored print was replaced (resize, theme flip, new snapshot)
    driver.printsChanged();
    await vi.advanceTimersByTimeAsync(100);

    expect(raw.freeSide.mock.calls.length).toBe(frees + 1);
    expect(raw.sceneSide.mock.calls.length).toBe(sides + 1);
  });

  it("an unchanged print is not re-recorded", async () => {
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(100);
    const sides = raw.sceneSide.mock.calls.length;
    driver.printsChanged();
    await vi.advanceTimersByTimeAsync(100);
    expect(raw.sceneSide.mock.calls.length).toBe(sides);
    expect(raw.freeSide).not.toHaveBeenCalled();
  });
});

describe("watercolor driver: an engine error never strands a switch", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

  it("a print upload that throws finishes the switch through the crossfade, restores the origin guest, and logs once", async () => {
    const logged = vi.spyOn(platformLog, "error").mockResolvedValue(undefined);
    const { deps, raw, hiddenNow } = makeDeps();
    raw.recordSide.mockImplementation(() => { throw new DOMException("The operation is insecure.", "SecurityError"); });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(2000);

    expect(deps.fallbackSwitchTo).toHaveBeenCalledTimes(1);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(hiddenNow.size).toBe(0);
    expect(logged).toHaveBeenCalledTimes(1);
    // the native stack alone never said which texImage2D failure this was: the log names it, the prints and the GL limit
    const line = String(logged.mock.calls[0][0]);
    expect(line).toContain("SecurityError: The operation is insecure.");
    expect(line).toMatch(/prints: .*\d+x\d+/);
    expect(line).toContain("MAX_TEXTURE_SIZE");
    // the driver is usable again: the next switch is not stuck behind the failed run
    raw.recordSide.mockImplementation((side: FakeSide) => { side.n++; });
    (deps.mountCanvas as ReturnType<typeof vi.fn>).mockClear();
    driver.switchTo(0);
    await vi.advanceTimersByTimeAsync(0);
    expect(deps.mountCanvas).toHaveBeenCalled();
  });

  it("a draw that throws mid-leg unmounts the wash, restores the hidden guest and falls back to the target", async () => {
    const logged = vi.spyOn(platformLog, "error").mockResolvedValue(undefined);
    const { deps, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(100); // guest 0 is hidden by now
    raw.playSides.mockImplementation(() => { throw new Error("gl exploded"); });
    await vi.advanceTimersByTimeAsync(100);

    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(deps.setGuestVisible).toHaveBeenCalledWith(0, true);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(logged).toHaveBeenCalledTimes(1);
  });

  it("a rejected print load falls back instead of leaving an unhandled rejection", async () => {
    const logged = vi.spyOn(platformLog, "error").mockResolvedValue(undefined);
    const { deps } = makeDeps({ printFor: vi.fn(async () => { throw new Error("poster failed to load"); }) });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(logged).toHaveBeenCalledTimes(1);
  });
});

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
}

describe("watercolor driver: every exit restores membership and rests on the latest target", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => {
    vi.useRealTimers();
    Reflect.deleteProperty(document, "visibilityState");
  });

  it("a handoff gives back the origin guest it hid", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(hiddenNow.has(0)).toBe(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(hiddenNow.size).toBe(0);
  });

  it("input landing between a tick and its delayed hide does not hide the origin afterwards", async () => {
    const { deps, canvas, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(16); // first tick drew; its one-rAF-late hide is still pending
    canvas.dispatchEvent(new Event("wheel"));
    await vi.advanceTimersByTimeAsync(100);
    expect(hiddenNow.size).toBe(0);
  });

  it("a hover back onto the origin mid-leg ends on the origin with nothing hidden", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    driver.switchTo(0);
    await vi.advanceTimersByTimeAsync(1500);
    expect(deps.settleTo).toHaveBeenCalledTimes(1);
    expect(deps.settleTo).toHaveBeenCalledWith(0);
    expect(hiddenNow.size).toBe(0);
  });

  it("disposing mid-leg (picker closed) gives the guest back and takes the canvas down", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    driver.dispose();
    expect(hiddenNow.size).toBe(0);
    expect(deps.removeCanvas).toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    expect(hiddenNow.size).toBe(0); // a pending hide must not fire after dispose
  });

  it("a switch to a placeholder crossfades and never starts a wash", async () => {
    const { deps, hiddenNow } = makeDeps({ washable: (i) => i !== 1 });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(deps.mountCanvas).not.toHaveBeenCalled();
    expect(deps.createSim).not.toHaveBeenCalled();
    expect(hiddenNow.size).toBe(0);
  });

  it("a switch away from a placeholder crossfades too", async () => {
    const { deps } = makeDeps({ washable: (i) => i !== 0 });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(deps.mountCanvas).not.toHaveBeenCalled();
  });

  it("hovering a placeholder mid-leg ends the run at the placeholder with the origin restored", async () => {
    const { deps, hiddenNow } = makeDeps({ washable: (i) => i !== 2 });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    driver.switchTo(2);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(2, 0);
    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(hiddenNow.size).toBe(0);
    await vi.advanceTimersByTimeAsync(1500);
    expect(deps.settleTo).not.toHaveBeenCalled(); // the stale leg is dead
    expect(hiddenNow.size).toBe(0);
  });

  it("starts no wash while the document is hidden (rAF never fires there)", async () => {
    setVisibility("hidden");
    const { deps } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
    expect(deps.createSim).not.toHaveBeenCalled();
  });

  it("hands off at once when the document becomes hidden mid-leg", async () => {
    const { deps, hiddenNow } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(300);
    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(hiddenNow.size).toBe(0);
  });

  it("hands off when the document hides while the prints are still loading", async () => {
    const { deps, hiddenNow } = makeDeps({ printFor: vi.fn(() => new Promise<HTMLCanvasElement>(() => {})) });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    expect(hiddenNow.size).toBe(0);
  });

  it("a lost context while idle drops the sim without touching the frame", async () => {
    const { deps, loseContext, raw } = makeDeps();
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    loseContext();
    expect(raw.dispose).toHaveBeenCalled();
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
  });
});

describe("watercolor driver: an idle pre-recording error", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

  it("drops the sim and logs once instead of throwing out of the animation frame", async () => {
    const logged = vi.spyOn(platformLog, "error").mockResolvedValue(undefined);
    const { deps, raw } = makeDeps();
    raw.recordSide.mockImplementation(() => { throw new Error("gl exploded"); });
    const driver = createWatercolorDriver(0, deps);
    driver.prepare();
    await vi.advanceTimersByTimeAsync(100);
    expect(logged).toHaveBeenCalledTimes(1);
    expect(raw.dispose).toHaveBeenCalled();
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
  });
});

describe("watercolor driver: a one-sided leg (only the outgoing print is exact)", () => {
  beforeEach(() => vi.useFakeTimers(FAKE_TIMER_APIS));
  afterEach(() => vi.useRealTimers());

  /** Guest 0's print is exact; no other guest has one yet. */
  const firstVisit = () => makeDeps({ printFor: vi.fn(async (i: number) => (i === 0 ? printCanvas : null)) });
  const printCanvas = document.createElement("canvas");

  it("washes the outgoing page out to nothing and then fades the live incoming page in, within the one leg length", async () => {
    const { deps, raw } = firstVisit();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(500); // 60% of the 1000ms leg: the wash-out
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
    expect(deps.mountCanvas).toHaveBeenCalledTimes(1);
    expect(frames(raw).length).toBeGreaterThan(0);
    expect(frames(raw).every((f) => f.x.print === printCanvas && f.y === null && f.toNothing === true)).toBe(true);
    expect(deps.fadeIn).not.toHaveBeenCalled(); // the page under the canvas is not shown yet
    await vi.advanceTimersByTimeAsync(150);
    expect(deps.fadeIn).toHaveBeenCalledTimes(1);
    expect(deps.fadeIn).toHaveBeenCalledWith(1, 400); // what is left of the leg
    expect(deps.settleTo).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(400);
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    // the canvas only ever asks for the wash-out: p runs 0 to the middle and stays there
    const ps = drawnPs(raw);
    expect(ps[0]).toBeCloseTo(0, 1);
    expect(Math.max(...ps)).toBe(0.5);
    for (let i = 1; i < ps.length; i++) expect(ps[i]).toBeGreaterThanOrEqual(ps[i - 1]);
  });

  it("the canvas has drawn its clear frame before the page underneath starts fading in", async () => {
    const { deps, raw } = firstVisit();
    (deps.fadeIn as ReturnType<typeof vi.fn>).mockImplementation(() => {
      expect(drawnPs(raw).at(-1)).toBe(0.5);
    });
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);
    expect(deps.fadeIn).toHaveBeenCalledTimes(1);
  });

  it("a print that stopped being exact while the other one was still resolving is not washed from", async () => {
    // guest 1's print resolved at once, then guest 1 changed during the 300ms guest 0's capture took
    const one = document.createElement("canvas"), zero = document.createElement("canvas");
    let oneStillExact = true;
    const { deps, raw } = makeDeps({
      printFor: vi.fn(async (i: number, mayWait: boolean) => {
        if (i === 0) { if (mayWait) await new Promise((r) => setTimeout(r, 300)); return zero; }
        const out = oneStillExact ? one : null;
        if (mayWait) setTimeout(() => { oneStillExact = false; }, 100);
        return out;
      }),
    });
    createWatercolorDriver(0, deps).switchTo(1);
    await vi.advanceTimersByTimeAsync(400);
    // one-sided from guest 0 (the stale incoming print is dropped, not played)
    expect(frames(raw).length).toBeGreaterThan(0);
    // by identity: two empty canvases compare deep-equal
    expect(frames(raw).every((f) => f.x.print === zero && f.y === null)).toBe(true);
  });

  it("neither print exact crossfades, and so does an exact incoming print alone", async () => {
    for (const exact of [new Set<number>(), new Set([1])]) {
      const { deps } = makeDeps({ printFor: vi.fn(async (i: number) => (exact.has(i) ? document.createElement("canvas") : null)) });
      createWatercolorDriver(0, deps).switchTo(1);
      await vi.advanceTimersByTimeAsync(0);
      expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(1, 0);
      expect(deps.mountCanvas).not.toHaveBeenCalled();
    }
  });

  it("both prints exact is still the full wash: a leg with an incoming side, no fade-in", async () => {
    const { deps, raw } = makeDeps();
    createWatercolorDriver(0, deps).switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(1100);
    expect(frames(raw).every((f) => f.y !== null && f.toNothing === false)).toBe(true);
    expect(deps.fadeIn).not.toHaveBeenCalled();
    expect(deps.settleTo).toHaveBeenCalledWith(1);
  });

  it("a hover onto another page before the wash-out ends changes only which page fades in", async () => {
    const { deps } = firstVisit();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(300);
    driver.switchTo(2);
    await vi.advanceTimersByTimeAsync(0);
    expect(deps.mountCanvas).toHaveBeenCalledTimes(1); // the wash-out carried on
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1100);
    expect(deps.fadeIn).toHaveBeenCalledTimes(1);
    expect(deps.fadeIn).toHaveBeenCalledWith(2, 400);
    expect(deps.settleTo).toHaveBeenCalledWith(2);
  });

  it("hovering back onto the page being washed out brings that same page back, visible, with nothing left hidden", async () => {
    const { deps, hiddenNow } = firstVisit();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(200);
    expect(hiddenNow.has(0)).toBe(true);
    driver.switchTo(0);
    await vi.advanceTimersByTimeAsync(0);
    expect(deps.fallbackSwitchTo).not.toHaveBeenCalled();
    let atFade: boolean | null = null;
    (deps.fadeIn as ReturnType<typeof vi.fn>).mockImplementation(() => { atFade = hiddenNow.has(0); });
    await vi.advanceTimersByTimeAsync(1100);
    expect(deps.fadeIn).toHaveBeenCalledWith(0, 400);
    expect(atFade).toBe(false); // visible for the fade, or it could not be seen coming in
    expect(deps.settleTo).toHaveBeenCalledWith(0);
    expect(hiddenNow.size).toBe(0);
  });

  it("a hover once the page is fading in crossfades from it to the latest target", async () => {
    const { deps, hiddenNow } = firstVisit();
    const driver = createWatercolorDriver(0, deps);
    driver.switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(700);
    expect(deps.fadeIn).toHaveBeenCalledTimes(1);
    driver.switchTo(2);
    expect(deps.fallbackSwitchTo).toHaveBeenCalledWith(2, 1); // the page on screen is the one fading in, not the one washed out
    expect(deps.removeCanvas).toHaveBeenCalled();
    expect(hiddenNow.size).toBe(0);
    await vi.advanceTimersByTimeAsync(1100);
    expect(deps.settleTo).not.toHaveBeenCalled();
  });

  it("input mid-wash-out hands off at once to the live target", async () => {
    const { deps, canvas, hiddenNow } = firstVisit();
    createWatercolorDriver(0, deps).switchTo(1);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(200);
    canvas.dispatchEvent(new Event("wheel"));
    expect(deps.settleTo).toHaveBeenCalledWith(1);
    expect(hiddenNow.size).toBe(0);
    expect(deps.fadeIn).not.toHaveBeenCalled();
  });
});
