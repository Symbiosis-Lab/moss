import { describe, it, expect } from 'vitest';
import { aggregate, aggregateAllPeriods, aggregateCounts, localDayKey } from '../analytics-aggregate';
import type { AggregateOptions } from '../analytics-aggregate';
import { parseEventsJsonl, type EventRow } from '../analytics-events';

/**
 * Fixed "now" for reproducibility: 2026-04-19 ~00:00:00 UTC.
 * Chosen so computed cutoff timestamps are easy to reason about.
 */
const NOW = 1776000000; // Unix seconds

/** Shorthand to build an EventRow with defaults for optional fields. */
function makeEvent(overrides: Partial<EventRow> & { id: number; ts: number; path: string }): EventRow {
  return {
    referrer: null,
    country: null,
    browser: null,
    os: null,
    screen: null,
    utmSource: null,
    utmMedium: null,
    event: null,
    visitor: null,
    utmCampaign: null,
    scroll: null,
    visible: null,
    kind: overrides.event ? 'click' : 'pageview',
    ...overrides,
  };
}

/**
 * Test fixture: ≥30 events covering different countries, browsers, paths,
 * referrers, UTM params, and custom events across timestamps in the last 180
 * days relative to NOW = 1776000000.
 *
 * Timestamps are given as offsets from NOW so it's easy to see which window
 * each event falls into:
 *   - NOW - 1d  = NOW - 86400       → in all windows (7d, 30d, 90d, 180d)
 *   - NOW - 6d  = NOW - 518400      → in 7d/30d/90d/180d windows
 *   - NOW - 8d  = NOW - 691200      → NOT in 7d window; in 30d/90d/180d
 *   - NOW - 29d = NOW - 2505600     → in 30d/90d/180d windows
 *   - NOW - 31d = NOW - 2678400     → NOT in 30d window; in 90d/180d
 *   - NOW - 89d = NOW - 7689600     → in 90d/180d windows
 *   - NOW - 91d = NOW - 7862400     → NOT in 90d; in 180d
 *   - NOW - 179d = NOW - 15465600   → in 180d window
 *   - NOW - 181d = NOW - 15638400   → NOT in any window (older than 180d)
 */
