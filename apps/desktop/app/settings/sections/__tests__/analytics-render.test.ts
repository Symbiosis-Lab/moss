/**
 * Filter-path rendering tests for AnalyticsSection.renderDashboard().
 *
 * Seeds `section.events` (raw EventRow array) instead of a
 * pre-aggregated `section.result`. The render path
 * calls aggregateAllPeriods() internally, so each test exercises the full
 * pipeline from events → aggregate → DOM.
 *
 * We bypass loadAnalytics() entirely by directly injecting state via `as any`
 * and calling render() — this avoids mocking Tauri IPC while still exercising
 * every real code path inside renderDashboard().
 *
 * Since per-country breakdowns became real:
 *   - No `.moss-analytics-faded` on the sparkline when filtered (removed).
 *   - No `.moss-analytics-faded-tag` / "(global)" text (removed).
 *   - No "per-country breakdowns coming soon" note (removed).
 *   - Both unfiltered AND filtered paths render real PAGES/REFERRERS tables.
 *   - KPI when filtered = real aggregate count from events (not a country-views lookup).
 *   - Sparkline is filtered by country too (separate filteredDaily map).
 */

import { describe, it, expect, beforeEach } from 'vitest';

// bindings is imported by analytics.ts at module load — we need to stub it
// so the module can be imported without invoking real Tauri IPC.
import { vi } from 'vitest';

vi.mock('../../../bindings', () => ({
  commands: {
    readAnalyticsEvents: vi.fn(),
    syncAnalyticsEvents: vi.fn().mockResolvedValue({ status: 'ok', data: 0 }),
  },
}));

import { AnalyticsSection } from '../analytics';
import { createEngagement, createTable, createTotalVisits } from '../analytics-widgets';
import type { AggregatedAnalytics } from '../analytics-aggregate';
import { aggregateAllPeriods } from '../analytics-aggregate';
import type { EventRow } from '../analytics-events';

// ---------------------------------------------------------------------------
// Fixture event array
// ---------------------------------------------------------------------------
//
// 30 events in the past 30 days from a fixed `now`. Distribution:
//   US: 12 events  (all with path '/', referrer 'google.com', browser 'Chrome', os 'macOS')
//   TW: 10 events  (path '/about', referrer '', browser 'Safari', os 'macOS')
//   CN:  8 events  (path '/', referrer 'baidu.com', browser 'Chrome', os 'Windows')
//   Total: 30
//
// This gives us data in the geography block, and real breakdowns in both the
// unfiltered and filtered paths.

// Fixed reference time: 2026-04-19T00:00:00Z in unix seconds.
const FIXTURE_NOW = Math.floor(Date.parse('2026-04-19T00:00:00Z') / 1000);

// Helper: create an event `daysAgo` days before FIXTURE_NOW.
function makeEvent(
  id: number,
  daysAgo: number,
  country: string,
  path: string,
  referrer: string | null,
  browser: string,
  os: string,
): EventRow {
  return {
    id,
    ts: FIXTURE_NOW - daysAgo * 86400,
    path,
    referrer,
    country,
    browser,
    os,
    screen: null,
    utmSource: null,
    utmMedium: null,
    event: null,
    visitor: null,
    utmCampaign: null,
    kind: 'pageview',
    scroll: null,
    visible: null,
  };
}

let nextId = 1;
const fixtureEvents: EventRow[] = [
  // 12 US events
  ...Array.from({ length: 12 }, () =>
    makeEvent(nextId++, Math.floor(Math.random() * 25) + 1, 'US', '/', 'google.com', 'Chrome', 'macOS'),
  ),
  // 10 TW events
  ...Array.from({ length: 10 }, () =>
    makeEvent(nextId++, Math.floor(Math.random() * 25) + 1, 'TW', '/about', null, 'Safari', 'macOS'),
  ),
  // 8 CN events
  ...Array.from({ length: 8 }, () =>
    makeEvent(nextId++, Math.floor(Math.random() * 25) + 1, 'CN', '/', 'baidu.com', 'Chrome', 'Windows'),
  ),
];

// Pre-aggregate for seeding `section.result` (unfiltered global view).
const fixtureAggregated: AggregatedAnalytics = {
  ...aggregateAllPeriods(fixtureEvents, FIXTURE_NOW),
  lastUpdated: FIXTURE_NOW,
};

// ---------------------------------------------------------------------------
// Helper: create a section with state injected and render() called
// ---------------------------------------------------------------------------

