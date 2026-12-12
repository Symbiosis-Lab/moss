/**
 * The Domain row's body — one controller over the whole slot.
 *
 * WHAT IT DRAWS, IN ORDER. The pill row (the search input with the state
 * riding beside it on the same line), then the ledger with the freshness stamp
 * footing it, then the records the user has to add, then the caption, then the
 * quiet link. Every one of those pieces is rendered by a module in
 * `workflows/domain/` — this file composes them and owns the DOM events. The
 * shape it composes is `DomainPanel`, produced by `workflows/domain/state-machine.ts`.
 *
 * A SETTLED STATE RESTS. `panel.resting` drops the ledger, the stamp and the
 * records: the same pill row, with nothing subordinate under it. The caption
 * stays, because "your site is live at X" is an address, not news about a
 * configuration. The quiet link stays too — see the note on `render()`.
 *
 * THE COMBOBOX IS NOT THIS MODULE'S BUSINESS. The `<input data-action=
 * "domain-combo">` keeps the markup, ARIA and wrapper (`[data-slot=
 * "domain-combo-wrap"]`, which the section anchors its menu to). The wrap is
 * also `.moss-domain-pill-row`, so the state pill sits beside the input rather
 * than under it.
 *
 * COMMANDS ARRIVE BY INJECTION. Same rule as `host-row.ts`: opening a URL and
 * writing the clipboard are the caller's, so this file imports neither
 * `bindings.ts` nor `@tauri-apps/*` and stays testable in jsdom.
 *
 * WHAT FEEDS IT lives here too — `DomainProbeSession`, the local probe's
 * cadence and the two facts a single reading cannot carry (has the user been
 * watching, and has patience run out). It is the same injection rule: the
 * probe arrives as a function. It is the only source of domain state — two
 * answers to "what state is this domain in" is one too many.
 *
 * Rules enforced at render level by `tests/render-gates/app/domain-row.spec.ts`.
 */

// popup-dismiss: aria-haspopup on the input only; the menu itself is openCtxMenu in deployment.ts.
import { Idiomorph } from 'idiomorph';
import { onPointerOutside } from '../../../shared/pointer-outside';
import { renderStatePillForPanel } from '../../../workflows/domain/state-pill';
import { renderLedger } from '../../../workflows/domain/ledger';
import { renderRecordsTable, wireRecordChips } from '../../../workflows/domain/records-table';
import { renderStamp } from '../../../workflows/domain/stamp';
import {
  derivePanel,
  isInconclusive,
  recordsToAdd,
  withProvider,
  type HostedReading,
  type ProbeReading,
  type CdnStatus,
  type ProviderReading,
} from '../../../workflows/domain/state-machine';
import type { DnsRow, DomainPanel, RecordsModel } from '../../../workflows/domain/types';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { escapeHtml, renderCaptionHtml, type CaptionResult, type PublishedStatus } from './caption';

/** What the section hands in once, at construction: the callbacks. */
export interface DomainPanelProps {
  /** Accessible name for the combobox — the section owns the copy. */
  ariaLabel: string;
  placeholder: string;
  /** The input took focus or was clicked: the section opens its dropdown. */
  onOpen(): void;
  /** The user typed. */
  onInput(value: string): void;
  /** Escape: the input has already been reverted; close the dropdown. */
  onEscape(): void;
  /** Open an external URL — the caption's host link, the provider's DNS screen. */
  openUrl(href: string): void;
  /** Write to the clipboard. A rejection is swallowed by the chip wiring. */
  copy(text: string): Promise<void> | void;
  /** The freshness stamp IS the recheck control. */
  onRecheck?(): void;
  /** The quiet link: "Finish setting up acceleration". */
  onQuietLink(): void;
  /** "Send again": ask the registrar to resend its email confirmation. */
  onResendVerification?(): void;
  /** While the pointer is over this, a shrinking region holds its height; leaving releases it. */
  holdArea?(): Element | null;
}

