import { describe, expect, it } from "vitest";
import { guestState } from "../active-guest";

describe("guestState", () => {
  it("is active only for the guest matching the target", () => {
    expect(guestState(1, 1, 0)).toBe("active");
    expect(guestState(0, 1, 0)).not.toBe("active");
    expect(guestState(2, 1, 0)).not.toBe("active");
  });

  it("is leaving only for the previous target, when there is one", () => {
    expect(guestState(0, 1, 0)).toBe("leaving");
    expect(guestState(2, 1, 0)).toBe("idle");
  });

  it("has no leaving guest on the first paint (previous is null)", () => {
    expect(guestState(0, 1, null)).toBe("idle");
    expect(guestState(1, 1, null)).toBe("active");
  });

  // Ablated: this is "the last target always wins, no queue" as a pure
  // property — a version that remembered more than one switch back (e.g. to
  // stage a queued transition) would need a history argument; this takes
  // only the immediately-previous target, so a burst of retargets
  // [0, 1, 2] in quick succession can only ever ask "is X active/leaving/
  // idle relative to the CURRENT and the ONE-BEFORE target", never replay
  // or get stuck on an intermediate one.
  it("depends only on the latest and one-before targets, not on the path taken to reach them", () => {
    // A burst 0 -> 1 -> 2: by the time it settles, only 1 (the target just
    // before 2) is leaving; 0 is idle exactly like a call that never saw it.
    expect(guestState(0, 2, 1)).toBe("idle");
    expect(guestState(0, 2, 1)).toBe(guestState(0, 2, 1));
    expect(guestState(1, 2, 1)).toBe("leaving");
  });
});
