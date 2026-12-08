import { describe, expect, it } from "vitest";
import { preloadIndices } from "../preload-indices";

describe("under the cap", () => {
  it("preloads every starter, regardless of which is previewed", () => {
    expect(preloadIndices(0, 4, 6)).toEqual([0, 1, 2, 3]);
    expect(preloadIndices(3, 4, 6)).toEqual([0, 1, 2, 3]);
  });

  // Ablated: this is the "<=" in the cap comparison — using "<" here would
  // wrongly fall through to the neighbours-only branch exactly at the cap.
  it("still preloads everything when the count exactly equals the cap", () => {
    expect(preloadIndices(2, 6, 6)).toEqual([0, 1, 2, 3, 4, 5]);
  });
});

describe("past the cap", () => {
  const COUNT = 10;
  const CAP = 6;

  it("preloads only the previewed starter and its two neighbours", () => {
    expect(preloadIndices(5, COUNT, CAP)).toEqual([4, 5, 6]);
  });

  it("drops the left neighbour when previewed is the first starter", () => {
    expect(preloadIndices(0, COUNT, CAP)).toEqual([0, 1]);
  });

  it("drops the right neighbour when previewed is the last starter", () => {
    expect(preloadIndices(COUNT - 1, COUNT, CAP)).toEqual([8, 9]);
  });
});
