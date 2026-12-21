/**
 * Ring geometry — the ONE source of truth for the circle drawn around the
 * publish button.
 *
 * Two different rings share that circle, time-multiplexed: the resting
 * composition ring (what will change, before you publish) and the ShipRing
 * (how far along each channel is, during a publish). Because they are the same
 * circle at different moments, they must agree on radius, stroke and — the part
 * that is easy to get wrong — the gap between arcs. Two constants would mean
 * the gaps visibly change width at the instant of publish.
 *
 * ## The linecap tax
 *
 * `stroke-linecap: round` paints an extra `stroke-width / 2` PAST each
 * geometric end of a dash. Two neighbouring arcs therefore eat a full
 * `stroke-width` of whatever gap you leave between them: subtracting 1.5 units
 * for a 2.5-wide stroke is a net gap of −1.0, and the "segments" render as one
 * continuous ring.
 *
 * So the length subtracted per arc is the VISUAL gap plus the stroke width —
 * `arcGap()` — and the visual gap is the number you actually tune.
 *
 * Measured by rasterising the ring and sampling 7200 points along the orbit:
 * a 2.2 visual gap yields 2.15–2.18 units of unpainted arc. Eyeballing it at
 * 44px does not work.
 */

/** Ring radius in the 44×44 viewBox (the button is 36px + a 4px inset). */
export const RING_R = 20;

/** Stroke width of the verb / channel arcs. */
export const RING_STROKE = 2.5;

export const RING_CIRCUMFERENCE = 2 * Math.PI * RING_R;

/**
 * The gap you SEE between two neighbouring arcs, in viewBox units. Tuned at
 * 44px: below ~2 the arcs read as one ring, above ~3 the ring reads as dashed
 * rather than divided.
 */
export const RING_VISUAL_GAP = 2.2;

/**
 * Length to subtract from an arc so the visible gap after round caps is
 * `RING_VISUAL_GAP`. See "the linecap tax" above.
 */
export function arcGap(): number {
  return RING_VISUAL_GAP + RING_STROKE;
}

/**
 * The restyle hairline's orbit — a full circle OUTSIDE the verb arcs.
 *
 * The verb arcs occupy radius 18.75–21.25; this spans 22.0–23.2, clearing them
 * by 0.75. It cannot go inside: the button face ends at 18.0, leaving 0.75 of
 * room for a 1.2 stroke, where it grazes the disc and reads as a rim light.
 * Sharing the verbs' own orbit does not work either — now that the verb arcs
 * always fill the whole circle, they cover it everywhere but the gaps.
 */
export const HAIRLINE_R = 22.6;
export const HAIRLINE_STROKE = 1.2;

/**
 * Split a circle into `n` arcs of the given proportions, reserving the gaps
 * FIRST and then dividing what remains.
 *
 * Subtracting a fixed gap from each arc — the obvious way — taxes every arc the
 * same ABSOLUTE amount, so a 6% slice loses far more of itself than a 60% one
 * and the drawn lengths stop being the percentages they claim to be.
 *
 * @param weights proportions; need not sum to 1 (they are normalised)
 * @returns one `{ startFraction, lengthFraction }` per weight, in order
 */
export function splitCircle(
  weights: number[],
): Array<{ startFraction: number; lengthFraction: number }> {
  const total = weights.reduce((a, w) => a + w, 0);
  if (weights.length === 0 || total <= 0) return [];

  // A lone arc is 100% of the circle: a closed ring, with no gap to reserve
  // because it has no neighbour to clear.
  if (weights.length === 1) return [{ startFraction: 0, lengthFraction: 1 }];

  const gap = arcGap();
  const available = RING_CIRCUMFERENCE - weights.length * gap;
  const out: Array<{ startFraction: number; lengthFraction: number }> = [];
  let at = 0;
  for (const w of weights) {
    const drawn = (w / total) * available;
    out.push({
      startFraction: at / RING_CIRCUMFERENCE,
      lengthFraction: drawn / RING_CIRCUMFERENCE,
    });
    at += drawn + gap;
  }
  return out;
}
