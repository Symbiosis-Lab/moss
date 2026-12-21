/**
 * Unit tests for runPanelSwap — the dip-to-background occupant cross-fade
 * primitive.
 *
 * What we test here:
 *  1. Overlay lifecycle: inserted before swap, removed after fadeOut.
 *  2. Swap fn called exactly once while overlay is present.
 *  3. Reentrancy: back-to-back calls run SEQUENTIALLY, no stuck overlay.
 *  4. Cursor + pointer-events contract: overlay never inherits not-allowed.
 *  5. Z-index contract: overlay sits in the band (below z-toast=200) per spec.
 *
 * jsdom has no CSS transition engine, so transitionend never fires. The _fade
 * helper's fallback setTimeout(resolve, ms + 200) controls timing. We use fake
 * timers to drive this deterministically.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

// Mock Tauri modules that divider.ts imports at the top level.
vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('../platform/listen', () => ({ emit: vi.fn(), listen: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

import { runPanelSwap } from '../divider';

const FADE_IN_MS = 160;
const FADE_OUT_MS = 220;
// _fade's fallback fires at ms + 200; we need to advance past both fades.
const AFTER_FADE_IN = FADE_IN_MS + 210;
const AFTER_FADE_OUT = FADE_OUT_MS + 210;

/** Find all swap overlays currently in the DOM. */
function overlays(): HTMLElement[] {
  return Array.from(
    document.querySelectorAll<HTMLElement>('.moss-panel-swap-overlay'),
  );
}

beforeEach(() => {
  vi.useFakeTimers();
  document.body.innerHTML = '';
});

afterEach(() => {
  vi.runAllTimers();
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('runPanelSwap overlay lifecycle', () => {
  test('overlay is inserted into body before swap() is called', async () => {
    const swapCallOrder: string[] = [];
    const swapFn = vi.fn(() => {
      // At this point the overlay must already be in the DOM (fade-in in progress).
      swapCallOrder.push('swap');
      const ol = overlays();
      expect(ol).toHaveLength(1);
    });

    // Start the swap (don't await yet — we control timing with fake timers).
    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });

    // After the fade-in fallback fires, swapFn should have been called.
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN);
    expect(swapFn).toHaveBeenCalledTimes(1);

    // Run out the fade-out then finish.
    await vi.advanceTimersByTimeAsync(AFTER_FADE_OUT);
    await swapPromise;

    expect(swapCallOrder).toEqual(['swap']);
  });

  test('overlay is removed from body after fadeOut completes', async () => {
    const swapFn = vi.fn();
    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });

    // Let fade-in + swap fire.
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN);
    // Overlay still present (fade-out hasn't run yet).
    expect(overlays()).toHaveLength(1);

    // Let fade-out run.
    await vi.advanceTimersByTimeAsync(AFTER_FADE_OUT);
    await swapPromise;

    // Overlay must be gone.
    expect(overlays()).toHaveLength(0);
  });

  test('swap() is called exactly once per runPanelSwap call', async () => {
    const swapFn = vi.fn();
    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN + AFTER_FADE_OUT);
    await swapPromise;
    expect(swapFn).toHaveBeenCalledTimes(1);
  });

  test('overlay cursor is default (not not-allowed), pointer-events is none', async () => {
    let capturedStyle: CSSStyleDeclaration | null = null;
    const swapFn = vi.fn(() => {
      const ol = overlays()[0];
      if (ol) capturedStyle = ol.style;
    });

    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN);
    expect(capturedStyle).not.toBeNull();
    expect(capturedStyle!.cursor).toBe('default');
    expect(capturedStyle!.pointerEvents).toBe('none');

    await vi.advanceTimersByTimeAsync(AFTER_FADE_OUT);
    await swapPromise;
  });

  test('overlay background uses --moss-color-bg CSS variable', async () => {
    let capturedBg: string | null = null;
    const swapFn = vi.fn(() => {
      const ol = overlays()[0];
      if (ol) capturedBg = ol.style.background;
    });

    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN);
    expect(capturedBg).toContain('--moss-color-bg');

    await vi.advanceTimersByTimeAsync(AFTER_FADE_OUT);
    await swapPromise;
  });

  test('z-index is between action-panel band and titlebar layer (below 200)', async () => {
    let capturedZIndex: string | null = null;
    const swapFn = vi.fn(() => {
      const ol = overlays()[0];
      if (ol) capturedZIndex = ol.style.zIndex;
    });

    const swapPromise = runPanelSwap(swapFn, { fadeInMs: FADE_IN_MS, fadeOutMs: FADE_OUT_MS });
    await vi.advanceTimersByTimeAsync(AFTER_FADE_IN);

    const z = parseInt(capturedZIndex ?? '0', 10);
    // Must be above the action-panel seal scrim (z≤10) but below titlebar/toast layer (200).
    expect(z).toBeGreaterThan(10);
    expect(z).toBeLessThan(200);

    await vi.advanceTimersByTimeAsync(AFTER_FADE_OUT);
    await swapPromise;
  });
});

