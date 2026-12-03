/**
 * From observations to the panel the user reads.
 *
 * Two inputs, and the split between them is deliberate:
 *
 *  - the **probe**, run locally against the deploy target's own records, which
 *    answers "does the domain point here, and does it answer" for every
 *    deployer alike;
 *  - **`cdnStatus`** from seta, the one thing only the server can see, because
 *    it is moss's own Cloudflare hostname.
 *
 * Everything else here is presentation of those two.
 *
 * ## The vocabulary, and why it changes halfway
 *
 * DURING SETUP the user tracks exactly two states — `Connected` (the domain
 * reaches the site over HTTPS) and accelerated (plus `www` is served from
 * the edge). Connected is the floor and is a complete, correct setup on its
 * own; acceleration is the default finish, not an upsell — which is why the
 * pill never wears "Accelerated" as a standing word: the moment the edge
 * takes over, the panel rests at `Live` and the fact moves to the resting
 * hover.
 *
 * AFTERWARDS NEITHER WORD SURVIVES. They answer "did my configuration land?",
 * a question that expires. Days later the only live question is "is my site
 * up?", so a settled panel reads `Live` and nothing more, and the setup facts
 * move to the dot's tooltip. The distinction that still matters is already
 * carried by the thing that is actionable: a domain without acceleration shows
 * "Finish setting up acceleration", and that link's presence IS the fact.
 *
 * `Live` obliges the poll to stand behind it — a green dot beside a dead site
 * is a far worse lie than a stale setup word — which is what buys the
 * `Not reachable` state.
 *
 * ## Two axes, not one
 *
 * Who WRITES the records (moss for a purchased domain, the user for a brought
 * one) decides only whether the instruction block renders. Who SERVES the site
 * (`deploy_method`) decides which states EXIST: `moss` gets Connected then
 * Accelerated; anything else makes Connected terminal, and the acceleration
 * affordance is **absent, not disabled** — a CF-for-SaaS hostname aimed at
 * `sites.mosspub.com` could never validate against a zone whose `www` points
 * at GitHub.
 *
 * ## Skip is a state, not a fork
 *
 * There is no `skipped` flag anywhere, on purpose. "Skip for now" and "never
 * pasted them" are indistinguishable from outside, so they converge on one
 * quiet place: the hostname exists, `www` is not validated, the records are
 * collapsed, and a single subtle link leads back in. Nothing warns, because
 * the floor is intact.
 */

import type { DomainPanel, Step, Tone, RecordsModel, CaptionModel } from './types';
import { freshnessLabel } from './stamp';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

/**
 * The record verdicts, as the probe reports them. Mirrors the Rust enum.
 *
 * `inconclusive` means the resolver could not even be asked — a transport
 * failure, not an answer. It is not a fourth degree of "wrong": see
 * `isInconclusive`, which is what actually decides whether a reading carrying
 * it may move the pill.
 */
export type VerdictStatus = 'found' | 'missing' | 'mismatched' | 'inconclusive';

export interface ProbeRecord {
  status: VerdictStatus;
  expected: { record_type: string; name: string; value: string };
  actual?: string[];
}

export interface ProbeReading {
  host: string;
  records: ProbeRecord[];
  /**
   * Mirrors the Rust `HttpsVerdict`. `certificate_rejected` and
   * `server_error` are read the same as `silent` by everything in this
   * module today — neither is `answered`, so `answering()`/`settled()` treat
   * them as not-connected — but the TYPE carries the real distinction the
   * backend makes so a future caller doesn't have to fall back to `silent`.
   */
  https:
    | { kind: 'answered'; status: number }
    | { kind: 'certificate_rejected'; reason: string }
    | { kind: 'server_error'; status: number }
    | { kind: 'silent'; reason: string }
    | { kind: 'skipped' };
  /** UNIX SECONDS — this comes straight from the Rust probe. */
  checked_at: number;
}

/** seta's view of moss's own Cloudflare hostname. */
export type CdnStatus = 'disabled' | 'pending_dcv' | 'validating' | 'active' | 'failed';

