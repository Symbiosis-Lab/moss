/**
 * Login failure overlay.
 *
 * Tests the shell-owned failure overlay that appears when the login webview
 * renders blank (GFW / network failure).  Covers:
 *   - showLoginFailureOverlay: hides webview, renders overlay, shows message.
 *   - hideLoginFailureOverlay: removes visible class, empties content.
 *   - isLoginFailureOverlayVisible: accurate predicate.
 *   - Retry button: hides overlay → invokes retry_browser_panel (host reloads).
 *   - Reason-to-message mapping for all 5 LoginFailureReason variants.
 *   - All three locales for a representative key (LikelyRestricted).
 *
 */

import { describe, test, expect, beforeEach, afterEach, vi } from 'vitest';

/** Flush all pending microtasks (multiple Promise chain links). */
async function flushAsync(ticks = 4): Promise<void> {
  for (let i = 0; i < ticks; i++) await Promise.resolve();
}
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';

// ── Mock Tauri invoke ─────────────────────────────────────────────────────────

vi.mock('../platform/invoke', () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

import { invoke } from '../platform/invoke';

import {
  showLoginFailureOverlay,
  hideLoginFailureOverlay,
  isLoginFailureOverlayVisible,
  armLoginNavWatchdog,
  cancelLoginNavWatchdog,
  markLoginBrowserLoaded,
} from '../login-failure-overlay';
import type { LoginFailureReason } from '../bindings';

// ── Setup ─────────────────────────────────────────────────────────────────────

beforeEach(() => {
  document.body.innerHTML = '';
  // Reset mock to return a resolved Promise each time (the vi.fn() default
  // returns undefined, not a Promise, causing `.catch` to throw).
  vi.mocked(invoke).mockReset().mockResolvedValue(undefined);
  setLocale('en');
});

afterEach(() => {
  document.body.innerHTML = '';
  vi.restoreAllMocks();
  setLocale('en');
});

// ── Visibility helpers ────────────────────────────────────────────────────────

describe('isLoginFailureOverlayVisible', () => {
  test('returns false when overlay has never been shown', () => {
    expect(isLoginFailureOverlayVisible()).toBe(false);
  });

  test('returns true after showLoginFailureOverlay', async () => {
    await showLoginFailureOverlay('offline');
    expect(isLoginFailureOverlayVisible()).toBe(true);
  });

  test('returns false after hideLoginFailureOverlay', async () => {
    await showLoginFailureOverlay('offline');
    hideLoginFailureOverlay();
    expect(isLoginFailureOverlayVisible()).toBe(false);
  });
});

// ── Show overlay ──────────────────────────────────────────────────────────────

describe('showLoginFailureOverlay', () => {
  test('does not touch the webview: the host hides it before emitting the failure', async () => {
    vi.mocked(invoke).mockClear();
    await showLoginFailureOverlay('unreachable');
    expect(vi.mocked(invoke)).not.toHaveBeenCalled();
  });

  test('injects the overlay div into document.body', async () => {
    await showLoginFailureOverlay('offline');
    const el = document.getElementById('moss-login-failure-overlay');
    expect(el).not.toBeNull();
  });

  test('overlay has visible class after show', async () => {
    await showLoginFailureOverlay('offline');
    const el = document.getElementById('moss-login-failure-overlay');
    expect(el?.classList.contains('moss-login-failure-overlay--visible')).toBe(true);
  });

  test('overlay contains the Retry button', async () => {
    await showLoginFailureOverlay('offline');
    const btn = document.querySelector('.moss-login-failure-overlay__retry');
    expect(btn).not.toBeNull();
  });

  test('overlay contains the message element', async () => {
    await showLoginFailureOverlay('offline');
    const msg = document.querySelector('.moss-login-failure-overlay__message');
    expect(msg).not.toBeNull();
  });

  test('overlay reuses the same DOM element on second call', async () => {
    await showLoginFailureOverlay('offline');
    const first = document.getElementById('moss-login-failure-overlay');
    await showLoginFailureOverlay('unreachable');
    const second = document.getElementById('moss-login-failure-overlay');
    expect(first).toBe(second);
    expect(document.querySelectorAll('#moss-login-failure-overlay').length).toBe(1);
  });
});

// ── Hide overlay ──────────────────────────────────────────────────────────────

describe('hideLoginFailureOverlay', () => {
  test('removes visible class', async () => {
    await showLoginFailureOverlay('offline');
    hideLoginFailureOverlay();
    const el = document.getElementById('moss-login-failure-overlay');
    expect(el?.classList.contains('moss-login-failure-overlay--visible')).toBe(false);
  });

  test('empties the overlay content', async () => {
    await showLoginFailureOverlay('offline');
    hideLoginFailureOverlay();
    const el = document.getElementById('moss-login-failure-overlay');
    expect(el?.innerHTML).toBe('');
  });

  test('is a no-op when overlay was never shown', () => {
    // Must not throw.
    expect(() => hideLoginFailureOverlay()).not.toThrow();
  });
});

// ── Retry wiring ─────────────────────────────────────────────────────────────

describe('Retry button', () => {
  test('clicking Retry hides the overlay', async () => {
    await showLoginFailureOverlay('offline');
    const btn = document.querySelector<HTMLButtonElement>('.moss-login-failure-overlay__retry');
    btn?.click();
    // Flush the async handler chain: hideOverlay (sync) → invoke(retry_browser_panel).
    await flushAsync();
    expect(isLoginFailureOverlayVisible()).toBe(false);
  });

  test('clicking Retry invokes retry_browser_panel', async () => {
    await showLoginFailureOverlay('offline');
    vi.mocked(invoke).mockClear(); // clear the show-call
    const btn = document.querySelector<HTMLButtonElement>('.moss-login-failure-overlay__retry');
    btn?.click();
    await flushAsync();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('retry_browser_panel');
  });

  test('clicking Retry leaves the reload to the host command', async () => {
    await showLoginFailureOverlay('offline');
    vi.mocked(invoke).mockClear();
    const btn = document.querySelector<HTMLButtonElement>('.moss-login-failure-overlay__retry');
    btn?.click();
    await flushAsync();
    expect(vi.mocked(invoke)).not.toHaveBeenCalledWith('browser_chrome_action', { action: 'reload' });
  });
});

// ── Reason-to-message mapping (English) ──────────────────────────────────────

describe('reason message mapping (en)', () => {
  const cases: [LoginFailureReason, string][] = [
    ['offline', 'No internet connection.'],
    ['likely_restricted', "Can't reach matters.town"],
    ['unreachable', "Can't reach matters.town."],
    ['tls_error', "Connection to matters.town couldn't be secured."],
    ['loaded_blank', 'The page loaded but looks empty.'],
  ];

  for (const [reason, expected] of cases) {
    test(`${reason} → "${expected}"`, async () => {
      await showLoginFailureOverlay(reason);
      const msg = document.querySelector('.moss-login-failure-overlay__message');
      expect(msg?.textContent).toContain(expected);
    });
  }
});

// ── Locale: zh-hans ───────────────────────────────────────────────────────────

describe('reason message mapping (zh-hans)', () => {
  beforeEach(() => setLocale('zh-hans'));
  afterEach(() => setLocale('en'));

  test('likely_restricted → zh-hans message', async () => {
    await showLoginFailureOverlay('likely_restricted');
    const msg = document.querySelector('.moss-login-failure-overlay__message');
    expect(msg?.textContent).toContain('matters.town');
    expect(msg?.textContent).toContain('受限');
  });

  test('retry button → 重试', async () => {
    await showLoginFailureOverlay('offline');
    const btn = document.querySelector('.moss-login-failure-overlay__retry');
    expect(btn?.textContent).toBe('重试');
  });
});

// ── Locale: zh-hant ───────────────────────────────────────────────────────────

describe('reason message mapping (zh-hant)', () => {
  beforeEach(() => setLocale('zh-hant'));
  afterEach(() => setLocale('en'));

  test('likely_restricted → zh-hant message', async () => {
    await showLoginFailureOverlay('likely_restricted');
    const msg = document.querySelector('.moss-login-failure-overlay__message');
    expect(msg?.textContent).toContain('matters.town');
    expect(msg?.textContent).toContain('受限');
  });

  test('retry button → 重試', async () => {
    await showLoginFailureOverlay('offline');
    const btn = document.querySelector('.moss-login-failure-overlay__retry');
    expect(btn?.textContent).toBe('重試');
  });
});

// ── No-load navigation watchdog (GFW transport-RST: page never loads) ──────────

describe('login nav watchdog', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cancelLoginNavWatchdog();
    vi.useRealTimers();
  });

  test('fires probe_login_reachability after the timeout when no page loads', () => {
    armLoginNavWatchdog();
    expect(invoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(12000);
    expect(invoke).toHaveBeenCalledWith('probe_login_reachability');
  });

  test('cancel before the timeout prevents the probe (page loaded)', () => {
    armLoginNavWatchdog();
    cancelLoginNavWatchdog(); // simulates `login-browser-loaded`
    vi.advanceTimersByTime(20000);
    expect(invoke).not.toHaveBeenCalled();
  });

  test('re-arm replaces the prior timer (only one probe fires)', () => {
    armLoginNavWatchdog();
    vi.advanceTimersByTime(8000);
    armLoginNavWatchdog(); // re-arm (e.g. on Retry) resets the clock
    vi.advanceTimersByTime(8000); // 16s total, but only 8s since re-arm
    expect(invoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(4000); // now 12s since re-arm
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  // 2A: the RELIABLE, proxy-respecting "page loaded" signal is the native
  // on_page_load(Finished) event (ActionPanelLoaded), NOT the JS
  // `login-browser-loaded` event (which silently no-ops from a remote
  // cross-origin webview like matters.town). markLoginBrowserLoaded is the
  // sink for that native signal and must cancel the watchdog.
  test('markLoginBrowserLoaded cancels the watchdog — no probe fires (2A)', () => {
    armLoginNavWatchdog();
    markLoginBrowserLoaded(); // native ActionPanelLoaded for the login panel
    vi.advanceTimersByTime(20000);
    expect(invoke).not.toHaveBeenCalledWith('probe_login_reachability');
  });
});

// ── Every failure report shows the overlay ────────────────────────────────────
//
// The host drops a failure report for a page that already rendered, so the
// overlay trusts each LoginBrowserFailed it receives.
describe('showLoginFailureOverlay on every LoginBrowserFailed', () => {
  test.each(['offline', 'unreachable', 'likely_restricted', 'tls_error', 'loaded_blank'] as const)(
    '%s shows the overlay, even after a native page load',
    async (reason) => {
      markLoginBrowserLoaded();
      await showLoginFailureOverlay(reason);
      expect(isLoginFailureOverlayVisible()).toBe(true);
    },
  );
});
