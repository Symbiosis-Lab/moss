/**
 * Pure caption helpers for the Deployment section.
 *
 * Split from deployment.ts to keep the DOM/IPC glue in the
 * main file and tests for these formatting functions isolated.
 *
 * Nothing in this module touches the DOM, commands, or timers — it's all
 * date/string math that can be tested with plain inputs.
 */

import { displayUrl } from '@symbiosis-lab/moss-ui/ui/shared/display-url';
import { t, localeTag } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { PublishState } from '../../../shared/publish-progress';

/**
 * How this device's identity with moss hosting stands. `revoked` keeps the
 * last-known email so the Host caption can still offer re-verify without
 * making the user re-enter it; the server identifies the linked email by
 * pubkey anyway, so the value is cosmetic in the request payload.
 */
export type EmailState =
  | { kind: 'verified'; email: string }
  | { kind: 'unverified'; prefilledEmail: string | null }
  | { kind: 'reconcile_failed'; reason: string; email: string | null }
  | { kind: 'revoked'; lastEmail: string | null };

export interface CaptionResult {
  text: string;
  warnTail?: string;
  /** When set, the host substring in `text` should be rendered as a clickable link. */
  hostLink?: { href: string; label: string };
}

const TWENTY_FOUR_HOURS_MS = 24 * 60 * 60 * 1000;

export function escapeHtml(str: string): string {
  return str
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}

/**
 * Format a relative time string. `short` (default) yields "2h ago"; `long`
 * yields "2 hours ago" with `_one`/`_other` plural keys (the Domain row's Updated phrase).
 */
export function relativeTime(from: Date, now: Date, style: 'short' | 'long' = 'short'): string {
  const diffMs = now.getTime() - from.getTime();
  if (diffMs < 0) return t('deployment.time.just_now');
  const diffSec = Math.floor(diffMs / 1000);
  if (diffSec < 60) return t('deployment.time.just_now');

  const unit = (short: string, long: string, n: number): string =>
    style === 'long'
      ? t(`deployment.time.long.${long}_${n === 1 ? 'one' : 'other'}` as Parameters<typeof t>[0], { n })
      : t(`deployment.time.${short}` as Parameters<typeof t>[0], { n });

  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return unit('minutes_ago', 'minutes_ago', diffMin);
  const diffHour = Math.floor(diffMin / 60);
  if (diffHour < 24) return unit('hours_ago', 'hours_ago', diffHour);
  const diffDay = Math.floor(diffHour / 24);
  if (diffDay < 30) return unit('days_ago', 'days_ago', diffDay);
  const diffMonth = Math.floor(diffDay / 30);
  if (diffMonth < 12) return unit('months_ago', 'months_ago', diffMonth);
  const diffYear = Math.floor(diffMonth / 12);
  return unit('years_ago', 'years_ago', diffYear);
}

/**
 * True iff the domain is configured but cert has not yet issued AND it has been
 * less than 24 hours since the configuration was first registered. This is the
 * "Waiting for DNS" regime: caption shows a soft info state, polling is active.
 *
 * After 24h without cert, we transition to "Custom domain not reaching moss"
 * (a harder state — caption stays visible but polling stops).
 *
 * Exported for use by:
 *  - computeDomainCaption (picks caption variant)
 *  - DeploymentSection mount/refresh/tick (gates polling start/stop)
 */
export function isWaitingForDns(
  status: { cert_ok: boolean; first_configured_at: number | null } | null,
  now: Date = new Date(),
): boolean {
  if (!status) return false;
  if (status.cert_ok) return false;
  if (status.first_configured_at === null) return false;
  const firstConfiguredAt = new Date(status.first_configured_at * 1000);
  const ageMs = now.getTime() - firstConfiguredAt.getTime();
  return ageMs < TWENTY_FOUR_HOURS_MS;
}

