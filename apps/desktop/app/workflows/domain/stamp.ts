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
import { localeTag, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

/** Local escape — `workflows/domain/` may not import from `settings/`. */
const esc = (s: string): string =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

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
 * An unusable timestamp names the control instead of inventing a freshness.
 * `checked_at` crosses the wire as a string (specta renders the Rust `i64` that
 * way), so the caller parses it, and a parse that fails yields `NaN` — which
 * would otherwise print "checked NaN seconds ago" on the panel.
 */
export function freshnessLabel(checkedAt: number, now: number, tone: Tone): string {
  if (tone === 'warn') return t('domain.stamp.check_now');

  if (!Number.isFinite(checkedAt) || !Number.isFinite(now)) return t('domain.stamp.check_now');

  // At least one second, so clock skew never reads as the future.
  const elapsed = Math.max(1, Math.floor(now - checkedAt));
  const [n, unit]: [number, Intl.RelativeTimeFormatUnit] =
    elapsed < MINUTE ? [elapsed, 'second']
      : elapsed < HOUR ? [Math.floor(elapsed / MINUTE), 'minute']
        : elapsed < DAY ? [Math.floor(elapsed / HOUR), 'hour']
          : [Math.floor(elapsed / DAY), 'day'];
  return t('domain.stamp.checked', { ago: new Intl.RelativeTimeFormat(localeTag()).format(-n, unit) });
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
