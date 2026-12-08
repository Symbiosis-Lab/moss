/**
 * The starter picker's hover/select/key transitions, as a pure reducer.
 *
 * One state shape only: the preview always shows exactly one starter, so there is no
 * "nothing open" view to distinguish — `previewed` is always a valid index.
 * `selected` is `null` until a click/Enter commits one, and stays committed
 * across further hovering (`Leave` snaps `previewed` back to it rather than
 * clearing it).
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
  selected: number | null;
}

export type StarterPickerAction =
  /** Pointer move onto a different card. */
  | { type: "Hover"; index: number }
  /** Pointer leaves the card list: snap back to the selected card, if any. */
  | { type: "Leave" }
  /** Click or Enter on `index` — commits it as the selection. */
  | { type: "Select"; index: number }
  /** Arrow-key move: one step, clamped at the ends (no wrap, no skip). */
  | { type: "ArrowDown" }
  | { type: "ArrowUp" };

export function stepStarterPicker(
  state: StarterPickerState,
  action: StarterPickerAction,
  count: number,
): StarterPickerState {
  switch (action.type) {
    case "Hover":
      return action.index === state.previewed ? state : { ...state, previewed: action.index };
    case "Leave":
      return state.selected !== null && state.selected !== state.previewed
        ? { ...state, previewed: state.selected }
        : state;
    case "Select":
      return { previewed: action.index, selected: action.index };
    case "ArrowDown": {
      const next = Math.min(state.previewed + 1, count - 1);
      return next === state.previewed ? state : { ...state, previewed: next };
    }
    case "ArrowUp": {
      const next = Math.max(state.previewed - 1, 0);
      return next === state.previewed ? state : { ...state, previewed: next };
    }
  }
}
