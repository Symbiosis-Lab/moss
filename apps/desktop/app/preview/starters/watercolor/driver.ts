/**
 * The DOM-level leg driver: ties
 * `leg-machine.ts` (pure state), `ease.ts` (time -> p), `membership.ts`
 * (pure visibility ordering), `recordings.ts` (one recorded dispersion per
 * print) and a `WatercolorSim` from `@symbiosis-lab/moss-watercolor` (an
 * injected fake in tests) into one object `starter-frame.ts` calls on every
 * `switchTo`. The package owns the simulation, the recording/playback and
 * the three-phase model; this file owns only the clock and the DOM.
 *
 * Lifecycle per continuous run (one or more retargeted legs back to back):
 * idle -> leg (-> leg...) -> handoff -> idle. At most one guest is hidden
 * (the one live when the run started) and `endRun` restores it on every exit
 * — every retarget in between changes only which print the canvas is
 * dissolving toward, never which guest is live, because no guest is ever live
 * DURING a leg (the canvas, topmost, covers the whole frame the entire time).
 * At rest exactly one guest is `active` (the latest target), none is hidden
 * and no canvas is mounted. A switch touching a placeholder, or made while
 * the document is hidden, crossfades instead.
 *
 * The sim and its canvas live for the whole picker session, not per run: the
 * recordings are GPU textures owned by the sim, and pre-recording them while
 * the picker idles (`prepare`/`printsChanged`/`printsStale`, metered one frame's budget at
 * a time, paused for the length of a run) is what lets the first hover play
 * with nothing left to record. Only the canvas's presence in the DOM is per
 * run (`mountCanvas` at the first frame, `removeCanvas` at handoff).
 *
 * Fallback: no sim (WebGL2 or `EXT_color_buffer_float` missing), a lost
 * context, `prefers-reduced-motion: reduce`, or no print available for a
 * target all route to `deps.fallbackSwitchTo`, `starter-frame.ts`'s own
 * pre-existing opacity-crossfade `data-state` assignment.
 *
 * Which leg a switch gets is decided by which prints are exact captures:
 * both -> the full wash; only the OUTGOING one -> a one-sided leg (the old
 * page washes out completely into the grid, then the live incoming guest
 * fades in from it: the first visit to a starter has no capture of it yet);
 * otherwise the crossfade. The one-sided leg is one run like any other:
 * canvas on top throughout, the same single exit, `--moss-starter-wash-ms`
 * its whole length split by `OUT_SHARE`.
 */

import { DEFAULT_PRESET, type BakedSide, type Rect, type WatercolorSim } from "@symbiosis-lab/moss-watercolor/engine";
import { legAt } from "@symbiosis-lab/moss-watercolor/model";

/** Where a one-sided leg's outgoing print is fully drained: the middle of a
 *  leg, where the package's `drain` curve bottoms out. */
const WASHED_OUT_AT = 0.5;
import { easeInOut, inverseEaseInOut } from "./ease";
import { initialLegMachineState, stepLegMachine, type LegMachineEvent, type LegMachineState } from "./leg-machine";
import { INITIAL_MEMBERSHIP, stepMembership, type MembershipState } from "./membership";
import { createRecordings, type Leg, type Recordings } from "./recordings";
import { PICKER_BOUNDS } from "./picker-bounds";
import { error as logError, info as logInfo } from "@symbiosis-lab/moss-ui/ui/log";
import { describePrint } from "./prints";
import { createLegReport, type LegReport } from "./leg-report";

export type { Rect };

/** A one-sided leg's share of the run spent washing the outgoing page out; the rest is the live page fading in. The one place the two phases are split, so they always add up to `--moss-starter-wash-ms`. */
const OUT_SHARE = 0.6;

/** The most a single frame advances the leg's clock. A frame later than this (the first one after the canvas
 *  mounts, a capture or a recording holding the main thread) counts as this long, so a stall delays the wash
 *  instead of skipping part of it; at 60, 120 or a throttled 30 frames a second the leg keeps wall-clock time. */
const MAX_FRAME_MS = 50;

