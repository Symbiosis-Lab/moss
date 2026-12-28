// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { elementAnchor, placeOverlay } from "../overlay-layer";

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

it.each([
  ["repainted away", (anchor: HTMLElement) => anchor.remove()],
  ["hid", (anchor: HTMLElement) => { anchor.style.display = "none"; }],
])("an overlay stays by the last place of an anchor its surface %s", (_, lose) => {
  const anchor = document.body.appendChild(document.createElement("button"));
  anchor.getBoundingClientRect = () => anchor.isConnected && !anchor.style.display ? new DOMRect(300, 100, 20, 20) : new DOMRect();
  const el = document.createElement("div");
  const placed = placeOverlay(el, elementAnchor(anchor), "bottom", { align: "start", gap: 4 });
  lose(anchor);
  placed.update();
  expect([el.style.left, el.style.top]).toEqual(["300px", "124px"]);
  placed.stop();
  anchor.remove();
});
