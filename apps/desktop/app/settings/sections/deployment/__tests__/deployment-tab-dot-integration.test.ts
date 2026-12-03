/**
 * End-to-end wire test: a fresh `deployment-setup-state` event must drive
 * the live DOM `.moss-settings-tabs-dot` to the right color class.
 *
 * Catches the failure mode where `DeploymentTabDot` is constructed with the
 * wrong section id (e.g. typo or stale `'deploy'` literal) — the unit
 * tests can't catch that because they stub the callback with `vi.fn()`.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import type {
  Hostname,
  Probe,
  ProbeKind,
  ProbeState,
  SetupSnapshot,
} from '../../../../bindings';

const {
  mockListen,
  mockDeploymentSetupGetSnapshot,
  mockGetDeploymentStatus,
  mockGetDomainStatus,
} = vi.hoisted(() => ({
  mockListen: vi.fn(),
  mockDeploymentSetupGetSnapshot: vi.fn(),
  mockGetDeploymentStatus: vi.fn(),
  mockGetDomainStatus: vi.fn(),
}));

vi.mock('../../../../platform/listen', () => ({
  listen: (...a: unknown[]) => mockListen(...a),
}));
vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(),
  warn: vi.fn(), info: vi.fn(), error: vi.fn(), debug: vi.fn(),
}));
vi.mock('../../../../bindings', () => ({
  commands: {
    deploymentSetupGetSnapshot: (...a: unknown[]) =>
      mockDeploymentSetupGetSnapshot(...a),
    getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
    getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
  },
}));

import { DeploymentTabDot } from '../deployment-tab-dot';
import { SettingsTabs } from '../../../settings-tabs';

function host(name: string, isCanonical = false): Hostname {
  return { host: name, kind: 'apex', is_canonical: isCanonical };
}
function probe(kind: ProbeKind, hostName: string | null, state: ProbeState): Probe {
  return { kind, host: hostName, state } as Probe;
}
function snapshot(hosts: Hostname[], probes: Probe[]): SetupSnapshot {
  return {
    schema_version: 1,
    is_purchased: false,
    started_at: 0,
    last_tick_at: 0,
    hostname: hosts,
    probe: probes,
  } as SetupSnapshot;
}

describe('DeploymentTabDot → SettingsTabs DOM wire', () => {
  let eventHandler: ((e: { payload: SetupSnapshot }) => void) | null;
  let tabs: SettingsTabs;
  let container: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    eventHandler = null;
    mockListen.mockImplementation(
      async (_n: string, cb: (e: { payload: SetupSnapshot }) => void) => {
        eventHandler = cb;
        return () => {};
      },
    );
    mockDeploymentSetupGetSnapshot.mockResolvedValue({ status: 'ok', data: null });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: false, url: null, deployed_at: null, dns_target: null },
    });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: {
        domain: null,
        dns_configured_at: null,
        deploy_method: null,
        last_deployment_url: null,
        last_deployment_at: null,
        dns_target: null,
      },
    });

    container = document.createElement('div');
    document.body.appendChild(container);
    tabs = new SettingsTabs(() => {});
    tabs.render(container);
  });

  it('flips the rendered dot DOM to the filled-green lamp when canonical reachable', async () => {
    // Real wiring: same callback shape app.ts uses.
    const dot = new DeploymentTabDot('/tmp/site', (state) => {
      tabs.updateDot('deployment', state);
    });
    await dot.start();

    // Initial: no live setup, no deployment → no mark at all (hidden), and
    // no tooltip claiming a state that does not exist.
    const dotEl = container.querySelector(
      '#moss-settings-tab-deployment .moss-settings-tabs-dot',
    ) as HTMLElement;
    const item = container.querySelector('#moss-settings-tab-deployment')!;
    expect(dotEl.classList.contains('moss-settings-tabs-dot--none')).toBe(true);
    expect(item.getAttribute('data-tooltip')).toBeNull();

    eventHandler!({
      payload: snapshot(
        [host('www.x.org', true)],
        [probe('reachable', 'www.x.org', 'ok')],
      ),
    });

    expect(dotEl.classList.contains('moss-settings-tabs-dot--current')).toBe(true);
    expect(dotEl.classList.contains('moss-settings-tabs-dot--none')).toBe(false);
    // The state reaches words and a screen reader, not just a hue.
    expect(item.getAttribute('data-tooltip')).toContain('—');
    expect(dotEl.getAttribute('aria-label')).toBeTruthy();

    dot.stop();
    document.body.removeChild(container);
  });
});
