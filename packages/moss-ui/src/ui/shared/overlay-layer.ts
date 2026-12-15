/**
 * The one owner of floating elements: tooltips, menus, popovers, sheets, modals.
 *
 * Anything that floats outside its parent's box is an overlay. It mounts through
 * `mountOverlay`, is kept in place by `placeOverlay` (unless CSS centres it or
 * it covers the window), and has a case in the desktop's `overlay-edge` render
 * gate. Only this file adds an overlay to `document.body`.
 *
 * `placeOverlay` places again when the overlay or the window changes size. It
 * does not listen to scroll, because overlays answer scroll differently: one
 * closes, another follows its line. An overlay that follows calls `update()`.
 */

/** Puts an overlay on `body`, outside every scrolling or clipping container. */
export function mountOverlay(el: HTMLElement): void {
  document.body.append(el);
}

export interface PlacedOverlay {
  /** Place again, for a change of anchor or a scroll the owner follows. */
  update(): void;
  stop(): void;
}

/**
 * Places `el` beside `anchor` and holds it inside the window until `stop()`.
 * `onPlaced` gets each new position, for a part that depends on it (an arrow).
 */
export function placeOverlay(
  el: HTMLElement,
  anchor: () => DOMRect,
  side: OverlaySide,
  onPlaced?: (position: OverlayPosition) => void
): PlacedOverlay {
  let placed = "";
  const update = () => {
    const position = overlayPosition(
      anchor(),
      { width: el.offsetWidth, height: el.offsetHeight },
      side,
      // body's height is its content's, so only its width names the visible band.
      { width: visibleWidth(), height: window.innerHeight }
    );
    // Writing only a change keeps a settled overlay from observing itself forever.
    const next = JSON.stringify(position);
    if (next === placed) return;
    placed = next;
    el.style.top = `${position.top}px`;
    el.style.left = `${position.left}px`;
    onPlaced?.(position);
  };
  update();
  const sizes = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
  sizes?.observe(el, { box: "border-box" });
  window.addEventListener("resize", update);
  return {
    update,
    stop: () => {
      sizes?.disconnect();
      window.removeEventListener("resize", update);
    },
  };
}

/** The requestable placements . */
export const OVERLAY_SIDES = ["left", "right", "top", "bottom"] as const;
export type OverlaySide = (typeof OVERLAY_SIDES)[number];

export interface OverlayPosition {
  top: number;
  left: number;
  /**
   * Side of the trigger where the tooltip is placed — CSS class `arrow-{side}`
   * — or `null` when the clamp moved the box off the trigger, in which case no
   * class is added and the arrow (a transparent border until a class colours
   * one edge) is simply not drawn.
   *
   * The arrow's cross-axis is pinned to the box edge that faces the trigger
   * (`left: 100%`, `top: 100%`, …), which describes the trigger only while
   * that edge is still `GAP` away from it. The main-axis clamp breaks exactly
   * that: a `left`-placed tooltip in a narrow panel flips right and is then
   * pulled back until the box can cover its own trigger. An absent arrow tells
   * no lie; one pinned to a corner of a box that overlaps its trigger does.
   */
  arrowSide: OverlaySide | null;
  /**
   * Where the arrow sits along the tooltip's own edge, measured in px from the
   * box's start corner — x for the top/bottom placements, y for left/right.
   * `show()` writes it to `--moss-tooltip-arrow`, which tooltip.css reads.
   */
  arrowOffset: number;
}

const GAP = 8;

/**
 * Breathing room reserved from the edges of the viewport/webview the tooltip
 * is clamped against: 8, the same as `ctx-menu.ts`'s `VIEWPORT_EDGE_PADDING`
 * and the editor's slash menu. `offsetWidth`/`offsetHeight` (what
 * `box` is built from) don't count the CSS box-shadow bleed or the
 * arrow pseudo-element, both of which paint a few px past the measured box —
 * a clamp with zero margin lets that bleed land outside the editor webview's
 * own OS rectangle, where there is no canvas for it to paint into.
 */
