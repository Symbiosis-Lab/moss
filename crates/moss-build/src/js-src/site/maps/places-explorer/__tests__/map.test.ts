/**
 * Tests for map.ts's own camera clamp — the one shared re-clamp every
 * camera change passes through in `applyCamera`, covering what a module
 * test of `camera.ts`'s pure `clampCamera` cannot: the clamp's ceiling
 * argument is recomputed from the LIVE camera on every call
 * (`currentMaxZoom`, which reads `tileLayer.hasCellAt`), so only a
 * real mount can show what happens when that ceiling changes out from
 * under an in-flight gesture.
 */
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { FIT, EDGE_FADE } from "./explorer-fit";
import "./armed-timers";
import { coverCamera, detailMaxZoom, openingMaxZoom, resizeCamera, screenScale, tileDetailMaxZoom, worldCleanMaxZoom, worldToScreen } from "../camera";
import { cellsCoveringView, TileLayer, tileCellBounds, tilesForView } from "../tiles";
import { mountPlacesMap } from "../map";
import { project, WORLD_WIDTH } from "../projection";
import { readUrlState } from "../state";
import type { LabelsData, Place, Work } from "../types";

const raster = vi.hoisted(() => ({
  rasterizeOrFallback: vi.fn(),
  restore: () => {},
}));
vi.mock("../raster", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../raster")>();
  raster.rasterizeOrFallback.mockImplementation(actual.rasterizeOrFallback);
  raster.restore = () => raster.rasterizeOrFallback.mockImplementation(actual.rasterizeOrFallback);
  return { ...actual, rasterizeOrFallback: raster.rasterizeOrFallback };
});

const WORLD_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 842.035025 480"></svg>';
const VIEWPORT = { width: 800, height: 500 };
// Lng 20..30, lat 10..20 — a tile cell nowhere near the world-centre corner
// the initial cover camera starts at, so zooming toward its centre is a
// real camera move, not a zoom-in-place.
const TILE_CELL: [number, number] = [20, 10];

/** The tile grid every mount here passes (`tileColumns`, `tileRows`). */
const GRID = { columns: 36, rows: 18, edgeFade: EDGE_FADE };

/** Each place's own cell and its eight neighbours. */
function neighbourhoodCells(places: Array<{ lat: number; lng: number }>): Array<[number, number]> {
  const cells = new Map<string, [number, number]>();
  for (const { lat, lng } of places) {
    const [cx, cy] = [Math.floor(((lng + 180) / 360) * GRID.columns), Math.floor(((lat + 90) / 180) * GRID.rows)];
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        const [x, y] = [cx + dx, cy + dy];
        if (x >= 0 && x < GRID.columns && y >= 0 && y < GRID.rows) cells.set(`${x},${y}`, [x, y]);
      }
    }
  }
  return [...cells.values()];
}

/** Lets the opening fit's tile wait resolve and the deeper fit apply. */
const settle = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };

beforeEach(() => {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
    width: VIEWPORT.width, height: VIEWPORT.height, top: 0, left: 0, right: VIEWPORT.width, bottom: VIEWPORT.height, x: 0, y: 0, toJSON() {},
  } as DOMRect);
  // No real tile SVG is needed — only `hasCellAt` (pure geometry) is
  // under test here, never a loaded tile element — so a rejected fetch is
  // fine; `TileLayer.render` already catches it into "failed".
  vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new Error("no network in tests"))));
  history.replaceState(null, "", "/places/");
});


afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  raster.restore();
  history.replaceState(null, "", "/places/");
});

/** Dispatch a ctrl-wheel zoom-in at a FIXED screen point, so repeated calls keep converging the camera toward the same world point under it (the real gesture a reader holding the cursor still over a cell while scrolling produces). */
function wheelZoomIn(viewportEl: HTMLElement, clientX: number, clientY: number, times: number): void {
  for (let i = 0; i < times; i++) {
    viewportEl.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, deltaY: -100, clientX, clientY, bubbles: true, cancelable: true }));
  }
}

function keyboardPan(viewportEl: HTMLElement, key: string, times: number): void {
  for (let i = 0; i < times; i++) {
    viewportEl.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey: true, bubbles: true, cancelable: true }));
  }
}

