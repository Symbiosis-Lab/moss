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

/** Rebuild `table` from `csv`; returns the number of columns drawn. */
export function drawTable(table: HTMLTableElement, csv: CsvTable, marksList: CsvMark[], idPrefix: string): number {
  const cols = Math.max(1, ...csv.rows.map((r) => r.cells.length));
  const headCols = csv.rows[0]?.cells.length ?? 0;
  const marks = new Map(marksList.map((m) => [m.row, m]));
  const body = el('tbody');
  csv.rows.forEach((row, r) => {
    const tr = el('tr', r === 0 ? 'csv-head' : undefined);
    tr.setAttribute('role', 'row');
    const mark = marks.get(r + 1);
    if (mark) { tr.classList.add('csv-mark', `csv-mark-${mark.level}`); tr.title = mark.message; }
    const num = el('th', 'csv-rownum', String(r + 1));
    num.setAttribute('role', 'rowheader');
    num.dataset.r = String(r);
    num.setAttribute('aria-label', t('csv.row_number', { n: r + 1 }));
    num.appendChild(menuButton('csv.row_menu', 'row'));
    tr.appendChild(num);
    for (let c = 0; c < cols; c++) tr.appendChild(cellNode(row.cells[c]?.value, r, c, r === 0 && c >= headCols, idPrefix));
    if (r === 0) tr.appendChild(el('td', 'csv-add-col')).appendChild(addButton('add-column', 'csv.add_column'));
    body.appendChild(tr);
  });
  const add = el('tr', 'csv-add-row');
  add.appendChild(el('th', 'csv-rownum')).appendChild(addButton('add-row', 'csv.add_row'));
  body.appendChild(add);
  table.replaceChildren(body);
  return cols;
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