const FIXTURES: EventRow[] = [
  // -- Events clearly in the 7d window (ts >= NOW - 7*86400) --
  makeEvent({ id: 1, ts: NOW - 86400,  path: '/',       country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://twitter.com', utmSource: 'twitter', utmMedium: 'social' }),
  makeEvent({ id: 2, ts: NOW - 86400,  path: '/blog',   country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://twitter.com', utmSource: 'twitter', utmMedium: 'social' }),
  makeEvent({ id: 3, ts: NOW - 86400,  path: '/about',  country: 'GB', browser: 'Firefox', os: 'Windows', screen: 'desktop', referrer: 'https://google.com' }),
  makeEvent({ id: 4, ts: NOW - 86400,  path: '/',       country: 'GB', browser: 'Firefox', os: 'Windows', screen: 'mobile'  }),
  makeEvent({ id: 5, ts: NOW - 86400,  path: '/blog',   country: 'US', browser: 'Safari',  os: 'iOS',     screen: 'mobile',  event: 'signup' }),
  makeEvent({ id: 6, ts: NOW - 172800, path: '/',       country: 'DE', browser: 'Chrome',  os: 'Linux',   screen: 'desktop', referrer: 'https://hn.ycombinator.com', utmSource: 'hackernews' }),
  makeEvent({ id: 7, ts: NOW - 518400, path: '/contact',country: 'FR', browser: 'Safari',  os: 'macOS',   screen: 'desktop' }),
  makeEvent({ id: 8, ts: NOW - 518400, path: '/',       country: 'US', browser: 'Chrome',  os: 'Windows', screen: 'desktop', event: 'click' }),

  // -- Events in 30d window but NOT 7d (ts >= NOW - 30*86400, ts < NOW - 7*86400) --
  makeEvent({ id: 9,  ts: NOW - 691200,  path: '/blog',   country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://reddit.com', utmSource: 'reddit', utmMedium: 'social' }),
  makeEvent({ id: 10, ts: NOW - 691200,  path: '/about',  country: 'CA', browser: 'Edge',    os: 'Windows', screen: 'desktop', referrer: '' }),
  makeEvent({ id: 11, ts: NOW - 864000,  path: '/',       country: 'JP', browser: 'Chrome',  os: 'Android', screen: 'mobile',  referrer: null }),
  makeEvent({ id: 12, ts: NOW - 1296000, path: '/blog',   country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', utmSource: 'newsletter', utmMedium: 'email' }),
  makeEvent({ id: 13, ts: NOW - 1728000, path: '/contact',country: 'AU', browser: 'Safari',  os: 'iOS',     screen: 'mobile',  event: 'signup' }),
  makeEvent({ id: 14, ts: NOW - 2073600, path: '/',       country: 'US', browser: 'Firefox', os: 'macOS',   screen: 'desktop', referrer: 'https://google.com' }),
  makeEvent({ id: 15, ts: NOW - 2505600, path: '/blog',   country: 'GB', browser: 'Chrome',  os: 'Windows', screen: 'desktop', event: 'download' }),

  // -- Events in 90d window but NOT 30d (ts >= NOW - 90*86400, ts < NOW - 30*86400) --
  makeEvent({ id: 16, ts: NOW - 2678400, path: '/',       country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://google.com', utmSource: 'google', utmMedium: 'cpc' }),
  makeEvent({ id: 17, ts: NOW - 3110400, path: '/blog',   country: 'CN', browser: 'Chrome',  os: 'Windows', screen: 'desktop' }),
  makeEvent({ id: 18, ts: NOW - 3628800, path: '/about',  country: 'US', browser: 'Safari',  os: 'macOS',   screen: 'desktop', referrer: 'https://linkedin.com' }),
  makeEvent({ id: 19, ts: NOW - 4665600, path: '/blog',   country: 'IN', browser: 'Chrome',  os: 'Android', screen: 'mobile',  event: 'click' }),
  makeEvent({ id: 20, ts: NOW - 5702400, path: '/',       country: 'BR', browser: 'Chrome',  os: 'Android', screen: 'mobile',  utmSource: 'instagram', utmMedium: 'social' }),
  makeEvent({ id: 21, ts: NOW - 6739200, path: '/contact',country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop' }),
  makeEvent({ id: 22, ts: NOW - 7689600, path: '/blog',   country: 'KR', browser: 'Chrome',  os: 'Windows', screen: 'desktop', event: 'signup' }),

  // -- Events in 180d window but NOT 90d (ts >= NOW - 180*86400, ts < NOW - 90*86400) --
  makeEvent({ id: 23, ts: NOW - 7862400,  path: '/',       country: 'US', browser: 'Firefox', os: 'Linux',   screen: 'desktop', referrer: 'https://hn.ycombinator.com' }),
  makeEvent({ id: 24, ts: NOW - 8640000,  path: '/blog',   country: 'MX', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', utmSource: 'twitter', utmMedium: 'social' }),
  makeEvent({ id: 25, ts: NOW - 10368000, path: '/about',  country: 'US', browser: 'Chrome',  os: 'Windows', screen: 'desktop' }),
  makeEvent({ id: 26, ts: NOW - 11664000, path: '/blog',   country: 'ES', browser: 'Safari',  os: 'iOS',     screen: 'mobile',  event: 'click' }),
  makeEvent({ id: 27, ts: NOW - 12960000, path: '/',       country: 'IT', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://google.com' }),
  makeEvent({ id: 28, ts: NOW - 14169600, path: '/contact',country: 'US', browser: 'Edge',    os: 'Windows', screen: 'desktop', utmSource: 'linkedin', utmMedium: 'b2b' }),
  makeEvent({ id: 29, ts: NOW - 15120000, path: '/blog',   country: 'PL', browser: 'Firefox', os: 'Linux',   screen: 'desktop', event: 'download' }),
  makeEvent({ id: 30, ts: NOW - 15465600, path: '/',       country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop', referrer: 'https://google.com' }),

  // -- Older than 180d — must NOT appear in any breakdown --
  makeEvent({ id: 31, ts: NOW - 15638400, path: '/old',    country: 'US', browser: 'Chrome',  os: 'macOS',   screen: 'desktop' }),
  makeEvent({ id: 32, ts: NOW - 20000000, path: '/ancient',country: 'US', browser: 'IE',      os: 'Windows', screen: 'desktop' }),
];

// Events that are ONLY in the previous 7d window (i.e. NOT in current 7d window,
// but within 7-14d ago) — used for previousPeriodVisits assertion.
const PREV_WINDOW_EVENTS: EventRow[] = [
  makeEvent({ id: 100, ts: NOW - 691200,  path: '/prev', country: 'US' }),  // 8d ago — in 30d window, prev for 7d
  makeEvent({ id: 101, ts: NOW - 777600,  path: '/prev', country: 'US' }),  // 9d ago — in 30d window, prev for 7d
  makeEvent({ id: 102, ts: NOW - 1123200, path: '/prev', country: 'US' }),  // ~13d ago — in prev 7d window
];

// All events combined for most tests
const ALL_EVENTS = [...FIXTURES, ...PREV_WINDOW_EVENTS];

// Helpers
const opts7d = (country?: string): AggregateOptions => ({ period: 7, now: NOW, country });
const opts30d = (country?: string): AggregateOptions => ({ period: 30, now: NOW, country });

describe('aggregate', () => {
  it('counts page visits (event === null) in the current window as totalVisits', () => {
    // 7d window: visits with ts >= NOW - 7*86400
    const windowStart = NOW - 7 * 86400;
    const expected = ALL_EVENTS.filter((e) => e.event === null && e.ts >= windowStart).length;
    const result = aggregate(ALL_EVENTS, opts7d());
    expect(result.totalVisits).toBe(expected);
  });

  it('clicks (event !== null) are excluded from totalVisits', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', event: 'signup' }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/blog' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.totalVisits).toBe(1);
  });

  it('a click on a tracked button is not a visit and does not inflate breakdowns', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', country: 'US', browser: 'Chrome' }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/', country: 'US', browser: 'Chrome', event: 'download-macos' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.totalVisits).toBe(1);
    expect(result.topPages).toEqual([{ path: '/', views: 1 }]);
    expect(result.countries).toEqual([{ country: 'US', views: 1 }]);
    expect(result.browsers).toEqual([{ browser: 'Chrome', views: 1 }]);
    expect(result.events).toEqual([{ event: 'download-macos', count: 1, visitors: 0 }]);
  });

  it('the events breakdown respects the country filter', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', country: 'US', event: 'cta' }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/', country: 'DE', event: 'cta' }),
    ];
    const result = aggregate(events, { period: 7, now: NOW, country: 'US' });
    expect(result.events).toEqual([{ event: 'cta', count: 1, visitors: 0 }]);
  });

  it('a click in the previous window does not count in previousPeriodVisits', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 8 * 86400, path: '/' }),
      makeEvent({ id: 2, ts: NOW - 9 * 86400, path: '/', event: 'download-macos' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.previousPeriodVisits).toBe(1);
  });

  it('counts previousPeriodVisits correctly for 7d period', () => {
    // Previous 7d: ts >= NOW-14*86400 AND ts < NOW-7*86400
    const periodStart = NOW - 7 * 86400;
    const prevStart = periodStart - 7 * 86400;
    const expected = ALL_EVENTS.filter(
      (e) => e.event === null && e.ts >= prevStart && e.ts < periodStart,
    ).length;
    const result = aggregate(ALL_EVENTS, opts7d());
    expect(result.previousPeriodVisits).toBe(expected);
    expect(result.previousPeriodVisits).toBeGreaterThan(0); // Sanity: fixture covers this
  });

  it('topPages counts page visits only and is capped at 20', () => {
    const result = aggregate(ALL_EVENTS, opts30d());
    // /blog over the 30d window: click rows on /blog (ids 5, 15) are excluded
    const windowStart = NOW - 30 * 86400;
    const expectedBlog = ALL_EVENTS.filter(
      (e) => e.event === null && e.path === '/blog' && e.ts >= windowStart,
    ).length;
    const blogEntry = result.topPages.find((p) => p.path === '/blog');
    expect(expectedBlog).toBeGreaterThan(0);
    expect(blogEntry?.views).toBe(expectedBlog);
    // Top pages cap at 20
    expect(result.topPages.length).toBeLessThanOrEqual(20);
  });

  it('topPages sorts by views descending', () => {
    const result = aggregate(ALL_EVENTS, opts30d());
    for (let i = 1; i < result.topPages.length; i++) {
      expect(result.topPages[i - 1].views).toBeGreaterThanOrEqual(result.topPages[i].views);
    }
  });

  it('topReferrers excludes null and empty string referrers', () => {
    const result = aggregate(ALL_EVENTS, opts30d());
    for (const r of result.topReferrers) {
      expect(r.referrer).not.toBeNull();
      expect(r.referrer).not.toBe('');
    }
  });

  it('topReferrers is capped at 10', () => {
    const result = aggregate(ALL_EVENTS, { period: 180, now: NOW });
    expect(result.topReferrers.length).toBeLessThanOrEqual(10);
  });

  it('events breakdown includes only custom events (event !== null)', () => {
    const result = aggregate(ALL_EVENTS, { period: 180, now: NOW });
    expect(result.events.length).toBeGreaterThan(0);
    // Every entry should map to a real event string, not a pageview
    for (const ev of result.events) {
      expect(typeof ev.event).toBe('string');
      expect(ev.count).toBeGreaterThan(0);
    }
    // The "signup" custom event should appear in 180d breakdown
    const signupEntry = result.events.find((e) => e.event === 'signup');
    expect(signupEntry).toBeDefined();
  });

  it('screenBuckets has no truncation — all buckets appear', () => {
    // Fixture has desktop and mobile — both should appear with no cap
    const result = aggregate(ALL_EVENTS, { period: 180, now: NOW });
    const buckets = result.screenBuckets.map((b) => b.bucket);
    expect(buckets).toContain('desktop');
    expect(buckets).toContain('mobile');
  });

  it('screenBuckets skips null/empty screen values', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', screen: null }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/b', screen: '' }),
      makeEvent({ id: 3, ts: NOW - 300, path: '/c', screen: 'desktop' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.screenBuckets).toHaveLength(1);
    expect(result.screenBuckets[0].bucket).toBe('desktop');
  });

  it('utmSources groups by (source, medium) composite key', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', utmSource: 'twitter', utmMedium: 'social' }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/', utmSource: 'twitter', utmMedium: 'cpc' }),
      makeEvent({ id: 3, ts: NOW - 300, path: '/', utmSource: 'twitter', utmMedium: 'social' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.utmSources).toHaveLength(2);
    const social = result.utmSources.find((u) => u.medium === 'social');
    const cpc = result.utmSources.find((u) => u.medium === 'cpc');
    expect(social?.views).toBe(2);
    expect(cpc?.views).toBe(1);
  });

  it('utmSources skips events where utmSource is null', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 100, path: '/', utmSource: null }),
      makeEvent({ id: 2, ts: NOW - 200, path: '/', utmSource: 'google', utmMedium: 'cpc' }),
    ];
    const result = aggregate(events, opts7d());
    expect(result.utmSources).toHaveLength(1);
    expect(result.utmSources[0].source).toBe('google');
  });

  describe('country filter', () => {
    it('filters every breakdown when country is provided', () => {
      const filtered = aggregate(ALL_EVENTS, opts7d('US'));
      const unfiltered = aggregate(ALL_EVENTS, opts7d());

      // US-filtered visits should be a subset of unfiltered
      expect(filtered.totalVisits).toBeLessThanOrEqual(unfiltered.totalVisits);
      expect(filtered.totalVisits).toBeGreaterThan(0); // Fixture has US events in 7d

      // All returned country entries should be for US only
      for (const c of filtered.countries) {
        expect(c.country).toBe('US');
      }
    });

    it('country filter produces same result as pre-filtering the event array', () => {
      const filterOpts = opts30d('US');
      const viaOpts = aggregate(ALL_EVENTS, filterOpts);
      const viaPrefilter = aggregate(
        ALL_EVENTS.filter((e) => e.country?.toUpperCase() === 'US'),
        { period: 30, now: NOW },
      );
      expect(viaOpts.totalVisits).toBe(viaPrefilter.totalVisits);
      expect(viaOpts.topPages).toEqual(viaPrefilter.topPages);
      expect(viaOpts.topReferrers).toEqual(viaPrefilter.topReferrers);
    });

    it('country filter is case-insensitive', () => {
      const upper = aggregate(ALL_EVENTS, opts7d('US'));
      const lower = aggregate(ALL_EVENTS, opts7d('us'));
      const mixed = aggregate(ALL_EVENTS, opts7d('Us'));
      expect(upper.totalVisits).toBe(lower.totalVisits);
      expect(upper.totalVisits).toBe(mixed.totalVisits);
    });
  });

  describe('edge cases', () => {
    it('returns empty arrays and zero counts for an empty event array', () => {
      const result = aggregate([], opts7d());
      expect(result.totalVisits).toBe(0);
      expect(result.previousPeriodVisits).toBe(0);
      expect(result.topPages).toEqual([]);
      expect(result.topReferrers).toEqual([]);
      expect(result.countries).toEqual([]);
      expect(result.browsers).toEqual([]);
      expect(result.operatingSystems).toEqual([]);
      expect(result.screenBuckets).toEqual([]);
      expect(result.utmSources).toEqual([]);
      expect(result.events).toEqual([]);
    });

    it('does not count events older than the window boundary', () => {
      const old = makeEvent({ id: 1, ts: NOW - 8 * 86400, path: '/' });
      const result = aggregate([old], opts7d());
      expect(result.totalVisits).toBe(0);
    });

    it('counts events exactly at the window boundary (ts === windowStart)', () => {
      const exactly = makeEvent({ id: 1, ts: NOW - 7 * 86400, path: '/' });
      const result = aggregate([exactly], opts7d());
      expect(result.totalVisits).toBe(1);
    });

    it('duplicate event ids are each counted independently', () => {
      const e1 = makeEvent({ id: 1, ts: NOW - 100, path: '/' });
      const e2 = makeEvent({ id: 1, ts: NOW - 200, path: '/' }); // same id, different ts
      const result = aggregate([e1, e2], opts7d());
      expect(result.totalVisits).toBe(2);
    });

    it('produces stable sort order for equal view counts', () => {
      // Two paths with equal counts — sorting must be reproducible (both runs same output).
      const events = [
        makeEvent({ id: 1, ts: NOW - 100, path: '/a' }),
        makeEvent({ id: 2, ts: NOW - 200, path: '/b' }),
      ];
      const r1 = aggregate(events, opts7d());
      const r2 = aggregate(events, opts7d());
      expect(r1.topPages.map((p) => p.path)).toEqual(r2.topPages.map((p) => p.path));
    });
  });
});

