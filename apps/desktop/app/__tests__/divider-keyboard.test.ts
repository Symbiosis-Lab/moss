/**
 * The divider between the panel and the preview is a window splitter
 * (WAI-ARIA APG): it takes focus, arrows move it and commit the split, Home and
 * End go to the two limits, Enter closes the panel, and it reports its value.
 */

import { describe, test, expect, vi, beforeEach } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const { mockInvoke } = vi.hoisted(() => ({ mockInvoke: vi.fn() }));
vi.mock('../platform/invoke', () => ({ invoke: mockInvoke }));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(), warn: vi.fn(), error: vi.fn() }));

async function freshDivider(): Promise<typeof import('../divider')> {
  vi.resetModules();
  return await import('../divider');
}

function commits(): number[] {
  return mockInvoke.mock.calls
    .filter(([cmd, args]) => cmd === 'set_divider_position' && (args as { commit: boolean }).commit)
    .map(([, args]) => (args as { position: number }).position);
}

const flush = () => new Promise((r) => setTimeout(r, 0));

function key(el: HTMLElement, k: string, shift = false): KeyboardEvent {
  const e = new KeyboardEvent('keydown', { key: k, shiftKey: shift, bubbles: true, cancelable: true });
  el.dispatchEvent(e);
  return e;
}

describe('divider keyboard', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue(null);
    localStorage.clear();
    const markup = readFileSync(resolve(__dirname, '../index.html'), 'utf8').match(/<div class="moss-webview-divider"[^>]*><\/div>/)![0];
    document.body.innerHTML = markup;
    Object.defineProperty(window, 'innerWidth', { value: 1400, writable: true, configurable: true });
  });

  test('the shipped markup is a focusable vertical separator', () => {
    const el = document.getElementById('moss-webview-divider')!;
    expect(el.getAttribute('role')).toBe('separator');
    expect(el.getAttribute('aria-orientation')).toBe('vertical');
    expect(el.tabIndex).toBe(0);
    expect(el.getAttribute('aria-label')).toBeTruthy();
    expect(el.hasAttribute('aria-hidden')).toBe(false);
    // With no close button on the panel, Enter here is the close that is not a drag.
    expect(el.dataset.i18nAria).toBe('panel.divider');
    expect(el.getAttribute('aria-keyshortcuts')).toBe('Enter');
  });

  test('arrows step the split and commit it; Shift steps further', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();
    divider.updateDividerPosition(500);
    const el = document.getElementById('moss-webview-divider')!;

    expect(key(el, 'ArrowRight').defaultPrevented).toBe(true);
    await flush();
    key(el, 'ArrowLeft', true);
    await flush();
    expect(commits()).toEqual([516, 452]);
    expect(divider.getDividerPosition()).toBe(452);
    // Exit-full-width restores the split from here.
    expect(localStorage.getItem('moss-divider-position')).toBe('452');
    expect(el.getAttribute('aria-valuenow')).toBe(String(Math.round((452 / 1400) * 100)));
  });

  test('Home and End go to the limits that keep both sides at least phone width', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();
    divider.updateDividerPosition(500);
    const el = document.getElementById('moss-webview-divider')!;

    key(el, 'End');
    await flush();
    key(el, 'ArrowRight');
    await flush();
    key(el, 'Home');
    await flush();
    key(el, 'ArrowLeft');
    await flush();
    // At a limit a further step sends nothing.
    expect(commits()).toEqual([1400 - divider.MOBILE_WIDTH, divider.MOBILE_WIDTH]);
  });

  test('Enter closes the panel', async () => {
    const divider = await freshDivider();
    const onClose = vi.fn();
    divider.setOnSnapClose(onClose);
    divider.initializeDivider();
    divider.showDivider();
    divider.updateDividerPosition(500);

    key(document.getElementById('moss-webview-divider')!, 'Enter');
    expect(onClose).toHaveBeenCalledOnce();
  });

  test('Enter with a page in the panel closes the page, not the editor', async () => {
    const divider = await freshDivider();
    const titlebar = await import('../action-panel-titlebar');
    document.body.insertAdjacentHTML('beforeend', '<div id="moss-titlebar-plugin-section"><span id="moss-plugin-title"></span></div>');
    const onClose = vi.fn();
    divider.setOnSnapClose(onClose);
    divider.initializeDivider();
    divider.showDivider();
    divider.updateDividerPosition(500);
    titlebar.showActionPanelTitlebar('Plugin');

    key(document.getElementById('moss-webview-divider')!, 'Enter');
    expect(mockInvoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
    expect(onClose).not.toHaveBeenCalled();
    titlebar.hideActionPanelTitlebar();
  });

  test('keyboard focus lights the seam at full accent, and blur returns it to rest', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();
    const el = document.getElementById('moss-webview-divider')!;
    const edge = () => mockInvoke.mock.calls.filter(([cmd]) => cmd === 'set_action_panel_edge').map(([, a]) => a as { visible: boolean; color: string });
    el.focus();
    await flush();
    expect(edge().at(-1)!.color).toMatch(/,\s*1(\.0+)?\)$/);
    el.blur();
    await flush();
    expect(edge().at(-1)!.color).not.toMatch(/,\s*1(\.0+)?\)$/);
  });

  test('a key during the open morph does nothing: the morph owns the geometry', async () => {
    // The bump SVG makes the open a real rAF morph rather than a jump.
    document.body.insertAdjacentHTML('beforeend', '<svg id="moss-divider-bump-svg"><path id="moss-divider-bump-path"></path><path id="moss-divider-bump-fill"></path></svg>');
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();
    divider.animateEditorOpen(500);
    const el = document.getElementById('moss-webview-divider')!;
    expect(key(el, 'ArrowRight').defaultPrevented).toBe(false);
    expect(localStorage.getItem('moss-divider-position')).toBeNull();
  });

  test('other keys pass through', async () => {
    const divider = await freshDivider();
    divider.initializeDivider();
    divider.showDivider();
    expect(key(document.getElementById('moss-webview-divider')!, 'Tab').defaultPrevented).toBe(false);
  });
});