/** What changes between renders. */
export interface DomainPanelInput {
  /** The derived view model. `null` while there is no state to describe. */
  panel: DomainPanel | null;
  /** Value in the combobox. Empty renders the placeholder. */
  pillValue: string;
  /**
   * The Domain row's health caption, from the section's existing
   * `computeDomainCaption` path. It wins over `panel.caption`, because it is
   * the line moss can say today from status it actually holds.
   */
  caption?: CaptionResult;
  /** The site's publish status, after the state word ("Live · Updated 3 days ago"). */
  status?: PublishedStatus | null;
  /** The registrar's email confirmation line, with its "Send again" label while the press is still to come. */
  verification?: { text: string; resend: string | null } | null;
}

/** 24 hours. DNS gets a day before moss is willing to call it wrong. */
const DEFAULT_PATIENCE_MS = 24 * 60 * 60 * 1000;
/** Contrary readings in a row before a settled panel admits something is wrong. */
const CONFIRM_BAD_READINGS = 2;
/** While something is still moving, look again this often. */
const DEFAULT_PROBE_INTERVAL_MS = 30_000;

/** What the section knows that a probe cannot observe. */
export interface PanelContext {
  subdomain: string | null;
  deployMethod: string | null;
  /** The deployer's `DnsTarget`; on moss hosting seta's own list replaces it. */
  records?: RecordsModel;
  /** ISO 8601 — when the domain was linked. Dates the ledger's first step. */
  linkedAt?: string | null;
}

export interface DomainProbeSessionOptions {
  host: string;
  /** Injected, so this module still imports no commands. `null` = no reading. */
  probe(host: string): Promise<ProbeReading | null>;
  /**
   * seta's view of the domain: who runs its DNS, and moss's own Cloudflare
   * hostname with its records — what a local probe cannot see, because the hostname belongs to moss's Cloudflare account and
   * not to the user's zone.
   *
   * Optional, and its absence is not a failure: a site moss does not serve has
   * no such hostname and never will, and `null` is exactly the right answer
   * there. Read on the same beat as the probe so the pill and the ledger below
   * it can never describe two different moments.
   */
  cdn?(host: string): Promise<HostedReading | null>;
  /**
   * Who hosts this zone's DNS. Read ONCE per session rather than on the
   * probe's beat: it is settled by the domain's nameservers, which do not
   * change while somebody watches a panel, and each call costs a DNS lookup
   * plus an HTTPS round trip to a third party.
   */
  provider?(host: string): Promise<ProviderReading | null>;
  /**
   * seta's signed link that has the DNS host write the records itself: `null`
   * when seta has none, `undefined` when it gave no answer. Asked on each beat
   * while the domain is unsettled, unlike `provider`: seta has none until the
   * domain is linked and its hostname exists, which happens while the panel is
   * open. Each call costs seta a Cloudflare read and two outside requests, so
   * a settled domain, which draws no records, is not asked about.
   */
  setupLink?(host: string): Promise<string | null | undefined>;
  /** A new reading landed; the section repaints. */
  onUpdate(): void;
  /**
   * The last persisted settled observation, when there is one — from
   * `[deployment].observed` in state.toml, via `seedFromConfig`. Seeds the
   * session so a domain that settled on an earlier launch opens at rest with
   * an honest older stamp instead of "Connecting"; the first real probe then
   * revalidates it like any other reading.
   */
  seed?: { checkedAt: number; cdnStatus: CdnStatus | null };
  intervalMs?: number;
  patienceMs?: number;
  now?(): number;
}

