/**
 * Whether a publish is running in this window, and whether the last one failed.
 *
 * The deploy handler reports every step through here, so Settings opened in
 * the middle of a publish reads "Publishing…" at once instead of waiting for
 * the next event. A failure stays until the next publish starts.
 */

import { eventBus, Events, type DeployProgressEvent } from '@symbiosis-lab/moss-ui/ui/context/event-bus';

export type PublishState = 'idle' | 'running' | 'failed';

let state: PublishState = 'idle';

/** A stop that names no outcome (the button returning to rest after a failure) keeps the failure. */
export function reportPublishProgress(event: DeployProgressEvent): void {
  if (event.isDeploying) state = 'running';
  else if (event.status === 'error') state = 'failed';
  else if (event.status === 'success' || state !== 'failed') state = 'idle';
  eventBus.emit<DeployProgressEvent>(Events.DEPLOY_PROGRESS, event);
}

/** A folder switch: the state belonged to the folder that was open. */
export function resetPublishProgress(): void {
  state = 'idle';
}

export function publishState(): PublishState {
  return state;
}
