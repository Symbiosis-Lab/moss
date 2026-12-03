/**
 * How `StarterFrame` feeds the wash driver's pre-recording: when a stored
 * print could have gone stale (resize, theme flip, device toggle, a new
 * guest) it tells the driver, and it only offers available starters for
 * recording. The driver itself is faked — its own tests live beside it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WatercolorDriver, WatercolorDriverDeps } from "../watercolor/driver";

const driver = { switchTo: vi.fn(), prepare: vi.fn(), available: vi.fn(() => true), printsChanged: vi.fn(), printsStale: vi.fn(), running: vi.fn(() => false), dispose: vi.fn() } satisfies WatercolorDriver;
let driverDeps: WatercolorDriverDeps;
vi.mock("../watercolor/driver", () => ({
  createWatercolorDriver: vi.fn((_i: number, deps: WatercolorDriverDeps) => { driverDeps = deps; return driver; }),
}));

import { StarterFrame } from "../starter-frame";
import type { StarterRow } from "../../../shared/starters/starter-row";
import { createStarterStore } from "../../../shared/starters/starter-store";

const row = (id: string, available = true): StarterRow => ({ id, name: id, line: "", credit: "", available, poster_light: null, poster_dark: null });

let resizeCallback: (() => void) | null = null;

function setup(starters: StarterRow[]) {
  const preview = document.createElement("div");
  preview.className = "moss-preview-container";
  const container = document.createElement("div");
  preview.appendChild(container);
  document.body.appendChild(preview);
  const frame = new StarterFrame({
    raise: () => container,
    clear: () => container.replaceChildren(),
    onActiveTitle: () => {},
    snapshotRect: async () => { throw new Error("n/a"); },
    store: createStarterStore(),
    previewUrl: async () => null,
    previewFailed: () => {},
  });
  frame.show(starters, 0);
  return { frame, preview, container };
}

describe("StarterFrame -> wash driver pre-recording", () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { resizeCallback = cb; } observe() {} disconnect() {} });
    Object.values(driver).forEach((f) => f.mockClear());
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    document.body.innerHTML = "";
  });

  it("prepares the driver once the guests exist, and offers only available starters for recording", () => {
    driver.prepare.mockImplementationOnce(() => {
      // by the time it is asked to prepare, the guests are already there to be recorded
      expect(driverDeps.recordable()).toEqual([0, 2]);
    });
    setup([row("a"), row("b", false), row("c")]);
    expect(driver.prepare).toHaveBeenCalledTimes(1);
  });

  it("tells the driver its prints went stale when the theme flips, not when it is set to what it already is", () => {
    const { frame } = setup([row("a"), row("b")]);
    driver.printsStale.mockClear();
    frame.setTheme(false);
    expect(driver.printsStale).not.toHaveBeenCalled();
    frame.setTheme(true);
    expect(driver.printsStale).toHaveBeenCalledTimes(1);
  });

  it("tells the driver its prints went stale when the frame is resized, not when a resize callback changes nothing", () => {
    const { container } = setup([row("a"), row("b")]);
    driver.printsStale.mockClear();
    resizeCallback!();
    expect(driver.printsStale).not.toHaveBeenCalled();
    Object.defineProperty(container, "clientWidth", { value: 700, configurable: true });
    resizeCallback!();
    expect(driver.printsStale).toHaveBeenCalledTimes(1);
  });

  it("tells the driver its prints went stale when the device mode toggles, not on an unrelated class", async () => {
    const { preview } = setup([row("a"), row("b")]);
    driver.printsStale.mockClear();
    preview.classList.add("loading");
    await Promise.resolve();
    expect(driver.printsStale).not.toHaveBeenCalled();
    preview.classList.add("mobile-mode");
    await Promise.resolve();
    expect(driver.printsStale).toHaveBeenCalledTimes(1);
  });

  it("tells the driver when a guest outside the preload window appears", () => {
    const { frame } = setup([row("a"), row("b")]);
    driver.printsChanged.mockClear();
    driver.printsStale.mockClear();
    frame.switchTo(1); // already exists: no new guest
    expect(driver.printsChanged).not.toHaveBeenCalled();
    frame.switchTo(7); // a new guest
    expect(driver.printsChanged).toHaveBeenCalled();
    expect(driver.printsStale).not.toHaveBeenCalled(); // a new guest leaves a playing leg's prints alone
  });
});
