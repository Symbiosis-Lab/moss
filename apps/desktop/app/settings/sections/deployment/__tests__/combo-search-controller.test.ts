/**
 * Unit tests for ComboSearchController — zero DOM, fake inputs/outputs.
 * These test the search state machine in isolation.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';
import { ComboSearchController, validateDomainInput } from '../combo-search-controller';
import type { SearchResultDomain, SearchRemoteResult, SearchRemoteError } from '../combo-search-controller';

// ── Helpers ───────────────────────────────────────────────────────────────────

function makeResult(domains: Array<{ domain: string; available?: boolean; price?: number; isLookup?: boolean }>): SearchRemoteResult {
  return {
    results: domains.map(d => ({
      domain: d.domain,
      available: d.available ?? true,
      price: d.price ?? 10,
      currency: 'USD',
      isLookup: d.isLookup ?? true,
    })),
    hasMore: false,
    availableCount: domains.filter(d => d.available !== false).length,
  };
}

function makeRemote(
  popular: SearchRemoteResult | SearchRemoteError,
  extended?: SearchRemoteResult | SearchRemoteError,
) {
  const fn = vi.fn();
  fn.mockImplementationOnce(() => Promise.resolve(popular));
  if (extended !== undefined) {
    fn.mockImplementationOnce(() => Promise.resolve(extended));
  }
  return fn;
}

function makeController(opts: {
  searchRemote?: ReturnType<typeof vi.fn>;
  debounceMs?: number;
  extendedThreshold?: number;
  onChange?: ReturnType<typeof vi.fn>;
}) {
  const onChange = opts.onChange ?? vi.fn();
  const fetchOwned = vi.fn().mockResolvedValue([]);
  const searchRemote = opts.searchRemote ?? vi.fn().mockResolvedValue(makeResult([]));
  const ctrl = new ComboSearchController({
    fetchOwned,
    searchRemote,
    debounceMs: opts.debounceMs ?? 0, // use 0 for tests so we don't need fake timers
    extendedThreshold: opts.extendedThreshold ?? 10,
    onChange,
  });
  return { ctrl, onChange, fetchOwned, searchRemote };
}

// ── Tests ─────────────────────────────────────────────────────────────────────

describe('ComboSearchController', () => {

  describe('open()', () => {
    it('fetches owned domains and resets state to idle', async () => {
      const { ctrl, fetchOwned, onChange } = makeController({});
      fetchOwned.mockResolvedValueOnce([{ host: 'a.com', source: 'moss', assigned_to: null }]);
      await ctrl.open();
      expect(ctrl.state.kind).toBe('idle');
      expect(ctrl.ownedCache).toHaveLength(1);
      expect(onChange).toHaveBeenCalled();
    });

    it('sets ownedCache to [] when fetchOwned throws', async () => {
      const { ctrl, fetchOwned } = makeController({});
      fetchOwned.mockRejectedValueOnce(new Error('network'));
      await ctrl.open();
      expect(ctrl.ownedCache).toEqual([]);
    });
  });

  describe('idle → popular-inflight → done (no extended)', () => {
    it('setQuery with sufficient length goes popular-inflight then done', async () => {
      const searchRemote = makeRemote(makeResult([{ domain: 'acme.com' }]));
      const { ctrl } = makeController({ searchRemote });

      ctrl.setQuery('ac');
      expect(ctrl.state.kind).toBe('popular-inflight');

      // Wait for the debounced search (debounceMs=0) to complete
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      expect(ctrl.state.kind === 'done' && ctrl.state.results).toHaveLength(1);
      expect(ctrl.state.kind === 'done' && ctrl.state.results[0].domain).toBe('acme.com');
    });

    it('state.query tracks the query', async () => {
      const searchRemote = makeRemote(makeResult([]));
      const { ctrl } = makeController({ searchRemote });
      ctrl.setQuery('hello');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      expect(ctrl.state.kind === 'done' && ctrl.state.query).toBe('hello');
    });
  });

  describe('idle → popular-inflight → extended-inflight → done (two-phase)', () => {
    it('fires extended when hasMore=true and availableCount < threshold, and adds its rows below the shown ones', async () => {
      const popular: SearchRemoteResult = {
        results: [{ domain: 'acme.com', available: true, price: 10, currency: 'USD', isLookup: true }],
        hasMore: true,
        availableCount: 1,
      };
      const extended: SearchRemoteResult = {
        results: [{ domain: 'acme.online', available: true, price: 8, currency: 'USD', isLookup: true }],
        hasMore: false,
        availableCount: 1,
      };
      const searchRemote = makeRemote(popular, extended);
      const { ctrl } = makeController({ searchRemote, extendedThreshold: 10 });

      ctrl.setQuery('acme');
      // After popular resolves → extended-inflight
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      // After extended resolves → done
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      if (ctrl.state.kind === 'done') {
        // acme.com was on screen while the extended search ran, so it keeps its row even though
        // acme.online is cheaper: a re-sort would put a different domain under the pointer.
        expect(ctrl.state.results.map(r => r.domain)).toEqual(['acme.com', 'acme.online']);
      }
      expect(searchRemote).toHaveBeenCalledTimes(2);
      expect(searchRemote).toHaveBeenNthCalledWith(1, 'acme', 'popular');
      expect(searchRemote).toHaveBeenNthCalledWith(2, 'acme', 'extended');
    });

    it('extended NOT triggered when availableCount >= threshold', async () => {
      const popular: SearchRemoteResult = {
        results: Array.from({ length: 10 }, (_, i) => ({
          domain: `acme${i}.com`,
          available: true,
          price: 10 + i,
          currency: 'USD',
          isLookup: true,
        })),
        hasMore: true,
        availableCount: 10,
      };
      const searchRemote = makeRemote(popular);
      const { ctrl } = makeController({ searchRemote, extendedThreshold: 10 });

      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      expect(searchRemote).toHaveBeenCalledTimes(1);
    });

    it('extended NOT triggered when hasMore=false regardless of availableCount', async () => {
      const popular: SearchRemoteResult = {
        results: [],
        hasMore: false,
        availableCount: 0,
      };
      const searchRemote = makeRemote(popular);
      const { ctrl } = makeController({ searchRemote });

      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      expect(searchRemote).toHaveBeenCalledTimes(1);
    });
  });

  describe('race-gate: stale popular response dropped', () => {
    it('stale popular response for old query is ignored', async () => {
      let resolveFirst!: (v: SearchRemoteResult) => void;
      const firstPromise = new Promise<SearchRemoteResult>(r => { resolveFirst = r; });
      const secondResult = makeResult([{ domain: 'bcde.com' }]);
      const searchRemote = vi.fn()
        .mockReturnValueOnce(firstPromise)
        .mockReturnValueOnce(Promise.resolve(secondResult));

      const { ctrl } = makeController({ searchRemote, debounceMs: 0 });

      // First query 'acme' kicks off
      ctrl.setQuery('acme');
      await Promise.resolve();

      // Second query 'bcde' before first resolves
      ctrl.setQuery('bcde');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      // bcde completes
      expect(ctrl.state.kind).toBe('done');
      if (ctrl.state.kind === 'done') {
        expect(ctrl.state.query).toBe('bcde');
      }

      // Now resolve the stale acme response — should not overwrite bcde
      resolveFirst(makeResult([{ domain: 'acme.com' }]));
      await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      if (ctrl.state.kind === 'done') {
        expect(ctrl.state.query).toBe('bcde');
        expect(ctrl.state.results.map(r => r.domain)).not.toContain('acme.com');
      }
    });
  });

  describe('race-gate: stale extended response dropped', () => {
    it('stale extended response for old query is ignored', async () => {
      let resolveExtended!: (v: SearchRemoteResult) => void;
      const extendedPromise = new Promise<SearchRemoteResult>(r => { resolveExtended = r; });
      const popularForAcme: SearchRemoteResult = {
        results: [{ domain: 'acme.com', available: true, price: 10, currency: 'USD', isLookup: true }],
        hasMore: true,
        availableCount: 1,
      };
      const popularForBcde = makeResult([{ domain: 'bcde.com' }]);

      const searchRemote = vi.fn()
        .mockResolvedValueOnce(popularForAcme) // popular for 'acme'
        .mockReturnValueOnce(extendedPromise)  // extended for 'acme' (pending)
        .mockResolvedValueOnce(popularForBcde); // popular for 'bcde'

      const { ctrl } = makeController({ searchRemote, debounceMs: 0 });

      // Search 'acme'
      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      // Popular done, extended in-flight
      expect(ctrl.state.kind).toBe('extended-inflight');

      // Now change query to 'bcde' BEFORE extended resolves
      ctrl.setQuery('bcde');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      // bcde popular done
      expect(ctrl.state.kind).toBe('done');
      if (ctrl.state.kind === 'done') {
        expect(ctrl.state.query).toBe('bcde');
      }

      // Resolve stale extended — should not contaminate bcde results
      resolveExtended(makeResult([{ domain: 'acme.online' }]));
      await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      if (ctrl.state.kind === 'done') {
        expect(ctrl.state.query).toBe('bcde');
        expect(ctrl.state.results.map(r => r.domain)).not.toContain('acme.online');
      }
    });
  });

  describe('error state', () => {
    it('sets error when remote returns { error }', async () => {
      const errorResult: SearchRemoteError = { error: 'Search failed' };
      const searchRemote = vi.fn().mockResolvedValue(errorResult);
      const { ctrl } = makeController({ searchRemote });

      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('error');
      if (ctrl.state.kind === 'error') {
        expect(ctrl.state.message).toBe('Search failed');
        expect(ctrl.state.query).toBe('acme');
      }
    });

    it('sets error when remote throws', async () => {
      const searchRemote = vi.fn().mockRejectedValue(new Error('network'));
      const { ctrl } = makeController({ searchRemote });

      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('error');
      if (ctrl.state.kind === 'error') {
        expect(ctrl.state.message).toBe('Search failed');
      }
    });
  });

  describe('close()', () => {
    it('resets to idle and cancels pending debounce', async () => {
      const onChange = vi.fn();
      // debounceMs=100 so we can verify it's cancelled
      const searchRemote = vi.fn().mockResolvedValue(makeResult([]));
      const ctrl = new ComboSearchController({
        fetchOwned: vi.fn().mockResolvedValue([]),
        searchRemote,
        debounceMs: 100,
        onChange,
      });

      ctrl.setQuery('acme');
      // close before debounce fires
      ctrl.close();

      // Wait longer than debounce
      await new Promise(r => setTimeout(r, 200));

      expect(ctrl.state.kind).toBe('idle');
      // searchRemote should NOT have been called since close cancelled the debounce
      expect(searchRemote).not.toHaveBeenCalled();
    });

    it('resets state to idle immediately', () => {
      const { ctrl } = makeController({});
      ctrl.setQuery('acme');
      expect(ctrl.state.kind).toBe('popular-inflight');
      ctrl.close();
      expect(ctrl.state.kind).toBe('idle');
    });
  });

  describe('retry()', () => {
    it('re-fires the current query without re-debouncing', async () => {
      const searchRemote = vi.fn()
        .mockRejectedValueOnce(new Error('network'))  // first attempt fails
        .mockResolvedValueOnce(makeResult([{ domain: 'acme.com' }])); // retry succeeds

      const { ctrl } = makeController({ searchRemote });

      ctrl.setQuery('acme');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      expect(ctrl.state.kind).toBe('error');

      ctrl.retry();
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      expect(ctrl.state.kind).toBe('done');
      expect(searchRemote).toHaveBeenCalledTimes(2);
      expect(searchRemote).toHaveBeenLastCalledWith('acme', 'popular');
    });

    it('retry when query is too short is a no-op', () => {
      const { ctrl, searchRemote } = makeController({});
      ctrl.setQuery(''); // empty → below minQueryLength=1 → idle
      ctrl.retry();
      expect(searchRemote).not.toHaveBeenCalled();
    });
  });

  describe('getFilteredOwned()', () => {
    it('returns all owned when query is empty', async () => {
      const { ctrl, fetchOwned } = makeController({});
      fetchOwned.mockResolvedValueOnce([
        { host: 'a.com', source: 'moss', assigned_to: null },
        { host: 'b.com', source: 'moss', assigned_to: null },
      ]);
      await ctrl.open();
      expect(ctrl.getFilteredOwned()).toHaveLength(2);
    });

    it('filters case-insensitively by current query', async () => {
      const { ctrl, fetchOwned, searchRemote } = makeController({});
      fetchOwned.mockResolvedValueOnce([
        { host: 'mysite.com', source: 'moss', assigned_to: null },
        { host: 'another.com', source: 'moss', assigned_to: null },
      ]);
      searchRemote.mockResolvedValue(makeResult([]));
      await ctrl.open();
      ctrl.setQuery('MY');
      const filtered = ctrl.getFilteredOwned();
      expect(filtered).toHaveLength(1);
      expect(filtered[0].host).toBe('mysite.com');
    });
  });

  describe('setQuery() short queries', () => {
    it('resets to idle when query is below minQueryLength', () => {
      const { ctrl } = makeController({});
      ctrl.setQuery(''); // empty → below minQueryLength=1
      expect(ctrl.state.kind).toBe('idle');
    });

    it('clears error state when typing new query (even a short one)', () => {
      // Put controller in error state by simulating setQuery then error
      const searchRemote = vi.fn().mockRejectedValue(new Error('net'));
      const { ctrl } = makeController({ searchRemote });
      ctrl.setQuery('acme');
      // Set state manually for test clarity
      (ctrl as any)._state = { kind: 'error', query: 'acme', message: 'Search failed' };
      ctrl.setQuery('other');
      expect(ctrl.state.kind).toBe('popular-inflight'); // cleared error, now in-flight
    });

    it('triggers popular search at 1 char (minQueryLength=1)', async () => {
      const searchRemote = vi.fn().mockResolvedValue(makeResult([{ domain: 'a.com' }]));
      const { ctrl } = makeController({ searchRemote });
      await ctrl.open();
      ctrl.setQuery('a');
      await vi.waitFor(() => expect(ctrl.state.kind).toBe('done'));
      expect(searchRemote).toHaveBeenCalled();
    });
  });

  describe('onChange is called on every state transition', () => {
    it('calls onChange when state transitions occur', async () => {
      const onChange = vi.fn();
      const searchRemote = vi.fn().mockResolvedValue(makeResult([{ domain: 'x.com' }]));
      const ctrl = new ComboSearchController({
        fetchOwned: vi.fn().mockResolvedValue([]),
        searchRemote,
        debounceMs: 0,
        onChange,
      });

      ctrl.setQuery('xx');
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

      // At least: idle→popular-inflight (on setQuery), then done
      expect(onChange.mock.calls.length).toBeGreaterThanOrEqual(2);
    });
  });

  describe('sortResults()', () => {
    it('sorts available by price ascending, taken after available', () => {
      const { ctrl } = makeController({});
      const results: SearchResultDomain[] = [
        { domain: 'c.com', available: true, price: 20, currency: 'USD', isLookup: true },
        { domain: 'b.com', available: false, price: null, currency: null, isLookup: true },
        { domain: 'a.com', available: true, price: 10, currency: 'USD', isLookup: true },
      ];
      ctrl.sortResults(results);
      expect(results.map(r => r.domain)).toEqual(['a.com', 'c.com', 'b.com']);
    });

    it('sorts null price last among available', () => {
      const { ctrl } = makeController({});
      const results: SearchResultDomain[] = [
        { domain: 'a.com', available: true, price: null, currency: null, isLookup: true },
        { domain: 'b.com', available: true, price: 5, currency: 'USD', isLookup: true },
      ];
      ctrl.sortResults(results);
      expect(results[0].domain).toBe('b.com');
      expect(results[1].domain).toBe('a.com');
    });
  });

  it('within AVAILABLE, lookup items sort before creative suggestions even if pricier', async () => {
    const searchRemote = vi.fn().mockResolvedValueOnce({
      results: [
        // Creative cheap suggestion
        { domain: 'gotest123.com', available: true, price: 5.99, currency: 'USD', isLookup: false },
        // Exact TLD, more expensive
        { domain: 'test123.io',    available: true, price: 51.99, currency: 'USD', isLookup: true },
        // Creative, cheap
        { domain: 'hitest123.net', available: true, price: 8.99, currency: 'USD', isLookup: false },
        // Exact TLD, medium price
        { domain: 'test123.com',   available: true, price: 14.99, currency: 'USD', isLookup: true },
      ],
      hasMore: false,
      availableCount: 4,
    });
    const { ctrl } = makeController({ searchRemote, extendedThreshold: 100 });
    await ctrl.open();
    ctrl.setQuery('test123');
    await vi.waitFor(() => expect(ctrl.state.kind).toBe('done'));
    const state = ctrl.state as { kind: 'done'; results: SearchResultDomain[] };
    // Expect: test123.com (lookup, $14.99), test123.io (lookup, $51.99),
    //         gotest123.com (suggestion, $5.99), hitest123.net (suggestion, $8.99)
    expect(state.results.map(r => r.domain)).toEqual([
      'test123.com',
      'test123.io',
      'gotest123.com',
      'hitest123.net',
    ]);
  });

  it('propagates exactMatch from the remote adapter into done state', async () => {
    const searchRemote = vi.fn().mockResolvedValueOnce({
      results: [
        { domain: 'test999999.io',     available: false, price: null, currency: null, isLookup: true },
        { domain: 'test999999io.com',  available: true,  price: 15.99, currency: 'USD', isLookup: true },
      ],
      hasMore: false,
      availableCount: 1,
      exactMatch: { domain: 'test999999.io', available: false, price: null, currency: null, isLookup: true },
    });
    // extendedThreshold: 100 forces single-phase execution: even if hasMore were
    // true, availableCount (1) < 100 would still trigger extended. We keep
    // hasMore: false so this test focuses purely on exactMatch propagation in
    // the popular phase, and extendedThreshold: 100 makes the single-phase
    // intent explicit — not relying on hasMore: false as an accidental guard.
    const { ctrl } = makeController({ searchRemote, extendedThreshold: 100 });
    await ctrl.open();
    ctrl.setQuery('test999999.io');
    await vi.waitFor(() => expect(ctrl.state.kind).toBe('done'));
    const state = ctrl.state as { kind: 'done'; exactMatch?: SearchResultDomain | null };
    expect(state.exactMatch?.domain).toBe('test999999.io');
  });

  it('includes creative available suggestions when all popular TLDs are taken', async () => {
    const searchRemote = vi.fn().mockResolvedValueOnce({
      results: [
        { domain: 'test123.com', available: false, price: null, currency: null, isLookup: true },
        { domain: 'test123.net', available: false, price: null, currency: null, isLookup: true },
        { domain: 'test123.org', available: false, price: null, currency: null, isLookup: true },
        { domain: 'test123.io',  available: false, price: null, currency: null, isLookup: true },
        { domain: 'test123hub.com', available: true,  price: 15.99, currency: 'USD', isLookup: false },
        { domain: 'gettest123.io',  available: true,  price: 51.99, currency: 'USD', isLookup: false },
      ],
      hasMore: false,
      availableCount: 2,
    });
    // extendedThreshold: 100 makes the single-phase intent explicit — this test
    // verifies that creative suggestions (prefix/suffix variants) appear in the
    // popular results when all common TLDs are taken. Extended phase is not
    // relevant to this invariant.
    const { ctrl } = makeController({ searchRemote, extendedThreshold: 100 });
    await ctrl.open();
    ctrl.setQuery('test123');
    await vi.waitFor(() => expect(ctrl.state.kind).toBe('done'));
    const state = ctrl.state as { kind: 'done'; results: SearchResultDomain[] };
    const available = state.results.filter(r => r.available);
    expect(available.length).toBeGreaterThanOrEqual(2);
    expect(available.some(r => r.domain === 'test123hub.com')).toBe(true);
  });

  it('popular exactMatch takes precedence over extended exactMatch', async () => {
    const searchRemote = vi.fn()
      .mockResolvedValueOnce({
        results: [{ domain: 'example.io', available: false, price: null, currency: null, isLookup: true }],
        hasMore: true,
        availableCount: 0,
        exactMatch: { domain: 'example.io', available: false, price: null, currency: null, isLookup: true },
      })
      .mockResolvedValueOnce({
        results: [{ domain: 'example.xyz', available: true, price: 9.99, currency: 'USD', isLookup: true }],
        hasMore: false,
        availableCount: 1,
        // Extended returns a DIFFERENT exactMatch; popular's should win.
        exactMatch: { domain: 'example.xyz', available: true, price: 9.99, currency: 'USD', isLookup: true },
      });
    const { ctrl } = makeController({ searchRemote, extendedThreshold: 10 });
    await ctrl.open();
    ctrl.setQuery('example.io');
    await vi.waitFor(() => expect(ctrl.state.kind).toBe('done'));
    const state = ctrl.state as { kind: 'done'; exactMatch?: SearchResultDomain | null };
    expect(state.exactMatch?.domain).toBe('example.io'); // popular's, not extended's
  });
});

// ── validateDomainInput ────────────────────────────────────────────────────────

describe('validateDomainInput', () => {
  it('accepts a simple valid domain', () => {
    expect(validateDomainInput('example.com')).toEqual({ ok: true });
  });

  it('accepts a single label without a dot', () => {
    expect(validateDomainInput('example')).toEqual({ ok: true });
  });

  it('rejects empty input with a "keep typing" hint', () => {
    expect(validateDomainInput('')).toEqual({ ok: false, hint: 'Keep typing…' });
    expect(validateDomainInput('   ')).toEqual({ ok: false, hint: 'Keep typing…' });
  });

  it('rejects trailing hyphen', () => {
    expect(validateDomainInput('tide-')).toEqual({ ok: false, hint: 'Trailing hyphen not allowed' });
    expect(validateDomainInput('foo-.com')).toEqual({ ok: false, hint: 'Trailing hyphen not allowed' });
  });

  it('rejects leading hyphen', () => {
    expect(validateDomainInput('-tide')).toEqual({ ok: false, hint: 'Leading hyphen not allowed' });
    expect(validateDomainInput('foo.-bar')).toEqual({ ok: false, hint: 'Leading hyphen not allowed' });
  });

  it('rejects labels longer than 63 chars', () => {
    const long = 'a'.repeat(64);
    const r = validateDomainInput(long);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.hint).toContain('63-character');
  });

  it('rejects characters outside [a-z0-9.-]', () => {
    expect(validateDomainInput('foo!bar.com').ok).toBe(false);
    expect(validateDomainInput('foo_bar.com').ok).toBe(false);
  });
});

// ── Controller: hint state ────────────────────────────────────────────────────

describe('ComboSearchController — hint state', () => {
  it('transitions to hint state for trailing hyphen, does NOT call remote', async () => {
    const searchRemote = vi.fn().mockResolvedValue(makeResult([]));
    const { ctrl } = makeController({ searchRemote });

    ctrl.setQuery('tide-');
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    expect(ctrl.state.kind).toBe('hint');
    if (ctrl.state.kind === 'hint') {
      expect(ctrl.state.hint).toBe('Trailing hyphen not allowed');
      expect(ctrl.state.query).toBe('tide-');
    }
    expect(searchRemote).toHaveBeenCalledTimes(0);
  });

  it('transitions out of hint on next valid input', async () => {
    const searchRemote = vi.fn().mockResolvedValue(makeResult([{ domain: 'foo.com' }]));
    const { ctrl } = makeController({ searchRemote });

    ctrl.setQuery('foo-');
    await Promise.resolve(); await Promise.resolve();
    expect(ctrl.state.kind).toBe('hint');

    ctrl.setQuery('foo');
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
    expect(ctrl.state.kind).toBe('done');
    expect(searchRemote).toHaveBeenCalledTimes(1);
  });
});