const EDGE_MARGIN = 8;

/**
 * How close the arrow may come to a corner of the tooltip, in px: its own
 * half-width (border: 4px) plus the box's 4px corner radius, so the whole
 * triangle still meets a straight edge. Both numbers are tooltip.css's.
 */
const ARROW_INSET = 8;

/**
 * Where the arrow lands along the edge it sits on, given the trigger's centre
 * and the box the clamp actually produced.
 *
 * The box centres on the trigger and is THEN clamped into the visible band, so
 * "half the tooltip" only names the trigger when the clamp did not fire. Every
 * trigger within half a tooltip-width of an edge would get an arrow pointing at
 * empty space, and the narrower the surface the more triggers qualify: the
 * action panel's ＋ button sat 82px adrift in a 280px panel.
 * Measuring the offset is the same answer `crates/moss-build/src/js-src/site/nav/hint-place.ts`
 * reached for the built site's hint pill, whose header names the general
 * lesson — a static anchor on a measured box is wrong somewhere for every
 * static choice.
 *
 * A trigger the box cannot reach pins the arrow to the near corner: the
 * closest true thing it can say, and what a popover library does with an arrow
 * it cannot fully place. The two insets cannot cross on a laid-out tooltip —
 * `padding: 4px 8px` alone puts both axes past 16px.
 */
function arrowOffset(triggerCenter: number, boxStart: number, boxExtent: number): number {
  return Math.min(Math.max(triggerCenter - boxStart, ARROW_INSET), boxExtent - ARROW_INSET);
}

/**
 * Whether the box still sits wholly on the side of the trigger its arrow
 * claims — the only condition under which that arrow tells the truth, since
 * the arrow is pinned to the box edge facing the trigger.
 *
 * Asked of the trigger, not of the pre-clamp wish. Comparing the clamped
 * coordinate to the wanted one calls ANY movement a detachment, which drops a
 * true arrow for a clamp shorter than `GAP`: a "top" placement with no room
 * above flips below, and a bottom clamp landing anywhere in the 8px between
 * the trigger and the wished-for gap leaves the box correctly below with a
 * tighter gap — and no arrow.
 */
function clearsTrigger(
  boxStart: number,
  boxExtent: number,
  triggerStart: number,
  triggerEnd: number,
  before: boolean
): boolean {
  return before ? boxStart + boxExtent <= triggerStart : boxStart >= triggerEnd;
}

/**
 * The width the tooltip must stay inside — the VISIBLE band, not the webview
 * viewport.
 *
 * At rest the preview webview keeps its full window width and is shifted right,
 * so only the left `100% - --preview-width-inset` is ever on screen; `body` is
 * narrowed to that band and `contain: layout` (the app shell's stylesheet) makes it the
 * containing block for this fixed-position tooltip. Clamping against
 * `window.innerWidth` therefore permits a `left` up to `inset` px into the strip
 * that runs off-screen — the tooltip is "on screen" by the numbers and invisible
 * in fact. `body.clientWidth` is the band, and it is also the box the `left` we
 * write is measured from, so the two agree by construction.
 *
 * Falls back to `innerWidth` for the editor webview and for tests, where body
 * has no inset and may report 0 before layout.
 */
function visibleWidth(): number {
  return document.body?.clientWidth || window.innerWidth;
}