describe("mountPlacesMap — embed seams", () => {
  const PLACES = {
    works: [
      { id: "w1", title: "W1", byline: [], authors: [], companions: [], places: ["p1"], date: "2024-01-01", description: "", cover: null, url: "/w1/" },
      { id: "w2", title: "W2", byline: [], authors: [], companions: [], places: ["p1"], date: "2024-01-02", description: "", cover: null, url: "/w2/" },
    ],
    places: [{ id: "p1", name: "P1", lat: 10, lng: 10, precision: "city", parent: null }],
  } as any;

  function mount(places: any = PLACES, tileCells: Array<[number, number]> = []) {
    const figure = document.createElement("figure");
    document.body.append(figure);
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG,
      tilesBaseUrl: "/_moss/map.abc/",
      tileCells,
      tileK: 4,
      tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places,
      lang: "en",
    })!;
    return { figure, controller };
  }

  test("the live map is no longer one picture to assistive tech", () => {
    const figure = document.createElement("figure");
    figure.setAttribute("role", "img");
    figure.setAttribute("aria-label", "Map of places");
    document.body.append(figure);
    mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: [], tileK: 4,
      tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places: PLACES, lang: "en",
    });
    expect(figure.hasAttribute("role")).toBe(false);
    expect(figure.hasAttribute("aria-label")).toBe(false);
    const viewport = figure.querySelector('[role="application"]');
    expect(viewport?.getAttribute("aria-label")).toBe("Map of places");
    expect(viewport?.getAttribute("aria-description")).toBeTruthy();
  });

  test("world-only initial paint waits for a current-size bake after a viewport resize", async () => {
    let viewport = { ...VIEWPORT };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(() => ({
      width: viewport.width, height: viewport.height, top: 0, left: 0,
      right: viewport.width, bottom: viewport.height, x: 0, y: 0, toJSON() {},
    } as DOMRect));
    const pending: Array<(surface: { el: HTMLCanvasElement | SVGSVGElement; release: () => void }) => void> = [];
    raster.rasterizeOrFallback.mockImplementation(() => new Promise((resolve) => pending.push(resolve)));
    const { controller } = mount();
    let ready = false;
    const waiting = controller.waitForInitialPaint().then((result) => { ready = result; });
    await vi.waitFor(() => expect(pending).toHaveLength(1));

    viewport = { width: 1600, height: 500 };
    pending[0]!({ el: document.createElement("canvas"), release: vi.fn() });
    await vi.waitFor(() => expect(pending).toHaveLength(2));
    expect(ready).toBe(false);
    pending[1]!({ el: document.createElement("canvas"), release: vi.fn() });
    await waiting;
    expect(ready).toBe(true);
  });

  test("initial paint can hand off on complete regional coverage while the world bake continues", async () => {
    raster.rasterizeOrFallback.mockImplementation(() => new Promise(() => {}));
    vi.spyOn(TileLayer.prototype, "hasOpaqueViewportCoverage").mockReturnValue(true);
    const { controller } = mount();
    await expect(controller.waitForInitialPaint()).resolves.toBe(true);
    expect(raster.rasterizeOrFallback).toHaveBeenCalled();
  });

  test.each([1.29, 1.44, 1.6])("world-resolution frame at zoom %s does not wait for regional detail", async (zoom) => {
    const center = project(15, 25);
    history.replaceState(null, "", `/places/?p=patterson&z=${zoom}&x=${center.x}&y=${center.y}`);
    vi.stubGlobal("fetch", vi.fn(() => new Promise(() => {})));
    raster.rasterizeOrFallback.mockImplementation(async () => ({ el: document.createElement("canvas"), release: () => {} }));
    const figure = document.createElement("figure");
    document.body.append(figure);
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: [TILE_CELL],
      tileK: 4, tileOrigins: { "20,10": [0, 0] }, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places: PLACES, lang: "en",
    })!;
    let ready = false;
    void controller.waitForInitialPaint().then((result) => { ready = result; });
    await vi.waitFor(() => expect(ready).toBe(true));
    expect(fetch).toHaveBeenCalled();
  });

  test.each([
    { width: 360, height: 240, zoom: 12 },
    { width: 800, height: 500, zoom: 4 },
  ])("ready frame retains regional resolution at $width×$height and zoom $zoom", async ({ width, height, zoom }) => {
    const viewport = { width, height };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(rect(0, 0, width, height));
    vi.stubGlobal("devicePixelRatio", 2);
    raster.rasterizeOrFallback.mockImplementation(async (_markup, _fallback, pixelWidth, pixelHeight) => {
      const canvas = document.createElement("canvas");
      canvas.width = Math.ceil(pixelWidth);
      canvas.height = Math.ceil(pixelHeight);
      return { el: canvas, release: () => {} };
    });
    const center = project(15, 25);
    history.replaceState(null, "", `/places/?p=patterson&z=${zoom}&x=${center.x}&y=${center.y}`);
    const cells: Array<[number, number]> = [];
    const origins: Record<string, [number, number]> = {};
    const assets = new Map<string, string>();
    for (let y = 7; y <= 13; y++) {
      for (let x = 17; x <= 23; x++) {
        const bounds = tileCellBounds(x, y);
        const origin: [number, number] = [Math.floor(bounds.minX * 4) - 8, Math.floor(bounds.minY * 4) - 8];
        const w = Math.ceil(bounds.maxX * 4) - origin[0] + 8;
        const h = Math.ceil(bounds.maxY * 4) - origin[1] + 8;
        cells.push([x, y]);
        origins[`${x},${y}`] = origin;
        assets.set(`/_moss/map.abc/tile-${x}-${y}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><path d="M0 0h${w}v${h}H0Z"/></svg>`);
      }
    }
    vi.stubGlobal("fetch", vi.fn(async (url: string) => ({ ok: assets.has(url), text: async () => assets.get(url) ?? "" })));
    const figure = document.createElement("figure");
    document.body.append(figure);
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: cells,
      tileK: 4, tileOrigins: origins, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places: PLACES, lang: "en",
    })!;

    async function expectSharpReadyFrame() {
      await expect(controller.waitForInitialPaint()).resolves.toBe(true);
      const camera = readUrlState().camera!;
      const world = figure.querySelector<HTMLElement>(".moss-places-world")!;
      const backing = world.querySelector<HTMLCanvasElement>(".moss-places-world-surface")!;
      const requiredWorldPixels = parseFloat(world.style.width) * camera.zoom * 2;
      // The capped world cannot supply this frame's density by itself.
      expect(requiredWorldPixels / backing.width).toBeGreaterThan(1.3);
      const tiles = figure.querySelector<HTMLElement>(".moss-places-tiles")!;
      expect(Number(tiles.style.getPropertyValue("--moss-place-tile-opacity"))).toBe(1);
      const visible = tilesForView(cells, camera, viewport, 0);
      expect(visible.length).toBeGreaterThan(0);
      for (const [x, y] of visible) {
        const tile = tiles.querySelector<HTMLElement>(`[data-moss-places-tile="${x},${y}"]`);
        expect(tile, `visible cell ${x},${y}`).not.toBeNull();
        const canvas = tile!.querySelector<HTMLCanvasElement>(":scope > :not(.moss-places-tile-flat)")!;
        expect(canvas.tagName).toBe("CANVAS");
        const requiredPixels = parseFloat(tile!.style.width) * screenScale(camera, viewport) / 4 * 2;
        expect(requiredPixels / canvas.width).toBeLessThanOrEqual(1.3);
      }
    }
    expect(readUrlState().camera!.zoom).toBe(zoom);
    await expectSharpReadyFrame();
    figure.querySelector<HTMLElement>('[data-control="zoom-in"]')!.click();
    await expectSharpReadyFrame();
  });

  /** The tiles under the opening view decode: a fetch that never settles keeps every cell in the manifest. */
  function tilesDecode(): void {
    vi.stubGlobal("fetch", vi.fn(() => new Promise(() => {})));
    vi.spyOn(TileLayer.prototype, "waitForVisibleTiles").mockResolvedValue("ready");
  }

  test("places within one region open fitted to them, and Fit all places returns to that view", async () => {
    // Three stations a few degrees apart: the whole-world cover view would draw them as one dot.
    const region = {
      works: ["a", "b", "c"].map((id, i) => ({ ...PLACES.works[0], id, places: [`r${i}`], url: `/${id}/` })),
      places: [[35.7, 139.7], [35.0, 137.0], [34.9, 135.7]].map(([lat, lng], i) => ({ id: `r${i}`, name: `R${i}`, lat, lng, precision: "city", parent: null })),
    };
    tilesDecode();
    const { figure } = mount(region, neighbourhoodCells(region.places));
    await settle();
    const cover = coverCamera([], VIEWPORT);
    const opened = readUrlState().camera!;
    expect(opened.zoom).toBeGreaterThan(cover.zoom * 4);
    for (const place of region.places) {
      const screen = worldToScreen(project(place.lat, place.lng), opened, VIEWPORT);
      expect(screen.x).toBeGreaterThan(0);
      expect(screen.x).toBeLessThan(VIEWPORT.width);
      expect(screen.y).toBeGreaterThan(0);
      expect(screen.y).toBeLessThan(VIEWPORT.height);
    }

    figure.querySelector<HTMLElement>('[data-control="zoom-out"]')!.click();
    figure.querySelector<HTMLElement>('[data-control="zoom-out"]')!.click();
    expect(readUrlState().camera!.zoom).toBeLessThan(opened.zoom);
    figure.querySelector<HTMLElement>('[data-control="reset"]')!.click();
    await settle();
    expect(readUrlState().camera!.zoom).toBeCloseTo(opened.zoom, 2);
  });

  test("a region's scope opens fitted to its places where the site's cells cover their neighbourhood", async () => {
    const cities = [[51.34, 12.37], [51.05, 13.74], [50.83, 12.92]];
    const region = {
      works: cities.map((_, i) => ({ ...PLACES.works[0], id: `w${i}`, places: [`c${i}`], url: `/w${i}/` })),
      places: [
        { id: "region", name: "Region", precision: "region", parent: null },
        ...cities.map(([lat, lng], i) => ({ id: `c${i}`, name: `C${i}`, lat, lng, precision: "city", parent: "region" })),
      ],
    };
    history.replaceState(null, "", "/places/?place=region");
    tilesDecode();
    mount(region, neighbourhoodCells(cities.map(([lat, lng]) => ({ lat, lng }))));
    await settle();
    const camera = readUrlState().camera!;
    expect(camera.zoom).toBeGreaterThan(worldCleanMaxZoom(VIEWPORT) * 4);
    for (const [lat, lng] of cities) {
      const at = worldToScreen(project(lat, lng), camera, VIEWPORT);
      expect(at.x > 0 && at.x < VIEWPORT.width && at.y > 0 && at.y < VIEWPORT.height).toBe(true);
    }
  });

  test("a region with bounds opens on them, closer than the places' own span", async () => {
    const town = { id: "town", name: "Town", lat: 51.05, lng: 13.74, precision: "city", parent: "region" };
    const region = (bounds?: number[]) => ({
      works: [{ ...PLACES.works[0], id: "w", places: ["town"], url: "/w/" }],
      places: [{ id: "region", name: "Region", precision: "region", parent: null, bounds }, town],
    });
    const opened = async (bounds?: number[]) => {
      history.replaceState(null, "", "/places/?place=region");
      tilesDecode();
      mount(region(bounds), neighbourhoodCells([town]));
      await settle();
      return readUrlState().camera!;
    };
    const ofPlaces = await opened();
    const ofBounds = await opened([11.87, 50.17, 15.04, 51.69]);
    expect(ofBounds.zoom).toBeGreaterThan(ofPlaces.zoom * 1.5);
    for (const [lat, lng] of [[50.17, 11.87], [51.69, 15.04]]) {
      const at = worldToScreen(project(lat, lng), ofBounds, VIEWPORT);
      expect(at.x > 0 && at.x < VIEWPORT.width && at.y > 0 && at.y < VIEWPORT.height).toBe(true);
    }
  });

  test("places on opposite sides of the globe open on the cover view, and Fit all places returns to it", () => {
    // Three works in one place and one an ocean away: the cover view pans to the dense side, where a bounds-centred fit would sit in the middle.
    const spread = {
      works: ["a", "b", "c", "d"].map((id, i) => ({ ...PLACES.works[0], id, places: [i < 3 ? "s0" : "s1"], url: `/${id}/` })),
      places: [[0, 160], [0, -170]].map(([lat, lng], i) => ({ id: `s${i}`, name: `S${i}`, lat, lng, precision: "city", parent: null })),
    };
    const { figure } = mount(spread);
    // The cover view pans east, toward the three works; a fit centred on the bounds would sit west of the middle.
    const opened = readUrlState().camera!;
    expect(opened.x).toBeGreaterThan(WORLD_WIDTH / 2);

    figure.querySelector<HTMLElement>('[data-control="zoom-in"]')!.click();
    expect(readUrlState().camera!.zoom).toBeGreaterThan(opened.zoom);
    figure.querySelector<HTMLElement>('[data-control="reset"]')!.click();
    const reset = readUrlState().camera!;
    expect(reset.zoom).toBeCloseTo(opened.zoom, 5);
    expect(reset.x).toBeCloseTo(opened.x, 1);
  });

  test("reset stays out of sight at the opening view when the card row grows after the fit", () => {
    const { figure } = mount();
    const reset = figure.querySelector<HTMLElement>('[data-control="reset"]')!;
    expect(reset.hidden).toBe(true);

    // The cards' covers load and the row grows into the bottom of the map; nothing moves the camera.
    const rect = (y: number, height: number) => ({ x: 0, y, width: height ? VIEWPORT.width : 0, height, top: y, left: 0, right: VIEWPORT.width, bottom: y + height, toJSON() {} }) as DOMRect;
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (this.parentElement?.classList.contains("moss-places-cards")) return rect(340, 160);
      if (this.closest(".moss-places-controls, .moss-places-chip")) return rect(0, 0);
      return rect(0, VIEWPORT.height);
    });
    window.dispatchEvent(new Event("resize"));
    expect(reset.hidden).toBe(true);

    figure.querySelector<HTMLElement>('[data-control="zoom-in"]')!.click();
    expect(reset.hidden).toBe(false);
  });

  test("a lone place opens at a regional zoom, not the deepest one", async () => {
    tilesDecode();
    mount(PLACES, neighbourhoodCells(PLACES.places));
    await settle();
    const opened = readUrlState().camera!;
    expect(opened.zoom).toBeLessThan(tileDetailMaxZoom(VIEWPORT));
    expect(opened.zoom).toBeGreaterThan(coverCamera([], VIEWPORT).zoom * 4);
  });

  test("camera paint coalesces while wheel input keeps the final camera", () => {
    vi.useFakeTimers();
    try {
      const frames: FrameRequestCallback[] = [];
      const request = vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
        frames.push(callback);
        return frames.length;
      });
      // Places spread across the globe: a lone place would open fitted at the zoom ceiling, where a wheel zoom-in changes nothing.
      const spread = {
        works: [...PLACES.works, { ...PLACES.works[0], id: "w3", places: ["p2"], url: "/w3/" }],
        places: [...PLACES.places, { id: "p2", name: "P2", lat: -30, lng: 150, precision: "city", parent: null }],
      };
      const { figure, controller } = mount(spread);
      request.mockClear();
      frames.length = 0;
      const world = figure.querySelector<HTMLElement>(".moss-places-world")!;
      const before = world.style.transform;
      const beforeZoom = readUrlState().camera!.zoom;
      for (let i = 0; i < 10; i++) {
        controller.viewportEl.dispatchEvent(new WheelEvent("wheel", { deltaY: -10, clientX: 400, clientY: 250, cancelable: true }));
      }
      expect(request).toHaveBeenCalledTimes(1);
      expect(world.style.transform).toBe(before);
      frames[0](16);
      expect(world.style.transform).not.toBe(before);
      expect(readUrlState().camera!.zoom).toBe(beforeZoom);
      vi.advanceTimersByTime(120);
      expect(readUrlState().camera!.zoom).toBeCloseTo(beforeZoom * 1.08, 2);
      expect(world.hasAttribute("data-gesture")).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  test("pointerup paints the final pan immediately and cancels its queued frame", () => {
    vi.spyOn(window, "requestAnimationFrame").mockReturnValue(42);
    const cancel = vi.spyOn(window, "cancelAnimationFrame");
    const { figure, controller } = mount();
    const viewport = controller.viewportEl;
    viewport.setPointerCapture = vi.fn();
    const world = figure.querySelector<HTMLElement>(".moss-places-world")!;
    const before = world.style.transform;
    const send = (type: string, clientX: number) => {
      const event = new MouseEvent(type, { clientX, clientY: 250, button: 0, bubbles: true });
      Object.defineProperties(event, { pointerId: { value: 1 }, pointerType: { value: "mouse" } });
      viewport.dispatchEvent(event);
    };
    send("pointerdown", 400);
    send("pointermove", 460);
    expect(world.style.transform).toBe(before);
    send("pointerup", 460);
    expect(world.style.transform).not.toBe(before);
    expect(cancel).toHaveBeenCalledWith(42);
    expect(world.hasAttribute("data-gesture")).toBe(false);
  });

  test("setCurrentArticle drops that work's own card from the row without touching its marker selection", () => {
    history.replaceState(null, "", "/places/?article=w1");
    const { figure, controller } = mount();
    controller.setCurrentArticle("w1");
    const cardIds = [...figure.querySelectorAll("[data-work-id]")].map((el) => el.getAttribute("data-work-id"));
    expect(cardIds).not.toContain("w1");
    expect(cardIds).toContain("w2");
    const marker = figure.querySelector('[data-selected="true"]');
    expect(marker).not.toBeNull();
  });

  test("setCurrentArticle(null) restores the work's card", () => {
    history.replaceState(null, "", "/places/?article=w1");
    const { figure, controller } = mount();
    controller.setCurrentArticle("w1");
    controller.setCurrentArticle(null);
    const cardIds = [...figure.querySelectorAll("[data-work-id]")].map((el) => el.getAttribute("data-work-id"));
    expect(cardIds).toContain("w1");
  });

  test("the current article stays off the row after widening scope — in both modes", () => {
    history.replaceState(null, "", "/places/?article=w1&embed=1");
    const { figure, controller } = mount();
    controller.setCurrentArticle("w1");
    controller.setScope({ kind: "all" });
    const cardIds = [...figure.querySelectorAll("[data-work-id]")].map((el) => el.getAttribute("data-work-id"));
    expect(cardIds).not.toContain("w1");
  });

  test("an article mounted into a 0x0 frame is framed on the work once the frame gets a real size", () => {
    history.replaceState(null, "", "/places/?article=w1");
    const rect = (w: number, h: number) =>
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        width: w, height: h, top: 0, left: 0, right: w, bottom: h, x: 0, y: 0, toJSON() {},
      } as DOMRect);
    let onResize: () => void = () => {};
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { onResize = cb; } observe() {} disconnect() {} });
    rect(0, 0);
    mount();
    rect(346, 231);
    onResize();
    const camera = readUrlState().camera!;
    expect(camera.zoom).toBeGreaterThan(coverCamera([], { width: 346, height: 231 }).zoom * 3);
  });

  test("leaving All articles re-fits the article to the frame it is resized to afterwards, not the fullscreen scale", () => {
    history.replaceState(null, "", "/places/?article=w1&embed=1");
    const size = (w: number, h: number) =>
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        width: w, height: h, top: 0, left: 0, right: w, bottom: h, x: 0, y: 0, toJSON() {},
      } as DOMRect);
    let onResize: () => void = () => {};
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { onResize = cb; } observe() {} disconnect() {} });
    // Two places far enough apart that the fit is bound by the frame, not by the zoom ceiling.
    const twoPlaces = {
      works: [{ ...PLACES.works[0], places: ["p1", "p2"] }, PLACES.works[1]],
      places: [...PLACES.places, { id: "p2", name: "P2", lat: 40, lng: 60, precision: "city", parent: null }],
    };
    size(1440, 900);
    const { controller } = mount(twoPlaces);
    controller.setScope({ kind: "article", id: "w1" });
    controller.setCurrentArticle("w1");
    controller.setArticleMode(false);
    // The collapse message arrives while the frame is still fullscreen-sized; the host resizes it afterwards.
    controller.setArticleMode(true);
    size(346, 231);
    onResize();
    const fresh = coverCamera([], { width: 346, height: 231 });
    const camera = readUrlState().camera!;
    expect(camera.zoom).toBeGreaterThan(fresh.zoom);
    // The same camera a page that mounted at the small size would have.
    document.body.innerHTML = "";
    history.replaceState(null, "", "/places/?article=w1");
    mount(twoPlaces);
    expect(camera.zoom).toBeCloseTo(readUrlState().camera!.zoom, 5);
  });

  test("switching to This article by the chip keeps the reader's pan and zoom through the next resize", () => {
    history.replaceState(null, "", "/places/?article=w1&embed=1");
    const size = (w: number, h: number) =>
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        width: w, height: h, top: 0, left: 0, right: w, bottom: h, x: 0, y: 0, toJSON() {},
      } as DOMRect);
    let onResize: () => void = () => {};
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { onResize = cb; } observe() {} disconnect() {} });
    size(800, 500);
    const { controller } = mount();
    controller.setCurrentArticle("w1");
    controller.setArticleMode(false);
    document.querySelector<HTMLElement>('.moss-places-chip [data-scope="article"]')!.click();
    keyboardPan(controller.viewportEl, "ArrowRight", 3);
    const before = readUrlState().camera!;
    size(700, 500);
    onResize();
    const after = readUrlState().camera!;
    const expected = resizeCamera(before, { width: 800, height: 500 }, { width: 700, height: 500 });
    expect(after.zoom).toBeCloseTo(expected.zoom, 1);
    expect(after.x).toBeCloseTo(expected.x, 0);
    expect(after.y).toBeCloseTo(expected.y, 0);
  });

  test("the saved All articles view comes back at the same scale after the viewport changed size in between", () => {
    history.replaceState(null, "", "/places/?article=w1&embed=1&p=patterson&z=3&x=400&y=200");
    const size = (w: number, h: number) =>
      vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
        width: w, height: h, top: 0, left: 0, right: w, bottom: h, x: 0, y: 0, toJSON() {},
      } as DOMRect);
    size(1440, 900);
    const { controller } = mount();
    controller.setCurrentArticle("w1");
    controller.setArticleMode(true);
    size(800, 500);
    controller.setArticleMode(false);
    const expected = resizeCamera({ x: 400, y: 200, zoom: 3 }, { width: 1440, height: 900 }, { width: 800, height: 500 });
    expect(readUrlState().camera!.zoom).toBeCloseTo(expected.zoom, 1);
  });

  test("the card row counts a work as in view when only a later place of it is", () => {
    vi.useFakeTimers();
    const twoPlaces = {
      works: [{ ...PLACES.works[0], places: ["p1", "p2"] }],
      places: [...PLACES.places, { id: "p2", name: "P2", lat: 40, lng: 60, precision: "city", parent: null }],
    };
    history.replaceState(null, "", "/places/");
    const { figure, controller } = mount(twoPlaces, neighbourhoodCells(twoPlaces.places));
    controller.setScope({ kind: "article", id: "w1" });
    const camera = readUrlState().camera!;
    const second = worldToScreen(project(40, 60), camera, VIEWPORT);
    wheelZoomIn(controller.viewportEl, second.x, second.y, 40);
    vi.advanceTimersByTime(1000);
    // The work's first place has scrolled out; only its second is in view.
    const first = worldToScreen(project(10, 10), readUrlState().camera!, VIEWPORT);
    expect(first.x < -22 || first.x > VIEWPORT.width + 22 || first.y < -22 || first.y > VIEWPORT.height + 22).toBe(true);
    expect(figure.querySelector('[data-work-id="w1"]')).not.toBeNull();
    vi.useRealTimers();
  });

  test("a re-fit for clipped scope points stops at the world's clean depth where no cell covers them, wherever the camera was", () => {
    const far = {
      works: [{ ...PLACES.works[0], places: ["p2"] }],
      places: [{ id: "p2", name: "P2", lat: -20, lng: 100, precision: "city", parent: null }],
    };
    // The camera starts deep over the site's one cell, far from the scope's place.
    const cell = tileCellBounds(19, 10);
    history.replaceState(null, "", `/places/?place=p2&p=patterson&z=3&x=${(cell.minX + cell.maxX) / 2}&y=${(cell.minY + cell.maxY) / 2}`);
    const { controller } = mount(far, [[19, 10]]);
    controller.refitScopeIfClipped();
    const camera = readUrlState().camera!;
    const screen = worldToScreen(project(-20, 100), camera, VIEWPORT);
    expect(screen.x > 0 && screen.x < VIEWPORT.width && screen.y > 0 && screen.y < VIEWPORT.height).toBe(true);
    expect(camera.zoom).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
  });

  test("a ring opened where the site's cells do not cover the frame steps back to the world's clean depth", () => {
    const together = { works: [PLACES.works[0], PLACES.works[1]], places: PLACES.places };
    const point = project(10, 10);
    history.replaceState(null, "", `/places/?p=patterson&z=6&x=${point.x}&y=${point.y}`);
    // Only the place's own cell: a 6x frame around it is mostly world layer.
    const { figure } = mount(together, [[19, 10]]);
    expect(readUrlState().camera!.zoom).toBeCloseTo(6, 2);
    figure.querySelector<HTMLElement>('.moss-places-marker[data-count="2"]')!.click();
    expect(readUrlState().camera!.zoom).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
  });

  test("selecting a card highlights its work and writes the article but leaves the camera where it was", () => {
    const point = project(10, 10);
    history.replaceState(null, "", `/places/?p=patterson&z=6&x=${point.x}&y=${point.y}`);
    const { figure } = mount();
    Element.prototype.scrollIntoView = vi.fn();
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    const before = readUrlState().camera!;
    figure.querySelector<HTMLElement>('.moss-places-cards [data-work-id="w1"] .moss-places-card-select')!.click();
    const after = readUrlState();
    expect(after.articleId).toBe("w1");
    expect(after.camera).toEqual(before);
  });

  test("refitScopeIfClipped re-fits the camera when the scope's own points fall outside a new, much narrower viewport", () => {
    history.replaceState(null, "", "/places/?place=p1");
    const { controller } = mount();
    // Shrink the viewport drastically (the embed's own collapse) and move
    // the camera off to a corner that leaves p1's marker far outside the
    // new frame — the shape of damage an aspect-ratio-changing resize can
    // do that the ordinary re-clamp (same centre, new ceiling) does not fix.
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
      width: 160, height: 120, top: 0, left: 0, right: 160, bottom: 120, x: 0, y: 0, toJSON() {},
    } as DOMRect);
    controller.refitScopeIfClipped();
    const after = readUrlState();
    expect(after.camera).not.toBeNull();
    // A successful re-fit lands the camera back near p1's own projected
    // point (lat 10, lng 10) rather than wherever the pre-shrink camera sat.
    const p1 = project(10, 10);
    expect(after.camera!.x).toBeCloseTo(p1.x, 0);
    expect(after.camera!.y).toBeCloseTo(p1.y, 0);
  });
});