describe('aggregateAllPeriods', () => {
  it('returns all four standard periods', () => {
    const result = aggregateAllPeriods(ALL_EVENTS, NOW);
    expect(Object.keys(result.periods).map(Number).sort((a, b) => a - b)).toEqual([7, 30, 90, 180]);
  });

  it('daily contains exactly 180 keys for the last 180 days', () => {
    const result = aggregateAllPeriods(ALL_EVENTS, NOW);
    expect(Object.keys(result.daily)).toHaveLength(180);
  });

  it('daily keys are in YYYY-MM-DD UTC format', () => {
    const result = aggregateAllPeriods(ALL_EVENTS, NOW);
    for (const key of Object.keys(result.daily)) {
      expect(key).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    }
  });

  it('daily counts events correctly for a known date', () => {
    // Event 1: ts = NOW - 86400 (1 day ago). Should appear in its UTC day bucket.
    const oneDayAgo = new Date((NOW - 86400) * 1000);
    const pad = (n: number) => String(n).padStart(2, '0');
    const expectedKey = `${oneDayAgo.getUTCFullYear()}-${pad(oneDayAgo.getUTCMonth() + 1)}-${pad(oneDayAgo.getUTCDate())}`;
    const result = aggregateAllPeriods(ALL_EVENTS, NOW);
    // The key must exist (pre-populated) and be ≥ 1 (the fixture has events 1 day ago)
    expect(result.daily[expectedKey]).toBeGreaterThanOrEqual(1);
  });

  it('daily is pre-populated with zeros even for days with no events', () => {
    // Use a single event at NOW - 1d; all other 179 days should be zero
    const single = [makeEvent({ id: 1, ts: NOW - 86400, path: '/' })];
    const result = aggregateAllPeriods(single, NOW);
    const nonZero = Object.values(result.daily).filter((v) => v > 0);
    expect(nonZero).toHaveLength(1);
    const zeroCount = Object.values(result.daily).filter((v) => v === 0).length;
    expect(zeroCount).toBe(179);
  });

  it('events older than 180d do NOT appear in daily', () => {
    const old = makeEvent({ id: 31, ts: NOW - 15638400, path: '/' }); // 181d ago
    const result = aggregateAllPeriods([old], NOW);
    const total = Object.values(result.daily).reduce((a, b) => a + b, 0);
    expect(total).toBe(0);
  });

  it('applies country filter to daily counts', () => {
    const us = aggregateAllPeriods(ALL_EVENTS, NOW, 'US');
    const all = aggregateAllPeriods(ALL_EVENTS, NOW);
    // US-filtered daily total should be ≤ unfiltered total
    const usTotal = Object.values(us.daily).reduce((a, b) => a + b, 0);
    const allTotal = Object.values(all.daily).reduce((a, b) => a + b, 0);
    expect(usTotal).toBeLessThanOrEqual(allTotal);
  });

  it('does not include lastUpdated (Omit<AggregatedAnalytics, lastUpdated>)', () => {
    const result = aggregateAllPeriods(ALL_EVENTS, NOW);
    expect('lastUpdated' in result).toBe(false);
  });

  it('a click does not add to daily', () => {
    const events = [
      makeEvent({ id: 1, ts: NOW - 86400, path: '/' }),
      makeEvent({ id: 2, ts: NOW - 86400, path: '/', event: 'download-macos' }),
    ];
    const result = aggregateAllPeriods(events, NOW);
    const total = Object.values(result.daily).reduce((a, b) => a + b, 0);
    expect(total).toBe(1);
  });

  it('empty events array → all daily zeros, all period totalVisits 0', () => {
    const result = aggregateAllPeriods([], NOW);
    for (const v of Object.values(result.daily)) {
      expect(v).toBe(0);
    }
    for (const period of [7, 30, 90, 180]) {
      expect(result.periods[period].totalVisits).toBe(0);
    }
  });
});

