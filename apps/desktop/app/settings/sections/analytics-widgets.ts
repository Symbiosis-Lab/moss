/**
 * Analytics Widgets — pure presentational DOM builders.
 *
 * This module contains every `createX` helper of `AnalyticsSection`. Each function is a pure DOM builder: it
 * accepts data and optional callbacks as arguments and returns an HTMLElement.
 * No instance state is accessed — zero `this` references — and no imports
 * from analytics.ts, keeping this module free of circular dependencies.
 *
 * `AnalyticsSection` (in analytics.ts) is the sole orchestration layer:
 * it holds state, calls `loadAnalytics`, decides which branch to render, and
 * passes the appropriate data + closures into each widget function here.
 *
 * Keeps analytics.ts, with its per-country render branch, from ballooning
 * past 1100 lines.
 */

import { COUNTRY_NAMES } from './geo-paths';
import { localDayKey } from './analytics-aggregate';
import { t, formatDate, formatNumber } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { Engagement } from './analytics-aggregate';
import type { VISIBLE_RANGES } from './analytics-events';

// ---------------------------------------------------------------------------
// Module-scope constants
// ---------------------------------------------------------------------------

/** Date range options shared between the header chip group and analytics.ts. */
export const DATE_RANGES = [
  { label: '7d', days: 7 },
  { label: '30d', days: 30 },
  { label: '90d', days: 90 },
  { label: '6m', days: 180 },
] as const;

// ---------------------------------------------------------------------------
// Module-local helpers
// ---------------------------------------------------------------------------

/**
 * Convert an ISO 3166-1 alpha-2 country code to its regional indicator flag
 * emoji. Returns an empty string for any invalid input.
 */
function flagFromIso2(iso2: string): string {
  if (iso2.length !== 2) return '';
  const pts = [...iso2.toUpperCase()].map((c) => {
    const off = c.charCodeAt(0) - 65;
    return off < 0 || off > 25 ? NaN : 0x1f1e6 + off;
  });
  return pts.some(Number.isNaN) ? '' : String.fromCodePoint(...pts);
}

/**
 * Format a Unix timestamp (seconds) as a human-readable relative time string.
 * Used by `createLastSynced` and the Services comment-sync status line —
 * settings surfaces share one relative-time vocabulary.
 */
export function formatRelativeTime(unixSeconds: number): string {
  try {
    const date = new Date(unixSeconds * 1000);
    const now = new Date();
    const diffMs = now.getTime() - date.getTime();
    const diffMins = Math.floor(diffMs / 60_000);
    const diffHours = Math.floor(diffMs / 3_600_000);
    const diffDays = Math.floor(diffMs / 86_400_000);

    if (diffMins < 1) return t('analytics.just_now');
    if (diffMins < 60) return t('analytics.mins_ago', { n: diffMins });
    if (diffHours < 24) return t('analytics.hours_ago', { n: diffHours });
    if (diffDays < 30) return t('analytics.days_ago', { n: diffDays });
    return formatDate(date);
  } catch {
    return t('analytics.unknown');
  }
}

// ---------------------------------------------------------------------------
// Exported widget functions
// ---------------------------------------------------------------------------

/**
 * Build the analytics header row: "Analytics" h3 on the left, date-range
 * chip group on the right.
 *
 * @param selectedRange - Currently active range in days (e.g. 30).
 * @param onRangeChange - Called with the new `days` value when a chip is
 *   clicked. The caller is responsible for updating state and re-rendering.
 */
export function createHeader(
  selectedRange: number,
  onRangeChange: (days: number) => void,
): HTMLElement {
  const header = document.createElement('div');
  // positional: flex row, space-between, gap
  header.style.cssText =
    'display: flex; flex-wrap: wrap; gap: 8px 16px; align-items: center; justify-content: space-between; margin-bottom: 20px;';

  const title = document.createElement('h3');
  title.className = 'moss-section__title';
  title.textContent = t('analytics.title');
  header.appendChild(title);

  const chips = document.createElement('div');
  chips.style.cssText = 'display: flex; flex-wrap: wrap; gap: 4px;'; // positional: chip row layout

  for (const range of DATE_RANGES) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.textContent = range.label;
    const isActive = selectedRange === range.days;
    // Active chip uses filled accent (moss-btn-primary); inactive uses outline (moss-btn-secondary)
    chip.className = isActive
      ? 'moss-btn moss-btn-primary moss-btn--small'
      : 'moss-btn moss-btn-secondary moss-btn--small';

    chip.addEventListener('click', () => {
      onRangeChange(range.days);
    });

    chips.appendChild(chip);
  }

  header.appendChild(chips);
  return header;
}

