/**
 * ComboSearchController — owns the search state machine for the domain combo.
 *
 * Network-level search sub-states (idle, popular-inflight, extended-inflight,
 * done, error) are a separate concern from the UX flow state in domain-flow-state.ts.
 * This controller manages only the search layer.
 */

import { debug, error as logError } from '@symbiosis-lab/moss-ui/ui/log';
import type { AssignableDomain } from '../../../bindings';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { acceleratable } from '../../../workflows/domain/state-machine';

// ── Types ─────────────────────────────────────────────────────────────────────

export interface SearchResultDomain {
  domain: string;
  available: boolean;
  price: number | null;
  currency: string | null;
  /** True if this row came from NAME_SUGGEST's `lookup` array (exact TLD
   *  match for the user's typed base); false for creative suggestions. */
  isLookup: boolean;
}

export type ComboSearchState =
  | { kind: 'idle' }
  | { kind: 'popular-inflight';  query: string; results: SearchResultDomain[]; exactMatch?: SearchResultDomain | null }
  | { kind: 'extended-inflight'; query: string; results: SearchResultDomain[]; exactMatch?: SearchResultDomain | null }
  | { kind: 'done';              query: string; results: SearchResultDomain[]; exactMatch?: SearchResultDomain | null }
  | { kind: 'error'; query: string; message: string }
  /**
   * Calm, client-side validation hint — input is obviously invalid so we
   * short-circuit before the network. Rendered in a separate style from
   * `error` (no retry, no red).
   */
  | { kind: 'hint'; query: string; hint: string };

/**
 * Pure validator for obviously-invalid domain input. The seta server
 * is the authoritative validator — this just catches the cheap, obvious
 * cases so we don't hit the network for them. Mirrors the rules the
 * server would reject (in src/routes/domains.ts).
 *
 * Returns `{ ok: true }` for anything that should proceed to search;
 * callers must still handle an ambiguous server 400.
 */
export function validateDomainInput(input: string): { ok: true } | { ok: false; hint: string } {
  const trimmed = input.trim();
  if (trimmed === '') {
    return { ok: false, hint: t('deployment.domain.hint_keep_typing') };
  }
  const lowered = trimmed.toLowerCase();
  // Split into labels (label.label.label); an input without a dot is a single label.
  const labels = lowered.split('.');
  for (const label of labels) {
    if (label.startsWith('-')) {
      return { ok: false, hint: t('deployment.domain.hint_leading_hyphen') };
    }
    if (label.endsWith('-')) {
      return { ok: false, hint: t('deployment.domain.hint_trailing_hyphen') };
    }
    if (label.length > 63) {
      return { ok: false, hint: t('deployment.domain.hint_too_long') };
    }
  }
  if (!/^[a-z0-9.\-]+$/.test(lowered)) {
    return { ok: false, hint: t('deployment.domain.hint_invalid_chars') };
  }
  return { ok: true };
}

/**
 * The labels of a whole name (`blog.example.com`), or null for anything a
 * host could not serve: an invalid name, one label, an empty label, a one-letter TLD.
 */
export function domainLabels(input: string): string[] | null {
  const name = input.trim().toLowerCase();
  if (!validateDomainInput(name).ok) return null;
  const labels = name.split('.');
  return labels.length >= 2 && labels.every((l) => l !== '') && labels[labels.length - 1].length >= 2 ? labels : null;
}

export interface SearchRemoteResult {
  results: SearchResultDomain[];
  hasMore: boolean;
  availableCount: number;
  /** Exact-TLD match from the remote (populated when user typed a domain with a dot). */
  exactMatch?: SearchResultDomain | null;
}

export interface SearchRemoteError {
  error: string;
}