/**
 * One session of watching one domain — the thing that feeds `derivePanel`.
 *
 * The local probe sees the records themselves, which is what makes a ledger
 * and an observation sentence possible at all.
 *
 * ## Three decisions live here, and nowhere else
 *
 * **The freshness stamp is the recheck control**, so `recheck()` is the whole
 * of it: no separate button, no cadence change, just another reading.
 *
 * **`watchedItSettle` means an EARLIER reading in this session was unsettled.**
 * Not "the current one is" — the difference is the whole point. A panel opened
 * on a domain that has been live for a fortnight has no earlier unsettled
 * reading, so it rests at `Live`. A setup watched from `Connecting` through to
 * done has one, so the word the user was waiting for is shown. And a site that
 * was live when the panel opened and stops answering has none *at the moment it
 * stops*, which is what lets `Not reachable` say "Live until recently" without
 * lying. Reading the current sample instead would break all three.
 *
 * **Patience is measured from when the domain was linked**, falling back to
 * when this session started — the safe direction, since a session that just
 * began has by definition not waited long enough to accuse anyone. Nothing may
 * say `Not connected` before it runs out: a DNS change made a minute ago has
 * not propagated, and calling that "wrong" is this surface's worst failure.
 *
 * Polling follows the same rule as the rest of the panel: while something is
 * happening, look again; once it settles, stop.
 */
export class DomainProbeSession {
  readonly host: string;
  private readonly opts: DomainProbeSessionOptions;
  private readonly intervalMs: number;
  private readonly patienceMs: number;
  private readonly startedAt: number;
  private reading: ProbeReading | null = null;
  /** The persisted status of the hostname, until seta answers. */
  private seededCdn: CdnStatus | null = null;
  /** seta's newest answer about the domain. */
  private hosted: HostedReading | null = null;
  /** The user asked to finish acceleration: the panel opens and stays open. */
  private finishing = false;
  /** The quiet link was pressed and has not been answered yet. */
  private startingEdge = false;
  private startFailed = false;
  /** Who hosts the zone. Read once — see the option's doc. */
  private provider: ProviderReading | null = null;
  /** seta's newest answer; no answer at all keeps the last one. */
  private setupUrl: string | null = null;
  /** Was an EARLIER reading unsettled? See the class doc. */
  private priorUnsettled = false;
  private watchedItSettle = false;
  /** Has any reading this session (the seed included) been settled? */
  private everSettled = false;
  /** Consecutive unsettled readings held back since the last settled one. */
  private heldBad = 0;
  /** A probe is in flight; the panel says so quietly and changes nothing else. */
  private checking = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private stopped = false;
  /** Only the newest probe may write; a slow one that lands late is dropped. */
  private seq = 0;

  constructor(opts: DomainProbeSessionOptions) {
    this.host = opts.host;
    this.opts = opts;
    this.intervalMs = opts.intervalMs ?? DEFAULT_PROBE_INTERVAL_MS;
    this.patienceMs = opts.patienceMs ?? DEFAULT_PATIENCE_MS;
    this.startedAt = this.now();
    // The seed is a reading like any other: `priorUnsettled` stays false, so
    // derivePanel's existing resting branch draws it — no seeded-vs-fresh
    // fork anywhere downstream.
    if (opts.seed) {
      this.reading = seedReading(opts.host, opts.seed.checkedAt);
      this.seededCdn = opts.seed.cdnStatus;
      this.everSettled = true;
    }
  }

  /** Take the first reading. Safe to call twice; the second is a no-op. */
  start(): void {
    if (this.stopped || this.seq > 0) return;
    void this.take();
    // Alongside rather than inside `take()`: discovery is one-shot and slow
    // (a DNS lookup plus an HTTPS call to the provider), and making the
    // first probe wait on it would delay the pill for a fact the pill never
    // uses. It repaints on its own when it lands.
    void this.discover();
  }

  /** The stamp was clicked. Same thing the poll does, just now. */
  recheck(): void {
    if (this.stopped) return;
    this.clearTimer();
    void this.take();
  }

  /**
   * The quiet link was pressed. `start` answers whether acceleration is under
   * way; at `pending_dcv` there is nothing to start, and what is left is the
   * records.
   */
  async finishSetup(start: () => Promise<boolean>): Promise<void> {
    if (this.stopped || this.startingEdge) return;
    this.startingEdge = true;
    this.startFailed = false;
    this.opts.onUpdate();
    this.finishing = await start();
    this.startingEdge = false;
    this.startFailed = !this.finishing;
    this.opts.onUpdate();
    this.recheck();
  }

