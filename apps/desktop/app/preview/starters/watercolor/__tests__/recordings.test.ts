import { describe, expect, it, vi } from "vitest";
import type { BakedSide, SceneSide, WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";
import { createRecordings } from "../recordings";

type FakeSide = SceneSide & { n: number };

/** A sim whose recording needs `steps` calls of `recordSide` to finish, and which logs the order it was driven in. */
function fakeSim(steps = 3) {
  const log: string[] = [];
  const sides: FakeSide[] = [];
  const sim = {
    sceneSide: vi.fn((print: HTMLCanvasElement, foot: HTMLCanvasElement) => {
      const side: FakeSide = { print, foot, look: {}, n: 0 };
      sides.push(side);
      return side;
    }),
    recordSide: vi.fn((side: FakeSide) => { side.n++; log.push(`record ${sides.indexOf(side)}`); }),
    sideRecorded: vi.fn((side: FakeSide) => side.n >= steps),
    freeSide: vi.fn((side: FakeSide) => log.push(`free ${sides.indexOf(side)}`)),
  };
  return { sim: sim as unknown as WatercolorSim, raw: sim, log, sides };
}

const print = (id: string) => Object.assign(document.createElement("canvas"), { id });
const baked = { baked: true } as BakedSide;

describe("recordings", () => {
  it("records one print to the end before starting the next (interleaving would void the half-made one)", () => {
    const { sim, log } = fakeSim(2);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    rec.set(1, print("b"));
    while (rec.pump());
    expect(log).toEqual(["record 0", "record 0", "record 1", "record 1"]);
  });

  it("the same canvas is a no-op; a different one frees the old recording and records afresh", () => {
    const { sim, raw, sides } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    const a = print("a");
    rec.set(0, a);
    rec.pump();
    rec.set(0, a);
    expect(raw.sceneSide).toHaveBeenCalledTimes(1);
    expect(rec.pending()).toBe(false);

    rec.set(0, print("a2"));
    expect(raw.freeSide).toHaveBeenCalledWith(sides[0]);
    expect(raw.sceneSide).toHaveBeenCalledTimes(2);
    expect(rec.pending()).toBe(true);
  });

  it("pump reports whether anything is left, and is idle once every print is recorded", () => {
    const { sim, raw } = fakeSim(2);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    expect(rec.pump()).toBe(true);
    expect(rec.pump()).toBe(false);
    raw.recordSide.mockClear();
    expect(rec.pump()).toBe(false);
    expect(raw.recordSide).not.toHaveBeenCalled();
  });

  it("composes a leg from the outgoing print's side to the incoming one's, and the same side plays either role", () => {
    const { sim, sides } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    rec.set(1, print("b"));
    expect(rec.compose(0, 1)).toEqual({ x: sides[0], y: sides[1] });
    expect(rec.compose(1, 0)).toEqual({ x: sides[1], y: sides[0] });
  });

  it("composing against nothing leaves the incoming side empty", () => {
    const { sim, sides } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    expect(rec.compose(0, null)).toEqual({ x: sides[0], y: null });
  });

  it("composes a leg from a baked mix", () => {
    const { sim, sides } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(1, print("b"));
    expect(rec.compose(baked, 1)).toEqual({ x: baked, y: sides[0] });
  });

  it("refuses a leg it cannot play", () => {
    const { sim } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    expect(() => rec.compose(0, 0)).toThrow();
    expect(() => rec.compose(0, 1)).toThrow();
    expect(() => rec.compose(1, 0)).toThrow();
  });

  it("records a leg's outgoing side first, then its incoming one, and never a baked side", () => {
    const { sim, raw, sides } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    rec.set(1, print("b"));
    const leg = rec.compose(0, 1);
    rec.recordFor(leg);
    rec.recordFor(leg);
    rec.recordFor(leg);
    expect(raw.recordSide.mock.calls).toEqual([[sides[0], 36], [sides[1], 36]]);

    raw.recordSide.mockClear();
    rec.set(2, print("c"));
    rec.recordFor(rec.compose(baked, 2));
    expect(raw.recordSide.mock.calls).toEqual([[sides[2], 36]]);
  });

  it("dispose frees every recording", () => {
    const { sim, raw } = fakeSim(1);
    const rec = createRecordings(sim, 36);
    rec.set(0, print("a"));
    rec.set(1, print("b"));
    rec.dispose();
    expect(raw.freeSide).toHaveBeenCalledTimes(2);
    expect(rec.has(0)).toBe(false);
  });
});
