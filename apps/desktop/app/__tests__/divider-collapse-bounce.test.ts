/**
 * Regression guard — left-collapse must not bounce the body inset.
 *
 * When the user drags the divider LEFT past MOBILE_WIDTH and releases,
 * animateMerge(-1, ...) sweeps the boundary toward 0. The final animation frame
 * calls updateWebviewSizes(0) → setPanelWidthVar(0).
 *
 * setPanelWidthVar has NO fallback: `--preview-width-inset`
 * is `Math.max(0, px)` while tiled, and every writer passes the real boundary
 * (the Rust PreviewTiling event carries the calculator's x for both tiled and
 * untiled placements; the merge sweep passes its clamped sweepPos each frame).
 * So the final merge frame's px=0 writes inset=0 directly — there is no cached
 * lastOpenWidth to bounce back to. (The RIGHT-collapse path sweeps to
 * endPos=containerWidth>0, so px===0 never occurs and there is no bounce.)
 *
 * Invariant under test: on the left-collapse path the final merge frame
 * (boundary 0) writes inset=0, never a stale cached width.
 *
 * Test strategy:
 *  - Provide the SVG bump element so bumpSvg is non-null and canAnimate is true
 *    (the animation path where the bug lives).
 *  - Stub requestAnimationFrame to fire tick functions synchronously and stub
 *    performance.now to jump past MERGE_DURATION (300ms) so the first tick is
 *    the final one (t = 1).
 *  - Simulate: init → showDivider → mousedown (mocked get_divider_info) →
 *    mousemove into the left overshoot zone → mouseup (animateMerge(-1) sweeps
 *    to endPos=0). Assert --preview-width-inset is "0px" after the final frame.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

import {
  initializeDivider,
  showDivider,
  hideDivider,
  resetDividerPosition,
  updateDividerPosition,
} from '../divider';

/** The boundary-carrying var. */
function insetVar(): string {
  return document.documentElement.style.getPropertyValue('--preview-width-inset');
}

async function flushPromises(): Promise<void> {
  await new Promise((r) => setTimeout(r, 0));
}

