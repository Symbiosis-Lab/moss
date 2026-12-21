import { describe, expect, it } from "vitest";
import { GRID_SPACING, MOBILE_VIEWPORT, designViewport, frameSize, mobileFrameSize, posterCovers, snapToGrid } from "../grid-layout";

describe("snapToGrid", () => {
  it("rounds to the nearest multiple of the grid spacing", () => {
    expect(snapToGrid(0)).toBe(0);
    expect(snapToGrid(19)).toBe(0);
    expect(snapToGrid(21)).toBe(GRID_SPACING);
    expect(snapToGrid(GRID_SPACING * 3 + 5)).toBe(GRID_SPACING * 3);
  });

  it("accepts a non-default spacing", () => {
    expect(snapToGrid(12, 10)).toBe(10);
    expect(snapToGrid(16, 10)).toBe(20);
  });
});

describe("frameSize", () => {
  it("insets the pane by one grid cell on every side", () => {
    const size = frameSize(1600, 960);
    expect(size.frameWidth).toBe(1600 - 2 * GRID_SPACING);
    expect(size.frameHeight).toBe(960 - 2 * GRID_SPACING);
  });

  it("snaps both dimensions to a grid line even for an off-grid pane size", () => {
    const size = frameSize(1093, 777);
    expect(size.frameWidth % GRID_SPACING).toBe(0);
    expect(size.frameHeight % GRID_SPACING).toBe(0);
  });
});

describe("designViewport", () => {
  it("is always the posters' 1600px wide, as tall as the frame is at that scale", () => {
    expect(designViewport(800, 500)).toEqual({ scale: 0.5, width: 1600, height: 1000 });
    expect(designViewport(1000, 800)).toEqual({ scale: 0.625, width: 1600, height: 1280 });
  });
});

describe("posterCovers", () => {
  it("is true when the poster, drawn at the frame's width, reaches the frame's bottom", () => {
    expect(posterCovers(800, 500, 1600, 1000)).toBe(true);
    expect(posterCovers(800, 400, 1600, 1000)).toBe(true);
    expect(posterCovers(800, 600, 1600, 1000)).toBe(false);
  });
});

describe("designViewport in mobile", () => {
  it("lays the page out at the phone's own width when asked", () => {
    expect(designViewport(195, 422, MOBILE_VIEWPORT.width)).toEqual({ scale: 0.5, width: 390, height: 844 });
  });
});

describe("mobileFrameSize", () => {
  it("is the 390x844 phone (plus its 1px border) in a roomy pane, centred", () => {
    const size = mobileFrameSize(1400, 1100);
    expect(size.frameWidth).toBe(392);
    expect(size.frameHeight).toBe(846);
    expect(size.frameLeft).toBe((1400 - 392) / 2);
    expect(size.frameTop).toBe((1100 - 846) / 2);
  });

  it("keeps the phone's ratio, not the pane's", () => {
    const size = mobileFrameSize(1400, 700);
    expect(size.frameWidth / size.frameHeight).toBeCloseTo(390 / 844, 2);
  });

  it("scales down when the pane is too short, staying inside the grid inset, and never scales up", () => {
    const size = mobileFrameSize(1400, 500);
    expect(size.frameHeight).toBeLessThanOrEqual(500 - 2 * GRID_SPACING);
    expect(size.frameWidth).toBeLessThan(392);
    expect(mobileFrameSize(5000, 5000).frameWidth).toBe(392);
  });

  it("scales down for a narrow pane too", () => {
    const size = mobileFrameSize(300, 2000);
    expect(size.frameWidth).toBeLessThanOrEqual(300 - 2 * GRID_SPACING);
    expect(size.frameLeft).toBeGreaterThanOrEqual(GRID_SPACING);
  });
});
