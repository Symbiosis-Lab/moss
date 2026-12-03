/**
 * Deployment-setup panel renderer.
 *
 * Subscribes to the `deployment-setup-state` Tauri event, calls
 * `deployment_setup_get_snapshot` on mount for first-paint, renders rows by
 * probe kind, and exposes Recheck / Dismiss actions.
 *
 * The panel is mounted into a host element provided by the deployment
 * settings section. When the snapshot is null/empty, the panel hides itself
 * (so the deployment tab falls back to its existing caption).
 */

import { Idiomorph } from 'idiomorph';
import { listen, type UnlistenFn } from '../../../platform/listen';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { commands } from '../../../bindings';
import type { Probe, ProbeKind, SetupSnapshot } from '../../../bindings';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { headline } from './setup-headline';
import {
  hasFailedProbe,
  isActiveSetup,
  isAllSettled,
  isCanonicalLive,
} from './snapshot-derivations';

const EVENT_NAME = 'deployment-setup-state';

/**
 * Map a probe to a display-row label. Pure: no DOM, easy to test in isolation.
 */
function rowLabel(probe: Probe, canonicalHost: string): string {
  switch (probe.kind) {
    case 'host_status':
      return t('setup.row.host_status');
    case 'dns_public':
      return t('setup.row.dns_public', { host: probe.host ?? '?' });
    case 'cert':
      return t('setup.row.cert', { host: probe.host ?? '?' });
    case 'reachable':
      if (probe.host === canonicalHost) {
        return t('setup.row.reachable', { host: probe.host ?? '?' });
      }
      return t('setup.row.apex_redirect', {
        host: probe.host ?? '?',
        canonical: canonicalHost,
      });
  }
}

/**
 * Sort probes for rendering: host_status first, then per-kind, with the
 * canonical host's probe before others within each kind.
 */
function sortedProbes(snapshot: SetupSnapshot): Probe[] {
  const canonicalHost =
    snapshot.hostname.find((h) => h.is_canonical)?.host ?? null;
  const kindOrder: Record<ProbeKind, number> = {
    host_status: 0,
    dns_public: 1,
    cert: 2,
    reachable: 3,
  };
  return [...snapshot.probe].sort((a, b) => {
    const ka = kindOrder[a.kind];
    const kb = kindOrder[b.kind];
    if (ka !== kb) return ka - kb;
    // Within a kind, canonical host first.
    if (a.host === canonicalHost && b.host !== canonicalHost) return -1;
    if (b.host === canonicalHost && a.host !== canonicalHost) return 1;
    return (a.host ?? '').localeCompare(b.host ?? '');
  });
}

/**
 * Whether the dns_public probes share state across all hosts. Used to
 * collapse the row pair into a single line when DNS state is uniform.
 */
function dnsCollapsible(snapshot: SetupSnapshot): boolean {
  const dnsProbes = snapshot.probe.filter((p) => p.kind === 'dns_public');
  if (dnsProbes.length <= 1) return false;
  const firstState = dnsProbes[0]!.state;
  return dnsProbes.every((p) => p.state === firstState);
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}

function rowHtml(probe: Probe, label: string): string {
  const stateClass = `moss-setup-row__icon--${probe.state}`;
  const detail = probe.detail
    ? `<span class="moss-setup-row__detail">${escapeHtml(probe.detail)}</span>`
    : '';
  return `<li class="moss-setup-row moss-setup-row--${probe.state}">
    <span class="moss-setup-row__icon ${stateClass}"></span>
    <span class="moss-setup-row__label">${escapeHtml(label)}</span>
    ${detail}
  </li>`;
}

function renderRows(snapshot: SetupSnapshot): string {
  const canonicalHost =
    snapshot.hostname.find((h) => h.is_canonical)?.host ?? '';
  const probes = sortedProbes(snapshot);

  // Collapse uniform dns_public probes into a single row.
  if (dnsCollapsible(snapshot)) {
    const dnsFirst = probes.find((p) => p.kind === 'dns_public')!;
    const collapsed: Probe = { ...dnsFirst, host: null, detail: dnsFirst.detail };
    const filtered = probes.filter((p) => p.kind !== 'dns_public');
    // Insert the collapsed row in dns_public's spot (after host_status if any).
    const insertAt = filtered.findIndex((p) => p.kind === 'cert');
    const idx = insertAt === -1 ? filtered.length : insertAt;
    const reordered = [
      ...filtered.slice(0, idx),
      collapsed,
      ...filtered.slice(idx),
    ];
    return reordered
      .map((p) =>
        rowHtml(
          p,
          p.kind === 'dns_public' ? t('setup.row.dns_spreading') : rowLabel(p, canonicalHost),
        ),
      )
      .join('');
  }

  return probes.map((p) => rowHtml(p, rowLabel(p, canonicalHost))).join('');
}

