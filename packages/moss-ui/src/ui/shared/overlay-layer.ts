/**
 * The one owner of floating elements: tooltips, menus, popovers, sheets, modals.
 *
 * Anything that floats outside its parent's box is an overlay. It mounts through
 * `mountOverlay`, is kept in place by `placeOverlay` (unless CSS centres it, it
 * covers the window, or it is the editor's embed card, which holds a side and
 * caps its height itself), and has a case in the desktop's `overlay-edge` render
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

export interface OverlayOptions {
  /** For "top" and "bottom": centred on the anchor, or flush with its start or end edge. */
  align?: "center" | "start" | "end";
  /** Space between the anchor and the box. */
  gap?: number;
}

/** The anchor of an overlay that opens where the pointer is. */
export function pointAnchor(x: number, y: number): () => DOMRect {
  return () => new DOMRect(x, y, 0, 0);
}

/** The rect of a place in a line of text, which has a height and no width. */
export function caretRect(at: { left: number; top: number; bottom: number }): DOMRect {
  return new DOMRect(at.left, at.top, 0, at.bottom - at.top);
}

/**
 * The anchor of an overlay that hangs from an element. A surface under an open
 * overlay can replace or hide that element, whose rect then reads as zeros, so
 * the last place it was seen is kept.
 */
export function elementAnchor(el: Element): () => DOMRect {
  let rect = el.getBoundingClientRect();
  return () => {
    const now = el.getBoundingClientRect();
    if (now.width || now.height) rect = now;
    return rect;
  };
}

/**
 * Places `el` beside `anchor` and holds it inside the window until `stop()`.
 * `onPlaced` gets each new position, for a part that depends on it (an arrow).
 */
export function placeOverlay(
  el: HTMLElement,
  anchor: () => DOMRect,
  side: OverlaySide,
  { onPlaced, ...options }: OverlayOptions & { onPlaced?: (position: OverlayPosition) => void } = {}
): PlacedOverlay {
  el.style.position = "fixed";
  let placed = "";
  const update = () => {
    const position = overlayPosition(
      anchor(),
      { width: el.offsetWidth, height: el.offsetHeight },
      side,
      // body's height is its content's, so only its width names the visible band.
      { width: visibleWidth(), height: window.innerHeight },
      options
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

/** The sides an overlay can ask for. */
export const OVERLAY_SIDES = ["left", "right", "top", "bottom"] as const;
export type OverlaySide = (typeof OVERLAY_SIDES)[number];

export interface OverlayPosition {
  top: number;
  left: number;
  /**
   * The side of the anchor the box landed on, or `null` when the clamp moved it
   * off that side. An arrow is pinned to the box edge facing the anchor, so it
   * tells the truth only while this is set; draw none otherwise.
   */
  arrowSide: OverlaySide | null;
  /**
   * Where an arrow sits along the box's own edge, in px from its start corner:
   * x for "top" and "bottom", y for "left" and "right".
   */
  arrowOffset: number;
}

const GAP = 8;

/**
 * Kept clear at every window edge. `offsetWidth` and `offsetHeight` leave out
 * the shadow and the arrow, which paint a few px past the measured box.
 */
export const EDGE_MARGIN = 8;

/**
 * How close an arrow may come to a corner of the box: its half-width (4px) plus
 * the corner radius (4px), so the whole triangle meets a straight edge.
 */
const ARROW_INSET = 8;

/**
 * Where the arrow lands along its edge. Measured from the clamped box, because
 * half the box names the anchor only when the clamp did not move it. An anchor
 * the box cannot reach pins the arrow to the near corner.
 */
function arrowOffset(anchorCenter: number, boxStart: number, boxExtent: number): number {
  return Math.min(Math.max(anchorCenter - boxStart, ARROW_INSET), boxExtent - ARROW_INSET);
}

/**
 * Whether the box still sits wholly on one side of the anchor. Asked of the
 * anchor, not of the position wished for: a clamp shorter than the gap leaves
 * the box on its side, and its arrow true.
 */
function clearsAnchor(
  boxStart: number,
  boxExtent: number,
  anchorStart: number,
  anchorEnd: number,
  before: boolean
): boolean {
  return before ? boxStart + boxExtent <= anchorStart : boxStart >= anchorEnd;
}

/**
 * The width of the visible band, not of the webview. While the editor is open
 * beside the preview the webview keeps its full width and runs off-screen;
 * `body` is narrowed to the part on screen, and is the box `left` counts from.
 * `innerWidth` serves a document with no layout yet.
 */
export function visibleWidth(): number {
  return document.body?.clientWidth || window.innerWidth;
}

/** The arithmetic of `placeOverlay`, without the DOM. */
export function overlayPosition(
  anchor: DOMRect,
  box: { width: number; height: number },
  position: OverlaySide,
  viewport: { width: number; height: number },
  { align = "center", gap = GAP }: OverlayOptions = {}
): OverlayPosition {
  if (position === "top" || position === "bottom") {
    let left = align === "start" ? anchor.left
      : align === "end" ? anchor.right - box.width
      : anchor.left + anchor.width / 2 - box.width / 2;
    if (left + box.width > viewport.width - EDGE_MARGIN) {
      left = viewport.width - EDGE_MARGIN - box.width;
    }
    if (left < EDGE_MARGIN) left = EDGE_MARGIN;

    const above = anchor.top - gap - box.height;
    const below = anchor.bottom + gap;
    // The preferred side wins unless it lacks room. A point has nothing to
    // cover, so its box slides along the window edge and does not jump across.
    const useAbove = position === "top"
      ? above >= EDGE_MARGIN
      : anchor.height > 0 && below + box.height > viewport.height - EDGE_MARGIN;
    let top = useAbove ? above : below;
    if (top + box.height > viewport.height - EDGE_MARGIN) {
      top = viewport.height - EDGE_MARGIN - box.height;
    }
    if (top < EDGE_MARGIN) top = EDGE_MARGIN;
    return {
      top,
      left,
      arrowSide: clearsAnchor(top, box.height, anchor.top, anchor.bottom, useAbove)
        ? (useAbove ? "top" : "bottom")
        : null,
      arrowOffset: arrowOffset(anchor.left + anchor.width / 2, left, box.width),
    };
  }

  let left: number;
  let arrowSide: "left" | "right";

  if (position === "left") {
    left = anchor.left - gap - box.width;
    arrowSide = "left";

    // Flip to the right when the left has no room.
    if (left < EDGE_MARGIN) {
      left = anchor.right + gap;
      arrowSide = "right";
    }
  } else {
    left = anchor.right + gap;
    arrowSide = "right";

    // Flip to the left when the right has no room.
    if (left + box.width > viewport.width - EDGE_MARGIN) {
      left = anchor.left - gap - box.width;
      arrowSide = "left";
    }
  }

  // The flip can overflow the opposite edge in a narrow window. The right is
  // clamped first, so a box wider than the window keeps its start on screen.
  if (left + box.width > viewport.width - EDGE_MARGIN) {
    left = viewport.width - EDGE_MARGIN - box.width;
  }
  if (left < EDGE_MARGIN) left = EDGE_MARGIN;

  let top =
    anchor.top + anchor.height / 2 - box.height / 2;

  // The bottom first, for the same reason: the first line survives.
  if (top + box.height > viewport.height - EDGE_MARGIN) {
    top = viewport.height - EDGE_MARGIN - box.height;
  }
  if (top < EDGE_MARGIN) top = EDGE_MARGIN;

  return {
    top,
    left,
    arrowSide: clearsAnchor(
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