  /** Connect linked the domain and could not start acceleration. */
  accelerationFailed(): void {
    this.startFailed = true;
    this.opts.onUpdate();
  }

  stop(): void {
    this.stopped = true;
    this.clearTimer();
  }

  /**
   * The newest reading says the domain reaches the site: the panel's
   * Live/Connected. A reading seeded from a settled config counts until a
   * probe replaces it, as it does for the state word.
   */
  get reached(): boolean {
    return this.reading !== null && settled(this.reading);
  }

  /** The panel to draw, from this session's newest reading. */
  panel(ctx: PanelContext): DomainPanel {
    const now = this.now();
    const panel = derivePanel({
      domain: this.host,
      subdomain: ctx.subdomain,
      deployMethod: ctx.deployMethod,
      probe: this.reading,
      // `cdn_status` is seta's alone — it is moss's own Cloudflare hostname,
      // which no local probe can see, so it is the one fact this session does
      // not gather for itself. `null` reads as "not accelerated (yet)" and
      // never as a failure, which is what keeps the panel honest for a
      // deployer moss does not serve.
      cdnStatus: this.cdnStatus,
      managed: this.hosted?.managed ?? null,
      // The deployer says WHAT to add; discovery says WHERE; seta says whether
      // the provider will add it for the user. Merged here so the caller hands
      // in one thing and the instruction block reads one model.
      records: withProvider(
        recordsToAdd(ctx.records, ctx.deployMethod, this.hosted), this.provider, this.setupUrl,
      ),
      watchedItSettle: this.watchedItSettle || this.finishing,
      checking: this.checking,
      linkedAt: ctx.linkedAt,
      patienceExhausted: this.patienceExhausted(ctx.linkedAt, now),
      now,
    });
    return panel.quietLink
      ? { ...panel, quietBusy: this.startingEdge, quietError: this.startFailed ? t('domain.acceleration.not_started') : undefined }
      : panel;
  }

  private get cdnStatus(): CdnStatus | null {
    return this.hosted?.cdnStatus ?? this.seededCdn;
  }

