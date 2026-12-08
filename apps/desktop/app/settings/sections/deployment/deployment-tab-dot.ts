/**
 * The deployment tab's mark, after the rail's (channel-badge.ts): live is a
 * check, a failed probe amber, and nothing configured or not yet verified has
 * no mark. Red and spinners belong to the setup rows, which narrate the probes
 * as they happen; this is what remains after that context is dismissed.
 *
 * It must agree with the deployment-setup panel, so its source is the live
 * `SetupSnapshot` emitted on `deployment-setup-state`; the deployment record
 * answers only when no setup session is active (dismissed or never run).
 */
import { listen, type UnlistenFn } from '../../../platform/listen';
import { warn } from '@symbiosis-lab/moss-ui/ui/log';
import { commands } from '../../../bindings';
import type {
  DeploymentStatus,
  SetupSnapshot,
} from '../../../bindings';
import {
  hasFailedProbe,
  isActiveSetup,
  isCanonicalLive,
} from './snapshot-derivations';

const EVENT_NAME = 'deployment-setup-state';

export type DotState = 'live' | 'attention' | 'none';

/**
 * Inputs for the pure derivation. Any of these may be null/undefined; we
 * derive a sensible state regardless.
 */
interface DotInputs {
  /** Latest `SetupSnapshot` from `deployment-setup-state`, or null if no
   *  active setup session (dismissed or never started). */
  snapshot: SetupSnapshot | null;
  /** Last-known deployment status from `getDeploymentStatus`. Used as
   *  fallback when the snapshot is absent. */
  deployment: DeploymentStatus | null;
}

/**
 * In an active setup the canonical host decides: a sibling's failure, say apex
 * cert after www succeeded, doesn't take the check away.
 */
export function deriveDotState(inputs: DotInputs): DotState {
  if (isActiveSetup(inputs.snapshot)) {
    if (isCanonicalLive(inputs.snapshot)) return 'live';
    return hasFailedProbe(inputs.snapshot) ? 'attention' : 'none';
  }
  return inputs.deployment?.has_deployment ? 'live' : 'none';
}

/**
 * Subscribes to `deployment-setup-state` and re-derives the dot state on
 * every snapshot. Also captures the one-shot deployment record for the
 * fallback path. Caller wires this to `SettingsTabs.updateDot`.
 *
 * Caller MUST call `stop()` on app teardown / before re-creating; this
 * unsubscribes the Tauri listener and short-circuits any pending fetches
 * still in flight from `start()`.
 */
export class DeploymentTabDot {
  private unlisten: UnlistenFn | null = null;
  private snapshot: SetupSnapshot | null = null;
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

    const [snapshotResult, deployResult] = await Promise.all([
      commands.deploymentSetupGetSnapshot().catch(() => null),
      this.projectPath
        ? commands.getDeploymentStatus(this.projectPath).catch(() => null)
        : Promise.resolve(null),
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
