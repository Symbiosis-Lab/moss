import { describe, it, expect } from 'vitest';
import { headline } from '../setup-headline';
import type { SetupSnapshot, Probe, ProbeState, ProbeKind } from '../../../../bindings';

function makeSnapshot(overrides: Partial<SetupSnapshot> = {}): SetupSnapshot {
  return {
    schema_version: 1,
    is_purchased: true,
    started_at: 1000,
    last_tick_at: 1000,
    last_recheck_at: 0,
    network_error_streak: 0,
    hostname: [
      { host: 'mira-vale.example', kind: 'apex', is_canonical: false },
      { host: 'www.mira-vale.example', kind: 'www', is_canonical: true },
    ],
    probe: [
      probe('host_status', null, 'ok'),
      probe('dns_public', 'mira-vale.example', 'checking'),
      probe('dns_public', 'www.mira-vale.example', 'checking'),
      probe('cert', 'mira-vale.example', 'checking'),
      probe('cert', 'www.mira-vale.example', 'checking'),
      probe('reachable', 'mira-vale.example', 'checking'),
      probe('reachable', 'www.mira-vale.example', 'checking'),
    ],
    ...overrides,
  };
}

function probe(kind: ProbeKind, host: string | null, state: ProbeState): Probe {
  return {
    kind,
    host,
    state,
    state_since: 1000,
    first_checking_at: 1000,
    last_attempt_at: null,
    detail: null,
  };
}

function setProbeState(
  snap: SetupSnapshot,
  kind: ProbeKind,
  host: string | null,
  state: ProbeState,
): void {
  const p = snap.probe.find((p) => p.kind === kind && (p.host ?? null) === host);
  if (p) p.state = state;
}

describe('headline', () => {
  it('returns blank text for empty sentinel snapshot', () => {
    const snap = makeSnapshot({ hostname: [], probe: [] });
    expect(headline(snap, 1100)).toEqual({ text: '', severity: 'info' });
  });

  it('case 7: setting up (elapsed < 5 min)', () => {
    const snap = makeSnapshot();
    expect(headline(snap, 1100)).toEqual({
      text: 'Setting up www.mira-vale.example',
      severity: 'info',
    });
  });

  it('case 8: setting up · usually ready in a few minutes (elapsed < 30 min)', () => {
    const snap = makeSnapshot();
    expect(headline(snap, 1000 + 600)).toEqual({
      text: 'Setting up www.mira-vale.example · usually ready in a few minutes',
      severity: 'info',
    });
  });

  it('case 9: still setting up (elapsed > 30 min, no warn)', () => {
    const snap = makeSnapshot();
    expect(headline(snap, 1000 + 2000)).toEqual({
      text: 'Still setting up www.mira-vale.example',
      severity: 'info',
    });
  });

  it('case 6: taking longer than usual (warn + elapsed > 30 min)', () => {
    const snap = makeSnapshot();
    setProbeState(snap, 'dns_public', 'www.mira-vale.example', 'warn');
    expect(headline(snap, 1000 + 2000)).toEqual({
      text: 'Taking longer than usual',
      severity: 'warn',
    });
  });

  it('case 4: no internet (streak >= 3) wins over everything', () => {
    const snap = makeSnapshot({ network_error_streak: 3 });
    setProbeState(snap, 'reachable', 'www.mira-vale.example', 'ok');
    // Even though canonical is Ok, network streak takes priority.
    expect(headline(snap, 1100)).toEqual({
      text: 'No internet connection',
      severity: 'warn',
    });
  });

  it('case 5: cannot reach canonical (failed)', () => {
    const snap = makeSnapshot();
    setProbeState(snap, 'reachable', 'www.mira-vale.example', 'failed');
    expect(headline(snap, 1100)).toEqual({
      text: 'Cannot reach www.mira-vale.example',
      severity: 'error',
    });
  });

  it('case 1: canonical and all others reachable Ok → live', () => {
    const snap = makeSnapshot();
    setProbeState(snap, 'reachable', 'www.mira-vale.example', 'ok');
    setProbeState(snap, 'reachable', 'mira-vale.example', 'ok');
    expect(headline(snap, 1100)).toEqual({
      text: 'www.mira-vale.example is live',
      severity: 'success',
    });
  });

  it('case 3: canonical Ok, apex finishing', () => {
    const snap = makeSnapshot();
    setProbeState(snap, 'reachable', 'www.mira-vale.example', 'ok');
    // apex still checking
    expect(headline(snap, 1100)).toEqual({
      text: 'www.mira-vale.example is live · finishing mira-vale.example',
      severity: 'info',
    });
  });

  it('case 2: canonical Ok, apex Failed → still setting up', () => {
    const snap = makeSnapshot();
    setProbeState(snap, 'reachable', 'www.mira-vale.example', 'ok');
    setProbeState(snap, 'reachable', 'mira-vale.example', 'failed');
    expect(headline(snap, 1100)).toEqual({
      text: 'www.mira-vale.example is live · mira-vale.example still setting up',
      severity: 'warn',
    });
  });
});
