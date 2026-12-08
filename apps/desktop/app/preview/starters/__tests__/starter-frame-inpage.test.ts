/**
 * Prints taken from inside a guest's own page (`inpage-prints.ts`), through `StarterFrame` and the real wash
 * driver and print cache, with the GPU, the native snapshot and the guests' bridges faked. A fake guest
 * answers `moss-capture-request` the way moss-build's bridge does; what matters is which leg a hover then
 * gets, and what the app log says about it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SceneSide, WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";

let currentSim: { playSides: ReturnType<typeof vi.fn> } | null = null;
vi.mock("../watercolor/create-sim", () => ({
  createPickerSim: vi.fn(() => {
    const sim = {
      dispose: vi.fn(), setTint: vi.fn(), freeSide: vi.fn(), bake: vi.fn(),
      sceneSide: vi.fn((print: HTMLCanvasElement, foot: HTMLCanvasElement) => ({ print, foot, look: {}, n: 0 })),
      recordSide: vi.fn((side: SceneSide & { n: number }) => { side.n++; }),
      sideRecorded: vi.fn((side: SceneSide & { n: number }) => side.n >= 1),
      playSides: vi.fn(() => true),
      onContextLost: vi.fn(() => () => {}),
    };
    currentSim = sim;
    return sim as unknown as WatercolorSim;
  }),
  pickerGround: () => "#faf8f5",
}));

const log = { info: vi.fn(async (_m: string) => {}), debug: vi.fn(async (_m: string) => {}) };
vi.mock("@symbiosis-lab/moss-ui/ui/log", () => ({ error: vi.fn(async () => {}), warn: vi.fn(async () => {}), info: (m: string) => log.info(m), debug: (m: string) => log.debug(m) }));

import { StarterFrame } from "../starter-frame";
import { createStarterStore } from "../../../shared/starters/starter-store";
import { describePrint, type PrintCache } from "../watercolor/prints";
import type { StarterRow } from "../../../shared/starters/starter-row";

const row = (id: string, available = true): StarterRow => ({ id, name: id, line: "", credit: "", available, poster_light: "/p.png", poster_dark: null });
const STARTERS = [row("a"), row("b"), row("c"), row("later", false)];
const FIXED_TIMERS: Parameters<typeof vi.useFakeTimers>[0] = { toFake: ["requestAnimationFrame", "cancelAnimationFrame", "performance", "Date", "setTimeout", "clearTimeout"] };

let resizeCallback: (() => void) | null = null;
let currentFrame: { printCache: PrintCache; printKey(): string } | null = null;

function makeFrame({ nativeSnapshot = true } = {}) {
  const preview = document.createElement("div");
  preview.className = "moss-preview-container";
  const container = document.createElement("div");
  preview.appendChild(container);
  document.body.appendChild(preview);
  const store = createStarterStore();
  const frame = new StarterFrame({
    store, previewUrl: async () => null, previewFailed: () => {}, raise: () => container, clear: () => container.replaceChildren(), onActiveTitle: () => {},
    snapshotRect: nativeSnapshot ? async () => new ArrayBuffer(8) : undefined,
  });
  currentFrame = frame as unknown as typeof currentFrame;
  return { frame, container, preview };
}

const iframeOf = (container: HTMLElement, i: number) => container.querySelector<HTMLIFrameElement>(`[data-starter-index="${i}"] iframe`)!;
const bitmap = () => ({ width: 1600, height: 900, close: vi.fn() });

/** The guest's bridge: `capture` says whether it advertises the capability in its `moss-navigation`. */
function guestSays(container: HTMLElement, index: number, capture: boolean) {
  window.dispatchEvent(new MessageEvent("message", { data: { type: "moss-navigation", title: "t", ...(capture ? { capture: true } : {}) }, source: iframeOf(container, index).contentWindow }));
}

type Answer = "ok" | "fail" | "silent" | { late: number };
/** Makes the guest answer capture requests the given way; returns the requests it received. */
function answering(container: HTMLElement, index: number, answer: Answer, answerWidth = 1600) {
  const win = iframeOf(container, index).contentWindow!;
  const requests: { type: string; id: string }[] = [];
  vi.spyOn(win, "postMessage").mockImplementation(((msg: { type: string; id: string }) => {
    requests.push(msg);
    if (answer === "silent") return;
    const data = answer === "fail"
      ? { type: "moss-capture-response", id: msg.id, ok: false, error: "no layout" }
      : { type: "moss-capture-response", id: msg.id, ok: true, width: answerWidth, height: 900, bitmap: { ...bitmap(), width: answerWidth } };
    setTimeout(() => window.dispatchEvent(new MessageEvent("message", { data, source: win })), typeof answer === "object" ? answer.late : 0);
  }) as Window["postMessage"]);
  return requests;
}

