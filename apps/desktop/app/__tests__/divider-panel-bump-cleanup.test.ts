/**
 * Level-triggered cleanup of the PANEL-SIDE bump SVGs (the `__moss_bump` /
 * `__moss_conseq` paint inside the editor webview, driven via the
 * `update_action_panel_bump` eval channel).
 *
 * Bug class (reproduced live): an interrupted close morph loses its
 * final panel-side clear; the persistent warm panel
 * then carries a stranded full-height accent stroke into the next open. Two
 * holes combined:
 *   1. hideDivider() cleared only the SHELL-side SVGs, never the panel side.
 *   2. the `lastActionPanelBumpVisible` mirror, once stale-false (a clear's
 *      eval lost a race), made every later guarded clear a silent no-op.
 *
 * Contract under test: hideDivider — the terminal teardown that runs on every
 * ActionPanelClosed — must SEND a panel-side clear unconditionally (forced,
 * bypassing the mirror). The high-frequency mousemove clear stays guarded;
 * that optimization is not a contract and is not tested here.
 */

import { describe, test, expect, vi, beforeEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

import { initializeDivider, showDivider, hideDivider } from '../divider';

describe('hideDivider — panel-side bump teardown', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    document.body.innerHTML = `<div id="moss-webview-divider" style="display:none"></div>`;
    initializeDivider();
  });

  test('sends a forced panel-side clear even when the visible-mirror says hidden', () => {
    showDivider();
    hideDivider();

    const clears = mockInvoke.mock.calls.filter(
      ([cmd, args]) =>
        cmd === 'update_action_panel_bump' &&
        (args as { visible: boolean }).visible === false,
    );
    expect(clears.length).toBeGreaterThanOrEqual(1);
  });
});