  private async take(): Promise<void> {
    const seq = ++this.seq;
    this.checking = true;
    // The mark is only visible where a stamp is drawn; at rest it lives in the
    // hover, so repainting then would churn the DOM for nothing.
    if (this.reading && !settled(this.reading)) this.opts.onUpdate();
    // Both on the same beat, so the pill and the ledger under it can never
    // describe two different moments.
    // Alongside, not in the `Promise.all`: the pill never reads it, and seta may
    // take seconds over it.
    if (!this.reading || !settled(this.reading)) void this.askSetupLink(seq);
    const [next, cdn] = await Promise.all([
      // An unreachable resolver is an observation, not an error: keep the last
      // reading (and its freshness stamp, which is now honestly older).
      this.opts.probe(this.host).catch(() => null),
      // A site moss does not serve has no Cloudflare hostname and never will,
      // so a failure here is indistinguishable from "there isn't one" — and
      // both mean the same thing to the panel.
      this.opts.cdn?.(this.host).catch(() => null) ?? Promise.resolve(null),
    ]);
    if (this.stopped || seq !== this.seq) return;
    this.checking = false;

    // A failed or unknown CDN read is `null` and says nothing about the
    // hostname, so it never un-accelerates a panel that was accelerated.
    // A list seta could not read this time does not empty the table either.
    if (cdn !== null) {
      const same = this.hosted?.cdnStatus === cdn.cdnStatus;
      this.hosted = !cdn.rows.length && same ? { ...cdn, rows: this.hosted!.rows } : cdn;
    }
    // An INCONCLUSIVE reading — every record's resolver failed, nothing
    // confirmed and nothing contradicted — teaches nothing. A verdict
    // needs evidence, so it must not replace whatever this session was
    // already showing (seeded-settled or genuinely mid-setup) and must not
    // mark this session as having watched an unsettled state: only a reading
    // with real evidence, positive or negative, may move the pill.
    //
    // A domain that has been settled needs its first contrary reading
    // CONFIRMED before the panel changes: one flaky HTTPS or resolver answer
    // must not flip a healthy panel into steps and a DNS table and back. The
    // held reading still reschedules below, so the confirmation is the next
    // beat of the existing cadence, not a second timer.
    if (next && !isInconclusive(next)) {
      // Recovering a domain that was live is not news: it returns to rest, not
      // to the "Connected" word reserved for a setup the user watched finish.
      const hadSettled = this.everSettled;
      if (settled(next)) {
        this.heldBad = 0;
        this.everSettled = true;
      } else if (this.everSettled && ++this.heldBad < CONFIRM_BAD_READINGS) {
        this.opts.onUpdate();
        this.schedule();
        return;
      }
      this.watchedItSettle = this.priorUnsettled && !hadSettled;
      if (!settled(next)) this.priorUnsettled = true;
      this.reading = next;
    }
    this.opts.onUpdate();

    // Nothing left to watch once it is connected AND acceleration has stopped
    // moving — the panel says so and stops asking. Connected alone is not
    // enough: acceleration continues by default after it, and a poll that quit
    // at Connected would never see the hostname go active.
    //
    // A probe that could not run AT ALL also stops: that is a missing answer
    // key or a dead command, not a state the next tick will change, and the
    // stamp is the retry. A network failure the probe DID observe (an
    // inconclusive reading) is not this case — the cadence continues so the
    // next tick gets another chance to learn something.
    if (next && (!settled(next) || this.accelerationMoving())) this.schedule();
  }

  /**
   * Find out who hosts the zone. Once, and failure is silent.
   *
   * Every part of this is an upgrade to an instruction block that already
   * works: without it the heading says "wherever example.com's nameservers
   * point" and the user copies the records by hand, which is what happens today
   * and is never wrong. So an unreachable provider costs a nicer heading, not
   * the ability to set up a domain — and it must not repaint into an error.
   */
  private async discover(): Promise<void> {
    const found = await this.opts.provider?.(this.host).catch(() => null);
    if (this.stopped || !found) return;
    this.provider = found;
    this.opts.onUpdate();
  }

  private async askSetupLink(seq: number): Promise<void> {
    const link = await this.opts.setupLink?.(this.host).catch(() => undefined);
    if (this.stopped || seq !== this.seq || link === undefined || link === this.setupUrl) return;
    this.setupUrl = link;
    this.opts.onUpdate();
  }

  /** Cloudflare is still working. `failed` is not moving; it is stuck. */
  private accelerationMoving(): boolean {
    return this.cdnStatus === 'pending_dcv' || this.cdnStatus === 'validating';
  }

  private schedule(): void {
    if (this.stopped || this.timer !== null) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      if (!this.stopped) void this.take();
    }, this.intervalMs);
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }

  private patienceExhausted(linkedAt: string | null | undefined, now: number): boolean {
    const linked = linkedAt ? new Date(linkedAt).getTime() : NaN;
    const from = Number.isNaN(linked) ? this.startedAt : Math.min(linked, this.startedAt);
    return now - from > this.patienceMs;
  }

  private now(): number {
    return this.opts.now?.() ?? Date.now();
  }
}

/**
 * A reading fabricated from the persisted settled verdict. No records and a
 * vacuously "answered" HTTPS half (the status code is invented — nothing
 * reads it beyond the kind) is exactly enough for the resting branch and
 * claims nothing more; `checkedAt` is real, so the freshness stamp tells the
 * truth about how old the verdict is.
 */
function seedReading(host: string, checkedAt: number): ProbeReading {
  return { host, records: [], https: { kind: 'answered', status: 200 }, checked_at: checkedAt };
}

