/**
 * The state, as it rides the domain's own line.
 *
 * THE STATE RIDES THE DOMAIN'S LINE. It is a fact about the domain, so it is
 * emitted to sit BESIDE the pill, level with it — never as its own row above
 * the ledger: with the same left edge and dot, "Connected" would read as the
 * ledger's first entry rather than as its headline, and one panel would say
 * "Connected" twice at two different levels. This module
 * therefore returns one inline element and nothing block-level; the pill row
 * (`moss-domain-pill-row`) is the caller's, and it drops this in beside the
 * input.
 *
 * ONE ELABORATION AT A TIME. The muted detail phrase renders ONLY when no
 * ledger is open. "Connected · finishing acceleration" above a ledger of the
 * acceleration steps says the same thing twice and crowds the row until
 * it truncates. The caller says whether a ledger is
 * open; the SUPPRESSION itself lives here, so no caller can get it wrong.
 *
 * A SETTLED STATE RESTS. A resting panel renders the same row with the detail
 * dropped, and the setup facts move to the dot's tooltip — available on demand,
 * never standing chrome.
 *
 * THE SITE'S STATUS FOLLOWS THE WORD. "Updated 3 days ago", "Publishing…" or
 * "Publish failed" is a fact about the site, not the setup, so it stays at
 * rest and under a ledger: "Live · Updated 3 days ago".
 *
 * Rules enforced at render level by `tests/render-gates/app/domain-row.spec.ts`.
 *
 * Nothing here touches `bindings.ts`, `@tauri-apps/*` or `settings/` — every
 * word of copy arrives in the `StateModel`.
 */

import type { DomainPanel, StateModel } from './types';

/** Local, because `settings/` is off-limits to this folder. */
const esc = (s: string): string =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** What the pill row knows that the state itself does not. */
export interface StatePillOptions {
  /**
   * What the dot says on hover. This is where the setup facts go once they stop
   * being news. Rendered as `data-tooltip` — never `title`, which paints an
   * OS bubble that ignores moss's tokens.
   */
  hover?: string;
  /** A ledger is open beneath the pill. Suppresses the detail phrase. */
  hasLedger?: boolean;
  /** Settled and no longer news. Suppresses the detail phrase. */
  resting?: boolean;
  /** The site's publish status, after the word; `warn` is a failed publish. */
  status?: { text: string; warn?: string } | null;
}

/**
 * The dot + word (+ detail) that rides the domain's line.
 *
 * Returns `''` for a missing state — the empty domain row has nothing to say,
 * and an empty string keeps the caller free of a conditional.
 */
export function renderStatePill(state: StateModel | undefined, opts: StatePillOptions = {}): string {
  if (!state) return '';

  const tone = state.tone;
  // Enforced here rather than at the call site: the ledger if
  // there is one, the phrase if there isn't, and nothing at rest.
  const showDetail = !opts.resting && !opts.hasLedger;
  const tooltip = opts.hover ? ` data-tooltip-position="top" data-tooltip="${esc(opts.hover)}"` : '';

  // The detail is its own element so the stylesheet can truncate it with an
  // ellipsis rather than wrap the pill row onto a second line.
  const detail =
    showDetail && state.detail
      ? `<span class="moss-domain-state-detail">${esc(state.detail)}</span>`
      : '';

  const status = [
    opts.status?.text ? `<span class="moss-domain-state-detail">· ${esc(opts.status.text)}</span>` : '',
    opts.status?.warn ? `<span class="moss-domain-state-detail moss-caption-warn">· ${esc(opts.status.warn)}</span>` : '',
  ].join('');

  return (
    `<span class="moss-domain-state moss-domain-state--${tone}"${tooltip}>` +
    `<span class="moss-domain-dot moss-domain-dot--${tone}"></span>` +
    `<span class="moss-domain-state-label">${esc(state.label)}</span>` +
    detail +
    status +
    `</span>`
  );
}

/**
 * The same thing, taking the panel's own fields, so a caller never has to
 * derive `hasLedger` by hand and never has a chance to derive it wrongly.
 *
 * `resting` is required, exactly as it is on `DomainPanel`. Making it optional
 * here would hand back the mistake this function exists to prevent: an omitted
 * flag reads as "busy", so a settled panel would quietly grow its detail phrase
 * back.
 */
export function renderStatePillForPanel(
  panel: Pick<DomainPanel, 'state' | 'hover' | 'ledger' | 'resting'>,
  status?: StatePillOptions['status'],
): string {
  return renderStatePill(panel.state, {
    hover: panel.hover,
    resting: panel.resting,
    hasLedger: !!panel.ledger,
    status,
  });
}