describe('left-collapse: --preview-width-inset invariant', () => {
  // Track rAF callbacks so we can fire them synchronously after mouseup.
  let rafCallbacks: FrameRequestCallback[] = [];
  let nowValue = 0;

  beforeEach(() => {
    vi.clearAllMocks();
    rafCallbacks = [];
    nowValue = 0;

    // get_divider_info → [currentPosition, containerWidth]
    // Use 500px open position, 1200px total width.
    mockInvoke.mockImplementation((cmd: string) =>
      cmd === 'get_divider_info'
        ? Promise.resolve([500, 1200])
        : Promise.resolve(null),
    );

    // Stub requestAnimationFrame: capture every scheduled callback.
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length; // arbitrary handle
    });

    // Stub cancelAnimationFrame to be a no-op (prevents errors on cancel).
    vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => undefined);

    // Stub performance.now. The initial value is 0 (drag-start time);
    // we advance it to past MERGE_DURATION (300ms) before firing the first
    // tick so t = min(1, elapsed/300) = 1 — the final frame where the bug lands.
    vi.spyOn(performance, 'now').mockImplementation(() => nowValue);

    // Minimal DOM: divider + iframe + overlay + the SVG bump element.
    // The SVG element is critical: bumpSvg is looked up by id in
    // initializeDivider(), and canAnimate = bumpAmplitude > 0 && bumpSvg.
    // Without it, handleMouseUp takes the synchronous (no-animation) branch
    // that does NOT call updateWebviewSizes(0) and therefore avoids the bug.
    document.body.innerHTML = `
      <iframe id="moss-preview-iframe"></iframe>
      <div id="moss-preview-overlay"></div>
      <div class="moss-webview-divider" id="moss-webview-divider"></div>
      <svg id="moss-divider-bump-svg">
        <path id="moss-divider-bump-path"></path>
        <path id="moss-divider-bump-fill"></path>
      </svg>
      <svg id="moss-divider-consequence-svg">
        <path id="moss-consequence-bump-path"></path>
        <path id="moss-consequence-bump-fill"></path>
      </svg>
    `;

    Object.defineProperty(window, 'innerWidth', {
      value: 1200,
      writable: true,
      configurable: true,
    });

    resetDividerPosition();
    initializeDivider();
  });

  afterEach(() => {
    // restoreAllMocks() undoes the requestAnimationFrame/performance.now spies
    // this test installs (the sister divider-css-var.test.ts has no such spies).
    vi.restoreAllMocks();
    rafCallbacks = [];
    document.body.innerHTML = '';
    document.documentElement.style.removeProperty('--action-panel-width');
    document.documentElement.style.removeProperty('--preview-width-inset');
    // Reset module tiled/cached state so it doesn't leak across tests.
    hideDivider();
  });

  test('left-collapse never bounces the inset back to the stale raw overshoot', async () => {
    // ── Step 1: Open the panel at the split width ──────────────────────
    // The open inset comes from the authority, not a showDivider fallback.
    showDivider();
    updateDividerPosition(500); // authority seeds the open inset
    expect(insetVar()).toBe('500px'); // sanity: panel open at 500

    // ── Step 2: Mousedown on the divider ──────────────────────────────
    // The handler is async (awaits get_divider_info), so we flush promises.
    const divider = document.getElementById('moss-webview-divider')!;
    divider.dispatchEvent(new MouseEvent('mousedown', { screenX: 500, bubbles: true }));
    await flushPromises(); // isDragging = true after get_divider_info resolves

    // ── Step 3: Mousemove far left into overshoot zone ────────────────
    // dragStartPosition=500 (from mock), delta = 250-500 = -250
    // rawPosition = 500 + (-250) = 250
    // MOBILE_WIDTH = 390, so rawPosition (250) < MOBILE_WIDTH → overshoot zone
    // cachedPosition = rawPosition = 250  (the stale value the bug uses)
    // bumpAmplitude = min(BUMP_MAX_AMP=120, 390-250=140) = 120
    // bumpDirection = -1
    // clampedPosition = max(390, min(810, 250)) = 390
    // updateWebviewSizes(390) → setPanelWidthVar(390) → inset = 390px
    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 250, bubbles: true }));
    expect(insetVar()).toBe('390px'); // clamped boundary during drag

    // ── Step 4: Mouseup triggers left-collapse animation ─────────────
    // bumpDirection=-1, bumpAmplitude=120 > 0, bumpSvg is present →
    // canAnimate = true → animateMerge(-1, ...) is called → schedules rAF.
    //
    // IMPORTANT: do NOT advance performance.now yet — the startTime inside
    // animateMerge is captured at invocation time (nowValue = 0). Advancing
    // BEFORE mouseup would shift that base and require a different offset.
    document.dispatchEvent(new MouseEvent('mouseup', { screenX: 250, bubbles: true }));

    // There should be exactly one rAF callback scheduled (the first tick).
    expect(rafCallbacks.length).toBeGreaterThanOrEqual(1);

    // ── Step 5: Advance time to MERGE_DURATION + 1ms and fire the tick ─
    // MERGE_DURATION = 300ms. With nowValue = 301 when the tick reads
    // performance.now(), elapsed = 301 - 0 = 301 ≥ 300 → t = 1 → final frame.
    // Final frame: sweepPos = startPos + 1*(endPos - startPos), where startPos is
    // lastClampedPosition (=390, the MOBILE_WIDTH clamp), so 390 + 1*(0-390) = 0.
    // updateWebviewSizes(0) → setPanelWidthVar(0) → inset = Math.max(0, 0) = 0.
    nowValue = 301;
    const firstTick = rafCallbacks[0];
    rafCallbacks = [];
    firstTick(301); // argument = DOMHighResTimeStamp (unused; code uses performance.now())

    // ── Step 6: Assert the invariant ──────────────────────────────────
    // The collapse's final frame (boundary = 0) must write --preview-width-inset
    // to "0px", never to the stale raw overshoot "250px". The px value IS the
    // inset (no cachedPosition fallback), so the real 0 lands directly.
    expect(insetVar()).toBe('0px');
  });
});
