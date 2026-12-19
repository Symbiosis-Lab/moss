import { describe, it, expect } from 'vitest';
import { bucketForViews, renderGeoMap } from '../geo-map';

describe('bucketForViews', () => {
  it('returns 0 for views === 0 regardless of max', () => {
    expect(bucketForViews(0, 100)).toBe(0);
    expect(bucketForViews(0, 0)).toBe(0);
  });

  it('assigns bucket 1 for 0 < ratio <= 0.25', () => {
    expect(bucketForViews(1, 100)).toBe(1);
    expect(bucketForViews(25, 100)).toBe(1);
  });

  it('assigns bucket 2 for 0.25 < ratio <= 0.5', () => {
    expect(bucketForViews(26, 100)).toBe(2);
    expect(bucketForViews(50, 100)).toBe(2);
  });

  it('assigns bucket 3 for 0.5 < ratio <= 0.75', () => {
    expect(bucketForViews(51, 100)).toBe(3);
    expect(bucketForViews(75, 100)).toBe(3);
  });

  it('assigns bucket 4 for ratio > 0.75 (including the max itself)', () => {
    expect(bucketForViews(76, 100)).toBe(4);
    expect(bucketForViews(100, 100)).toBe(4);
  });

  it('treats max=0 as all-zero (bucket 0)', () => {
    expect(bucketForViews(5, 0)).toBe(0);
  });
});

// JSDOM is the Vitest default environment. Minimal setup for the renderer.

describe('renderGeoMap', () => {
  const fixtures = [
    { country: 'US', views: 129 },
    { country: 'TW', views: 24 },
    { country: 'CN', views: 9 },
  ];

  it('renders a root element containing an svg and a list', () => {
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    expect(el.querySelector('svg')).not.toBeNull();
    expect(el.querySelector('.moss-geo-list')).not.toBeNull();
  });

  it('applies bucket classes to country paths based on data', () => {
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    const tw = el.querySelector<SVGPathElement>('path[data-iso2="TW"]');
    const xx = el.querySelector<SVGPathElement>('path[data-iso2="DE"]'); // not in data
    expect(us?.classList.contains('lv4')).toBe(true);
    // TW views=24 / max=129 ≈ 0.186 → bucket 1
    expect(tw?.classList.contains('lv1')).toBe(true);
    expect(xx?.classList.contains('lv0')).toBe(true);
  });

  it('adds .selected to the selected country path only', () => {
    const el = renderGeoMap({
      countries: fixtures,
      selected: 'US',
      onSelect: () => {},
      onHover: () => {},
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    const tw = el.querySelector<SVGPathElement>('path[data-iso2="TW"]');
    expect(us?.classList.contains('selected')).toBe(true);
    expect(tw?.classList.contains('selected')).toBe(false);
  });

  it('renders a list row per country present in data, sorted by views desc', () => {
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    const rows = el.querySelectorAll<HTMLElement>('.moss-geo-list .moss-geo-row');
    expect(rows.length).toBe(3);
    expect(rows[0].dataset.iso2).toBe('US');
    expect(rows[1].dataset.iso2).toBe('TW');
    expect(rows[2].dataset.iso2).toBe('CN');
  });

  it('calls onSelect with iso2 when a map country is clicked', () => {
    let selected: string | null = 'start';
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: (iso2) => { selected = iso2; },
      onHover: () => {},
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    us?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(selected).toBe('US');
  });

  it('calls onSelect with iso2 when a list row is clicked', () => {
    let selected: string | null = 'start';
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: (iso2) => { selected = iso2; },
      onHover: () => {},
    });
    const row = el.querySelector<HTMLElement>('.moss-geo-row[data-iso2="TW"]');
    row?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(selected).toBe('TW');
  });

  it('clicking the currently-selected country clears the filter (onSelect(null))', () => {
    let selected: string | null = 'US';
    const el = renderGeoMap({
      countries: fixtures,
      selected: 'US',
      onSelect: (iso2) => { selected = iso2; },
      onHover: () => {},
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    us?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(selected).toBeNull();
  });

  it('renders a legend with 4 swatches', () => {
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    const swatches = el.querySelectorAll('.moss-geo-legend .sw');
    expect(swatches.length).toBe(4);
  });

  it('renders the empty list placeholder when countries is empty', () => {
    const el = renderGeoMap({
      countries: [],
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    expect(el.textContent).toMatch(/no geographic data/i);
  });

  it('hover on map path calls onHover with iso2; mouseleave calls onHover(null)', () => {
    const events: Array<string | null> = [];
    const el = renderGeoMap({
      countries: fixtures,
      selected: null,
      onSelect: () => {},
      onHover: (iso2) => events.push(iso2),
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    us?.dispatchEvent(new MouseEvent('mouseenter', { bubbles: true }));
    us?.dispatchEvent(new MouseEvent('mouseleave', { bubbles: true }));
    expect(events).toEqual(['US', null]);
  });

  it('sums duplicate ISO-2 entries into a single map shade and list row', () => {
    const el = renderGeoMap({
      countries: [
        { country: 'US', views: 100 },
        { country: 'US', views: 50 },
        { country: 'JP', views: 60 },
      ],
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    // List: one US row with 150, one JP row with 60. US is bucket 4.
    const rows = el.querySelectorAll<HTMLElement>('.moss-geo-list .moss-geo-row');
    expect(rows.length).toBe(2);
    expect(rows[0].dataset.iso2).toBe('US');
    expect(rows[0].querySelector('.moss-geo-value')?.textContent).toBe('150');
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    expect(us?.classList.contains('lv4')).toBe(true);
  });

  it('calls onHover even when the list is empty (hover on map still reports)', () => {
    const events: Array<string | null> = [];
    const el = renderGeoMap({
      countries: [],
      selected: null,
      onSelect: () => {},
      onHover: (iso2) => events.push(iso2),
    });
    const us = el.querySelector<SVGPathElement>('path[data-iso2="US"]');
    us?.dispatchEvent(new MouseEvent('mouseenter', { bubbles: true }));
    us?.dispatchEvent(new MouseEvent('mouseleave', { bubbles: true }));
    expect(events).toEqual(['US', null]);
  });

  it('handles an unknown ISO-2 in input: list row renders, map has no corresponding shape', () => {
    const el = renderGeoMap({
      countries: [{ country: 'XX', views: 10 }],
      selected: null,
      onSelect: () => {},
      onHover: () => {},
    });
    const rows = el.querySelectorAll<HTMLElement>('.moss-geo-list .moss-geo-row');
    expect(rows.length).toBe(1);
    expect(rows[0].dataset.iso2).toBe('XX');
    // No 'XX' path in the map.
    expect(el.querySelector('path[data-iso2="XX"]')).toBeNull();
  });
});
