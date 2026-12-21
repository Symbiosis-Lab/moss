/**
 * Pure aggregation layer for local-first analytics.
 *
 * Computes PeriodBreakdowns from a raw EventRow[] on the client, so each
 * filter change is a local recompute. No I/O — takes events in, returns the
 * AggregatedAnalytics shape the renderer already consumes.
 */

import { VISIBLE_RANGES, type EventRow, type RowKind } from './analytics-events';

// ---------------------------------------------------------------------------
// Output types
// ---------------------------------------------------------------------------

/** Per-period breakdown returned by aggregate() and aggregateAllPeriods(). */
export interface PeriodBreakdown {
  totalVisits: number;
  /** Distinct visitor codes among visits; null when no visit has a code. */
  uniqueVisitors: number | null;
  previousPeriodVisits: number;
  topPages: Array<{ path: string; views: number }>;
  topReferrers: Array<{ referrer: string; views: number }>;
  countries: Array<{ country: string; views: number }>;
  browsers: Array<{ browser: string; views: number }>;
  operatingSystems: Array<{ os: string; views: number }>;
  screenBuckets: Array<{ bucket: string; views: number }>;
  utmSources: Array<{ source: string; medium: string | null; campaign: string | null; views: number }>;
  /** Named clicks. */
  events: CountedTarget[];
  /** Hosts of other sites readers clicked through to. */
  linksOut: CountedTarget[];
  /** Same-site file paths readers clicked. */
  downloads: CountedTarget[];
  /** Null when no page view in the period reported how it was read. */
  engagement: Engagement | null;
}

export interface CountedTarget { event: string; count: number; visitors: number }

export interface Engagement {
  /** Page views that reported scroll depth and time on screen. */
  views: number;
  /** Of those, the ones that scrolled past the middle (depth 75 or 100). */
  readPastHalf: number;
  /** Ranges in VISIBLE_RANGES order, empty ones left out. */
  visible: Array<{ range: (typeof VISIBLE_RANGES)[number]; views: number }>;
}

/** Full analytics payload: daily time series + all four standard period breakdowns. */
export interface AggregatedAnalytics {
  daily: Record<string, number>;
  periods: Record<number, PeriodBreakdown>;
  lastUpdated: number;
}

export interface AggregateOptions {
  /** Period in days. Must be one of 7, 30, 90, 180. */
  period: 7 | 30 | 90 | 180;
  /** ISO-2 country filter (case-insensitive). If set, only events with country === filter are counted. */
  country?: string;
  /** Unix seconds; usually Date.now()/1000. Injectable for testing. */
  now: number;
}

/** Count occurrences of each key in an array of strings. */
function countBy(values: string[]): Map<string, number> {
  const map = new Map<string, number>();
  for (const v of values) {
    map.set(v, (map.get(v) ?? 0) + 1);
  }
  return map;
}

/** Sort a Map by value descending, return as array of [key, count] pairs. */
function sortedDesc(map: Map<string, number>): Array<[string, number]> {
  return [...map.entries()].sort((a, b) => b[1] - a[1]);
}

/**
 * Reduce an event array into a PeriodBreakdown. Filters by timestamp
 * (events within the last `period` days) and optionally by country.
 * Visit metrics count pageview rows only; every other kind feeds its own table.
 */