describe("mountPlacesMap — a work's fit ceiling follows tile coverage", () => {
  const PLACES = {
    works: [{ id: "w1", title: "W1", byline: [], authors: [], companions: [], places: ["p1"], date: "2024-01-01", description: "", cover: null, url: "/w1/" }],
    places: [{ id: "p1", name: "P1", lat: 15, lng: 25, precision: "city", parent: null }],
  } as any;
  function fitZoom(tileCells: Array<[number, number]>): number {
    history.replaceState(null, "", "/places/?article=w1");
    const figure = document.createElement("figure");
    document.body.append(figure);
    mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells, tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places: PLACES, lang: "en" });
    return readUrlState().camera!.zoom;
  }

  test("a work whose frame the tiles cover reaches past the world's clean depth; with no tiles the fit stops at it", () => {
    const worldCeiling = worldCleanMaxZoom(VIEWPORT);
    expect(fitZoom(neighbourhoodCells(PLACES.places))).toBeGreaterThan(worldCeiling + 0.1);
    expect(fitZoom([])).toBeLessThanOrEqual(worldCeiling + 1e-2);
  });

  test("a reader zooming by hand where no regional cells are in view stops at the world's clean depth", () => {
    fitZoom([]);
    const viewportEl = document.querySelector<HTMLElement>(".moss-places-viewport")!;
    wheelZoomIn(viewportEl, VIEWPORT.width / 2, VIEWPORT.height / 2, 40);
    viewportEl.dispatchEvent(new KeyboardEvent("keydown", { key: "+", bubbles: true, cancelable: true }));
    document.querySelector<HTMLElement>('[data-control="zoom-in"]')!.click();
    expect(readUrlState().camera!.zoom).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
  });

  test("a hand zoom anchored where the site has no cell stops at the world's clean depth, even with other cells in view", async () => {
    history.replaceState(null, "", "/places/");
    const figure = document.createElement("figure");
    document.body.append(figure);
    mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: [TILE_CELL], tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places: { works: [], places: [] } as any, lang: "en" });
    const viewportEl = figure.querySelector<HTMLElement>(".moss-places-viewport")!;
    const camera = readUrlState().camera ?? coverCamera([], VIEWPORT);
    const elsewhere = worldToScreen(project(15, 45), camera, VIEWPORT);
    expect(tilesForView([TILE_CELL], camera, VIEWPORT, 0)).toHaveLength(1);
    wheelZoomIn(viewportEl, elsewhere.x, elsewhere.y, 40);
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(readUrlState().camera!.zoom).toBeGreaterThan(1);
    expect(readUrlState().camera!.zoom).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
  });

  test("a place scope goes past the world's clean depth only where tiles cover its frame", () => {
    const placeZoom = (tileCells: Array<[number, number]>) => {
      document.body.innerHTML = "";
      history.replaceState(null, "", "/places/?place=p1");
      const figure = document.createElement("figure");
      document.body.append(figure);
      mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells, tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places: PLACES, lang: "en" });
      return readUrlState().camera!.zoom;
    };
    const everyCell: Array<[number, number]> = Array.from({ length: 36 * 18 }, (_, index) => [index % 36, Math.floor(index / 36)]);
    expect(placeZoom([])).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
    expect(placeZoom(everyCell)).toBeGreaterThan(worldCleanMaxZoom(VIEWPORT) + 0.1);
  });

  test("a cluster's zoom-to-fit is judged where the cluster is, not at the view's centre", () => {
    const pair = {
      works: ["a", "b"].map((id, i) => ({ ...PLACES.works[0], id, places: [`c${i}`], url: `/${id}/` })),
      places: [[15, 25], [15.3, 25.4]].map(([lat, lng], i) => ({ id: `c${i}`, name: `C${i}`, lat, lng, precision: "city", parent: null })),
    };
    // The cover view is centred on (0, 0), where the site has no cell.
    history.replaceState(null, "", `/places/?p=patterson&z=1&x=${WORLD_WIDTH / 2}&y=240`);
    const figure = document.createElement("figure");
    document.body.append(figure);
    mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: neighbourhoodCells(pair.places), tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places: pair as any, lang: "en" });
    figure.querySelector<HTMLElement>('.moss-places-marker[data-count="2"]')!.click();
    expect(readUrlState().camera!.zoom).toBeGreaterThan(worldCleanMaxZoom(VIEWPORT) + 0.1);
  });

  test("tiles that cover only part of a work's frame leave the fit at the world's clean depth", () => {
    expect(fitZoom([TILE_CELL])).toBeLessThanOrEqual(worldCleanMaxZoom(VIEWPORT) + 1e-2);
  });
});

