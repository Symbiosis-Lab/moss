/**
 * Deployment tab dot state: live derivation.
 *
 * The dot speaks the channel-lamp grammar (channel-badge.ts owns it): nothing configured →
 * no dot; not yet verified → hollow green ring; canonically live → filled
 * green dot; last probe failed → filled amber. It is a RESTING summary —
 * red and spinners belong to the setup rows, which narrate the probes as
 * they happen; the dot is what remains after that context is dismissed.
 *
 * The deployment tab indicator must agree with the deployment-setup panel.
 * Source of truth is the live `SetupSnapshot` emitted on
 * `deployment-setup-state`; we fall back to deploy/domain config only when
 * no setup session is active (dismissed or never run).
 *
 * Replaces the previous static-flag logic (`dns_configured`,
 * `dns_configured_at`, `dns_target` from `.moss/config.toml`) which never
 * flipped to live after probes succeeded mid-session, leaving a stale
 * failure dot while the panel showed "site is live".
 */
import { listen, type UnlistenFn } from '../../../platform/listen';
import { warn } from '@symbiosis-lab/moss-ui/ui/log';
import { commands } from '../../../bindings';
import type {
  DeploymentStatus,
  DomainDeploymentConfig,
  SetupSnapshot,
} from '../../../bindings';
import {
  hasFailedProbe,
  isActiveSetup,
  isCanonicalLive,
} from './snapshot-derivations';

const EVENT_NAME = 'deployment-setup-state';

export type DotState = 'current' | 'pending' | 'attention' | 'none';

/**
 * Inputs for the pure derivation. Any of these may be null/undefined; we
 * derive a sensible state regardless.
 */
interface DotInputs {
  /** Latest `SetupSnapshot` from `deployment-setup-state`, or null if no
   *  active setup session (dismissed or never started). */
  snapshot: SetupSnapshot | null;
  /** Last-known domain config from `getDomainStatus`. Used as fallback when
   *  the snapshot is absent. */
  domainConfig: DomainDeploymentConfig | null;
  /** Last-known deployment status from `getDeploymentStatus`. Used as
   *  fallback when neither snapshot nor domain is informative. */
  deployment: DeploymentStatus | null;
}

/**
 * Pure derivation: snapshot+config → dot state.
 *
 * Priority (top match wins):
 *  1. Active setup snapshot — live probe state. Order matters here:
 *     - canonical reachable=ok → current (a non-canonical sibling probe
 *       failing, e.g. apex cert=failed after www succeeded, does NOT
 *       downgrade this; the user-facing canonical is what's "live")
 *     - else any probe failed → attention
 *     - else (still checking/warn) → pending — "we do not yet know" renders
 *       as the ring, never as a false all-clear
 *  2. No active setup, deployment recorded → current (live and verified-then-dismissed, or moss-hosted with no setup probes).
 *  3. Custom domain set but no deployment yet → pending (configured but
 *     not verified).
 *  4. Nothing configured → none: nothing to say, no mark saying it.
 */
export function deriveDotState(inputs: DotInputs): DotState {
  if (isActiveSetup(inputs.snapshot)) {
    if (isCanonicalLive(inputs.snapshot)) return 'current';
    if (hasFailedProbe(inputs.snapshot)) return 'attention';
    return 'pending';
  }

  const hasDeployment = inputs.deployment?.has_deployment ?? false;
  const hasDomain = !!inputs.domainConfig?.domain;

  if (hasDeployment) return 'current';
  if (hasDomain) return 'pending';
  return 'none';
}

/**
 * Subscribes to `deployment-setup-state` and re-derives the dot state on
 * every snapshot. Also captures one-shot deploy/domain config for the
 * fallback path. Caller wires this to `SettingsTabs.updateDot`.
 *
 * Caller MUST call `stop()` on app teardown / before re-creating; this
 * unsubscribes the Tauri listener and short-circuits any pending fetches
 * still in flight from `start()`.
 */
export class DeploymentTabDot {
  private unlisten: UnlistenFn | null = null;
  private snapshot: SetupSnapshot | null = null;
  private domainConfig: DomainDeploymentConfig | null = null;
  private deployment: DeploymentStatus | null = null;
  private stopped = false;
  private lastState: DotState | null = null;

  constructor(
    private projectPath: string,
    private setState: (state: DotState) => void,
  ) {}

  /**
   * Subscribe to the event BEFORE fetching the initial snapshot/config so we
   * cannot miss a tick that lands between subscribe and fetch.
   */
  async start(): Promise<void> {
    if (this.stopped) return;

    const unlisten = await listen<SetupSnapshot>(EVENT_NAME, (event) => {
      if (this.stopped) return;
      this.snapshot = event.payload;
      this.applyState();
    });
    if (this.stopped) {
      // stop() ran during the listen() await. unlisten was unassignable at
      // that point, so stop() couldn't unsubscribe — do it here, ourselves,
      // before the listener leaks.
      unlisten();
      return;
    }
    this.unlisten = unlisten;

    const [snapshotResult, deployResult, domainResult] = await Promise.all([
      commands.deploymentSetupGetSnapshot().catch(() => null),
      this.projectPath
        ? commands.getDeploymentStatus(this.projectPath).catch(() => null)
        : Promise.resolve(null),
      commands.getDomainStatus().catch(() => null),
    ]);

    if (this.stopped) return;

    if (snapshotResult && snapshotResult.status === 'ok') {
      // Only adopt the synchronous fetch if no live event has arrived yet.
      // A concurrently-arriving emit is fresher than the sync read.
      if (!this.snapshot) {
        this.snapshot = snapshotResult.data;
      }
    }
    if (deployResult && deployResult.status === 'ok') {
      this.deployment = deployResult.data;
    }
    if (domainResult && domainResult.status === 'ok') {
      this.domainConfig = domainResult.data;
    }

    this.applyState();
  }

  /**
   * Tear down the listener. Idempotent — safe to call before start(),
   * during start(), or multiple times.
   */
  stop(): void {
    this.stopped = true;
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
  }

  private applyState(): void {
    if (this.stopped) return;
    const state = deriveDotState({
      snapshot: this.snapshot,
      domainConfig: this.domainConfig,
      deployment: this.deployment,
    });
    if (state === this.lastState) return;
    this.lastState = state;
    this.setState(state);
  }
}

/**
 * Friendly logger wrapper for `start()` failures. Splitting this out lets
 * call sites use `.catch(logStartFailure)` instead of inlining a swallow.
 */
export function logStartFailure(err: unknown): void {
  warn(
    `[deployment-tab-dot] start failed: ${err instanceof Error ? err.message : String(err)}`,
  );
}
