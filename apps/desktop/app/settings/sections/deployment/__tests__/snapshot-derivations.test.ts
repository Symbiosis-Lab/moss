/**
 * Tests for the shared snapshot-derivation predicates used by both the
 * deployment-tab dot and the deployment setup panel.
 *
 * These predicates are the single source of truth for "is the site live",
 * "did anything fail", and "is this a real session". They MUST agree
 * across consumers; that's the entire reason this module exists.
 */
import { describe, it, expect } from 'vitest';
import type {
  Hostname,
  Probe,
  ProbeKind,
  ProbeState,
  SetupSnapshot,
} from '../../../../bindings';
import {
  hasFailedProbe,
  isActiveSetup,
  isAllSettled,
  isCanonicalLive,
} from '../snapshot-derivations';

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

describe('isActiveSetup', () => {
  it('returns false for null', () => {
    expect(isActiveSetup(null)).toBe(false);
  });

  it('returns false for the empty sentinel snapshot', () => {
    expect(isActiveSetup(snapshot([], []))).toBe(false);
  });

  it('returns false when hostnames present but probes empty (transient)', () => {
    expect(isActiveSetup(snapshot([host('x', true)], []))).toBe(false);
  });

  it('returns false when probes present but hostnames empty', () => {
    expect(isActiveSetup(snapshot([], [probe('host_status', null, 'ok')]))).toBe(false);
  });

  it('returns true for a non-empty snapshot', () => {
    expect(
      isActiveSetup(
        snapshot([host('x', true)], [probe('reachable', 'x', 'checking')]),
      ),
    ).toBe(true);
  });
});

describe('isCanonicalLive', () => {
  it('returns true when canonical reachable probe is ok', () => {
    expect(
      isCanonicalLive(
        snapshot(
          [host('www.x.org', true), host('x.org')],
          [probe('reachable', 'www.x.org', 'ok')],
        ),
      ),
    ).toBe(true);
  });

  // Locks the documented priority: canonical wins over non-canonical
  // failures. A redirect/cert failure on the apex must not downgrade
  // "live" when the user-facing canonical works.
  it('returns true when canonical is live even if a non-canonical probe failed', () => {
    expect(
      isCanonicalLive(
        snapshot(
          [host('www.x.org', true), host('x.org')],
          [
            probe('reachable', 'www.x.org', 'ok'),
            probe('cert', 'x.org', 'failed'),
          ],
        ),
      ),
    ).toBe(true);
  });

  it('returns false when canonical reachable probe is checking', () => {
    expect(
      isCanonicalLive(
        snapshot(
          [host('www.x.org', true)],
          [probe('reachable', 'www.x.org', 'checking')],
        ),
      ),
    ).toBe(false);
  });

  it('returns false when no host is marked canonical', () => {
    expect(
      isCanonicalLive(
        snapshot(
          [host('www.x.org')],
          [probe('reachable', 'www.x.org', 'ok')],
        ),
      ),
    ).toBe(false);
  });

  it('returns false when reachable probe targets a non-canonical host', () => {
    expect(
      isCanonicalLive(
        snapshot(
          [host('www.x.org', true), host('x.org')],
          [probe('reachable', 'x.org', 'ok')],
        ),
      ),
    ).toBe(false);
  });
});

describe('hasFailedProbe', () => {
  it('returns true when any probe is failed', () => {
    expect(
      hasFailedProbe(
        snapshot([host('x', true)], [probe('cert', 'x', 'failed')]),
      ),
    ).toBe(true);
  });

  it('returns false when all probes are non-failed', () => {
    expect(
      hasFailedProbe(
        snapshot(
          [host('x', true)],
          [
            probe('cert', 'x', 'ok'),
            probe('reachable', 'x', 'checking'),
          ],
        ),
      ),
    ).toBe(false);
  });

  it('returns false on an empty probe list', () => {
    expect(hasFailedProbe(snapshot([], []))).toBe(false);
  });
});

describe('isAllSettled', () => {
  it('returns true when every probe is ok or failed', () => {
    expect(
      isAllSettled(
        snapshot(
          [host('x', true)],
          [
            probe('cert', 'x', 'ok'),
            probe('reachable', 'x', 'failed'),
          ],
        ),
      ),
    ).toBe(true);
  });

  it('returns false when any probe is checking or warn', () => {
    expect(
      isAllSettled(
        snapshot(
          [host('x', true)],
          [
            probe('cert', 'x', 'ok'),
            probe('reachable', 'x', 'checking'),
          ],
        ),
      ),
    ).toBe(false);
  });

  // Empty probes is "vacuously settled" — but isActiveSetup() rejects
  // such snapshots first. This pins the convention.
  it('returns true on an empty probe list (vacuous)', () => {
    expect(isAllSettled(snapshot([], []))).toBe(true);
  });
});