/** [`displayUrl`] over a nullable serving URL. */
function stripUrl(raw: string | null | undefined): string | null {
  return raw ? displayUrl(raw) : null;
}

/** What follows the Domain row's state word: when the site last changed, and a failed publish. */
export interface PublishedStatus {
  text: string;
  warn?: string;
}

const THIRTY_DAYS_MS = 30 * TWENTY_FOUR_HOURS_MS;

/**
 * "Updated 3 days ago" (a date past thirty days), "Publishing…" while a
 * publish runs, and "Publish failed" after one fails, beside the last good
 * time, which is still what the site serves. Null when there is nothing to
 * say: never published, or no time on record.
 *
 * The time is `deployed_at` from the folder's `[deployment]` record: the
 * host's own commit time, so a publish from another machine reads the same.
 */
export function publishedStatus(
  dep: { has_deployment: boolean; deployed_at?: string | null } | null,
  publish: PublishState,
  now: Date = new Date(),
): PublishedStatus | null {
  if (publish === 'running') return { text: t('deployment.status.publishing') };
  const at = dep?.has_deployment && dep.deployed_at ? new Date(dep.deployed_at) : null;
  const text = at && !Number.isNaN(at.getTime()) ? updatedPhrase(at, now) : '';
  const warn = publish === 'failed' ? t('deployment.status.publish_failed') : undefined;
  if (!text && !warn) return null;
  return warn ? { text, warn } : { text };
}

function updatedPhrase(at: Date, now: Date): string {
  if (now.getTime() - at.getTime() < THIRTY_DAYS_MS) {
    return t('deployment.status.updated', { ago: relativeTime(at, now, 'long') });
  }
  const sameYear = at.getFullYear() === now.getFullYear();
  const date = new Intl.DateTimeFormat(localeTag(), {
    day: 'numeric', month: 'short', ...(sameYear ? {} : { year: 'numeric' }),
  }).format(at);
  return t('deployment.status.updated_on', { date });
}

/**
 * Pure function. Compute the Domain field's caption:
 *   - No custom domain → the address the site was published to, then the
 *     publish status: 'example.mosspub.com · Updated 3 days ago'. It is the
 *     active host's record, so a GitHub Pages site names its own address.
 *   - No deployment → '' (or 'Publishing…' while the first one runs)
 *   - cert_ok, distinct subdomain → 'Also redirects from ${subdomain}'
 *   - cert_ok, no distinct subdomain → ''
 *   - reached → as cert_ok when the server holds the domain, else '': the
 *     server's check only asks for an address, so it misses a domain fronted
 *     by a CDN; a warning needs the server's word and the desktop's own probe
 *     not seeing the site answer
 *   - no status yet → ''
 *   - !cert_ok, configured < 24h → 'Still serving at ${subdomain} · Waiting for DNS'
 *   - !cert_ok, configured ≥ 24h → 'Serving at ${subdomain} · Custom domain not reaching moss'
 *     (without a distinct subdomain the warn fragment renders alone)
 * With a custom domain the publish status rides the state word instead.
 *
 * Subdomain semantics: `dep.url` is the ORIGINAL mosspub serving URL
 * (e.g. "blake.mosspub.com"); it is only worth mentioning when it differs
 * from the custom host — otherwise the clause would be self-referential.
 *
 * The "Waiting for DNS" vs "Custom domain not reaching moss" split uses the
 * shared `isWaitingForDns` predicate so this function and `shouldPollDomainStatus`
 * cannot drift.
 */