describe('visitors', () => {
  const localSec = (y: number, mo: number, d: number, h: number, mi: number) =>
    new Date(y, mo - 1, d, h, mi).getTime() / 1000;
  const now = localSec(2026, 4, 15, 12, 0);
  const opts = { period: 7 as const, now };

  it('counts one visitor for two visits by the same code on the same day', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 9, 0), path: '/', visitor: 'aaa' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 14, 18, 0), path: '/blog', visitor: 'aaa' }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBe(1);
  });

  it('counts the same code across two local days once', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 23, 0), path: '/', visitor: 'aaa' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 15, 1, 0), path: '/', visitor: 'aaa' }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBe(1);
  });

  it('counts two different codes as two visitors', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 9, 0), path: '/', visitor: 'aaa' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 14, 10, 0), path: '/', visitor: 'bbb' }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBe(2);
  });

  it('does not count click rows toward visitors', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 9, 0), path: '/', visitor: 'aaa' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 14, 9, 1), path: '/', event: 'download', visitor: 'bbb' }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBe(1);
  });

  it('excludes visit rows without a code from the visitor count', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 9, 0), path: '/', visitor: 'aaa' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 14, 10, 0), path: '/', visitor: null }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBe(1);
  });

  it('is null when no visit in the window carries a code', () => {
    const events = [
      makeEvent({ id: 1, ts: localSec(2026, 4, 14, 9, 0), path: '/' }),
      makeEvent({ id: 2, ts: localSec(2026, 4, 14, 10, 0), path: '/blog' }),
    ];
    expect(aggregate(events, opts).uniqueVisitors).toBeNull();
  });

  it('counts clicks per event and distinct codes among them', () => {
    const click = (id: number, visitor: string | null) =>
      makeEvent({ id, ts: localSec(2026, 4, 14, 9, id), path: '/', event: 'download', visitor });
    const events = [click(1, 'aaa'), click(2, 'aaa'), click(3, 'bbb')];
    const [row] = aggregate(events, opts).events;
    expect(row).toEqual({ event: 'download', count: 3, visitors: 2 });
  });
});