export interface MachineInput {
  /** The custom domain. Absent means there is nothing to describe. */
  domain: string | null;
  /** The always-available fallback address, e.g. `example.mosspub.com`. */
  subdomain: string | null;
  /** `[deployment].deploy_method`. Anything but `moss` makes Connected terminal. */
  deployMethod: string | null;
  probe: ProbeReading | null;
  /** `null` when moss does not serve this site, or before a hostname exists. */
  cdnStatus: CdnStatus | null;
  /** The records the user still has to add, if any. Absent = nothing to show. */
  records?: RecordsModel;
  /**
   * Did this session WATCH the state settle?
   *
   * This is how "no longer news" is decided, and it needs no persisted field
   * and no arbitrary window: if the panel opened on an already-terminal state,
   * the user is not asking whether their configuration landed — they are
   * asking whether the site is up. If it settled while they watched, the word
   * they were waiting for is shown — except Accelerated, which rests the
   * moment it lands: the edge taking over changes nothing the user must act
   * on, so the resting hover carries the fact instead of a standing pill.
   * That is exactly the distinction "a settled state rests" is drawing.
   */
  watchedItSettle: boolean;
  /** UNIX MILLISECONDS. */
  now: number;
  /**
   * A check is in flight. The panel keeps describing the last reading; the one
   * visible change is the stamp (or the resting hover) saying "checking…", so
   * the layout cannot move.
   */
  checking?: boolean;
  /** ISO 8601, when the domain was linked — dates the first ledger step. */
  linkedAt?: string | null;
  /**
   * How long the user has been waiting without the apex resolving. Patience
   * runs out before `Not connected` may be said, because a DNS change the user
   * made a minute ago has not propagated yet and calling that "wrong" is the
   * surface's worst failure mode.
   */
  patienceExhausted?: boolean;
}

/**
 * The wire shapes, structurally. Nothing in `workflows/domain/` may import
 * `bindings.ts`, and these two adapters are why that costs nothing: the
 * conversion from what Rust returns to what this module reads happens here,
 * once, rather than at every call site in the settings section.
 */
export interface WireProbe {
  host: string;
  records: Array<{
    status: VerdictStatus;
    expected: { record_type: string; name: string; value: string };
    actual?: string[];
  }>;
  https: ProbeReading['https'];
  /** Unix seconds. `i64` crosses specta as a string. */
  checked_at: number;
}

/** `DomainProbe` → the reading `derivePanel` reads. */
export function readingFromProbe(p: WireProbe): ProbeReading {
  return {
    host: p.host,
    records: p.records.map((r) => ({
      status: r.status,
      expected: r.expected,
      ...(r.actual ? { actual: r.actual } : {}),
    })),
    https: p.https,
    checked_at: p.checked_at,
  };
}

/**
 * `DnsTarget` → the instruction block.
 *
 * One component renders any deployer's records, so this takes the record list
 * as it comes and does not interpret it: moss hosting's apex A, the GitHub
 * plugin's four Pages A records, IPFS's `_dnslink` TXT. `undefined` when there
 * is nothing to paste, which is what makes the block absent rather than empty.
 */
export function recordsFromTarget(
  target: { records: Array<{ record_type: string; name: string; value: string }> } | null,
): RecordsModel | undefined {
  if (!target?.records.length) return undefined;
  return {
    rows: target.records.map((r) => ({
      type: r.record_type as RecordsModel['rows'][number]['type'],
      name: r.name,
      value: r.value,
    })),
  };
}

/**
 * Once the edge serves `www`, the zone's `www` is a CNAME to the CDN and the
 * deployer's `A www` row is superseded — showing it would tell the user to
 * take the site off the edge. The apex row stays.
 */
export function withoutSupersededWww(records: RecordsModel | undefined): RecordsModel | undefined {
  if (!records) return records;
  const rows = records.rows.filter((r) => !(r.type === 'A' && r.name.toLowerCase() === 'www'));
  return rows.length ? { ...records, rows } : undefined;
}

/** What `discover_dns_provider` answers, in the shape this module reads. */
export interface ProviderReading {
  display_name: string | null;
  control_panel_url: string | null;
  nameservers: string[];
}

/**
 * Fold "who hosts this zone" into the instruction block.
 *
 * Discovery and the records are gathered by different things — the deployer
 * supplies WHAT to add, the `_domainconnect` lookup supplies WHERE, seta
 * supplies the signed link that has the provider add them — and this is where
 * they meet. Kept apart until here on purpose: a deployer knows
 * nothing about the user's DNS host, and the lookup knows nothing about what is
 * being published.
 *
 * The block survives with no records at all when there is a one-click apply,
 * because "sign in and approve" is a complete instruction on its own. It does
 * not survive on discovery alone: a heading naming Cloudflare over an empty
 * table tells the user where to go and nothing to do when they arrive.
 */