function makeSection(countryFilter: string | null): HTMLElement {
  const section = new AnalyticsSection();
  const container = document.createElement('div');

  (section as any).container = container;
  (section as any).events = fixtureEvents;
  (section as any).result = { kind: 'ok', analytics: fixtureAggregated };
  (section as any).selectedRange = 30;
  (section as any).countryFilter = countryFilter;
  (section as any).render();

  return container;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe('AnalyticsSection filter rendering', () => {
  describe('no filter active', () => {
    let container: HTMLElement;

    beforeEach(() => {
      container = makeSection(null);
    });

    it('renders the geography block', () => {
      expect(container.querySelector('.moss-geo-block')).not.toBeNull();
    });

    it('does NOT render a filter chip', () => {
      expect(container.querySelector('.moss-filter-chip')).toBeNull();
    });

    it('renders REFERRERS section title', () => {
      const titles = Array.from(
        container.querySelectorAll('.moss-settings-section-title'),
      ).map((e) => e.textContent?.trim());
      expect(titles).toContain('REFERRERS');
    });

    it('renders PAGES section title', () => {
      const titles = Array.from(
        container.querySelectorAll('.moss-settings-section-title'),
      ).map((e) => e.textContent?.trim());
      expect(titles).toContain('PAGES');
    });

    it('does NOT show the consolidated breakdown-unavailable note', () => {
      expect(container.textContent).not.toMatch(/per-country breakdowns coming soon/i);
    });

    it('does NOT add the faded class to the sparkline', () => {
      expect(container.querySelector('.moss-analytics-faded')).toBeNull();
    });

    it('renders the KPI pair: visitors (no codes in fixture, so a dash) then pageviews', () => {
      const bigNumDivs = Array.from(container.querySelectorAll('div')).filter((d) =>
        d.getAttribute('style')?.includes('font-size: 36px'),
      );
      expect(bigNumDivs.map((d) => d.textContent)).toEqual(['\u2014', '30']);
    });
  });

  describe('filter set to US (present in data)', () => {
    let container: HTMLElement;

    beforeEach(() => {
      container = makeSection('US');
    });

    it('renders a filter chip', () => {
      expect(container.querySelector('.moss-filter-chip')).not.toBeNull();
    });

    it('filter chip text contains the country name', () => {
      const chip = container.querySelector('.moss-filter-chip');
      // "United States" is the alias name for US in COUNTRY_NAMES
      expect(chip?.textContent).toMatch(/united states/i);
    });

    it('does NOT add the faded class to the sparkline (sparkline is filtered)', () => {
      expect(container.querySelector('.moss-analytics-faded')).toBeNull();
    });

    it('does NOT render the (global) tag (removed)', () => {
      const tag = container.querySelector('.moss-analytics-faded-tag');
      expect(tag).toBeNull();
    });

    it('does NOT render the consolidated breakdown-unavailable note (removed)', () => {
      expect(container.textContent).not.toMatch(/per-country breakdowns coming soon/i);
    });

    it('still renders the geography block', () => {
      expect(container.querySelector('.moss-geo-block')).not.toBeNull();
    });

    it('renders PAGES section title (real per-country breakdowns)', () => {
      const titles = Array.from(
        container.querySelectorAll('.moss-settings-section-title'),
      ).map((e) => e.textContent?.trim());
      expect(titles).toContain('PAGES');
    });

    it('header total shows US event count (12), not the global total (30)', () => {
      const bigNumDivs = Array.from(container.querySelectorAll('div')).filter((d) =>
        d.getAttribute('style')?.includes('font-size: 36px'),
      );
      expect(bigNumDivs.length).toBeGreaterThan(0);
      // 12 US events in the fixture; bigNumDivs[1] is the pageviews figure
      expect(bigNumDivs[1].textContent).toBe('12');
    });
  });

  describe('filter set to ZZ (not in data)', () => {
    let container: HTMLElement;

    beforeEach(() => {
      container = makeSection('ZZ');
    });

    it('renders a filter chip', () => {
      expect(container.querySelector('.moss-filter-chip')).not.toBeNull();
    });

    it('still renders the geography block', () => {
      expect(container.querySelector('.moss-geo-block')).not.toBeNull();
    });

    it('header total shows 0 for an unrecognised country code', () => {
      const bigNumDivs = Array.from(container.querySelectorAll('div')).filter((d) =>
        d.getAttribute('style')?.includes('font-size: 36px'),
      );
      expect(bigNumDivs.length).toBeGreaterThan(0);
      expect(bigNumDivs[1].textContent).toBe('0');
    });

    it('does NOT crash — render completes without throwing', () => {
      // If we got here the render completed; just assert the wrapper is present
      expect(container.querySelector('.moss-analytics-dashboard')).not.toBeNull();
    });
  });
});

describe('visitors beside pageviews', () => {
  const bigNums = (el: HTMLElement) =>
    Array.from(el.querySelectorAll('div'))
      .filter((d) => d.getAttribute('style')?.includes('font-size: 36px'))
      .map((d) => d.textContent);

  it('shows the visitor count before the pageview count', () => {
    const el = createTotalVisits(7, 30, 0, '30d');
    expect(bigNums(el)).toEqual(['7', '30']);
  });

  it('puts text first and formatted numbers in the narrow columns, with (none) for a missing value', () => {
    const el = createTable('LINKS OUT', [{ label: 'Site' }, { label: 'Medium' }, { label: 'Count', numeric: true }], [['example.org', null, 1200]]);
    expect(el.querySelector('.moss-table__header')?.textContent).toBe('SiteMediumCount');
    const cells = Array.from(el.querySelectorAll('.moss-table__row .moss-table__cell')).map((c) => c.textContent);
    expect(cells).toEqual(['example.org', '(none)', '1,200']);
    expect(el.querySelectorAll('.moss-table__row .moss-table__cell--numeric')).toHaveLength(1);
  });

  it('states the share that read past the middle under the engagement title', () => {
    const el = createEngagement({ views: 3, readPastHalf: 2, visible: [{ range: '10-30s', views: 2 }] });
    expect(el.children[1].textContent).toBe('67% of page views that sent reading data went past the middle of the page');
    expect(el.querySelector('.moss-table__row')?.textContent).toBe('10–30 s2');
  });
});
