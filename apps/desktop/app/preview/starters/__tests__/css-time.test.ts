import { describe, expect, it } from "vitest";
import { cssMs } from "../css-time";

describe("cssMs", () => {
  it.each([
    ["500ms", 500],
    [".5s", 500], // what the release build's minifier writes for 500ms
    ["0.36s", 360],
    ["", 400],
    ["fast", 400],
    ["0s", 400],
  ])("reads %j as %d ms", (value, ms) => {
    const el = document.createElement("div");
    document.body.appendChild(el);
    el.style.setProperty("--t", value);
    expect(cssMs(el, "--t", 400)).toBeCloseTo(ms);
    el.remove();
  });
});
