process.env.TZ = 'America/New_York';

import { describe, it, expect } from 'vitest';
import { aggregateAllPeriods, localDayKey } from '../analytics-aggregate';

describe('local-day buckets', () => {
  const localSec = (y: number, mo: number, d: number, h: number, mi: number) =>
    new Date(y, mo - 1, d, h, mi).getTime() / 1000;

  it('puts 23:30 and 00:30-next-day visits in different local days', () => {
    expect(localDayKey(localSec(2026, 4, 10, 23, 30))).toBe('2026-04-10');
    expect(localDayKey(localSec(2026, 4, 11, 0, 30))).toBe('2026-04-11');
  });

  it('buckets a late-evening visit under its local date in the daily series', () => {
    const now = localSec(2026, 4, 15, 12, 0);
    const late = { id: 1, ts: localSec(2026, 4, 10, 23, 30), path: '/', referrer: null, country: null, browser: null, os: null, screen: null, utmSource: null, utmMedium: null, event: null, visitor: null, utmCampaign: null, kind: 'pageview' as const, scroll: null, visible: null };
    const { daily } = aggregateAllPeriods([late], now);
    expect(daily['2026-04-10']).toBe(1);
    expect(daily['2026-04-11']).toBe(0);
  });

  it('builds 180 distinct consecutive calendar days across a DST change', () => {
    // 2026-03-09 00:30 local is one day after US spring-forward; 86400-second
    // steps from here skip 2026-03-08 in US zones.
    const now = localSec(2026, 3, 9, 0, 30);
    const keys = Object.keys(aggregateAllPeriods([], now).daily).sort();
    expect(keys).toHaveLength(180);
    expect(new Set(keys).size).toBe(180);
    for (let i = 1; i < keys.length; i++) {
      const [y0, m0, d0] = keys[i - 1].split('-').map(Number);
      const [y1, m1, d1] = keys[i].split('-').map(Number);
      expect((Date.UTC(y1, m1 - 1, d1) - Date.UTC(y0, m0 - 1, d0)) / 86400000).toBe(1);
    }
  });
});