/**
 * Build the active-country filter chip that appears below the header when
 * a country is selected in the geo map.
 *
 * @param iso2 - ISO 3166-1 alpha-2 code of the filtered country.
 * @param onClear - Called when the ✕ button is clicked. The caller is
 *   responsible for clearing state and re-rendering.
 */
export function createFilterChip(
  iso2: string,
  onClear: () => void,
): HTMLElement {
  const name = COUNTRY_NAMES[iso2] ?? iso2;
  const flag = flagFromIso2(iso2);

  const chip = document.createElement('div');
  chip.className = 'moss-filter-chip';

  const label = document.createElement('span');
  label.textContent = t('analytics.filtering');
  chip.appendChild(label);

  const countryName = document.createElement('span');
  countryName.className = 'country-name';
  countryName.textContent = flag ? `${flag} ${name}` : name;
  chip.appendChild(countryName);

  const btn = document.createElement('button');
  btn.type = 'button';
  btn.setAttribute('aria-label', t('analytics.clear_country_filter'));
  btn.textContent = '✕';
  btn.addEventListener('click', () => {
    onClear();
  });
  chip.appendChild(btn);

  return chip;
}

/**
 * Build one headline figure: a large accent number, an optional trend
 * indicator beside it, and a label below.
 */
function createHeadlineFigure(value: string, label: string, indicator?: HTMLElement): HTMLElement {
  const figure = document.createElement('div');

  const numRow = document.createElement('div');
  numRow.style.cssText = 'display: flex; align-items: baseline; gap: 12px;'; // positional: baseline alignment

  const num = document.createElement('div');
  // positional: large accent number — font-size/weight are structural display choices, not theme colors
  num.style.cssText =
    'font-size: 36px; font-weight: 700; line-height: 1; color: var(--moss-color-accent);';
  num.textContent = value;
  numRow.appendChild(num);
  if (indicator) numRow.appendChild(indicator);

  const labelEl = document.createElement('div');
  labelEl.style.cssText =
    'font-size: 13px; color: var(--moss-color-muted); margin-top: 4px;'; // positional: label below big number
  labelEl.textContent = label;

  figure.append(numRow, labelEl);
  return figure;
}

/**
 * Build the headline block: unique visitors and pageviews side by side.
 * The pageview figure carries the % change indicator.
 *
 * @param uniqueVisitors - Distinct (local day, visitor code) pairs for the
 *   period, or null when no visit in it carries a code (shown as an em dash).
 * @param pageviews - Page-visit count for the selected period (possibly filtered).
 * @param previousPeriodVisits - Pageviews in the preceding period, used to
 *   compute the % change indicator. Pass 0 to suppress the indicator.
 * @param rangeLabel - Human-readable label for the period (e.g. "30d").
 *   Computed in analytics.ts via `getRangeLabel()` and passed in so this
 *   widget remains label-agnostic.
 */
