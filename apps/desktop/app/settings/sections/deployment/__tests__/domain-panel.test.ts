/**
 * Unit tests for the Domain row's body controller.
 *
 * Only the rules the CONTROLLER owns are asserted here — what it composes and
 * when. The wording of each piece belongs to its own module in
 * `workflows/domain/` and is tested there; duplicating it would mean two files
 * to update for one copy change.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { DomainPanelController, DomainProbeSession, seedFromConfig } from '../domain-panel';
import type { CdnStatus, HostedReading, ProbeReading } from '../../../../workflows/domain/state-machine';
import type { DomainPanelProps } from '../domain-panel';
import type { DomainPanel } from '../../../../workflows/domain/types';

const BUSY: DomainPanel = {
  host: 'example.com',
  resting: false,
  state: { tone: 'pending', label: 'Connecting', detail: 'finishing acceleration' },
  stamp: 'checked 8 seconds ago',
  ledger: {
    steps: [
      { label: 'Linked to your site', state: 'done', at: 'Aug 12' },
      { label: 'Waiting for example.com to point here', state: 'active' },
    ],
  },
  records: {
    provider: 'Porkbun',
    rows: [
      { type: 'A', name: '@', value: '45.76.13.224' },
      { type: 'CNAME', name: '_acme-challenge.www', value: 'dcv.cloudflare.com' },
    ],
  },
  quietLink: 'Finish setting up acceleration',
};

const RESTING: DomainPanel = {
  host: 'example.com',
  resting: true,
  state: { tone: 'ok', label: 'Live', detail: 'served from the edge' },
  hover: 'Served from the edge · checked 4 minutes ago',
  stamp: 'checked 4 minutes ago',
  ledger: { steps: [{ label: 'Linked to your site', state: 'done' }] },
  records: { rows: [{ type: 'A', name: '@', value: '45.76.13.224' }] },
  caption: { text: 'example.com', link: 'example.com' },
};

function mount(overrides: Partial<DomainPanelProps> = {}) {
  const slot = document.createElement('div');
  document.body.appendChild(slot);
  const props: DomainPanelProps = {
    ariaLabel: 'Domain',
    placeholder: 'Search for a domain',
    onOpen: vi.fn(),
    onInput: vi.fn(),
    onEscape: vi.fn(),
    openUrl: vi.fn(),
    copy: vi.fn(),
    onQuietLink: vi.fn(),
    ...overrides,
  };
  return { slot, props, ctl: new DomainPanelController(slot, props) };
}

describe('DomainPanelController — the pill row is always the same row', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('keeps the combobox markup and puts the state beside it', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    const wrap = slot.querySelector('[data-slot="domain-combo-wrap"]')!;
    const input = wrap.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    expect(input.getAttribute('role')).toBe('combobox');
    expect(input.getAttribute('aria-haspopup')).toBe('menu');
    expect(input.value).toBe('example.com');
    // Beside the input, on the same line — not a row of its own above the ledger.
    expect(wrap.classList.contains('moss-domain-pill-row')).toBe(true);
    expect(wrap.querySelector('.moss-domain-state')).not.toBeNull();
  });

  it('renders no state at all when there is no panel', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: null, pillValue: '' });
    expect(slot.querySelector('.moss-domain-state')).toBeNull();
    expect(slot.querySelector('[data-action="domain-combo"]')).not.toBeNull();
  });
});

describe('DomainPanelController — a settled state rests', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('drops the ledger, the stamp and the records, and keeps the caption', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: RESTING, pillValue: 'example.com' });

    expect(slot.querySelector('.moss-domain-ledger')).toBeNull();
    expect(slot.querySelector('.moss-domain-stamp')).toBeNull();
    expect(slot.querySelector('.moss-domain-dns')).toBeNull();
    expect(slot.querySelector('.moss-field-caption')?.textContent).toBe('example.com');
  });

  it('drops the detail phrase, and moves the setup facts onto the dot', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: RESTING, pillValue: 'example.com' });

    expect(slot.querySelector('.moss-domain-state-detail')).toBeNull();
    expect(slot.querySelector('.moss-domain-state')?.getAttribute('data-tooltip')).toBe(
      RESTING.hover,
    );
  });
});

describe('DomainPanelController — one elaboration of the state at a time', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('suppresses the detail phrase while a ledger is open, and foots it with the stamp', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    expect(slot.querySelector('.moss-domain-state-detail')).toBeNull();
    const ledger = slot.querySelector('.moss-domain-ledger')!;
    expect(ledger.querySelectorAll('.moss-domain-step')).toHaveLength(2);
    expect(ledger.querySelector('.moss-domain-stamp')?.textContent).toBe(BUSY.stamp);
  });

  it('says the phrase when nothing is open beneath it', () => {
    const { slot, ctl } = mount();
    const { ledger: _drop, ...noLedger } = BUSY;
    ctl.render({ panel: noLedger, pillValue: 'example.com' });

    expect(slot.querySelector('.moss-domain-state-detail')?.textContent).toBe(
      'finishing acceleration',
    );
  });
});

describe('DomainPanelController — the things in the slot that act', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('copies a chip on click and confirms in place', () => {
    const copy = vi.fn();
    const { slot, ctl } = mount({ copy });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    const chip = slot.querySelector<HTMLButtonElement>('.moss-domain-chip')!;
    chip.click();

    expect(copy).toHaveBeenCalledWith(chip.dataset.copy);
    expect(chip.textContent).toBe('Copied');
    vi.runAllTimers();
    expect(chip.textContent).toBe(chip.dataset.copy);
    ctl.destroy();
  });

  it('keeps copying after a repaint — the wiring is delegated, not per-render', () => {
    const copy = vi.fn();
    const { slot, ctl } = mount({ copy });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    slot.querySelector<HTMLButtonElement>('.moss-domain-chip')!.click();
    expect(copy).toHaveBeenCalledTimes(1);
    ctl.destroy();
  });

  it('opens the caption host link through the injected opener, never the anchor', () => {
    const openUrl = vi.fn();
    const { slot, ctl } = mount({ openUrl });
    ctl.render({
      panel: null,
      pillValue: '',
      caption: {
        text: 'Also redirects from my-blog.mosspub.com',
        hostLink: { href: 'https://my-blog.mosspub.com', label: 'my-blog.mosspub.com' },
      },
    });

    slot.querySelector<HTMLAnchorElement>('[data-action="open-deployed-host"]')!.click();
    expect(openUrl).toHaveBeenCalledWith('https://my-blog.mosspub.com');
    ctl.destroy();
  });

  it('opens one-click setup at the URL the button carries', () => {
    const openUrl = vi.fn();
    const { slot, ctl } = mount({ openUrl });
    const apply =
      'https://dcc.godaddy.com/v2/domainTemplates/providers/mosspub.com/services/website/apply?domain=example.com&sig=abc';
    ctl.render({
      panel: { ...BUSY, records: { ...BUSY.records!, autoSetupUrl: apply } },
      pillValue: 'example.com',
    });

    slot.querySelector<HTMLButtonElement>('[data-domain-action="auto-setup"]')!.click();
    expect(openUrl).toHaveBeenCalledWith(apply);
    ctl.destroy();
  });

  it('reports the quiet link and the recheck stamp', () => {
    const onQuietLink = vi.fn();
    const onRecheck = vi.fn();
    const { slot, ctl } = mount({ onQuietLink, onRecheck });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    slot.querySelector<HTMLButtonElement>('[data-domain-action="quiet"]')!.click();
    slot.querySelector<HTMLButtonElement>('.moss-domain-stamp')!.click();
    expect(onQuietLink).toHaveBeenCalledTimes(1);
    expect(onRecheck).toHaveBeenCalledTimes(1);
    ctl.destroy();
  });

  it('reverts the input on Escape', () => {
    const onEscape = vi.fn();
    const { slot, ctl } = mount({ onEscape });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });

    const input = slot.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    input.value = 'half-typed';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(input.value).toBe('example.com');
    expect(onEscape).toHaveBeenCalledTimes(1);
    ctl.destroy();
  });
});

describe('DomainPanelController — teardown', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('removes every listener it owns on the slot', () => {
    const copy = vi.fn();
    const openUrl = vi.fn();
    const onQuietLink = vi.fn();
    const { slot, ctl } = mount({ copy, openUrl, onQuietLink });
    ctl.render({
      panel: BUSY,
      pillValue: 'example.com',
      caption: {
        text: 'my-blog.mosspub.com',
        hostLink: { href: 'https://my-blog.mosspub.com', label: 'my-blog.mosspub.com' },
      },
    });

    ctl.destroy();

    slot.querySelector<HTMLButtonElement>('.moss-domain-chip')!.click();
    slot.querySelector<HTMLButtonElement>('[data-domain-action="quiet"]')!.click();
    slot.querySelector<HTMLAnchorElement>('[data-action="open-deployed-host"]')!.click();

    expect(copy).not.toHaveBeenCalled();
    expect(onQuietLink).not.toHaveBeenCalled();
    expect(openUrl).not.toHaveBeenCalled();
  });

  it('leaves the combobox listening — they belong to the element, not the slot', () => {
    // Deliberate: a repaint replaces the input, so anything still holding the
    // old node (the section's dropdown code, and its tests) keeps working
    // against it. The handlers are collected with the detached element.
    const onInput = vi.fn();
    const { slot, ctl } = mount({ onInput });
    ctl.render({ panel: BUSY, pillValue: 'example.com' });
    ctl.destroy();

    const input = slot.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    input.value = 'x';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(onInput).toHaveBeenCalledWith('x');
  });
});


/**
 * The session's own rules — the three facts a single probe reading cannot
 * carry. The panel's wording belongs to `state-machine.ts` and is tested
 * there; what is asserted here is which panel a sequence of readings produces.
 */