export function withProvider(
  records: RecordsModel | undefined,
  provider: ProviderReading | null,
  setupUrl: string | null = null,
): RecordsModel | undefined {
  if (!provider && !setupUrl) return records;
  const merged: RecordsModel = records ?? { rows: [] };
  if (!merged.rows.length && !setupUrl) return records;
  return {
    ...merged,
    ...(provider?.display_name ? { provider: provider.display_name } : {}),
    ...(provider?.control_panel_url ? { providerUrl: provider.control_panel_url } : {}),
    ...(setupUrl ? { autoSetupUrl: setupUrl } : {}),
    ...(provider?.nameservers.length ? { nameservers: provider.nameservers } : {}),
  };
}

/**
 * moss is the only deployer whose sites can be accelerated — a CF-for-SaaS
 * hostname aimed at `sites.mosspub.com` could never validate against a zone
 * whose `www` points at GitHub.
 *
 * An unset method reads as moss: that is the pre-configuration state, and moss
 * hosting is what a site gets when nobody has chosen otherwise.
 */
export function acceleratable(deployMethod: string | null): boolean {
  return deployMethod === 'moss' || deployMethod === null;
}

function answering(probe: ProbeReading): boolean {
  return probe.https.kind === 'answered';
}

function recordsComplete(probe: ProbeReading): boolean {
  return probe.records.every((r) => r.status === 'found');
}

function pointsElsewhere(probe: ProbeReading): boolean {
  return probe.records.some((r) => r.status === 'mismatched');
}

/**
 * Nothing here confirms the domain and nothing contradicts it — every record
 * that is not `found` could not even be checked. Mirrors the Rust
 * `ProbeVerdict::Inconclusive` fold (`domain::connect::probe::DomainProbe::
 * verdict`), and exists for the same reason: "could not check" is not
 * evidence, so a reading like this must never move the pill (`DomainProbeSession`,
 * `domain-panel.ts`) or overturn a settled one.
 *
 * Deliberately strict — EVERY non-found record must be `inconclusive`, not
 * just one of them. A single genuine `missing` record (a resolver reached and
 * answered "nothing here yet") is real setup progress and must still drive
 * the ledger; only a reading where every slot's resolver failed reads as
 * "learned nothing." `mismatched` alone already implies `pointsElsewhere`,
 * so a contradicted reading is never mistaken for an inconclusive one.
 */
export function isInconclusive(probe: ProbeReading): boolean {
  if (pointsElsewhere(probe)) return false;
  if (recordsComplete(probe) && answering(probe)) return false;
  return probe.records.length > 0 && probe.records.every((r) => r.status === 'inconclusive');
}

/**
 * The sentence the active ledger step carries when DNS disagrees.
 *
 * This is the whole reason the comparator carries `actual` instead of a bool.
 */
function mismatchDetail(probe: ProbeReading): string | undefined {
  const bad = probe.records.find((r) => r.status === 'mismatched' && r.actual?.length);
  if (!bad || !bad.actual?.length) return undefined;
  return `resolves to ${bad.actual.join(', ')}, expected ${bad.expected.value}`;
}

/** "1 of 5 records found" — honest about a set the user is halfway through. */
function progressDetail(probe: ProbeReading): string {
  const found = probe.records.filter((r) => r.status === 'found').length;
  const total = probe.records.length;
  if (total <= 1) return found === 0 ? 'no records found yet' : 'found';
  return `${found} of ${total} records found`;
}

/**
 * Cloudflare's own states, mapped one step each and honestly.
 *
 * These are the steps that make the wait after the records are pasted
 * bearable: there is nothing left for the user to do, the records block is
 * gone, and the only thing still moving is Cloudflare — which is exactly the
 * moment an opaque spinner reads as a hang.
 */
function accelerationSteps(cdnStatus: CdnStatus, host: string): Step[] {
  const order: Array<{ key: CdnStatus; label: string }> = [
    { key: 'pending_dcv', label: `Verifying you own ${host}` },
    { key: 'validating', label: 'Requesting certificate' },
    { key: 'active', label: 'Deploying to 300+ locations' },
  ];
  const reached = order.findIndex((s) => s.key === cdnStatus);
  return order.map((s, i) => ({
    label: s.label,
    state: i < reached ? 'done' : i === reached ? 'active' : 'waiting',
  }));
}

