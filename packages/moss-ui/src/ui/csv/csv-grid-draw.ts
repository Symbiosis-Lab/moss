// csv-grid-draw.ts — the table's markup, drawn from the tokenizer's output. No state, no events.

import { t } from '../i18n/index';
import { openCtxMenu } from '../shared/ui/ctx-menu';
import type { CsvMark } from './cm-csv';
import type { CsvTable } from './csv-text';

export type Key = Parameters<typeof t>[0];

export const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
};

/** Rows drawn beyond the visible ones, each side. */
const MARGIN = 30;
/** Row height before one has been measured. */
export const ROW_HEIGHT = 27;
/** The viewport height when the grid has no layout. */
const VIEWPORT = 600;

function viewRows(root: HTMLElement, rowHeight: number): [number, number] {
  const top = root.scrollTop;
  return [Math.floor(top / rowHeight), Math.ceil((top + (root.clientHeight || VIEWPORT)) / rowHeight)];
}

/** Draws `table` for the rows `root` shows, plus the rows the caller pins (the selected one, the one being edited). */
export function createRowWindow(root: HTMLElement, table: HTMLTableElement) {
  let rowHeight = ROW_HEIGHT;
  let span = { from: 1, to: 1 };
  let frame = 0;
  return {
    /** Rebuild the table; returns the number of columns. */
    draw(csv: CsvTable, marks: CsvMark[], idPrefix: string, pinned: number[]): number {
      const count = csv.rows.length;
      const [first, last] = viewRows(root, rowHeight);
      span = { from: Math.max(1, first - MARGIN), to: Math.min(count, last + MARGIN + 1) };
      const rows = new Set<number>(count > 0 ? [0] : []);
      for (let r = span.from; r < span.to; r++) rows.add(r);
      for (const r of pinned) if (r < count) rows.add(r);
      return drawTable(table, csv, marks, idPrefix, [...rows].sort((x, y) => x - y), rowHeight);
    },
    /** True once the view is within a few rows of what is drawn, with more rows beyond. */
    nearsEdge(count: number): boolean {
      const [first, last] = viewRows(root, rowHeight);
      return (first - 3 < span.from && span.from > 1) || (last + 3 > span.to && span.to < count);
    },
    /** Scrolling: redraw once a frame, and only when the view nears the edge of what is drawn. */
    onScroll(count: () => number, redraw: () => void): void {
      if (frame || typeof requestAnimationFrame === 'undefined') return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (this.nearsEdge(count())) redraw();
      });
    },
    destroy(): void { if (frame) cancelAnimationFrame(frame); },
    /** Take the real row height from a drawn row; spacers are resized in place, so no rebuild is needed. */
    measure(count: number): void {
      const h = table.querySelector<HTMLElement>('tr[role="row"]:not(.csv-head)')?.offsetHeight ?? 0;
      if (h <= 0 || Math.abs(h - rowHeight) < 0.5) return;
      rowHeight = h;
      resizeSpacers(table, rowHeight, count);
    },
  };
}

/** A table with only its header shows an empty row under it; the document gets that row when something is put in it. */
export const isDraft = (csv: CsvTable | null): boolean => csv?.rows.length === 1;

/** The rows on screen: the file's, and the empty one of a draft, whose offsets are the end of the text. */
export function drawnTable(csv: CsvTable): CsvTable {
  if (!isDraft(csv)) return csv;
  const at = csv.text.length;
  return { ...csv, rows: [...csv.rows, { from: at, to: at, end: at, cells: csv.rows[0].cells.map(() => ({ from: at, to: at, value: '', quoted: false })) }] };
}

/** Rebuild `table` with only the rows in `drawn` (ascending indexes); each gap is a spacer of `rowHeight` per skipped row, so the scrollbar keeps the whole table's size. Returns the number of columns. */
function drawTable(table: HTMLTableElement, csv: CsvTable, marksList: CsvMark[], idPrefix: string, drawn: number[], rowHeight: number): number {
  const cols = csv.rows.reduce((m, r) => Math.max(m, r.cells.length), 1);
  const headCols = csv.rows[0]?.cells.length ?? 0;
  const marks = new Map(marksList.map((m) => [m.row, m]));
  const body = el('tbody');
  let next = 0;
  for (const r of drawn) {
    if (r > next) body.appendChild(spacer((r - next) * rowHeight, cols + 2));
    const row = csv.rows[r];
    const tr = el('tr', r === 0 ? 'csv-head' : undefined);
    tr.setAttribute('role', 'row');
    tr.setAttribute('aria-rowindex', String(r + 1));
    const mark = marks.get(r + 1);
    if (mark) { tr.classList.add('csv-mark', `csv-mark-${mark.level}`); }
    const num = el('th', 'csv-rownum', String(r + 1));
    num.setAttribute('role', 'rowheader');
    num.dataset.r = String(r);
    num.setAttribute('aria-label', t('csv.row_number', { n: r + 1 }));
    num.appendChild(menuButton('csv.row_menu', 'row'));
    tr.appendChild(num);
    for (let c = 0; c < cols; c++) tr.appendChild(cellNode(row.cells[c]?.value, r, c, r === 0 && c >= headCols, idPrefix));
    if (r === 0) tr.appendChild(el('td', 'csv-add-col')).appendChild(addButton('add-column', 'csv.add_column'));
    if (mark) {
      const why = el('td', 'csv-why', mark.message);
      why.setAttribute('role', 'gridcell');
      tr.appendChild(why);
    }
    body.appendChild(tr);
    next = r + 1;
  }
  if (csv.rows.length > next) body.appendChild(spacer((csv.rows.length - next) * rowHeight, cols + 2));
  const add = el('tr', 'csv-add-row');
  add.setAttribute('aria-rowindex', String(csv.rows.length + 1));
  add.appendChild(el('th', 'csv-rownum')).appendChild(addButton('add-row', 'csv.add_row'));
  body.appendChild(add);
  table.setAttribute('aria-rowcount', String(csv.rows.length + 1));
  table.replaceChildren(body);
  return cols;
}

