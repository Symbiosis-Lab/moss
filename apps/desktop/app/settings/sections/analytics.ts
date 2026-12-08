/**
 * Analytics Settings Section
 *
 * Local-first analytics dashboard. Syncs raw events from the server into the
 * local events log, reads them back through `readAnalyticsEvents` (which owns
 * where that log lives), then aggregates locally. Shows:
 * - Date range selector (7d, 30d, 90d, 6m)
 * - Total visits (filter-aware)
 * - Time-series sparkline (filter-aware)
 * - Geography choropleth (always global — no country filter applied)
 * - Pages, Referrers, Browsers, OS, Screen sizes, Campaigns, Events
 *   (all filter-aware — real per-country breakdowns)
 * - Last synced timestamp
 *
 * Empty state when no events are available locally.
 */

import { commands } from '../../bindings';
import type { HookOutcome } from '../../bindings';
import type { SettingsSection } from './base-section';
import type { AggregatedAnalytics } from './analytics-aggregate';
import { aggregate, aggregateAllPeriods, aggregateCounts } from './analytics-aggregate';
import { parseEventsJsonl } from './analytics-events';
import type { EventRow } from './analytics-events';
import { createStateMessage } from '@symbiosis-lab/moss-ui/ui/shared/ui/state-message';
import { renderGeoMap } from './geo-map';
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { BackgroundPoller } from './background-poller';
import {
  DATE_RANGES,
  createHeader,
  createFilterChip,
  createTotalVisits,
  createTimeSeries,
  createPagesTable,
  createBarChart,
  createTable,
  createEngagement,
  createLastSynced,
} from './analytics-widgets';

// `AnalyticsResult` is section-internal state — four rendering modes.
// `unauthorized` is surfaced when the project-open pull_site_data hook returned
// a "not authorized" failure (server revoked the local pubkey). It renders a
// "Re-verify email" CTA that switches to the Deployment tab.
export type AnalyticsResult =
  | { kind: 'ok'; analytics: AggregatedAnalytics }
  | { kind: 'empty' }
  | { kind: 'error'; message: string }
  | { kind: 'unauthorized'; message: string };

export interface AnalyticsSectionOptions {
  /**
   * Outcome of the `pull_site_data` hook from the project-open coordinator.
   * When `failed`, the section renders an inline error state instead of the
   * dashboard so the Analytics tab never appears empty after a server error.
   */
  initialPullOutcome?: HookOutcome;
}

// Matches variations like "Not authorized", "not authorised" (en-GB).
const NOT_AUTHORIZED_RE = /not authori[sz]ed/i;

// --- Section ---

export class AnalyticsSection implements SettingsSection {
  readonly id = 'analytics';

  private container: HTMLElement | null = null;
  private selectedRange: number = 30; // default 30 days
  private countryFilter: string | null = null; // ISO-2 or null; reset on unmount
  private result: AnalyticsResult = { kind: 'empty' };
  /** Cached parsed events — populated by loadLocalAnalytics(), reused by rerender(). */
  private events: readonly EventRow[] = [];
  /**
   * Pull hook outcome captured at construction time. If `failed`, mount()
   * skips analytics sync and renders an error/re-verify state instead.
   * Cleared after the first mount so subsequent refresh() calls re-sync.
   */
  private initialPullOutcome: HookOutcome | undefined;
  private bgPoller: BackgroundPoller | null = null;

  constructor(options: AnalyticsSectionOptions = {}) {
    this.initialPullOutcome = options.initialPullOutcome;
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;

    // Create the background poller unconditionally and BEFORE any early return,
    // so it always exists. The failed-outcome path below returns early without
    // running a sync, but a later refresh() will call runBackgroundSync() whose
    // showOfflineHint() must have a live poller to append the hint to.
    this.bgPoller = new BackgroundPoller({
      hintContainer: () => this.container,
      onRetry: () => this.runBackgroundSync(),
    });
    this.bgPoller.start();

    // If the project-open pull_site_data hook failed, surface that inline
    // rather than running the sync (which will just fail again the same way).
    // Consumed once — a subsequent refresh() re-tries the sync.
    const pending = this.initialPullOutcome;
    this.initialPullOutcome = undefined;
    if (pending && pending.kind === 'failed') {
      this.result = NOT_AUTHORIZED_RE.test(pending.error)
        ? { kind: 'unauthorized', message: pending.error }
        : { kind: 'error', message: pending.error };
      this.render();
      return;
    }

    // Immediate local paint
    this.result = await this.loadLocalAnalytics();
    this.render();

    // Background sync
    this.runBackgroundSync();
  }

  unmount(): void {
    this.bgPoller?.destroy();
    this.bgPoller = null;
    if (this.container) {
      this.container.innerHTML = '';
    }
    this.container = null;
    this.countryFilter = null;
  }

