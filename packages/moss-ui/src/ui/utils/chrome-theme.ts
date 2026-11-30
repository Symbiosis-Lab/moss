/**
 * Pure helpers to choose the floating-chrome appearance ("light"|"dark") from
 * the previewed page's effective background color. No DOM access — unit-tested.
 *
 * Why a contrast-maximizing threshold (~0.179) instead of 0.5: we want the glyph
 * color (dark on "light" chrome, light on "dark" chrome) to maximize WCAG contrast
 * against the backdrop. The crossover where black vs white text give equal contrast
 * is relative luminance ~0.179 ((L+0.05)^2 = 0.05*1.05). A dead-band avoids flip
 * oscillation as the user navigates between near-threshold pages.
 */

import { parseColour, relativeLuminance } from '@symbiosis-lab/moss-syntax';

const THRESHOLD = 0.179;
const DEAD_BAND = 0.06;

export function effectiveChromeTheme(
  color: string | null | undefined,
  previous: "light" | "dark" | null,
): "light" | "dark" | null {
  const parsed = color ? parseColour(color.trim()) : null;
  if (!parsed) return null;
  const L = relativeLuminance(parsed.rgb);
  if (L > THRESHOLD + DEAD_BAND) return "light";
  if (L < THRESHOLD - DEAD_BAND) return "dark";
  // Inside the dead-band: keep the previously-committed theme to avoid oscillation.
  if (previous) return previous;
  return L >= THRESHOLD ? "light" : "dark";
}
