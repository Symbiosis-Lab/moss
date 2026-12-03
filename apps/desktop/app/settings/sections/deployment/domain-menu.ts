/**
 * The domain picker's menu: what the Domain row's search box drops down, and
 * the confirmation that follows a pick.
 *
 * Pure builders from state to `CtxMenuEntry[]` for the shared ctx-menu, so the
 * section supplies the state and the callbacks and the menu supplies every key
 * (arrows, Home/End, Enter/Space, Escape). Structural parameter types, no
 * `bindings.ts` import — same rule as `host-row.ts`.
 *
 * ## A confirmation is a second menu, not a row inside the first
 *
 * Choosing an owned domain asks "use / switch / connect?". That question used
 * to be an inline row stuffed into the open dropdown, with its own buttons,
 * focus hand-off and error row. It is now a small menu of its own, opened after
 * the pick closes the list: the message is a note, "Use" and "Cancel" are rows,
 * and a failed attempt reopens the same menu with the error on top. Nothing in
 * ctx-menu had to learn about forms, and the buttons got the keyboard model
 * for free.
 *
 * ## The registered domain is an offer, not a dead end
 *
 * A domain that comes back registered is where a user who already owns a
 * domain arrives, so it is the entry point to attachment,
 * not a dead end. The row reads `Use a domain you already own — Connect it`
 * and carries `data-action="connect:<host>"`. Two consequences worth stating,
 * because each one is a deliberate omission:
 *
 *  - **No strikethrough.** Struck-out text is the picture of "unavailable",
 *    and this row is the opposite.
 *  - **Not `disabled`.** A disabled row is skipped by the keyboard, so the offer
 *    would be reachable by mouse only. It has to be reachable both ways or it is
 *    not an entry point.
 *
 * Ownership needs no separate proof: pointing DNS at the deploy target IS the
 * proof, and seta's 409 covers a hostname another site already claimed. So an
 * *available* domain is still a purchase and a *registered* one is still an
 * offer — moss never has to ask which of the two the user meant.
 */