describe('row kinds from the synced log', () => {
  it('counts a log the sync wrote, older rows (kind null) and every-kind rows alike', () => {
    const at = NOW - 86400;
    const raw = [
      `{"id":1,"ts":${at},"path":"/","referrer":null,"event":null,"visitor":"a","utmCampaign":null,"kind":null,"scroll":null,"visible":null}`,
      `{"id":2,"ts":${at},"path":"/","referrer":null,"event":"signup","visitor":"a","utmCampaign":null,"kind":null,"scroll":null,"visible":null}`,
      `{"id":3,"ts":${at},"path":"/","referrer":null,"event":null,"visitor":"a","utmCampaign":null,"kind":"engage","scroll":100,"visible":"2-10m"}`,
      `{"id":4,"ts":${at},"path":"/","referrer":null,"event":"example.org","visitor":"a","utmCampaign":null,"kind":"out","scroll":null,"visible":null}`,
    ].join('\n');
    const p = aggregate(parseEventsJsonl(raw), { period: 7, now: NOW });
    expect(p.totalVisits).toBe(1);
    expect(p.events.map((e) => e.event)).toEqual(['signup']);
    expect(p.linksOut.map((e) => e.event)).toEqual(['example.org']);
    expect(p.engagement).toEqual({ views: 1, readPastHalf: 1, visible: [{ range: '2-10m', views: 1 }] });
  });
});