describe("mountPlacesMap — the applyCamera re-clamp never forces a zoom-out on a pan", () => {
  test("panning off a tile patch, after zooming in on it past the world ceiling, keeps the zoom", async () => {
    const figure = document.createElement("figure");
    document.body.append(figure);
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG,
      tilesBaseUrl: "/_moss/map.abc/",
      tileCells: [TILE_CELL],
      tileK: 4,
      tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places: { works: [], places: [] },
      lang: "en",
    });
    expect(controller).not.toBeNull();
    const viewportEl = figure.querySelector<HTMLElement>(".moss-places-viewport")!;

    // Zoom in anchored on the tile cell's own centre: compute, from the
    // KNOWN initial cover camera, the screen point that cell centre sits
    // under right now, then hold the cursor there across every wheel tick —
    // `zoomAt`'s own math keeps that anchored world point fixed under it,
    // so the camera converges toward the cell centre as zoom rises.
    const initialCamera = coverCamera([], VIEWPORT);
    const initialScale = screenScale(initialCamera, VIEWPORT);
    const target = project(15, 25); // the TILE_CELL's own centre (lat 15, lng 25)
    const anchorX = VIEWPORT.width / 2 + (target.x - initialCamera.x) * initialScale;
    const anchorY = VIEWPORT.height / 2 + (target.y - initialCamera.y) * initialScale;
    wheelZoomIn(viewportEl, anchorX, anchorY, 60);
    await new Promise((resolve) => setTimeout(resolve, 150));

    const worldCeiling = detailMaxZoom(VIEWPORT);
    const tileCeiling = tileDetailMaxZoom(VIEWPORT);
    const zoomedState = readUrlState();
    expect(zoomedState.camera).not.toBeNull();
    const zoomInZoom = zoomedState.camera!.zoom;
    // The zoom-in actually reached past the world's own ceiling — otherwise
    // this test would prove nothing about the raised, tile-covered one.
    expect(zoomInZoom).toBeGreaterThan(worldCeiling);
    // `writeCamera` round-trips zoom through `toFixed(3)`, so the read-back
    // value can be a hair past the true ceiling from rounding alone.
    expect(zoomInZoom).toBeLessThanOrEqual(tileCeiling + 1e-2);

    // Pan due east, far enough (way past the cell's own width plus the
    // fetch-ahead pad `tilesForView` gives it) to leave TILE_CELL and its
    // pad entirely — the only cell this layer has, so nothing else keeps
    // the ceiling raised once this lands.
    keyboardPan(viewportEl, "ArrowRight", 60);

    const pannedState = readUrlState();
    expect(pannedState.camera).not.toBeNull();
    // The bug this guards: re-clamping against a ceiling recomputed AFTER
    // the pan (now off the tile, so back to the plain world ceiling) would
    // snap the zoom down mid-drag. A pan must never change zoom at all.
    expect(pannedState.camera!.zoom).toBeCloseTo(zoomInZoom, 3);
  });
});