function renderHeadline(snapshot: SetupSnapshot, nowSecs: number): string {
  const { text, severity } = headline(snapshot, nowSecs);
  if (!text) return '';
  return `<p class="moss-setup-status__title moss-setup-status__title--${severity}">${escapeHtml(text)}</p>`;
}

function renderTimeAgo(startedAt: string | number, nowSecs: number): string {
  const start = typeof startedAt === 'string' ? Number(startedAt) : startedAt;
  const diff = nowSecs - start;
  if (diff < 60) return t('analytics.just_now');
  if (diff < 3600) return t('deployment.time.minutes_ago', { n: Math.floor(diff / 60) });
  if (diff < 86400) return t('deployment.time.hours_ago', { n: Math.floor(diff / 3600) });
  return t('deployment.time.days_ago', { n: Math.floor(diff / 86400) });
}

function renderActions(snapshot: SetupSnapshot): string {
  const canonical = snapshot.hostname.find((h) => h.is_canonical);
  const live = isCanonicalLive(snapshot);
  const settled = isAllSettled(snapshot);
  const failed = hasFailedProbe(snapshot);
  const showRecheck = failed;
  const showVisit = live && canonical;
  const showDismiss = settled || (live && !failed);
  // Send-logs disclosure on terminal failure (24h cap or all probes Failed).
  const showSendLogs = settled && !live;

  if (!showVisit && !showRecheck && !showDismiss) {
    return '';
  }

  const visitBtn = showVisit
    ? `<button class="moss-setup-btn moss-setup-btn--primary" data-setup-action="visit" data-host="${escapeHtml(
        canonical!.host,
      )}">${t('setup.action.visit', { host: escapeHtml(canonical!.host) })}</button>`
    : '';
  const recheckBtn = showRecheck
    ? `<button class="moss-setup-btn" data-setup-action="recheck">${escapeHtml(t('setup.action.recheck'))}</button>`
    : '';
  const dismissBtn = showDismiss
    ? `<button class="moss-setup-btn moss-setup-btn--subtle" data-setup-action="dismiss">${escapeHtml(t('setup.action.dismiss'))}</button>`
    : '';
  const ispLag =
    live && settled && !failed
      ? `<span class="moss-setup-disclosure">${escapeHtml(t('setup.disclosure.isp_lag'))}</span>`
      : '';
  const sendLogs = showSendLogs
    ? `<span class="moss-setup-disclosure">${t('setup.disclosure.send_logs', {
        link: `<a href="#" data-setup-action="send-logs">${escapeHtml(t('setup.disclosure.send_logs_link'))}</a>`,
      })}</span>`
    : '';

  return `<div class="moss-setup-status__footer">
    ${visitBtn}
    ${recheckBtn}
    ${dismissBtn}
    ${ispLag}
    ${sendLogs}
  </div>`;
}

function renderOfflineBanner(snapshot: SetupSnapshot): string {
  if ((snapshot.network_error_streak ?? 0) < 3) return '';
  return `<div class="moss-setup-offline-banner">
    ${escapeHtml(t('setup.offline_banner'))}
  </div>`;
}

function renderPanel(snapshot: SetupSnapshot, nowSecs: number): string {
  // Sentinel snapshot (empty hostname or probe list) means dismissed or
  // no setup running. Same predicate the tab dot uses.
  if (!isActiveSetup(snapshot)) {
    return '';
  }

  const banner = renderOfflineBanner(snapshot);
  const rowsHtml = banner
    ? '' // Banner replaces the row list when offline.
    : `<ul class="moss-setup-status__rows">${renderRows(snapshot)}</ul>`;

  return `<div class="moss-setup-status">
    <div class="moss-setup-status__headline">
      ${renderHeadline(snapshot, nowSecs)}
      <span class="moss-setup-status__sub">${escapeHtml(renderTimeAgo(snapshot.started_at, nowSecs))}</span>
    </div>
    ${banner}
    ${rowsHtml}
    ${renderActions(snapshot)}
  </div>`;
}

