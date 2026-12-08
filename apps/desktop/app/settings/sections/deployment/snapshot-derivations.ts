/**
 * Pure derivations over `SetupSnapshot` shared by every UI surface that
 * reflects deployment-setup state.
 *
 * Single source of truth: any consumer that classifies a snapshot as
 * "active session", "live", "failed", or "settled" MUST use these helpers.
 * Re-implementing the predicates per consumer is what produced the original
 * "tab dot stuck red while panel says live" bug.
 *
 * The functions are pure — no DOM, no I/O, no time. They return booleans
 * over the snapshot shape and nothing else.
 */
import type { SetupSnapshot } from '../../../bindings';

/**
 * Whether the snapshot represents an active setup session.
 *
 * The Rust runtime emits an "empty sentinel" snapshot on dismiss (no
 * hostnames, no probes) — see `../../crates/moss-desktop/src/domain/setup.rs`'s
 * `cleared` snapshot. Treat that as "no setup", same as a null snapshot.
 *
 * Used by `setup-panel.ts::renderPanel` to skip rendering and by
 * `deployment-tab-dot.ts::deriveDotColor` to fall back to deploy/domain
 * config — both must agree on what "active" means.
 */
export function isActiveSetup(
  snapshot: SetupSnapshot | null,
): snapshot is SetupSnapshot {
  if (!snapshot) return false;
  return snapshot.hostname.length > 0 && snapshot.probe.length > 0;
}

/**
 * Whether the canonical hostname has a `reachable` probe in `ok` state.
 * "Live" here means the user-facing canonical URL successfully served
 * a request in the last probe round.
 *
 * Note: a non-canonical sibling probe failing (e.g. apex `cert=failed`
 * after `www` succeeded) does NOT make the site not-live. Callers that
 * want to surface those failures should compose `isCanonicalLive` with
 * `hasFailedProbe`.
 */
export function isCanonicalLive(snapshot: SetupSnapshot): boolean {
  const canonical = snapshot.hostname.find((h) => h.is_canonical);
  if (!canonical) return false;
  return snapshot.probe.some(
    (p) =>
      p.kind === 'reachable' && p.host === canonical.host && p.state === 'ok',
  );
}

/**
 * Whether any probe in the snapshot is in `failed` state.
 */
export function hasFailedProbe(snapshot: SetupSnapshot): boolean {
  return snapshot.probe.some((p) => p.state === 'failed');
}

/**
 * Whether every probe has reached a terminal state (ok or failed). Used to
 * decide whether to show a "Dismiss" affordance vs keep polling.
 */
export function isAllSettled(snapshot: SetupSnapshot): boolean {
  return snapshot.probe.every(
    (p) => p.state === 'ok' || p.state === 'failed',
  );
}
