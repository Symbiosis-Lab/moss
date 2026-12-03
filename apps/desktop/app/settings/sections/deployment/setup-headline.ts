/**
 * Pure headline derivation for the deployment-setup panel.
 *
 * Rust ships the snapshot; this function turns it into a one-line title for
 * the panel header. No DOM, no async, no dependencies — directly testable
 * with synthetic snapshots.
 *
 * Cases (in priority order):
 *   1. canonical reachable Ok + all others reachable Ok → "{canonical} is live" (success)
 *   2. canonical reachable Ok + some other reachable Failed → "...still setting up" (warn)
 *   3. canonical reachable Ok + some other Checking/Warn → "...finishing {other}" (info)
 *   4. network_error_streak ≥ 3 → "No internet connection" (warn)
 *   5. canonical reachable Failed → "Cannot reach {canonical}" (error)
 *   6. any probe Warn AND elapsed > 1800s → "Taking longer than usual" (warn)
 *   7. elapsed < 300s → "Setting up {canonical}" (info)
 *   8. elapsed < 1800s → "Setting up {canonical} · usually ready in a few minutes" (info)
 *   9. else → "Still setting up {canonical}" (info)
 */

import type { SetupSnapshot, ProbeKind, ProbeState, Hostname } from '../../../bindings';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

export type HeadlineSeverity = 'info' | 'warn' | 'error' | 'success';

export interface Headline {
  text: string;
  severity: HeadlineSeverity;
}

const NETWORK_ERROR_STREAK_THRESHOLD = 3;
const WARN_HEADLINE_AFTER_SECS = 1800; // 30 min
const SETTING_UP_FAST_BEFORE_SECS = 300; // 5 min
const SETTING_UP_MED_BEFORE_SECS = 1800; // 30 min

/**
 * Find the canonical hostname. Throws if invariant violated. The Rust side
 * enforces this at session creation; we re-check here defensively.
 */
function findCanonical(snapshot: SetupSnapshot): Hostname {
  const canonicals = snapshot.hostname.filter((h) => h.is_canonical);
  if (canonicals.length !== 1) {
    throw new Error(`expected 1 canonical hostname, got ${canonicals.length}`);
  }
  return canonicals[0]!;
}

function probeStateFor(
  snapshot: SetupSnapshot,
  kind: ProbeKind,
  host: string | null,
): ProbeState | null {
  const probe = snapshot.probe.find(
    (p) => p.kind === kind && (p.host ?? null) === host,
  );
  return probe?.state ?? null;
}

/**
 * Compute the headline for a snapshot.
 */
export function headline(snapshot: SetupSnapshot, nowSecs: number): Headline {
  // Edge case: snapshot was sent but is empty (sentinel cleared snapshot
  // emitted by dismiss). Treat as no setup.
  if (snapshot.hostname.length === 0 || snapshot.probe.length === 0) {
    return { text: '', severity: 'info' };
  }

  const canonical = findCanonical(snapshot);
  const others = snapshot.hostname.filter((h) => !h.is_canonical);
  const elapsed = nowSecs - snapshot.started_at;

  const canonicalReachable = probeStateFor(snapshot, 'reachable', canonical.host);

  // Case 4: aggregate offline detection wins over per-probe interpretation.
  const streak = snapshot.network_error_streak ?? 0;
  if (streak >= NETWORK_ERROR_STREAK_THRESHOLD) {
    return { text: t('deployment.setup.headline.no_internet'), severity: 'warn' };
  }

  // Cases 1-3: canonical is reachable.
  if (canonicalReachable === 'ok') {
    const otherStates = others.map((h) =>
      probeStateFor(snapshot, 'reachable', h.host),
    );
    const allOthersOk = otherStates.every((s) => s === 'ok');
    if (allOthersOk) {
      return { text: t('deployment.setup.headline.live', { host: canonical.host }), severity: 'success' };
    }
    const stuckOthers = others.filter((h) => {
      const s = probeStateFor(snapshot, 'reachable', h.host);
      return s === 'failed';
    });
    if (stuckOthers.length > 0) {
      const stuckList = stuckOthers.map((h) => h.host).join(', ');
      return {
        text: t('deployment.setup.headline.live_others_stuck', { host: canonical.host, list: stuckList }),
        severity: 'warn',
      };
    }
    const finishingOthers = others.filter((h) => {
      const s = probeStateFor(snapshot, 'reachable', h.host);
      return s === 'checking' || s === 'warn';
    });
    const finishingList = finishingOthers.map((h) => h.host).join(', ');
    return {
      text: t('deployment.setup.headline.live_finishing', { host: canonical.host, list: finishingList }),
      severity: 'info',
    };
  }

  // Case 5: canonical reachable Failed.
  if (canonicalReachable === 'failed') {
    return { text: t('deployment.setup.headline.cannot_reach', { host: canonical.host }), severity: 'error' };
  }

  // Case 6: any Warn after 30 min — broader yellow signal.
  const anyWarn = snapshot.probe.some((p) => p.state === 'warn');
  if (anyWarn && elapsed > WARN_HEADLINE_AFTER_SECS) {
    return { text: t('deployment.setup.headline.taking_longer'), severity: 'warn' };
  }

  // Cases 7-9: progressive copy based on elapsed.
  if (elapsed < SETTING_UP_FAST_BEFORE_SECS) {
    return { text: t('deployment.setup.headline.setting_up', { host: canonical.host }), severity: 'info' };
  }
  if (elapsed < SETTING_UP_MED_BEFORE_SECS) {
    return {
      text: t('deployment.setup.headline.setting_up_eta', { host: canonical.host }),
      severity: 'info',
    };
  }
  return { text: t('deployment.setup.headline.still_setting_up', { host: canonical.host }), severity: 'info' };
}