export interface ComboSearchControllerOpts {
  fetchOwned: () => Promise<AssignableDomain[]>;
  searchRemote: (
    query: string,
    phase: 'popular' | 'extended',
  ) => Promise<SearchRemoteResult | SearchRemoteError>;
  /**
   * Milliseconds to debounce `setQuery`. Default 500.
   * Pass 0 to skip setTimeout entirely for synchronous dispatch in tests.
   */
  debounceMs?: number;
  minQueryLength?: number;
  extendedThreshold?: number;
  /**
   * The folder's deploy method. Another host (set, not `moss`) serves any
   * name, so a subdomain settles for connecting; moss's server sells and
   * links only a registered domain. The same test as the Rust connect.
   */
  deployMethod?: () => string | null;
  onChange: () => void;
}

// ── Controller ────────────────────────────────────────────────────────────────

export class ComboSearchController {
  private _state: ComboSearchState = { kind: 'idle' };
  private _ownedCache: AssignableDomain[] | null = null;
  private _query = '';

  private readonly fetchOwnedFn: () => Promise<AssignableDomain[]>;
  private readonly searchRemoteFn: (
    query: string,
    phase: 'popular' | 'extended',
  ) => Promise<SearchRemoteResult | SearchRemoteError>;
  private readonly debounceMs: number;
  private readonly minQueryLength: number;
  private readonly extendedThreshold: number;
  private readonly deployMethod: () => string | null;
  private readonly onChange: () => void;

  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  /** Race-gate: tracks the query for which a popular-phase request is pending. */
  private popularInFlight: string | null = null;
  /** Race-gate: tracks the query for which an extended-phase request is pending. */
  private extendedInFlight: string | null = null;

  constructor(opts: ComboSearchControllerOpts) {
    this.fetchOwnedFn = opts.fetchOwned;
    this.searchRemoteFn = opts.searchRemote;
    this.debounceMs = opts.debounceMs ?? 500;
    this.minQueryLength = opts.minQueryLength ?? 1;
    this.extendedThreshold = opts.extendedThreshold ?? 10;
    this.deployMethod = opts.deployMethod ?? (() => null);
    this.onChange = opts.onChange;
  }

  get state(): ComboSearchState {
    return this._state;
  }

  get ownedCache(): AssignableDomain[] | null {
    return this._ownedCache;
  }

  /** Fetch owned domains, reset search state to idle, notify. */
  async open(): Promise<void> {
    this._query = '';
    this._state = { kind: 'idle' };
    this.extendedInFlight = null;
    this.popularInFlight = null;

    debug('[ComboSearch] open: fetching owned');
    try {
      this._ownedCache = await this.fetchOwnedFn();
      debug(`[ComboSearch] open: owned fetched, count=${this._ownedCache.length}`);
    } catch (e) {
      logError(`[ComboSearch] open: fetchOwned failed: ${e instanceof Error ? e.message : String(e)}`);
      this._ownedCache = [];
    }

    this.onChange();
  }

  /**
   * Sync-filter owned list + debounced remote search.
   * Calling this clears any stale error and triggers a re-render via onChange.
   */
  setQuery(value: string): void {
    const trimmed = value.trim();
    this._query = trimmed;

    // Clear any stale error/hint immediately on new input
    if (this._state.kind === 'error' || this._state.kind === 'done' || this._state.kind === 'hint') {
      // Reset to idle so the error/hint row disappears
      this._state = { kind: 'idle' };
    }

    // Cancel any pending extended in-flight for the old query
    this.extendedInFlight = null;

    // Cancel prior debounce
    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }

    // Cheap client-side validation: short-circuit BEFORE hitting the API
    // for obvious bad input (leading/trailing hyphen, invalid chars, too
    // long). Empty / too-short inputs fall through to the min-length
    // branch below so the existing "type to search" empty state is shown.
    if (trimmed.length >= this.minQueryLength) {
      const validation = validateDomainInput(trimmed);
      if (!validation.ok) {
        this.popularInFlight = null;
        this._state = { kind: 'hint', query: trimmed, hint: validation.hint };
        debug(`[ComboSearch] setQuery: validation hint="${validation.hint}" query="${trimmed}"`);
        this.onChange();
        return;
      }
      // The name search answers only a registered domain, so a subdomain never asks it.
      if ((domainLabels(trimmed)?.length ?? 0) > 2) {
        this.popularInFlight = null;
        this._state = !acceleratable(this.deployMethod())
          ? { kind: 'done', query: trimmed, results: [] }
          : { kind: 'hint', query: trimmed, hint: t('deployment.domain.hint_whole_domain') };
        this.onChange();
        return;
      }
    }

    if (trimmed.length >= this.minQueryLength) {
      // Mark popular as in-flight BEFORE the timer fires so renderDropdown
      // can show "Searching…" immediately.
      this.popularInFlight = trimmed;
      this._state = { kind: 'popular-inflight', query: trimmed, results: [] };
      debug(`[ComboSearch] setQuery: query="${trimmed}", length=${trimmed.length}`);
      this.onChange();

      if (this.debounceMs === 0) {
        // Skip setTimeout entirely for instant dispatch (useful in tests)
        void this.runPopular(trimmed);
      } else {
        this.debounceTimer = setTimeout(() => {
          this.debounceTimer = null;
          void this.runPopular(trimmed);
        }, this.debounceMs);
      }
    } else {
      this.popularInFlight = null;
      this._state = { kind: 'idle' };
      this.onChange();
    }
  }

  /**
   * Retry the most recent failed query without re-debouncing.
   * No-op if the controller is not currently in the error state.
   */
  retry(): void {
    if (this._state.kind !== 'error') return;
    const query = this._state.query;
    debug(`[ComboSearch] retry: query="${query}"`);

    // Re-arm popular in-flight for this query
    this.popularInFlight = query;
    this._state = { kind: 'popular-inflight', query, results: [] };
    this.onChange();

    void this.runPopular(query);
  }

  /** Reset + cancel pending timers. */
  close(): void {
    const wasInFlight = this.popularInFlight !== null || this.extendedInFlight !== null;
    if (wasInFlight) {
      debug(`[ComboSearch] close: canceling in-flight (popular="${this.popularInFlight}", extended="${this.extendedInFlight}")`);
    }
    this._query = '';
    this._state = { kind: 'idle' };
    this.popularInFlight = null;
    this.extendedInFlight = null;

    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
  }

  /** Returns owned domains filtered by current query (case-insensitive substring). */
  getFilteredOwned(): AssignableDomain[] {
    const owned = this._ownedCache ?? [];
    const q = this._query.toLowerCase();
    if (!q) return owned;
    return owned.filter(d => d.host.toLowerCase().includes(q));
  }

  // ── Internal search methods ───────────────────────────────────────────────

  private async runPopular(query: string): Promise<void> {
    let shouldRunExtended = false;
    let popularResults: SearchResultDomain[] = [];
    let popularExactMatch: SearchResultDomain | null = null;

    debug(`[ComboSearch] popular: start query="${query}"`);
    try {
      const result = await this.searchRemoteFn(query, 'popular');

      // Race-gate: if the current query has changed, this response is stale
      if (this._query !== query) {
        debug(`[ComboSearch] dropped stale popular: for="${query}" currentQuery="${this._query}"`);
        return;
      }

      if ('error' in result) {
        logError(`[ComboSearch] popular: failed query="${query}", error=${result.error}`);
        if (this.popularInFlight === query) {
          this.popularInFlight = null;
          this._state = { kind: 'error', query, message: result.error };
          this.onChange();
        }
        return;
      }

      popularResults = [...result.results];
      this.sortResults(popularResults);
      popularExactMatch = result.exactMatch ?? null;

      const hasMore = result.hasMore;
      const availableCount = result.availableCount;
      shouldRunExtended = hasMore && availableCount < this.extendedThreshold;
      debug(`[ComboSearch] popular: done query="${query}", available=${availableCount}, total=${result.results.length}, hasMore=${hasMore}`);
    } catch (e) {
      if (this._query !== query) return;
      logError(`[ComboSearch] popular: failed query="${query}", error=${e instanceof Error ? e.message : String(e)}`);
      if (this.popularInFlight === query) {
        this.popularInFlight = null;
        this._state = { kind: 'error', query, message: t('deployment.domain.search_failed') };
        this.onChange();
      }
      return;
    }

    // Only update state if this query is still the live one
    if (this.popularInFlight !== query) return;
    this.popularInFlight = null;

    if (shouldRunExtended) {
      this.extendedInFlight = query;
      this._state = { kind: 'extended-inflight', query, results: popularResults, exactMatch: popularExactMatch };
      this.onChange();
      await this.runExtended(query, popularResults, popularExactMatch);
    } else {
      this._state = { kind: 'done', query, results: popularResults, exactMatch: popularExactMatch };
      this.onChange();
    }
  }

  private async runExtended(
    query: string,
    popularResults: SearchResultDomain[],
    popularExactMatch: SearchResultDomain | null,
  ): Promise<void> {
    debug(`[ComboSearch] extended: start query="${query}"`);
    try {
      const result = await this.searchRemoteFn(query, 'extended');

      // Race-gate: both the active query AND the extended marker must still match
      if (this._query !== query || this.extendedInFlight !== query) {
        debug(`[ComboSearch] dropped stale extended: for="${query}" currentQuery="${this._query}"`);
        return;
      }

      if (!('error' in result)) {
        // The popular rows are already on screen and may be under the pointer: they keep their
        // places, and the new rows are sorted among themselves below them.
        const shown = new Set(popularResults.map(r => r.domain));
        const more = result.results.filter(r => !shown.has(r.domain));
        this.sortResults(more);
        const merged = [...popularResults, ...more];

        // First-non-null precedence: popular's exactMatch takes priority
        const exactMatch = popularExactMatch ?? result.exactMatch ?? null;

        if (this.extendedInFlight === query) {
          this.extendedInFlight = null;
          this._state = { kind: 'done', query, results: merged, exactMatch };
          debug(`[ComboSearch] extended: done query="${query}", merged=${merged.length}`);
          this.onChange();
        }
      } else {
        // Extended failure is non-fatal — keep popular results
        logError(`[ComboSearch] extended: failed query="${query}", error=${result.error}`);
        if (this.extendedInFlight === query) {
          this.extendedInFlight = null;
          this._state = { kind: 'done', query, results: popularResults, exactMatch: popularExactMatch };
          this.onChange();
        }
      }
    } catch (e) {
      // Extended failure is non-fatal — keep popular results
      logError(`[ComboSearch] extended: failed query="${query}", error=${e instanceof Error ? e.message : String(e)}`);
      if (this.extendedInFlight === query) {
        this.extendedInFlight = null;
        this._state = { kind: 'done', query, results: popularResults, exactMatch: popularExactMatch };
        this.onChange();
      }
    }
  }

  /** Sort results: available first, then taken. Within available:
   *  lookup (exact TLD matches) before creative suggestions, then price asc
   *  (null price sorts last). Within taken, original order is preserved. */
  sortResults(results: SearchResultDomain[]): void {
    results.sort((a, b) => {
      // Available first
      if (a.available !== b.available) return a.available ? -1 : 1;
      if (!a.available) return 0; // Preserve order for taken
      // Within available: lookup (exact TLD) before suggestion (creative)
      if (a.isLookup !== b.isLookup) return a.isLookup ? -1 : 1;
      // Within same group: price ascending (nulls last)
      const ap = a.price ?? Number.POSITIVE_INFINITY;
      const bp = b.price ?? Number.POSITIVE_INFINITY;
      return ap - bp;
    });
  }
}