export function createTotalVisits(
  uniqueVisitors: number | null,
  pageviews: number,
  previousPeriodVisits: number,
  rangeLabel: string,
): HTMLElement {
  const section = document.createElement('div');
  section.style.marginBottom = '24px'; // positional: section spacing

  let indicator: HTMLElement | undefined;
  if (previousPeriodVisits > 0) {
    const pctChange = Math.round(
      ((pageviews - previousPeriodVisits) / previousPeriodVisits) * 100,
    );
    if (pctChange !== 0) {
      indicator = document.createElement('span');
      const isUp = pctChange > 0;
      // positional: inline trend color — dynamic per data value
      indicator.style.cssText = `font-size: 14px; font-weight: 600; color: ${isUp ? 'var(--moss-success)' : 'var(--moss-color-danger)'};`;
      indicator.textContent = `${isUp ? '\u2191' : '\u2193'} ${Math.abs(pctChange)}%`;
    }
  }

  const row = document.createElement('div');
  row.style.cssText = 'display: flex; align-items: flex-start; gap: 32px;'; // positional: figures side by side
  row.appendChild(
    createHeadlineFigure(
      uniqueVisitors === null ? '\u2014' : formatNumber(uniqueVisitors),
      t('analytics.visitors_axis', { range: rangeLabel }),
    ),
  );
  row.appendChild(
    createHeadlineFigure(
      formatNumber(pageviews),
      t('analytics.pageviews_axis', { range: rangeLabel }),
      indicator,
    ),
  );

  section.appendChild(row);
  return section;
}

/**
 * Build the time-series sparkline for the given `daily` data, spanning
 * exactly `selectedRange` calendar days back from today.
 *
 * @param daily - Map of ISO date strings (YYYY-MM-DD) to view counts.
 * @param selectedRange - Number of days to display (e.g. 30).
 */
