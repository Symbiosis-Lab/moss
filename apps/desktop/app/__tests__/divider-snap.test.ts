/**
 * Tests for divider edge-snap behavior.
 *
 * Snap trigger = curve trigger: the surface tension bump IS the snap indicator.
 * Any overshoot past the clamping boundary triggers snap on release:
 * - Left snap: position < MOBILE_WIDTH (390px) → onSnapClose
 * - Right snap: position > maxEditorWidth (containerWidth - WEBVIEW_GAP - MOBILE_WIDTH) → onSnapFull
 *
 * handleMouseDown is async — it queries Rust via get_divider_info for the
 * authoritative position. In tests, the mock resolves immediately but we
 * must flush microtasks before dispatching mousemove/mouseup.
 *
 * These callbacks are wired by app.ts to close the editor or enter full-width mode.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

// ---------------------------------------------------------------------------
// Hoisted mocks
// ---------------------------------------------------------------------------
const { mockInvoke, mockWarn, mockLogError } = vi.hoisted(() => ({
  mockInvoke: vi.fn(),
  mockWarn: vi.fn(),
  mockLogError: vi.fn(),
}));

vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(),
  warn: mockWarn,
  error: mockLogError,
}));

// Import AFTER mocks
import {
  initializeDivider,
  showDivider,
  hideDivider,
  getDividerPosition,
  setOnSnapClose,
  setOnSnapFull,
  resetDividerPosition,
  applyPreviewTiling,
  isPageFullWidth,
  updateDividerPosition,
  MOBILE_WIDTH,
  WEBVIEW_GAP,
} from '../divider';
import { showActionPanelTitlebar, hideActionPanelTitlebar } from '../action-panel-titlebar';

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

// Default editor position (DEFAULT_BROWSER_WIDTH in divider.ts)
const DEFAULT_POS = 500;

// Total logical window width used in most tests.
const TOTAL = 1200;

/** maxEditorWidth = containerWidth - WEBVIEW_GAP - MOBILE_WIDTH */
function maxEdWidth(totalWidth: number): number {
  return totalWidth - WEBVIEW_GAP - MOBILE_WIDTH;
}

// maxEditorWidth for 1200px window: 1200 - 0 - 390 = 810
const MAX_EDITOR = maxEdWidth(TOTAL);

/**
 * Set window.innerWidth to simulate a total window width.
 * Stable-shell geometry: the shell document spans the full window, so
 * window.innerWidth IS the total width (no preview-width derivation).
 */
function setTotalWidth(totalWidth: number): void {
  Object.defineProperty(window, 'innerWidth', { value: totalWidth, writable: true, configurable: true });
}

/** Flush all microtasks so async handleMouseDown completes. */
async function flushPromises(): Promise<void> {
  await new Promise(resolve => setTimeout(resolve, 0));
}

/**
 * Configure mockInvoke for get_divider_info to return [position, totalWidth].
 * Other commands (set_divider_position, etc.) return null.
 */
function setupInvokeMock(position = DEFAULT_POS, totalWidth = TOTAL): void {
  mockInvoke.mockImplementation((cmd: string) => {
    if (cmd === 'get_divider_info') return Promise.resolve([position, totalWidth]);
    return Promise.resolve(null);
  });
}

function setupDividerDOM(): void {
  document.body.innerHTML = `
    <div style="width: 1200px;">
      <iframe id="moss-preview-iframe"></iframe>
      <div id="moss-preview-overlay"></div>
      <div class="moss-webview-divider" id="moss-webview-divider" aria-hidden="true"></div>
    </div>
  `;
}

function getDividerEl(): HTMLElement {
  return document.getElementById('moss-webview-divider')!;
}

/**
 * Simulate a complete drag. Async because handleMouseDown is async.
 */
