/**
 * Login browser-panel failure overlay.
 *
 * When the login webview renders blank (GFW / network failure), moss:
 *   1. The host hides the browser-panel webview before it emits the failure.
 *   2. Shows this shell-owned overlay div in the panel region (below the 48 px titlebar).
 *   3. Provides a single **Retry** button — the only action in v1.
 *
 * The titlebar chrome (Matters) stays visible throughout failure.
 *
 * Architecture:
 *   - The overlay div is injected into `document.body` on first use and
 *     positioned over the panel region with CSS.
 *   - `showLoginFailureOverlay` is called by the `LoginBrowserFailed` event
 *     handler in `app.ts`.
 *   - `hideLoginFailureOverlay` is called when the panel closes or on Retry
 *     (before the webview is re-shown).
 *   - Retry: hides overlay → invokes `retry_browser_panel`, which reloads the
 *     webview as a new navigation (hidden until that page finishes).
 */

import { invoke } from './platform/invoke';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { LoginFailureReason } from './bindings';
import { mountOverlay } from '@symbiosis-lab/moss-ui/ui/shared/overlay-layer';

// ── Overlay singleton ────────────────────────────────────────────────────────

const OVERLAY_ID = 'moss-login-failure-overlay';

/** Resolve the human-readable failure message for the current locale. */
function reasonMessage(reason: LoginFailureReason): string {
  switch (reason) {
    case 'offline':
      return t('login.failure.offline');
    case 'likely_restricted':
      return t('login.failure.likely_restricted');
    case 'unreachable':
      return t('login.failure.unreachable');
    case 'tls_error':
      return t('login.failure.tls_error');
    case 'loaded_blank':
      return t('login.failure.loaded_blank');
    default:
      // Exhaustiveness guard — unknown future variant.
      return t('login.failure.unreachable');
  }
}

/** Build (or reuse) the overlay DOM element. */
function getOrCreateOverlay(): HTMLElement {
  let el = document.getElementById(OVERLAY_ID);
  if (!el) {
    el = document.createElement('div');
    el.id = OVERLAY_ID;
    el.className = 'moss-panel-cover moss-login-failure-overlay';
    el.setAttribute('role', 'alert');
    el.setAttribute('aria-live', 'assertive');
    mountOverlay(el);
  }
  return el;
}

/**
 * Show the failure overlay for the given reason.
 *
 * This:
 *   1. Hides the login browser-panel webview (non-destructive).
 *   2. Renders the cloud-off icon + reason message + Retry button.
 *   3. Makes the overlay visible.
 *
 * The titlebar chrome (Matters) stays.
 */
export async function showLoginFailureOverlay(reason: LoginFailureReason): Promise<void> {
  // Build the overlay content. The host has already hidden the webview.
  const overlay = getOrCreateOverlay();
  const message = reasonMessage(reason);

  overlay.innerHTML =
    '<div class="moss-login-failure-overlay__inner">' +
      // Cloud-off SVG (muted, centered)
      '<svg class="moss-login-failure-overlay__icon" width="40" height="40" viewBox="0 0 24 24" ' +
        'fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" ' +
        'stroke-linejoin="round" aria-hidden="true">' +
        // Cloud outline
        '<path d="M18 10h-1.26A8 8 0 1 0 9 20h9a5 5 0 0 0 0-10z"/>' +
        // Slash through (cloud-off)
        '<line x1="2" y1="2" x2="22" y2="22"/>' +
      '</svg>' +
      '<p class="moss-login-failure-overlay__message">' +
        escapeHtml(message) +
      '</p>' +
      '<button class="moss-quiet-button moss-login-failure-overlay__retry" type="button">' +
        escapeHtml(t('login.failure.retry')) +
      '</button>' +
    '</div>';

  // Wire Retry button.
  const retryBtn = overlay.querySelector<HTMLButtonElement>('.moss-login-failure-overlay__retry');
  if (retryBtn) {
    retryBtn.addEventListener('click', handleRetry, { once: true });
  }

  // Step 3: show the overlay.
  overlay.classList.add('moss-login-failure-overlay--visible');
}

