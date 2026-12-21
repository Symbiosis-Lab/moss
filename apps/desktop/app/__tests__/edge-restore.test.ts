/**
 * Collapsed-pane edge affordance, LEFT edge — the reopen accelerator the shell
 * arms while the editor pane is collapsed.
 *
 * The edge replaces hideDivider()'s old display:none dead-end: closing the pane
 * arms an invisible 24px strip instead of removing every trace of the seam.
 * These tests pin what jsdom CAN see — the state transitions and the wiring:
 * the strip is armed exactly when no panel is open (anti-phase with the
 * divider), its click delegates to the app-provided open callback (the edge
 * owns no open logic of its own), and the just-in-time reveal holds for ~1.2s
 * without ever fading out from under the cursor.
 *
 * What it CANNOT see is anything painted: jsdom implements no cascade, so
 * "nothing at rest / opacity 1 after hover plus dwell / the muted fill" is a
 * render gate — tests/render-gates/app/edge-restore.spec.ts.
 *
 * divider.ts holds module-level state → fresh module per test via
 * vi.resetModules() + dynamic import (same pattern as divider-session-init).
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/plugin-log', () => ({ warn: vi.fn(), error: vi.fn() }));

type DividerModule = typeof import('../divider');

async function freshDivider(): Promise<DividerModule> {
  vi.resetModules();
  return await import('../divider');
}

/**
 * The strip's markup, READ OUT OF index.html rather than retyped.
 *
 * divider.ts finds the strip by id and every helper is written with optional
 * chaining, so a rename in index.html would disarm the collapsed editor
 * entirely — unreopenable by pointer — while a hand-copied fixture kept every
 * test green. "A selector that matches nothing does not throw" is moss's own
 * stated failure mode; the only defence is to stop keeping a second copy.
 */
const SHELL_STRIP_HTML = (() => {
  const html = readFileSync(
    resolve(dirname(fileURLToPath(import.meta.url)), '../index.html'),
    'utf8',
  );
  const m = html.match(/<button[^>]*class="moss-edge-restore[^"]*"[\s\S]*?<\/button>/);
  if (!m) throw new Error('index.html no longer contains a .moss-edge-restore button');
  return m[0];
})();

/** The shell DOM the edge lives in — the real strip, in a minimal shell. */
function setupDOM(): void {
  document.body.innerHTML = `
    <iframe id="moss-preview-iframe"></iframe>
    <div id="moss-preview-overlay"></div>
    <div id="moss-webview-divider"></div>
    ${SHELL_STRIP_HTML}
  `;
}

function edge(): HTMLElement {
  return document.getElementById('moss-edge-restore') as HTMLElement;
}

describe('collapsed-pane left edge — arming', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    localStorage.clear();
    setupDOM();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    document.body.className = '';
  });

  test('the edge is armed at init (no panel open at startup)', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    expect(d.isEdgeRestoreArmed()).toBe(true);
    expect(edge().hasAttribute('hidden')).toBe(false);
  });

  test('showDivider disarms the edge (a panel owns those pixels)', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();
    expect(d.isEdgeRestoreArmed()).toBe(false);
    expect(edge().hasAttribute('hidden')).toBe(true);
  });

  test('hideDivider arms the edge rather than leaving a dead end', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();
    d.hideDivider();
    // The divider itself is gone…
    const divider = document.getElementById('moss-webview-divider') as HTMLElement;
    expect(divider.style.display).toBe('none');
    // …but the edge is armed.
    expect(d.isEdgeRestoreArmed()).toBe(true);
  });

  test('clicking the edge fires the app-provided open callback', async () => {
    const d = await freshDivider();
    const onOpen = vi.fn();
    d.setOnEdgeRestore(onOpen);
    d.initializeDivider();
    edge().click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  test('a click without a registered callback is a safe no-op', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    expect(() => { edge().click(); }).not.toThrow();
  });

  test('the edge names itself to a screen reader and paints nothing at rest', () => {
    const el = edge();
    // No tooltip, of either kind. moss's portal tooltip shows on the first
    // `mouseover` with no dwell, so a bubble here would appear the instant the
    // pointer crossed the invisible 24px column — before the tab it names had
    // begun to fade in, and for a pointer merely passing through. The right
    // edge omits it for the same reason; the titlebar ✎ still carries ⌘E.
    expect(el.hasAttribute('data-tooltip')).toBe(false);
    expect(el.hasAttribute('data-tooltip-kbd')).toBe(false);
    expect(el.hasAttribute('title')).toBe(false);
    // Keyboard-reachable plain click target (WCAG 2.2 SC 2.5.7: no drag needed).
    expect(el.tagName).toBe('BUTTON');
    expect(el.getAttribute('aria-label')).toBe('Open editor');
  });

  test('the tab is a child of the strip — the strip is the click target', () => {
    expect(edge().querySelector('.moss-edge-restore__tab')).not.toBeNull();
  });

  test('helpers are safe when the element is absent (minimal test DOMs)', async () => {
    edge().remove();
    const d = await freshDivider();
    d.initializeDivider();
    expect(() => {
      d.showEdgeRestore();
      d.revealEdgeRestore();
      d.hideEdgeRestore();
    }).not.toThrow();
    expect(d.isEdgeRestoreArmed()).toBe(false);
  });
});