export function computeDomainCaption(
  cfg: { host: string | null; reached?: boolean },
  dep: { has_deployment: boolean; url?: string | null; deployed_at?: string | null } | null,
  status: { cert_ok: boolean; first_configured_at: number | null } | null,
  now?: Date,
): CaptionResult {
  const _now = now ?? new Date();

  if (!cfg.host || !dep || !dep.has_deployment) return { text: '' };

  const subdomain = stripUrl(dep.url);
  const hasDistinctSubdomain = subdomain !== null && subdomain !== cfg.host;

  const served = status?.cert_ok || (cfg.reached && status?.first_configured_at != null);
  if (served) {
    if (hasDistinctSubdomain) {
      return {
        text: t('deployment.caption.redirects_from', { subdomain: subdomain! }),
        hostLink: { href: `https://${subdomain}`, label: subdomain! },
      };
    }
    return { text: '' };
  }
  if (cfg.reached || !status) return { text: '' };

  // Custom domain, cert not ok — branch on "Waiting for DNS" vs stale.
  // The warnTail value is the ` · `-suffixed fragment buildCaptionHtml()
  // splits off for warn styling.
  if (isWaitingForDns(status, _now)) {
    const warnTail = t('deployment.caption.waiting_for_dns');
    if (hasDistinctSubdomain) {
      return {
        text: t('deployment.caption.still_serving', { subdomain: subdomain!, warn: warnTail }),
        warnTail,
        hostLink: { href: `https://${subdomain}`, label: subdomain! },
      };
    }
    return { text: warnTail, warnTail };
  }
  const warnTail = t('deployment.caption.not_reaching_moss');
  if (hasDistinctSubdomain) {
    return {
      text: t('deployment.caption.serving', { subdomain: subdomain!, warn: warnTail }),
      warnTail,
      hostLink: { href: `https://${subdomain}`, label: subdomain! },
    };
  }
  return { text: warnTail, warnTail };
}

/**
 * The Domain row's two texts, and the one place that decides where the
 * publish status goes: after the state word when there is a custom domain,
 * else in the caption beside the address the site was published to.
 */
export function domainRowText(
  cfg: { host: string | null; reached?: boolean },
  dep: { has_deployment: boolean; url?: string | null; deployed_at?: string | null } | null,
  status: { cert_ok: boolean; first_configured_at: number | null } | null,
  published: PublishedStatus | null,
): { caption: CaptionResult; status: PublishedStatus | null } {
  if (!cfg.host) {
    return { caption: addressCaption(stripUrl(dep?.has_deployment ? dep.url : null), published), status: null };
  }
  return { caption: computeDomainCaption(cfg, dep, status), status: published };
}

/** '{address} · {status}', each part only when there is one. */
function addressCaption(address: string | null, published: PublishedStatus | null): CaptionResult {
  const parts = [address, published?.text, published?.warn].filter((p): p is string => !!p);
  if (parts.length === 0) return { text: '' };
  return {
    text: parts.join(' · '),
    ...(published?.warn ? { warnTail: published.warn } : {}),
    ...(address ? { hostLink: { href: `https://${address}`, label: address } } : {}),
  };
}

/**
 * Render a caption line as HTML.
 *
 * Both caption slots on this tab use it — the Host row's account line and the
 * Domain row's health line — which is why it lives here beside the functions
 * that produce the `CaptionResult` rather than in either renderer.
 *
 * Two decorations, both opt-in and both guarded:
 *  - `warnTail` is the ` · `-suffixed fragment that gets the warn colour. When
 *    the tail IS the whole text there is no prefix to split off, so the line
 *    renders warn-styled in one piece and carries no host link.
 *  - `hostLink` wraps the label's occurrence in an anchor, and only for
 *    `https://` — the section intercepts the click and hands the href to
 *    plugin-opener, so anything else would be an un-openable link at best.
 */
