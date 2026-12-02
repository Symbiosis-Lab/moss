/**
 * map.ts — the controller: the world layer, DOM scaffold, and the camera
 * transform.
 *
 * Owns the one mutable `Camera` the whole explorer reads and writes
 * (`gestures.ts`, `markers.ts`'s callbacks, card selection, the URL layer)
 * and the single `applyCamera` that turns it into the `.moss-places-world`
 * CSS transform, the river custom property, and a re-render of markers,
 * tiles and cards. Regional tiles are `tiles.ts`'s own `TileLayer`,
 * constructed once here and driven by `applyCamera` the same way
 * `markers.ts`'s `MarkerLayer` is — everything else in this directory is a
 * module `mountPlacesMap` wires together, not a second place that touches
 * the DOM this one owns.
 *
 * The world layer used to be the fetched world SVG, parsed and inlined
 * live, with its filters (relief shading, the coast halo) re-run by the
 * browser on every repaint of the pan/zoom transform above it — measured
 * costing Chromium whole frames and WebKit whole SECONDS. Neither engine's
 * cost was really about the FILTER's own parameters (a spike here halving
 * blur radii changed nothing in WebKit); it was about a LIVE, filtered element sitting inside a transformed subtree. This file
 * now builds that layer as a fixed-pixel canvas instead (`raster.ts`'s
 * `splitMapSvg`/`rasterizeOrFallback`), moved by the camera transform
 * without forcing the entire subtree into one compositor layer.
 * `tiles.ts`'s `TileLayer` does the
 * same for each regional tile, baking its lighting and band shadows once
 * when that tile is decoded.
 *
 * Two things the live SVG let CSS drive no longer can, because a
 * rasterised resource has no access to the page's own custom properties:
 * rivers (which must keep a constant ON-SCREEN width while the world
 * scales under them) stay a separate, live, UNFILTERED overlay — cheap,
 * since it is thin strokes, not fills with a shadow filter on every band —
 * and the old continuous `--moss-place-relief-strength` fade, which is gone
 * outright: the world and tiles bake the same lighting and tint ladder
 * into their fixed-pixel canvases, so hand-over changes resolution, not
 * terrain treatment.
 */
import {
  clampCamera,
  aspectX,
  coverCamera,
  detailMaxZoom,
  openingMaxZoom,
  fitPoints,
  fitWork,
  MIN_ZOOM,
  resizeCamera,
  screenScale,
  tileDetailMaxZoom,
  worldDetailOpacity,
  pannedCamera,
  viewWorldRect,
  zoomedCameraAt,
  worldCleanMaxZoom,
  worldToScreen,
} from "./camera";
import { CardRow, worksForRow } from "./cards";
import { ScopeChip } from "./chip";
import { LayerRaster } from "./layer-raster";
import { creditInView, layerCeilingZoom, type DetailLayer } from "./layers";
import { LabelLayer } from "./labels";
import { MarkerLayer, pointsForWorks, workIdOf, worldCentroid } from "./markers";
import { project, WORLD_HEIGHT, WORLD_WIDTH } from "./projection";
import { rasterizeFlat, rasterizeOrFallback, splitMapSvg, WORLD_RASTER_ZOOM_CAP, type Surface } from "./raster";
import { inScope } from "./scope";
import { copyFor } from "./strings";
import { attachGestures } from "../gestures";
import { buildControls } from "../controls";
import { TileLayer } from "./tiles";
import * as urlState from "./state";
import { hasPoint, type Camera, type EdgeFade, type ExplorerFit, type LabelsData, type PlacesData, type Place, type Point, type Rect, type Scope, type Viewport } from "./types";

/** Device pixel ratio honoured up to this for the world raster — a 3x phone gains nothing from tripling an already roomy budget. */
const WORLD_RASTER_DPR_CAP = 2;
/** The fewest degrees of longitude an opening fit shows when a layer covers the places: city scale, instead of the regional minimum that suits places with no detail to show. */
const LAYER_FIT_MIN_SPAN_DEGREES = 0.05;
/** A rebake only fires once the zoom that would drive it has grown past the last bake by this ratio — without a deadband, panning at a steady zoom (which never needs a sharper texture) would still schedule a decode on every settle. */
const WORLD_RASTER_REBAKE_RATIO = 1.3;
/**
 * How long a settle waits with no FURTHER settle before a resolution
 * rebake actually starts — several rapid zoom-in clicks each reset this,
 * so only the final, truly-at-rest settle pays the decode cost, not every
 * one that led to it. Measured load-bearing: three real, back-to-back
 * clicks with no debounce each queued their own rebake, and the filter
 * pipeline behind an SVG image decode and full-canvas relief/lighting pass
 * was slow enough in WebKit that the SECOND click's own rebake was still
 * running when the THIRD click fired, delaying that click past a second —
 * an ablation (removing the rebake call entirely) confirmed it as the
 * cause, holding every other change fixed. Never applies to the very
 * first bake (`scheduleWorldRebake`'s own check) — that one has nothing to
 * debounce against, and the reader is waiting to see anything at all.
 */
const WORLD_REBAKE_DEBOUNCE_MS = 250;

export interface MountOptions {
  worldSvgText: string;
  tilesBaseUrl: string;
  tileCells: Array<[number, number]>;
  /** The factor a tile is drawn at over the world's own scale (`tiles.json`'s own `k`, the build's `TILE_K`) — read off the build, never hardcoded here, so the runtime's own detail ceiling and placement transform can never drift from what a tile was actually rendered at. */
  tileK: number;
  /** Each tile's canvas origin keyed `"x,y"`, in whole canvas units (`tiles.json`'s own `origins`) — read off the build for the same reason `tileK` is. */
  tileOrigins: Record<string, [number, number]>;
  /** The tile grid's size in cells (`tiles.json`'s own `columns` and `rows`) — read off the build so the draw order follows the grid the emitter cut. */
  tileColumns: number;
  tileRows: number;
  /** How places are fitted and how a tile fades at an outer edge (`tiles.json`'s `fit` and `edgeFade`): the build chose the opening view's cells for these. */
  fit: ExplorerFit;
  edgeFade: EdgeFade;
  places: PlacesData;
  /** `labels.json`'s own parsed body — `null`/`undefined` when the handshake carried no `data-labels` or that fetch failed; the label layer then simply never places anything (progressive enhancement, same posture as a missing locator). */
  labels?: LabelsData | null;
  /** The detail layers `layers.json` declares; absent or empty leaves every depth, drawing and credit as without them. */
  layers?: DetailLayer[];
  lang: string;
}

