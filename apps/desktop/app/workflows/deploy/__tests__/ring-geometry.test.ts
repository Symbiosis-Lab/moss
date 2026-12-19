/**
 * Ring geometry — the two mistakes that are invisible at 44px.
 *
 * Neither shows up in a screenshot review; both are
 * arithmetic, so they belong in a unit test rather than a render gate.
 */

import { describe, it, expect } from 'vitest';
import {
  RING_CIRCUMFERENCE,
  RING_STROKE,
  RING_VISUAL_GAP,
  arcGap,
  splitCircle,
} from '../ring-geometry';

describe('arcGap — the round-cap tax', () => {
  it('subtracts the stroke width on top of the visual gap', () => {
    // `stroke-linecap: round` paints stroke-width/2 past each geometric end, so
    // two neighbours eat a full stroke width of whatever gap is left. A
    // flat 1.5 for a 2.5 stroke is a net gap of MINUS 1.0: one continuous ring.
    expect(arcGap()).toBe(RING_VISUAL_GAP + RING_STROKE);
    expect(arcGap() - RING_STROKE).toBeGreaterThan(0);
  });

  it('the old flat 1.5 would have produced a negative visible gap', () => {
    expect(1.5 - RING_STROKE).toBeLessThan(0);
  });
});

describe('splitCircle — proportions survive the gaps', () => {
  it('reserves gaps BEFORE dividing, so drawn lengths stay proportional', () => {
    // The bug: subtracting a fixed gap from each arc taxes every arc the same
    // ABSOLUTE amount, so a small slice loses far more of ITSELF than a large
    // one and the arcs stop being the percentages they claim to be.
    const parts = splitCircle([6, 94]);
    const [small, large] = parts;
    const ratio = large.lengthFraction / small.lengthFraction;
    expect(ratio).toBeCloseTo(94 / 6, 5);
  });

  it('fills the whole circle: arcs plus gaps equal the circumference', () => {
    const parts = splitCircle([2, 5, 1]);
    const drawn = parts.reduce((a, p) => a + p.lengthFraction, 0) * RING_CIRCUMFERENCE;
    expect(drawn + parts.length * arcGap()).toBeCloseTo(RING_CIRCUMFERENCE, 6);
  });

  it('lays arcs end to end with exactly one gap between them', () => {
    const parts = splitCircle([1, 1, 1]);
    for (let i = 1; i < parts.length; i++) {
      const prevEnd = parts[i - 1].startFraction + parts[i - 1].lengthFraction;
      const gap = (parts[i].startFraction - prevEnd) * RING_CIRCUMFERENCE;
      expect(gap).toBeCloseTo(arcGap(), 6);
    }
  });

  it('a lone verb is a CLOSED ring — no gap, because it has no neighbour', () => {
    // Notching a single arc reads as damage, not as division.
    expect(splitCircle([7])).toEqual([{ startFraction: 0, lengthFraction: 1 }]);
  });

  it('an empty or zero-weight change set draws nothing', () => {
    expect(splitCircle([])).toEqual([]);
    expect(splitCircle([0, 0])).toEqual([]);
  });

  it('drops nothing when weights are wildly lopsided', () => {
    // 1-of-413 must still be drawn, not rounded away to a bare dot.
    const parts = splitCircle([1, 412]);
    expect(parts).toHaveLength(2);
    expect(parts[0].lengthFraction).toBeGreaterThan(0);
  });
});
