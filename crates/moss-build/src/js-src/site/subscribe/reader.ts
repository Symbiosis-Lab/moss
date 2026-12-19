/**
 * Whether this browser is signed in to the site, as the site's host says. The
 * host sets a readable hint cookie beside its session, so with no hint nothing
 * is asked and a visitor who never subscribed costs no request. While signed in
 * the root carries `data-moss-subscribed`, which moss's CSS and a theme read,
 * and each change is announced as `moss:subscribed` on `document`.
 */

const HINT = '__Host-moss_subscribed=1';
const SESSION = '/_moss/account/session';

const hinted = (): boolean => document.cookie.split('; ').includes(HINT);

function show(subscribed: boolean): void {
  const root = document.documentElement;
  if (root.hasAttribute('data-moss-subscribed') === subscribed) return;
  root.toggleAttribute('data-moss-subscribed', subscribed);
  document.dispatchEvent(new CustomEvent('moss:subscribed', { detail: { subscribed } }));
}

/** The site's host keeps no session, so no hint can say it or take it back while this page is open. */
export function subscribedHere(): void {
  show(true);
  document.documentElement.dataset.mossSubscribed = 'here';
}

// Carries only that a sign-in happened on this origin: no address, no token.
const SIGNED_IN = 'moss-signed-in';

/** Run by a page served with its members-only body, so a tab of this site waiting for the mailed link shows it too. */
export function announceSignIn(): void {
  if (typeof BroadcastChannel !== 'function') return;
  const channel = new BroadcastChannel(SIGNED_IN);
  channel.postMessage(1);
  channel.close();
}

/**
 * Reloads this tab when the mailed link signs in another tab of this browser.
 * No polling: a link opened in a mail app's browser or on another device is
 * seen by no tab here.
 */
export function reloadOnSignIn(): void {
  if (waiting || typeof BroadcastChannel !== 'function') return;
  waiting = new BroadcastChannel(SIGNED_IN);
  waiting.onmessage = () => location.reload();
}
let waiting: BroadcastChannel | null = null;

let asking: Promise<void> | null = null;

/**
 * Shows the hint at once, then asks the host. Only a 401 takes "Subscribed"
 * back (the host clears the hint with it); an outage keeps what the hint said.
 */
export function syncReader(): Promise<void> {
  if (!hinted()) {
    if (document.documentElement.dataset.mossSubscribed !== 'here') show(false);
    return Promise.resolve();
  }
  show(true);
  asking ??= fetch(SESSION, { headers: { Accept: 'application/json' } })
    .then(
      (res) => {
        if (res.status === 401) show(false);
      },
      () => {},
    )
    .finally(() => {
      asking = null;
    });
  return asking;
}

/** Runs before the body paints, and again when a tab comes back, as after the link signed in another tab. */
export function watchReader(): void {
  if (typeof document === 'undefined') return;
  void syncReader();
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void syncReader();
  });
}