/**
 * The persisted observation, as the flat domain config carries it, → a
 * session seed. Structural in its parameter for the same reason as
 * `cdnReader`. Only a settled verdict seeds — a domain that never connected
 * legitimately opens at "Connecting" — and the stamp converts here, once:
 * the observation's `checked_at` is ISO 8601, the reading's is unix seconds.
 */
export function seedFromConfig(
  cfg: {
    dns_configured?: boolean;
    dns_configured_at?: string | null;
    cdn_status?: string | null;
  } | null,
): { checkedAt: number; cdnStatus: CdnStatus | null } | undefined {
  if (!cfg?.dns_configured || !cfg.dns_configured_at) return undefined;
  const ms = Date.parse(cfg.dns_configured_at);
  if (Number.isNaN(ms)) return undefined;
  const known: readonly CdnStatus[] = ['disabled', 'pending_dcv', 'validating', 'active', 'failed'];
  const cdn = known.includes(cfg.cdn_status as CdnStatus) ? (cfg.cdn_status as CdnStatus) : null;
  return { checkedAt: Math.floor(ms / 1000), cdnStatus: cdn };
}

/** Connected: every record found AND the site answers over HTTPS. */
function settled(reading: ProbeReading): boolean {
  return (
    reading.records.every((r) => r.status === 'found') && reading.https.kind === 'answered'
  );
}

export class DomainPanelController {
  private readonly slot: HTMLElement;
  private committedValue = '';
  private input: HTMLInputElement;
  private readonly regions = new Map<string, { el: HTMLElement; html: string }>();
  private readonly props: DomainPanelProps;
  /** Removes the chip delegation and restores any mid-confirmation chip. */
  private readonly disposeChips: () => void;
  private readonly onSlotClick: (e: MouseEvent) => void;
  private readonly stopPointerWatch: () => void;

  constructor(slot: HTMLElement, props: DomainPanelProps) {
    this.slot = slot;
    this.props = props;
    slot.innerHTML = `<div class="moss-pill-combo-wrap moss-domain-pill-row" data-slot="domain-combo-wrap">
      <input type="text" class="moss-pill-input moss-domain-pill-input" data-action="domain-combo"
        role="combobox" aria-haspopup="menu" aria-expanded="false" autocomplete="off" spellcheck="false"
        aria-label="${escapeHtml(props.ariaLabel)}" placeholder="${escapeHtml(props.placeholder)}" />
    </div>`;
    this.input = slot.querySelector('input')!;
    for (const name of ['state', 'ledger', 'records', 'caption', 'quiet']) {
      const el = document.createElement(name === 'state' ? 'span' : 'div');
      el.dataset.domainRegion = name;
      el.style.display = name === 'state' ? 'contents' : 'none';
      (name === 'state' ? this.input.parentElement! : slot).appendChild(el);
      this.regions.set(name, { el, html: '' });
    }
    this.wireInput();

    // Both are delegated from the slot, which outlives every render, so a
    // repaint needs no re-wiring and cannot leak a listener per render.
    this.disposeChips = wireRecordChips(slot, (text) => props.copy(text));
    this.onSlotClick = (e: MouseEvent) => this.handleClick(e);
    slot.addEventListener('click', this.onSlotClick);
    this.stopPointerWatch = onPointerOutside(() => this.holdArea(), () => this.releaseHeld());
  }

  private holdArea(): Element {
    return this.props.holdArea?.() ?? this.slot;
  }

  private releaseHeld(): void {
    for (const { el, html } of this.regions.values()) {
      if (!el.style.minHeight) continue;
      el.style.minHeight = '';
      if (!html) el.style.display = 'none';
    }
  }

