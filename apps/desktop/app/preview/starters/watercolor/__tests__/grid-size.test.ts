import { describe, expect, it } from "vitest";
import { sizeGridToAspect } from "../grid-size";

describe("sizeGridToAspect", () => {
  it("reproduces the landing page's own desktop grid at its own aspect", () => {
    // landing.js: BASE_TEX_W/BASE_TEX_H halved for desktop = 410 x 390.
    const { texW, texH } = sizeGridToAspect(410, 390);
    expect(texW).toBe(410);
    expect(texH).toBe(390);
  });

  it("never exceeds the budget by more than rounding", () => {
    for (const [w, h] of [
      [1200, 800],
      [400, 1000],
      [2000, 300],
      [600, 600],
    ]) {
      const { texW, texH } = sizeGridToAspect(w, h);
      // Rounding on both dims can grow the product a little; it must stay
      // close to the budget, never balloon with the frame's own size.
      expect(texW * texH).toBeLessThan(410 * 390 * 1.05);
    }
  });

  it("preserves the frame's aspect ratio", () => {
    const { texW, texH } = sizeGridToAspect(800, 400);
    expect(texW / texH).toBeCloseTo(800 / 400, 1);
  });

  it("stays at least 1x1 for a degenerate frame", () => {
    const { texW, texH } = sizeGridToAspect(0, 0);
    expect(texW).toBeGreaterThanOrEqual(1);
    expect(texH).toBeGreaterThanOrEqual(1);
  });
});
