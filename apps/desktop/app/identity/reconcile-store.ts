/**
 * Session-scoped cache for the most recent identity-reconcile outcome.
 *
 * Seeded by `commands.runProjectOpenHooks()` on project open; updated
 * by the Deployment tab's retry button. UI components read via
 * `get()` / `subscribe()` and honor `cooldownRemainingMs()` before
 * firing another reconcile.
 *
 * The cooldown is 60 seconds after any NetworkError outcome. There is
 * NO exponential backoff — a single cooldown prevents retry-mashing.
 * Successful outcomes (ServerLinked / ServerUnknown) reset it to 0.
 *
 * The `lastNetworkErrorAt` timestamp is persisted to localStorage so
 * the cooldown survives devtools reloads. This is dev-ergonomics, not
 * a real DOS defense — server-side rate limiting is a separate
 * concern. The current outcome itself is NOT persisted; it is
 * re-seeded by `runProjectOpenHooks` on every project open.
 *
 * Project-scoped by invalidation: call `reset()` on every project
 * switch BEFORE `runProjectOpenHooks` fires, so moss's single-instance
 * CLI cannot leak state across folders.
 */

import type { ReconcileOutcome } from '../bindings';

export const RECONCILE_COOLDOWN_MS = 60_000;
export const RECONCILE_COOLDOWN_STORAGE_KEY = 'moss.reconcile.lastNetworkErrorAt';

type Listener = (outcome: ReconcileOutcome | null) => void;

let currentOutcome: ReconcileOutcome | null = null;
const listeners = new Set<Listener>();

function readCooldownTimestamp(): number | null {
  try {
    const raw = localStorage.getItem(RECONCILE_COOLDOWN_STORAGE_KEY);
    if (!raw) return null;
    const n = Number(raw);
    return Number.isFinite(n) ? n : null;
  } catch {
    // localStorage unavailable (private mode, disabled); degrade gracefully.
    return null;
  }
}

function writeCooldownTimestamp(ts: number | null): void {
  try {
    if (ts === null) localStorage.removeItem(RECONCILE_COOLDOWN_STORAGE_KEY);
    else localStorage.setItem(RECONCILE_COOLDOWN_STORAGE_KEY, String(ts));
  } catch {
    // Silently ignore — cooldown is a UX hint, not a correctness guarantee.
  }
}

function notify() {
  for (const l of listeners) l(currentOutcome);
}

export const reconcileStore = {
  get(): ReconcileOutcome | null {
    return currentOutcome;
  },

  set(outcome: ReconcileOutcome): void {
    currentOutcome = outcome;
    if (outcome.state.kind === 'network_error') {
      writeCooldownTimestamp(Date.now());
    } else {
      // ServerLinked / ServerUnknown / NotAttempted → clear cooldown.
      writeCooldownTimestamp(null);
    }
    notify();
  },

  /**
   * Clear the store. Call at the start of every project switch BEFORE
   * `runProjectOpenHooks` fires, so the next outcome is project-scoped.
   */
  reset(): void {
    currentOutcome = null;
    writeCooldownTimestamp(null);
    notify();
  },

  /** Remaining ms until the retry button becomes clickable again. 0 when ready. */
  cooldownRemainingMs(): number {
    const ts = readCooldownTimestamp();
    if (ts === null) return 0;
    const elapsed = Date.now() - ts;
    const remaining = RECONCILE_COOLDOWN_MS - elapsed;
    return Math.max(0, remaining);
  },

  subscribe(listener: Listener): () => void {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },

  /** Test-only helper. Resets in-memory state AND listeners, but not localStorage. */
  _resetForTests(): void {
    currentOutcome = null;
    listeners.clear();
  },
};
