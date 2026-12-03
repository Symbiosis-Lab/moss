/**
 * Commit semantics for `set_divider_position` (split-width corruption fix).
 *
 * One geometric fact, two write classes:
 *   - TRANSIENT frames (drag mousemoves, morph sweeps): move the native
 *     webview bounds only — `commit: false`.
 *   - COMMITS (drag release, open-morph finalize/degraded jump): also persist
 *     the value as the user's chosen split (`DividerState.position`) —
 *     `commit: true`.
 *
 * Before this contract, every frame ≥ MIN_PANEL_WIDTH persisted: a close
 * morph's sweep (500→0) always left position at its last frame ≥390, so the
 * saved split silently degraded toward the minimum on every close (500 → 429 on an
 * interrupted close).
 *
 * divider.ts holds module-level state → fresh module per test via
 * vi.resetModules() + dynamic import (the divider-coalescing.test.ts idiom).
 */

import { describe, test, expect, vi, beforeEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

type DividerModule = typeof import('../divider');

async function freshDivider(): Promise<DividerModule> {
  vi.resetModules();
  return await import('../divider');
}

function sends(): Array<{ position: number; commit: boolean }> {
  return mockInvoke.mock.calls
    .filter(([cmd]) => cmd === 'set_divider_position')
    .map(([, args]) => args as { position: number; commit: boolean });
}

async function flushPromises(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe('set_divider_position commit semantics', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'get_divider_info') return Promise.resolve([500, 1400]);
      return Promise.resolve(null);
    });
    document.body.innerHTML = `<div id="moss-webview-divider" style="display:none"></div>`;
    Object.defineProperty(window, 'innerWidth', {
      value: 1400,
      writable: true,
      configurable: true,
    });
  });

  test('drag mousemove frames are transient; the release commits', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();

    const el = document.getElementById('moss-webview-divider')!;
    el.dispatchEvent(new MouseEvent('mousedown', { screenX: 500, bubbles: true }));
    await flushPromises(); // async handleMouseDown completes (get_divider_info)

    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 540 }));
    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 560 }));
    document.dispatchEvent(new MouseEvent('mouseup', {}));
    await flushPromises();

    const all = sends();
    expect(all.length).toBeGreaterThanOrEqual(2);
    // Every send before the release is a transient frame.
    for (const frame of all.slice(0, -1)) {
      expect(frame.commit).toBe(false);
    }
    // The release commits the final position.
    const last = all[all.length - 1];
    expect(last).toEqual({ position: 560, commit: true });
  });

  test('degraded programmatic open (no morph DOM) commits its target', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();

    divider.animateEditorOpen(640);
    await flushPromises();

    expect(sends()).toContainEqual({ position: 640, commit: true });
  });
});
