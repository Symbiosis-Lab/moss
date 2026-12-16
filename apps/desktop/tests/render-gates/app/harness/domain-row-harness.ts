/**
 * Harness for the Domain row render gate.
 *
 * Everything on screen here is drawn by the SHIPPED modules. The panels come
 * out of `derivePanel()` and the markup out of `DomainPanelController`, which is
 * the same composition the Deployment tab mounts — the state pill, the ledger,
 * the freshness stamp and the records table, in that order. Nothing in this
 * file writes `moss-domain-*` markup by hand.
 *
 * Hand-written markup would prove nothing here: it would assert the harness
 * against itself.
 *
 * The panels, chosen for what the spec has to measure:
 *
 *   busy    — Connecting, with a ledger whose ACTIVE step carries the probe's
 *             observation, and the instruction table under it. The tall body:
 *             this is the panel where the label could drift off the pill's line
 *             and where the rail could break under the detail-carrying step.
 *   warn    — Not connected. A second detail-carrying active step, in the tone
 *             that drops the accent ring, plus a second records table.
 *   resting — settled and accelerated: no ledger, no stamp, same pill row.
 *             Also the one-line control the baseline test measures the tall
 *             panel against.
 *   link    — the busy reading again, drawn by a live `DomainProbeSession`
 *             whose setup link comes from `setupLinkReader` over a stand-in
 *             for the `get_domain_setup_link` command. The spec changes the
 *             command's answer and watches the button.
 *   finish  — connected, acceleration not started, at rest: the link that
 *             starts it. The spec presses it and answers the start.
 *   blog, co-uk — a name inside a zone and a zone of three labels, in a folder
 *             GitHub publishes: first no resolver can name the zone, then
 *             `answerZones` gives the reading.
 *
 * Bundled to an IIFE by `domain-row.spec.ts` (esbuild, no dev server) and
 * mounted against the real tokens, primitives and app stylesheet.
 */

import { derivePanel, type MachineInput } from '../../../../app/workflows/domain/state-machine';
import { DomainPanelController, DomainProbeSession, setupLinkReader } from '../../../../app/settings/sections/deployment/domain-panel';
import { domainMenuEntries } from '../../../../app/settings/sections/deployment/domain-menu';
import { openCtxMenu } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import type { HostedReading } from '../../../../app/workflows/domain/state-machine';
import type { RecordsModel } from '../../../../app/workflows/domain/types';

const SERVER_IP = '203.0.113.24';
const SAAS_TARGET = 'sites.mosspub.com';
const DCV_TARGET = 'a7f3c9e1b2.dcv.cloudflare.com';
const DOMAIN = 'example.com';
/** The longest label DNS allows. */
const LONG_NAME = `${'a-long-name-'.repeat(5)}abc.example`;
const SUBDOMAIN = 'example.mosspub.com';

/** Fixed clock: every stamp and date on screen is deterministic. */
const NOW_MS = Date.UTC(2026, 7, 12, 15, 4, 0);
const NOW_SEC = Math.floor(NOW_MS / 1000);

/**
 * Three rows on purpose. Two of the names are short enough to stay bare text
 * (`@`, `www`) and one is not, so a chip and its bare-text neighbour are in the
 * same table — which is the contrast the spec measures.
 */
const RECORDS: RecordsModel = {
  provider: 'Cloudflare',
  rows: [
    { type: 'A', name: '@', value: SERVER_IP },
    { type: 'CNAME', name: 'www', value: SAAS_TARGET },
    { type: 'CNAME', name: '_acme-challenge.www', value: DCV_TARGET },
  ],
};

const base: MachineInput = {
  domain: DOMAIN,
  subdomain: SUBDOMAIN,
  deployMethod: 'moss',
  probe: null,
  cdnStatus: null,
  watchedItSettle: true,
  now: NOW_MS,
  linkedAt: '2026-08-09T14:41:00Z',
};

const expect_ = (record_type: string, name: string, value: string) => ({ record_type, name, value });

/** Connecting: one record in, two still missing, nothing answering yet. */
const BUSY: MachineInput = {
  ...base,
  records: RECORDS,
  probe: {
    host: DOMAIN,
    records: [
      { status: 'found', expected: expect_('A', '@', SERVER_IP) },
      { status: 'missing', expected: expect_('CNAME', 'www', SAAS_TARGET) },
      { status: 'missing', expected: expect_('CNAME', '_acme-challenge.www', DCV_TARGET) },
    ],
    https: { kind: 'silent', reason: 'connection refused' },
    checked_at: NOW_SEC - 30,
  },
};

