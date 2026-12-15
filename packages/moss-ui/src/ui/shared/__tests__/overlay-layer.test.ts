// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { placeOverlay } from "../overlay-layer";

afterEach(() => vi.unstubAllGlobals());

it("a settled overlay is not written again, and a stopped one no longer follows", () => {
  let resized = () => {};
  const disconnect = vi.fn();
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { resized = callback; }
    observe() {}
    disconnect = disconnect;
  });
  const el = document.createElement("div");
  let width = 100;
  Object.defineProperty(el, "offsetWidth", { get: () => width });
  const onPlaced = vi.fn();
  const placed = placeOverlay(el, () => new DOMRect(500, 100, 20, 20), "left", { onPlaced });
  expect(el.style.left).toBe("392px");

  resized();
  resized();
  expect(onPlaced).toHaveBeenCalledTimes(1);

  width = 200;
  resized();
  expect(el.style.left).toBe("292px");

  placed.stop();
  expect(disconnect).toHaveBeenCalled();
  width = 300;
  window.dispatchEvent(new Event("resize"));
  expect(el.style.left).toBe("292px");
});