export function createTimeSeries(
  daily: Record<string, number>,
  selectedRange: number,
): HTMLElement {
  const section = document.createElement('div');
  // positional: relative needed for SVG block display
  section.style.cssText = 'margin-bottom: 24px; position: relative;';

  // Get days in selected range, fill gaps with 0
  const days: Array<{ date: string; count: number }> = [];
  const now = new Date();
  for (let i = selectedRange - 1; i >= 0; i--) {
    const d = new Date(now);
    d.setDate(d.getDate() - i);
    const key = localDayKey(d.getTime() / 1000);
    days.push({ date: key, count: daily[key] ?? 0 });
  }

  if (days.length === 0) return section;

  const padTop = 20; // space for value label above the curve
  const padBottom = 18; // space for date label below x-axis
  const width = 600;
  const chartH = 80; // drawable chart area height
  const totalH = padTop + chartH + padBottom;
  const svgNS = 'http://www.w3.org/2000/svg';

  // Precompute point coordinates (within the chart area)
  const coords = days.map((d, i) => ({
    x: (i / Math.max(days.length - 1, 1)) * width,
    y:
      padTop +
      chartH -
      (d.count / Math.max(...days.map((v) => v.count), 1)) * (chartH - 4) -
      2,
  }));
  const baseline = padTop + chartH; // x-axis y position

  const points = coords.map((c) => `${c.x},${c.y}`).join(' ');
  const areaPoints = `0,${baseline} ${points} ${width},${baseline}`;

  const svg = document.createElementNS(svgNS, 'svg');
  svg.setAttribute('viewBox', `0 0 ${width} ${totalH}`);
  svg.setAttribute('width', '100%');
  svg.setAttribute('height', `${totalH}px`);
  svg.style.display = 'block'; // positional: block display for inline SVG

  // Area fill — uses accent-light token via CSS variable (dark-mode aware)
  const area = document.createElementNS(svgNS, 'polygon');
  area.setAttribute('points', areaPoints);
  area.setAttribute('fill', 'var(--moss-accent-light)');
  svg.appendChild(area);

  // Line — uses accent color token (dark-mode aware)
  const line = document.createElementNS(svgNS, 'polyline');
  line.setAttribute('points', points);
  line.setAttribute('fill', 'none');
  line.setAttribute('stroke', 'var(--moss-color-accent)');
  line.setAttribute('stroke-width', '2');
  line.setAttribute('stroke-linejoin', 'round');
  svg.appendChild(line);

  // --- Hover interaction ---
  // Vertical guide line (from top of chart to baseline)
  const guideLine = document.createElementNS(svgNS, 'line');
  guideLine.setAttribute('y1', String(padTop));
  guideLine.setAttribute('y2', String(baseline));
  guideLine.setAttribute('stroke', 'var(--moss-color-accent)');
  guideLine.setAttribute('stroke-opacity', '0.3');
  guideLine.setAttribute('stroke-width', '1');
  guideLine.setAttribute('display', 'none');
  svg.appendChild(guideLine);

  // Dot on the data point
  const hoverDot = document.createElementNS(svgNS, 'circle');
  hoverDot.setAttribute('r', '3.5');
  hoverDot.setAttribute('fill', 'var(--moss-color-accent)');
  hoverDot.setAttribute('display', 'none');
  svg.appendChild(hoverDot);

  // Value label (above the curve)
  const valueLabel = document.createElementNS(svgNS, 'text');
  valueLabel.setAttribute('text-anchor', 'middle');
  valueLabel.setAttribute('font-size', '11');
  valueLabel.setAttribute('font-weight', '600');
  valueLabel.setAttribute('fill', 'var(--moss-color-text)');
  valueLabel.setAttribute('display', 'none');
  svg.appendChild(valueLabel);

  // Date label (below x-axis)
  const dateLabel = document.createElementNS(svgNS, 'text');
  dateLabel.setAttribute('text-anchor', 'middle');
  dateLabel.setAttribute('font-size', '10');
  dateLabel.setAttribute('fill', 'var(--moss-color-muted)');
  dateLabel.setAttribute('display', 'none');
  svg.appendChild(dateLabel);

  // Full-height column strips as hover targets — the cursor triggers
  // when aligned horizontally with a data point, anywhere vertically
  // between the curve and the x-axis.
  const colWidth = width / Math.max(days.length - 1, 1);
  for (let i = 0; i < days.length; i++) {
    const hit = document.createElementNS(svgNS, 'rect');
    const rx = i === 0 ? 0 : coords[i].x - colWidth / 2;
    const rw =
      i === 0 || i === days.length - 1 ? colWidth / 2 : colWidth;
    hit.setAttribute('x', String(rx));
    hit.setAttribute('y', String(padTop));
    hit.setAttribute('width', String(rw));
    hit.setAttribute('height', String(chartH));
    hit.setAttribute('fill', 'transparent');
    hit.style.cursor = 'default'; // positional: cursor style on SVG element

    const show = () => {
      const cx = coords[i].x;
      const cy = coords[i].y;

      guideLine.setAttribute('x1', String(cx));
      guideLine.setAttribute('x2', String(cx));
      guideLine.setAttribute('display', '');

      hoverDot.setAttribute('cx', String(cx));
      hoverDot.setAttribute('cy', String(cy));
      hoverDot.setAttribute('display', '');

      // Value above the point
      valueLabel.textContent = formatNumber(days[i].count);
      valueLabel.setAttribute('x', String(cx));
      valueLabel.setAttribute('y', String(cy - 8));
      valueLabel.setAttribute('display', '');

      // Date below the x-axis
      const dt = new Date(days[i].date + 'T00:00:00');
      dateLabel.textContent = formatDate(dt, {
        month: 'short',
        day: 'numeric',
      });
      dateLabel.setAttribute('x', String(cx));
      dateLabel.setAttribute('y', String(baseline + 14));
      dateLabel.setAttribute('display', '');
    };

    const hide = () => {
      guideLine.setAttribute('display', 'none');
      hoverDot.setAttribute('display', 'none');
      valueLabel.setAttribute('display', 'none');
      dateLabel.setAttribute('display', 'none');
    };

    hit.addEventListener('mouseenter', show);
    hit.addEventListener('mouseleave', hide);
    svg.appendChild(hit);
  }

  section.appendChild(svg);
  return section;
}

/**
 * Build the PAGES table: a two-column layout with Path (primary) and Views
 * (numeric, right-aligned). Shows the top 20 pages by view count.
 *
 * @param pages - Array of page breakdown entries.
 */