/** The apex points at somebody else, and patience has run out. */
const WARN: MachineInput = {
  ...base,
  records: RECORDS,
  patienceExhausted: true,
  probe: {
    host: DOMAIN,
    records: [
      { status: 'mismatched', expected: expect_('A', '@', SERVER_IP), actual: ['203.0.113.9'] },
      { status: 'missing', expected: expect_('CNAME', 'www', SAAS_TARGET) },
    ],
    https: { kind: 'silent', reason: 'connection refused' },
    checked_at: NOW_SEC - 90,
  },
};

/** Everything resolves, the site answers, the edge hostname is live. */
const RESTING: MachineInput = {
  ...base,
  cdnStatus: 'active',
  watchedItSettle: false,
  probe: {
    host: DOMAIN,
    records: [
      { status: 'found', expected: expect_('A', '@', SERVER_IP) },
      { status: 'found', expected: expect_('CNAME', 'www', SAAS_TARGET) },
    ],
    https: { kind: 'answered', status: 200 },
    checked_at: NOW_SEC - 240,
  },
};

const PANELS: Array<{ name: string; input: MachineInput }> = [
  { name: 'busy', input: BUSY },
  { name: 'warn', input: WARN },
  { name: 'resting', input: RESTING },
];

/**
 * The field skeleton the Deployment tab builds around the slot
 * (`deployment.ts` → `renderSection`): an info grid, an inline field carrying
 * `data-field="domain"`, its label, and the body slot the controller paints.
 * The baseline rules key off exactly these selectors, so the gate is only
 * measuring the real cascade if it reproduces them.
 */
function mountPanel(name: string, onQuietLink: () => void = () => {}): DomainPanelController {
  const grid = document.createElement('div');
  grid.className = 'moss-info-grid';
  grid.setAttribute('data-panel', name);

  const field = document.createElement('div');
  field.className = 'moss-field moss-field--inline';
  field.setAttribute('data-field', 'domain');

  const label = document.createElement('span');
  label.className = 'moss-label';
  label.textContent = 'Domain';

  const body = document.createElement('div');
  body.className = 'moss-field-body';
  body.setAttribute('data-slot', 'domain-body');

  field.appendChild(label);
  field.appendChild(body);
  grid.appendChild(field);
  document.body.appendChild(grid);

  return new DomainPanelController(body, {
    ariaLabel: 'Custom domain',
    placeholder: 'Search for a domain',
    onOpen: () => {},
    onInput: () => {},
    onEscape: () => {},
    openUrl: () => {},
    copy: () => {},
    onQuietLink,
  });
}

/** Page chrome only — `.moss-app` paints the background in the real shell. */
const PAGE_CSS = `
  html, body {
    margin: 0;
    height: auto;
    overflow: visible;
    background: var(--moss-color-bg);
    color: var(--moss-color-text);
    font-family: var(--moss-font-body);
  }
  body { display: grid; gap: 32px; padding: 24px; max-width: 720px; }
`;

const style = document.createElement('style');
style.textContent = PAGE_CSS;
document.head.appendChild(style);

for (const { name, input } of PANELS) {
  const panel = derivePanel(input);
  mountPanel(name).render({ panel, pillValue: panel.host });
}

// Live with the site's status after the word: `published` at the Settings
// panel's narrow width (the stable-layout harness's 540 px less its padding),
// `published-wide` at 840 px, past the page's 720 px cap, so the line has room
// in any engine's fallback font (Linux's are wider than macOS's).
for (const [name, width] of [['published', '508px'], ['published-wide', '840px']] as const) {
  const panel = derivePanel(RESTING);
  const controller = mountPanel(name);
  document.querySelector<HTMLElement>(`[data-panel="${name}"]`)!.style.width = width;
  controller.render({ panel, pillValue: panel.host, status: { text: 'Updated 3 days ago', warn: 'Publish failed' } });
}

export type SetupLinkAnswer = { status: 'ok'; data: string | null } | { status: 'error'; error: string };

/** What the spec can ask of the page. */
export interface HarnessWindow {
  answerSetupLink(next: SetupLinkAnswer): Promise<void>;
  /** Whether the pressed start began. */
  answerStart(started: boolean): void;
  /** From here on the probe can name the zones; resolves once it has. */
  answerZones(): Promise<void>;
}

