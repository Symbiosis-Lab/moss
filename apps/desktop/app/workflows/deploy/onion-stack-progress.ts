/**
 * The publish flow's view of the machine-scoped OnionPress stack task.
 *
 * Two small pieces, one purpose — letting the wizard's 'starting' step SAY
 * what the wait is (pulling images, waiting for Tor) instead of spinning
 * silently for a minute:
 *
 *   - `subscribeOnionStackProgress` adapts the stack-download store (the SAME
 *     feed the catalog tile and ambient hairline consume — `bring_up` reports
 *     through the DetachedRegistry whether an install or a recovery drives it)
 *     into the modal's injected `subscribeStackProgress` seam.
 *   - `createStartingStepLine` / `syncStartingStepLine` render that reading as
 *     the `[data-slot="starting-step"]` line under the starting spinner.
 *
 * A standalone module rather than a corner of deploy-handler.ts because BOTH
 * command builders need the adapter: deploy-handler's publish path and
 * deployment.ts's claim-mode builder, which must not import deploy-handler
 * (that would close the app.ts → deployment.ts → deploy-handler.ts → app.ts
 * cycle `interim-no-circular` rejects). This module imports only the
 * stack-download store (no bindings, no @tauri-apps), so either side can share
 * it without a new violation.
 */

import {
  describeStackStep,
  getStackDownload,
  subscribeStackDownloads,
} from '../../settings/sections/stack-download';
import type { StackStartProgress } from './onionpress-commands';

/**
 * Push the store's current onionpress reading, then every change. `null`
 * readings mean no task is reporting (nothing installing/starting right now).
 */
export function subscribeOnionStackProgress(
  cb: (p: StackStartProgress | null) => void,
): () => void {
  const push = () => {
    const s = getStackDownload('onionpress');
    cb(s && s.phase === 'downloading' ? { pct: s.pct, detail: s.detail ?? null } : null);
  };
  push();
  return subscribeStackDownloads(push);
}

/** The live "what is happening" line for the starting spinner. Hidden while
 * there is nothing to say — the step's static label already covers that. */
export function createStartingStepLine(progress: StackStartProgress | null): HTMLElement {
  const el = document.createElement('p');
  el.className = 'onionpress-starting-step';
  el.setAttribute('data-slot', 'starting-step');
  el.setAttribute('role', 'status');
  applyStartingStep(el, progress);
  return el;
}

/** Patch the line in place (no re-render — the spinner beside it would restart
 * its animation on every feed tick). No-op once the step has left the DOM. */
export function syncStartingStepLine(
  root: ParentNode | null | undefined,
  progress: StackStartProgress | null,
): void {
  const el = root?.querySelector<HTMLElement>('[data-slot="starting-step"]');
  if (el) applyStartingStep(el, progress);
}

function applyStartingStep(el: HTMLElement, progress: StackStartProgress | null): void {
  const text = describeStackStep(progress?.detail ?? null);
  el.textContent = text ?? '';
  el.hidden = !text;
}