function rect(x: number, y: number, width: number, height: number): DOMRect {
  return { x, y, width, height, top: y, left: x, right: x + width, bottom: y + height, toJSON() {} } as DOMRect;
}

describe("mountPlacesMap — the label layer actually reserves the breadcrumb chip's own area", () => {
  test("a city label whose only possible positions all sit under the chip is hidden, not drawn over it", () => {
    const viewport = { width: 800, height: 600 };
    // A box around the viewport's centre generous enough to cover every one
    // of a city label's four candidate positions (right/left/above/below
    // its anchor, each offset by only a few px — see labels.ts's own
    // `candidateBox`), so however the dead-selector bug this guards against
    // would have let the label land, it still falls inside this rect.
    const chipRect = { x: 275, y: 175, width: 250, height: 250 };
    const cityPoint = project(10, 20); // arbitrary — no work sits here, so no marker competes for the same spot

    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const el = this as HTMLElement;
      if (el.classList.contains("moss-places-viewport")) return rect(0, 0, viewport.width, viewport.height);
      if (el.classList.contains("moss-places-chip")) return rect(chipRect.x, chipRect.y, chipRect.width, chipRect.height);
      // `labels.ts`'s own `measure()` reads this for a label's text size —
      // jsdom never lays out real text, so this stands in for it.
      if (el.classList.contains("moss-places-label")) return rect(0, 0, 60, 20);
      // Every other element (controls, cards, markers, the world…) reserves
      // nothing, so only the chip's own rect is in play.
      return rect(0, 0, 0, 0);
    });
    vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new Error("no network in tests"))));
    // Read back as the initial camera (map.ts's own `urlState.readUrlState`),
    // centred exactly on the city's world point — its unreserved screen
    // anchor is then exactly the viewport centre, deep inside `chipRect`.
    history.replaceState(null, "", `/places/?p=patterson&z=4&x=${cityPoint.x}&y=${cityPoint.y}`);

    const figure = document.createElement("figure");
    document.body.append(figure);
    const labels: LabelsData = {
      languages: ["en"],
      en: { cities: [{ name: "Testopolis", lat: 10, lng: 20, rank: 0 }], ranges: [], peaks: [], rivers: [] },
    };
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG,
      tilesBaseUrl: "/_moss/map.abc/",
      tileCells: [],
      tileK: 4,
      tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places: { works: [], places: [] },
      labels,
      lang: "en",
    });
    expect(controller).not.toBeNull();

    const labelEl = figure.querySelector<HTMLElement>(".moss-places-label[data-kind='city']");
    expect(labelEl).not.toBeNull();
    expect(labelEl!.hidden).toBe(true);
  });

  test("a city label under the OPEN dig-down menu is hidden too, and returns once the menu closes", () => {
    const viewport = { width: 800, height: 600 };
    // The chip's own trail stays small and top-left, nowhere near the
    // city's own (viewport-centred, see the camera below) candidate
    // positions — only the MENU'S box is generous enough to reach them,
    // the same shape the sibling test above gives the chip for its own
    // assertion, so only the menu's own reservation can be what hides it.
    const chipRect = { x: 10, y: 10, width: 120, height: 30 };
    const menuRect = { x: 275, y: 175, width: 250, height: 250 };
    const cityPoint = project(10, 20);

    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const el = this as HTMLElement;
      if (el.classList.contains("moss-places-viewport")) return rect(0, 0, viewport.width, viewport.height);
      if (el.classList.contains("moss-places-chip-menu")) return rect(menuRect.x, menuRect.y, menuRect.width, menuRect.height);
      if (el.classList.contains("moss-places-chip")) return rect(chipRect.x, chipRect.y, chipRect.width, chipRect.height);
      if (el.classList.contains("moss-places-label")) return rect(0, 0, 60, 20);
      return rect(0, 0, 0, 0);
    });
    vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new Error("no network in tests"))));
    // Centred on the city's own world point, same as the sibling test
    // above — its unreserved anchor is the viewport centre, which the
    // menu's own box is generous enough to reach from every one of a
    // label's four candidate positions, the same reasoning that test's own
    // chipRect comment gives.
    history.replaceState(null, "", `/places/?p=patterson&z=4&x=${cityPoint.x}&y=${cityPoint.y}`);

    const figure = document.createElement("figure");
    document.body.append(figure);
    const labels: LabelsData = {
      languages: ["en"],
      en: { cities: [{ name: "Testopolis", lat: 10, lng: 20, rank: 0 }], ranges: [], peaks: [], rivers: [] },
    };
    const place: Place = { id: "p1", name: "Place One", precision: "city", lat: 1, lng: 1 };
    const work: Work = { id: "w1", title: "Work One", url: "/w1", byline: [], authors: [], places: ["p1"], companions: [] };
    const controller = mountPlacesMap(figure, {
      worldSvgText: WORLD_SVG,
      tilesBaseUrl: "/_moss/map.abc/",
      tileCells: [],
      tileK: 4,
      tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE,
      places: { works: [work], places: [place] },
      labels,
      lang: "en",
    });
    expect(controller).not.toBeNull();

    const labelEl = figure.querySelector<HTMLElement>(".moss-places-label[data-kind='city']");
    expect(labelEl).not.toBeNull();
    // Closed menu: the viewport centre is clear, so the label is free to
    // land on its own anchor (this is the dead-selector regression the
    // sibling test above already guards — re-asserted here only as the
    // baseline the next assertion's own change is measured against).
    expect(labelEl!.hidden).toBe(false);

    const trigger = figure.querySelector<HTMLButtonElement>(".moss-places-chip-crumb[data-terminal]");
    expect(trigger).not.toBeNull();
    // Opening the menu touches none of the four inputs `render()` keys on
    // (scope/selection/ring/locale), so nothing in the chip's own render
    // path would otherwise re-run `reservedLabelRects()` for it —
    // `chip.ts`'s own `menuToggled()` callback (wired to `applyCamera(true)`
    // in `map.ts`) is what the click below actually has to reach for the
    // label to react at all; this is the regression this test guards.
    trigger!.click();
    expect(figure.querySelector(".moss-places-chip-menu")).not.toBeNull();
    expect(labelEl!.hidden).toBe(true);

    const openMenu = figure.querySelector<HTMLElement>(".moss-places-chip-menu");
    const menuItem = openMenu?.querySelector<HTMLElement>(".moss-places-chip-menu-item");
    menuItem?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(figure.querySelector(".moss-places-chip-menu")).toBeNull();
    expect(labelEl!.hidden).toBe(false);
  });
});

