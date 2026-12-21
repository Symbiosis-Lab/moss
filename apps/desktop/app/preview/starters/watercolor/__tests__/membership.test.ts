import { describe, expect, it } from "vitest";
import { INITIAL_MEMBERSHIP, stepMembership } from "../membership";

describe("membership ordering", () => {
  it("starts with the guest visible (before any leg has run)", () => {
    expect(INITIAL_MEMBERSHIP).toBe("guest-visible");
  });

  it("the guest is hidden once the print frame has shown", () => {
    expect(stepMembership("guest-visible", "printShown")).toBe("guest-hidden");
  });

  it("the guest is shown again at handoff", () => {
    expect(stepMembership("guest-hidden", "handoff")).toBe("guest-visible");
  });

  it("a full leg's ordering: visible -> hidden (print shown) -> visible (handoff), never neither", () => {
    let s = INITIAL_MEMBERSHIP;
    s = stepMembership(s, "printShown");
    expect(s).toBe("guest-hidden");
    s = stepMembership(s, "handoff");
    expect(s).toBe("guest-visible");
  });

  it("handoff before any print has shown is a no-op (never hides without a print to stand in)", () => {
    expect(stepMembership("guest-visible", "handoff")).toBe("guest-visible");
  });

  it("a second printShown while already hidden stays hidden (idempotent)", () => {
    expect(stepMembership("guest-hidden", "printShown")).toBe("guest-hidden");
  });
});
