/**
 * The starter picker's hover/select/key transitions, as a pure reducer.
 *
 * One state shape only: the preview always shows exactly one starter, so there is no
 * "nothing open" view to distinguish — `previewed` is always a valid index.
 * So is `selected`, the starter the button uses: click, Enter and the arrow
 * keys move both, a hover moves only `previewed`, and `Leave` snaps it back.
 *
 * This reducer is deliberately availability-blind: it moves `previewed`
 * wherever it's told, over an unavailable placeholder card same as any
 * other — hover/arrow navigation and "is this one worth fetching a live
 * preview for" are separate concerns. The caller (the editor controller)
 * checks `StarterRow.available` itself before calling `starterWant` for
 * whatever index this reducer lands on; a reducer-level skip would make an
 * expensive decision (a download) inside code whose only job is
 * arithmetic. Escape is NOT one of this reducer's actions — it always
 * returns to the four cards, a transition the reducer has no state for, so
 * the controller handles it directly.
 */

export interface StarterPickerState {
  previewed: number;
  selected: number;
}

export type StarterPickerAction =
  /** Pointer move onto a different card. */
  | { type: "Hover"; index: number }
  /** Pointer leaves the card list: snap back to the selected card. */
  | { type: "Leave" }
  /** Click or Enter on `index` — commits it as the selection. */
  | { type: "Select"; index: number }
  /** Arrow-key move: selects one step on, clamped at the ends (no wrap, no skip). */
  | { type: "ArrowDown" }
  | { type: "ArrowUp" };

/** `index` previewed and selected; the same object when it already is. */
function select(state: StarterPickerState, index: number): StarterPickerState {
  return index === state.previewed && index === state.selected ? state : { previewed: index, selected: index };
}

export function stepStarterPicker(
  state: StarterPickerState,
  action: StarterPickerAction,
  count: number,
): StarterPickerState {
  switch (action.type) {
    case "Hover":
      return action.index === state.previewed ? state : { ...state, previewed: action.index };
    case "Leave":
      return select(state, state.selected);
    case "Select":
      return select(state, action.index);
    case "ArrowDown":
      return select(state, Math.min(state.previewed + 1, count - 1));
    case "ArrowUp":
      return select(state, Math.max(state.previewed - 1, 0));
  }
}
