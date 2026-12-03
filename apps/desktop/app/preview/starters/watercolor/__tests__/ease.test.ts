import { describe, expect, it } from "vitest";
import { easeInOut, inverseEaseInOut } from "../ease";

describe("easeInOut", () => {
  it("is anchored at the ends", () => {
    expect(easeInOut(0)).toBe(0);
    expect(easeInOut(1)).toBe(1);
  });

  it("is symmetric about 0.5", () => {
    expect(easeInOut(0.2)).toBeCloseTo(1 - easeInOut(0.8), 10);
  });

  it("clamps outside [0, 1]", () => {
    expect(easeInOut(-1)).toBe(0);
    expect(easeInOut(2)).toBe(1);
  });

  it("eases — slow at both ends, not a linear ramp", () => {
    // t*t*(3-2*t) at 0.25 is 0.15625, well under the linear value (0.25);
    // a plain clamp(t) would fail this.
    expect(easeInOut(0.25)).toBeLessThan(0.2);
    expect(easeInOut(0.75)).toBeGreaterThan(0.8);
  });

  it("is monotone non-decreasing", () => {
    let prev = -1;
    for (let t = 0; t <= 1; t += 0.05) {
      const v = easeInOut(t);
      expect(v).toBeGreaterThanOrEqual(prev);
      prev = v;
    }
  });
});

describe("inverseEaseInOut", () => {
  it("round-trips through easeInOut", () => {
    for (const p of [0, 0.1, 0.25, 0.5, 0.75, 0.9, 1]) {
      expect(easeInOut(inverseEaseInOut(p))).toBeCloseTo(p, 4);
    }
  });

  it("is the identity at the anchors", () => {
    expect(inverseEaseInOut(0)).toBeCloseTo(0, 5);
    expect(inverseEaseInOut(1)).toBeCloseTo(1, 5);
  });
});