export function renderCaptionHtml(caption: CaptionResult): string {
  if (!caption.text) return '';

  let warnTailHtml = '';
  let safeFull = escapeHtml(caption.text);
  if (caption.warnTail) {
    const safeWarn = escapeHtml(caption.warnTail);
    const prefixEnd = safeFull.lastIndexOf(' · ' + safeWarn);
    if (prefixEnd === -1) {
      return `<span class="moss-field-caption moss-field-caption--warn">${safeFull}</span>`;
    }
    warnTailHtml = ` · <span class="moss-caption-warn">${safeWarn}</span>`;
    safeFull = safeFull.slice(0, prefixEnd);
  }

  if (caption.hostLink) {
    const { href, label } = caption.hostLink;
    if (href.startsWith('https://')) {
      const safeLabel = escapeHtml(label);
      const safeHref = escapeHtml(href);
      const labelIdx = safeFull.lastIndexOf(safeLabel);
      if (labelIdx !== -1) {
        const before = safeFull.slice(0, labelIdx);
        const after = safeFull.slice(labelIdx + safeLabel.length);
        const anchorHtml = `<a class="moss-link" data-action="open-deployed-host" href="${safeHref}" target="_blank" rel="noreferrer">${safeLabel}</a>`;
        return `<span class="moss-field-caption">${before}${anchorHtml}${after}${warnTailHtml}</span>`;
      }
    }
  }

  return `<span class="moss-field-caption">${safeFull}${warnTailHtml}</span>`;
}

export interface HostIdentityLineInput {
  state: EmailState;
  /** `deployment_status.has_deployment` — a site that was never published. */
  hasDeployment: boolean;
  siteId: string | null;
  siteUrl: string | null;
  /** Remaining reconcile-retry cooldown; > 0 disables the retry link. */
  cooldownMs: number;
}

/**
 * The Host row's caption — the account. Composition per state:
 *   verified          → "{email}"   (only once deployed)
 *   revoked           → "{email} · signed out · sign in to {url}"
 *   reconcile_failed  → "Couldn't reach seta · retry (Ns)"
 * The sign-in affordance needs a moss-hosted site (site_id + site URL),
 * same rule as the old Email row. Returns null when there is nothing to say.
 */
export function hostIdentityLineHtml(input: HostIdentityLineInput): string | null {
  const st = input.state;

  if (st.kind === 'reconcile_failed') {
    const disabled = input.cooldownMs > 0;
    const label = disabled
      ? t('deployment.email.retry_countdown', { seconds: Math.ceil(input.cooldownMs / 1000) })
      : t('deployment.email.retry');
    return `<span class="moss-field-caption">${escapeHtml(t('deployment.email.reconcile_short'))} · <button type="button" class="moss-link moss-caption-link" data-action="retry-reconcile" ${disabled ? 'disabled' : ''}>${escapeHtml(label)}</button></span>`;
  }

  if (st.kind !== 'verified' && st.kind !== 'revoked') return null;
  // A verified-but-never-deployed site deliberately shows nothing here —
  // verification UI appears only where an action needs it (local-first).
  // `revoked` is deliberately NOT gated on hasDeployment: a server-side
  // revocation is actionable news regardless of local deployment status, and
  // hiding it would leave the user publishing into a site they no longer own.
  if (st.kind === 'verified' && !input.hasDeployment) return null;

  const email = st.kind === 'verified' ? st.email : st.lastEmail;
  const address = input.siteId !== null ? stripUrl(input.siteUrl) : null;

  const bits: string[] = [];
  if (email) bits.push(`<span class="moss-deployment-email-value">${escapeHtml(email)}</span>`);
  if (st.kind === 'revoked') {
    // Warn-tinted short fragment; the full explanation rides the tooltip.
    bits.push(`<span class="moss-caption-warn" data-tooltip-position="top" data-tooltip="${escapeHtml(t('deployment.email.revoked'))}">${escapeHtml(t('deployment.email.revoked_short'))}</span>`);
    if (address) {
      bits.push(`<button type="button" class="moss-link moss-caption-link" data-action="reverify">${escapeHtml(t('deployment.email.reverify', { url: address }))}</button>`);
    }
  }
  if (bits.length === 0) return null;
  return `<span class="moss-field-caption" data-slot="host-line2">${bits.join(' · ')}</span>`;
}