/** A camera to show, and the deeper one it holds short of until the tiles that view needs have decoded. `whole`: the view of every place, where reset has nothing to do. */
type Fit = { camera: Camera; deeper?: Camera; whole?: true };

export interface PlacesMapController {
  /** The scope seam: `all` or `place` this landing, the breadcrumb chip's own dig-down included. Re-fits the camera and re-renders. */
  setScope(scope: Scope): void;
  /** The element gestures attach to and `getBoundingClientRect` sizes against — exposed so `embed.ts` can toggle cooperative-gesture mode and observe resizes without map.ts knowing anything about embeds. */
  readonly viewportEl: HTMLElement;
  /** Waits for the initial viewport's actual paint after embed scope and size are applied. */
  waitForInitialPaint(): Promise<boolean>;
  /** Switch `gestures.ts` between its ordinary mode (a lone touch pans the map, the only mode the full explorer page ever uses) and cooperative mode (a lone touch defers to the page's own scroll; two fingers pan as well as pinch) — see `gestures.ts`'s own `GestureCallbacks.cooperative` doc. Also reflects the mode onto the viewport as `data-gesture-mode="cooperative"` for `places-explorer.css`'s own `touch-action` rule. */
  setCooperativeGestures(enabled: boolean): void;
  /** Re-clamp is already automatic on every resize (the `ResizeObserver`/`window.resize` listeners below re-run `applyCamera`, which re-clamps zoom/pan around the UNCHANGED camera centre). What is not automatic: a resize that changes the viewport's aspect ratio sharply enough — the embed's own expand/collapse transition, far larger than an ordinary window resize — can leave the current scope's own points outside the new frame even though the camera centre didn't move. Call after such a transition settles; a no-op when every in-scope point is still in view. */
  refitScopeIfClipped(): void;
  /** Name the article this map is the embed of: it never appears in the card row (the reader is already reading it), its marker carries `data-current` while every article is shown, and the chip offers the "This article | All articles" switch. `null` clears it; defaults to none. */
  setCurrentArticle(workId: string | null): void;
  /** Show only the current article (`true`) or every article (`false`). Leaving "all" remembers its scope and camera, and coming back restores both. A no-op without a current article. */
  setArticleMode(articleOnly: boolean): void;
}