  async refresh(): Promise<void> {
    if (!this.container) return;
    // Re-run local paint first
    this.result = await this.loadLocalAnalytics();
    // Clear the offline hint before swapping innerHTML so bgPoller never holds
    // a detached node after the DOM is replaced.
    this.bgPoller?.clearOfflineHint();
    this.container.innerHTML = '';
    this.render();
    // Then re-sync in background
    this.runBackgroundSync();
  }

  // --- Data loading ---

  /**
   * Read the cached events log from disk (local, no network), parse it, cache
   * the events, and compute AggregatedAnalytics.
   *
   * Used for immediate paint on mount/refresh. Network sync happens
   * separately in runBackgroundSync().
   *
   * The panel does not know where the log lives — `readAnalyticsEvents` owns
   * that. The plugin file API fences off `.moss/` to keep third-party plugins
   * away from the identity secret, so the panel must not read the file through it.
   */
  private async loadLocalAnalytics(): Promise<AnalyticsResult> {
    const fileResult = await commands.readAnalyticsEvents();
    if (fileResult.status !== 'ok') {
      // The log exists but could not be read. That is a failure, not an empty
      // site, and it must not be drawn as one — an empty dashboard would tell
      // the user their site has no traffic.
      console.error('[analytics] readAnalyticsEvents failed:', fileResult.error);
      this.events = [];
      return { kind: 'error', message: fileResult.error };
    }

    if (fileResult.data === null) {
      // No moss-hosted log: the site's counts may come from an analytics plugin.
      this.events = [];
      return this.loadPluginCounts();
    }

    const events = parseEventsJsonl(fileResult.data);
    this.events = events;

    if (events.length === 0) {
      return { kind: 'empty' };
    }

    const now = Math.floor(Date.now() / 1000);
    const { daily, periods } = aggregateAllPeriods(events, now);
    const analytics: AggregatedAnalytics = { daily, periods, lastUpdated: now };
    return { kind: 'ok', analytics };
  }

  /** The daily counts an analytics plugin read back, or the empty state when there are none. */
  private async loadPluginCounts(): Promise<AnalyticsResult> {
    const counts = await commands.readAnalyticsVisits();
    if (counts.status !== 'ok') return { kind: 'error', message: counts.error };
    if (counts.data.length === 0) return { kind: 'empty' };
    const now = Math.floor(Date.now() / 1000);
    return { kind: 'ok', analytics: { ...aggregateCounts(counts.data, now), lastUpdated: now } };
  }

  /**
   * Fire-and-forget: sync new events from the server, then re-read local
   * data on success and re-render. Shows an offline hint via BackgroundPoller
   * on failure; clears it on success.
   */
  private runBackgroundSync(): void {
    const doSync = async () => {
      const syncResult = await commands.syncAnalyticsEvents().catch((err: unknown) => {
        console.warn('[analytics] syncAnalyticsEvents threw:', err);
        return null;
      });

      if (!this.container) return; // unmounted during sync

      if (syncResult === null || syncResult.status === 'error') {
        if (syncResult?.status === 'error') {
          console.warn('[analytics] syncAnalyticsEvents returned error:', syncResult.error);
        }
        const failure = syncResult?.status === 'error' ? syncResult.error : null;
        this.bgPoller?.showOfflineHint(failure?.kind === 'refused' ? { words: failure.words } : 'offline');
        return;
      }

      // Sync succeeded: clear hint and refresh from local file. Clearing the
      // hint also detaches it before the innerHTML swap below, so bgPoller
      // never holds a node that no longer lives in the DOM.
      this.bgPoller?.clearOfflineHint();
      const freshResult = await this.loadLocalAnalytics();
      if (!this.container) return;
      this.result = freshResult;
      this.container.innerHTML = '';
      this.render();
    };

    void doSync();
  }

  // --- Rendering ---

  private render(): void {
    if (!this.container) return;

    switch (this.result.kind) {
      case 'ok':
        this.renderDashboard(this.result.analytics);
        return;
      case 'empty':
        this.renderEmptyState();
        return;
      case 'error':
        this.renderErrorState(this.result.message);
        return;
      case 'unauthorized':
        this.renderUnauthorizedState();
        return;
      default: {
        // Exhaustiveness guard: TS will complain here if AnalyticsResult
        // grows a new variant and this switch forgets to handle it.
        const _exhaustive: never = this.result;
        return _exhaustive;
      }
    }
  }

