/**
 * The programmatic editor open (`animateEditorOpen`), which replays the
 * drag-snap motion when code opens the editor, and the divider's open probe.
 *
 *  1. With no divider DOM (jsdom's default) the open jumps straight to the
 *     target instead of hanging.
 *  2. When the divider is present but requestAnimationFrame never fires (an
 *     occluded window, where WebKit pauses rAF), a timeout still brings the
 *     panel to its target width, so the editor is never stuck at 1px.
 *
 * The sweep itself is judged on-device.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

import { animateEditorOpen, initializeDivider, showDivider, hideDivider, isDividerOpen, updateDividerPosition, MOBILE_WIDTH } from '../divider';

describe('programmatic editor open — graceful degradation', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    document.body.innerHTML = '';
  });

  test('animateEditorOpen jumps to the target position when it cannot animate', () => {
    expect(() => animateEditorOpen(640)).not.toThrow();
    expect(mockInvoke).toHaveBeenCalledWith('set_divider_position', { position: 640, commit: true });
  });
});

describe('isDividerOpen — idempotency probe', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    document.body.innerHTML = `<div id="moss-webview-divider" style="display:none"></div>`;
    initializeDivider();
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  test('false when no divider element', () => {
    document.body.innerHTML = '';
    initializeDivider(); // re-init with no element
    expect(isDividerOpen()).toBe(false);
  });

  test('false when the divider is hidden (display:none)', () => {
    hideDivider(); // sets display:none
    expect(isDividerOpen()).toBe(false);
  });

  test('false when shown but still collapsed (< MOBILE_WIDTH)', () => {
    showDivider();
    updateDividerPosition(1); // ≈ freshly-created collapsed panel
    expect(isDividerOpen()).toBe(false);
  });

  test('true when shown AND at a real split width (≥ MOBILE_WIDTH)', () => {
    showDivider();
    updateDividerPosition(MOBILE_WIDTH + 100);
    expect(isDividerOpen()).toBe(true);
  });

  test('reopen after a real close reports COLLAPSED → grow-morph runs (regression guard)', () => {
    // Drives the REAL sequence with NO manual collapsed write: open → grow to a
    // real width → close (hideDivider) → fresh reopen. A stale width mirror would
    // make isDividerOpen() report "already open" on reopen and skip the morph
    // (editor stranded ~1px until the tokio backstop). hideDivider must reset the
    // mirror so the reopen runs animateEditorOpen.
    showDivider();
    updateDividerPosition(MOBILE_WIDTH + 100); // editor grew to a real width
    expect(isDividerOpen()).toBe(true);
    hideDivider();                              // close — resets the width mirror
    showDivider();                              // fresh reopen (panel recreated ~1px)
    expect(isDividerOpen()).toBe(false);        // → animateEditorOpen morph runs
  });
});

describe('rAF-stall safety net (window occluded → rAF paused)', () => {
  let rafSpy: { mockRestore: () => void };

  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    // Production divider DOM so canAnimateProgrammatic() is true (the rAF path).
    document.body.innerHTML = `
      <div id="moss-webview-divider"></div>
      <svg id="moss-divider-bump-svg"><path id="moss-divider-bump-path"></path><path id="moss-divider-bump-fill"></path></svg>
      <svg id="moss-divider-consequence-svg"><path id="moss-consequence-bump-path"></path><path id="moss-consequence-bump-fill"></path></svg>
    `;
    initializeDivider();
    showDivider();
    // Simulate an occluded window: rAF callbacks are registered but never fire.
    rafSpy = vi.spyOn(window, 'requestAnimationFrame').mockReturnValue(0);
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    rafSpy.mockRestore();
    document.body.innerHTML = '';
  });

  test('animateEditorOpen still reaches the target width when rAF never fires', () => {
    animateEditorOpen(640);
    // The rAF sweep can't run; before the deadline nothing has positioned it.
    expect(mockInvoke).not.toHaveBeenCalledWith('set_divider_position', { position: 640, commit: true });
    // After the fallback deadline, the panel is forced to the target width.
    vi.advanceTimersByTime(2000);
    expect(mockInvoke).toHaveBeenCalledWith('set_divider_position', { position: 640, commit: true });
  });

  test('hideDivider cancels a pending open-morph fallback (no stomp after teardown)', () => {
    // Open morph in flight (rAF stalled → relies on the fallback timer).
    animateEditorOpen(680);
    // An independent teardown (e.g. a non-morph ActionPanelClosed → hideDivider)
    // seizes the divider; it must cancel the pending fallback so it can't write
    // stale geometry onto the now-gone panel.
    hideDivider();
    mockInvoke.mockClear();
    vi.advanceTimersByTime(2000);
    expect(mockInvoke).not.toHaveBeenCalledWith('set_divider_position', { position: 680, commit: true });
  });
});
