/**
 * Pure renderer for the Analytics geography block: choropleth world map +
 * ranked list. No cross-section coupling; receives data + callbacks, returns
 * a DOM node.
 */

/**
 * Map a view count into one of 5 shading buckets (0 = land-neutral,
 * 1-4 = accent ramp). Splits the range above zero into quartiles of the
 * max. Zero views → bucket 0 regardless of max.
 */
export function bucketForViews(views: number, max: number): 0 | 1 | 2 | 3 | 4 {
  if (views <= 0 || max <= 0) return 0;
  const ratio = views / max;
  if (ratio <= 0.25) return 1;
  if (ratio <= 0.5) return 2;
  if (ratio <= 0.75) return 3;
  return 4;
}

import { COUNTRIES, COUNTRY_NAMES, GEO_WIDTH, GEO_HEIGHT } from './geo-paths';
import { t, formatNumber } from '@symbiosis-lab/moss-ui/ui/i18n/index';

const SVG_NS = 'http://www.w3.org/2000/svg';

// Map ISO-2 → flag emoji by summing the two code-point offsets from 'A' in
// the regional-indicator block (U+1F1E6). Returns '' for invalid codes.
function flagEmoji(iso2: string): string {
  if (iso2.length !== 2) return '';
  const codePoints = [...iso2.toUpperCase()].map((c) => {
    const offset = c.charCodeAt(0) - 65;
    if (offset < 0 || offset > 25) return NaN;
    return 0x1f1e6 + offset;
  });
  if (codePoints.some(Number.isNaN)) return '';
  return String.fromCodePoint(...codePoints);
}

export interface GeoMapOptions {
  countries: ReadonlyArray<{ country: string; views: number }>;
  selected: string | null;
  onSelect: (iso2: string | null) => void;
  onHover: (iso2: string | null) => void;
}

/**
 * Render the choropleth map + ranked list as a single DOM node. Pure: no
 * state, no side effects beyond the DOM node that is returned. Hover/select
 * coordination runs inside the returned subtree via data-iso2 attributes.
 */
