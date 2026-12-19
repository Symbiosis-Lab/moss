/**
 * Harness for the onion-name step's checking affordance (busy-affordance gate).
 *
 * Mounts the REAL `OnionPressPublishModal` with injected fake deps, so the row
 * the gate measures is the row `renderName()` actually builds — class names,
 * `data-state` values and dot markup included. A hand-written fixture would go
 * stale the moment any of those are renamed and the gate would keep passing
 * over markup the app no longer emits.
 *
 * The availability check is held open on purpose: `checking` is the state whose
 * whole job is to be visible, and it is the one state that does not persist.
 */
// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { OnionPressPublishModal } from '../../../../app/workflows/deploy/onionpress-publish-modal';
import type {
  OnionPressCommands,
  OnionNameCheck,
  Result,
} from '../../../../app/workflows/deploy/onionpress-commands';

const ok = <T>(data: T): Result<T> => ({ status: 'ok', data });

/** Settles the held availability check, driving the row to its verdict. */
let settleCheck: ((v: Result<OnionNameCheck>) => void) | null = null;

const tick = () => new Promise<void>((r) => setTimeout(r, 0));

const deps: OnionPressCommands = {
  // Slower than `onionpressDefaultName` ON PURPOSE, because that is the real
  // ordering: the default name is a local call, the probe is an HTTP /status
  // against OnionPress that may have to install and start the whole stack
  // first. So the name step FIRST paints with a name already in the box — the
  // one case where the availability check is kicked as the step renders, and
  // the case a fast-fake probe silently skips over.
  onionpressStatusProbe: async () => {
    await tick();
    await tick();
    return ok({ running: true, onion_address: null });
  },
  onionpressEnsureReady: async () => ok({ installed: true, running: true }),
  onionpressNameSuggest: async () => ok({ name: '' }),
  onionpressDefaultName: async () => ok({ name: 'my-blog' }),
  onionpressNameCheck: () =>
    new Promise<Result<OnionNameCheck>>((r) => {
      settleCheck = r;
    }),
  onionpressNameRegister: async (name: string) =>
    ok({ ok: true, name, address: `${name}.onion`, url: `http://${name}.onion/` }),
  onionpressOpenUrl: async () => ok({ opened_with: 'tor-browser' }),
  deploy: async () => ({ ok: true, url: null, message: null }),
};

let modal: OnionPressPublishModal | null = null;

declare global {
  interface Window {
    onionNameHarness: {
      /** Open the wizard; resolves once the name step is painted and checking. */
      openChecking(): Promise<void>;
      /** Settle the held check with a verdict, so the resting states can be read. */
      settle(available: boolean, reason?: string): Promise<void>;
      close(): void;
    };
  }
}

window.onionNameHarness = {
  async openChecking() {
    settleCheck = null;
    modal = new OnionPressPublishModal('/tmp/site', { deps, checkDebounceMs: 0 });
    modal.open();
    // Prefill (turn 1) then probe (turn 3) then the step paint; a few spare
    // turns so the gate never races the harness rather than the code.
    for (let i = 0; i < 6; i++) await tick();
  },
  async settle(available: boolean, reason = 'Already taken') {
    settleCheck?.(ok({ available, reason, suggestions: [], reachable: true }));
    await tick();
    await tick();
  },
  close() {
    modal?.destroy();
    modal = null;
  },
};
