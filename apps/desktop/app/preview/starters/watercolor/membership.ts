/**
 * Membership — the pure half. "The
 * live guest is hidden with `visibility:hidden` one rAF after the canvas
 * has shown the print that stands for it. It is never half live and half
 * print, and never a frame with neither", ported
 * in spirit from `watercolor-morph.js`'s own `showMembers`/`release` (which
 * does the same one-rAF-delayed hide for the landing page's own live
 * elements) but reduced to the picker's one member: the guest iframe.
 *
 * This file only orders two events against two states — the actual one-rAF
 * delay is a real `requestAnimationFrame` call the DOM-level driver makes
 * (untestable here, and not worth mocking around: the ORDERING is what
 * matters and that is exactly what this state machine pins). `printShown`
 * fires once the canvas has painted the frame that stands in for the guest;
 * `handoff` fires when the leg reaches p=1 and the live guest takes back
 * over. Calling `printShown` before `handoff` has ever fired, and never
 * calling `handoff` before `printShown`, is the driver's job to arrange —
 * this module just refuses to show the guest on anything but `handoff`,
 * and to hide it on anything but `printShown`, so a call made out of order
 * cannot sneak a different transition in.
 */

export type MembershipState = "guest-visible" | "guest-hidden";

export type MembershipEvent = "printShown" | "handoff";

export const INITIAL_MEMBERSHIP: MembershipState = "guest-visible";

export function stepMembership(state: MembershipState, event: MembershipEvent): MembershipState {
  if (event === "printShown") return "guest-hidden";
  if (event === "handoff") return "guest-visible";
  return state;
}
