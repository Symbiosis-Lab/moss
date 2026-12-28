/**
 * The editor's answer to a close. From the moment moss commits the close until
 * it hides the panel or the close is cancelled, the breathing drop breathes at
 * the page's centre, over the page, which stays in view. Rust says when (`editor:closing`,
 * `editor:sliding`, then `editor:close-ended`).
 */

import type { Unlisten } from '@symbiosis-lab/moss-ui/ui/host';
import { listen } from '../platform/listen';
import { breathe, dry, WET } from '../shared/breathing-drop';
import { dropCover } from '../shared/drop-cover';
import { mountOverlay } from '@symbiosis-lab/moss-ui/ui/shared/overlay-layer';

/**
 * The slide takes 0.3 s (panel_animator.rs). This page lays out a frame or more
 * behind the narrowing panel, so late in the slide the panel's edge would cut a
 * drop centred here; it dries to a dot and goes while the panel still holds it.
 */
const DRY_MS = 200;

let shown: { el: HTMLElement; canvas: HTMLCanvasElement; stop: () => void } | null = null;

export function showClosingDrop(): void {
  if (shown) return;
  const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const { el, canvas } = dropCover({ ink: token('--moss-color-text'), paper: token('--moss-color-bg') }, 'moss-editor-closing');
  el.setAttribute('aria-hidden', 'true');
  mountOverlay(el);
  shown = { el, canvas, stop: breathe(canvas, el, () => WET, { steady: true }) };
}

/** The panel has begun to slide shut: the drop dries to a dot, then goes. */
export function dryClosingDrop(): void {
  if (!shown) return;
  const me = shown;
  me.stop();
  me.stop = breathe(me.canvas, me.el, (ms) => {
    if (ms >= DRY_MS) { me.canvas.remove(); me.stop(); }
    return dry(Math.min(1, ms / DRY_MS), DRY_MS / 1000);
  });
}

/** Synchronous: a hidden webview parks its frames, so this never waits for one. */
export function hideClosingDrop(): void {
  if (!shown) return;
  shown.stop();
  shown.el.remove();
  shown = null;
}

export async function answerCloses(): Promise<Unlisten> {
  const offs = await Promise.all([
    listen('editor:closing', showClosingDrop),
    listen('editor:sliding', dryClosingDrop),
    listen('editor:close-ended', hideClosingDrop),
  ]);
  return () => offs.forEach((off) => off());
}
