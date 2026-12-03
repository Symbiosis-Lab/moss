import { describe, it, expect, beforeEach, vi } from 'vitest';
import {
  reconcileStore,
  RECONCILE_COOLDOWN_MS,
  RECONCILE_COOLDOWN_STORAGE_KEY,
} from '../reconcile-store';
import type { ReconcileOutcome } from '../../bindings';

const mk = (state: ReconcileOutcome['state']): ReconcileOutcome => ({
  identity: { pubkey: 'abc', email: null },
  state,
});

describe('reconcileStore', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-04-20T00:00:00Z'));
    localStorage.clear();
    reconcileStore._resetForTests();
  });

  it('returns null outcome until set', () => {
    expect(reconcileStore.get()).toBeNull();
    expect(reconcileStore.cooldownRemainingMs()).toBe(0);
  });

  it('stores outcome and timestamp on set', () => {
    const outcome = mk({ kind: 'server_linked' });
    reconcileStore.set(outcome);
    expect(reconcileStore.get()).toEqual(outcome);
  });

  it('reports cooldown > 0 after a NetworkError for 60s', () => {
    reconcileStore.set(mk({ kind: 'network_error', reason: 'timeout' }));
    expect(reconcileStore.cooldownRemainingMs()).toBe(RECONCILE_COOLDOWN_MS);

    vi.advanceTimersByTime(30_000);
    expect(reconcileStore.cooldownRemainingMs()).toBe(30_000);

    vi.advanceTimersByTime(30_001);
    expect(reconcileStore.cooldownRemainingMs()).toBe(0);
  });

  it('persists the cooldown timestamp to localStorage', () => {
    reconcileStore.set(mk({ kind: 'network_error', reason: 'x' }));
    const stored = localStorage.getItem(RECONCILE_COOLDOWN_STORAGE_KEY);
    expect(stored).toBe(String(Date.now()));
  });

  it('restores cooldown from localStorage across module reload', () => {
    // Simulate: previous session set a cooldown 10s ago, then devtools reloaded.
    localStorage.setItem(
      RECONCILE_COOLDOWN_STORAGE_KEY,
      String(Date.now() - 10_000),
    );
    reconcileStore._resetForTests(); // reset in-memory; keep localStorage.
    // Fresh store should still see a cooldown.
    expect(reconcileStore.cooldownRemainingMs()).toBe(RECONCILE_COOLDOWN_MS - 10_000);
  });

  it('reports cooldown = 0 after a ServerLinked or ServerUnknown outcome', () => {
    // Seed a prior error.
    reconcileStore.set(mk({ kind: 'network_error', reason: 'x' }));
    expect(reconcileStore.cooldownRemainingMs()).toBeGreaterThan(0);

    // A successful outcome clears the cooldown.
    reconcileStore.set(mk({ kind: 'server_linked' }));
    expect(reconcileStore.cooldownRemainingMs()).toBe(0);
    expect(localStorage.getItem(RECONCILE_COOLDOWN_STORAGE_KEY)).toBeNull();

    reconcileStore.set(mk({ kind: 'network_error', reason: 'y' }));
    reconcileStore.set(mk({ kind: 'server_unknown' }));
    expect(reconcileStore.cooldownRemainingMs()).toBe(0);
  });

  it('notifies subscribers on set', () => {
    const listener = vi.fn();
    const unsubscribe = reconcileStore.subscribe(listener);
    reconcileStore.set(mk({ kind: 'server_linked' }));
    expect(listener).toHaveBeenCalledTimes(1);
    unsubscribe();
    reconcileStore.set(mk({ kind: 'server_unknown' }));
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('reset() clears outcome, cooldown, and localStorage', () => {
    reconcileStore.set(mk({ kind: 'network_error', reason: 'x' }));
    expect(reconcileStore.get()).not.toBeNull();
    expect(localStorage.getItem(RECONCILE_COOLDOWN_STORAGE_KEY)).not.toBeNull();

    reconcileStore.reset();

    expect(reconcileStore.get()).toBeNull();
    expect(reconcileStore.cooldownRemainingMs()).toBe(0);
    expect(localStorage.getItem(RECONCILE_COOLDOWN_STORAGE_KEY)).toBeNull();
  });

  it('reset() notifies subscribers so UIs rerender empty', () => {
    reconcileStore.set(mk({ kind: 'server_linked' }));
    const listener = vi.fn();
    reconcileStore.subscribe(listener);
    reconcileStore.reset();
    expect(listener).toHaveBeenCalledWith(null);
  });
});
