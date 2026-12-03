/**
 * Collapsed-pane edge affordance, LEFT edge — the "reopen the editor" strip the
 * SHELL paints while the editor pane is collapsed.
 *
 * The mirror image of `editor/edge-restore.ts`, which owns the RIGHT edge while
 * the editor is full-width — the shell cannot paint one pixel there, so the two
 * edges are two modules sharing one stylesheet
 * (`styles/shared/edge-restore.css`).
 *
 * Closing the pane leaves an invisible 24px strip that reopens it, rather than
 * removing every trace. `divider.ts` drives it and re-exports its public surface, because the
 * strip's whole contract is to sit in exact ANTI-PHASE with the divider:
 * `showDivider()` hides the strip (a panel owns those pixels — a different
 * gesture, a different cursor), `hideDivider()` shows it and fires the reveal.
 * Keeping both calls there is what makes the pairing checkable at a glance.
 *
 * This module owns almost nothing, and that is the design:
 *   - The hover reveal is pure CSS. `:hover` on a real element under a real
 *     cursor needs no JavaScript, and every attempt to help it has been a bug.
 *   - The open action belongs to app.ts. `setOnEdgeRestore` takes its existing
 *     editor-open path, so the edge can never fork a parallel one (the
 *     delegation pattern `setOnSnapClose` / `setOnSnapFull` use).
 *   - All that is left is the just-in-time hold: one class, one timer.
 */

let edgeRestoreElement: HTMLElement | null = null;
let onEdgeRestoreOpen: (() => void) | null = null;

// ── Just-in-time reveal ─────────────────────────────────────────────────
// Every collapse animates the mark in and holds it, so the place the pane went
// is marked at the moment it leaves. A one-shot first-run hint was rejected:
// NN/g measured instructional overlays fading from memory in ~20 seconds, so a
// hint that fires before the user knows what it is for is gone by the time it
// would matter. This is the contextual just-in-time version they prescribe.
//
// The hold is UNCONDITIONAL: 1.2s from the collapse, then the class comes off,
// full stop. It is a timed hint, and a timed hint that can decide to keep
// running is not timed.
//
// The design also promises the mark never fades out from under the cursor —
// and CSS `:hover` is what keeps that promise, painting the tab for exactly as
// long as a real pointer is on a real element, whether or not `.is-revealed`
// is set. Do not track the pointer position to extend the hold: a
// `pointermove` listener on the shell document receives nothing while the
// cursor is inside `#moss-preview-iframe`, so the remembered coordinates
// freeze at a stale "hit" that no `pointerleave` ever corrects, and the tab
// stays painted over the user's site.
//
// So: no seed, no remembered position, no grace. If the engine has not yet
// applied `:hover` to an element unhidden under a stationary cursor, the mark
// fades and the user's next movement brings it back after the standard dwell.
// That is a self-healing 1.2s cosmetic miss, traded for a state this module
// can no longer get stuck in.
const REVEAL_HOLD_MS = 1200;
const REVEAL_CLASS = 'is-revealed';
let revealTimer: ReturnType<typeof setTimeout> | null = null;

/** Wire the left edge's click action. The strip owns no open logic — app.ts
 *  passes its existing editor-open path so the edge can never fork a parallel
 *  one (the same delegation pattern as setOnSnapClose/setOnSnapFull). */
export function setOnEdgeRestore(cb: () => void): void { onEdgeRestoreOpen = cb; }

/** Arm the left edge (the editor pane is collapsed — nothing is painted, but
 *  the 24px strip is live). */
export function showEdgeRestore(): void {
  edgeRestoreElement?.removeAttribute('hidden');
}

/** Disarm the left edge (a panel is open — the divider owns those pixels, and
 *  it is a different gesture with a different cursor). */
export function hideEdgeRestore(): void {
  edgeRestoreElement?.setAttribute('hidden', '');
  endReveal();
}

/** Test/consumer hook: is the left edge currently armed? */
export function isEdgeRestoreArmed(): boolean {
  return !!edgeRestoreElement && !edgeRestoreElement.hasAttribute('hidden');
}

/** Animate the mark in and hold it for ~1.2s, marking the place the pane just
 *  went. Fired on collapse by ANY route — divider drag, the titlebar ✎, ⌘E,
 *  the layout button — because a keyboard user needs the pointer affordance
 *  located just as much as a mouse user. Reduced motion jump-cuts (CSS drops
 *  the fade; the hold is unchanged). Shows the capsule only: the chevron is
 *  gated on a real pointer, and a collapse puts none near the edge. */
export function revealEdgeRestore(): void {
  if (!edgeRestoreElement || !isEdgeRestoreArmed()) return;
  edgeRestoreElement.classList.add(REVEAL_CLASS);
  if (revealTimer !== null) clearTimeout(revealTimer);
  revealTimer = setTimeout(() => {
    revealTimer = null;
    endReveal();
  }, REVEAL_HOLD_MS);
}

/** Test hook: is the just-in-time reveal currently holding the mark open? */
export function isEdgeRestoreRevealed(): boolean {
  return !!edgeRestoreElement && edgeRestoreElement.classList.contains(REVEAL_CLASS);
}

function endReveal(): void {
  if (revealTimer !== null) {
    clearTimeout(revealTimer);
    revealTimer = null;
  }
  edgeRestoreElement?.classList.remove(REVEAL_CLASS);
}

/**
 * Bind the strip. Called once, from `initializeDivider`.
 *
 * The strip is a plain click target (WCAG 2.2 SC 2.5.7 — reopening never
 * requires a drag). The shell window only exists with a folder open, and no
 * panel is open at init, so the strip starts ARMED; showDivider/hideDivider
 * keep it in anti-phase with the divider from then on. No reveal here: init is
 * not a collapse, and a hint fired before anything happened is the first-run
 * overlay this design rejected.
 */
export function initEdgeRestore(): void {
  edgeRestoreElement = document.getElementById('moss-edge-restore');
  edgeRestoreElement?.addEventListener('click', () => { onEdgeRestoreOpen?.(); });
  showEdgeRestore();
}