export function aggregate(
  events: readonly EventRow[],
  opts: AggregateOptions,
): PeriodBreakdown {
  const { period, now } = opts;
  const countryFilter = opts.country?.toUpperCase();

  const windowStart = now - period * 86400;
  const prevWindowStart = windowStart - period * 86400;

  // Apply country filter uniformly (including countries breakdown).
  const applyFilter = (e: EventRow): boolean => {
    if (countryFilter === undefined) return true;
    return (e.country?.toUpperCase() ?? '') === countryFilter;
  };

  const byKind = new Map<RowKind, EventRow[]>();
  let previousPeriodVisits = 0;

  for (const e of events) {
    if (!applyFilter(e)) continue;

    if (e.ts >= windowStart) {
      const rows = byKind.get(e.kind);
      if (rows) rows.push(e);
      else byKind.set(e.kind, [e]);
    } else if (e.ts >= prevWindowStart && e.kind === 'pageview') {
      previousPeriodVisits++;
    }
  }

  const visits = byKind.get('pageview') ?? [];
  const totalVisits = visits.length;

  const visitorCodes = new Set<string>();
  for (const v of visits) {
    if (v.visitor) visitorCodes.add(v.visitor);
  }
  const uniqueVisitors = visitorCodes.size === 0 ? null : visitorCodes.size;

  // topPages — group by path over page visits, top 20.
  const pageCounts = countBy(visits.map((e) => e.path));
  const topPages = sortedDesc(pageCounts)
    .slice(0, 20)
    .map(([path, views]) => ({ path, views }));

  // topReferrers — skip null/empty, top 10.
  const refCounts = countBy(
    visits.flatMap((e) => (e.referrer && e.referrer !== '' ? [e.referrer] : [])),
  );
  const topReferrers = sortedDesc(refCounts)
    .slice(0, 10)
    .map(([referrer, views]) => ({ referrer, views }));

  // countries — skip null/empty, top 10.
  const countryCounts = countBy(
    visits.flatMap((e) => (e.country && e.country !== '' ? [e.country] : [])),
  );
  const countries = sortedDesc(countryCounts)
    .slice(0, 10)
    .map(([country, views]) => ({ country, views }));

  // browsers — skip null/empty, top 10.
  const browserCounts = countBy(
    visits.flatMap((e) => (e.browser && e.browser !== '' ? [e.browser] : [])),
  );
  const browsers = sortedDesc(browserCounts)
    .slice(0, 10)
    .map(([browser, views]) => ({ browser, views }));

  // operatingSystems — group by os, skip null/empty, top 10.
  const osCounts = countBy(
    visits.flatMap((e) => (e.os && e.os !== '' ? [e.os] : [])),
  );
  const operatingSystems = sortedDesc(osCounts)
    .slice(0, 10)
    .map(([os, views]) => ({ os, views }));

  // screenBuckets — group by screen, skip null/empty, ALL buckets (no truncation).
  const screenCounts = countBy(
    visits.flatMap((e) => (e.screen && e.screen !== '' ? [e.screen] : [])),
  );
  const screenBuckets = sortedDesc(screenCounts)
    .map(([bucket, views]) => ({ bucket, views }));

  // utmSources — group by (source, medium, campaign), skip null source, top 10.
  const utmMap = new Map<string, PeriodBreakdown['utmSources'][number]>();
  for (const e of visits) {
    if (e.utmSource === null || e.utmSource === '') continue;
    const key = `${e.utmSource}\0${e.utmMedium ?? ''}\0${e.utmCampaign ?? ''}`;
    const existing = utmMap.get(key);
    if (existing) {
      existing.views++;
    } else {
      utmMap.set(key, { source: e.utmSource, medium: e.utmMedium, campaign: e.utmCampaign, views: 1 });
    }
  }
  const utmSources = [...utmMap.values()]
    .sort((a, b) => b.views - a.views)
    .slice(0, 10);

  const engaged = byKind.get('engage') ?? [];
  const visibleCounts = countBy(engaged.flatMap((e) => (e.visible ? [e.visible] : [])));
  const engagement = engaged.length === 0 ? null : {
    views: engaged.length,
    readPastHalf: engaged.filter((e) => (e.scroll ?? 0) >= 75).length,
    visible: VISIBLE_RANGES.flatMap((range) => {
      const views = visibleCounts.get(range);
      return views ? [{ range, views }] : [];
    }),
  };

  return {
    totalVisits,
    uniqueVisitors,
    previousPeriodVisits,
    topPages,
    topReferrers,
    countries,
    browsers,
    operatingSystems,
    screenBuckets,
    utmSources,
    events: countTargets(byKind.get('click') ?? []),
    linksOut: countTargets(byKind.get('out') ?? []),
    downloads: countTargets(byKind.get('download') ?? []),
    engagement,
  };
}

