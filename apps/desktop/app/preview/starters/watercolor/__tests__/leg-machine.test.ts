import { describe, expect, it } from "vitest";
import { initialLegMachineState, stepLegMachine, type LegMachineEvent, type LegMachineState } from "../leg-machine";
import { PICKER_BOUNDS } from "../picker-bounds";

/** The state a step lands in, for the tests that are about states rather than effects. */
const next = (state: LegMachineState, event: LegMachineEvent) => stepLegMachine(state, event).state;

describe("picker bounds", () => {
  it("are symmetric, which the reverse turn (1 - p) and the package's turnAt both rely on", () => {
    expect(PICKER_BOUNDS.outEnd).toBeCloseTo(1 - PICKER_BOUNDS.inStart, 12);
  });
});

describe("leg machine: idle -> leg -> handoff -> idle", () => {
  it("starts idle", () => {
    expect(initialLegMachineState("a")).toEqual({ kind: "idle", current: "a" });
  });

  it("switchTo from idle starts a leg at p=0, out phase", () => {
    const s = next(initialLegMachineState("a"), { type: "switchTo", target: "b" });
    expect(s).toEqual({ kind: "leg", from: "a", to: "b", p: 0 });
  });

  it("switchTo to the current starter from idle is a no-op", () => {
    const start = initialLegMachineState("a");
    expect(next(start, { type: "switchTo", target: "a" })).toBe(start);
  });

  it("tick advances p within a leg", () => {
    let s: LegMachineState = next(initialLegMachineState("a"), { type: "switchTo", target: "b" });
    s = next(s, { type: "tick", p: 0.5 });
    expect(s).toEqual({ kind: "leg", from: "a", to: "b", p: 0.5 });
  });

  it("tick reaching p=1 moves to handoff", () => {
    let s: LegMachineState = next(initialLegMachineState("a"), { type: "switchTo", target: "b" });
    s = next(s, { type: "tick", p: 1 });
    expect(s).toEqual({ kind: "handoff", from: "a", to: "b" });
  });

  it("handoffSettled moves handoff to idle at the leg's destination", () => {
    const s = next({ kind: "handoff", from: "a", to: "b" }, { type: "handoffSettled" });
    expect(s).toEqual({ kind: "idle", current: "b" });
  });

  it("handoffSettled on idle/leg is a no-op", () => {
    const idle = initialLegMachineState("a");
    expect(next(idle, { type: "handoffSettled" })).toBe(idle);
  });
});

describe("leg machine: input wins over animation", () => {
  it("input mid-leg jumps straight to handoff, regardless of p/phase", () => {
    let s: LegMachineState = next(initialLegMachineState("a"), { type: "switchTo", target: "b" });
    s = next(s, { type: "tick", p: 0.5 });
    s = next(s, { type: "input" });
    expect(s).toEqual({ kind: "handoff", from: "a", to: "b" });
  });

  it("input while idle or already in handoff is a no-op", () => {
    const idle = initialLegMachineState("a");
    expect(next(idle, { type: "input" })).toBe(idle);
    const handoff: LegMachineState = { kind: "handoff", from: "a", to: "b" };
    expect(next(handoff, { type: "input" })).toBe(handoff);
  });
});

describe("leg machine: hover retarget mid-leg never restarts at p=0", () => {
  const legAt = (p: number, from: string | null = "a", to = "b"): LegMachineState => ({ kind: "leg", from, to, p });
  const turn = (state: LegMachineState, target: string) => stepLegMachine(state, { type: "switchTo", target });

  it("retargeting while only the outgoing print is on screen keeps it and p, swapping only the destination", () => {
    expect(turn(legAt(PICKER_BOUNDS.outEnd / 2), "c")).toEqual({ state: legAt(PICKER_BOUNDS.outEnd / 2, "a", "c") });
  });

  it("retargeting back to the print the leg is dissolving from reverses the leg at 1 - p (never from === to)", () => {
    const { state, effect } = turn(legAt(0.2), "a");
    expect(state).toMatchObject({ kind: "leg", from: "b", to: "a" });
    expect((state as { p: number }).p).toBeCloseTo(0.8, 10);
    expect(effect).toBeUndefined();
  });

  it("retargeting while the incoming print gathers alone dissolves again from it, as far as it had gathered", () => {
    const { state, effect } = turn(legAt(0.95), "c");
    expect(state).toMatchObject({ kind: "leg", from: "b", to: "c" });
    expect((state as { p: number }).p).toBeCloseTo(0.05, 10);
    expect(effect).toBeUndefined();
  });

  it("retargeting mid-mix bakes the mix and continues from it at its mixed end", () => {
    // 0.2 is in the picker's mix; the engine's default bounds would still call it the outgoing phase
    expect(turn(legAt(0.2), "c")).toEqual({ state: legAt(PICKER_BOUNDS.outEnd, null, "c"), effect: "bake" });
  });

  it("bakes only on the turn itself: the next tick and an outgoing-phase retarget from the mix carry no effect", () => {
    const turned = turn(legAt(0.5), "c").state;
    expect(stepLegMachine(turned, { type: "tick", p: 0.12 })).toEqual({ state: legAt(0.12, null, "c") });
    expect(turn(turned, "d")).toEqual({ state: legAt(PICKER_BOUNDS.outEnd, null, "d") });
  });

  it("a leg from a baked mix turns through its own mix again with a fresh bake", () => {
    expect(turn(legAt(0.5, null, "c"), "d")).toEqual({ state: legAt(PICKER_BOUNDS.outEnd, null, "d"), effect: "bake" });
  });

  it("retargeting to the leg's own destination is a no-op", () => {
    const before = legAt(0.5);
    expect(turn(before, "b").state).toBe(before);
  });

  it("a hop while in handoff starts a fresh leg from the handoff's destination", () => {
    expect(turn({ kind: "handoff", from: "a", to: "b" }, "c")).toEqual({ state: { kind: "leg", from: "b", to: "c", p: 0 } });
  });

  it("never produces p=0 for a genuinely mid-leg retarget (no visual restart)", () => {
    for (const p of [0.05, 0.3, 0.6, 0.95]) expect((turn(legAt(p), "c").state as { p: number }).p).toBeGreaterThan(0);
  });
});
