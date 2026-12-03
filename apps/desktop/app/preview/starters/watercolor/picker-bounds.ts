import type { PhaseBounds } from "@symbiosis-lab/moss-watercolor/model";

/** Where the picker's leg stops showing the outgoing print alone and starts showing the incoming one alone: the sim
 *  plays with these (`PICKER_PRESET`), and every phase computed for a leg uses them. Symmetric, because a leg read
 *  backward is the reverse leg at 1 - p only then (the package's `turnAt` refuses anything else). */
export const PICKER_BOUNDS: PhaseBounds = { outEnd: 0.1, inStart: 0.9 };