/** Group rows by `event` (a click name, host or path): count and distinct visitor codes, top 10. */
function countTargets(rows: readonly EventRow[]): CountedTarget[] {
  const byTarget = new Map<string, { count: number; visitors: Set<string> }>();
  for (const r of rows) {
    if (r.event === null) continue;
    const entry = byTarget.get(r.event) ?? { count: 0, visitors: new Set<string>() };
    entry.count++;
    if (r.visitor) entry.visitors.add(r.visitor);
    byTarget.set(r.event, entry);
  }
  return [...byTarget.entries()]
    .sort((a, b) => b[1].count - a[1].count)
    .slice(0, 10)
    .map(([event, { count, visitors }]) => ({ event, count, visitors: visitors.size }));
}

const PERIODS = [7, 30, 90, 180] as const;
/** Days the daily series holds: the longest period. */
const DAILY_DAYS = PERIODS[PERIODS.length - 1];

/**
 * Build the full AggregatedAnalytics payload — daily time series +
 * all four standard periods — from an event array. Replaces the
 * server-side aggregateAnalytics shape entirely.
 *
 * `lastUpdated` should be set by the caller (the sync layer) since
 * it reflects "when we last pulled", not "when the newest event was".
 */
export function aggregateAllPeriods(
  events: readonly EventRow[],
  now: number,
  country?: string,
): Omit<AggregatedAnalytics, 'lastUpdated'> {
  const countryFilter = country?.toUpperCase();

  // daily: last 180 local calendar days, apply country filter if present.
  const fullCutoff = now - DAILY_DAYS * 86400;

  // Pre-populate all 180 days with zero so missing days appear in the result.
  // Steps by calendar day, not 86400 seconds, so a DST change keeps one key per day.
  const today = new Date(now * 1000);
  const daily: Record<string, number> = {};
  for (let i = 0; i < DAILY_DAYS; i++) {
    const day = new Date(today);
    day.setDate(today.getDate() - i);
    daily[localDayKey(day.getTime() / 1000)] = 0;
  }

  for (const e of events) {
    if (e.ts < fullCutoff || e.kind !== 'pageview') continue;
    if (countryFilter !== undefined && (e.country?.toUpperCase() ?? '') !== countryFilter) continue;
    const key = localDayKey(e.ts);
    if (key in daily) {
      daily[key]++;
    }
  }

  // periods: compute all four standard breakdowns.
  const periods: Record<number, PeriodBreakdown> = {};
  for (const period of PERIODS) {
    periods[period] = aggregate(events, { period, now, country });
  }

  return { daily, periods };
}

/** YYYY-MM-DD for a unix-seconds timestamp, in the owner's local time zone. */
export function localDayKey(ts: number): string {
  const date = new Date(ts * 1000);
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/** Visits to one page on one day, as an analytics plugin reads them back. */
export interface DailyCount { date: string; path: string; visits: number }

/**
 * The same payload from the per-page daily counts an analytics plugin reads
 * back. Counts carry no visitor, referrer, country or device, so those
 * breakdowns stay empty and the dashboard draws only the visits and pages.
 */
export function aggregateCounts(counts: readonly DailyCount[], now: number): Omit<AggregatedAnalytics, 'lastUpdated'> {
  const dayKey = (daysAgo: number) => localDayKey(now - daysAgo * 86400);
  const daily: Record<string, number> = {};
  for (let i = 0; i < DAILY_DAYS; i++) daily[dayKey(i)] = 0;
  for (const c of counts) if (c.date in daily) daily[c.date] += c.visits;

  const sum = (rows: readonly DailyCount[]) => rows.reduce((n, c) => n + c.visits, 0);
  const periods: Record<number, PeriodBreakdown> = {};
  for (const period of PERIODS) {
    const start = dayKey(period - 1);
    const inPeriod = counts.filter((c) => c.date >= start);
    const pages = new Map<string, number>();
    for (const c of inPeriod) pages.set(c.path, (pages.get(c.path) ?? 0) + c.visits);
    periods[period] = {
      totalVisits: sum(inPeriod),
      uniqueVisitors: null,
      previousPeriodVisits: sum(counts.filter((c) => c.date < start && c.date >= dayKey(2 * period - 1))),
      topPages: sortedDesc(pages).slice(0, 20).map(([path, views]) => ({ path, views })),
      topReferrers: [], countries: [], browsers: [], operatingSystems: [], screenBuckets: [], utmSources: [],
      events: [], linksOut: [], downloads: [], engagement: null,
    };
  }
  return { daily, periods };
}