describe('row kinds', () => {
  const day = NOW - 86400;
  const rows: EventRow[] = [
    makeEvent({ id: 1, ts: day, path: '/a', visitor: 'v1' }),
    makeEvent({ id: 2, ts: day, path: '/a', kind: 'engage', scroll: 75, visible: '10-30s', visitor: 'v1' }),
    makeEvent({ id: 3, ts: day, path: '/a', kind: 'engage', scroll: 25, visible: '<10s', visitor: 'v2' }),
    makeEvent({ id: 4, ts: day, path: '/a', kind: 'engage', scroll: 100, visible: '10-30s', visitor: 'v3' }),
    makeEvent({ id: 5, ts: day, path: '/a', kind: 'out', event: 'example.org', visitor: 'v1' }),
    makeEvent({ id: 6, ts: day, path: '/a', kind: 'out', event: 'example.org', visitor: 'v2' }),
    makeEvent({ id: 7, ts: day, path: '/a', kind: 'download', event: '/files/guide.pdf', visitor: 'v1' }),
    makeEvent({ id: 8, ts: day, path: '/a', kind: 'click', event: 'signup', visitor: 'v1' }),
    makeEvent({ id: 9, ts: NOW - 10 * 86400, path: '/a', kind: 'engage', scroll: 50, visible: '<10s' }),
  ];

  it('counts only pageview rows as visits, in the totals, the daily series and the previous period', () => {
    const p = aggregate(rows, { period: 7, now: NOW });
    expect(p.totalVisits).toBe(1);
    expect(p.uniqueVisitors).toBe(1);
    expect(p.previousPeriodVisits).toBe(0);
    expect(p.topPages).toEqual([{ path: '/a', views: 1 }]);
    const { daily } = aggregateAllPeriods(rows, NOW);
    expect(Object.values(daily).reduce((a, b) => a + b, 0)).toBe(1);
  });

  it('keeps named clicks, links out and downloads in their own tables', () => {
    const p = aggregate(rows, { period: 7, now: NOW });
    expect(p.events).toEqual([{ event: 'signup', count: 1, visitors: 1 }]);
    expect(p.linksOut).toEqual([{ event: 'example.org', count: 2, visitors: 2 }]);
    expect(p.downloads).toEqual([{ event: '/files/guide.pdf', count: 1, visitors: 1 }]);
  });

  it('reports the share of engaged page views that read past the middle, and time on screen in range order', () => {
    const p = aggregate(rows, { period: 7, now: NOW });
    expect(p.engagement).toEqual({
      views: 3,
      readPastHalf: 2,
      visible: [
        { range: '<10s', views: 1 },
        { range: '10-30s', views: 2 },
      ],
    });
  });

  it('has no engagement figure when no engage row is in the period', () => {
    const p = aggregate(rows.filter((r) => r.kind !== 'engage'), { period: 7, now: NOW });
    expect(p.engagement).toBeNull();
  });

  it('groups campaigns by source, medium and campaign name', () => {
    const p = aggregate(
      [
        makeEvent({ id: 1, ts: day, path: '/', utmSource: 'news', utmMedium: 'email', utmCampaign: 'spring' }),
        makeEvent({ id: 2, ts: day, path: '/', utmSource: 'news', utmMedium: 'email', utmCampaign: 'autumn' }),
        makeEvent({ id: 3, ts: day, path: '/', utmSource: 'news', utmMedium: 'email', utmCampaign: 'spring' }),
      ],
      { period: 7, now: NOW },
    );
    expect(p.utmSources).toEqual([
      { source: 'news', medium: 'email', campaign: 'spring', views: 2 },
      { source: 'news', medium: 'email', campaign: 'autumn', views: 1 },
    ]);
  });
});

describe('aggregateCounts', () => {
  const now = Math.floor(new Date(2026, 10, 27, 12).getTime() / 1000);
  const day = (ago: number) => localDayKey(now - ago * 86400);

  it('sums a day across pages, totals a period, and compares the one before it', () => {
    const { daily, periods } = aggregateCounts([
      { date: day(0), path: '/', visits: 3 },
      { date: day(0), path: '/about', visits: 2 },
      { date: day(6), path: '/about', visits: 4 },
      { date: day(7), path: '/', visits: 5 },
      { date: day(14), path: '/', visits: 9 },
    ], now);
    expect(daily[day(0)]).toBe(5);
    expect(periods[7].totalVisits).toBe(9);
    expect(periods[7].previousPeriodVisits).toBe(5);
    expect(periods[7].topPages).toEqual([{ path: '/about', views: 6 }, { path: '/', views: 3 }]);
    expect(periods[7].uniqueVisitors).toBeNull();
    expect(periods[30].totalVisits).toBe(23);
  });
});