/** Build the interactive layer in place of `figure`'s static `<svg>` child and wire every gesture, selection and scope path together. `null` (leaving the static figure untouched) when the fetched world SVG fails to parse. The world's own first raster decodes in the background (`rebakeWorld`) rather than gating this return — see that call's own comment. */
export function mountPlacesMap(figure: HTMLElement, options: MountOptions): PlacesMapController | null {
  const strings = copyFor(options.lang);
  const worldSplit = splitMapSvg(options.worldSvgText);
  if (!worldSplit) return null;
  // Pulled out of `worldSplit` by name, not read through it, so the closures
  // below (defined once, called later — `rebakeWorld`'s own async body) see
  // a type TypeScript can't widen back to nullable the way it does a field
  // read off a captured `const` of an object type.
  const worldBase = worldSplit.base;
  const worldBaseMarkup = worldSplit.baseMarkup;
  const layers = options.layers ?? [];
  // The credit slot belongs to the build's markup; the interactive layer replaces the figure's children, so it is carried across.
  const creditEl = figure.querySelector<HTMLElement>(".moss-place-map-credit");

  // `--moss-place-figure-top` is the one number places-explorer.css cannot
  // derive on its own (see its own doc on the figure's `block-size`): the
  // header's rendered height, which varies with viewport width (nav
  // wrapping) and content (a folding breadcrumb), so CSS floors the
  // figure's height at `100svh` minus THIS figure's own current top
  // offset rather than at a guessed constant. Read at mount and again on
  // every resize (below) — a stale value is what used to push the card
  // row below the fold at rest.
  function syncFigureOffset(): void {
    figure.style.setProperty("--moss-place-figure-top", `${figure.getBoundingClientRect().top}px`);
  }
  syncFigureOffset();

  const viewportEl = document.createElement("div");
  viewportEl.className = "moss-places-viewport";
  viewportEl.tabIndex = 0;
  viewportEl.setAttribute("role", "application");
  viewportEl.setAttribute("aria-label", strings.map);

  const worldEl = document.createElement("div");
  worldEl.className = "moss-places-world";
  worldEl.style.transformOrigin = "0 0";
  if (worldSplit.rivers) {
    worldSplit.rivers.classList.add("moss-places-rivers");
    worldEl.append(worldSplit.rivers);
  }

  const tilesEl = document.createElement("div");
  tilesEl.className = "moss-places-tiles";
  worldEl.append(tilesEl);
  // A historical layer's raster draws above the land and below the rivers. Rivers live inside each regional tile's wrapper, so with such a layer they move to a second container after the raster; without one nothing moves.
  const layerRaster = layers.some((layer) => layer.tiles) ? new LayerRaster(layers, options.tilesBaseUrl) : null;
  let tileRiversEl: HTMLElement | undefined;
  if (layerRaster) {
    tileRiversEl = document.createElement("div");
    tileRiversEl.className = "moss-places-tiles";
    worldEl.append(layerRaster.el, tileRiversEl);
  }

  // ---- world raster -------------------------------------------------------
  // The world's own decoded surface: built once at mount (fired from the
  // first settle below, not awaited — see that call's own comment) and
  // re-decoded at a sharper size on a later settle, up to
  // `WORLD_RASTER_ZOOM_CAP`, debounced by `scheduleWorldRebake` after the
  // camera settles. `worldBakePromise` keeps two
  // decodes from overlapping if two scheduled rebakes still somehow land
  // close together, sharing the one in flight instead of racing a second.
  /** Owned pixels and the physical display demand last certified by their capped budget. Above the world ceiling, a resize can preserve that density without buying more fallback pixels; below it, the world must meet its ordinary pixel budget. */
  let worldRaster: (Surface & { flat: Surface; pixelScale: number; acceptedDisplayScale: number }) | null = null;
  let worldBakePromise: Promise<void> | null = null;
  let worldRebakeTimer: ReturnType<typeof setTimeout> | null = null;

  function acceptWorldRasterDemand(unitScale: number, zoom: number): boolean {
    if (!worldRaster) return false;
    const dpr = Math.min(window.devicePixelRatio || 1, WORLD_RASTER_DPR_CAP);
    const targetZoom = Math.min(Math.max(zoom, MIN_ZOOM), WORLD_RASTER_ZOOM_CAP);
    const displayScale = unitScale * zoom * dpr;
    if (unitScale * targetZoom * dpr <= worldRaster.pixelScale * WORLD_RASTER_REBAKE_RATIO) {
      worldRaster.acceptedDisplayScale = displayScale;
      return true;
    }
    return zoom > WORLD_RASTER_ZOOM_CAP && displayScale <= worldRaster.acceptedDisplayScale * WORLD_RASTER_REBAKE_RATIO;
  }

  /** Resolves once the world raster is sharp enough for `zoom` — a no-op returning the already-resolved past bake once it is. */
  function rebakeWorld(unitScale: number, zoom: number): Promise<void> {
    if (worldBakePromise) return worldBakePromise;
    const targetZoom = Math.min(Math.max(zoom, MIN_ZOOM), WORLD_RASTER_ZOOM_CAP);
    const targetScale = unitScale * targetZoom;
    if (acceptWorldRasterDemand(unitScale, zoom)) return Promise.resolve();
    worldBakePromise = (async () => {
      try {
        const dpr = Math.min(window.devicePixelRatio || 1, WORLD_RASTER_DPR_CAP);
        const pixelWidth = WORLD_WIDTH * unitScale * targetZoom * dpr;
        const pixelHeight = WORLD_HEIGHT * unitScale * targetZoom * dpr;
        const [surface, flat] = await Promise.all([
          rasterizeOrFallback(worldBaseMarkup, worldBase, pixelWidth, pixelHeight),
          rasterizeFlat(worldSplit, pixelWidth, pixelHeight, "moss-places-world-flat"),
        ]);
        surface.el.classList.add("moss-places-world-surface");
        // Always the very first child: whatever has already been inserted
        // (the rivers overlay, the tiles container) stays on top of it,
        // painted-order-wise, exactly like the fetched world SVG used to
        // sit under both before this module existed.
        // The flat land and water sit under the detail, which fades away over them.
        worldEl.insertBefore(surface.el, worldEl.firstChild);
        worldEl.insertBefore(flat.el, worldEl.firstChild);
        worldRaster?.el.remove();
        worldRaster?.release();
        worldRaster?.flat.el.remove();
        worldRaster?.flat.release();
        worldRaster = { ...surface, flat, pixelScale: targetScale * dpr, acceptedDisplayScale: unitScale * zoom * dpr };
        acceptWorldRasterDemand(screenScale({ x: 0, y: 0, zoom: 1 }, lastViewport), camera.zoom);
        // A settle that landed mid-bake got this promise back and has already spent its debounce, so nothing else re-checks the scale it saw.
        scheduleWorldRebake();
      } finally {
        worldBakePromise = null;
      }
    })();
    return worldBakePromise;
  }

  /**
   * Call on every settle instead of `rebakeWorld` directly. The very first
   * bake (nothing to debounce against, and the reader is waiting to see
   * anything at all) fires immediately; every later one waits
   * `WORLD_REBAKE_DEBOUNCE_MS` with no further settle first, restarting the
   * wait on each new one — see that constant's own doc for the rapid-click
   * failure this debounce exists to prevent. Read the current camera in
   * its last applied viewport: layout can change before ResizeObserver
   * delivers the resize, so fresh DOM geometry would pair the old relative
   * zoom with the new frame and request pixels for a magnification the
   * reader never sees.
   */
  function scheduleWorldRebake(): void {
    const fire = (): void => {
      worldRebakeTimer = null;
      const viewport = lastViewport;
      if (viewport.width <= 0 || viewport.height <= 0) return;
      const unitScale = screenScale({ x: 0, y: 0, zoom: 1 }, viewport);
      void rebakeWorld(unitScale, camera.zoom);
    };
    if (worldRaster === null) {
      fire();
      return;
    }
    if (worldRebakeTimer !== null) clearTimeout(worldRebakeTimer);
    worldRebakeTimer = setTimeout(fire, WORLD_REBAKE_DEBOUNCE_MS);
  }

  // Above the map, below the markers — DOM order alone gives it that
  // stacking (no z-index needed, matching every sibling layer here), and
  // places-explorer.css hides the whole layer while `.moss-places-world`
  // carries `[data-gesture]`, so a stale position is never visible mid-pan.
  const labelsEl = document.createElement("div");
  labelsEl.className = "moss-places-labels";
  labelsEl.setAttribute("aria-hidden", "true");

  const markersEl = document.createElement("div");
  markersEl.className = "moss-places-markers";

  const controls = buildControls({ group: strings.mapControls, zoomIn: strings.zoomIn, zoomOut: strings.zoomOut, reset: strings.reset });
  const { element: controlsEl, zoomIn: zoomInBtn, zoomOut: zoomOutBtn, reset: resetBtn } = controls;

  const cardsEl = document.createElement("div");
  cardsEl.className = "moss-places-cards";
  cardsEl.setAttribute("role", "list");
  cardsEl.setAttribute("aria-label", strings.worksInView);
  // The row shows no scrollbar, so a mouse wheel is the only way a mouse moves it.
  cardsEl.addEventListener("wheel", (e) => {
    if (e.ctrlKey || Math.abs(e.deltaX) >= Math.abs(e.deltaY) || cardsEl.scrollWidth <= cardsEl.clientWidth + 1) return;
    e.preventDefault();
    const pixels = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaMode === 2 ? e.deltaY * cardsEl.clientWidth : e.deltaY;
    cardsEl.scrollLeft += getComputedStyle(cardsEl).direction === "rtl" ? -pixels : pixels;
  }, { passive: false });

  const chipEl = document.createElement("nav");
  chipEl.className = "moss-places-chip";

  const statusEl = document.createElement("p");
  statusEl.className = "moss-places-status";
  statusEl.setAttribute("role", "status");
  statusEl.setAttribute("aria-live", "polite");

  viewportEl.append(worldEl, labelsEl, markersEl, controlsEl, chipEl, cardsEl);
  figure.replaceChildren(viewportEl, statusEl);
  figure.setAttribute("data-moss-places-cards", "");
  if (creditEl) figure.append(creditEl);
  // The no-JS figure is one picture (`role="img"`), and that role makes every
  // descendant presentational: left on, it would hide the live map's buttons,
  // cards and status from assistive tech. Its name moves to the viewport.
  const figureName = figure.getAttribute("aria-label");
  figure.removeAttribute("role");
  figure.removeAttribute("aria-label");
  if (figureName) {
    viewportEl.setAttribute("aria-label", figureName);
    viewportEl.setAttribute("aria-description", strings.map);
  }

  // ---- state -----------------------------------------------------------
  const worksById = new Map(options.places.works.map((work) => [work.id, work]));
  const placesById = new Map(options.places.places.map((place) => [place.id, place]));
  const tileLayer = new TileLayer(tilesEl, {
    tilesBaseUrl: options.tilesBaseUrl,
    availableTiles: options.tileCells,
    k: options.tileK,
    origins: options.tileOrigins,
    columns: options.tileColumns,
    rows: options.tileRows,
    edgeFade: options.edgeFade,
    riversContainer: tileRiversEl,
  });
  const initial = urlState.readUrlState();

  let scope: Scope = initial.scope;
  let selectedId: string | null = initial.articleId;
  let scopedIds: Set<string> | null = null;
  /** `setCurrentArticle`'s own state — see that method's doc. */
  let currentArticleId: string | null = null;
  /** The "all" side of the article switch, saved when leaving it, with the viewport its camera was framed in (`Camera.zoom` is relative to that viewport's cover scale). */
  let savedAll: { scope: Scope; camera: Camera; viewport: Viewport } | null = null;
  /** Set when the article is re-framed before the host has resized the frame (the embed's collapse): the next real size change re-fits instead of keeping the fullscreen scale. */
  let refitOnResize = false;

  function allPoints(): Point[] {
    return pointsForWorks(options.places.works, options.places.places, { kind: "all" });
  }

  function getViewport(): Viewport {
    const rect = viewportEl.getBoundingClientRect();
    return { width: rect.width, height: rect.height };
  }

  /** The deepest zoom the world layer's own data carries at `anchor`: the regional tiles' depth where a cell is there, else the world's. */
  function cleanZoom(viewport: Viewport, anchor: Point): number {
    return tileLayer.hasCellAt(anchor) ? tileDetailMaxZoom(viewport) : worldCleanMaxZoom(viewport);
  }

  /** Zooming in past the world layer's clean depth needs a regional cell under the zoom's anchor (the cursor, the pinch centre, or the view's centre); anywhere else the world layer alone would carry the deeper frame. */
  function currentMaxZoom(viewport: Viewport, anchor: Point = camera): number {
    const base = cleanZoom(viewport, anchor);
    const layerZoom = layerCeilingZoom(layers, viewport, anchor);
    return layerZoom === null ? base : Math.max(base, layerZoom);
  }

  /** The camera's centre lies inside a detail layer's extent, where the layer allows the depth. */
  function layerCoversView(cam: Camera, viewport: Viewport): boolean {
    return layerCeilingZoom(layers, viewport, cam) !== null;
  }

  /** `fit` at `deepest` when that frame can be drawn without enlarging the world layer past its clean depth (it is no deeper, or regional cells cover all of it), and the same fit at the clean depth. */
  function fitCleanly(fit: (maxZoom: number) => Camera, deepest: number, viewport: Viewport): { deep: Camera | null; clean: Camera } {
    const deep = fit(deepest);
    if (deep.zoom <= worldCleanMaxZoom(viewport) + 1e-9) return { deep, clean: deep };
    return { deep: tileLayer.coversView(deep, viewport) || layerCoversView(deep, viewport) ? deep : null, clean: fit(worldCleanMaxZoom(viewport)) };
  }

  function announce(message: string): void {
    statusEl.textContent = message;
  }

  const markerLayer = new MarkerLayer(
    markersEl,
    {
      fitPoints(points) {
        const viewport = getViewport();
        camera = fitPointsCleanly(points, viewport, currentMaxZoom(viewport, worldCentroid(points)), freeFrame(viewport));
        applyCamera(true);
      },
      focusPoint(point, zoom) {
        const viewport = getViewport();
        const { deep, clean } = fitCleanly((maxZoom) => clampCamera({ ...point, zoom }, viewport, maxZoom), currentMaxZoom(viewport, point), viewport);
        camera = deep ?? clean;
        applyCamera(true);
      },
      selectWork,
      scopeRow(ids) {
        scopedIds = ids;
        applyCamera(true);
      },
      announce,
      maxZoom: (anchor) => currentMaxZoom(getViewport(), anchor),
    },
    strings,
    options.lang,
  );

  // A card only selects: the map's range decides which cards exist, so choosing one never moves the camera.
  const cardRow = new CardRow(cardsEl, { selectWork: (id) => selectWork(id, false) }, strings);
  const labelLayer = new LabelLayer(labelsEl, options.labels, options.lang);

  /** Boxes a label must never cover beyond the markers themselves, in viewport-relative CSS px — the zoom controls, the breadcrumb scope chip, the card row, and the chip's own dig-down menu while it is open. `:empty` card rows collapse to zero size on their own (`places-explorer.css`), so an empty one reserves nothing without a separate check here; a closed menu is simply absent from the DOM, the same "not there, so nothing to measure" shape. The menu is `chip.ts`'s own `<div class="moss-places-chip-menu">`, an absolutely-positioned CHILD of `chipEl` appended outside its own trail (see chip.ts's `openMenu`) — `chipEl`'s own `getBoundingClientRect()` covers only the trail's box, never a child positioned outside it, so the menu needs its own entry here rather than being already included in `relative(chipEl)`. */
  function reservedLabelRects(): Rect[] {
    const origin = viewportEl.getBoundingClientRect();
    const relative = (el: Element | null): Rect | null => {
      if (!el) return null;
      const box = el.getBoundingClientRect();
      if (box.width <= 0 || box.height <= 0) return null;
      return { x: box.x - origin.x, y: box.y - origin.y, width: box.width, height: box.height };
    };
    // The card row's own box is a tall, mostly empty band an opened card
    // grows up into; what it covers is the cards themselves.
    // An opened card is left out while any collapsed one is there: fits are
    // framed against the resting row, not against the card that happens to be open.
    const cards = [...cardsEl.children];
    const resting = cards.filter((card) => card.getAttribute("aria-current") !== "true");
    const cardRects = (resting.length ? resting : cards).map(relative).filter((rect): rect is Rect => rect != null);
    const cardsBox = cardRects.length
      ? {
          x: Math.min(...cardRects.map((r) => r.x)),
          y: Math.min(...cardRects.map((r) => r.y)),
          width: Math.max(...cardRects.map((r) => r.x + r.width)) - Math.min(...cardRects.map((r) => r.x)),
          height: Math.max(...cardRects.map((r) => r.y + r.height)) - Math.min(...cardRects.map((r) => r.y)),
        }
      : null;
    return [
      relative(controlsEl),
      cardsBox,
      relative(chipEl),
      relative(chipEl.querySelector(".moss-places-chip-menu")),
    ].filter((rect): rect is Rect => rect != null);
  }

  /**
   * The inner rectangle every camera fit (the initial cover, a scope
   * change, a selection, a ring opening) frames points INTO, instead of the
   * whole viewport — the same three overlays `reservedLabelRects` already
   * reports, generalized from "don't draw a label here" to "don't frame a
   * marker here". A reserved rect counts against the TOP edge when its own
   * vertical centre sits in the viewport's top half (the chip, the
   * controls), against the BOTTOM edge otherwise (the card row); this is a
   * band subtraction, not a general rectangle-minus-rectangles cutout, which
   * is all three overlays ever need since none of them sits mid-viewport.
   * Falls back to the whole viewport if the bands would invert (a viewport
   * too short for both reserved bands at once — better an occasional
   * marker-under-overlay than a negative-size fit).
   */
  function freeFrame(viewport: Viewport): Rect {
    let top = 0;
    let bottom = viewport.height;
    for (const rect of reservedLabelRects()) {
      const center = rect.y + rect.height / 2;
      if (center < viewport.height / 2) top = Math.max(top, rect.y + rect.height);
      else bottom = Math.min(bottom, rect.y);
    }
    if (bottom <= top) return { x: 0, y: 0, width: viewport.width, height: viewport.height };
    return { x: 0, y: top, width: viewport.width, height: bottom - top };
  }

  /** Every point a work's own places project to — `selectWork`'s, `fitForScope`'s `article` branch's, and the mount-time initial fit's one shared source, so all three land on exactly the same camera for the same work (a multi-place work included: EVERY one of `work.places`, not just the first). */
  function workPoints(id: string | null): Point[] {
    const work = id ? worksById.get(id) : undefined;
    return (work?.places ?? [])
      .map((placeId) => placesById.get(placeId))
      .filter((place): place is Place => place != null)
      .filter(hasPoint)
      .map((place) => project(place.lat, place.lng));
  }

  /** The camera the current `scope` fits to, within `frame`: the initial mount, the re-fit once the card row has real content, and every later scope change. A region with bounds fits those where the site's cells cover them; any other place scope fits its works' points, and an `article` scope that work's own places, both with `fitWork`, the regional framing a marker or card click lands at (`selectWork`), so a region opens on the region rather than on the world's detail ceiling, which for a few nearby places is still a continent wide. A plain `all` scope with a work selected (the full-page `?article=` locator, which sets no scope: `state.ts`) fits that selection the same way. */
  function fitForScope(viewport: Viewport, frame?: Rect): Fit {
    const bounds = scope.kind === "place" ? placesById.get(scope.id)?.bounds : undefined;
    if (bounds) {
      const [west, south, east, north] = bounds;
      const corners = [project(south, west), project(north, east)];
      const fit = { ...options.fit, minSpanDegrees: 0 };
      const { deep } = fitCleanly((maxZoom) => fitWork(corners, viewport, fit, frame && workFrame(viewport), maxZoom), tileDetailMaxZoom(viewport), viewport);
      if (deep) return { camera: deep };
    }
    const points = scope.kind === "place"
      ? pointsForWorks(options.places.works, options.places.places, scope)
      : workPoints(scope.kind === "article" ? scope.id : selectedId);
    return points.length ? { camera: fitWorkCamera(points, viewport, frame && workFrame(viewport)) } : fitAllCamera(viewport, frame);
  }

  function fitPointsCleanly(points: Point[], viewport: Viewport, deepest: number, frame?: Rect): Camera {
    const { deep, clean } = fitCleanly((maxZoom) => fitPoints(points, viewport, maxZoom, frame), deepest, viewport);
    return deep ?? clean;
  }

  /** The collapsed embed is too small to give up any of itself to overlays, so a work's fit uses the whole frame there. */
  function workFrame(viewport: Viewport): Rect | undefined {
    return viewportEl.closest('[data-moss-places-embed-mode="collapsed"]') ? undefined : freeFrame(viewport);
  }

  /** Places a detail layer covers fit down to the layer's own depth, with its tighter minimum span; elsewhere `ceiling` caps the site's own fit. */
  function fitOver(points: Point[], viewport: Viewport, ceiling: number): { fit: ExplorerFit; deepest: number } {
    const layerZoom = layerCeilingZoom(layers, viewport, points);
    return layerZoom === null
      ? { fit: options.fit, deepest: ceiling }
      : { fit: { ...options.fit, minSpanDegrees: LAYER_FIT_MIN_SPAN_DEGREES }, deepest: Math.max(ceiling, layerZoom) };
  }

  /** A work's fit goes as deep as the tile ceiling, or a layer's depth over a layer, only where that depth covers its whole frame; elsewhere it stops at the world layer's clean depth. */
  function fitWorkCamera(points: Point[], viewport: Viewport, frame: Rect | undefined): Camera {
    const { fit, deepest } = fitOver(points, viewport, tileDetailMaxZoom(viewport));
    const { deep, clean } = fitCleanly((maxZoom) => fitWork(points, viewport, fit, frame, maxZoom), deepest, viewport);
    return deep ?? clean;
  }

  /** The opening and reset view of every place: fitted to their bounds, so places in one region open on that region. Places spread wider than the viewport, or whose fitted frame reaches past the regional tiles, fall back to the cover view panned to their densest window. Until the deeper fit's tiles have decoded, the view holds at the world layer's clean depth and names the deeper camera as `deeper`. */
  function fitAllCamera(viewport: Viewport, frame?: Rect): Fit {
    const points = allPoints();
    // One frame for both cameras, so comparing their zooms compares like with like (the collapsed embed gives up no part of itself to overlays).
    const fitFrame = frame && workFrame(viewport);
    const cover = coverCamera(points, viewport, fitFrame);
    if (!points.length) return { camera: cover, whole: true };
    // Places a layer covers open fitted to themselves, down to the layer's depth; otherwise the opening depth caps the fit.
    const { fit, deepest } = fitOver(points, viewport, openingMaxZoom(viewport, options.fit.openingDegreesPerPx));
    const { deep, clean } = fitCleanly((maxZoom) => fitWork(points, viewport, fit, fitFrame, maxZoom), deepest, viewport);
    if (!deep) return { camera: cover, whole: true };
    const shown = deep === clean || layerCoversView(deep, viewport) || tileLayer.hasOpaqueViewportCoverage(deep, viewport) ? deep : clean;
    const opened = shown.zoom > cover.zoom ? shown : cover;
    return deep.zoom > opened.zoom ? { camera: opened, deeper: deep, whole: true } : { camera: opened, whole: true };
  }

  /** The view held short of a deeper fit; the tile layer loads the deeper fit's cells, hidden, meanwhile. */
  let held: { camera: Camera; deeper: Camera } | null = null;
  /** The whole view as last shown. Stored, not refitted on each settle: the fit reads the overlays' live boxes, which keep changing after it (a card row growing as its covers load) while the camera stays put. */
  let home: Camera | null = null;

  /** Shows `fit`. A held view moves to its deeper camera once the tiles that view needs have decoded, unless the reader moved or the frame resized meanwhile; a failure keeps the held view. */
  function showFit(fit: Fit): void {
    camera = fit.camera;
    home = fit.whole ? fit.camera : null;
    const hold = fit.deeper ? { camera: fit.camera, deeper: fit.deeper } : null;
    held = hold;
    applyCamera(true);
    if (!hold) return;
    const heldViewport = getViewport();
    void (async () => {
      let result = await tileLayer.waitForVisibleTiles();
      while (result === "superseded" && held === hold) result = await tileLayer.waitForVisibleTiles();
      if (held !== hold) return;
      const { width, height } = getViewport();
      if (result === "ready" && width === heldViewport.width && height === heldViewport.height) return showFit({ camera: hold.deeper, whole: fit.whole });
      held = null;
      applyCamera(true);
    })();
  }

  /** `refit`: frame the work's places (a marker click); a card passes false and leaves the camera alone. */
  function selectWork(id: string | null, refit = true): void {
    // On an article locator the article's own work is the page's subject: a
    // click on its dot re-fits to it (the same fit it opened on) instead of
    // toggling the selection off with the camera left wherever it was.
    const keepSelected = scope.kind === "article" && scope.id === id;
    const next = selectedId === id && !keepSelected ? null : id;
    selectedId = next;
    if (next) {
      const points = refit ? workPoints(next) : [];
      if (points.length) {
        const viewport = getViewport();
        camera = fitWorkCamera(points, viewport, workFrame(viewport));
      }
      const work = worksById.get(next);
      if (work) announce(work.title || strings.untitled);
    }
    urlState.writeSelection(selectedId);
    applyCamera(true);
    cardRow.revealSelected(selectedId);
  }

  /** `restored`: a camera to keep instead of the fit `next` would get. */
  function setScope(next: Scope, restored?: Camera): void {
    scope = next;
    scopedIds = null;
    markerLayer.closeRing();
    urlState.writeScope(next);
    const viewport = getViewport();
    showFit(restored ? { camera: restored } : fitForScope(viewport, freeFrame(viewport)));
  }

  // The chip's own hover/focus highlight: exempt one child place's works
  // from the ring's dimming attribute without opening a ring — `inScope`
  // (not `pointsForWorks`) because only membership is needed here, never a
  // projected point.
  function highlightPlace(placeId: string | null): void {
    markerLayer.setHighlight(
      placeId == null
        ? null
        : new Set(
            options.places.works
              .filter((work) => inScope(work, options.places.places, { kind: "place", id: placeId }))
              .map((work) => work.id),
          ),
    );
    applyCamera(false);
  }

  const scopeChip = new ScopeChip(
    chipEl,
    // `applyCamera(true)` re-runs the label layer against a freshly-read
    // `reservedLabelRects()` — the one way a label clear of every OTHER
    // reserved box still gets hidden once the menu opens over it, and
    // shown again once it closes; `scopeChip.render()`'s own key guard
    // makes the rest of this a no-op (scope/selection/ring/locale are
    // exactly what opening or closing the menu never changes), so the
    // open menu this is called FROM survives its own trigger untouched.
    { setScope, setArticleMode: (articleOnly) => setArticleMode(articleOnly, false), highlightPlace, menuToggled: () => applyCamera(true) },
    strings,
    options.lang,
  );

  // A saved camera (`?p=patterson&z&x&y`) wins over the scope's fit, so a
  // copied link reopens on exactly that view. No `frame` yet: the card row
  // is empty until the first `applyCamera(true)` below, and the re-fit after
  // it frames against the row's real height.
  let camera: Camera = initial.camera ?? fitForScope(getViewport()).camera;
  // An embed mounted while hidden fits against a 0x0 frame (a cover camera);
  // the first real size, from the resize paths, re-fits it.
  /** The viewport size `camera` was last applied at; see `onResize`. */
  let lastViewport: Viewport = { width: 0, height: 0 };
  let fitPending = !initial.camera && (getViewport().width <= 0 || getViewport().height <= 0);

  // ---- camera application -------------------------------------------------
  let gestureFrame: number | null = null;
  let easeFrame: number | null = null;

  /** Past the ceiling only because a detail layer allowed it, and the view has left that layer: glide back to the ceiling instead of jumping. A new gesture cancels it. */
  function easeBackToCeiling(): void {
    if (easeFrame !== null) return;
    const step = (): void => {
      easeFrame = null;
      const viewport = getViewport();
      if (viewport.width <= 0 || viewport.height <= 0) return;
      const ceiling = currentMaxZoom(viewport);
      const next = ceiling + (camera.zoom - ceiling) * 0.8;
      const done = next <= ceiling * (1 + 1e-3);
      camera = { ...camera, zoom: done ? ceiling : next };
      if (!done) easeFrame = requestAnimationFrame(step);
      applyCamera(done);
    };
    easeFrame = requestAnimationFrame(step);
  }
  function applyCamera(settled: boolean): void {
    if (settled && gestureFrame !== null) {
      cancelAnimationFrame(gestureFrame);
      gestureFrame = null;
    }
    const viewport = getViewport();
    if (viewport.width <= 0 || viewport.height <= 0) return;
    lastViewport = viewport;
    if (fitPending) {
      fitPending = false;
      return showFit(fitForScope(viewport, freeFrame(viewport)));
    }
    // Never force a zoom out here: every zoom-in path already clamps its own
    // candidate against `currentMaxZoom`, and `currentMaxZoom` reads the
    // camera, so recomputing it after a pan off the tiles that raised the
    // ceiling would snap the zoom down mid-drag. A camera restored from the
    // URL keeps its zoom too, even past the world layer's clean depth.
    camera = clampCamera(camera, viewport, Math.max(currentMaxZoom(viewport), camera.zoom));
    const unitScale = screenScale({ x: camera.x, y: camera.y, zoom: 1 }, viewport);
    const scale = screenScale(camera, viewport);
    acceptWorldRasterDemand(unitScale, camera.zoom);
    worldEl.style.width = `${WORLD_WIDTH * unitScale}px`;
    worldEl.style.height = `${WORLD_HEIGHT * unitScale}px`;
    const k = aspectX(camera, viewport);
    // Anchored at the element's own top-left (placed at the viewport's centre), not its centre: the browser rounds the element's laid-out size to 1/64 px, and a centre-anchored transform scales that rounding by the zoom, which at city scale shifts the map by whole pixels off the markers.
    const translateX = -camera.x * scale * k;
    const translateY = -camera.y * scale;
    worldEl.style.transform = `translate(${translateX}px, ${translateY}px) scale(${camera.zoom * k}, ${camera.zoom})`;

    const ceiling = currentMaxZoom(viewport);
    viewportEl.style.setProperty("--moss-place-world-detail", String(worldDetailOpacity(camera.zoom, cleanZoom(viewport, camera))));
    figure.style.setProperty("--moss-place-river-scale", String(Math.min(1, MIN_ZOOM / camera.zoom)));

    if (held && (held.camera.x !== camera.x || held.camera.y !== camera.y || held.camera.zoom !== camera.zoom)) held = null;
    tileLayer.render(held?.deeper ?? camera, viewport, unitScale, { settled, preload: held !== null });
    layerRaster?.render(camera, viewport, unitScale);

    const visiblePoints = pointsForWorks(options.places.works, options.places.places, scope).filter((point) => {
      const screen = worldToScreen(point, camera, viewport);
      return screen.x >= -22 && screen.x <= viewport.width + 22 && screen.y >= -22 && screen.y <= viewport.height + 22;
    });
    markerLayer.render(visiblePoints, camera, viewport, selectedId, worksById, currentArticleId);

    zoomInBtn.disabled = camera.zoom >= ceiling;
    zoomOutBtn.disabled = camera.zoom <= MIN_ZOOM;

    if (settled) {
      resetBtn.hidden = !scopedIds && !!home && Math.abs(camera.zoom / home.zoom - 1) < 0.01 && Math.hypot(camera.x - home.x, camera.y - home.y) < 1;
      // The gesture marker gates label visibility while the camera moves.
      worldEl.removeAttribute("data-gesture");
      // A settled physical scale can request a sharper world surface;
      // a resize at the same scale reuses its owned surface.
      scheduleWorldRebake();
      const visibleIds = new Set(visiblePoints.map(workIdOf));
      let rows = worksForRow(options.places.works, visibleIds, scopedIds, selectedId);
      if (currentArticleId) rows = rows.filter((work) => work.id !== currentArticleId);
      cardRow.render(rows, options.places.places, selectedId);
      labelLayer.render(visiblePoints, camera, viewport, worksById, placesById, reservedLabelRects());
      urlState.writeCamera(camera);
      updateCredit();
      if (layers.length && camera.zoom > ceiling * (1 + 1e-6)) easeBackToCeiling();
      scopeChip.render(scope, options.places.places, options.places.works, markerLayer.ringCount(), currentArticleId);
    }
  }

  /** The credit of every layer drawing in view; a layer with no raster to draw is credited by its extent alone. */
  function updateCredit(): void {
    if (!creditEl || !layers.length) return;
    const credited = layers.filter((layer) => !layer.tiles || layerRaster?.draws(layer));
    creditEl.textContent = creditInView(credited, viewWorldRect(camera, getViewport()));
  }
  if (layerRaster) layerRaster.onDrawingChange = updateCredit;

  // ---- gestures ------------------------------------------------------------
  let cooperativeGestures = false;
  let panFrom = camera;
  const paint = (): void => {
    // Keep the camera authoritative immediately, but paint at most once per
    // frame when wheel or pointer events arrive faster than the display.
    if (gestureFrame === null) {
      gestureFrame = requestAnimationFrame(() => {
        gestureFrame = null;
        applyCamera(false);
      });
    }
  };
  attachGestures(viewportEl, {
    panStart: () => {
      panFrom = camera;
    },
    // A pan never clamps the zoom below where the camera already is: dragging off the tile patch that raised the ceiling must not snap the zoom back.
    panTo(dx, dy) {
      camera = pannedCamera(panFrom, dx, dy, getViewport(), Math.max(currentMaxZoom(getViewport()), panFrom.zoom));
      paint();
    },
    zoomBy(factor, at) {
      camera = zoomedCameraAt(camera, getViewport(), factor, at, (anchor) => currentMaxZoom(getViewport(), anchor));
      paint();
    },
    onSettle: () => applyCamera(true),
    onGestureStart: () => {
      if (easeFrame !== null) {
        cancelAnimationFrame(easeFrame);
        easeFrame = null;
      }
      worldEl.setAttribute("data-gesture", "");
    },
    cooperative: () => cooperativeGestures,
    // The same deselect a card or marker click on the open work performs; `selectWork(null)` leaves the camera alone.
    onDismiss: () => {
      if (selectedId) selectWork(null);
    },
  }, {
    ownJob: "button, a, .moss-card, .moss-places-chip, .moss-places-controls",
    // The works row scrolls itself (wheel, touch); a plain wheel over it never zooms the map.
    wheelPassThrough: ".moss-places-cards",
    keyZoomStep: 1.2,
    // An embed shares its page with the reader's scroll, so only ctrl/⌘ + wheel zooms it.
    wheelNeedsModifier: () => cooperativeGestures,
  });

  // One Escape closes exactly the innermost open thing: a cluster ring, else the
  // breadcrumb's dig-down menu, else the open card. Document-level so it fires
  // wherever focus sits: a clicked marker does not reliably take focus in every
  // engine (WebKit does not focus a button on click). The card, unlike the ring
  // and menu, is only dismissed when the key reached the map or nothing holds
  // focus (closing the ring removes the dot that had it, leaving the body).
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (markerLayer.hasOpenRing()) markerLayer.closeRing();
    else if (!scopeChip.dismissMenu()) {
      const inMap = event.target === document.body || (event.target instanceof Node && viewportEl.contains(event.target));
      if (selectedId && inMap) selectWork(null);
      return;
    }
    event.preventDefault();
  });

  function setCooperativeGestures(enabled: boolean): void {
    cooperativeGestures = enabled;
    if (enabled) viewportEl.dataset.gestureMode = "cooperative";
    else delete viewportEl.dataset.gestureMode;
  }

  function refitScopeIfClipped(): void {
    const viewport = getViewport();
    if (viewport.width <= 0 || viewport.height <= 0) return;
    const points = pointsForWorks(options.places.works, options.places.places, scope);
    if (!points.length) return;
    const MARGIN = 22; // matches applyCamera's own visiblePoints margin
    const clipped = points.some((point) => {
      const screen = worldToScreen(point, camera, viewport);
      return screen.x < -MARGIN || screen.x > viewport.width + MARGIN || screen.y < -MARGIN || screen.y > viewport.height + MARGIN;
    });
    if (clipped) {
      camera = fitPointsCleanly(points, viewport, detailMaxZoom(viewport));
      applyCamera(true);
    }
  }

  function setCurrentArticle(workId: string | null): void {
    currentArticleId = workId;
    applyCamera(true);
  }

  /** `deferRefit` arms the re-fit for the next resize: only the embed's collapse message wants it (the host resizes the frame right after), a chip click is followed by no resize. */
  function setArticleMode(articleOnly: boolean, deferRefit: boolean): void {
    if (!currentArticleId || articleOnly === (scope.kind === "article")) return;
    if (articleOnly) {
      savedAll = { scope, camera, viewport: getViewport() };
      selectedId = currentArticleId;
      setScope({ kind: "article", id: currentArticleId });
      refitOnResize = deferRefit;
    } else {
      // Every article shows no selection: the current one is marked by its own ring instead.
      selectedId = null;
      setScope(savedAll?.scope ?? { kind: "all" }, savedAll ? resizeCamera(savedAll.camera, savedAll.viewport, getViewport()) : undefined);
    }
    announce(articleOnly ? strings.scopeThisArticle : strings.scopeAllArticles);
  }

  zoomInBtn.addEventListener("click", () => {
    const viewport = getViewport();
    camera = clampCamera({ ...camera, zoom: camera.zoom * 1.25 }, viewport, currentMaxZoom(viewport));
    applyCamera(true);
  });
  zoomOutBtn.addEventListener("click", () => {
    const viewport = getViewport();
    camera = clampCamera({ ...camera, zoom: camera.zoom / 1.25 }, viewport, currentMaxZoom(viewport));
    applyCamera(true);
  });
  resetBtn.addEventListener("click", () => {
    markerLayer.closeRing();
    scopedIds = null;
    const viewport = getViewport();
    showFit(fitAllCamera(viewport, freeFrame(viewport)));
  });

  // A resize keeps the scale (px per degree) and centre, so a bigger
  // viewport shows more map rather than the same range magnified
  // (`resizeCamera`'s own doc). `lastViewport` is the size the camera was
  // last applied at — updated by `applyCamera` itself, so a camera fitted
  // for a new size is never "resized" a second time by the observer callback
  // that follows it.
  function onResize(): void {
    const viewport = getViewport();
    const resized = viewport.width !== lastViewport.width || viewport.height !== lastViewport.height;
    if (refitOnResize && resized && viewport.width > 0 && viewport.height > 0) {
      refitOnResize = false;
      return showFit(fitForScope(viewport, freeFrame(viewport)));
    }
    camera = resizeCamera(camera, lastViewport, viewport);
    applyCamera(true);
  }
  if (typeof ResizeObserver === "function") {
    new ResizeObserver(onResize).observe(viewportEl);
  }
  // The header's own height can change with the viewport width (nav
  // wrapping to a second row, the breadcrumb fold) — re-measure the
  // figure's offset before every resize's own re-fit, not just at mount.
  window.addEventListener("resize", () => {
    syncFigureOffset();
    onResize();
  });

  // The settle below starts the world's own first bake (`rebakeWorld`) in
  // the background — deliberately NOT awaited here. Gating "ready" (and so
  // the gesture handlers already wired above) on that decode was measured
  // costing WebKit most of a second on top of an otherwise unchanged mount
  // — exactly the interactive-delay the goal this module serves asks to
  // avoid. The reader instead sees the viewport's own background colour
  // for one brief moment (the same gap the static floor's own first-paint
  // comment already covers) before the raster pops in.
  applyCamera(true);
  // The card row has real content now (this call's own `cardRow.render`),
  // so `freeFrame` can finally see its true height. Re-fit once against it
  // — never for a saved camera from the URL, which already won above and
  // must keep winning — so "at rest" never leaves a marker under the row
  // the very first camera guess, made before anything had rendered into
  // it, could not have known to avoid.
  if (!initial.camera) {
    const viewport = getViewport();
    showFit(fitForScope(viewport, freeFrame(viewport)));
  }
  return {
    setScope,
    viewportEl,
    waitForInitialPaint: async () => {
      // Scope changes and ResizeObserver callbacks can land while a surface is
      // decoding. Re-read the actual frame after each await; a stale world
      // bake must never announce readiness for a larger/current viewport.
      // Regional tiles can stand in for the world only when decoded opaque
      // canvases cover the complete frame beyond their faded outer edges.
      // Otherwise the world remains a required first-paint dependency.
      while (true) {
        applyCamera(true);
        const viewport = getViewport();
        const awaitedCamera = { ...camera };
        const unitScale = screenScale({ x: 0, y: 0, zoom: 1 }, viewport);
        // Within the raster budget, the world can carry the frame while tiles load.
        // Capture dependencies before awaiting the world surface. A visible
        // tile failure can lower the camera's zoom ceiling and hide its own
        // requirement; the poster must still remain for that original view.
        const requiresVisibleTiles = camera.zoom > WORLD_RASTER_ZOOM_CAP && tileLayer.hasManifestTiles(camera, viewport);
        const visibleTilesReady = requiresVisibleTiles
          ? tileLayer.waitForVisibleTiles()
          : Promise.resolve("ready" as const);
        let tilesReady: Awaited<typeof visibleTilesReady>;
        try {
          tilesReady = await visibleTilesReady;
        } catch {
          return false;
        }
        if (tilesReady === "failed") return false;
        if (tilesReady === "superseded") {
          // A resize can go A→B→A while the old request is pending. The
          // generation changed regardless of the final geometry, so always
          // capture and await dependencies for the current frame again.
          continue;
        }
        applyCamera(true);
        const afterTilesViewport = getViewport();
        if (
          camera.x !== awaitedCamera.x || camera.y !== awaitedCamera.y || camera.zoom !== awaitedCamera.zoom ||
          afterTilesViewport.width !== viewport.width || afterTilesViewport.height !== viewport.height
        ) continue;
        const tilesCoverFrame = tileLayer.hasOpaqueViewportCoverage(camera, afterTilesViewport);
        try {
          if (!tilesCoverFrame) await rebakeWorld(unitScale, camera.zoom);
        } catch {
          return false;
        }
        applyCamera(true);
        const latest = getViewport();
        if (
          camera.x !== awaitedCamera.x || camera.y !== awaitedCamera.y || camera.zoom !== awaitedCamera.zoom ||
          latest.width !== viewport.width || latest.height !== viewport.height
        ) continue;
        const latestUnitScale = screenScale({ x: 0, y: 0, zoom: 1 }, latest);
        const latestTilesCoverFrame = tileLayer.hasOpaqueViewportCoverage(camera, latest);
        if (tilesCoverFrame && !latestTilesCoverFrame) continue;
        if (!latestTilesCoverFrame && !acceptWorldRasterDemand(latestUnitScale, camera.zoom)) continue;
        return true;
      }
    },
    setCooperativeGestures,
    refitScopeIfClipped,
    setCurrentArticle,
    setArticleMode: (articleOnly) => setArticleMode(articleOnly, articleOnly),
  };
}