/**
 * The `link` panel. `answerSetupLink` sets what the command says, takes
 * another reading, and resolves once the session has had that answer, so the
 * spec never measures the paint before it.
 */
{
  const controller = mountPanel('link');
  let answer: SetupLinkAnswer = { status: 'ok', data: null };
  let asked = (): void => {};
  const session = new DomainProbeSession({
    host: DOMAIN,
    probe: async () => BUSY.probe,
    cdn: async (): Promise<HostedReading> => ({ cdnStatus: 'pending_dcv', managed: false, rows: RECORDS.rows }),
    setupLink: setupLinkReader(async () => {
      asked();
      return answer;
    }),
    now: () => NOW_MS,
    onUpdate: () => {
      const panel = session.panel({
        subdomain: SUBDOMAIN,
        deployMethod: 'moss',
      });
      controller.render({ panel, pillValue: panel.host });
    },
  });
  session.start();

  (window as unknown as HarnessWindow).answerSetupLink = async (next) => {
    answer = next;
    const heard = new Promise<void>((resolve) => (asked = resolve));
    session.recheck();
    await heard;
    await new Promise((resolve) => setTimeout(resolve));
  };
}

{
  let answerStart: (started: boolean) => void = () => {};
  const controller = mountPanel('finish', () => {
    void session.finishSetup(() => new Promise((resolve) => (answerStart = resolve)));
  });
  const session = new DomainProbeSession({
    host: DOMAIN,
    probe: async () => RESTING.probe,
    cdn: async (): Promise<HostedReading> => ({ cdnStatus: 'disabled', managed: false, rows: RECORDS.rows }),
    now: () => NOW_MS,
    onUpdate: () => {
      const panel = session.panel({ subdomain: SUBDOMAIN, deployMethod: 'moss' });
      controller.render({ panel, pillValue: panel.host });
    },
  });
  session.start();
  (window as unknown as HarnessWindow).answerStart = (started) => answerStart(started);
}

{
  const pages = 'owner.github.io';
  const sessions = [
    { name: 'blog', host: 'blog.example.com', zone: DOMAIN, expected: [expect_('CNAME', 'blog', pages)] },
    {
      name: 'co-uk',
      host: 'example.co.uk',
      zone: 'example.co.uk',
      expected: [expect_('A', '@', '185.199.108.153'), expect_('CNAME', 'www', pages)],
    },
  ].map(({ name, host, zone, expected }) => {
    const controller = mountPanel(name);
    let known = false;
    const session = new DomainProbeSession({
      host,
      probe: async () => ({
        host,
        zone: known ? zone : null,
        records: known ? expected.map((e) => ({ status: 'missing' as const, expected: e })) : [],
        https: { kind: 'skipped' },
        checked_at: NOW_SEC,
      }),
      now: () => NOW_MS,
      onUpdate: () => {
        const panel = session.panel({ subdomain: null, deployMethod: 'github' });
        controller.render({ panel, pillValue: panel.host });
      },
    });
    session.start();
    return { session, know: () => (known = true) };
  });
  (window as unknown as HarnessWindow).answerZones = async () => {
    for (const { session, know } of sessions) {
      know();
      session.recheck();
    }
    await new Promise((resolve) => setTimeout(resolve));
  };
}

/**
 * Open the SHIPPED picker menu under the first panel's search box, with a name
 * as long as a menu row has to take: the first row offers to connect it.
 */
(window as unknown as { openPickerMenu(): void }).openPickerMenu = () => {
  const anchor = document.querySelector<HTMLElement>('[data-action="domain-combo"]')!;
  openCtxMenu({
    entries: domainMenuEntries({
      owned: [],
      ownedTotal: 0,
      ctx: { currentHost: null, currentSiteId: null },
      search: {
        kind: 'done',
        query: LONG_NAME,
        exactMatch: null,
        results: [{ domain: LONG_NAME, available: false, price: null, currency: null, isLookup: true }],
      },
      emailVerified: false,
      onUseOwned() {}, onPurchase() {}, onConnect() {}, onRetry() {}, onVerifyEmail() {},
    }),
    className: 'ctx-menu--list ctx-menu--wrap',
    position: { kind: 'below', anchor },
  });
};
