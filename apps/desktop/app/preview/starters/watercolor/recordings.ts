/**
 * One recorded dispersion per PRINT, so a leg between any two starters finds both sides already recorded.
 *
 * Any starter can be hovered after any other, so each print is recorded once, alone, as the package's scene side
 * over its own footprint (a picker print is a whole opaque frame, so a wider footprint would add nothing to the
 * sheet), and a leg composes the two it needs.
 *
 * One recording is made at a time and finished before the next: the sim voids a half-made recording whenever a
 * different side records in between, so interleaving would restart work forever.
 */

import type { BakedSide, SceneSide, WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";

type Print = HTMLCanvasElement;

/** How strongly a print's colour is charged as it dissolves, as a multiple of what it shows. Under 1, because the
 *  package's display already saturates suspended pigment: at 2 the essays page's pale mint paper turned to cyan
 *  and a photograph to orange mud mid-leg; at 0.5 the wash keeps the pages' own colours (see `PICKER_PRESET` in
 *  create-sim.ts). */
export const PRINT_DOSE = 0.5;
/** How readily a print's ink lifts into the water, as a multiple of the package's rate. A quarter of it lets the
 *  ink bleed at its edges while most of the page stays where it is, instead of dissolving into one wash. */
export const PRINT_LIFT = 0.25;

/** What one leg plays: the outgoing side (a print's, or a mix baked when the leg turned), and the incoming print's side, or null for a leg that ends on nothing. */
export interface Leg {
  x: SceneSide | BakedSide;
  y: SceneSide | null;
}

interface Entry {
  print: Print;
  side: SceneSide;
}

export interface Recordings {
  /** Make `print` the one recorded for `index`. The same canvas is a no-op; a different one frees the old recording and starts over. */
  set(index: number, print: Print): void;
  has(index: number): boolean;
  /** Spend up to one frame's budget on the next unfinished recording. True while any remain. */
  pump(): boolean;
  /** True while any recording is unfinished. */
  pending(): boolean;
  /** The leg from `from` (a recorded index, or a baked mix) to `to` (a recorded index). With `to` null the leg ends on nothing: the outgoing print washes out completely. */
  compose(from: number | BakedSide, to: number | null): Leg;
  /** Spend up to one frame's budget on the first of the leg's own sides still unrecorded; a baked side is already whole. */
  recordFor(leg: Leg): void;
  /** The prints currently recorded, for a failure's log line. */
  prints(): Print[];
  /** Frees every recording. */
  dispose(): void;
}

export function createRecordings(sim: WatercolorSim, budget: number): Recordings {
  const entries = new Map<number, Entry>();

  const unrecorded = (side: SceneSide | BakedSide | null): side is SceneSide => !!side && !("baked" in side) && !sim.sideRecorded(side);
  const unfinished = (): Entry | undefined => {
    for (const e of entries.values()) if (unrecorded(e.side)) return e;
    return undefined;
  };

  return {
    set(index, print) {
      const prior = entries.get(index);
      if (prior?.print === print) return;
      if (prior) sim.freeSide(prior.side);
      entries.set(index, { print, side: sim.sceneSide(print, print, { dose: PRINT_DOSE, look: { lift: PRINT_LIFT } }) });
    },
    has: (index) => entries.has(index),
    prints: () => [...entries.values()].map((e) => e.print),
    pump() {
      const next = unfinished();
      if (!next) return false;
      sim.recordSide(next.side, budget);
      return unfinished() !== undefined;
    },
    pending: () => unfinished() !== undefined,
    compose(from, to) {
      const out = typeof from === "number" ? entries.get(from) : undefined;
      const x = typeof from === "number" ? out?.side : from;
      if (!x) throw new Error("compose needs a recorded print or a baked mix to start from");
      if (to === null) return { x, y: null };
      const inc = entries.get(to);
      if (!inc || inc === out) throw new Error("compose needs two distinct recorded prints");
      return { x, y: inc.side };
    },
    recordFor(leg) {
      const side = [leg.x, leg.y].find(unrecorded);
      if (side) sim.recordSide(side, budget);
    },
    dispose() {
      for (const e of entries.values()) sim.freeSide(e.side);
      entries.clear();
    },
  };
}
