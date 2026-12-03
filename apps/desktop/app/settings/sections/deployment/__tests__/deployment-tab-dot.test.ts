/**
 * Tests for the deployment tab-dot derivation + controller.
 *
 * Covers the dot staying on the failure state after the host is live because
 * the previous logic read stale config flags instead of live probe state.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';
import type {
  DeploymentStatus,
  DomainDeploymentConfig,
  Hostname,
  Probe,
  ProbeKind,
  ProbeState,
  SetupSnapshot,
} from '../../../../bindings';

// ---------------------------------------------------------------------------
// Hoisted mock state (must come before vi.mock factories below)
// ---------------------------------------------------------------------------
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

vi.mock('../../../../bindings', () => ({
  commands: {
    deploymentSetupGetSnapshot: (...a: unknown[]) =>
      mockDeploymentSetupGetSnapshot(...a),
    getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
    getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
  },
}));

// Imports under test (after the mocks)
import { deriveDotState, DeploymentTabDot } from '../deployment-tab-dot';

// ---------------------------------------------------------------------------
// Snapshot helpers
// ---------------------------------------------------------------------------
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

const emptyDomain: DomainDeploymentConfig = {
  domain: null,
  dns_configured_at: null,
  deploy_method: null,
  last_deployment_url: null,
  last_deployment_at: null,
  dns_target: null,
};

const noDeployment: DeploymentStatus = {
  has_deployment: false,
  url: null,
  deployed_at: null,
  dns_target: null,
};

// ---------------------------------------------------------------------------
// Pure derivation
// ---------------------------------------------------------------------------
describe('deriveDotState', () => {
  // Site is live, all probes ok: the dot must be the filled green 'current'.
  it('returns current when canonical hostname has reachable=ok', () => {
    const snap = snapshot(
      [host('www.harbor.example', true), host('harbor.example')],
      [
        probe('host_status', null, 'ok'),
        probe('dns_public', 'www.harbor.example', 'ok'),
        probe('cert', 'www.harbor.example', 'ok'),
        probe('cert', 'harbor.example', 'ok'),
        probe('reachable', 'www.harbor.example', 'ok'),
        probe('reachable', 'harbor.example', 'ok'),
      ],
    );
    expect(
      deriveDotState({
        snapshot: snap,
        domainConfig: emptyDomain,
        deployment: noDeployment,
      }),
    ).toBe('current');
  });

  it('returns attention when any probe has failed (even with some oks)', () => {
    const snap = snapshot(
      [host('www.example.com', true)],
      [
        probe('host_status', null, 'ok'),
        probe('dns_public', 'www.example.com', 'failed'),
        probe('cert', 'www.example.com', 'checking'),
        probe('reachable', 'www.example.com', 'checking'),
      ],
    );
    expect(
      deriveDotState({
        snapshot: snap,
        domainConfig: emptyDomain,
        deployment: noDeployment,
      }),
    ).toBe('attention');
  });

  it('returns pending while still checking (no ok-canonical, no failures)', () => {
    const snap = snapshot(
      [host('www.example.com', true)],
      [
        probe('dns_public', 'www.example.com', 'checking'),
        probe('cert', 'www.example.com', 'checking'),
        probe('reachable', 'www.example.com', 'warn'),
      ],
    );
    expect(
      deriveDotState({
        snapshot: snap,
        domainConfig: emptyDomain,
        deployment: noDeployment,
      }),
    ).toBe('pending');
  });

  // Sentinel snapshot = panel dismissed or no setup ever started. The Rust
  // runtime emits one on dismiss; we must NOT treat it as an active session.
  it('treats an empty sentinel snapshot as "no active setup"', () => {
    const sentinel = snapshot([], []);
    expect(
      deriveDotState({
        snapshot: sentinel,
        domainConfig: { ...emptyDomain, domain: 'example.com' },
        deployment: { ...noDeployment, has_deployment: true, url: 'https://example.com' },
      }),
    ).toBe('current');
  });

  it('falls back to current when domain configured + deployment exists', () => {
    expect(
      deriveDotState({
        snapshot: null,
        domainConfig: { ...emptyDomain, domain: 'example.com' },
        deployment: { ...noDeployment, has_deployment: true, url: 'https://example.com' },
      }),
    ).toBe('current');
  });

  it('falls back to current for moss-hosted (no custom domain) with deployment', () => {
    expect(
      deriveDotState({
        snapshot: null,
        domainConfig: emptyDomain,
        deployment: { ...noDeployment, has_deployment: true, url: 'https://x.mosspub.com' },
      }),
    ).toBe('current');
  });

  it('falls back to pending when domain set but no deployment yet', () => {
    expect(
      deriveDotState({
        snapshot: null,
        domainConfig: { ...emptyDomain, domain: 'example.com' },
        deployment: noDeployment,
      }),
    ).toBe('pending');
  });

  it('falls back to none when nothing configured', () => {
    expect(
      deriveDotState({
        snapshot: null,
        domainConfig: emptyDomain,
        deployment: noDeployment,
      }),
    ).toBe('none');
  });

  it('falls back to none when all inputs are null', () => {
    expect(
      deriveDotState({ snapshot: null, domainConfig: null, deployment: null }),
    ).toBe('none');
  });

  // Locks the priority documented in deriveDotState: canonical reachable
  // takes precedence over a non-canonical failure. A failed apex cert
  // alongside a live www must NOT downgrade the dot to attention.
  it('returns current when canonical is reachable even if a non-canonical probe failed', () => {
    const snap = snapshot(
      [host('www.example.com', true), host('example.com')],
      [
        probe('reachable', 'www.example.com', 'ok'),
        probe('cert', 'example.com', 'failed'),
      ],
    );
    expect(
      deriveDotState({
        snapshot: snap,
        domainConfig: emptyDomain,
        deployment: noDeployment,
      }),
    ).toBe('current');
  });

  // Live snapshot wins over (potentially stale) static config.
  it('prefers live snapshot over fallback config', () => {
    const liveOk = snapshot(
      [host('example.com', true)],
      [probe('reachable', 'example.com', 'ok')],
    );
    expect(
      deriveDotState({
        snapshot: liveOk,
        // Static config still says "in progress"
        domainConfig: {
          ...emptyDomain,
          domain: 'example.com',
          dns_configured_at: '2026-01-01T00:00:00Z',
        },
        deployment: noDeployment,
      }),
    ).toBe('current');
  });
});

// ---------------------------------------------------------------------------
// Controller — subscribes + updates dot on event
// ---------------------------------------------------------------------------
describe('DeploymentTabDot controller', () => {
  let setState: ReturnType<typeof vi.fn>;
  let unlisten: ReturnType<typeof vi.fn>;
  let eventHandler: ((evt: { payload: SetupSnapshot }) => void) | null;

  beforeEach(() => {
    vi.clearAllMocks();
    setState = vi.fn();
    unlisten = vi.fn();
    eventHandler = null;
    mockListen.mockImplementation(
      async (_name: string, cb: (evt: { payload: SetupSnapshot }) => void) => {
        eventHandler = cb;
        return unlisten;
      },
    );
    mockDeploymentSetupGetSnapshot.mockResolvedValue({ status: 'ok', data: null });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: noDeployment,
    });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: emptyDomain });
  });

  it('subscribes to deployment-setup-state on start()', async () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    expect(mockListen).toHaveBeenCalledWith(
      'deployment-setup-state',
      expect.any(Function),
    );
  });

  // The bug: setup-panel showed green but tab dot stayed red because the dot
  // never re-derived after a new snapshot arrived. With the live subscription,
  // the next snapshot must flip the dot.
  it('flips the dot to green when a fresh snapshot reports canonical reachable', async () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    // Initial: nothing configured → gray
    expect(setState).toHaveBeenLastCalledWith('none');

    // A fresh snapshot arrives: canonical reachable, all probes ok.
    const liveSnap = snapshot(
      [host('www.harbor.example', true), host('harbor.example')],
      [
        probe('host_status', null, 'ok'),
        probe('dns_public', 'www.harbor.example', 'ok'),
        probe('cert', 'www.harbor.example', 'ok'),
        probe('cert', 'harbor.example', 'ok'),
        probe('reachable', 'www.harbor.example', 'ok'),
        probe('reachable', 'harbor.example', 'ok'),
      ],
    );
    eventHandler!({ payload: liveSnap });

    expect(setState).toHaveBeenLastCalledWith('current');
  });

  it('respects the dismiss sentinel — empty snapshot reverts to fallback', async () => {
    // Active setup at start → red
    mockDeploymentSetupGetSnapshot.mockResolvedValue({
      status: 'ok',
      data: snapshot(
        [host('www.example.com', true)],
        [probe('dns_public', 'www.example.com', 'failed')],
      ),
    });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { ...emptyDomain, domain: 'example.com' },
    });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { ...noDeployment, has_deployment: true, url: 'https://example.com' },
    });

    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();
    expect(setState).toHaveBeenLastCalledWith('attention');

    // User dismisses → Rust emits sentinel snapshot.
    eventHandler!({ payload: snapshot([], []) });

    // Falls back to deploy/domain config: domain set + deployment present.
    expect(setState).toHaveBeenLastCalledWith('current');
  });

  it('stop() unsubscribes the listener', async () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();
    dot.stop();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  // Race: an emit can land between subscribe and the synchronous fetch
  // completing. The fetch's older snapshot must NOT clobber the live one.
  it('does not overwrite a live event with the synchronous fetch', async () => {
    const fetchedSnap = snapshot([], []); // sentinel
    mockDeploymentSetupGetSnapshot.mockImplementation(async () => {
      // Simulate the live event landing during the await.
      eventHandler!({
        payload: snapshot(
          [host('www.example.com', true)],
          [probe('reachable', 'www.example.com', 'ok')],
        ),
      });
      return { status: 'ok', data: fetchedSnap };
    });

    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    // Live event won → green, not gray (which the sentinel would give).
    expect(setState).toHaveBeenLastCalledWith('current');
  });

  it('survives command failures (gracefully falls back)', async () => {
    mockDeploymentSetupGetSnapshot.mockRejectedValue(new Error('snapshot read failed'));
    mockGetDeploymentStatus.mockRejectedValue(new Error('deploy status failed'));
    mockGetDomainStatus.mockRejectedValue(new Error('domain status failed'));

    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    // Nothing configured → gray. No throws.
    expect(setState).toHaveBeenLastCalledWith('none');
  });

  // Asymmetric failures — only one fetch fails. The other should still
  // populate the controller and drive the correct state.
  it('uses domain config when getDeploymentStatus fails', async () => {
    mockGetDeploymentStatus.mockRejectedValue(new Error('deploy down'));
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { ...emptyDomain, domain: 'example.com' },
    });

    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    // Domain set, no deployment → yellow.
    expect(setState).toHaveBeenLastCalledWith('pending');
  });

  it('uses deployment status when getDomainStatus fails', async () => {
    mockGetDomainStatus.mockRejectedValue(new Error('domain down'));
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { ...noDeployment, has_deployment: true, url: 'https://x.mosspub.com' },
    });

    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    // Has deployment → green even with no domain config.
    expect(setState).toHaveBeenLastCalledWith('current');
  });

  // The empty-projectPath branch: getDeploymentStatus must not be called
  // (which would error on the Rust side with an empty path).
  it('skips getDeploymentStatus when projectPath is empty', async () => {
    const dot = new DeploymentTabDot('', setState);
    await dot.start();

    expect(mockGetDeploymentStatus).not.toHaveBeenCalled();
    expect(setState).toHaveBeenLastCalledWith('none');
  });

  it('stop() is idempotent (multiple calls unsubscribe at most once)', async () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();

    dot.stop();
    dot.stop();
    dot.stop();

    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it('stop() before start() does not throw', () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    expect(() => dot.stop()).not.toThrow();
  });

  // stop() can land BEFORE the listen() await resolves.
  // At that point this.unlisten is still null, so stop() can't
  // unsubscribe. The controller must invoke the unlisten itself when
  // the listen() finally resolves, or the Tauri-side listener leaks.
  it('unsubscribes the listener even when stop() lands during listen()', async () => {
    let resolveListen: (fn: () => void) => void = () => {};
    const lateUnlisten = vi.fn();
    mockListen.mockReturnValue(
      new Promise<() => void>((resolve) => {
        resolveListen = resolve;
      }),
    );

    const dot = new DeploymentTabDot('/tmp/site', setState);
    const started = dot.start();

    // start() is awaiting listen(). Tear down NOW.
    dot.stop();

    // Now resolve listen() with the unlisten function. The controller
    // must invoke it itself; nobody else holds a reference.
    resolveListen(lateUnlisten);
    await started;

    expect(lateUnlisten).toHaveBeenCalledTimes(1);
    expect(setState).not.toHaveBeenCalled();
  });

  // stop() while start() is mid-flight must short-circuit so the
  // pending fetch can't dispatch a color after teardown.
  it('does not call setState after stop() during a pending start()', async () => {
    let resolveSnap: (v: unknown) => void = () => {};
    mockDeploymentSetupGetSnapshot.mockReturnValue(
      new Promise((resolve) => {
        resolveSnap = resolve;
      }),
    );

    const dot = new DeploymentTabDot('/tmp/site', setState);
    const started = dot.start();

    // Listener registered; fetch in flight. Tear down now.
    dot.stop();
    expect(setState).not.toHaveBeenCalled();

    // Now let the fetch resolve — controller must not act on it.
    resolveSnap({ status: 'ok', data: null });
    await started;

    expect(setState).not.toHaveBeenCalled();
  });

  // Collapsing duplicate writes. Cheap optimization,
  // but worth pinning so a future change doesn't cause N classList
  // thrashes per probe tick.
  it('does not call setState when the derived color is unchanged', async () => {
    const dot = new DeploymentTabDot('/tmp/site', setState);
    await dot.start();
    expect(setState).toHaveBeenLastCalledWith('none');
    const initialCalls = setState.mock.calls.length;

    // Two emits that derive to the same color (yellow each time).
    eventHandler!({
      payload: snapshot(
        [host('x', true)],
        [probe('reachable', 'x', 'checking')],
      ),
    });
    eventHandler!({
      payload: snapshot(
        [host('x', true)],
        [probe('reachable', 'x', 'warn')],
      ),
    });

    // First emit: gray → yellow (one call). Second emit: yellow → yellow
    // (zero calls). So exactly one extra call.
    expect(setState.mock.calls.length).toBe(initialCalls + 1);
    expect(setState).toHaveBeenLastCalledWith('pending');
  });
});