describe('DomainProbeSession — what feeds the panel', () => {
  const NOW = 1_700_000_000_000;
  const HOST = 'example.com';
  const CTX = { subdomain: 'example.mosspub.com', deployMethod: 'moss' };

  const record = (status: 'found' | 'missing' | 'mismatched', actual?: string[]) => ({
    status,
    expected: { record_type: 'A', name: '@', value: '45.76.13.224' },
    ...(actual ? { actual } : {}),
  });

  const reading = (opts: {
    found?: boolean;
    answering?: boolean;
    mismatched?: boolean;
  }): ProbeReading => ({
    host: HOST,
    records: [
      opts.mismatched
        ? record('mismatched', ['203.0.113.9'])
        : record(opts.found === false ? 'missing' : 'found'),
    ],
    https: opts.answering === false ? { kind: 'silent', reason: 'refused' } : { kind: 'answered', status: 200 },
    checked_at: Math.floor(NOW / 1000) - 30,
  });

  const hosted = (cdnStatus: CdnStatus, over: Partial<HostedReading> = {}): HostedReading => ({ cdnStatus, managed: false, rows: [], ...over });

  const CONNECTED = reading({});
  const CONNECTING = reading({ found: false, answering: false });

  /** A session whose probe returns each queued reading in turn. */
  function session(queue: Array<ProbeReading | null>, extra: Record<string, unknown> = {}) {
    const probe = vi.fn(async () => (queue.length > 1 ? queue.shift()! : queue[0]));
    const onUpdate = vi.fn();
    const s = new DomainProbeSession({
      host: HOST,
      probe,
      cdn: async () => hosted('disabled'),
      onUpdate,
      intervalMs: 1000,
      now: () => NOW,
      ...extra,
    });
    return { s, probe, onUpdate };
  }

  afterEach(() => {
    vi.useRealTimers();
  });

  it('opens the panel on the records when "Finish setting up" is pressed at rest', async () => {
    const rows = [{ type: 'TXT' as const, name: '_x.www', value: 'token' }];
    let status: CdnStatus = 'disabled';
    const { s } = session([CONNECTED], { cdn: async () => hosted(status, { rows }) });
    s.start();
    await vi.waitFor(() => expect(s.panel(CTX).quietLink).toBe('Finish setting up acceleration'));
    expect(s.panel(CTX).resting).toBe(true);

    const pressed = s.finishSetup(async () => { status = 'pending_dcv'; return true; });
    expect(s.panel(CTX).quietBusy).toBe(true);
    await pressed;
    await vi.waitFor(() => expect(s.panel(CTX).records?.rows).toEqual(rows));
    expect(s.panel(CTX).resting).toBe(false);
    s.stop();
  });

  it('says the domain reached the site once a probe finds the records and the page answers', async () => {
    const { s } = session([CONNECTED]);
    expect(s.reached).toBe(false);
    s.start();
    await vi.waitFor(() => expect(s.reached).toBe(true));
    s.stop();
  });

  it('says why a press came to nothing and keeps the link', async () => {
    const { s } = session([CONNECTED], { cdn: async () => hosted('disabled') });
    s.start();
    await vi.waitFor(() => expect(s.panel(CTX).quietLink).toBeDefined());
    await s.finishSetup(async () => false);
    expect(s.panel(CTX)).toMatchObject({ quietLink: 'Finish setting up acceleration', quietBusy: false, quietError: "Couldn't start. Try again later." });
    s.stop();
  });

  // ---- the CDN status, which no local probe can see -----------------------

  it('reports acceleration from seta, because the hostname is not in the user\'s zone', async () => {
    vi.useFakeTimers();
    // Even watched from Connecting through to done, acceleration rests the
    // moment it lands: the edge is the default finish, so the fact shows in
    // the resting hover rather than as a standing pill word.
    const { s } = session([CONNECTING, CONNECTED], { cdn: async () => hosted('active') });
    s.start();
    await vi.advanceTimersByTimeAsync(1000);
    const panel = s.panel(CTX);
    expect(panel.resting).toBe(true);
    expect(panel.state?.label).toBe('Live');
    expect(panel.hover).toContain('Served from the edge');
    s.stop();
  });

  // ---- seeding from the persisted observation -----------------------------

  it('opens at rest when seeded from a persisted settled observation, before any probe runs', () => {
    const { s, probe } = session([CONNECTED], {
      seed: { checkedAt: Math.floor(NOW / 1000) - 3600, cdnStatus: 'active' as const },
    });
    const panel = s.panel(CTX);
    expect(probe).not.toHaveBeenCalled();
    expect(panel.resting).toBe(true);
    expect(panel.state?.label).toBe('Live');
    // The stamp is the persisted check's, honestly older — not a fresh claim.
    expect(panel.hover).toBe('Served from the edge · checked 1 hour ago');
  });

  it('transitions to warn when the revalidating probe contradicts the seed twice', async () => {
    vi.useFakeTimers();
    const { s } = session([reading({ answering: false })], {
      seed: { checkedAt: Math.floor(NOW / 1000) - 3600, cdnStatus: null },
    });
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    // The first contrary reading is held: the seeded Live panel does not move.
    expect(s.panel(CTX).state).toEqual({ tone: 'ok', label: 'Live' });
    await vi.advanceTimersByTimeAsync(1000);
    expect(s.panel(CTX).state).toEqual({ tone: 'warn', label: 'Not reachable' });
    s.stop();
  });

  it('keeps the settled pill at rest when the revalidating probe is inconclusive', async () => {
    // The exact bug: offline (or a resolver hiccup) makes `probe_domain`
    // return a real, unsettled-LOOKING reading — every record could not be
    // checked. It must not flip a domain that has worked for months into
    // "Connecting" purely because the network was briefly down.
    vi.useFakeTimers();
    const inconclusive: ProbeReading = {
      host: HOST,
      records: [
        { status: 'inconclusive', expected: { record_type: 'A', name: '@', value: '45.76.13.224' } },
      ],
      https: { kind: 'skipped' },
      checked_at: Math.floor(NOW / 1000),
    };
    const { s } = session([inconclusive], {
      seed: { checkedAt: Math.floor(NOW / 1000) - 3600, cdnStatus: 'active' as const },
    });
    s.start();
    await vi.advanceTimersByTimeAsync(0);

    const panel = s.panel(CTX);
    expect(panel.resting).toBe(true);
    expect(panel.state).toEqual({ tone: 'ok', label: 'Live' });
    s.stop();
  });

  it('seeds only from a settled observation, converting the ISO stamp to unix seconds', () => {
    expect(seedFromConfig(null)).toBeUndefined();
    expect(
      seedFromConfig({ dns_configured: false, dns_configured_at: '2026-01-01T00:00:00Z' }),
    ).toBeUndefined();
    expect(
      seedFromConfig({
        dns_configured: true,
        dns_configured_at: '2026-01-01T00:00:00Z',
        cdn_status: 'active',
      }),
    ).toEqual({ checkedAt: Date.parse('2026-01-01T00:00:00Z') / 1000, cdnStatus: 'active' });
    // A status word this build does not know reads as "nothing to report".
    expect(
      seedFromConfig({
        dns_configured: true,
        dns_configured_at: '2026-01-01T00:00:00Z',
        cdn_status: 'brand-new-word',
      }),
    ).toMatchObject({ cdnStatus: null });
  });

  // ---- discovery: who hosts the zone, asked once --------------------------

  const DISCOVERED = {
    display_name: 'GoDaddy',
    control_panel_url: 'https://dcc.godaddy.com/manage/example.com/dns',
    nameservers: ['ns53.domaincontrol.com'],
  };
  const RECORDS = { rows: [{ type: 'A' as const, name: '@', value: '45.76.13.224' }] };

  it('names the DNS host once discovery lands', async () => {
    vi.useFakeTimers();
    const { s } = session([CONNECTING], { provider: async () => DISCOVERED });
    s.start();
    await vi.advanceTimersByTimeAsync(0);

    const records = s.panel(CTX).records!;
    expect(records.provider).toBe('GoDaddy');
    expect(records.autoSetupUrl).toBeUndefined();
    s.stop();
  });

  it('offers one-click setup on the beat seta first has a link', async () => {
    vi.useFakeTimers();
    // seta has no link until the domain is linked and its hostname exists,
    // which happens after the panel opened.
    const SIGNED = 'https://dcc.godaddy.com/v2/apply?domain=example.com&sig=abc';
    const answers: Array<string | null | undefined> = [null, SIGNED, undefined, null];
    const setupLink = vi.fn(async () => answers.shift());
    const { s } = session([CONNECTING], { provider: async () => DISCOVERED, setupLink });
    const url = () => s.panel(CTX).records!.autoSetupUrl;
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(url()).toBeUndefined();

    await vi.advanceTimersByTimeAsync(1000);
    expect(url()).toBe(SIGNED);

    // seta gave no answer: the link stays.
    await vi.advanceTimersByTimeAsync(1000);
    expect(url()).toBe(SIGNED);

    // seta says there is none now (the folder moved to another host, or the
    // hostname was deleted): the button goes.
    await vi.advanceTimersByTimeAsync(1000);
    expect(setupLink).toHaveBeenCalledTimes(4);
    expect(url()).toBeUndefined();
    s.stop();
  });

  it('does not ask seta for a link once the domain has settled', async () => {
    vi.useFakeTimers();
    // A settled domain draws no records, and each ask costs seta a Cloudflare
    // read and two outside requests.
    const setupLink = vi.fn(async () => null);
    const { s, probe } = session([CONNECTING, CONNECTED], { setupLink, cdn: async () => hosted('validating') });
    s.start();
    await vi.advanceTimersByTimeAsync(3000);
    expect(probe).toHaveBeenCalledTimes(4);
    expect(setupLink).toHaveBeenCalledTimes(2);
    s.stop();
  });

  it('does not make the pill wait for the link', async () => {
    vi.useFakeTimers();
    const setupLink = vi.fn(() => new Promise<null>(() => {}));
    const { s, onUpdate } = session([CONNECTING], { setupLink });
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(onUpdate).toHaveBeenCalled();
    expect(s.panel(CTX).state).toBeDefined();
    s.stop();
  });

  it('asks who hosts the zone once, not on every probe', async () => {
    vi.useFakeTimers();
    // Nameservers do not change while somebody watches a panel, and the lookup
    // costs a DNS query plus a round trip to a third party.
    const provider = vi.fn(async () => DISCOVERED);
    const { s } = session([CONNECTING], { provider });
    s.start();
    await vi.advanceTimersByTimeAsync(5000);
    expect(provider).toHaveBeenCalledTimes(1);
    s.stop();
  });

  it('lists the records the probe looked for, and none before it has looked', async () => {
    vi.useFakeTimers();
    const blog: ProbeReading = {
      host: 'blog.example.com',
      zone: 'example.com',
      records: [{ status: 'missing', expected: { record_type: 'CNAME', name: 'blog', value: 'owner.github.io' } }],
      https: { kind: 'skipped' },
      checked_at: Math.floor(NOW / 1000),
    };
    const noZone: ProbeReading = { ...blog, zone: null, records: [] };
    const { s } = session([noZone, blog], { host: blog.host, cdn: undefined });
    const panel = () => s.panel({ subdomain: null, deployMethod: 'github' });
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    // No resolver could say which zone the name is in: still looking.
    expect(panel()).toMatchObject({ state: { label: 'Checking' } });
    expect(panel().records).toBeUndefined();

    await vi.advanceTimersByTimeAsync(1000);
    expect(panel().records).toEqual({ rows: [{ type: 'CNAME', name: 'blog', value: 'owner.github.io' }] });
    s.stop();
  });

  it('still shows the records when discovery cannot answer', async () => {
    vi.useFakeTimers();
    // Without it the heading falls back to "wherever example.com's nameservers
    // point" and the user copies by hand — which is what happens today.
    const { s } = session([CONNECTING], {
      provider: async () => {
        throw new Error('offline');
      },
    });
    s.start();
    await vi.advanceTimersByTimeAsync(0);

    const records = s.panel(CTX).records!;
    expect(records.rows).toEqual(RECORDS.rows);
    expect(records.provider).toBeUndefined();
    s.stop();
  });

  it('keeps polling after Connected while Cloudflare is still working', async () => {
    vi.useFakeTimers();
    // Connected alone would have stopped the cadence. The hostname going active
    // is exactly what the next tick exists to catch, so it must not.
    const { s, probe } = session([CONNECTED], { cdn: async () => hosted('validating') });
    s.start();
    await vi.advanceTimersByTimeAsync(1000);
    expect(probe).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(1000);
    expect(probe).toHaveBeenCalledTimes(3);
    s.stop();
  });

  it('stops once acceleration has landed as well', async () => {
    vi.useFakeTimers();
    const { s, probe } = session([CONNECTED], { cdn: async () => hosted('active') });
    s.start();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(probe).toHaveBeenCalledTimes(1);
    s.stop();
  });

  it('treats an unreadable CDN status as nothing to report, never as a failure', async () => {
    // A site moss does not serve has no Cloudflare hostname and never will, so
    // a failed read and "there isn't one" mean the same thing to the panel.
    const { s, onUpdate } = session([CONNECTED], {
      cdn: async () => {
        throw new Error('offline');
      },
    });
    s.start();
    await vi.waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(s.panel(CTX).state?.tone).not.toBe('warn');
    s.stop();
  });

  it('says the least that is true before the first reading lands', () => {
    const { s } = session([CONNECTED]);
    expect(s.panel(CTX).state).toEqual({ tone: 'pending', label: 'Checking' });
    s.stop();
  });

  it('rests at Live when the panel opens on a domain that already settled', async () => {
    const { s, onUpdate } = session([CONNECTED]);
    s.start();
    await vi.waitFor(() => expect(onUpdate).toHaveBeenCalled());

    const panel = s.panel(CTX);
    expect(panel.resting).toBe(true);
    expect(panel.state).toEqual({ tone: 'ok', label: 'Live' });
    s.stop();
  });

  it('does not rest when it settles under observation — the awaited word is shown', async () => {
    vi.useFakeTimers();
    const { s, onUpdate } = session([CONNECTING, CONNECTED]);
    s.start();
    await vi.waitFor(() => expect(onUpdate).toHaveBeenCalledTimes(1));
    expect(s.panel(CTX).state?.label).toBe('Connecting');

    await vi.advanceTimersByTimeAsync(1000);
    const panel = s.panel(CTX);
    expect(panel.resting).toBe(false);
    expect(panel.state?.label).toBe('Connected');
    s.stop();
  });

  it('polls while something is happening and stops once it settles', async () => {
    vi.useFakeTimers();
    const { s, probe } = session([CONNECTING, CONNECTING, CONNECTED]);
    s.start();
    await vi.advanceTimersByTimeAsync(1000);
    expect(probe).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(1000);
    expect(probe).toHaveBeenCalledTimes(3);

    // Settled: nothing left to watch.
    await vi.advanceTimersByTimeAsync(10_000);
    expect(probe).toHaveBeenCalledTimes(3);
    s.stop();
  });

  it('re-probes on demand — the freshness stamp is the recheck control', async () => {
    const { s, probe } = session([CONNECTED]);
    s.start();
    await vi.waitFor(() => expect(probe).toHaveBeenCalledTimes(1));

    s.recheck();
    await vi.waitFor(() => expect(probe).toHaveBeenCalledTimes(2));
    s.stop();
  });

  it('keeps the last reading when the probe cannot run at all', async () => {
    vi.useFakeTimers();
    const { s } = session([CONNECTING, null]);
    s.start();
    await vi.advanceTimersByTimeAsync(1000);
    // An unreachable resolver is an observation, not an error: the panel still
    // describes what was last seen rather than falling back to nothing.
    expect(s.panel(CTX).ledger).toBeDefined();
    s.stop();
  });

  it('will not say a domain is wrong before patience runs out', async () => {
    const { s, onUpdate } = session([reading({ mismatched: true, answering: false })]);
    s.start();
    await vi.waitFor(() => expect(onUpdate).toHaveBeenCalled());

    const oneMinuteAgo = new Date(NOW - 60_000).toISOString();
    expect(s.panel({ ...CTX, linkedAt: oneMinuteAgo }).state?.label).toBe('Connecting');

    const twoDaysAgo = new Date(NOW - 48 * 60 * 60 * 1000).toISOString();
    expect(s.panel({ ...CTX, linkedAt: twoDaysAgo }).state).toEqual({
      tone: 'warn',
      label: 'Not connected',
    });
    s.stop();
  });

  // ---- a recheck never discards what is known ------------------------------

  it('keeps a Live panel byte-identical through one flaky reading and back', async () => {
    vi.useFakeTimers();
    const flaky = reading({ answering: false });
    const { s } = session([CONNECTED, flaky, CONNECTED]);
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    const live = s.panel(CTX);
    expect(live.resting).toBe(true);

    s.recheck();
    await vi.advanceTimersByTimeAsync(0);
    // The flaky reading is in: nothing diagnostic appears.
    const held = s.panel(CTX);
    expect(held).toEqual(live);
    expect(held.ledger).toBeUndefined();
    expect(held.records).toBeUndefined();

    await vi.advanceTimersByTimeAsync(1000);
    expect(s.panel(CTX)).toEqual(live);
    s.stop();
  });

  it('shows the steps and the records once a failure holds across two readings', async () => {
    vi.useFakeTimers();
    const down = reading({ found: false, answering: false });
    const { s } = session([CONNECTED, down]);
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    s.recheck();
    await vi.advanceTimersByTimeAsync(0);
    expect(s.panel(CTX).ledger).toBeUndefined();

    await vi.advanceTimersByTimeAsync(1000);
    const panel = s.panel(CTX);
    expect(panel.ledger).toBeDefined();
    expect(panel.records?.rows).toHaveLength(1);
    s.stop();
  });

  it('drops the diagnostics again when a later check comes back good', async () => {
    vi.useFakeTimers();
    const down = reading({ found: false, answering: false });
    const { s } = session([CONNECTED, down, down, CONNECTED]);
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    s.recheck();
    await vi.advanceTimersByTimeAsync(1000);
    expect(s.panel(CTX).ledger).toBeDefined();

    await vi.advanceTimersByTimeAsync(1000);
    const panel = s.panel(CTX);
    expect(panel.resting).toBe(true);
    expect(panel.ledger).toBeUndefined();
    s.stop();
  });

  it('marks a check in flight without changing the resting panel', async () => {
    vi.useFakeTimers();
    let release!: (r: ProbeReading) => void;
    const probe = vi
      .fn<() => Promise<ProbeReading | null>>()
      .mockResolvedValueOnce(CONNECTED)
      .mockImplementationOnce(() => new Promise((r) => (release = r)));
    const s = new DomainProbeSession({ host: HOST, probe, onUpdate: vi.fn(), now: () => NOW });
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    const before = s.panel(CTX);
    s.recheck();
    await vi.advanceTimersByTimeAsync(0);
    const during = s.panel(CTX);
    expect(during.state).toEqual(before.state);
    expect(during.hover).toContain('checking…');
    release(CONNECTED);
    await vi.advanceTimersByTimeAsync(0);
    expect(s.panel(CTX)).toEqual(before);
    s.stop();
  });

  it('keeps acceleration when a later CDN read fails', async () => {
    vi.useFakeTimers();
    const cdn = vi.fn<() => Promise<HostedReading | null>>().mockResolvedValueOnce(hosted('active')).mockResolvedValue(null);
    const { s } = session([CONNECTED], { cdn });
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    const before = s.panel(CTX);
    s.recheck();
    await vi.advanceTimersByTimeAsync(0);
    expect(cdn).toHaveBeenCalledTimes(2);
    expect(s.panel(CTX)).toEqual(before);
    expect(before.quietLink).toBeUndefined();
    s.stop();
  });

  it('stops for good — a stopped session neither probes nor reschedules', async () => {
    vi.useFakeTimers();
    const { s, probe } = session([CONNECTING]);
    s.start();
    await vi.advanceTimersByTimeAsync(0);
    s.stop();
    s.recheck();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(probe).toHaveBeenCalledTimes(1);
  });
});

