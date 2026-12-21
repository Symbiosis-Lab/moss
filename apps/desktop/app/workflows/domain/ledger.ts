/**
 * The ledger — the glass back of the Domain row.
 *
 * Instead of "waiting for DNS", the user watches the real steps of the leg that
 * is currently moving: finished ones carry a wall-clock stamp, and the one in
 * flight carries what the probe actually observed ("resolves to 203.0.113.9,
 * expected 45.76.13.224").
 *
 * Four rules hold this to its job. All four come from the design.
 *
 * IT NEVER REPEATS A STATE WORD. The ledger holds ONLY the leg that is
 * currently moving. The finished leg is what the state pill beside the domain
 * says, so a "Connected · 2:44 pm" line in here would print one fact at two
 * levels and destroy the hierarchy. A renderer cannot enforce that — it is a
 * property of the steps it is handed — so this module deliberately offers no
 * affordance that invites it: no heading, no completed-leg section, no
 * "show earlier steps". Whoever builds the step list owns the rule.
 *
 * IT IS READ-ONLY. You watch the movement, you do not operate it. Nothing here
 * is a button, a link, or focusable. The single exception is the freshness
 * stamp, which is rendered by `stamp.ts` and handed in as HTML — it foots this
 * container because it says how fresh THESE observations are.
 *
 * THE RAIL IS DRAWN PER STEP, AT FULL STEP HEIGHT, WITH THE DOT PAINTED ON TOP.
 * A fixed-height segment off each glyph would leave a gap under any step
 * taller than the rest — the active one, which carries a detail line — so
 * every step instead emits the same markup and the rail is a `::before`
 * spanning its full height; the first and last steps clip it to the glyph's
 * centre so the line starts and stops on a dot rather than in mid-air. The
 * last step is marked with an explicit `--last` class, NOT `:last-child`,
 * because the stamp foots the same container: `:last-child` would be the
 * button, and the rail would run past the final dot into empty space.
 *
 * A NOT-YET-STARTED STEP IS A 3px DOT, NOT AN OUTLINE RING. An outline reads as
 * a control, and a column of empty rings was most of the visual noise. That is
 * purely a CSS consequence of `--waiting`; this module just emits the class.
 *
 * The CSS lives with the rest of the domain primitives in
 * `@symbiosis-lab/moss-ui/ui/styles/shared/primitives.css`.
 */

import type { DomainPanel, Step, Tone } from './types';

/** Local escape — `workflows/domain/` may not import from `settings/`. */
const esc = (s: string): string =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/**
 * Derived from `DomainPanel` rather than declared again, so a caller hands
 * `panel.ledger` straight in and the two shapes cannot drift apart.
 */
export type LedgerModel = NonNullable<DomainPanel['ledger']>;

export interface LedgerOptions {
  /** Drives `--{tone}`; a warn ledger drops the accent ring off the active step,
   *  because an accent ring reads as "progressing" and there it is stuck. */
  tone: Tone;
  /** The freshness stamp, already rendered by `stamp.ts`. Foots the ledger. */
  stampHtml?: string;
}

/**
 * One step's row.
 *
 * Enforces the two field rules rather than trusting the caller: only a finished
 * step may carry `at`, and only the active step may carry `detail`. A `detail`
 * on a done step is dropped —
 * the observation is what the probe sees NOW, and a stale one beside a finished
 * line reads as if it were still being checked.
 */
function stepHtml(s: Step, isLast: boolean): string {
  const at = s.state === 'done' && s.at ? `<span class="moss-domain-step-at">${esc(s.at)}</span>` : '';
  const detail =
    s.state === 'active' && s.detail
      ? `<span class="moss-domain-step-detail">${esc(s.detail)}</span>`
      : '';
  const last = isLast ? ' moss-domain-step--last' : '';
  return (
    `<div class="moss-domain-step moss-domain-step--${s.state}${last}">` +
    `<span class="moss-domain-step-glyph"></span>` +
    `<span class="moss-domain-step-label">${esc(s.label)}</span>` +
    at +
    detail +
    `</div>`
  );
}

/**
 * Render the ledger.
 *
 * With no steps there is nothing moving, so nothing is drawn at all — including
 * the stamp, which would otherwise claim a freshness for observations that do
 * not exist. A settled state rests: no ledger, no stamp.
 *
 * That makes an EMPTY step list a caller error, not a state to design for, and
 * the composing module must not produce one: `renderStatePill` suppresses the
 * state's detail phrase whenever `panel.ledger` is present, so a panel carrying
 * `ledger: { steps: [] }` loses its detail AND its stamp and draws as if it had
 * settled, while it is still working. A panel with nothing to show in the
 * ledger must omit the `ledger` key entirely. (`derivePanel`'s Connected branch
 * can reach `steps: []` — no CDN hostname yet and no records to paste.)
 */
export function renderLedger(ledger: LedgerModel, opts: LedgerOptions): string {
  if (ledger.steps.length === 0) return '';
  const steps = ledger.steps
    .map((s, i) => stepHtml(s, i === ledger.steps.length - 1))
    .join('');
  return `<div class="moss-domain-ledger moss-domain-ledger--${opts.tone}">${steps}${opts.stampHtml ?? ''}</div>`;
}
