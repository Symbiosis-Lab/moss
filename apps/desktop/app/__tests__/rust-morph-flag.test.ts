/**
 * With `window.__MOSS_RUST_MORPH__` set, Rust drives the open sweep, so
 * `animateEditorOpen` returns without writing the divider or asking for frames.
 * Without it the JS path runs (divider-programmatic.test.ts).
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/plugin-log', () => ({ warn: vi.fn(), error: vi.fn() }));

import { animateEditorOpen, initializeDivider, showDivider } from '../divider';

/** Type-cast helper to set window globals in tests. */
const win = window as unknown as Record<string, unknown>;

describe('MOSS_RUST_MORPH=true: open morph early-returns, no IPC', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    win.__MOSS_RUST_MORPH__ = true;
    // Provide a divider DOM so canAnimateProgrammatic() would return true —
    // this proves the early-return fires BEFORE the animation path.
    document.body.innerHTML = `<div id="moss-webview-divider" style="display:block"></div>`;
    initializeDivider();
    showDivider();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    delete win.__MOSS_RUST_MORPH__;
  });

  test('animateEditorOpen does not call set_divider_position when Rust morph is active', () => {
    animateEditorOpen(640);
    // The Rust clock drives the geometry — the JS side must not touch it.
    expect(mockInvoke).not.toHaveBeenCalledWith(
      'set_divider_position',
      expect.anything(),
    );
  });

  test('animateEditorOpen returns without scheduling any rAF', () => {
    const rafSpy = vi.spyOn(window, 'requestAnimationFrame');
    animateEditorOpen(640);
    expect(rafSpy).not.toHaveBeenCalled();
    rafSpy.mockRestore();
  });
});

describe('flag absent: existing JS morph runs (regression guard)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    // No flag set — default off.
    delete win.__MOSS_RUST_MORPH__;
    document.body.innerHTML = '';
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  test('animateEditorOpen falls through to the JS degraded path when no divider DOM', () => {
    // Without the flag, the existing canAnimateProgrammatic() → false path runs.
    animateEditorOpen(640);
    expect(mockInvoke).toHaveBeenCalledWith('set_divider_position', { position: 640, commit: true });
  });

});