export function createPagesTable(
  pages: Array<{ path: string; title?: string; views: number }>,
): HTMLElement {
  const section = document.createElement('div');
  section.style.marginBottom = '24px'; // positional: section spacing

  const sectionTitle = document.createElement('div');
  sectionTitle.className = 'moss-settings-section-title';
  sectionTitle.textContent = t('analytics.section_pages');
  section.appendChild(sectionTitle);

  const table = document.createElement('div');
  table.className = 'moss-table';

  // Header row
  const headerRow = document.createElement('div');
  headerRow.className = 'moss-table__header';

  const thPath = document.createElement('div');
  thPath.className = 'moss-table__cell';
  thPath.textContent = t('analytics.col_path');
  headerRow.appendChild(thPath);

  const thViews = document.createElement('div');
  thViews.className = 'moss-table__cell moss-table__cell--numeric';
  thViews.style.flexBasis = '60px'; // positional: fixed-width views column
  thViews.style.flexGrow = '0';
  thViews.textContent = t('analytics.col_views');
  headerRow.appendChild(thViews);

  table.appendChild(headerRow);

  // Body rows (top 20)
  const sorted = [...pages].sort((a, b) => b.views - a.views).slice(0, 20);

  for (const page of sorted) {
    const row = document.createElement('div');
    row.className = 'moss-table__row';

    const tdPath = document.createElement('div');
    tdPath.className = 'moss-table__cell moss-table__cell--primary';

    const pathSpan = document.createElement('span');
    pathSpan.textContent = page.path;
    tdPath.appendChild(pathSpan);

    if (page.title) {
      const titleSpan = document.createElement('span');
      titleSpan.className = 'moss-table__cell--secondary';
      titleSpan.style.display = 'block'; // positional: block subtitle below path
      titleSpan.style.marginTop = '1px';
      titleSpan.textContent = page.title;
      tdPath.appendChild(titleSpan);
    }

    row.appendChild(tdPath);

    const tdViews = document.createElement('div');
    tdViews.className = 'moss-table__cell moss-table__cell--numeric';
    tdViews.style.flexBasis = '60px'; // positional: fixed-width views column
    tdViews.style.flexGrow = '0';
    tdViews.textContent = formatNumber(page.views);
    row.appendChild(tdViews);

    table.appendChild(row);
  }

  section.appendChild(table);
  return section;
}

/**
 * Build a horizontal bar chart section with a section title and up to 10
 * rows, each showing a background fill proportional to the item's value.
 *
 * @param title - Section header text (e.g. "REFERRERS", "BROWSERS").
 * @param items - Array of label/value pairs, sorted descending by the caller
 *   or left for this function to sort. This function sorts descending and
 *   takes the top 10.
 */
export function createBarChart(
  title: string,
  items: Array<{ label: string; value: number }>,
): HTMLElement {
  const section = document.createElement('div');

  const sectionTitle = document.createElement('div');
  sectionTitle.className = 'moss-settings-section-title';
  sectionTitle.textContent = title;
  section.appendChild(sectionTitle);

  const maxValue = Math.max(...items.map((i) => i.value), 1);
  const sorted = [...items].sort((a, b) => b.value - a.value).slice(0, 10);

  for (const item of sorted) {
    const row = document.createElement('div');
    // positional: bar chart row with relative positioning for background bar
    row.style.cssText =
      'position: relative; margin-bottom: 4px; border-radius: 3px; overflow: hidden;';
    // Note: bar fill animation below uses var(--moss-transition-base) for consistency

    // Background bar (proportional width) — dynamic data-driven width
    const bar = document.createElement('div');
    const pct = (item.value / maxValue) * 100;
    bar.style.cssText = `position: absolute; top: 0; left: 0; height: 100%; width: ${pct}%; background: var(--moss-accent-light); border-radius: 3px; transition: width var(--moss-transition-base);`;
    row.appendChild(bar);

    // Content overlay
    const content = document.createElement('div');
    // positional: content layer above background bar
    content.style.cssText =
      'position: relative; display: flex; justify-content: space-between; align-items: center; padding: 5px 8px; font-size: 12px;';

    const labelSpan = document.createElement('span');
    // positional: truncate long labels, flex-fill
    labelSpan.style.cssText =
      'color: var(--moss-color-text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; margin-right: 8px;';
    labelSpan.textContent = item.label;
    content.appendChild(labelSpan);

    const valueSpan = document.createElement('span');
    valueSpan.style.cssText =
      'color: var(--moss-color-muted); font-variant-numeric: tabular-nums; flex-shrink: 0;'; // positional: right-aligned value
    valueSpan.textContent = formatNumber(item.value);
    content.appendChild(valueSpan);

    row.appendChild(content);
    section.appendChild(row);
  }

  return section;
}

