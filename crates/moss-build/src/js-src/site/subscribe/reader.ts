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

const PENDING = '/_moss/account/pending';
const LINK_MS = 15 * 60_000;
let until = 0;
let timer: number | undefined;
let claiming = false;
let away = false;
let listening = false;

/** The next ask, sooner while the page is seen. None once the link is spent or out of time. */
function next(): void {
  clearTimeout(timer);
  if (!away && Date.now() < until) timer = window.setTimeout(claim, document.visibilityState === 'visible' ? 3000 : 15000);
}

/** The host signs this browser in only after the link was pressed here or its number tapped elsewhere. */
async function claim(): Promise<void> {
  if (claiming || away || Date.now() >= until) return;
  clearTimeout(timer);
  claiming = true;
  try {
    const res = await fetch(PENDING, { signal: AbortSignal.timeout(10_000) });
    if (res.status === 410) until = 0;
    else if (res.status === 200 && (await res.json()).signed_in) {
      until = 0;
      location.reload();
    }
  } catch {
    // The next turn asks again.
  }
  claiming = false;
  next();
}

/** Reloads this tab once the mailed link signs it in. One loop a page, however many times it is asked. */
export function waitForLink(): void {
  until = Date.now() + LINK_MS;
  if (!listening) {
    listening = true;
    document.addEventListener('visibilitychange', () => (document.visibilityState === 'visible' ? void claim() : next()));
    window.addEventListener('pagehide', () => {
      away = true;
      clearTimeout(timer);
    });
    window.addEventListener('pageshow', () => {
      away = false;
      void claim();
    });
  }
  next();
}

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