/** After the row height is measured, resize each spacer in place; no rebuild. */
export function resizeSpacers(table: HTMLElement, rowHeight: number, count: number): void {
  const gaps = [...table.querySelectorAll<HTMLElement>('.csv-spacer td')];
  const drawn = [...table.querySelectorAll('tr[role="row"]')].map((tr) => Number(tr.getAttribute('aria-rowindex')) - 1);
  let next = 0;
  for (const r of [...drawn, count]) {
    if (r > next) { const gap = gaps.shift(); if (gap) gap.style.height = `${(r - next) * rowHeight}px`; }
    next = r + 1;
  }
}

/** Stands in for rows not drawn. */
function spacer(height: number, span: number): HTMLElement {
  const tr = el('tr', 'csv-spacer');
  tr.setAttribute('aria-hidden', 'true');
  const td = el('td');
  td.colSpan = span;
  td.style.height = `${height}px`;
  tr.appendChild(td);
  return tr;
}

function addButton(action: string, label: Key): HTMLElement {
  const b = el('button', 'csv-add', '+');
  b.type = 'button';
  b.dataset.action = action;
  b.setAttribute('aria-label', t(label));
  return b;
}

function cellNode(value: string | undefined, r: number, c: number, extraHead: boolean, idPrefix: string): HTMLElement {
  const td = el('td', 'csv-cell');
  td.id = `${idPrefix}-${r}-${c}`;
  td.setAttribute('role', 'gridcell');
  td.dataset.r = String(r);
  td.dataset.c = String(c);
  if (extraHead) {
    td.textContent = '·';
    td.classList.add('csv-extra');
    td.setAttribute('aria-label', t('csv.extra_column'));
  } else if (value === undefined) {
    td.classList.add('csv-ghost');
  } else {
    const nl = value.indexOf('\n');
    td.textContent = nl < 0 ? value : value.slice(0, nl).replace(/\r$/, '');
    if (nl >= 0) td.appendChild(el('span', 'csv-newline', ' ↵'));
  }
  if (r === 0) td.appendChild(menuButton('csv.col_menu', 'column'));
  return td;
}

function menuButton(label: Key, kind: 'row' | 'column'): HTMLElement {
  const b = el('button', 'csv-menu-btn', '⋯');
  b.type = 'button';
  b.tabIndex = -1;
  b.dataset.menu = kind;
  b.setAttribute('aria-label', t(label));
  return b;
}

/** The row or column menu under `anchor`. `above` and `below` mean left and right for a column. */
export function openCsvMenu(anchor: HTMLElement, kind: 'row' | 'column', run: (action: 'above' | 'below' | 'delete') => void): void {
  const row = kind === 'row';
  const item = (label: Key, id: string, action: 'above' | 'below' | 'delete') => ({ label: t(label), id, action: () => run(action) });
  openCtxMenu({
    position: { kind: 'below', anchor },
    ariaLabel: t(row ? 'csv.row_menu' : 'csv.col_menu'),
    logSurface: 'csv-grid',
    entries: [
      item(row ? 'csv.row_insert_above' : 'csv.col_insert_left', `${kind}-above`, 'above'),
      item(row ? 'csv.row_insert_below' : 'csv.col_insert_right', `${kind}-below`, 'below'),
      item(row ? 'csv.row_delete' : 'csv.col_delete', `${kind}-delete`, 'delete'),
    ],
  });
}

export function copyValue(e: ClipboardEvent, value: string | undefined): void {
  if (value === undefined) return;
  e.preventDefault();
  e.clipboardData?.setData('text/plain', value);
}

export type Move = 'down' | 'right' | 'left' | 'stay';

/** Where the selection goes after a committed edit at (`row`, `col`). */
export function cellAfter(move: Move, row: number, col: number, rows: number, cols: number): { row: number; col: number } {
  if (move === 'down') return { row: row + 1, col };
  if (move === 'right') return col + 1 < cols ? { row, col: col + 1 } : { row: Math.min(row + 1, rows - 1), col: 0 };
  if (move === 'left') return { row, col: Math.max(0, col - 1) };
  return { row, col };
}

/** The input a cell is edited in: a textarea when the value has several lines. */
export function editorInput(value: string, label: string): HTMLInputElement | HTMLTextAreaElement {
  const input = value.includes('\n') ? el('textarea', 'csv-input') : el('input', 'csv-input');
  if (input instanceof HTMLTextAreaElement) input.rows = Math.min(6, value.split('\n').length + 1);
  input.value = value;
  input.setAttribute('aria-label', label);
  return input;
}