describe('runPanelSwap reentrancy — sequential, never abort-mid-swap', () => {
  test('back-to-back swaps run sequentially; no stuck overlay', async () => {
    const order: string[] = [];
    let swapADone = false;

    const swapA = vi.fn(async () => {
      order.push('swapA-start');
      // swapA takes a moment.
      await new Promise<void>((res) => setTimeout(res, 50));
      swapADone = true;
      order.push('swapA-end');
    });

    const swapB = vi.fn(() => {
      // swapB must not run until swapA is completely done (fade-in + swap + fade-out).
      expect(swapADone).toBe(true);
      order.push('swapB');
    });

    const promiseA = runPanelSwap(swapA, { fadeInMs: 10, fadeOutMs: 10 });
    // Immediately queue swapB (latent: runs AFTER promiseA's full lifecycle).
    const promiseB = runPanelSwap(swapB, { fadeInMs: 10, fadeOutMs: 10 });

    // Advance past swapA's full lifecycle: fade-in + swapA (50ms) + fade-out.
    // Each _fade fallback fires at ms + 200 → 210ms each.
    await vi.advanceTimersByTimeAsync(210 + 50 + 210 + 50);
    await promiseA;
    await vi.advanceTimersByTimeAsync(210 + 210 + 50);
    await promiseB;

    // Both ran, in order, never concurrently.
    expect(order).toContain('swapA-start');
    expect(order).toContain('swapA-end');
    expect(order).toContain('swapB');
    // swapA must have fully completed (swapA-end) before swapB began.
    expect(order.indexOf('swapA-end')).toBeLessThan(order.indexOf('swapB'));
    // After both complete there must be no leftover overlay.
    expect(overlays()).toHaveLength(0);
  });

  test('no overlay stuck opaque even if swap() throws', async () => {
    const throwingSwap = vi.fn(() => {
      throw new Error('swap exploded');
    });

    // Attach a rejection handler immediately so vitest doesn't report
    // an unhandled rejection before our assertion gets to run.
    const swapPromise = runPanelSwap(throwingSwap, { fadeInMs: 10, fadeOutMs: 10 });
    const rejection = swapPromise.catch((e: unknown) => e);

    // Let the full lifecycle run (including fallback fade-out after throw).
    await vi.advanceTimersByTimeAsync(210 + 210 + 100);
    const err = await rejection;
    expect(err).toBeInstanceOf(Error);
    expect((err as Error).message).toBe('swap exploded');

    // No overlay should be stuck in the DOM.
    expect(overlays()).toHaveLength(0);
  });
});

describe('runPanelSwap with zero durations (synchronous path)', () => {
  test('zero ms durations run without transition (synchronous overlay lifecycle)', async () => {
    const swapFn = vi.fn();
    // With 0ms durations, _fade sets opacity synchronously (no setTimeout needed).
    const swapPromise = runPanelSwap(swapFn, { fadeInMs: 0, fadeOutMs: 0 });
    // No timers needed — should resolve as microtasks settle.
    await swapPromise;
    expect(swapFn).toHaveBeenCalledTimes(1);
    expect(overlays()).toHaveLength(0);
  });
});