describe("mountPlacesMap — the opening view of all places and the world layer's resolution", () => {
  const PLACES = {
    works: [{ id: "w1", title: "W1", byline: [], authors: [], companions: [], places: ["p1"], date: "2024-01-01", description: "", cover: null, url: "/w1/" }],
    places: [{ id: "p1", name: "P1", lat: 15, lng: 25, precision: "city", parent: null }],
  } as any;
  const WIDE = { width: 1600, height: 500 };
  type Wait = "ready" | "failed" | "superseded";
  /** Mounts with each `waitForVisibleTiles` call answering the next of `waits` (the last one repeats), a promise standing for a wait still pending. */
  function open(...waits: Array<Wait | Promise<Wait>>) {
    return openOn(PLACES, ...waits);
  }
  function openOn(places: typeof PLACES, ...waits: Array<Wait | Promise<Wait>>) {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
      width: WIDE.width, height: WIDE.height, top: 0, left: 0, right: WIDE.width, bottom: WIDE.height, x: 0, y: 0, toJSON() {},
    } as DOMRect);
    // A tile fetch that never settles keeps its cell in the manifest, as a slow network would; a rejected one marks it failed.
    vi.stubGlobal("fetch", vi.fn(() => new Promise(() => {})));
    let call = 0;
    const waitForVisibleTiles = vi.spyOn(TileLayer.prototype, "waitForVisibleTiles").mockImplementation(() => Promise.resolve(waits[Math.min(call++, waits.length - 1)]));
    const figure = document.createElement("figure");
    document.body.append(figure);
    const controller = mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: neighbourhoodCells(places.places), tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: FIT, edgeFade: EDGE_FADE, places, lang: "en" })!;
    return { figure, controller, zoom: () => readUrlState().camera!.zoom, waitForVisibleTiles };
  }

  test("stays within the world layer's ceiling until the tiles under it have decoded", async () => {
    const { zoom } = open("ready");
    expect(zoom()).toBeLessThanOrEqual(worldCleanMaxZoom(WIDE) + 1e-2);
    await settle();
    expect(zoom()).toBeGreaterThan(worldCleanMaxZoom(WIDE) + 0.1);
  });

  test("keeps the world-ceiling fit when the tiles fail, and stops preloading the deeper fit", async () => {
    const render = vi.spyOn(TileLayer.prototype, "render");
    const { zoom } = open("failed");
    await settle();
    expect(zoom()).toBeLessThanOrEqual(worldCleanMaxZoom(WIDE) + 1e-2);
    const [rendered, , , renderedOptions] = render.mock.calls.at(-1)!;
    expect(renderedOptions?.preload).toBe(false);
    expect(rendered.zoom).toBeCloseTo(zoom(), 2);
  });

  test("a wait that is superseded is asked again, and the view deepens when that one is ready", async () => {
    const { zoom } = open("superseded", "ready");
    await settle();
    expect(zoom()).toBeGreaterThan(worldCleanMaxZoom(WIDE) + 0.1);
  });

  test("a cleared opening wait is not retried after the reader moves, and Fit all places then waits for its own tiles and deepens", async () => {
    let tilesDecoded!: (result: Wait) => void;
    const { figure, zoom, waitForVisibleTiles } = open(new Promise<Wait>((resolve) => { tilesDecoded = resolve; }) as never, "ready");
    const opening = zoom();
    const before = readUrlState().camera!;
    keyboardPan(figure.querySelector<HTMLElement>(".moss-places-viewport")!, "ArrowDown", 3);
    const panned = zoom();
    expect(readUrlState().camera!.y).not.toBeCloseTo(before.y, 1);
    tilesDecoded("superseded");
    await settle();
    expect(zoom()).toBeCloseTo(panned, 2);
    expect(waitForVisibleTiles).toHaveBeenCalledTimes(1);
    figure.querySelector<HTMLElement>('[data-control="reset"]')!.click();
    expect(zoom()).toBeCloseTo(opening, 2);
    await settle();
    expect(waitForVisibleTiles).toHaveBeenCalledTimes(2);
    expect(zoom()).toBeGreaterThan(worldCleanMaxZoom(WIDE) + 0.1);
  });

  test("a ready wait for the old viewport does not deepen the view after a resize; Fit all places waits again for the new one", async () => {
    let tilesDecoded!: (result: Wait) => void;
    const { figure, zoom, waitForVisibleTiles } = open(new Promise<Wait>((resolve) => { tilesDecoded = resolve; }) as never);
    const held = zoom();
    const tall = { width: 800, height: 900 };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ ...tall, top: 0, left: 0, right: 800, bottom: 900, x: 0, y: 0, toJSON() {} } as DOMRect);
    tilesDecoded("ready");
    await settle();
    expect(zoom()).toBeCloseTo(held, 2);
    figure.querySelector<HTMLElement>('[data-control="reset"]')!.click();
    expect(zoom()).toBeLessThanOrEqual(worldCleanMaxZoom(tall) + 1e-2);
    await settle();
    expect(waitForVisibleTiles).toHaveBeenCalledTimes(2);
    expect(zoom()).toBeGreaterThan(worldCleanMaxZoom(tall) + 0.1);
  });

  test("a reader who pans while the original tiles load keeps their view, and Fit all places then goes deep", async () => {
    let tilesDecoded!: (result: Wait) => void;
    const { figure, zoom } = open(new Promise<Wait>((resolve) => { tilesDecoded = resolve; }) as never);
    const before = readUrlState().camera!;
    keyboardPan(figure.querySelector<HTMLElement>(".moss-places-viewport")!, "ArrowDown", 3);
    const panned = zoom();
    expect(readUrlState().camera!.y).not.toBeCloseTo(before.y, 1);
    tilesDecoded("ready");
    await settle();
    expect(zoom()).toBeCloseTo(panned, 2);
    figure.querySelector<HTMLElement>('[data-control="reset"]')!.click();
    await settle();
    expect(zoom()).toBeGreaterThan(worldCleanMaxZoom(WIDE) + 0.1);
  });

  test("a scope change back to all places holds and waits for its own tiles too", async () => {
    const { controller, zoom, waitForVisibleTiles } = open("ready");
    await settle();
    const deep = zoom();
    controller.setScope({ kind: "place", id: "p1" });
    controller.setScope({ kind: "all" });
    expect(zoom()).toBeLessThanOrEqual(worldCleanMaxZoom(WIDE) + 1e-2);
    await settle();
    expect(waitForVisibleTiles).toHaveBeenCalledTimes(2);
    expect(zoom()).toBeCloseTo(deep, 2);
  });

  test("while the opening view holds at the world's clean depth, the deeper fit's tiles load hidden", async () => {
    const render = vi.spyOn(TileLayer.prototype, "render");
    let tilesDecoded!: (result: Wait) => void;
    const { zoom } = open(new Promise<Wait>((resolve) => { tilesDecoded = resolve; }) as never);
    const [held, , , heldOptions] = render.mock.calls.at(-1)!;
    expect(heldOptions?.preload).toBe(true);
    expect(held.zoom).toBeGreaterThan(zoom() + 0.1);
    tilesDecoded("ready");
    await settle();
    const [shown, , , shownOptions] = render.mock.calls.at(-1)!;
    expect(shownOptions?.preload).toBe(false);
    expect(shown.zoom).toBeCloseTo(zoom(), 2);
    expect(zoom()).toBeCloseTo(held.zoom, 2);
  });

  test("once tiles are ready the opening view stops at the depth where the bundled data still looks clean", async () => {
    const { zoom } = open("ready");
    await settle();
    expect(zoom()).toBeCloseTo(openingMaxZoom(WIDE, FIT.openingDegreesPerPx), 2);
    expect(openingMaxZoom(WIDE, FIT.openingDegreesPerPx)).toBeLessThan(tileDetailMaxZoom(WIDE));
  });

  test("the opening depth is the one the build chose its cells for", async () => {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
      width: WIDE.width, height: WIDE.height, top: 0, left: 0, right: WIDE.width, bottom: WIDE.height, x: 0, y: 0, toJSON() {},
    } as DOMRect);
    vi.stubGlobal("fetch", vi.fn(() => new Promise(() => {})));
    vi.spyOn(TileLayer.prototype, "waitForVisibleTiles").mockResolvedValue("ready");
    const figure = document.createElement("figure");
    document.body.append(figure);
    mountPlacesMap(figure, { worldSvgText: WORLD_SVG, tilesBaseUrl: "/_moss/map.abc/", tileCells: neighbourhoodCells(PLACES.places), tileK: 4, tileOrigins: {}, tileColumns: 36, tileRows: 18, fit: { ...FIT, openingDegreesPerPx: 0.01 }, edgeFade: EDGE_FADE, places: PLACES, lang: "en" });
    await settle();
    expect(readUrlState().camera!.zoom).toBeCloseTo(openingMaxZoom(WIDE, 0.01), 2);
  });

  test("a landscape fit that runs past the emitted cells opens on the cover view instead", async () => {
    // Two places far apart east to west and twenty degrees apart north to south: the fit is height-bound, so a wide frame reaches well past both neighbourhoods.
    const spread = {
      works: ["a", "b"].map((id, i) => ({ ...PLACES.works[0], id, places: [`q${i}`], url: `/${id}/` })),
      places: [[0, 100], [20, 130]].map(([lat, lng], i) => ({ id: `q${i}`, name: `Q${i}`, lat, lng, precision: "city", parent: null })),
    };
    const cells = neighbourhoodCells(spread.places);
    const { zoom } = openOn(spread, "ready");
    await settle();

    // Part of the frame can only come from the world layer, which stays clean only near the cover zoom.
    const camera = readUrlState().camera!;
    expect(cellsCoveringView((x, y) => cells.some(([cx, cy]) => cx === x && cy === y), camera, WIDE, GRID)).toBeNull();
    const points = spread.places.map((place) => project(place.lat, place.lng));
    expect(zoom()).toBeCloseTo(coverCamera(points, WIDE).zoom, 2);
    for (const place of spread.places) {
      const screen = worldToScreen(project(place.lat, place.lng), camera, WIDE);
      expect(screen.x).toBeGreaterThan(0);
      expect(screen.x).toBeLessThan(WIDE.width);
    }
  });
});
