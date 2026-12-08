/**
 * Creates the picker's `WatercolorSim` on a canvas — the one place that
 * knows how the package's call surface meets moss's page.
 *
 * The wash is drawn against the colour behind the canvas; `pickerGround()` is
 * that colour, read when the sim is created and again by the driver whenever
 * the frame's prints go stale (a theme flip, a resize, a device-mode toggle).
 */

import { createSim, type Rect, type WatercolorPreset, type WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";
import { PICKER_BOUNDS } from "./picker-bounds";
import { sizeGridToAspect } from "./grid-size";

/**
 * The colour the wash is measured against: what the overlay shows behind the canvas, its computed background
 * (`--moss-color-bg`, or `--moss-color-surface` in mobile mode with the action panel open), so a theme flip and
 * a device-mode toggle both change it. The package reads the computed `rgb()` itself.
 */
export function pickerGround(): string {
  const overlay = document.getElementById("moss-preview-overlay");
  return overlay ? getComputedStyle(overlay).backgroundColor : getComputedStyle(document.documentElement).getPropertyValue("--moss-color-bg").trim();
}

/**
 * How a picker print disperses: as quietly as a wash can and still be one. The switch should draw less attention
 * than a plain crossfade, so one page softly bleeds into the other and the frame never goes blank or takes on a
 * colour of its own.
 *
 * A starter's page is mostly paper: only its text and pictures are pigment, a few per cent of the frame. The
 * package's defaults are tuned for the landing's colour plates, and on a page like this they leave nothing to see:
 * the stir mixes the ink into one even film, the sheet opens over the whole paper, the rinse flushes what is left
 * down to a pale wash, and the transparent ground then thins that to 35% at the middle of a leg.
 * So nothing is stirred, opened or flushed, and the pigment
 * keeps its depth through the leg.
 *
 * What remains is made quiet: a short recording, so the ink
 * bleeds a little way rather than running; the two pages overlapping over the middle 80% of the leg instead of
 * 16%, so the outgoing page is still there while the incoming one gathers and the middle is never an empty
 * sheet; and the wash's own look (refraction, pigment colour, the paper clearing) arriving over the first and
 * last 35% rather than 8%, so each end stays close to its page.
 */
export const PICKER_PRESET: Partial<WatercolorPreset> = {
  recStir: () => 0,
  recOpen: () => 0,
  recRinse: 0,
  drainFloor: 1,
  recDuration: 0.6,
  playOut: PICKER_BOUNDS.outEnd,
  playIn: PICKER_BOUNDS.inStart,
  endpointMargin: 0.35,
};

export function createPickerSim(canvas: HTMLCanvasElement, rect: () => Rect, frameW: number, frameH: number): WatercolorSim | null {
  const { texW, texH } = sizeGridToAspect(frameW, frameH);
  // grid-size already speaks in grid texels, so there is nothing to divide.
  // transparent ground: the canvas is pigment over nothing, so the overlay's live grid shows through the middle of a leg
  return createSim({ canvas, texW, texH, divisor: 1, rect, ground: "transparent", tint: pickerGround(), preset: PICKER_PRESET });
}