import { formatNumber, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { joinCtxGroups, type CtxMenuEntry } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import type { ComboSearchState, SearchResultDomain } from './combo-search-controller';

/** A domain the signed-in identity owns at seta, as the menu needs it. */
export interface OwnedDomainRow {
  host: string;
  assigned_to?: { id: string } | null;
}

/** Which domain this folder already uses, and which site it is. */
export interface OwnedItemContext {
  currentHost: string | null;
  currentSiteId: string | null;
}

/** What the menu shows and what each kind of row does when chosen. */
export interface DomainMenuModel {
  /** Owned domains matching the typed text. */
  owned: OwnedDomainRow[];
  /** How many domains the identity owns in all, typed text aside. */
  ownedTotal: number;
  ctx: OwnedItemContext;
  search: ComboSearchState;
  emailVerified: boolean;
  onUseOwned(host: string): void;
  onPurchase(r: SearchResultDomain): void;
  onConnect(host: string): void;
  onRetry(): void;
  onVerifyEmail(): void;
}

const note = (text: string, error = false): CtxMenuEntry => ({
  kind: 'note',
  render: (host) => {
    host.textContent = text;
    if (error) host.classList.add('ctx-hint--error');
  },
});

/** An owned domain: pick it to use here, unless it already serves this folder. */
function ownedEntry(d: OwnedDomainRow, m: DomainMenuModel): CtxMenuEntry {
  const inUse = d.host === m.ctx.currentHost;
  const elsewhere = d.assigned_to != null && d.assigned_to.id !== m.ctx.currentSiteId;
  const hereAlready = d.assigned_to != null && d.assigned_to.id === m.ctx.currentSiteId;
  return {
    id: `owned:${d.host}`,
    label: d.host,
    detail: inUse
      ? t('deployment.domain.status_in_use')
      : d.assigned_to == null
        ? t('deployment.domain.status_available')
        : elsewhere ? t('deployment.domain.status_used_by', { site: d.assigned_to.id }) : undefined,
    current: inUse,
    disabled: inUse || hereAlready,
    action: () => m.onUseOwned(d.host),
  };
}

/**
 * A search result: available → buy it, registered → connect the one you own.
 * Both are clickable and both are keyboard-reachable.
 */
/** A currency code Intl does not know throws, which would blank the whole menu. */
function priceLabel(price: number, currency: string): string {
  try {
    return formatNumber(price, { style: 'currency', currency });
  } catch {
    return `${formatNumber(price, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ${currency}`;
  }
}

function searchEntry(r: SearchResultDomain, m: DomainMenuModel): CtxMenuEntry {
  if (!r.available) {
    return {
      id: `connect:${r.domain}`,
      label: r.domain,
      detail: t('deployment.domain.connect_offer'),
      action: () => m.onConnect(r.domain),
    };
  }
  return {
    id: `purchase:${r.domain}`,
    label: r.domain,
    // seta always enriches /search responses with price + currency for
    // available domains (enrichSearchResultsWithPrices on the server), so the
    // fallback is unreachable in practice; it keeps a usable row if the registry hiccups.
    detail: r.price !== null && r.currency !== null
      ? priceLabel(r.price, r.currency)
      : t('deployment.domain.price_available'),
    action: () => m.onPurchase(r),
  };
}

/** Three shimmering placeholder rows while the first results are in flight. */
const skeleton: CtxMenuEntry = {
  kind: 'note',
  render: (host) => {
    host.innerHTML = '<div class="moss-skeleton-row"><span class="moss-skeleton-bar moss-skeleton-bar--name"></span><span class="moss-skeleton-bar moss-skeleton-bar--price"></span></div>'.repeat(3);
  },
};

/**
 * The picker, top to bottom: domains you own, the exact match, available
 * names, then taken ones (offered for connecting). Group labels appear once at
 * least two groups do; a "searching more" note sits after the available names
 * and before the taken ones.
 */
export function domainMenuEntries(m: DomainMenuModel): CtxMenuEntry[] {
  const s = m.search;
  const inflight = s.kind === 'popular-inflight' || s.kind === 'extended-inflight';
  const results = inflight || s.kind === 'done' ? s.results : [];
  const exact = inflight || s.kind === 'done' ? s.exactMatch ?? null : null;
  const notExact = (r: SearchResultDomain): boolean => !exact || r.domain !== exact.domain;

  const groups: Array<{ label: string; rows: CtxMenuEntry[] }> = [];
  if (m.owned.length > 0) {
    groups.push({ label: t('deployment.domain.section_your_domains'), rows: m.owned.map((d) => ownedEntry(d, m)) });
  }
  const awaitingFirst = s.kind === 'popular-inflight' && results.length === 0;
  if (!awaitingFirst) {
    if (exact) groups.push({ label: t('deployment.domain.section_exact_match'), rows: [searchEntry(exact, m)] });
    const available = results.filter((r) => r.available && notExact(r));
    if (available.length > 0) {
      groups.push({ label: t('deployment.domain.section_available'), rows: available.map((r) => searchEntry(r, m)) });
    }
  }
  const searchingMore = s.kind === 'extended-inflight' ? note(t('deployment.domain.searching_more_tlds')) : null;
  const taken = awaitingFirst ? [] : results.filter((r) => !r.available && notExact(r));
  const takenGroup = taken.length > 0
    ? { label: t('deployment.domain.section_taken'), rows: taken.map((r) => searchEntry(r, m)) }
    : null;

  const labelled = groups.length + (takenGroup ? 1 : 0) >= 2;
  const render = (g: { label: string; rows: CtxMenuEntry[] }): CtxMenuEntry[] =>
    labelled ? [note(g.label), ...g.rows] : g.rows;
  const body: CtxMenuEntry[][] = groups.map(render);
  if (searchingMore) {
    if (body.length > 0) body[body.length - 1].push(searchingMore);
    else body.push([searchingMore]);
  }
  if (takenGroup) body.push(render(takenGroup));
  if (awaitingFirst) body.push([skeleton]);

  // Error beats the generic empty states while a query stands.
  if (s.kind === 'error' && s.query !== '') {
    body.push([
      note(s.message, true),
      { id: 'retry-search', label: t('deployment.retry'), keepOpen: true, action: () => m.onRetry() },
    ]);
  } else if (s.kind === 'hint' && s.query !== '') {
    body.push([note(s.hint)]);
  } else if (body.length === 0) {
    const query = s.kind === 'idle' || s.kind === 'error' || s.kind === 'hint' ? '' : s.query;
    body.push([note(
      m.ownedTotal === 0 && query === '' ? t('deployment.domain.type_to_search')
        : query !== '' ? t('deployment.domain.no_domains_found', { query })
          : t('deployment.domain.no_domains'),
    )]);
  }

  // Owned domains never load for an unverified identity; this row is the way
  // from here to verifying.
  if (!m.emailVerified) {
    body.push([{ id: 'focus-email', label: t('deployment.domain.verify_to_see_owned'), action: () => m.onVerifyEmail() }]);
  }
  return joinCtxGroups(body);
}

/** What a confirmation asks, and what it does when answered. */
export interface DomainConfirm {
  /** The question, plain text. */
  message: string;
  primaryLabel: string;
  cancelLabel: string;
  /** Switching a domain away from another folder; softer wording otherwise. */
  destructive: boolean;
  onConfirm(): void;
}

/**
 * The confirmation menu's rows: an optional error from the last attempt, the
 * question, then the two answers. One builder for every question the picker
 * asks (use, switch, connect), since they differ only in wording and in what
 * the primary row does.
 */
export function confirmEntries(c: DomainConfirm, error?: string): CtxMenuEntry[] {
  return [
    ...(error ? [note(error, true)] : []),
    note(c.message),
    { kind: 'separator' },
    { id: 'domain-reassign', label: c.primaryLabel, danger: c.destructive, action: c.onConfirm },
    { id: 'domain-cancel', label: c.cancelLabel, action: () => {} },
  ];
}
