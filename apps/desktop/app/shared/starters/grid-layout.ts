/**
 * Pure grid arithmetic for the starter preview frame.
 *
 * `GRID_SPACING` itself is NOT redeclared here — it is imported from the
 * grid package, the one place it is defined (a second constant would drift
 * silently).
 */

import { GRID_SPACING } from "@symbiosis-lab/moss-blueprint-grid";

export { GRID_SPACING };

/** Round a pixel offset to the nearest drawn grid line. */
export function snapToGrid(px: number, spacing: number = GRID_SPACING): number {
  return Math.round(px / spacing) * spacing;
}

/**
 * The one frame's size: the pane inset by one grid cell (`GRID_SPACING`) on
 * every side. Position never moves — every starter's guest iframe fills
 * this same fixed rect in turn (`starter-frame.ts`), so there is nothing
 * left to compute but its size.
 */
export interface FrameSize {
  frameWidth: number;
  frameHeight: number;
}

/** The frame's size for a given pane size — pure, called on mount and on
 *  every resize. */
export function frameSize(paneWidth: number, paneHeight: number): FrameSize {
  return {
    frameWidth: snapToGrid(paneWidth - 2 * GRID_SPACING),
    frameHeight: snapToGrid(paneHeight - 2 * GRID_SPACING),
  };
}


/** The viewport the registry's posters were screenshotted at (moss-registry
 *  `scripts/make-posters.cjs`: 1600x1000, DPR 1). */
export const POSTER_VIEWPORT_WIDTH = 1600;

/** How a guest page is laid out inside the frame: at `width` x `height` CSS px
 *  (the poster's viewport width, and as tall as the frame is at that scale),
 *  then scaled by `scale` down to the frame. */
export interface DesignViewport {
  scale: number;
  width: number;
  height: number;
}

/** The design viewport for a frame whose inside (padding box) is `innerW` x
 *  `innerH`. The width is always the poster's, so a starter's responsive CSS
 *  makes the same layout choices at any frame size and a poster, drawn at the
 *  same scale, is the live page's pixels. */
export function designViewport(innerW: number, innerH: number, designWidth: number = POSTER_VIEWPORT_WIDTH): DesignViewport {
  const scale = innerW / designWidth;
  return { scale, width: designWidth, height: Math.round(innerH / scale) };
}

/** The phone the device toggle shows: the normal preview's mobile frame is 390x844 CSS px
 *  (style.css `.moss-preview-container.mobile-mode #moss-preview-iframe`, and
 *  `MOBILE_WIDTH` in `divider.ts` is its 390). */
export const MOBILE_VIEWPORT = { width: 390, height: 844 } as const;

/** The frame's border (style.css `.moss-starter-frame`: 1px), which `FrameSize` includes. */
const FRAME_BORDER = 1;

/** The phone-shaped frame for a pane: a 390x844 inside (plus the border), centred, the pane inset by one
 *  grid cell, scaled down uniformly when the pane is too small to hold it and never up. `frameLeft` and
 *  `frameTop` centre it in the pane; desktop's frame sits at the grid inset instead. */
export function mobileFrameSize(paneWidth: number, paneHeight: number): FrameSize & { frameLeft: number; frameTop: number } {
  const room = 2 * (GRID_SPACING + FRAME_BORDER);
  const scale = Math.max(0.1, Math.min(1, (paneWidth - room) / MOBILE_VIEWPORT.width, (paneHeight - room) / MOBILE_VIEWPORT.height));
  const frameWidth = Math.round(MOBILE_VIEWPORT.width * scale) + 2 * FRAME_BORDER;
  const frameHeight = Math.round(MOBILE_VIEWPORT.height * scale) + 2 * FRAME_BORDER;
  return { frameWidth, frameHeight, frameLeft: Math.round((paneWidth - frameWidth) / 2), frameTop: Math.round((paneHeight - frameHeight) / 2) };
}

/** Whether a poster of `posterW` x `posterH` px, drawn `innerW` wide and top-aligned, reaches the bottom of a
 *  frame `innerH` tall (a frame taller than the poster's 1.6:1 would show blank below it). */
export function posterCovers(innerW: number, innerH: number, posterW: number, posterH: number): boolean {
  return posterW > 0 && (posterH * innerW) / posterW >= innerH - 1;
}