const fresh = (i: number) => currentFrame!.printCache.fresh(i, currentFrame!.printKey());
const legLines = () => log.info.mock.calls.map((c) => String(c[0])).filter((l) => l.startsWith("starter leg"));

beforeEach(() => {
  vi.useFakeTimers(FIXED_TIMERS);
  vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { resizeCallback = cb; } observe() {} disconnect() {} });
  vi.stubGlobal("createImageBitmap", async () => ({ width: 960, height: 880, close: () => {} }));
  log.info.mockClear(); log.debug.mockClear();
  currentSim = null;
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

/** Guest 0 is on screen at rest with its native print; guest 1 is a painted neighbour the native snapshot never saw. */
async function restOnZero(frame: StarterFrame, container: HTMLElement, neighbourCaptures: boolean, answer: Answer = "ok") {
  frame.show(STARTERS, 0);
  const requests = answering(container, 1, answer);
  guestSays(container, 0, false);
  await vi.advanceTimersByTimeAsync(700); // poster fades, guest 0 is photographed
  guestSays(container, 1, neighbourCaptures);
  return requests;
}

describe("in-page prints", () => {
  it("a leg to a guest with no native print takes its in-page capture and runs a full wash", async () => {
    const { frame, container } = makeFrame();
    const requests = await restOnZero(frame, container, true);
    await vi.advanceTimersByTimeAsync(100); // before the background capture's quiet wait: the leg itself must ask
    expect(requests).toHaveLength(0);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(50);
    expect(requests).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(currentSim!.playSides).toHaveBeenCalled();
    const [line] = legLines();
    expect(line).toMatch(/^starter leg 0 -> 1: full wash; outgoing .*, incoming in-page capture 1\d+x\d+ \(/);
    expect(line).not.toContain("one-sided");
    frame.hide();
  });

  it("draws the guest's bitmap into the print, at the frame's size", async () => {
    const drawn: unknown[][] = [];
    const ctx = new Proxy({}, { get: (_t, name) => (name === "drawImage" ? (...a: unknown[]) => drawn.push(a) : () => {}), set: () => true });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as never);
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    answering(container, 1, "ok");
    guestSays(container, 1, true);
    await vi.advanceTimersByTimeAsync(2000);
    const print = fresh(1)!;
    expect(drawn).toHaveLength(1);
    expect(drawn[0][0]).toMatchObject({ width: 1600, height: 900, close: expect.any(Function) });
    expect(drawn[0][0]).not.toHaveProperty("ok");
    expect(drawn[0][3]).toBe(print.width); // jsdom has no border: the page spans the print
    frame.hide();
  });

  it("takes a guest's print in the background once it has been quiet, one request, before any hover", async () => {
    const { frame, container } = makeFrame();
    const requests = await restOnZero(frame, container, true);
    await vi.advanceTimersByTimeAsync(2000);
    expect(requests).toHaveLength(1);
    expect(requests[0].type).toBe("moss-capture-request");
    expect(describePrint(fresh(1)!)).toMatch(/^in-page capture /);
    frame.hide();
  });

  it("never asks a guest that did not advertise capture, and the leg is one-sided as before", async () => {
    const { frame, container } = makeFrame();
    const requests = await restOnZero(frame, container, false);
    await vi.advanceTimersByTimeAsync(2000);
    expect(fresh(1)).toBeNull();
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(requests).toHaveLength(0);
    expect(legLines()[0]).toMatch(/^starter leg 0 -> 1: one-sided wash \(incoming print missing\); outgoing .*, incoming missing$/);
    frame.hide();
  });

  it.each([["ok:false", "fail" as Answer], ["no answer", "silent" as Answer]])("falls back to a one-sided leg when the guest gives %s", async (_name, answer) => {
    const { frame, container } = makeFrame();
    await restOnZero(frame, container, true, answer);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(40); // a leg start holds for the capture, then goes one-sided
    expect(fresh(1)).toBeNull();
    await vi.advanceTimersByTimeAsync(4000);
    expect(legLines()[0]).toContain("one-sided wash (incoming print missing)");
    expect(log.debug.mock.calls.some((c) => String(c[0]).includes("in-page capture of guest 1 failed"))).toBe(true);
    frame.hide();
  });

  it("a bitmap not laid out at the design width is not a print", async () => {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    answering(container, 1, "ok", 1234);
    guestSays(container, 1, true);
    await vi.advanceTimersByTimeAsync(2000);
    expect(fresh(1)).toBeNull();
    frame.hide();
  });

  it("keeps the print under the current key, and drops it on a theme flip, a resize and a device toggle", async () => {
    const { frame, container, preview } = makeFrame();
    frame.show(STARTERS, 0);
    const take = async () => { guestSays(container, 1, true); await vi.advanceTimersByTimeAsync(2000); };
    answering(container, 1, "ok");
    await take();
    expect(fresh(1)).not.toBeNull();
    frame.setTheme(true);
    expect(fresh(1)).toBeNull();
    await take();
    expect(fresh(1)).not.toBeNull();
    Object.defineProperty(container, "clientWidth", { value: 700, configurable: true });
    resizeCallback!();
    expect(fresh(1)).toBeNull();
    await take();
    expect(fresh(1)).not.toBeNull();
    preview.classList.add("mobile-mode");
    await vi.advanceTimersByTimeAsync(0);
    expect(fresh(1)).toBeNull();
    frame.hide();
  });

  it("drops a capture that straddles a theme flip", async () => {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    answering(container, 1, { late: 300 });
    guestSays(container, 1, true);
    await vi.advanceTimersByTimeAsync(600); // the request is out
    frame.setTheme(true);
    await vi.advanceTimersByTimeAsync(1000); // the answer lands
    frame.setTheme(false); // back to the key the request started under: a print stored under it would match again
    expect(fresh(1)).toBeNull();
    frame.hide();
  });

  it("a leg that finds a capture already on its way waits for that one instead of sending another", async () => {
    const { frame, container } = makeFrame();
    const requests = await restOnZero(frame, container, true, { late: 300 });
    await vi.advanceTimersByTimeAsync(460); // the background request is out
    expect(requests).toHaveLength(1);
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(requests).toHaveLength(1);
    expect(legLines()[0]).toContain("full wash");
    frame.hide();
  });

  it("asks one guest once at a time, and the background takes its guests one after another", async () => {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    const slow = (i: number) => answering(container, i, { late: 300 });
    const [r0, r1] = [slow(0), slow(1)];
    guestSays(container, 0, true);
    guestSays(container, 1, true);
    await vi.advanceTimersByTimeAsync(500); // both quiet: only the first is out
    expect(r0.length + r1.length).toBe(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(r0.length + r1.length).toBe(2);
    frame.hide();
  });
});

describe("leg log line", () => {
  it("names a crossfade's reason: reduced motion, an unavailable guest, no native snapshot command", async () => {
    vi.stubGlobal("matchMedia", (q: string) => ({ matches: q.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
    const a = makeFrame();
    a.frame.show(STARTERS, 0);
    a.frame.switchTo(1);
    expect(legLines().at(-1)).toBe("starter leg 0 -> 1: crossfade (reduced motion)");
    a.frame.hide();
    vi.unstubAllGlobals();
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });

    const b = makeFrame();
    b.frame.show(STARTERS, 0);
    b.frame.switchTo(3);
    expect(legLines().at(-1)).toBe("starter leg 0 -> 3: crossfade (incoming guest not available)");
    b.frame.hide();

    const c = makeFrame({ nativeSnapshot: false });
    c.frame.show(STARTERS, 0);
    c.frame.switchTo(1);
    expect(legLines().at(-1)).toBe("starter leg 0 -> 1: crossfade (no native snapshot command)");
    c.frame.hide();
  });

  it("names a missing outgoing print", async () => {
    const { frame, container } = makeFrame();
    frame.show(STARTERS, 0);
    guestSays(container, 0, false); // painted, but the poster is still up: no native print yet
    frame.switchTo(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(legLines().at(-1)).toBe("starter leg 0 -> 1: crossfade (outgoing print missing); outgoing missing, incoming missing");
    frame.hide();
  });
});
