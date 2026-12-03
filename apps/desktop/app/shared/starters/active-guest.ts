/**
 * Which guest-wrapper `data-state` applies after switching to `target`,
 * given `previous` (the target just before this switch, or `null` for the
 * picker's first paint) — pure, so "retargeting mid-fade just sets a new
 * final state" and "the last target always wins, no queue" are checkable
 * without a real DOM or a running CSS transition: the answer depends only
 * on `target` and `previous`, never on any switch before that, so there is
 * nothing to queue and nothing that can get stuck half-interrupted. The
 * actual opacity animation (the interruptible part) is the browser's own
 * CSS transition engine retargeting from whatever value it is currently
 * at, not something this function or any JS needs to model — see
 * `style.css`'s `.moss-starter-guest` doc for why `leaving` and `idle`
 * share one transition so a burst of switches never flashes the grid
 * underneath.
 */
export type GuestState = "active" | "leaving" | "idle";

export function guestState(index: number, target: number, previous: number | null): GuestState {
  if (index === target) return "active";
  if (previous !== null && index === previous) return "leaving";
  return "idle";
}
