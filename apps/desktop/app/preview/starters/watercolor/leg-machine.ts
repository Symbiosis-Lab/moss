/**
 * The leg state machine — new logic:
 * idle -> leg -> handoff -> idle, plus the two interruption paths the design
 * asks for ("4. Interruption (the frame stays interactive)"):
 *
 *  - a hover retarget mid-leg re-enters `leg` at a continuous (from, to, p)
 *    via the package's `turnAt`, never restarting at p = 0;
 *  - any real input (wheel/pointerdown/key) jumps straight to `handoff`, so
 *    the page is scrollable at once rather than waiting out the wash.
 *
 * Pure and time-free: the caller (the DOM-level driver) is the one thing
 * that knows wall-clock time, `--moss-starter-wash-ms`, and the engine; it
 * turns elapsed time into a `p` and feeds `tick` events here. This
 * file only ever asks "given the event, what is the next state" — there is
 * no clock, no WebGL, no DOM in it, so it is checkable without a browser
 * (the driver's tests mock the engine; this file needs no mock at all).
 */

import { turnAt } from "@symbiosis-lab/moss-watercolor/model";
import { PICKER_BOUNDS } from "./picker-bounds";

export type LegMachineState =
  | { kind: "idle"; current: string }
  /** `from` null: the leg dissolves from a mix baked when it turned, not from a starter's print. */
  | { kind: "leg"; from: string | null; to: string; p: number }
  | { kind: "handoff"; from: string | null; to: string };

export type LegMachineEvent =
  /** Hover dwell / click / keyboard asked for a new previewed starter. */
  | { type: "switchTo"; target: string }
  /** The driver advanced the leg's clock. */
  | { type: "tick"; p: number }
  /** A wheel, pointerdown, or key fired on the frame during a leg. */
  | { type: "input" }
  /** The driver finished the handoff's own bookkeeping (showed the live
   *  guest, unmounted the canvas) and the machine may settle to idle. */
  | { type: "handoffSettled" };

export function initialLegMachineState(current: string): LegMachineState {
  return { kind: "idle", current };
}

/** The next state, and what the driver must do on entering it: `"bake"` (only on a turn through the mix) bakes what is on screen as the new leg's outgoing side. */
export interface LegStep {
  state: LegMachineState;
  effect?: "bake";
}

export function stepLegMachine(state: LegMachineState, event: LegMachineEvent): LegStep {
  switch (event.type) {
    case "switchTo":
      return onSwitchTo(state, event.target);
    case "tick":
      return { state: onTick(state, event.p) };
    case "input":
      return { state: onInput(state) };
    case "handoffSettled":
      return { state: state.kind === "handoff" ? { kind: "idle", current: state.to } : state };
  }
}

function onSwitchTo(state: LegMachineState, target: string): LegStep {
  if (state.kind === "idle") {
    if (target === state.current) return { state };
    return { state: { kind: "leg", from: state.current, to: target, p: 0 } };
  }
  if (state.kind === "leg") {
    if (target === state.to) return { state };
    // Heading back to the print it is dissolving FROM: "A dissolving toward B at p" read from the other end is
    // "B dissolving toward A at 1 - p", exact because the bounds are symmetric.
    if (target === state.from) return { state: { kind: "leg", from: state.to, to: state.from, p: 1 - state.p } };
    const turn = turnAt(state.p, PICKER_BOUNDS);
    if (turn.from === "x") return { state: { kind: "leg", from: state.from, to: target, p: turn.p } };
    if (turn.from === "y") return { state: { kind: "leg", from: state.to, to: target, p: turn.p } };
    return { state: { kind: "leg", from: null, to: target, p: turn.p }, effect: "bake" };
  }
  // handoff: the live guest for `state.to` is already (about to be) shown —
  // a new target starts a fresh leg from it, at p = 0, same as idle.
  if (target === state.to) return { state };
  return { state: { kind: "leg", from: state.to, to: target, p: 0 } };
}

function onTick(state: LegMachineState, p: number): LegMachineState {
  if (state.kind !== "leg") return state;
  if (p >= 1) return { kind: "handoff", from: state.from, to: state.to };
  return { kind: "leg", from: state.from, to: state.to, p };
}

function onInput(state: LegMachineState): LegMachineState {
  // Input wins over animation: jump straight to handoff from wherever the
  // leg currently is, regardless of phase or p.
  if (state.kind === "leg") return { kind: "handoff", from: state.from, to: state.to };
  return state;
}