function caption(input: MachineInput, connected: boolean): CaptionModel | undefined {
  const { subdomain, domain } = input;
  if (!domain) return undefined;
  if (!connected) {
    // The floor caption is always present while setup is unfinished: whatever
    // else is wrong, the site has not gone anywhere.
    return subdomain
      ? { text: `Your site stays live at ${subdomain} until this finishes.`, link: subdomain }
      : undefined;
  }
  return subdomain
    ? { text: `Your site is live. Also redirects from ${subdomain}.`, link: subdomain }
    : { text: 'Your site is live.' };
}

/**
 * Reduce the observations to the one panel the Domain row draws.
 *
 * Pure, and takes `now` as a parameter, so every state is
 * reachable in a test without fake timers or a live network.
 */
export function derivePanel(input: MachineInput): DomainPanel {
  const { domain, subdomain, probe, cdnStatus } = input;

  if (!domain) {
    return { host: '', resting: false };
  }

  const canAccelerate = acceleratable(input.deployMethod);
  const records =
    canAccelerate && cdnStatus === 'active'
      ? withoutSupersededWww(input.records)
      : input.records;

  // Nothing observed yet. Assume nothing is wrong: a waiting indicator only.
  // Steps and the records table are the diagnostic surface for a finding, and
  // there is no finding yet.
  if (!probe) {
    return {
      host: domain,
      resting: false,
      state: { tone: 'pending', label: t('domain.state.checking') },
      caption: caption(input, false),
    };
  }

  const complete = recordsComplete(probe);
  const connected = complete && answering(probe);
  const accelerated = canAccelerate && cdnStatus === 'active';
  const stamp = stampLabelFor(probe, input.now, 'pending', input.checking);

  // ---- Settled, and no longer news -------------------------------------
  // Same pill row, everything beneath it dropped. Which is why the eye finds
  // the state in the same place whether or not anything is happening.
  // Accelerated rests even when it settled while the user watched: it is the
  // default finish, and "served from the edge" belongs in the hover, not in
  // standing chrome beside the deploy tab's own green dot.
  if (connected && (!input.watchedItSettle || accelerated)) {
    return {
      host: domain,
      resting: true,
      state: { tone: 'ok', label: t('domain.state.live') },
      hover: restingHover(input, accelerated, probe),
      caption: settledCaption(input, accelerated),
      // The link's presence IS the fact that acceleration is unfinished — which
      // is why no word needs to say it.
      quietLink:
        canAccelerate && !accelerated ? 'Finish setting up acceleration' : undefined,
    };
  }

  // ---- Live, and no longer answering -----------------------------------
  // The state the word "Live" obliges moss to have. The ledger returns
  // because something IS happening again, and the observation distinguishes an
  // origin outage from a DNS change — exactly what the probe separates.
  if (!connected && complete && !input.watchedItSettle) {
    return {
      host: domain,
      resting: false,
      state: { tone: 'warn', label: t('domain.state.not_reachable') },
      stamp: stampLabelFor(probe, input.now, 'warn', input.checking),
      ledger: {
        steps: [
          { label: 'Live until recently', state: 'done' },
          {
            label: `${domain} stopped answering`,
            state: 'active',
            detail: 'DNS still correct — the site did not respond over HTTPS',
          },
        ],
      },
      caption: subdomain
        ? { text: `Your site is still live at ${subdomain}.`, link: subdomain }
        : undefined,
    };
  }

  // ---- Pointing somewhere else, after patience ran out ------------------
  // The one warn state of setup, and its wording carries no "moss" so it
  // serves every deployer.
  if (pointsElsewhere(probe) && input.patienceExhausted) {
    return {
      host: domain,
      resting: false,
      state: { tone: 'warn', label: t('domain.state.not_connected') },
      stamp: stampLabelFor(probe, input.now, 'warn', input.checking),
      ledger: {
        steps: [
          { label: 'Linked to your site', state: 'done', at: shortDate(input.linkedAt) },
          {
            label: `${domain} points somewhere else`,
            state: 'active',
            detail: mismatchDetail(probe),
          },
        ],
      },
      records,
      caption: subdomain
        ? { text: `Your site is still live at ${subdomain}.`, link: subdomain }
        : undefined,
    };
  }

  // ---- Connected; acceleration continues by default ---------------------
  if (connected) {
    // A deployer moss does not serve stops here. Connected is simply where
    // this road ends, and the acceleration UI is absent rather than disabled.
    if (!canAccelerate) {
      return {
        host: domain,
        resting: false,
        state: { tone: 'ok', label: t('domain.state.connected') },
        caption: settledCaption(input, false),
      };
    }

    const steps = cdnStatus ? accelerationSteps(cdnStatus, domain) : [];
    const awaitingRecords = !!records?.rows.length;
    const ledgerSteps: Step[] = awaitingRecords
      ? [
          { label: 'Cloudflare hostname created', state: 'done' },
          { label: 'Waiting for the records below', state: 'active', detail: 'none found yet' },
          ...steps.map((s): Step => ({ ...s, state: 'waiting' })),
        ]
      : steps;

    return {
      host: domain,
      resting: false,
      // The detail is suppressed whenever a ledger is open — one elaboration of
      // the state at a time. The pill's own renderer enforces it; naming it
      // here keeps the intent visible.
      state: {
        tone: cdnStatus === 'failed' ? 'pending' : 'ok',
        label: t('domain.state.connected'),
        detail: 'finishing acceleration',
      },
      stamp,
      // An empty ledger is no ledger — emitting `{steps: []}` would draw
      // nothing but still suppress the pill's detail phrase, so the row would
      // lose "finishing acceleration" and say nothing in its place.
      ...(ledgerSteps.length ? { ledger: { steps: ledgerSteps } } : {}),
      records,
      caption: settledCaption(input, false),
      quietLink: 'Skip for now',
    };
  }

  // ---- Connecting -------------------------------------------------------
  return {
    host: domain,
    resting: false,
    state: { tone: 'pending', label: t('domain.state.connecting') },
    stamp,
    ledger: {
      steps: [
        { label: 'Linked to your site', state: 'done', at: shortDate(input.linkedAt) },
        {
          label: `Waiting for ${domain} to point here`,
          state: 'active',
          detail: pointsElsewhere(probe) ? mismatchDetail(probe) : progressDetail(probe),
        },
        { label: 'HTTPS certificate', state: 'waiting' },
      ],
    },
    records,
    caption: caption(input, false),
  };
}

