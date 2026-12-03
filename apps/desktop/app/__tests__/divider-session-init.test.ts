/**
 * Session-initial open-state regression (first-open ~1.5s stall).
 *
 * `cachedPosition` doubles as the "already open" signal in
 * `isDividerOpen()`. Seeding it from localStorage at init made the FIRST
 * editor open of every session look "already open": the ActionPanelOpened
 * handler calls showDivider() (display=block) before that check, so
 * `isDividerOpen()` returned true, `animateEditorOpen` was skipped, and the
 * native panel sat stranded at ~1px until the 1500ms tokio backstop
 * ("open morph never grew the panel") forced it to width. The saved split
 * width is a width PREFERENCE — its consumers read localStorage directly
 * (app.ts exit-full-width restore); it must never satisfy the open check.
 *
 * divider.ts holds module-level state → fresh module per test via
 * vi.resetModules() + dynamic import (same pattern as divider-coalescing).
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

type DividerModule = typeof import('../divider');

async function freshDivider(): Promise<DividerModule> {
  vi.resetModules();
  return await import('../divider');
}

function setupMinimalDOM(): void {
  document.body.innerHTML = `
    <iframe id="moss-preview-iframe"></iframe>
    <div id="moss-preview-overlay"></div>
    <div id="moss-webview-divider"></div>
  `;
}

describe('divider session-initial open state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    localStorage.clear();
    setupMinimalDOM();
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  test('saved localStorage width does not report "already open" on session-initial show', async () => {
    // jsdom innerWidth=1024 → restore guard accepts MOBILE_WIDTH..634; 611 is
    // a realistic persisted split width that passes it.
    localStorage.setItem('moss-divider-position', '611');
    const d = await freshDivider();
    d.initializeDivider();

    // ActionPanelOpened handler order: showDivider() runs BEFORE the
    // isDividerOpen() branch decides morph-vs-skip.
    d.showDivider();

    // Fresh open: the grow morph must run, so this must be false.
    expect(d.isDividerOpen()).toBe(false);
  });

  test('a real open (Rust width event) still reports open for re-emits', async () => {
    localStorage.setItem('moss-divider-position', '611');
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();

    // The Rust authority pushes the live width on open (ActionPanelOpened /
    // DividerPositionChanged) — THIS is what flips the open state.
    d.updateDividerPosition(611);

    expect(d.isDividerOpen()).toBe(true);
  });
});