  /**
   * Shown when the project-open pull_site_data hook returned a "not authorized"
   * failure — the local pubkey has been revoked server-side (e.g. another device
   * re-verified the email). Prompt the user to re-verify via the Deployment tab.
   */
  private renderUnauthorizedState(): void {
    if (!this.container) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'moss-settings-section';

    const stateEl = createStateMessage({
      variant: 'error',
      icon: '\u26A0',
      title: t('analytics.title_unavailable'),
      description: t('analytics.unauthorized_desc'),
      action: {
        label: t('analytics.reverify_email'),
        onClick: () => {
          // Route through the event bus — app.ts owns the SettingsModal
          // reference and will open the Deployment tab.
          eventBus.emit(Events.OPEN_SETTINGS_MODAL, { section: 'deployment' });
        },
      },
    });

    wrapper.appendChild(stateEl);
    this.container.appendChild(wrapper);
  }

  private renderEmptyState(): void {
    if (!this.container) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'moss-settings-section';
    wrapper.appendChild(createStateMessage({
      variant: 'empty',
      icon: '\u2014',
      title: t('analytics.no_data'),
      description: t('analytics.syncs_note'),
    }));
    this.container.appendChild(wrapper);
  }

  /**
   * Shown when rendering fails for a structural reason (should be rare now
   * that we go via events.jsonl, but kept for forward-compat).
   */
  private renderErrorState(message: string): void {
    if (!this.container) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'moss-settings-section';

    // Build state message without a built-in action (two buttons needed below)
    const stateEl = createStateMessage({
      variant: 'error',
      icon: '\u26A0',
      title: message,
    });

    // Two-button action row — centered to match the centred state layout
    const actions = document.createElement('div');
    actions.className = 'moss-state__action moss-error-actions';

    const retry = document.createElement('button');
    retry.type = 'button';
    retry.className = 'moss-btn moss-btn-primary';
    retry.textContent = t('analytics.retry');
    retry.addEventListener('click', () => {
      void this.refresh();
    });
    actions.appendChild(retry);

    const dismiss = document.createElement('button');
    dismiss.type = 'button';
    dismiss.className = 'moss-btn moss-btn-secondary';
    dismiss.textContent = t('analytics.dismiss');
    // Dismissal is session-local: we set result to empty and re-render so the
    // user can get out of the error view immediately. The next `refresh()`
    // re-reads from disk, so a still-failing sync will surface the error again.
    dismiss.addEventListener('click', () => {
      this.result = { kind: 'empty' };
      if (this.container) {
        this.container.innerHTML = '';
        this.render();
      }
    });
    actions.appendChild(dismiss);

    stateEl.appendChild(actions);
    wrapper.appendChild(stateEl);
    this.container.appendChild(wrapper);
  }

