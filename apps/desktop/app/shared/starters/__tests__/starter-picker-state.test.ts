import { describe, expect, it } from "vitest";
import { stepStarterPicker, type StarterPickerState } from "../starter-picker-state";

const COUNT = 4;
const start = (previewed = 0, selected = previewed): StarterPickerState => ({ previewed, selected });

describe("Hover", () => {
  it("moves previewed to the hovered index", () => {
    const state = stepStarterPicker(start(0), { type: "Hover", index: 2 }, COUNT);
    expect(state).toEqual({ previewed: 2, selected: 0 });
  });

  it("is a no-op when hovering the already-previewed card", () => {
    const state = start(1);
    expect(stepStarterPicker(state, { type: "Hover", index: 1 }, COUNT)).toBe(state);
  });

  it("does not touch an existing selection", () => {
    const state = stepStarterPicker(start(1, 1), { type: "Hover", index: 3 }, COUNT);
    expect(state).toEqual({ previewed: 3, selected: 1 });
  });
});

describe("Leave", () => {
  it("snaps previewed back to the selected card", () => {
    const state = stepStarterPicker(start(3, 1), { type: "Leave" }, COUNT);
    expect(state).toEqual({ previewed: 1, selected: 1 });
  });

  // Ablated: dropping `select`'s same-index guard makes this return a
  // fresh object every time, which is harmless for the value here but would
  // defeat a caller that skips repainting on reference equality (the
  // controller's hover/leave paint does exactly that).
  it("is a no-op when already previewing the selected card", () => {
    const state = start(1, 1);
    expect(stepStarterPicker(state, { type: "Leave" }, COUNT)).toBe(state);
  });
});

describe("Select", () => {
  it("commits the clicked index as both previewed and selected", () => {
    const state = stepStarterPicker(start(0), { type: "Select", index: 2 }, COUNT);
    expect(state).toEqual({ previewed: 2, selected: 2 });
  });

  it("re-selecting a different card moves both fields together", () => {
    const state = stepStarterPicker(start(2, 2), { type: "Select", index: 0 }, COUNT);
    expect(state).toEqual({ previewed: 0, selected: 0 });
  });
});

describe("ArrowDown / ArrowUp", () => {
  it("selects the card one step on, so the button uses the starter on screen", () => {
    expect(stepStarterPicker(start(1), { type: "ArrowDown" }, COUNT)).toEqual({ previewed: 2, selected: 2 });
    expect(stepStarterPicker(start(1), { type: "ArrowUp" }, COUNT)).toEqual({ previewed: 0, selected: 0 });
  });

  it("clamps at the last index instead of wrapping", () => {
    const state = start(COUNT - 1);
    expect(stepStarterPicker(state, { type: "ArrowDown" }, COUNT)).toBe(state);
  });

  it("at the last card, selects it when only a hover had brought it on screen", () => {
    expect(stepStarterPicker(start(COUNT - 1, 0), { type: "ArrowDown" }, COUNT)).toEqual({ previewed: COUNT - 1, selected: COUNT - 1 });
  });

  it("clamps at index 0 instead of wrapping", () => {
    const state = start(0);
    expect(stepStarterPicker(state, { type: "ArrowUp" }, COUNT)).toBe(state);
  });

  it("does not skip an unavailable card — the reducer is availability-blind", () => {
    // Arrow keys move exactly one step regardless of which starters are
    // available; the caller decides whether to build a live preview for
    // wherever that lands, the reducer just does the arithmetic.
    expect(stepStarterPicker(start(0), { type: "ArrowDown" }, COUNT)).toEqual({ previewed: 1, selected: 1 });
  });
});