  /**
   * Repaint the slot.
   *
   * The quiet link renders at rest as well as in flight. That is the one place
   * this diverges from "a resting panel shows nothing beneath the pill except
   * the caption", and it is not an oversight: `derivePanel` emits `quietLink`
   * on its resting branch ("Finish setting up acceleration"), and the link's
   * PRESENCE is how the design says acceleration is unfinished. Suppressing it
   * here would make that fact unreachable.
   */
  render(input: DomainPanelInput): void {
    const { panel } = input;
    const tone = panel?.state?.tone ?? 'pending';
    const showBeneath = !!panel && !panel.resting;

    const statePill = panel ? renderStatePillForPanel(panel, input.status) : '';

    const ledger =
      showBeneath && panel.ledger
        ? renderLedger(panel.ledger, {
            tone,
            stampHtml: panel.stamp ? renderStamp(panel.stamp) : '',
          })
        : '';

    const records =
      showBeneath && panel.records ? renderRecordsTable(panel.records, panel.host) : '';

    const caption = renderCaptionHtml(input.caption ?? captionFromPanel(panel));

    const quiet = panel?.quietLink
      ? `<div class="moss-domain-quiet">` +
        `<button class="moss-link--subtle" type="button" data-domain-action="quiet"${panel.quietBusy ? ' disabled aria-busy="true"' : ''}>` +
        `${escapeHtml(panel.quietBusy ? t('domain.acceleration.starting') : panel.quietLink)}</button>` +
        (panel.quietError ? ` <span class="moss-caption-warn">${escapeHtml(panel.quietError)}</span>` : '') +
        `</div>`
      : '';

    const verification = input.verification
      ? `<div class="moss-domain-quiet">${escapeHtml(input.verification.text)}` +
        (input.verification.resend
          ? ` <button class="moss-link--subtle" type="button" data-domain-action="resend-verification">${escapeHtml(input.verification.resend)}</button>`
          : '') +
        `</div>`
      : '';

    // A probe never owns the person's draft, caret, or dropdown attributes.
    if (input.pillValue !== this.committedValue) {
      if (document.activeElement !== this.input && !this.input.classList.contains('moss-pill-input--pending-purchase')) {
        this.input.value = input.pillValue;
      }
    }
    this.committedValue = input.pillValue;
    for (const [name, html] of Object.entries({ state: statePill, ledger, records, caption, quiet: verification + quiet })) {
      const region = this.regions.get(name)!;
      if (region.html === html) continue;
      // Settling removes detail; under the pointer it must not pull the controls below upward.
      // flow-root keeps child margins inside the held box.
      if (name !== 'state') {
        if (this.holdArea().matches(':hover')) region.el.style.minHeight = `${region.el.getBoundingClientRect().height}px`;
        region.el.style.display = html || region.el.style.minHeight ? 'flow-root' : 'none';
      }
      Idiomorph.morph(region.el, html, { morphStyle: 'innerHTML' });
      region.html = html;
    }
  }

  /** Wire once; Escape reads the latest committed host, not the first render's host. */
  private wireInput(): void {
    const input = this.input;

    const on = (type: string, fn: EventListener): void => {
      input.addEventListener(type, fn);
    };

    on('focus', () => this.props.onOpen());
    on('click', () => this.props.onOpen());
    on('input', () => this.props.onInput(input.value));
    on('keydown', (e) => {
      const ev = e as KeyboardEvent;
      if (ev.key === 'Escape') {
        ev.preventDefault();
        input.value = this.committedValue;
        this.props.onEscape();
        input.blur();
      }
    });
  }