/**
 * Hide and empty the failure overlay.
 *
 * Called on:
 *   - ActionPanelClosed (panel closes; normal cleanup).
 *   - Retry (before re-showing the webview).
 */
export function hideLoginFailureOverlay(): void {
  const el = document.getElementById(OVERLAY_ID);
  if (!el) return;
  el.classList.remove('moss-login-failure-overlay--visible');
  // Detach Retry listener by replacing content (avoids stale handler if
  // hideLoginFailureOverlay is called from outside between two failures).
  el.innerHTML = '';
}

/** Whether the overlay is currently visible. */
export function isLoginFailureOverlayVisible(): boolean {
  const el = document.getElementById(OVERLAY_ID);
  return el?.classList.contains('moss-login-failure-overlay--visible') ?? false;
}

// ── No-load navigation watchdog ──────────────────────────────────────────────
//
// The blank-DOM init-script can only run if a document loads. The PRIMARY GFW
// failure is a transport-layer RST that delivers NO document — no
// DOMContentLoaded, no page-load event — so the init-script never runs and the
// dom-empty path never fires. This shell-side watchdog covers that case: armed
// when the login panel opens (and re-armed on Retry), it runs the reachability
// probe if the page hasn't reported `LoginDocumentArrived` within the window.
// The host emits `LoginDocumentArrived` when the document starts arriving, so a
// page whose scripts are slow (Ghost's admin) is never called empty.

const LOGIN_NAV_TIMEOUT_MS = 12000;
let _loginNavWatchdog: ReturnType<typeof setTimeout> | null = null;

/**
 * The login page reached the transport (native on_page_load Finished). This is
 * the authoritative "we are NOT offline" signal — it respects the system proxy
 * the webview uses, whereas the raw-TCP reachability probe does not. Cancels the
 * no-load watchdog. A failure report for a rendered page is dropped by the host.
 *
 * Wired to `MossEvent::ActionPanelLoaded` in app.ts, gated on login chrome.
 */
export function markLoginBrowserLoaded(): void {
  cancelLoginNavWatchdog();
}

/** Arm (or re-arm) the no-load watchdog. Called on login-panel open + Retry. */
export function armLoginNavWatchdog(): void {
  cancelLoginNavWatchdog();
  _loginNavWatchdog = setTimeout(() => {
    _loginNavWatchdog = null;
    // No document loaded within the window ⇒ probe to classify (offline /
    // restricted / unreachable). The probe emits LoginBrowserFailed → overlay.
    if (isLoginFailureOverlayVisible()) return; // already failed/shown
    invoke('probe_login_reachability').catch((e: unknown) => {
      console.warn('[login-failure] probe (nav-timeout) error:', e);
    });
  }, LOGIN_NAV_TIMEOUT_MS);
}

/** Cancel the no-load watchdog. Called on `LoginDocumentArrived` + panel close. */
export function cancelLoginNavWatchdog(): void {
  if (_loginNavWatchdog !== null) {
    clearTimeout(_loginNavWatchdog);
    _loginNavWatchdog = null;
  }
}

// ── Retry handler ────────────────────────────────────────────────────────────

/** Handle Retry: hide overlay, then ask the host to reload the login page. */
async function handleRetry(): Promise<void> {
  // 1. Remove the overlay immediately so the user sees something is happening.
  hideLoginFailureOverlay();

  // 2. The host reloads the webview as a new navigation and keeps it hidden
  //    until that page reports Finished; it owns the panel's visibility.
  await invoke('retry_browser_panel').catch((e: unknown) => {
    console.warn('[login-failure] retry_browser_panel error:', e);
  });

  // 3. Re-arm the no-load watchdog: the reload re-navigates; if it RSTs again
  //    (still behind the firewall), no document loads and we must re-detect.
  armLoginNavWatchdog();
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/** Minimal HTML escaper — prevents injection from translated strings. */
function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}
