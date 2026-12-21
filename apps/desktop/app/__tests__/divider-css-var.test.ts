/**
 * Tests for the shell geometry vars written by divider.ts.
 *
 * Origin-driven continuous tile: while a panel is open
 * the preview is ALWAYS tiled — its native origin tracks the boundary — so the
 * shell pins --action-panel-width to 0 and carries the boundary in
 * --preview-width-inset (the body inset that keeps the off-screen-right webview
 * inside the visible band). The iframe inset, divider hairline, bump-SVG anchor,
 * modal-backdrop inset and centering tokens all derive from these vars.
 * Contract:
 *  - while tiled (panel open), every geometry send (drag tick / programmatic
 *    sweep / Rust authority) writes the CLAMPED boundary to --preview-width-inset
 *    on the same tick as the coalesced IPC send (zero-IPC propagation), and
 *    --action-panel-width stays 0;
 *  - show/hide reset both to 0px;
 *  - each write dispatches 'moss-divider-changed' (the fake scrollbar's
 *    re-render trigger — window.resize no longer fires on divider drag).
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
  updateDividerPosition,
  resetDividerPosition,
} from '../divider';

/** The boundary-carrying var. */
function insetVar(): string {
  return document.documentElement.style.getPropertyValue('--preview-width-inset');
}
/** Always 0 while tiled — the boundary lives in the native origin, not here. */
function panelWidthVar(): string {
  return document.documentElement.style.getPropertyValue('--action-panel-width');
}

async function flushPromises(): Promise<void> {
  await new Promise((r) => setTimeout(r, 0));
}

describe('shell geometry vars (boundary in --preview-width-inset)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockImplementation((cmd: string) =>
      cmd === 'get_divider_info' ? Promise.resolve([500, 1200]) : Promise.resolve(null));
    document.body.innerHTML = `
      <iframe id="moss-preview-iframe"></iframe>
      <div id="moss-preview-overlay"></div>
      <div class="moss-webview-divider" id="moss-webview-divider"></div>
    `;
    Object.defineProperty(window, 'innerWidth', { value: 1200, writable: true, configurable: true });
    resetDividerPosition();
    initializeDivider();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    document.documentElement.style.removeProperty('--action-panel-width');
    document.documentElement.style.removeProperty('--preview-width-inset');
    // Reset module tiled state so it doesn't leak across tests.
    hideDivider();
  });

  test('showDivider pins --action-panel-width to 0; the inset follows the authority width, not a cached fallback', () => {
    // showDivider no longer seeds --preview-width-inset from a cached
    // lastOpenWidth. The invariant holds (--action-panel-width is
    // ALWAYS 0 while tiled — the native origin carries the offset), but the body
    // inset is now written ONLY by the authority (updateDividerPosition / the
    // Rust PreviewTiling event), which every open path fires immediately after
    // showDivider. No second truth: showDivider alone writes inset 0.
    showDivider();
    expect(panelWidthVar()).toBe('0px');
    expect(insetVar()).toBe('0px');
    updateDividerPosition(500);
    expect(insetVar()).toBe('500px');
  });

  test('the inset is single-source: a stale lastOpenWidth cannot diverge from the authority width', () => {
    // Simulate the divergence that produced a white band: a prior open at
    // 500 leaves lastOpenWidth=500, then the panel reopens tiled at the golden
    // width 520. Before one source of truth, showDivider's inset fell back to lastOpenWidth (500)
    // while the native panel edge sat at 520 → an 8-20px band. Now the inset
    // tracks ONLY the authority width, so no divergence is representable.
    showDivider();
    updateDividerPosition(500); // establishes lastOpenWidth=500
    hideDivider();
    showDivider();
    updateDividerPosition(520); // reopen at the golden width
    expect(panelWidthVar()).toBe('0px');
    expect(insetVar()).toBe('520px'); // == authority, never the stale 500
  });

  test('a drag tick writes the clamped boundary to --preview-width-inset (apw stays 0) on the same tick as the IPC send', async () => {
    // COUPLED MATH (drift guard): mousedown screenX=500 sets dragStartScreenX=500;
    // the get_divider_info mock [500, 1200] sets dragStartPosition=500,
    // dragContainerWidth=1200. mousemove screenX=700 → delta=200 →
    // rawPosition = 500 + 200 = 700; maxEditorWidth = 1200 − WEBVIEW_GAP(0) −
    // MOBILE_WIDTH(390) = 810 → clamped = 700. If you change the mocked
    // [500, 1200], update the screenX values AND the expectation together.
    showDivider();
    const divider = document.getElementById('moss-webview-divider')!;
    divider.dispatchEvent(new MouseEvent('mousedown', { screenX: 500, bubbles: true }));
    await flushPromises(); // async handleMouseDown completes (isDragging = true)
    document.dispatchEvent(new MouseEvent('mousemove', { screenX: 700, bubbles: true }));
    expect(insetVar()).toBe('700px');
    expect(panelWidthVar()).toBe('0px'); // origin carries the offset
    document.dispatchEvent(new MouseEvent('mouseup', { screenX: 700, bubbles: true }));
  });

  test('updateDividerPosition (Rust-initiated authority) writes the inset while tiled', () => {
    showDivider(); // panel open → tiled
    updateDividerPosition(640);
    expect(insetVar()).toBe('640px');
    expect(panelWidthVar()).toBe('0px');
  });

  test('hideDivider resets both vars to 0px', () => {
    showDivider();
    updateDividerPosition(640);
    hideDivider();
    expect(insetVar()).toBe('0px');
    expect(panelWidthVar()).toBe('0px');
  });

  test('var writes dispatch moss-divider-changed for var-dependent renderers', () => {
    showDivider();
    const seen = vi.fn();
    window.addEventListener('moss-divider-changed', seen);
    updateDividerPosition(512);
    expect(seen).toHaveBeenCalled();
    window.removeEventListener('moss-divider-changed', seen);
  });
});