  /**
   * The four things in this slot that go somewhere. Delegated, because the
   * markup they live in is replaced on every repaint.
   *
   * Links are opened through the injected opener, never by the anchor itself:
   * `target="_blank"` does nothing useful in a Tauri webview. Only `https://`
   * is honoured — every one of these URLs arrives from a network lookup, so a
   * `javascript:` href would be remotely supplied script in our own window.
   */
  private handleClick(e: MouseEvent): void {
    const target = e.target as HTMLElement | null;
    if (!target) return;

    // "Login and setup" — the provider's own Domain Connect screen, where the
    // user signs in and approves the records instead of transcribing them.
    // It carries its destination rather than reading one from state, so the
    // button and the URL cannot come apart across a repaint.
    const apply = target.closest<HTMLElement>('[data-domain-action="auto-setup"]');
    if (apply && this.slot.contains(apply)) {
      this.props.openUrl(apply.getAttribute('data-domain-apply') ?? '');
      return;
    }

    const anchor = target.closest<HTMLElement>(
      '[data-action="open-deployed-host"], [data-domain-action="open-provider"]',
    );
    if (anchor && this.slot.contains(anchor)) {
      e.preventDefault();
      this.props.openUrl(anchor.getAttribute('href') ?? '');
      return;
    }

    if (target.closest('[data-domain-action="resend-verification"]')) {
      this.props.onResendVerification?.();
      return;
    }

    if (target.closest('[data-domain-action="quiet"]')) {
      this.props.onQuietLink();
      return;
    }

    if (target.closest('.moss-domain-stamp')) {
      this.props.onRecheck?.();
    }
  }

  /** Drop every listener this controller owns. The slot's content is the caller's. */
  destroy(): void {
    this.slot.removeEventListener('click', this.onSlotClick);
    this.disposeChips();
    this.stopPointerWatch();
  }
}

/**
 * The panel's own caption, in the shape the shared renderer takes. Used only
 * when the section has no `computeDomainCaption` line to show.
 */
function captionFromPanel(panel: DomainPanel | null): CaptionResult {
  const caption = panel?.caption;
  if (!caption) return { text: '' };
  return {
    text: caption.text,
    ...(caption.warn ? { warnTail: caption.warn } : {}),
    ...(caption.link ? { hostLink: { href: `https://${caption.link}`, label: caption.link } } : {}),
  };
}

interface WireHosted {
  cdn_status: string;
  managed: boolean;
  records: Array<{ record_type: string; name: string; value: string }>;
}

/**
 * Adapt the `get_domain_cdn` command into the session's `cdn` reader.
 *
 * Two answers collapse to `null` here, because the panel treats them the same:
 * a call that failed, and `unknown` — a newer seta reporting a status word this
 * build does not have. Guessing at an unrecognised word is how a green dot ends
 * up beside a domain nobody has verified, so an unknown one reads as "no
 * acceleration to report" and the panel simply says less.
 *
 * Structural in its parameter, so this module still imports no `bindings.ts`.
 */
export function cdnReader(
  get: (host: string) => Promise<{ status: string; data?: WireHosted }>,
): (host: string) => Promise<HostedReading | null> {
  return async (host) => {
    const r = await get(host).catch(() => null);
    const d = r?.status === 'ok' ? r.data : null;
    if (!d || d.cdn_status === 'unknown') return null;
    return {
      cdnStatus: d.cdn_status as CdnStatus,
      managed: d.managed,
      rows: d.records.map((x) => ({ type: x.record_type as DnsRow['type'], name: x.name, value: x.value })),
    };
  };
}

/**
 * Adapt `get_domain_setup_link`. `null` is seta saying there is no link;
 * `undefined` is no answer at all, which must not take a link off the screen.
 */
export function setupLinkReader(
  get: (host: string) => Promise<{ status: string; data?: string | null }>,
): (host: string) => Promise<string | null | undefined> {
  return async (host) => {
    const r = await get(host).catch(() => null);
    return r?.status === 'ok' ? (r.data ?? null) : undefined;
  };
}

/**
 * Adapt `discover_dns_provider` into the session's `provider` reader.
 *
 * Discovery never fails on the Rust side — the weakest answer, the bare
 * nameservers, is still an answer — so the only `null` here is a call that
 * could not be made at all. Structural in its parameter, so this module still
 * imports no `bindings.ts`.
 */
export function providerReader(
  discover: (host: string) => Promise<{ status: string; data?: ProviderReading }>,
): (host: string) => Promise<ProviderReading | null> {
  return async (host) => {
    const r = await discover(host).catch(() => null);
    return r?.status === 'ok' ? (r.data ?? null) : null;
  };
}