export interface WatercolorDriverDeps {
  /** Creates a fresh, UNMOUNTED canvas sized to the current frame rect, or
   *  null when there is no frame to eventually mount into yet. Deliberately
   *  not inserted into the DOM here: a WebGL2 context can be created on a
   *  detached canvas, so a probe that is about to fail never mutates the
   *  live frame tree. */
  createCanvas(): HTMLCanvasElement | null;
  /** Inserts the canvas above every guest, topmost — once per run, at the
   *  run's first drawn frame. */
  mountCanvas(canvas: HTMLCanvasElement): void;
  /** Removes the canvas this driver mounted — at handoff or on fallback.
   *  The canvas (and the sim's context on it) is kept for the next run. */
  removeCanvas(canvas: HTMLCanvasElement): void;
  rect(): Rect;
  /** `--moss-starter-wash-ms`, read once per continuous run. */
  legMs(): number;
  reducedMotion(): boolean;
  /** The EXACT print (canvas) of a guest at its current rest state, or null
   *  when it has none — never seen at rest yet, changed since its last
   *  capture, or a capture is still on its way. There is no substitute print:
   *  a null here makes the switch crossfade. `mayWait` lets a leg start hold
   *  briefly for a capture already in flight; the idle pre-recording pass
   *  passes false and just takes what is there. */
  printFor(index: number, mayWait: boolean): Promise<HTMLCanvasElement | null>;
  /** The guest indices whose prints are worth recording ahead of time. */
  recordable(): number[];
  /** Whether a starter has a site (and so a print) to wash from or to.
   *  Unavailable placeholders have neither: any switch touching one crossfades. */
  washable(index: number): boolean;
  setGuestVisible(index: number, visible: boolean): void;
  /** Rest the frame on `index` with the opacity crossfade; `outgoing` is the
   *  guest that was on screen before (null: nothing to hold underneath). */
  fallbackSwitchTo(index: number, outgoing: number | null): void;
  /** Rest the frame on `index` at once, no fade: the wash canvas has just
   *  shown the destination's print, so fading its live guest in would blank
   *  the frame for the length of the crossfade. */
  settleTo(index: number): void;
  /** The wash canvas has just gone fully clear: fade guest `index`'s live page in from the grid over `ms`, every other guest out of sight. The canvas stays up (clear) until the run's handoff. */
  fadeIn(index: number, ms: number): void;
  /** Creates the sim on `canvas`, or null when the platform can't run it. */
  createSim(canvas: HTMLCanvasElement, rect: () => Rect): WatercolorSim | null;
  /** The colour behind the canvas, which the wash's pigment is measured against. */
  ground(): string;
}

export interface WatercolorDriver {
  switchTo(index: number): void;
  /** Creates the sim and starts recording every recordable print while idle. */
  prepare(): void;
  /** False once the platform is known unable to run a leg (no WebGL2 or float extension) or while reduced motion is asked for: no print is worth capturing then, since every switch crossfades. */
  available(): boolean;
  /** The set of prints changed but a leg's own are untouched (a new capture, a new guest): re-source and re-record while idle; a leg in flight plays on. */
  printsChanged(): void;
  /** The prints themselves went stale (theme, frame size, device mode): a leg in flight is drawing the old look, so it hands off at once, as input does, then prints are re-sourced and re-recorded. */
  printsStale(): void;
  /** A leg (or a run of retargeted legs) is in flight, until its handoff settles. */
  running(): boolean;
  dispose(): void;
}

/** The error's name and message (the native stack alone never says which of texImage2D's failures it was), the prints in play and the GL texture limit. */
function describeFailure(err: unknown, canvas: HTMLCanvasElement | null, prints: HTMLCanvasElement[]): string {
  const what = err instanceof Error ? `${err.name}: ${err.message}` : String(err);
  let maxTexture = "n/a";
  try {
    const gl = canvas?.getContext("webgl2");
    if (gl) maxTexture = String(gl.getParameter(gl.MAX_TEXTURE_SIZE));
  } catch { /* no context to ask */ }
  const stack = err instanceof Error && err.stack ? `\n${err.stack}` : "";
  return `${what}; prints: ${prints.map(describePrint).join(", ") || "none"}; MAX_TEXTURE_SIZE ${maxTexture}${stack}`;
}

/** The one line a leg leaves in the app log: how it will play, why not as a full wash when it will not, and where each print came from. `from` null is a leg that turned through a mix. */
function logLeg(from: number | null, to: number, kind: "full wash" | "one-sided wash" | "crossfade", reason: string | null, prints?: { outgoing: HTMLCanvasElement | null; incoming: HTMLCanvasElement | null }): void {
  const printed = prints ? `; outgoing ${prints.outgoing ? describePrint(prints.outgoing) : from === null ? "the baked mix" : "missing"}, incoming ${prints.incoming ? describePrint(prints.incoming) : "missing"}` : "";
  void logInfo(`starter leg ${from ?? "mix"} -> ${to}: ${kind}${reason ? ` (${reason})` : ""}${printed}`);
}