describe('DomainPanelController — stable updates', () => {
  afterEach(() => { document.body.innerHTML = ''; });

  it('keeps the input, draft and selection while Escape uses the latest committed value', () => {
    const { slot, ctl, props } = mount();
    ctl.render({ panel: BUSY, pillValue: 'first.example' });
    const input = slot.querySelector('input')!;
    input.focus();
    input.value = 'draft.example';
    input.setSelectionRange(2, 5);
    ctl.render({ panel: RESTING, pillValue: 'next.example' });
    expect(slot.querySelector('input')).toBe(input);
    expect(document.activeElement).toBe(input);
    expect(input.value).toBe('draft.example');
    expect([input.selectionStart, input.selectionEnd]).toEqual([2, 5]);
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(input.value).toBe('next.example');
    expect(props.onEscape).toHaveBeenCalledTimes(1);
    ctl.destroy();
  });

  it('updates only the stamp text when a probe starts, preserving the focused control and records', () => {
    const { slot, ctl } = mount();
    ctl.render({ panel: BUSY, pillValue: 'example.com' });
    const stamp = slot.querySelector<HTMLButtonElement>('.moss-domain-stamp')!;
    const records = slot.querySelector('.moss-domain-dns');
    stamp.focus();
    ctl.render({ panel: { ...BUSY, stamp: 'checking…' }, pillValue: 'example.com' });
    expect(slot.querySelector('.moss-domain-stamp')).toBe(stamp);
    expect(slot.querySelector('.moss-domain-dns')).toBe(records);
    expect(document.activeElement).toBe(stamp);
    expect(stamp.textContent).toBe('checking…');
    ctl.destroy();
  });
});
