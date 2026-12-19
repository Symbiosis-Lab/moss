/**
 * Time -> position for the picker's leg. The package
 * (`@symbiosis-lab/moss-watercolor`) owns the three-phase model of a position `p`; what it has no opinion on is how `p`
 * advances. The landing drives it by scroll; the picker drives it by the
 * clock, through a symmetric ease-in-out so a leg starts and lands softly
 * (the same smootherstep the engine uses for its own timing curves).
 */

const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));

export function easeInOut(t: number): number {
  const x = clamp01(t);
  return x * x * (3 - 2 * x);
}

/**
 * The inverse of `easeInOut`, by bisection (smootherstep is a cubic; a UI
 * clock doesn't need the closed form). Used once per hover retarget: the
 * package's `turnAt` hands back the visual `p` to resume from, and the
 * wall clock needs the RAW time fraction that eases to it, so time keeps
 * flowing forward instead of the picture jumping.
 */
export function inverseEaseInOut(p: number): number {
  const target = clamp01(p);
  let lo = 0, hi = 1;
  for (let i = 0; i < 24; i++) {
    const mid = (lo + hi) / 2;
    if (easeInOut(mid) < target) lo = mid; else hi = mid;
  }
  return (lo + hi) / 2;
}
