/**
 * The state machine — observations in, one panel out.
 *
 * Every test below is named after a rule the module's header doc states, not
 * after the branch that implements it: the vocabulary that changes halfway
 * ("Connected" during setup, "Live" at rest — "Accelerated" never a standing
 * word), the two axes
 * (who writes the records vs. who serves the site), patience before any warn
 * word, and "an empty ledger is no ledger".
 */

import { afterEach, describe, it, expect } from 'vitest';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { UI_STRINGS, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/ui-strings';
import { derivePanel, acceleratable, isInconclusive, recordsToAdd, withProvider } from '../state-machine';
import type { MachineInput, HostedReading, ProbeReading, ProbeRecord, CdnStatus, ProviderReading } from '../state-machine';
import { renderRecordsTable } from '../records-table';
import type { RecordsModel } from '../types';

const CHECKED_AT = 1_770_000_000; // UNIX SECONDS, as the Rust probe returns them.
const NOW = (CHECKED_AT + 30) * 1000; // UNIX MILLISECONDS, as `Date.now()` returns them.

const EXPECTED_A = { record_type: 'A', name: '@', value: '45.76.13.224' };

function record(status: ProbeRecord['status'], actual?: string[]): ProbeRecord {
  return { status, expected: EXPECTED_A, actual };
}

/** `probe({ found: 1, of: 4 })` — a set the user is partway through. */
function probe(opts: {
  found: number;
  of: number;
  https?: 'answered' | 'silent' | 'skipped';
  mismatched?: string[];
  checked_at?: number;
}): ProbeReading {
  const records: ProbeRecord[] = [];
  for (let i = 0; i < opts.found; i++) records.push(record('found'));
  for (let i = records.length; i < opts.of; i++) {
    records.push(opts.mismatched ? record('mismatched', opts.mismatched) : record('missing'));
  }
  const kind = opts.https ?? 'silent';
  return {
    host: 'example.com',
    records,
    https:
      kind === 'answered'
        ? { kind: 'answered', status: 200 }
        : kind === 'silent'
          ? { kind: 'silent', reason: 'connection refused' }
          : { kind: 'skipped' },
    checked_at: opts.checked_at ?? CHECKED_AT,
  };
}

/** The common case: domain linked, moss serves it, the user watched it settle. */
function input(over: Partial<MachineInput> = {}): MachineInput {
  return {
    domain: 'example.com',
    subdomain: 'example.mosspub.com',
    deployMethod: 'moss',
    probe: null,
    cdnStatus: null,
    managed: false,
    watchedItSettle: true,
    now: NOW,
    ...over,
  };
}

const PENDING_ROWS: RecordsModel = { rows: [{ type: 'A', name: '@', value: '45.76.13.224' }] };

/** The active step is where the observation lives — never a done or waiting one. */
function activeStep(panel: ReturnType<typeof derivePanel>) {
  return panel.ledger!.steps.find((s) => s.state === 'active')!;
}

describe('derivePanel — nothing to describe', () => {
  it('draws an empty, non-resting panel when there is no domain', () => {
    expect(derivePanel(input({ domain: null }))).toEqual({ host: '', resting: false });
  });

  it('says only "Checking" before the first probe: no ledger, no records table', () => {
    // Nothing has been observed, so nothing is wrong yet; the steps and the DNS
    // table are for a finding, even when the deployer's records are known.
    const panel = derivePanel(input({ probe: null, records: PENDING_ROWS }));
    expect(panel.state).toEqual({ tone: 'pending', label: 'Checking' });
    expect(panel.ledger).toBeUndefined();
    expect(panel.records).toBeUndefined();
    expect(panel.stamp).toBeUndefined();
    expect(panel.caption).toEqual({
      text: 'Your site stays live at example.mosspub.com until this finishes.',
      link: 'example.mosspub.com',
    });
  });
});

describe('derivePanel — setup, while the records are still arriving', () => {
  it('stays "Connecting" and names what is still missing on the active step', () => {
    const panel = derivePanel(input({ probe: probe({ found: 1, of: 4 }), records: PENDING_ROWS }));
    expect(panel.state).toEqual({ tone: 'pending', label: 'Connecting' });
    expect(activeStep(panel)).toEqual({
      label: 'Waiting for example.com to point here',
      state: 'active',
      detail: 'not found yet: @',
    });
    expect(panel.records).toBe(PENDING_ROWS);
  });
});

describe('derivePanel — where each road ends', () => {
  it('rests at "Live" the moment acceleration lands, even mid-watch — the edge is the default finish, not news', () => {
    const panel = derivePanel(
      input({ probe: probe({ found: 2, of: 2, https: 'answered' }), cdnStatus: 'active' }),
    );
    expect(panel.resting).toBe(true);
    expect(panel.state).toEqual({ tone: 'ok', label: 'Live' });
    expect(panel.hover).toBe('Served from the edge · checked 30 seconds ago');
    expect(panel.caption).toEqual({
      text: 'www.example.com · also redirects from example.com and example.mosspub.com',
      link: 'www.example.com',
    });
  });

  it('names the www host once when the domain is already written with www', () => {
    const panel = derivePanel(
      input({ domain: 'www.example.com', probe: probe({ found: 2, of: 2, https: 'answered' }), cdnStatus: 'active' }),
    );
    expect(panel.caption).toEqual({
      text: 'www.example.com · also redirects from example.com and example.mosspub.com',
      link: 'www.example.com',
    });
  });

  it('makes "Connected" terminal for a deployer moss does not serve — the affordance is absent, not disabled', () => {
    const panel = derivePanel(
      input({ deployMethod: 'github', probe: probe({ found: 2, of: 2, https: 'answered' }) }),
    );
    expect(panel.state).toEqual({ tone: 'ok', label: 'Connected' });
    expect(panel.ledger).toBeUndefined();
    expect(panel.quietLink).toBeUndefined();
    expect(panel.state!.detail).toBeUndefined();
    expect(acceleratable('github')).toBe(false);
  });
});

describe('derivePanel — afterwards, neither setup word survives', () => {
  const settled = input({
    probe: probe({ found: 2, of: 2, https: 'answered' }),
    cdnStatus: 'active',
    watchedItSettle: false,
  });

  it('rests at "Live" with no ledger and no stamp when the user did not watch it settle', () => {
    const panel = derivePanel(settled);
    expect(panel.resting).toBe(true);
    expect(panel.state).toEqual({ tone: 'ok', label: 'Live' });
    expect(panel.ledger).toBeUndefined();
    expect(panel.stamp).toBeUndefined();
    expect(panel.hover).toBe('Served from the edge · checked 30 seconds ago');
  });

  it('offers "Finish setting up acceleration" at rest when moss serves it and acceleration is unfinished', () => {
    // The link's presence IS the fact — no word says it.
    const panel = derivePanel({ ...settled, cdnStatus: 'disabled' });
    expect(panel.quietLink).toBe('Finish setting up acceleration');
    expect(panel.hover).toBe('Served from example.com directly · checked 30 seconds ago');
  });

  it('offers no link at rest once acceleration is active', () => {
    expect(derivePanel(settled).quietLink).toBeUndefined();
  });
});

describe('derivePanel — "Live" obliges the poll to stand behind it', () => {
  it('warns "Not reachable" when the records are right and HTTPS has gone silent', () => {
    const panel = derivePanel(
      input({ probe: probe({ found: 2, of: 2, https: 'silent' }), watchedItSettle: false }),
    );
    expect(panel.resting).toBe(false);
    expect(panel.state).toEqual({ tone: 'warn', label: 'Not reachable' });
    expect(activeStep(panel).detail).toBe('DNS still correct — the site did not respond over HTTPS');
    // The site has not gone anywhere: the caption still points at the subdomain.
    expect(panel.caption).toEqual({
      text: 'Your site is still live at example.mosspub.com.',
      link: 'example.mosspub.com',
    });
  });
});

describe('derivePanel — patience runs out before any warn word is said', () => {
  // No `as const`: it froze `mismatched` into a readonly tuple, which `probe()`
  // takes as a mutable `string[]` — two type errors for no benefit.
  const elsewhere = { found: 0, of: 1, mismatched: ['203.0.113.9'] };

  it('still reads "Connecting" while the domain points elsewhere and patience holds', () => {
    // A DNS change made a minute ago has not propagated; calling it wrong is
    // the worst failure this surface has.
    const panel = derivePanel(input({ probe: probe({ ...elsewhere }), patienceExhausted: false }));
    expect(panel.state).toEqual({ tone: 'pending', label: 'Connecting' });
  });

  it('warns "Not connected" once patience is exhausted, naming both what it resolves to and what was expected', () => {
    const panel = derivePanel(input({ probe: probe({ ...elsewhere }), patienceExhausted: true }));
    expect(panel.state).toEqual({ tone: 'warn', label: 'Not connected' });
    expect(activeStep(panel)).toEqual({
      label: 'example.com points somewhere else',
      state: 'active',
      detail: 'resolves to 203.0.113.9, expected 45.76.13.224',
    });
  });
});

describe('derivePanel — after Connected, only what seta says', () => {
  const connected = (over: Partial<MachineInput>) =>
    derivePanel(input({ probe: probe({ found: 1, of: 1, https: 'answered' }), records: PENDING_ROWS, ...over }));

  it.each([null, 'disabled', 'failed'] as const)('draws no step and no records at %s', (cdnStatus) => {
    const panel = connected({ cdnStatus });
    expect('ledger' in panel).toBe(false);
    expect(panel.records).toBeUndefined();
    expect(panel.state).toEqual({ tone: 'ok', label: 'Connected' });
    expect(panel.quietLink).toBe(cdnStatus ? 'Finish setting up acceleration' : undefined);
  });

  it('shows the step seta is on, and the records only until it has read them', () => {
    const states = (p: ReturnType<typeof derivePanel>) => p.ledger!.steps.map((s) => s.state);
    const waiting = connected({ cdnStatus: 'pending_dcv' });
    expect(states(waiting)).toEqual(['active', 'waiting']);
    expect(waiting.records).toBe(PENDING_ROWS);
    const issuing = connected({ cdnStatus: 'validating' });
    expect(states(issuing)).toEqual(['done', 'active']);
    expect(issuing.records).toBeUndefined();
  });

  it.each([true, null])('never offers to start what moss runs or may run (managed: %s)', (managed) => {
    for (const watchedItSettle of [true, false]) {
      for (const cdnStatus of ['disabled', 'failed', 'pending_dcv'] as const) {
        expect(connected({ cdnStatus, managed, watchedItSettle }).quietLink).toBeUndefined();
      }
    }
  });
});

describe('recordsToAdd', () => {
  const LOOKED_FOR: ProbeReading = {
    ...probe({ found: 0, of: 1 }),
    records: PENDING_ROWS.rows.map((r) => ({
      status: 'missing' as const,
      expected: { record_type: r.type, name: r.name, value: r.value },
    })),
  };
  const edge = PENDING_ROWS.rows.concat({ type: 'CNAME', name: 'www', value: 'sites.mosspub.com' });
  const hosted = (cdnStatus: CdnStatus, over: Partial<HostedReading> = {}): HostedReading => ({ cdnStatus, managed: false, rows: edge, ...over });

  it('lists nothing for a domain bought through moss, in any state', () => {
    for (const s of ['disabled', 'pending_dcv', 'validating', 'active', 'failed'] as const) {
      expect(recordsToAdd(LOOKED_FOR, 'moss', hosted(s, { managed: true }))).toBeUndefined();
    }
    expect(recordsToAdd(LOOKED_FOR, 'moss', null)).toBeUndefined();
  });

  it("is seta's list once there is a hostname, and the ones the probe looked for without one", () => {
    expect(recordsToAdd(LOOKED_FOR, 'moss', hosted('pending_dcv'))).toEqual({ rows: edge });
    expect(recordsToAdd(LOOKED_FOR, 'moss', hosted('failed'))).toEqual({ rows: PENDING_ROWS.rows });
    expect(recordsToAdd(LOOKED_FOR, 'moss', hosted('active', { rows: [] }))).toBeUndefined();
  });

  it("is always the ones the probe looked for, for another host", () => {
    expect(recordsToAdd(LOOKED_FOR, 'github', null)).toEqual({ rows: PENDING_ROWS.rows });
  });
});

const OTHER_LOCALES = (Object.keys(UI_STRINGS) as AppLocale[]).filter((l) => l !== 'en');

describe('the panel in every other language', () => {
  afterEach(() => setLocale('en'));

  it.each(OTHER_LOCALES)('has no sentence of the English panel left in any state: %s', (locale) => {
    const readings = [
      null,
      probe({ found: 0, of: 2 }),
      probe({ found: 0, of: 1, mismatched: ['203.0.113.9'] }),
      probe({ found: 1, of: 1, https: 'silent' }),
      probe({ found: 1, of: 1, https: 'answered' }),
    ];
    const sameInBoth = new Set(['A', '@', '203.0.113.9', 'ns1.dns.example', 'Host']);
    /** Every text of the panel and its records table; the names in it are the same in both languages. */
    const texts = (locale: AppLocale): string[] => {
      setLocale(locale);
      const out: string[] = [];
      for (const p of readings) for (const cdnStatus of [null, 'disabled', 'pending_dcv', 'validating', 'active'] as const)
        for (const watchedItSettle of [true, false]) for (const patienceExhausted of [true, false])
          for (const deployMethod of ['moss', 'github']) {
            const panel = derivePanel(input({ probe: p, cdnStatus, watchedItSettle, patienceExhausted, deployMethod, linkedAt: '2026-12-09T12:00:00Z' }));
            out.push(...[panel.state?.label, panel.hover, panel.stamp, panel.caption?.text, panel.quietLink,
              ...(panel.ledger?.steps ?? []).flatMap((s) => [s.label, s.detail, s.at])].filter((x): x is string => !!x));
          }
      const rows = [{ type: 'A' as const, name: '@', value: '203.0.113.9' }];
      for (const at of [{}, { provider: 'Acme DNS', providerUrl: 'https://dns.example/' }, { nameservers: ['ns1.dns.example'] }, { provider: 'Acme DNS', autoSetupUrl: 'https://dns.example/apply' }]) {
        const html = renderRecordsTable({ rows, ...at }, 'example.com');
        out.push(...[...html.matchAll(/>([^<]+)<|data-tooltip="([^"]*)"/g)].map((m) => m[1] ?? m[2]));
      }
      return [...new Set(out)].filter((x) => !sameInBoth.has(x));
    };
    const english = new Set(texts('en'));
    expect(texts(locale).filter((x) => english.has(x))).toEqual([]);
  });
});

describe('derivePanel — checked_at is seconds, now is milliseconds', () => {
  it('reads a probe taken 30 seconds ago as "checked 30 seconds ago"', () => {
    const panel = derivePanel(
      input({ probe: probe({ found: 1, of: 4 }), now: (CHECKED_AT + 30) * 1000 }),
    );
    expect(panel.stamp).toBe('checked 30 seconds ago');
  });
});

describe('withProvider — the deployer says what, discovery says where', () => {
  const ROWS: RecordsModel = { rows: [{ type: 'A', name: '@', value: '45.76.13.224' }] };
  const found = (over: Partial<ProviderReading> = {}): ProviderReading => ({
    display_name: 'GoDaddy',
    control_panel_url: 'https://dcc.godaddy.com/manage/example.com/dns',
    nameservers: ['ns53.domaincontrol.com'],
    ...over,
  });

  it('names the DNS host over the deployer\'s records', () => {
    const merged = withProvider(ROWS, found())!;
    expect(merged.provider).toBe('GoDaddy');
    expect(merged.providerUrl).toBe('https://dcc.godaddy.com/manage/example.com/dns');
    expect(merged.nameservers).toEqual(['ns53.domaincontrol.com']);
    expect(merged.rows).toEqual(ROWS.rows);
    expect(merged.autoSetupUrl).toBeUndefined();
  });

  it('leaves the records untouched when discovery has not answered', () => {
    expect(withProvider(ROWS, null)).toBe(ROWS);
  });

  it('omits a field discovery could not fill rather than writing an empty one', () => {
    // `provider: ''` would render "DNS settings at " — a heading with a hole in
    // it, and worse than the nameserver fallback the block already has.
    const merged = withProvider(
      ROWS,
      found({ display_name: null, control_panel_url: null, nameservers: [] }),
    )!;
    expect('provider' in merged).toBe(false);
    expect('providerUrl' in merged).toBe(false);
    expect('nameservers' in merged).toBe(false);
  });

  it('survives with no records when there is a one-click apply', () => {
    // "Sign in and approve" is a complete instruction on its own.
    const merged = withProvider(undefined, found(), 'https://x.example/apply')!;
    expect(merged.autoSetupUrl).toBe('https://x.example/apply');
    expect(merged.rows).toEqual([]);
  });

  it('offers the link seta gave when discovery could not name the DNS host', () => {
    expect(withProvider(ROWS, null, 'https://x.example/apply')!.autoSetupUrl).toBe('https://x.example/apply');
  });

  it('does not conjure a block out of discovery alone', () => {
    // A heading naming GoDaddy over an empty table says where to go and
    // nothing to do on arrival.
    expect(withProvider(undefined, found())).toBeUndefined();
  });
});

describe('isInconclusive — "could not check" is not evidence', () => {
  const inconclusiveReading = (https: ProbeReading['https'] = { kind: 'skipped' }): ProbeReading => ({
    host: 'example.com',
    records: [record('inconclusive')],
    https,
    checked_at: CHECKED_AT,
  });

  it('is true when every record could not even be checked', () => {
    expect(isInconclusive(inconclusiveReading())).toBe(true);
  });

  it('is false for a settled reading', () => {
    expect(isInconclusive(probe({ found: 1, of: 1, https: 'answered' }))).toBe(false);
  });

  it('is false the moment anything actually contradicts', () => {
    // A resolver that answered "wrong" is evidence, never "could not check" —
    // even when it sits beside a slot the resolver genuinely could not reach.
    const reading: ProbeReading = {
      host: 'example.com',
      records: [record('mismatched', ['203.0.113.9']), record('inconclusive')],
      https: { kind: 'skipped' },
      checked_at: CHECKED_AT,
    };
    expect(isInconclusive(reading)).toBe(false);
  });

  it('is false when a real missing record sits beside an inconclusive one', () => {
    // The resolver DID answer "nothing here yet" for one slot — real setup
    // progress, not a failure to check — so the whole reading is informative
    // even though another slot's resolver could not be reached.
    const reading: ProbeReading = {
      host: 'example.com',
      records: [record('missing'), record('inconclusive')],
      https: { kind: 'skipped' },
      checked_at: CHECKED_AT,
    };
    expect(isInconclusive(reading)).toBe(false);
  });
});

describe('derivePanel — a check in flight keeps what is known', () => {
  const live = () => probe({ found: 1, of: 1, https: 'answered' });
  const calm = { watchedItSettle: false };

  it('a resting Live panel stays Live and only its hover says it is checking', () => {
    const before = derivePanel(input({ probe: live(), ...calm }));
    const during = derivePanel(input({ probe: live(), checking: true, ...calm }));
    expect(during.resting).toBe(true);
    expect(during.state).toEqual(before.state);
    expect(during.caption).toEqual(before.caption);
    expect(during.ledger).toBeUndefined();
    expect(during.records).toBeUndefined();
    expect(during.hover).toContain('checking…');
    expect(before.hover).not.toContain('checking…');
  });

  it('a panel with a ledger swaps only the stamp text', () => {
    const p = probe({ found: 1, of: 4 });
    const before = derivePanel(input({ probe: p, records: PENDING_ROWS }));
    const during = derivePanel(input({ probe: p, records: PENDING_ROWS, checking: true }));
    expect({ ...during, stamp: undefined }).toEqual({ ...before, stamp: undefined });
    expect(during.stamp).toBe('checking…');
  });
});
