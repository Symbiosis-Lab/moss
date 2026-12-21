import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const createSim = vi.hoisted(() => vi.fn(() => null));
vi.mock("@symbiosis-lab/moss-watercolor/engine", () => ({ createSim }));

import { createPickerSim, pickerGround } from "../create-sim";

const make = () => createPickerSim(document.createElement("canvas"), () => ({ x: 0, y: 0, w: 800, h: 600 }), 800, 600);
const lastOptions = () => (createSim.mock.calls.at(-1) as unknown as [Record<string, unknown>])[0];

describe("createPickerSim", () => {
  beforeEach(() => createSim.mockClear());
  afterEach(() => vi.restoreAllMocks());

  it("draws over a transparent ground, so the overlay's live grid shows through the middle of a leg", () => {
    make();
    expect(createSim).toHaveBeenCalledWith(expect.objectContaining({ ground: "transparent" }));
  });

  it("measures the pigment against the colour the sim is created over", () => {
    make();
    expect(lastOptions()).toHaveProperty("tint", pickerGround());
  });
});

describe("pickerGround", () => {
  afterEach(() => {
    document.getElementById("moss-preview-overlay")?.remove();
    document.documentElement.style.removeProperty("--moss-color-bg");
  });

  it("is the overlay's own background, the colour actually behind the canvas", () => {
    const overlay = Object.assign(document.createElement("div"), { id: "moss-preview-overlay" });
    overlay.style.backgroundColor = "rgb(26, 24, 22)";
    document.body.append(overlay);
    expect(pickerGround()).toBe("rgb(26, 24, 22)");
  });

  it("falls back to the page token before the overlay exists", () => {
    document.documentElement.style.setProperty("--moss-color-bg", "#faf8f5");
    expect(pickerGround()).toBe("#faf8f5");
  });
});
