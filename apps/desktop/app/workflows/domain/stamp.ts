/**
 * The freshness stamp — which IS the recheck control.
 *
 * "checked 30 seconds ago" is a button, not a caption. The thing that says how
 * stale the answer is, is the thing that refreshes it, so there is no separate
 * "Check now" chrome standing next to the real content and competing with it.
 *
 * IN THE WARN TONE IT LABELS ITSELF "Check now". That is the one moment the
 * user is hunting for the control rather than reading the timestamp — the site
 * is not answering, and "checked 20 seconds ago" tells them nothing they want.
 * The control does not change; only what it calls itself does.
 *
 * IT FOOTS THE LEDGER, NOT THE PILL ROW. It reports how fresh THOSE
 * observations are, and on the pill row it crowded out the state detail it was
 * standing beside. `ledger.ts` places it (`LedgerOptions.stampHtml`); this
 * module only renders it. With no ledger there is nothing whose freshness it
 * could be describing.
 *
 * IT DOES NOT RENDER AT ALL ON A RESTING PANEL. A settled state rests: same
 * pill row, and everything under it dropped — no ledger, no stamp, no detail.
 * That is the caller's decision (`DomainPanel.resting`), not something this
 * module can see, so a caller must simply not ask for a stamp at rest.
 *
 * The CSS lives with the rest of the domain primitives in
 * `@symbiosis-lab/moss-ui/ui/styles/shared/primitives.css`.
 */

import type { Tone } from './types';

/** Local escape — `workflows/domain/` may not import from `settings/`. */
const esc = (s: string): string =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** What the stamp calls itself when the site is not answering. */
const CHECK_NOW = 'Check now';

/**
 * The stamp's wording.
 *
 * `checkedAt` and `now` are both UNIX **seconds** — that is what the Rust probe
 * returns. `now` is a parameter so the wording is testable without fake timers.
 *
 * Separate from `renderStamp` because the same phrase is said twice in two
 * shapes: as the button here, and inside the resting dot's tooltip ("Served
 * from the edge · checked 4 minutes ago") where no button belongs.
 * `state-machine.ts` calls this for both.
 *
 * The register is: "checked 8 seconds ago",
 * "checked 30 seconds ago", "checked a minute ago", "checked 4 minutes ago". A
 * count of one is a word ("a minute", "an hour", "a day"), not a digit, at
 * every scale above seconds. Sub-second and clock-skew-into-the-future both
 * floor at one second rather than saying "0 seconds ago".
 *
 * An unusable timestamp names the control instead of inventing a freshness.
 * `checked_at` crosses the wire as a string (specta renders the Rust `i64` that
 * way), so the caller parses it, and a parse that fails yields `NaN` — which
 * would otherwise print "checked NaN seconds ago" on the panel.
 */
export function freshnessLabel(checkedAt: number, now: number, tone: Tone): string {
  if (tone === 'warn') return CHECK_NOW;

  if (!Number.isFinite(checkedAt) || !Number.isFinite(now)) return CHECK_NOW;

  const elapsed = Math.max(1, Math.floor(now - checkedAt));

  if (elapsed < MINUTE) {
    return elapsed === 1 ? 'checked 1 second ago' : `checked ${elapsed} seconds ago`;
  }
  if (elapsed < HOUR) {
    const minutes = Math.floor(elapsed / MINUTE);
    return minutes === 1 ? 'checked a minute ago' : `checked ${minutes} minutes ago`;
  }
  if (elapsed < DAY) {
    const hours = Math.floor(elapsed / HOUR);
    return hours === 1 ? 'checked an hour ago' : `checked ${hours} hours ago`;
  }
  const days = Math.floor(elapsed / DAY);
  return days === 1 ? 'checked a day ago' : `checked ${days} days ago`;
}

/**
 * Render the stamp, from the label the state machine already worked out
 * (`DomainPanel.stamp`).
 *
 * A `<button>`, because it is the recheck control — `type="button"`, or it
 * submits the settings form it sits inside. A blank label renders nothing at
 * all: a stamp with nothing to say would be a control with no name on it.
 */
export function renderStamp(label: string): string {
  if (label.trim() === '') return '';
  return `<button class="moss-domain-stamp" type="button">${esc(label)}</button>`;
}