describe('collapsed-pane left edge — just-in-time reveal', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    localStorage.clear();
    setupDOM();
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
    document.body.className = '';
  });

  test('init does not reveal — startup is not a collapse', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    expect(d.isEdgeRestoreRevealed()).toBe(false);
  });

  test('every collapse reveals the tab and holds it ~1.2s', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.showDivider();
    d.hideDivider();
    expect(d.isEdgeRestoreRevealed()).toBe(true);
    vi.advanceTimersByTime(1199);
    expect(d.isEdgeRestoreRevealed()).toBe(true);
    vi.advanceTimersByTime(2);
    expect(d.isEdgeRestoreRevealed()).toBe(false);
  });

  test('no pointer state can extend the hold — not an enter, not a parked cursor', async () => {
    // THE BUG, and the reason the hold now ends unconditionally.
    //
    // The mark used to stay up while the module BELIEVED the pointer was on the
    // strip, ending only on `pointerleave`. That belief came from coordinates
    // fed by a `pointermove` listener on the SHELL document — and the site
    // renders in an iframe, which the parent gets no pointer events from. So
    // they froze where the pointer last crossed shell chrome. Hover near the
    // left edge, move right into the page, press ⌘E minutes later: the frozen
    // coordinate still reads as a hit, and NO `pointerleave` can ever correct
    // it, because nothing entered. The mark stayed painted over the user's site
    // until the editor reopened.
    //
    // "Never fades out from under the cursor" is CSS `:hover`'s job — it paints
    // the tab whether or not `.is-revealed` is set — so the timer owes nothing
    // to any of this. Both an explicit enter and a parked-pointer geometry seed
    // are asserted, because both were previously able to pin it open.
    for (const arm of ['enter', 'parked'] as const) {
      const d = await freshDivider();
      d.initializeDivider();
      d.hideDivider();
      if (arm === 'enter') {
        edge().dispatchEvent(new Event('pointerenter'));
      } else {
        edge().getBoundingClientRect = () =>
          ({ left: 0, right: 24, top: 48, bottom: 700, width: 24, height: 652 }) as DOMRect;
        const move = new Event('pointermove') as PointerEvent & { clientX: number; clientY: number };
        Object.defineProperty(move, 'clientX', { value: 10 });
        Object.defineProperty(move, 'clientY', { value: 400 });
        document.dispatchEvent(move);
      }
      // Nothing but time — no leave, no move, no hover.
      vi.advanceTimersByTime(10_000);
      expect(d.isEdgeRestoreRevealed(), `armed by ${arm}`).toBe(false);
    }
  });

  test('a second collapse restarts the hold instead of stacking timers', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.hideDivider();
    vi.advanceTimersByTime(900);
    d.showDivider();
    d.hideDivider();
    vi.advanceTimersByTime(900);
    expect(d.isEdgeRestoreRevealed()).toBe(true);
    vi.advanceTimersByTime(400);
    expect(d.isEdgeRestoreRevealed()).toBe(false);
  });

  test('a hold does not stick when the edge is disarmed under the cursor', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.hideDivider();
    edge().dispatchEvent(new Event('pointerenter'));
    // Clicking the strip opens the panel, which hides it — and hiding an
    // element under the cursor does not reliably fire pointerleave. A stuck
    // "pointer is here" would make the next reveal hold forever.
    d.showDivider();
    d.hideDivider();
    vi.advanceTimersByTime(1300);
    expect(d.isEdgeRestoreRevealed()).toBe(false);
  });

  test('opening a panel mid-hold cancels the reveal (the edge is disarmed)', async () => {
    const d = await freshDivider();
    d.initializeDivider();
    d.hideDivider();
    d.showDivider();
    expect(d.isEdgeRestoreRevealed()).toBe(false);
    vi.advanceTimersByTime(2000);
    expect(d.isEdgeRestoreRevealed()).toBe(false);
  });
});