async function simulateDrag(divider: HTMLElement, startX: number, endX: number): Promise<void> {
  divider.dispatchEvent(new MouseEvent('mousedown', { clientX: startX, screenX: startX, bubbles: true }));
  await flushPromises(); // Let async handleMouseDown complete (isDragging = true)
  document.dispatchEvent(new MouseEvent('mousemove', { clientX: endX, screenX: endX, bubbles: true }));
  document.dispatchEvent(new MouseEvent('mouseup', { clientX: endX, screenX: endX, bubbles: true }));
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe('divider edge-snap (overshoot-based)', () => {
  let snapCloseFn: ReturnType<typeof vi.fn>;
  let snapFullFn: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    setupDividerDOM();
    vi.clearAllMocks();
    snapCloseFn = vi.fn();
    snapFullFn = vi.fn();

    // Mock invoke to return [DEFAULT_POS, TOTAL] for get_divider_info
    setupInvokeMock();

    // Simulate preview width for a 1200px total window with editor at 500px
    setTotalWidth(TOTAL);

    // Reset module state from previous test
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    setOnSnapFull(snapFullFn);
    showDivider();
  });

  afterEach(() => {
    applyPreviewTiling(false, 0);
    document.body.innerHTML = '';
  });

  // ── Left snap (overshoot below MOBILE_WIDTH) ───────────────────────

  test('dragging below MOBILE_WIDTH triggers snap-close', async () => {
    const divider = getDividerEl();

    // pos = 500 + (50 - 500) = 50 < 390 → overshoot → snap
    await simulateDrag(divider, 500, 50);

    expect(snapCloseFn).toHaveBeenCalledTimes(1);
    expect(snapFullFn).not.toHaveBeenCalled();
  });

  test('dragging to exactly MOBILE_WIDTH does NOT trigger snap-close', async () => {
    const divider = getDividerEl();

    // pos = 500 + (390 - 500) = 390 — at boundary, no overshoot
    await simulateDrag(divider, 500, 390);

    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('dragging 1px past MOBILE_WIDTH triggers snap-close', async () => {
    const divider = getDividerEl();

    // pos = 500 + (389 - 500) = 389 < 390 → overshoot of 1px → snap
    await simulateDrag(divider, 500, 389);

    expect(snapCloseFn).toHaveBeenCalledTimes(1);
  });

  test('snap-close resets position to 0', async () => {
    const divider = getDividerEl();

    await simulateDrag(divider, 500, 50);

    expect(getDividerPosition()).toBe(0);
  });

  test('snap-close does NOT save to localStorage (position is transient)', async () => {
    const divider = getDividerEl();
    const spy = vi.spyOn(Storage.prototype, 'setItem');

    await simulateDrag(divider, 500, 50);

    expect(spy).not.toHaveBeenCalledWith('moss-divider-position', expect.any(String));
    spy.mockRestore();
  });

  // ── Right snap (overshoot above maxEditorWidth) ────────────────────

  test('dragging past maxEditorWidth triggers snap-full', async () => {
    const divider = getDividerEl();

    // maxEditorWidth = 810. pos = 500 + (811 - 500) = 811 > 810 → overshoot → snap
    await simulateDrag(divider, 500, MAX_EDITOR + 1);

    expect(snapFullFn).toHaveBeenCalledTimes(1);
    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('dragging to exactly maxEditorWidth does NOT trigger snap-full', async () => {
    const divider = getDividerEl();

    // pos = 500 + (810 - 500) = 810 — at boundary (maxEditorWidth), no overshoot
    await simulateDrag(divider, 500, MAX_EDITOR);

    expect(snapFullFn).not.toHaveBeenCalled();
  });

  test('snap-full sets position to container width', async () => {
    const divider = getDividerEl();

    await simulateDrag(divider, 500, MAX_EDITOR + 50);

    expect(getDividerPosition()).toBe(TOTAL);
  });

  test('snap-full saves the split before the drag', async () => {
    const divider = getDividerEl();
    const spy = vi.spyOn(Storage.prototype, 'setItem');

    await simulateDrag(divider, 500, MAX_EDITOR + 50);

    expect(spy).toHaveBeenCalledWith('moss-divider-position', expect.any(String));
    const savedValue = parseInt(spy.mock.calls.find(c => c[0] === 'moss-divider-position')![1] as string, 10);
    expect(savedValue).toBe(DEFAULT_POS);
    spy.mockRestore();
  });

  test('a page covering the preview drags back from the window edge', async () => {
    applyPreviewTiling(false, TOTAL);
    expect(isPageFullWidth()).toBe(true);
    expect(document.body.classList.contains('moss-panel-fills')).toBe(true);

    await simulateDrag(getDividerEl(), TOTAL, 700);
    await flushPromises();

    expect(mockInvoke).toHaveBeenCalledWith('set_divider_position', expect.objectContaining({ position: 700, commit: true }));
    applyPreviewTiling(false, 700);
    expect(document.body.classList.contains('moss-panel-fills')).toBe(false);
  });

  test('a covering page released at the right edge keeps the split to restore', async () => {
    applyPreviewTiling(false, TOTAL);
    localStorage.setItem('moss-divider-position', '620');

    await simulateDrag(getDividerEl(), TOTAL, TOTAL - 5);

    expect(localStorage.getItem('moss-divider-position')).toBe('620');
  });

  // ── Normal drag (within bounds) ────────────────────────────────────

  test('dragging within valid range triggers neither snap callback', async () => {
    const divider = getDividerEl();

    // 700px is within [390, 810]
    await simulateDrag(divider, 500, 700);

    expect(snapCloseFn).not.toHaveBeenCalled();
    expect(snapFullFn).not.toHaveBeenCalled();
  });

  test('dragging to exactly maxEditorWidth (preview at MOBILE_WIDTH) does NOT snap', async () => {
    const divider = getDividerEl();

    // maxEditor = 810. At this point preview = MOBILE_WIDTH but no overshoot.
    await simulateDrag(divider, 500, MAX_EDITOR);

    expect(snapFullFn).not.toHaveBeenCalled();
    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('normal drag saves position to localStorage', async () => {
    const divider = getDividerEl();
    const spy = vi.spyOn(Storage.prototype, 'setItem');

    // Delta-based drag: position = 500 + (500 - 400) = 600
    await simulateDrag(divider, 400, 500);

    expect(spy).toHaveBeenCalledWith('moss-divider-position', '600');
    spy.mockRestore();
  });

  test('drag within valid range is clamped correctly', async () => {
    const divider = getDividerEl();

    // Drag from 500 to 700: position = 500 + (700 - 500) = 700
    // maxEditor = 810, so 700 is within [390, 810]
    await simulateDrag(divider, 500, 700);

    expect(getDividerPosition()).toBe(700);
    expect(snapCloseFn).not.toHaveBeenCalled();
    expect(snapFullFn).not.toHaveBeenCalled();
  });

  // ── Minimum window (1024px) ─────────────────────────────────────────

  test('minimum window: overshoot past maxEditorWidth triggers snap-full', async () => {
    // 1024px total: maxEditor = 1024 - 4 - 390 = 630
    const MIN_WIN = 1024;
    setupInvokeMock(DEFAULT_POS, MIN_WIN);
    setTotalWidth(MIN_WIN);
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    setOnSnapFull(snapFullFn);
    showDivider();

    const divider = getDividerEl();
    const minMax = maxEdWidth(MIN_WIN); // 630

    await simulateDrag(divider, 500, minMax + 1);

    expect(snapFullFn).toHaveBeenCalledTimes(1);
  });

  test('minimum window: exactly at maxEditorWidth does NOT trigger snap', async () => {
    const MIN_WIN = 1024;
    setupInvokeMock(DEFAULT_POS, MIN_WIN);
    setTotalWidth(MIN_WIN);
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    setOnSnapFull(snapFullFn);
    showDivider();

    const divider = getDividerEl();
    const minMax = maxEdWidth(MIN_WIN); // 630

    await simulateDrag(divider, 500, minMax);

    expect(snapFullFn).not.toHaveBeenCalled();
    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('degenerate window (<784px): no valid split, every position snaps', async () => {
    // With symmetric 390px thresholds, minimum split = 390+4+390 = 784.
    // Below that, maxEditorWidth < MOBILE_WIDTH — no valid range.
    const TINY = 600;
    setupInvokeMock(DEFAULT_POS, TINY);
    setTotalWidth(TINY);
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    setOnSnapFull(snapFullFn);
    showDivider();

    const divider = getDividerEl();
    // maxEditor = 600-4-390 = 206, but MOBILE_WIDTH = 390
    // Position 206 < 390 → left overshoot → snapClose
    await simulateDrag(divider, 500, 206);

    expect(snapCloseFn).toHaveBeenCalledTimes(1);
  });

  // ── Constants ──────────────────────────────────────────────────────

  test('MOBILE_WIDTH constant matches expected value', () => {
    expect(MOBILE_WIDTH).toBe(390);
  });

  test('exported constants have expected values', () => {
    expect(MOBILE_WIDTH).toBe(390);
    expect(WEBVIEW_GAP).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// Centralization regression tests
// ---------------------------------------------------------------------------

describe('divider position centralization', () => {
  let snapCloseFn: ReturnType<typeof vi.fn>;
  let snapFullFn: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    document.body.innerHTML = `
      <div style="width: 1200px;">
        <iframe id="moss-preview-iframe"></iframe>
        <div id="moss-preview-overlay"></div>
        <div class="moss-webview-divider" id="moss-webview-divider" aria-hidden="true"></div>
      </div>
    `;
    vi.clearAllMocks();
    snapCloseFn = vi.fn();
    snapFullFn = vi.fn();
    setupInvokeMock();
    setTotalWidth(TOTAL);
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    setOnSnapFull(snapFullFn);
    showDivider();
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  test('mousedown queries Rust via get_divider_info', async () => {
    const divider = document.getElementById('moss-webview-divider')!;

    divider.dispatchEvent(new MouseEvent('mousedown', { screenX: 500, bubbles: true }));
    await flushPromises();

    expect(mockInvoke).toHaveBeenCalledWith('get_divider_info');

    // Cleanup: mouseup
    document.dispatchEvent(new MouseEvent('mouseup', { screenX: 500, bubbles: true }));
  });

  test('drag uses Rust-provided position, not stale cache', async () => {
    // Simulate desync: cachedPosition is 500 (default), but Rust says editor is at 800
    setupInvokeMock(800, TOTAL);

    const divider = document.getElementById('moss-webview-divider')!;
    const spy = vi.spyOn(Storage.prototype, 'setItem');

    // Zero-delta drag: startX=500, endX=500. With Rust position 800:
    // dragStartPosition = 800, delta = 500 - 500 = 0, rawPosition = 800
    // 800 is within [390, 810], normal drag → saves 800 to localStorage
    await simulateDrag(divider, 500, 500);

    expect(spy).toHaveBeenCalledWith('moss-divider-position', '800');
    expect(getDividerPosition()).toBe(800);
    spy.mockRestore();
  });

  test('fallback to cached position when get_divider_info fails', async () => {
    // Make get_divider_info reject
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'get_divider_info') return Promise.reject(new Error('IPC failed'));
      return Promise.resolve(null);
    });

    const divider = document.getElementById('moss-webview-divider')!;
    const spy = vi.spyOn(Storage.prototype, 'setItem');

    // Fallback uses cachedPosition (500). Delta = 600 - 500 = 100. rawPosition = 600.
    await simulateDrag(divider, 500, 600);

    expect(spy).toHaveBeenCalledWith('moss-divider-position', '600');
    expect(getDividerPosition()).toBe(600);
    spy.mockRestore();
  });

  test('updateDividerPosition accepts Rust-provided values directly', () => {
    // Set an arbitrary position from the "Rust event"
    updateDividerPosition(750);

    expect(getDividerPosition()).toBe(750);
  });

  test('zero-distance click does not change position when Rust and cache agree', async () => {
    const divider = document.getElementById('moss-webview-divider')!;
    const invokeCalls: string[] = [];
    mockInvoke.mockImplementation((cmd: string) => {
      invokeCalls.push(cmd);
      if (cmd === 'get_divider_info') return Promise.resolve([DEFAULT_POS, TOTAL]);
      return Promise.resolve(null);
    });

    // mousedown at 500, mouseup at 500: zero delta
    await simulateDrag(divider, 500, 500);

    // Position should remain at 500 (no jump)
    expect(getDividerPosition()).toBe(DEFAULT_POS);
    // A zero-distance press is a CLICK, not a drag: it must NOT call
    // set_divider_position. Under move-only geometry that commit would run a
    // gratuitous untile(Full)->retile cycle whose cross-process skew flashes
    // the preview. The cache is already finalized to the Rust authority queried
    // on mousedown (get_divider_info), so nothing native needs to move.
    expect(invokeCalls.filter(c => c === 'set_divider_position').length).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// Left snap while the login page is up
// ---------------------------------------------------------------------------

describe('divider left snap with the login chrome', () => {
  let snapCloseFn: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    document.body.innerHTML = `
      <div class="moss-titlebar">
        <div class="moss-titlebar-plugin-section" id="moss-titlebar-plugin-section" style="display: none;">
          <span class="moss-plugin-title" id="moss-plugin-title"></span>
        </div>
        <div class="moss-titlebar-divider" id="moss-titlebar-divider" style="display: none;"></div>
      </div>
      <div style="width: 1200px;">
        <iframe id="moss-preview-iframe"></iframe>
        <div id="moss-preview-overlay"></div>
        <div class="moss-webview-divider" id="moss-webview-divider" aria-hidden="true"></div>
      </div>
    `;
    vi.clearAllMocks();
    snapCloseFn = vi.fn();
    setupInvokeMock();
    setTotalWidth(TOTAL);
    resetDividerPosition();
    initializeDivider();
    setOnSnapClose(snapCloseFn);
    showDivider();
  });

  afterEach(() => {
    hideActionPanelTitlebar();
    document.body.innerHTML = '';
  });

  test('left snap with the login chrome up dismisses the login page and leaves the editor alone', async () => {
    showActionPanelTitlebar('matters', 'matters');

    await simulateDrag(getDividerEl(), 500, 50);

    expect(mockInvoke).toHaveBeenCalledWith('set_login_dismissed', { pluginId: 'matters' });
    expect(mockInvoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('left snap with a plugin page up closes the page and leaves the editor alone', async () => {
    showActionPanelTitlebar('Plugin');

    await simulateDrag(getDividerEl(), 500, 50);

    expect(mockInvoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
    expect(mockInvoke).not.toHaveBeenCalledWith('set_login_dismissed', expect.anything());
    expect(snapCloseFn).not.toHaveBeenCalled();
  });

  test('left snap with no page up calls the registered close callback', async () => {
    await simulateDrag(getDividerEl(), 500, 50);

    expect(snapCloseFn).toHaveBeenCalledTimes(1);
    expect(mockInvoke).not.toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
  });
});