/**
 * Setup panel controller. Handles event subscription, mount-time fetch, and
 * action button delegation.
 */
export class SetupPanel {
  private host: HTMLElement;
  private generation = 0;
  private mounted = false;
  private pending = new Set<string>();
  private unlisten: UnlistenFn | null = null;
  private snapshot: SetupSnapshot | null = null;
  private clickHandler: ((e: MouseEvent) => void) | null = null;
  private rerenderTimer: ReturnType<typeof setInterval> | null = null;

  constructor(host: HTMLElement) {
    this.host = host;
  }

  async mount(): Promise<void> {
    const generation = ++this.generation;
    this.mounted = true;
    this.pending = new Set();
    // Subscribe BEFORE the synchronous fetch so we don't miss an emit
    // arriving between the two.
    const unlisten = await listen<SetupSnapshot>(EVENT_NAME, (event) => {
      if (generation !== this.generation) return;
      this.snapshot = event.payload;
      this.render();
    });

    if (generation !== this.generation) { unlisten(); return; }
    this.unlisten = unlisten;
    const result = await commands.deploymentSetupGetSnapshot();
    if (generation !== this.generation) return;
    if (result.status === 'ok') {
      this.snapshot = result.data;
    }

    this.bindClickHandler();
    this.startRerenderTimer();
    this.render();
  }

  unmount(): void {
    this.mounted = false;
    ++this.generation;
    this.pending.clear();
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
    if (this.clickHandler) {
      this.host.removeEventListener('click', this.clickHandler);
      this.clickHandler = null;
    }
    if (this.rerenderTimer) {
      clearInterval(this.rerenderTimer);
      this.rerenderTimer = null;
    }
    this.host.innerHTML = '';
  }

  private bindClickHandler(): void {
    this.clickHandler = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      if (!target) return;
      const actionEl = target.closest<HTMLElement>('[data-setup-action]');
      if (!actionEl) return;
      event.preventDefault();
      const action = actionEl.dataset.setupAction;
      switch (action) {
        case 'visit': {
          const host = actionEl.dataset.host;
          if (!host) return;
          void openExternal(`https://${host}/`).catch(() => {});
          break;
        }
        case 'recheck':
          void this.runAction(action, () => commands.deploymentSetupRecheck());
          break;
        case 'dismiss':
          void this.runAction(action, () => commands.deploymentSetupDismiss());
          break;
        case 'send-logs':
          void this.runAction(action, () => commands.sendLogs());
          break;
      }
    };
    this.host.addEventListener('click', this.clickHandler);
  }

  private async runAction(action: string, execute: () => Promise<{ status: string; error?: unknown }>): Promise<void> {
    if (!this.mounted || this.pending.has(action)) return;
    const generation = this.generation;
    this.pending.add(action);
    this.renderPending();
    try {
      const result = await execute();
      if (result.status === 'error') console.warn(`[setup-panel] ${action} failed:`, result.error);
    } catch (error) {
      console.warn(`[setup-panel] ${action} failed:`, error);
    } finally {
      if (generation === this.generation) {
        this.pending.delete(action);
        this.renderPending();
      }
    }
  }

  /** Busy is attributes only: a label swap would resize the button and push its neighbours. */
  private renderPending(): void {
    this.host.querySelectorAll<HTMLElement>('[data-setup-action]').forEach((el) => {
      const busy = this.pending.has(el.dataset.setupAction!);
      el.setAttribute('aria-busy', String(busy));
      el.setAttribute('aria-disabled', String(busy));
      if (el instanceof HTMLButtonElement) el.disabled = busy;
    });
  }

  /**
   * Re-render every 30s so "started 2m ago" updates without needing a new
   * tick from Rust. Cheap; the snapshot doesn't change, only the relative time.
   */
  private startRerenderTimer(): void {
    this.rerenderTimer = setInterval(() => this.render(), 30_000);
  }

  private render(): void {
    if (!this.mounted) return;
    if (!this.snapshot) {
      this.host.innerHTML = '';
      this.host.style.display = 'none';
      return;
    }
    const nowSecs = Math.floor(Date.now() / 1000);
    const html = renderPanel(this.snapshot, nowSecs);
    if (!html) {
      this.host.innerHTML = '';
      this.host.style.display = 'none';
      return;
    }
    Idiomorph.morph(this.host, html, { morphStyle: 'innerHTML' });
    this.host.style.display = '';
    this.renderPending();
  }
}