/** A column of {@link createTable}; numeric columns are narrow, right-aligned and formatted. */
export interface TableColumn { label: string; numeric?: boolean }

/**
 * Build a titled table, with an optional line of text under the title. The
 * first cell of each row is the primary text, the other text cells secondary;
 * a null text cell shows as "(none)".
 */
export function createTable(
  title: string,
  columns: readonly TableColumn[],
  rows: ReadonlyArray<ReadonlyArray<string | number | null>>,
  note?: string,
): HTMLElement {
  const section = document.createElement('div');
  section.style.marginBottom = '24px'; // positional: section spacing

  const sectionTitle = document.createElement('div');
  sectionTitle.className = 'moss-settings-section-title';
  sectionTitle.textContent = title;
  section.appendChild(sectionTitle);

  if (note) {
    const noteEl = document.createElement('p');
    noteEl.style.cssText = 'margin: 0 0 8px; font-size: 12px; color: var(--moss-color-muted);'; // muted caption under the title
    noteEl.textContent = note;
    section.appendChild(noteEl);
  }

  const table = document.createElement('div');
  table.className = 'moss-table';

  const cell = (col: TableColumn, extra: string): HTMLDivElement => {
    const el = document.createElement('div');
    el.className = `moss-table__cell${col.numeric ? ' moss-table__cell--numeric' : extra}`;
    if (col.numeric) {
      el.style.flexBasis = '60px'; // positional: fixed-width numeric column
      el.style.flexGrow = '0';
    }
    return el;
  };

  const headerRow = document.createElement('div');
  headerRow.className = 'moss-table__header';
  for (const col of columns) {
    const th = cell(col, '');
    th.textContent = col.label;
    headerRow.appendChild(th);
  }
  table.appendChild(headerRow);

  for (const values of rows) {
    const row = document.createElement('div');
    row.className = 'moss-table__row';
    columns.forEach((col, i) => {
      const td = cell(col, i === 0 ? ' moss-table__cell--primary' : ' moss-table__cell--secondary');
      const v = values[i];
      td.textContent = typeof v === 'number' ? formatNumber(v) : (v || '(none)');
      row.appendChild(td);
    });
    table.appendChild(row);
  }

  section.appendChild(table);
  return section;
}

const VISIBLE_LABEL = {
  '<10s': 'analytics.visible_under_10s',
  '10-30s': 'analytics.visible_10_30s',
  '30s-2m': 'analytics.visible_30s_2m',
  '2-10m': 'analytics.visible_2_10m',
  '>10m': 'analytics.visible_over_10m',
} as const satisfies Record<(typeof VISIBLE_RANGES)[number], string>;

/** How pages were read: the share that scrolled past the middle, then time on screen by range. */
export function createEngagement(engagement: Engagement): HTMLElement {
  return createTable(
    t('analytics.section_engagement'),
    [{ label: t('analytics.col_time_on_screen') }, { label: t('analytics.col_views'), numeric: true }],
    engagement.visible.map((v) => [t(VISIBLE_LABEL[v.range]), v.views]),
    t('analytics.read_past_half', { pct: Math.round((engagement.readPastHalf / engagement.views) * 100) }),
  );
}

/**
 * Build the "Last synced" footer line shown at the very bottom of the
 * dashboard.
 *
 * @param unixSeconds - Unix timestamp (seconds) of the last successful sync.
 */
export function createLastSynced(unixSeconds: number): HTMLElement {
  const footer = document.createElement('div');
  // positional: right-aligned footer with top border separator
  footer.style.cssText =
    'font-size: 11px; color: var(--moss-color-muted); text-align: right; padding-top: 8px; border-top: 1px solid var(--moss-border-light);';
  footer.textContent = t('analytics.last_synced', { time: formatRelativeTime(unixSeconds) });
  return footer;
}