export function renderGeoMap(opts: GeoMapOptions): HTMLElement {
  const { countries, selected, onSelect, onHover } = opts;

  // Aggregate views per ISO-2 so duplicate rows in the input (e.g., two
  // entries for 'US' from different periods) don't cause the map and list
  // to disagree. Callers aren't required to deduplicate.
  const viewsByIso2 = new Map<string, number>();
  for (const c of countries) {
    const iso2 = (c.country ?? '').toUpperCase();
    if (!iso2) continue;
    viewsByIso2.set(iso2, (viewsByIso2.get(iso2) ?? 0) + c.views);
  }
  const maxViews = Math.max(0, ...viewsByIso2.values());

  const root = document.createElement('div');
  root.className = 'moss-geo-block';

  // --- Map region ---
  const mapRegion = document.createElement('div');
  mapRegion.className = 'moss-geo-map';

  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', `0 0 ${GEO_WIDTH} ${GEO_HEIGHT}`);
  svg.setAttribute('preserveAspectRatio', 'xMidYMid meet');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', t('analytics.map_aria'));

  for (const country of COUNTRIES) {
    const views = viewsByIso2.get(country.iso2) ?? 0;
    const bucket = bucketForViews(views, maxViews);
    const pct = maxViews > 0 ? Math.round((views / maxViews) * 100) : 0;

    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', country.d);
    path.dataset.iso2 = country.iso2;
    path.classList.add('country', `lv${bucket}`);
    if (country.iso2 === selected) path.classList.add('selected');
    path.setAttribute('role', 'button');
    path.setAttribute('tabindex', '0');
    path.setAttribute('aria-label', t('analytics.country_aria', { name: country.name, views: formatNumber(views), pct: String(pct) }));

    const clickHandler = () => {
      onSelect(country.iso2 === selected ? null : country.iso2);
    };
    path.addEventListener('click', clickHandler);
    path.addEventListener('keydown', (e: Event) => {
      const kev = e as KeyboardEvent;
      if (kev.key === 'Enter' || kev.key === ' ') {
        e.preventDefault();
        clickHandler();
      }
    });
    path.addEventListener('mouseenter', () => onHover(country.iso2));
    path.addEventListener('mouseleave', () => onHover(null));

    svg.appendChild(path);
  }

  mapRegion.appendChild(svg);

  // Legend
  const legend = document.createElement('div');
  legend.className = 'moss-geo-legend';
  legend.innerHTML = `
    <span>${t('analytics.geo_low')}</span>
    <span class="sw lv1"></span>
    <span class="sw lv2"></span>
    <span class="sw lv3"></span>
    <span class="sw lv4"></span>
    <span>${t('analytics.geo_high')}</span>
  `;
  mapRegion.appendChild(legend);

  root.appendChild(mapRegion);

  // --- List region ---
  const listRegion = document.createElement('div');
  listRegion.className = 'moss-geo-list';

  const aggregated: Array<{ iso2: string; views: number }> = [];
  for (const [iso2, views] of viewsByIso2) aggregated.push({ iso2, views });
  aggregated.sort((a, b) => b.views - a.views);

  if (aggregated.length === 0) {
    // All input rows had empty or invalid ISO-2 codes.
    const empty = document.createElement('div');
    empty.className = 'moss-geo-empty';
    empty.textContent = t('analytics.geo_no_data');
    listRegion.appendChild(empty);
    root.appendChild(listRegion);
    return root;
  }

  const top = aggregated.slice(0, 10);
  const maxForBars = Math.max(1, ...top.map((c) => c.views));

  // Note: if an input row has an ISO-2 that isn't in geo-paths (shouldn't
  // happen for IP-geolocated codes from seta, but possible), the list
  // will still render the row with the iso2 as label; the map will just
  // not highlight any shape. The filter can still be cleared by clicking
  // the list row, so no special handling is needed.
  for (const item of top) {
    const iso2 = item.iso2;
    const views = item.views;
    const name = COUNTRY_NAMES[iso2] ?? iso2 ?? t('analytics.unknown');
    const pct = (views / maxForBars) * 100;

    const row = document.createElement('div');
    row.className = 'moss-geo-row';
    row.dataset.iso2 = iso2;
    if (iso2 === selected) row.classList.add('selected');

    const bar = document.createElement('div');
    bar.className = 'moss-geo-bar';
    bar.style.width = `${pct}%`;
    row.appendChild(bar);

    const content = document.createElement('div');
    content.className = 'moss-geo-content';

    const labelSpan = document.createElement('span');
    labelSpan.className = 'moss-geo-label';
    const flag = flagEmoji(iso2);
    labelSpan.textContent = flag ? `${flag} ${name}` : name;
    content.appendChild(labelSpan);

    const valueSpan = document.createElement('span');
    valueSpan.className = 'moss-geo-value';
    valueSpan.textContent = formatNumber(views);
    content.appendChild(valueSpan);

    row.appendChild(content);

    row.addEventListener('click', () => {
      onSelect(iso2 === selected ? null : iso2);
    });
    row.addEventListener('mouseenter', () => onHover(iso2));
    row.addEventListener('mouseleave', () => onHover(null));

    listRegion.appendChild(row);
  }

  root.appendChild(listRegion);

  // --- Cross-highlight coordination ---
  // When a map path is hovered, highlight the matching list row and vice versa.
  // We attach at the root so internal highlight is independent of the external
  // onHover callback. We use `mouseover` (bubbles, fires on each descendant
  // enter) for applying highlight because any data-iso2 descendant can trigger
  // it; we use `mouseleave` (does NOT bubble) on the root to clear, so clearing
  // only runs when the pointer truly exits the whole block — not every time it
  // crosses between two internal countries.
  root.addEventListener('mouseover', (e) => {
    const target = e.target as Element | null;
    if (!target) return;
    const iso2 = (target.closest('[data-iso2]') as HTMLElement | null)?.dataset?.iso2;
    if (!iso2) return;
    applyHighlight(root, iso2);
  });
  root.addEventListener('mouseleave', () => clearHighlight(root));

  return root;
}

function applyHighlight(root: HTMLElement, iso2: string): void {
  clearHighlight(root);
  root.querySelectorAll<HTMLElement>(`[data-iso2="${iso2}"]`).forEach((el) => {
    el.classList.add('hl');
  });
}

function clearHighlight(root: HTMLElement): void {
  root.querySelectorAll<HTMLElement>('.hl').forEach((el) => {
    el.classList.remove('hl');
  });
}