  private renderDashboard(data: AggregatedAnalytics): void {
    if (!this.container) return;

    const now = data.lastUpdated;

    // Global period breakdown (used for geography and as base for KPIs).
    const p = data.periods?.[this.selectedRange];
    if (!p) {
      this.renderEmptyState();
      return;
    }

    // When a country filter is active, compute a filtered breakdown for KPIs
    // and all downstream sections except geography. Geography always uses the
    // global (unfiltered) data so the choropleth remains readable.
    const filteredP = this.countryFilter
      ? aggregate(this.events, { period: this.selectedRange as 7 | 30 | 90 | 180, country: this.countryFilter, now })
      : p;

    // Filtered daily series for the sparkline.
    const filteredDaily: Record<string, number> = this.countryFilter
      ? (() => {
          const result = aggregateAllPeriods(this.events, now, this.countryFilter);
          return result.daily;
        })()
      : data.daily;

    const wrapper = document.createElement('div');
    wrapper.className = 'moss-analytics-dashboard';

    // 1. Header with date range selector
    wrapper.appendChild(
      createHeader(this.selectedRange, (days) => {
        this.selectedRange = days;
        this.rerender();
      }),
    );

    // 2. Filter chip (rendered only when country filter is active)
    if (this.countryFilter) {
      const iso2 = this.countryFilter;
      wrapper.appendChild(
        createFilterChip(iso2, () => {
          this.countryFilter = null;
          this.rerender();
        }),
      );
    }

    // 3. Header total views (filter-aware via filteredP)
    wrapper.appendChild(
      createTotalVisits(filteredP.uniqueVisitors, filteredP.totalVisits, filteredP.previousPeriodVisits, this.getRangeLabel()),
    );

    // 4. Time-series sparkline — uses filteredDaily (country-filtered)
    if (filteredDaily && Object.keys(filteredDaily).length > 0) {
      wrapper.appendChild(createTimeSeries(filteredDaily, this.selectedRange));
    }

    // 5. Geography: full-width choropleth + ranked list. Always uses global
    // (unfiltered) data so the map stays readable when a country is selected.
    if (p.countries.length > 0 || this.countryFilter !== null) {
      const geoSection = document.createElement('div');
      geoSection.style.marginBottom = '24px';

      const sectionTitle = document.createElement('div');
      sectionTitle.className = 'moss-settings-section-title';
      sectionTitle.textContent = t('analytics.section_geography');
      geoSection.appendChild(sectionTitle);

      geoSection.appendChild(renderGeoMap({
        countries: p.countries,
        selected: this.countryFilter,
        onSelect: (iso2) => {
          this.countryFilter = iso2;
          this.rerender();
        },
        onHover: () => {
          // Cross-highlight within the block is handled by renderGeoMap itself.
        },
      }));

      wrapper.appendChild(geoSection);
    }

    // 6. Downstream breakdowns — all use filteredP (real per-country data
    // when a filter is active, global data otherwise).

    // a. Pages table
    if (filteredP.topPages.length > 0) {
      wrapper.appendChild(createPagesTable(filteredP.topPages));
    }

    // b. Referrers (full-width)
    if (filteredP.topReferrers.length > 0) {
      const refSection = document.createElement('div');
      refSection.style.marginBottom = '24px';
      refSection.appendChild(createBarChart(
        t('analytics.section_referrers'),
        filteredP.topReferrers.map(r => ({ label: r.referrer || '(direct)', value: r.views })),
      ));
      wrapper.appendChild(refSection);
    }

    // c. Browser + OS (two-column)
    if ((filteredP.browsers?.length ?? 0) > 0 || (filteredP.operatingSystems?.length ?? 0) > 0) {
      const techCols = document.createElement('div');
      techCols.style.cssText = 'display: grid; grid-template-columns: 1fr 1fr; gap: 24px; margin-bottom: 24px;';
      if (filteredP.browsers && filteredP.browsers.length > 0) {
        techCols.appendChild(createBarChart(t('analytics.section_browsers'), filteredP.browsers.map(b => ({ label: b.browser, value: b.views }))));
      }
      if (filteredP.operatingSystems && filteredP.operatingSystems.length > 0) {
        techCols.appendChild(createBarChart(t('analytics.section_os'), filteredP.operatingSystems.map(o => ({ label: o.os, value: o.views }))));
      }
      if ((filteredP.browsers?.length ?? 0) > 0 !== (filteredP.operatingSystems?.length ?? 0) > 0) {
        techCols.style.gridTemplateColumns = '1fr'; // dynamic: collapse to single col
      }
      wrapper.appendChild(techCols);
    }

    // d. Screen size distribution
    if (filteredP.screenBuckets && filteredP.screenBuckets.length > 0) {
      const screenSection = document.createElement('div');
      screenSection.style.marginBottom = '24px';
      screenSection.appendChild(createBarChart(t('analytics.section_screens'), filteredP.screenBuckets.map(s => ({ label: s.bucket, value: s.views }))));
      wrapper.appendChild(screenSection);
    }

    // e. Campaigns
    if (filteredP.utmSources.length > 0) {
      wrapper.appendChild(createTable(
        t('analytics.section_campaigns'),
        [{ label: t('analytics.col_source') }, { label: t('analytics.col_medium') }, { label: t('analytics.col_campaign') }, { label: t('analytics.col_views'), numeric: true }],
        filteredP.utmSources.map((u) => [u.source, u.medium, u.campaign, u.views]),
      ));
    }

    // f. How pages were read
    if (filteredP.engagement) {
      wrapper.appendChild(createEngagement(filteredP.engagement));
    }

    // g. Named clicks, links out, downloads: one row per target, its count and distinct visitors
    const targetTables = [
      [t('analytics.section_events'), t('analytics.col_event'), filteredP.events],
      [t('analytics.section_links_out'), t('analytics.col_site'), filteredP.linksOut],
      [t('analytics.section_downloads'), t('analytics.col_file'), filteredP.downloads],
    ] as const;
    for (const [title, first, targets] of targetTables) {
      if (targets.length === 0) continue;
      wrapper.appendChild(createTable(
        title,
        [{ label: first }, { label: t('analytics.col_count'), numeric: true }, { label: t('analytics.col_visitors'), numeric: true }],
        targets.map((x) => [x.event, x.count, x.visitors]),
      ));
    }

    // 7. Last synced timestamp (always last, regardless of filter)
    wrapper.appendChild(createLastSynced(data.lastUpdated));

    this.container.appendChild(wrapper);
  }

  // --- Re-render helper ---

  /** Re-render from cached events without re-syncing. Used on filter/range changes. */
  private rerender(): void {
    if (!this.container) return;
    this.container.innerHTML = '';
    // Re-aggregate from cached events so filter changes are instant.
    if (this.events.length > 0 && this.result.kind === 'ok') {
      const now = Math.floor(Date.now() / 1000);
      const { daily, periods } = aggregateAllPeriods(this.events, now);
      this.result = { kind: 'ok', analytics: { daily, periods, lastUpdated: now } };
    }
    this.render();
  }

  // --- Helpers ---

  private getRangeLabel(): string {
    const range = DATE_RANGES.find(r => r.days === this.selectedRange);
    return range?.label ?? `${this.selectedRange}d`;
  }
}
