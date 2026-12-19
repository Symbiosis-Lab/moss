/**
 * The "Send logs" disclosure link (shown on terminal setup failure: all
 * probes settled, canonical host not live) must trigger the SAME
 * consolidated send-logs flow the menu-bar "Send Logs" item uses —
 * `commands.sendLogs()` — not a `moss:request-send-logs` CustomEvent that
 * nothing in the app listens for (see ../../crates/moss-desktop/src/lib.rs's `send_logs`
 * command / `run_send_logs_flow`).
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import type { Hostname, Probe, SetupSnapshot } from '../../../../bindings';

// The global test-setup.ts stubs SetupPanel (mount/unmount no-ops) for every
// OTHER test file that mounts it incidentally (e.g. DeploymentSection).
// This file's whole purpose is to exercise the REAL class, so undo that stub.
vi.unmock('../setup-panel');

const { mockListen, mockGetSnapshot, mockSendLogs } = vi.hoisted(() => ({
  mockListen: vi.fn(),
  mockGetSnapshot: vi.fn(),
  mockSendLogs: vi.fn(),
}));

vi.mock('../../../../platform/listen', () => ({
  listen: (...a: unknown[]) => mockListen(...a),
}));

vi.mock('../../../../bindings', () => ({
  commands: {
    deploymentSetupGetSnapshot: (...a: unknown[]) => mockGetSnapshot(...a),
    sendLogs: (...a: unknown[]) => mockSendLogs(...a),
  },
}));

import { SetupPanel } from '../setup-panel';

function host(name: string, isCanonical = true): Hostname {
  return { host: name, kind: 'apex', is_canonical: isCanonical };
}

function probe(
  kind: Probe['kind'],
  hostName: string | null,
  state: Probe['state'],
): Probe {
  return { kind, host: hostName, state } as Probe;
}

/** Terminal-failure snapshot: all probes settled (failed), canonical not live. */
function terminalFailureSnapshot(): SetupSnapshot {
  return {
    is_purchased: false,
    started_at: 0,
    last_tick_at: 0,
    hostname: [host('example.com')],
    probe: [probe('reachable', 'example.com', 'failed')],
  } as SetupSnapshot;
}

describe('SetupPanel — send-logs disclosure link', () => {
  let panel: SetupPanel;
  let container: HTMLElement;

  beforeEach(async () => {
    vi.clearAllMocks();
    mockListen.mockResolvedValue(() => {});
    mockGetSnapshot.mockResolvedValue({
      status: 'ok',
      data: terminalFailureSnapshot(),
    });
    mockSendLogs.mockResolvedValue({ status: 'ok', data: 'Logs sent successfully' });

    container = document.createElement('div');
    document.body.appendChild(container);
    panel = new SetupPanel(container);
    await panel.mount();
  });

  afterEach(() => { panel.unmount(); container.remove(); });

  it('renders the send-logs link on terminal failure', () => {
    const link = container.querySelector('[data-setup-action="send-logs"]');
    expect(link).toBeTruthy();
  });

  it('invokes the consolidated commands.sendLogs() when clicked', async () => {
    const link = container.querySelector(
      '[data-setup-action="send-logs"]',
    ) as HTMLElement;

    link.click();
    await Promise.resolve();
    await Promise.resolve();

    expect(mockSendLogs).toHaveBeenCalledTimes(1);
  });

  it('does NOT dispatch the dead moss:request-send-logs event', () => {
    const link = container.querySelector(
      '[data-setup-action="send-logs"]',
    ) as HTMLElement;
    const listener = vi.fn();
    container.addEventListener('moss:request-send-logs', listener);

    link.click();

    expect(listener).not.toHaveBeenCalled();
  });
});
