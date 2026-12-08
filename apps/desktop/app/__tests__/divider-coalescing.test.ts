/**
 * Integration tests for the divider's coalesced `set_divider_position` channel
 * (latest-wins-sender wired into divider.ts) and the merge-morph completion
 * ordering it requires.
 *
 *  1. Drag burst → at most one invoke in flight; the latest position wins;
 *     intermediates are dropped; the trailing position is never lost (this
 *     also pins the un-throttling — under the old 16ms gate, same-tick
 *     mousemoves would collapse to a single send and drop the trail).
 *  2. Merge completion (a left snap's close) waits for the final
 *     sweep position's drain — the geometry is delivered BEFORE the caller's
 *     mode-changing teardown runs.
 *  3. A teardown (hideDivider) drops the queued pending position so it cannot
 *     trail in after the close.
 *  4. A teardown racing the drain-deferred completion suppresses it (the
 *     mergeCompletionGen guard) — the stale mode change must never fire.
 *
 * divider.ts holds module-level state → fresh module per test via
 * vi.resetModules() + dynamic import.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

type DividerModule = typeof import('../divider');

async function freshDivider(): Promise<DividerModule> {
  vi.resetModules();
  const { listen } = await import('../platform/listen');
  vi.mocked(listen).mockResolvedValue(() => {});
  return await import('../divider');
}

/** Gate every `set_divider_position` behind a manually-released resolver and
 *  track concurrency. `get_divider_info` resolves to [500, 1400]. */
function gateSetDivider() {
  const positions: number[] = [];
  const gates: (() => void)[] = [];
  let active = 0;
  let maxActive = 0;
  mockInvoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === 'get_divider_info') return Promise.resolve([500, 1400]);
    if (cmd === 'set_divider_position') {
      positions.push(args!.position as number);
      active++;
      maxActive = Math.max(maxActive, active);
      return new Promise<void>((resolve) => {
        gates.push(() => {
          active--;
          resolve();
        });
      });
    }
    return Promise.resolve(null);
  });
  return { positions, gates, maxConcurrent: () => maxActive };
}

function setupMinimalDOM(): void {
  document.body.innerHTML = `
    <iframe id="moss-preview-iframe"></iframe>
    <div id="moss-preview-overlay"></div>
    <div id="moss-webview-divider"></div>
  `;
}

/** Production DOM: divider + both bump-SVG pairs → canAnimateProgrammatic(). */
function setupProductionDOM(): void {
  document.body.innerHTML = `
    <div id="moss-webview-divider"></div>
    <svg id="moss-divider-bump-svg"><path id="moss-divider-bump-path"></path><path id="moss-divider-bump-fill"></path></svg>
    <svg id="moss-divider-consequence-svg"><path id="moss-consequence-bump-path"></path><path id="moss-consequence-bump-fill"></path></svg>
  `;
}

/** Real-timer microtask flush (macrotask hop). */
/** A left-snap drag released past the edge, every send it made acked: the merge sweep is next. */
async function snapLeft(g: ReturnType<typeof gateSetDivider>): Promise<void> {
  const divider = document.getElementById('moss-webview-divider')!;
  divider.dispatchEvent(new MouseEvent('mousedown', { screenX: 600, bubbles: true }));
  await vi.advanceTimersByTimeAsync(0);
  document.dispatchEvent(new MouseEvent('mousemove', { screenX: 40, clientY: 100, bubbles: true }));
  document.dispatchEvent(new MouseEvent('mouseup', { screenX: 40, clientY: 100, bubbles: true }));
  while (g.gates.length) {
    g.gates.shift()!();
    await vi.advanceTimersByTimeAsync(0);
  }
  g.positions.length = 0;
}