/** Pure function for unit-testable positioning logic. */
export function overlayPosition(
  anchor: DOMRect,
  box: { width: number; height: number },
  position: OverlaySide,
  viewport: { width: number; height: number }
): OverlayPosition {
  // "top"/"bottom": centered on the trigger, flipping to the other side when
  // there is no room. The placements for buttons in a HORIZONTAL row (the
  // insert bar, the chip bar, titlebar clusters) — a side-placed tooltip there
  // covers the neighbouring buttons. Pick the one pointing AWAY from the
  // nearer chrome edge: bottom for top-of-surface rows, top for bottom bars.
  if (position === "top" || position === "bottom") {
    let left = anchor.left + anchor.width / 2 - box.width / 2;
    if (left + box.width > viewport.width - EDGE_MARGIN) {
      left = viewport.width - EDGE_MARGIN - box.width;
    }
    if (left < EDGE_MARGIN) left = EDGE_MARGIN;

    const above = anchor.top - GAP - box.height;
    const below = anchor.bottom + GAP;
    // The preferred side wins unless it lacks room; then flip.
    const useAbove = position === "top"
      ? above >= EDGE_MARGIN
      : below + box.height > viewport.height - EDGE_MARGIN;
    let top = useAbove ? above : below;
    if (top + box.height > viewport.height - EDGE_MARGIN) {
      top = viewport.height - EDGE_MARGIN - box.height;
    }
    if (top < EDGE_MARGIN) top = EDGE_MARGIN;
    return {
      top,
      left,
      arrowSide: clearsTrigger(top, box.height, anchor.top, anchor.bottom, useAbove)
        ? (useAbove ? "top" : "bottom")
        : null,
      arrowOffset: arrowOffset(anchor.left + anchor.width / 2, left, box.width),
    };
  }

  let left: number;
  let arrowSide: "left" | "right";

  if (position === "left") {
    left = anchor.left - GAP - box.width;
    arrowSide = "left";

    // Flip to right if off-screen left (reserving EDGE_MARGIN — see its doc
    // comment for why zero margin lets the arrow/shadow bleed past the edge).
    if (left < EDGE_MARGIN) {
      left = anchor.right + GAP;
      arrowSide = "right";
    }
  } else {
    left = anchor.right + GAP;
    arrowSide = "right";

    // Flip to left if off-screen right
    if (left + box.width > viewport.width - EDGE_MARGIN) {
      left = anchor.left - GAP - box.width;
      arrowSide = "left";
    }
  }

  // Clamp horizontally to the viewport, reserving EDGE_MARGIN on each edge. A
  // flip (left→right or right→left) can still overflow the OPPOSITE edge in a
  // narrow container (e.g. a chip near the left of the editor panel with a
  // wide tooltip flips right and runs off the panel's right edge). Clamp the
  // right overflow first so left wins when the tooltip is wider than the
  // viewport — the vertical clamp below does the same, bottom first.
  if (left + box.width > viewport.width - EDGE_MARGIN) {
    left = viewport.width - EDGE_MARGIN - box.width;
  }
  if (left < EDGE_MARGIN) left = EDGE_MARGIN;

  // Vertically center on trigger
  let top =
    anchor.top + anchor.height / 2 - box.height / 2;

  // Clamp to viewport, reserving EDGE_MARGIN on each edge. Bottom overflow
  // first, so TOP wins when the tooltip is taller than the viewport — the
  // same precedence as the horizontal clamp above, and for the same reason:
  // whichever edge is clamped last is the one that survives, and the text
  // starts at the top-left. Losing the tail of a too-tall tooltip is
  // recoverable; losing its first line is not.
  if (top + box.height > viewport.height - EDGE_MARGIN) {
    top = viewport.height - EDGE_MARGIN - box.height;
  }
  if (top < EDGE_MARGIN) top = EDGE_MARGIN;

  return {
    top,
    left,
    // The flip above already answered "which side fits"; this asks the later
    // question of whether the clamp then moved the box off that side.
    arrowSide: clearsTrigger(
      left,
      box.width,
      anchor.left,
      anchor.right,
      arrowSide === "left"
    )
      ? arrowSide
      : null,
    arrowOffset: arrowOffset(anchor.top + anchor.height / 2, top, box.height),
  };
}

// ---------------------------------------------------------------------------
// Singleton state
// ---------------------------------------------------------------------------