/** A leg end's guest index; null for the baked mix a turned leg starts from. */
const indexOf = (id: string | null): number | null => (id === null ? null : Number(id));

export function createWatercolorDriver(initialIndex: number, deps: WatercolorDriverDeps): WatercolorDriver {
  let legState: LegMachineState = initialLegMachineState(String(initialIndex));
  let membership: MembershipState = INITIAL_MEMBERSHIP;
  /** The guest that was live when the current run started; null at rest. */
  let originIndex: number | null = null;
  /** Every guest this driver has set `visibility:hidden` and not yet restored. */
  const hidden = new Set<number>();

  let canvas: HTMLCanvasElement | null = null;
  let mounted = false;
  let sim: WatercolorSim | null | undefined; // undefined = not yet created; null = unavailable on this platform
  let recordings: Recordings | undefined;
  let unsubscribeLost: (() => void) | undefined;
  /** The leg being played; undefined while a leg's prints are still resolving. */
  let leg: Leg | undefined;
  /** What the canvas shows: the last leg drawn and where. A turn through the mix bakes it. */
  let drawn: { leg: Leg; p: number } | null = null;
  /** The mix this run baked at its latest turn, the outgoing side of the leg after it; freed when the run ends. */
  let baked: BakedSide | null = null;

  let runToken = 0; // bumped on every run end/abort so stale async work no-ops
  let refreshToken = 0;
  /** How far the leg's clock has run, in ms, and the timestamp of the frame that last advanced it (null until
   *  the first frame of a leg, which draws where the leg stands and advances nothing). */
  let legElapsedMs = 0;
  let lastFrameMs: number | null = null;
  let legDurationMs = 0;
  /** The guest fading in, once a one-sided leg's canvas is clear; null before that and for a full wash. */
  let fadingIn: number | null = null;
  /** The run has drawn a frame: from then on its kind is fixed (a retarget no longer turns it into a one-sided leg). */
  let runDrawn = false;
  /** What this run has drawn so far, for the line it logs when it ends; null at rest. */
  let report: LegReport | null = null;
  let rafHandle: number | null = null;
  let pumpHandle: number | null = null;
  let disposed = false;
  document.addEventListener("visibilitychange", onVisibilityChange);

  function ensureSim(): boolean {
    if (sim) return true;
    if (sim === null) return false;
    const c = deps.createCanvas();
    if (!c) return false; // no frame yet — not a verdict on the platform
    const s = deps.createSim(c, deps.rect);
    if (!s) { sim = null; return false; } // never mounted — nothing to remove
    canvas = c;
    sim = s;
    recordings = createRecordings(s, DEFAULT_PRESET.stepsPerFrame);
    unsubscribeLost = s.onContextLost(() => {
      if (legState.kind === "idle") destroySim(); // nothing on screen depends on it
      else abortRun(latestTarget(), true);
    });
    c.addEventListener("wheel", onInput, { passive: true });
    c.addEventListener("pointerdown", onInput);
    c.addEventListener("keydown", onInput);
    return true;
  }

  /** The leg being played has no incoming print: the outgoing one washes out, then `fadingIn`'s live page fades in. */
  const oneSided = (): boolean => leg?.y === null;

  /** The machine's next state; a turn through the mix bakes what is on screen before anything else runs. */
  function step(event: LegMachineEvent): LegMachineState {
    const next = stepLegMachine(legState, event);
    if (next.effect === "bake" && next.state.kind === "leg") bakeDrawn(next.state.p);
    return next.state;
  }

  function onInput(): void {
    if (legState.kind !== "leg") return;
    legState = step({ type: "input" });
    if (legState.kind === "handoff") settleHandoff();
  }

  function unmountCanvas(): void {
    if (canvas && mounted) deps.removeCanvas(canvas);
    mounted = false;
  }

  /** Drops the sim, its canvas listeners and every recording — a lost
   *  context took the textures with it, and `dispose` must free the rest. */
  function destroySim(): void {
    unmountCanvas();
    if (canvas) {
      canvas.removeEventListener("wheel", onInput);
      canvas.removeEventListener("pointerdown", onInput);
      canvas.removeEventListener("keydown", onInput);
    }
    unsubscribeLost?.();
    recordings?.dispose();
    sim?.dispose();
    canvas = null;
    sim = undefined;
    recordings = undefined;
    unsubscribeLost = undefined;
  }

  function stopLoop(): void {
    if (rafHandle !== null) { cancelAnimationFrame(rafHandle); rafHandle = null; }
  }

  function stopPump(): void {
    if (pumpHandle !== null) { cancelAnimationFrame(pumpHandle); pumpHandle = null; }
  }

  /** Records one frame's budget per animation frame, only while no run is
   *  using the sim; a run stops it and handoff restarts it. */
  function startPump(): void {
    if (pumpHandle !== null || !recordings) return;
    const frame = () => {
      pumpHandle = null;
      if (disposed || !recordings || legState.kind !== "idle") return;
      try {
        if (recordings.pump()) pumpHandle = requestAnimationFrame(frame);
      } catch (err) { failRun(err); }
    };
    pumpHandle = requestAnimationFrame(frame);
  }

  /** Re-sources the exact print of every recordable guest (the visible one
   *  included: its at-rest capture is the print its next leg starts from) and
   *  queues the changed ones for recording. A guest with no fresh print is
   *  skipped; it has nothing to record. */
  async function refreshPrints(): Promise<void> {
    const token = ++refreshToken;
    for (const index of deps.recordable()) {
      const print = await deps.printFor(index, false);
      if (token !== refreshToken || disposed || !recordings) return;
      if (print) recordings.set(index, print);
    }
    startPump();
  }

  /** The one exit every run takes, whatever ends it (handoff, input, retarget
   *  to a placeholder, fallback, context loss, hidden document, dispose):
   *  stop the clock, take the canvas down and give EVERY guest this run hid its
   *  visibility back, so no path can leave a guest hidden. Bumping the token
   *  here also kills a pending delayed hide and any stale async print load (both check it). */
  function endRun(): void {
    stopLoop();
    const line = report?.line(canvas); // before the canvas comes down: its opacity is part of the line
    if (line) void logInfo(`starter leg ${originIndex} -> ${latestTarget()} ended: ${line}`);
    report = null;
    unmountCanvas();
    leg = undefined;
    drawn = null;
    if (baked) sim?.freeSide(baked);
    baked = null;
    fadingIn = null;
    runDrawn = false;
    runToken++;
    for (const index of hidden) deps.setGuestVisible(index, true);
    hidden.clear();
    membership = INITIAL_MEMBERSHIP;
  }

  /** Sim/context failure, an unavailable print or a placeholder target:
   *  resolve visually via the crossfade at `target` and drop the run. A lost
   *  context also drops the sim (next `switchTo` tries a fresh one); a merely missing print keeps it,
   *  and every recording with it. */
  function abortRun(target: string, destroy: boolean): void {
    const outgoing = fadingIn ?? originIndex; // what the user is looking at: the page fading in, once there is one
    endRun(); // guests come back BEFORE the crossfade takes over: visibility and data-state are independent
    if (destroy) destroySim();
    legState = initialLegMachineState(target);
    originIndex = null;
    deps.fallbackSwitchTo(Number(target), outgoing);
  }

  function latestTarget(): string {
    return legState.kind === "idle" ? legState.current : legState.to;
  }

  /** An engine error (record/compose/bake/play, a rejected print
   *  load) must never strand a switch: log it once, then resolve through the
   *  crossfade to the run's target, exactly like any other fallback. The sim
   *  is dropped too — after a throw its GL state can't be trusted. */
  function failRun(err: unknown): void {
    void logError(`starter wash failed, falling back to crossfade: ${describeFailure(err, canvas, recordings?.prints() ?? [])}`);
    if (legState.kind === "idle") destroySim(); // pre-recording failed: nothing on screen to resolve
    else abortRun(latestTarget(), true);
  }

  function settleHandoff(): void {
    if (legState.kind !== "handoff") return;
    const toIndex = Number(legState.to);
    endRun();
    legState = step({ type: "handoffSettled" });
    originIndex = null;
    deps.settleTo(toIndex);
    void refreshPrints(); // the settle capture may have replaced a print
  }

  /** A hidden document never runs requestAnimationFrame, so a leg could not
   *  progress: hand off at once instead of leaving the frame mid-wash. */
  function onVisibilityChange(): void {
    if (document.visibilityState === "hidden") onInput();
  }

  /** Bakes what the canvas shows as the outgoing side of the leg that turns from it, replacing the run's previous bake
   *  (which the drawn mix may itself have started from). The bake alone is then what the canvas shows, so nothing
   *  still holds the side just freed. */
  function bakeDrawn(turnedP: number): void {
    if (!sim || !drawn) throw new Error("a turn through the mix needs a drawn leg to bake");
    const { ux, uy, k } = legAt(drawn.p, PICKER_BOUNDS);
    const next = sim.bake(drawn.leg.x, ux, drawn.leg.y, uy, k, drawn.p);
    if (baked) sim.freeSide(baked);
    baked = next;
    drawn = { leg: { x: next, y: null }, p: turnedP };
  }

  /** `from` null: the leg starts from the run's baked mix, which has no print to ask for. */
  function startRunLeg(from: number | null, to: number, token: number): void {
    if (!ensureSim() || !canvas || !recordings) {
      logLeg(from, to, "crossfade", sim === null ? "no WebGL2 or float texture support" : "no frame to draw into");
      abortRun(String(to), false);
      return;
    }
    // The picture holds — nothing draws — until both prints are in hand (the
    // pump yields on its own: it only records while idle).
    stopLoop();
    leg = undefined;
    // The two prints resolve on their own schedules (one may wait for a capture in flight), so a guest can
    // change after its print resolved and before the other one did: ask again, without waiting, and take
    // only what is still the same exact print.
    const printOf = (i: number | null, mayWait: boolean) => (i === null ? Promise.resolve(null) : deps.printFor(i, mayWait));
    const exact = Promise.all([printOf(from, true), deps.printFor(to, true)]).then(([a, b]) =>
      Promise.all([a && printOf(from, false), b && deps.printFor(to, false)]).then(([a2, b2]) => [a2 === a ? a : null, b2 === b ? b : null] as const));
    exact.then(([a, b]) => {
      if (token !== runToken || legState.kind !== "leg" || !recordings || !canvas) return; // superseded or input already won
      // Only an exact OUTGOING print can start a one-sided leg, and only before the run has drawn anything.
      const outgoingMissing = from !== null && !a;
      if (outgoingMissing || (!b && runDrawn)) {
        logLeg(from, to, "crossfade", outgoingMissing ? "outgoing print missing" : "incoming print missing, and the run has already drawn", { outgoing: a, incoming: b });
        abortRun(latestTarget(), false);
        return;
      }
      try {
        if (from !== null && a) recordings.set(from, a);
        if (b) recordings.set(to, b);
        leg = recordings.compose(from ?? baked!, b ? to : null);
        logLeg(from, to, b ? "full wash" : "one-sided wash", b ? null : "incoming print missing", { outgoing: a, incoming: b });
        // `legState.p` is the leg's continuous visual p (0 for a fresh run, the
        // package's `turnAt` p for a hover retarget); the clock resumes from
        // the raw time that eases to exactly that p, so the picture never jumps.
        legElapsedMs = inverseEaseInOut(legState.p) * legDurationMs;
        lastFrameMs = null;
        if (!mounted) { deps.mountCanvas(canvas); mounted = true; report = createLegReport(legDurationMs); }
        if (rafHandle === null) rafHandle = requestAnimationFrame(tick);
      } catch (err) { failRun(err); }
    }, (err) => { if (token === runToken) failRun(err); });
  }

  function tick(now: number): void {
    rafHandle = null;
    if (legState.kind !== "leg" || !leg || !recordings || !sim) return;
    const token = runToken;
    if (lastFrameMs !== null) legElapsedMs += Math.min(MAX_FRAME_MS, Math.max(0, now - lastFrameMs));
    lastFrameMs = now;
    // p is the leg's VISUAL position throughout — eased, not the raw time
    // fraction — because that is what the package's `turnAt` and `legAt` key off.
    const raw = Math.min(1, legElapsedMs / legDurationMs);
    const p = easeInOut(raw);
    try {
      // a one-sided leg spends its first share washing the page out (to the package's drain floor at
      // the middle of a leg, where it is fully clear) and keeps the canvas clear for the rest
      const shown = oneSided() ? WASHED_OUT_AT * easeInOut(Math.min(1, raw / OUT_SHARE)) : p;
      recordings.recordFor(leg);
      const { ux, uy, k } = legAt(shown, PICKER_BOUNDS);
      sim.playSides(leg.x, ux, leg.y, uy, k, shown, { toNothing: leg.y === null });
      drawn = { leg, p: shown };
      if (canvas) report?.drew(canvas, shown, now);
    } catch (err) { failRun(err); return; }
    runDrawn = true;
    if (membership === "guest-visible" && originIndex !== null) {
      // The canvas has now drawn the print that stands in for the live
      // guest; hide the guest one frame later, never half live half print.
      const toHide = originIndex;
      requestAnimationFrame(() => {
        if (token !== runToken) return; // the leg moved on
        hidden.add(toHide);
        deps.setGuestVisible(toHide, false);
      });
      membership = stepMembership(membership, "printShown");
    }
    if (oneSided() && fadingIn === null && raw >= OUT_SHARE) {
      // The canvas has just drawn its last (clear) frame: the live page can come up under it, and
      // a guest this run had hidden (the origin, when it is the one coming back) must be visible to fade.
      const to = Number(legState.to);
      fadingIn = to;
      if (hidden.delete(to)) deps.setGuestVisible(to, true);
      deps.fadeIn(to, legDurationMs * (1 - OUT_SHARE));
    }
    legState = step({ type: "tick", p: oneSided() ? raw : p });
    if (legState.kind === "handoff") { settleHandoff(); return; }
    rafHandle = requestAnimationFrame(tick);
  }

  function printsChanged(): void {
    if (disposed || !recordings || legState.kind !== "idle") return;
    void refreshPrints();
  }

  return {
    switchTo(index) {
      if (disposed) return;
      const target = String(index);
      // A placeholder has no print and a hidden document never fires a frame:
      // in both cases a wash could not run (or finish), so the crossfade
      // takes the switch — and ends any run already in flight at its target.
      const restingOn = legState.kind === "idle" ? Number(legState.current) : null;
      const washBlocked =
        document.visibilityState === "hidden" ||
        !deps.washable(index) ||
        (restingOn !== null && (deps.reducedMotion() || !deps.washable(restingOn)));
      if (washBlocked) {
        const reason = document.visibilityState === "hidden" ? "document hidden"
          : !deps.washable(index) ? "incoming guest not available"
          : restingOn !== null && deps.reducedMotion() ? "reduced motion"
          : "outgoing guest not available";
        if (legState.kind === "idle") {
          if (legState.current === target) return;
          const outgoing = Number(legState.current);
          logLeg(outgoing, index, "crossfade", reason);
          legState = initialLegMachineState(target);
          deps.fallbackSwitchTo(index, outgoing);
        } else if (latestTarget() !== target) {
          logLeg(indexOf(legState.from), index, "crossfade", reason);
          abortRun(target, false);
        }
        return;
      }

      if (oneSided() && legState.kind === "leg") {
        // The wash-out is toward nothing, so a new target only changes which page fades in
        // afterwards; once a page is fading in, the crossfade takes it from there.
        if (target === legState.to) return;
        if (fadingIn !== null) abortRun(target, false);
        else legState = { ...legState, to: target };
        return;
      }

      const wasIdle = legState.kind === "idle";
      const before = legState;
      try { legState = step({ type: "switchTo", target }); } catch (err) { failRun(err); return; }
      if (legState === before) return; // already there / already heading there
      if (legState.kind !== "leg") return;

      if (wasIdle) {
        // The guest live when this run started is the ONE member ever
        // hidden/shown across however many retargets follow.
        originIndex = Number(legState.from);
        membership = INITIAL_MEMBERSHIP;
        legDurationMs = Math.max(1, deps.legMs());
      }
      runToken++;
      startRunLeg(indexOf(legState.from), Number(legState.to), runToken);
    },

    prepare() {
      if (disposed || deps.reducedMotion() || !ensureSim()) return;
      void refreshPrints();
    },

    available: () => !disposed && sim !== null && !deps.reducedMotion(),

    running: () => legState.kind !== "idle",

    printsChanged,

    printsStale() {
      if (disposed) return;
      // Before the handoff, in the same task: a recording made against the old ground is void from here on,
      // so no frame of this leg can be drawn against it.
      sim?.setTint(deps.ground());
      if (legState.kind === "leg") onInput(); // the handoff re-sources the prints
      else printsChanged();
    },

    dispose() {
      disposed = true;
      document.removeEventListener("visibilitychange", onVisibilityChange);
      endRun(); // the picker may close mid-leg: no guest stays hidden, no canvas stays mounted
      stopPump();
      destroySim(); // frees the recordings and the GL context — removing the element alone doesn't release it, and the driver is recreated every picker session
    },
  };
}