/**
 * What the resting dot says on hover — where the setup facts go once they stop
 * being standing chrome.
 */
function restingHover(input: MachineInput, accelerated: boolean, probe: ProbeReading): string {
  const how = accelerated
    ? 'Served from the edge'
    : acceleratable(input.deployMethod)
      ? `Served from ${input.domain} directly`
      : 'Served by the deploy target';
  return `${how} · ${stampLabelFor(probe, input.now, 'pending', input.checking)}`;
}

/** The address line, once the domain is the address. */
function settledCaption(input: MachineInput, accelerated: boolean): CaptionModel | undefined {
  const { subdomain } = input;
  if (!input.domain) return undefined;
  // The site's config may name the domain with or without its `www`.
  const apex = input.domain.replace(/^www\./, '');
  const primary = accelerated ? `www.${apex}` : input.domain;
  const alsoFrom = [accelerated ? apex : null, subdomain].filter(Boolean).join(' and ');
  return alsoFrom
    ? { text: `${primary} · also redirects from ${alsoFrom}`, link: primary }
    : { text: primary, link: primary };
}

/**
 * The stamp's wording belongs to `stamp.ts` — it is the same sentence the
 * control renders, and two copies of it would drift.
 *
 * The one conversion this side owns: `checked_at` is UNIX **seconds** (what the
 * Rust probe returns) while `now` is milliseconds (what `Date.now()` returns).
 */
function stampLabelFor(
  probe: ProbeReading,
  now: number,
  tone: Tone = 'pending',
  checking = false,
): string {
  if (checking) return CHECKING_LABEL;
  return freshnessLabel(probe.checked_at, Math.floor(now / 1000), tone);
}

/** What the stamp says while a check is in flight; same slot, so nothing moves. */
const CHECKING_LABEL = 'checking…';

function shortDate(iso?: string | null): string | undefined {
  if (!iso) return undefined;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return undefined;
  return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}