async function flush(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe('divider coalescing — drag path', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    setupMinimalDOM();
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  test('mousemove burst: one invoke in flight, latest wins, trailing position lands', async () => {
    const g = gateSetDivider();
    const d = await freshDivider();
    d.initializeDivider();

    const divider = document.getElementById('moss-webview-divider')!;
    divider.dispatchEvent(new MouseEvent('mousedown', { screenX: 600, bubbles: true }));
    await flush(); // resolve the geometry authority before testing the send queue

    for (const screenX of [610, 620, 630, 640]) {
      document.dispatchEvent(new MouseEvent('mousemove', { screenX, clientY: 100, bubbles: true }));
    }

    // First move sends synchronously (idle → dispatch); the burst behind it
    // collapses into the single pending slot. Under the old 16ms throttle,
    // same-tick moves 2-4 would have been dropped outright.
    expect(g.positions).toEqual([510]);
    expect(g.maxConcurrent()).toBe(1);

    g.gates[0]();
    await flush();
    // Only the latest queued position is sent; 520/530 are dropped.
    expect(g.positions).toEqual([510, 540]);
    expect(g.maxConcurrent()).toBe(1);

    g.gates[1]();
    await flush();

    document.dispatchEvent(new MouseEvent('mouseup', { screenX: 640, bubbles: true }));
    // mouseup's explicit send of the clamped cachedPosition lands last.
    expect(g.positions).toEqual([510, 540, 540]);
    g.gates[2]();
    await flush();
    expect(g.maxConcurrent()).toBe(1);
    expect(d.getDividerPosition()).toBe(540);
  });
});

describe('divider coalescing — morph completion ordering', () => {
  let rafCb: FrameRequestCallback | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    setupProductionDOM();
    rafCb = null;
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      rafCb = cb;
      return 1;
    });
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    document.body.innerHTML = '';
  });

  test('merge completion waits for the final sweep drain', async () => {
    const g = gateSetDivider();
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();

    // startTime = 0, every tick read = MERGE_DURATION + 1 → final frame.
    const onComplete = vi.fn();
    d.setOnSnapClose(onComplete);
    await snapLeft(g);
    expect(rafCb).toBeTruthy();

    vi.spyOn(performance, 'now').mockReturnValue(1e6);
    rafCb!(0); // final frame: sends 0 (gated), schedules completion on the drain
    expect(g.positions).toEqual([0]);
    expect(onComplete).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(0);
    // Still gated — the deferred completion must not fire before the IPC acks.
    expect(onComplete).not.toHaveBeenCalled();

    g.gates[0]();
    await vi.advanceTimersByTimeAsync(0);
    expect(onComplete).toHaveBeenCalledTimes(1);
  });

  test('teardown drops the queued pending sweep position', async () => {
    const g = gateSetDivider();
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();

    const nowSpy = vi.spyOn(performance, 'now');
    nowSpy.mockReturnValueOnce(0).mockReturnValueOnce(100).mockReturnValueOnce(150);

    d.animateEditorOpen(640);
    expect(rafCb).toBeTruthy();

    rafCb!(0); // tick at t≈0.33: sends an intermediate sweep position (in flight)
    expect(g.positions.length).toBe(1);
    rafCb!(0); // tick at t=0.5: queues a newer position in the pending slot
    expect(g.positions.length).toBe(1);

    d.hideDivider(); // teardown seizes the divider: pending must be dropped

    g.gates[0]();
    await vi.advanceTimersByTimeAsync(0);
    expect(g.positions.length).toBe(1); // pending never sent

    // The morph fallback was cleared by hideDivider — nothing fires later.
    await vi.advanceTimersByTimeAsync(3000);
    expect(g.positions.length).toBe(1);
  });

  test('a racing teardown suppresses the drain-deferred merge completion (gen guard)', async () => {
    const g = gateSetDivider();
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();

    const onComplete = vi.fn();
    d.setOnSnapClose(onComplete);
    await snapLeft(g);
    expect(rafCb).toBeTruthy();

    vi.spyOn(performance, 'now').mockReturnValue(1e6);
    rafCb!(0); // final frame: completion scheduled on the drain, state cleared
    expect(onComplete).not.toHaveBeenCalled();

    // Teardown wins the race BEFORE the in-flight send acks (e.g. an
    // ActionPanelClosed-driven hideDivider). It bumps the generation.
    d.hideDivider();

    g.gates[0]();
    await vi.advanceTimersByTimeAsync(0);
    // The deferred completion is stale — the mode change must NOT fire.
    expect(onComplete).not.toHaveBeenCalled();

    // hideDivider cleared the morph fallback too — nothing fires later either.
    await vi.advanceTimersByTimeAsync(3000);
    expect(onComplete).not.toHaveBeenCalled();

    // The invalidator owns the end state.
    expect(d.getDividerPosition()).toBe(0);
  });
});
