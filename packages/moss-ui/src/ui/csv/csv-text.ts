// csv-text.ts — read a CSV text into cells with their offsets, and describe edits as
// text changes that touch only the bytes they name.
//
// The reading rules are those of `read_table` in moss-core (quotes open only at a
// cell's start, `""` is a quote, LF or CRLF end a row, a leading BOM is dropped from the
// first cell); a shared vectors file runs against both readers. Unlike `read_table` the
// BOM stays in the text: the first cell's span starts after it.
//
// Pure: no DOM, no CodeMirror view. Offsets are UTF-16 units, like a CodeMirror document.

export interface CsvCell {
  /** Start of the cell's text, its opening quote included. */
  from: number;
  /** End of the cell's text, its closing quote included, before any delimiter or line break. */
  to: number;
  value: string;
  /** The cell's text begins with a quote. */
  quoted: boolean;
}

export interface CsvRow {
  from: number;
  /** End of the last cell, before the line break. */
  to: number;
  /** Start of the next row: past the line break, or the end of the text. */
  end: number;
  cells: CsvCell[];
}

export interface CsvTable {
  text: string;
  delimiter: string;
  /** The line break the file uses, from its first row; LF when it has none. */
  eol: '\n' | '\r\n';
  rows: CsvRow[];
  /** The line a quote opens on that never closes. */
  unclosedQuote: number | null;
}

/** A change in CodeMirror's `ChangeSpec` shape, in the coordinates of the text it was made from. */
export interface CsvChange { from: number; to?: number; insert?: string }

/** `;` when the first line has `;` and no `,`, else `,`. */
export function detectDelimiter(text: string): string {
  const nl = text.indexOf('\n');
  const first = nl < 0 ? text : text.slice(0, nl);
  return first.includes(';') && !first.includes(',') ? ';' : ',';
}

export function readCsv(text: string, delimiter: string = detectDelimiter(text)): CsvTable {
  const rows: CsvRow[] = [];
  let cells: CsvCell[] = [];
  let eol: '\n' | '\r\n' | null = null;
  let i = text.charCodeAt(0) === 0xfeff ? 1 : 0;
  let cellFrom = i;
  let rowFrom = i;
  let value = '';
  let open = false;
  let line = 1;
  let opened = 1;
  const pushCell = (to: number) => {
    cells.push({ from: cellFrom, to, value, quoted: text[cellFrom] === '"' });
    value = '';
  };
  while (i < text.length) {
    const c = text[i];
    if (c === '"' && open && text[i + 1] === '"') { value += '"'; i += 2; continue; }
    if (c === '"' && open) { open = false; i++; continue; }
    if (c === '"' && value === '') { open = true; opened = line; i++; continue; }
    if (open) { if (c === '\n') line++; value += c; i++; continue; }
    if (c === delimiter) { pushCell(i); i++; cellFrom = i; continue; }
    if (c === '\r' && text[i + 1] === '\n') { i++; continue; }
    if (c === '\n') {
      const crlf = text[i - 1] === '\r';
      const to = crlf ? i - 1 : i;
      eol ??= crlf ? '\r\n' : '\n';
      pushCell(to);
      rows.push({ from: rowFrom, to, end: i + 1, cells });
      cells = [];
      line++;
      i++;
      cellFrom = rowFrom = i;
      continue;
    }
    value += c;
    i++;
  }
  if (value !== '' || cells.length > 0) {
    pushCell(text.length);
    rows.push({ from: rowFrom, to: text.length, end: text.length, cells });
  }
  return { text, delimiter, eol: eol ?? '\n', rows, unclosedQuote: open ? opened : null };
}

function encode(value: string, delimiter: string, keepQuotes: boolean): string {
  const needs = value.includes(delimiter) || /["\r\n]/.test(value);
  return needs || keepQuotes ? `"${value.replaceAll('"', '""')}"` : value;
}

/** A row that is one empty line: it holds no cells to speak of. */
const isBlank = (row: CsvRow) => row.from === row.to;

/** The text of a replacement cell: quoted when it needs to be, or when it already was. */
function cellText(table: CsvTable, row: CsvRow, cell: CsvCell, value: string): string {
  const keep = cell.quoted && !(value === '' && row.cells.length === 1);
  return encode(value, table.delimiter, keep);
}

/** Add lines after the last row without adding or dropping a final line break. */
function appendLines(table: CsvTable, lines: string[]): CsvChange[] {
  if (lines.length === 0) return [];
  const { text, eol, rows } = table;
  const last = rows[rows.length - 1];
  const terminated = !last || last.end > last.to;
  const insert = terminated ? lines.map((l) => l + eol).join('') : eol + lines.join(eol);
  return [{ from: text.length, insert }];
}

const width = (table: CsvTable) => Math.max(1, table.rows[0]?.cells.length ?? 1);

/** Set one cell. A cell past the end of a short row pads the row with delimiters, a row past the last is added; clearing one adds nothing. */
export function setCell(table: CsvTable, row: number, col: number, value: string): CsvChange[] {
  const r = table.rows[row];
  if (!r) return value === '' ? [] : appendLines(table, [table.delimiter.repeat(col) + encode(value, table.delimiter, false)]);
  const cell = r.cells[col];
  if (cell) {
    if (cell.value === value) return [];
    return [{ from: cell.from, to: cell.to, insert: cellText(table, r, cell, value) }];
  }
  if (value === '') return [];
  const pad = table.delimiter.repeat(col - r.cells.length + 1);
  return [{ from: r.to, insert: pad + encode(value, table.delimiter, false) }];
}

/** Insert an empty row before row `at`; `at === rows.length` appends. */
export function insertRow(table: CsvTable, at: number): CsvChange[] {
  const line = table.delimiter.repeat(width(table) - 1);
  const before = table.rows[at];
  if (before) return [{ from: before.from, insert: line + table.eol }];
  return appendLines(table, [line]);
}

export function deleteRow(table: CsvTable, row: number): CsvChange[] {
  const r = table.rows[row];
  if (!r) return [];
  const prev = table.rows[row - 1];
  if (r.end === r.to && prev) return [{ from: prev.to, to: r.to }];
  return [{ from: r.from, to: r.end }];
}

/** Insert an empty column so it becomes column `at`. A row shorter than the header is left as it is. */
export function insertColumn(table: CsvTable, at: number): CsvChange[] {
  const out: CsvChange[] = [];
  const header = width(table);
  for (const r of table.rows) {
    const cell = r.cells[at];
    if (isBlank(r) || (!cell && r.cells.length < header)) continue;
    if (cell || r.cells.length === at) out.push({ from: cell?.from ?? r.to, insert: table.delimiter });
  }
  return out;
}

export function deleteColumn(table: CsvTable, col: number): CsvChange[] {
  const out: CsvChange[] = [];
  for (const r of table.rows) {
    const cell = r.cells[col];
    if (!cell) continue;
    const next = r.cells[col + 1];
    const prev = r.cells[col - 1];
    const span = next ? [cell.from, next.from] : prev ? [prev.to, cell.to] : [cell.from, cell.to];
    if (span[1] > span[0]) out.push({ from: span[0], to: span[1] });
  }
  return out;
}

/**
 * Fill cells from (`row`, `col`) with pasted text: tabs separate cells, line breaks end
 * rows, quotes work as in the file. Short rows are padded and rows past the end are added.
 */
export function pasteBlock(table: CsvTable, row: number, col: number, pasted: string): CsvChange[] {
  const grid = readCsv(pasted, '\t').rows.map((r) => r.cells.map((c) => c.value));
  const out: CsvChange[] = [];
  const added: string[] = [];
  grid.forEach((values, k) => {
    const r = table.rows[row + k];
    if (!r) {
      added.push([...Array<string>(col).fill(''), ...values].map((v) => encode(v, table.delimiter, false)).join(table.delimiter));
      return;
    }
    values.forEach((v, j) => out.push(...replaceIfExists(table, r, col + j, v)));
    let tail = '';
    for (let idx = r.cells.length; idx < col + values.length; idx++) {
      tail += table.delimiter + (idx >= col ? encode(values[idx - col], table.delimiter, false) : '');
    }
    if (tail) out.push({ from: r.to, insert: tail });
  });
  return [...out, ...appendLines(table, added)];
}

/**
 * Add one row per value, each in column `col`, after the last row that holds anything:
 * empty rows at the end are filled, and no value already there is replaced.
 */
function addRows(table: CsvTable, col: number, values: string[]): { row: number; changes: CsvChange[] } {
  let row = table.rows.length;
  while (row > 1 && table.rows[row - 1].cells.every((c) => c.value === '')) row--;
  const pasted = values.map((v) => encode(v, '\t', false)).join('\n');
  return { row, changes: pasteBlock(table, row, col, pasted) };
}

/** Paste `text` at a cell, or add `values` when it stands for several rows; `row` is the first one filled. */
export function pasteAt(table: CsvTable, row: number, col: number, text: string, values: string[] | null): { row: number; changes: CsvChange[] } {
  if (values && values.length > 1) return addRows(table, col, values);
  return { row, changes: pasteBlock(table, row, col, values?.[0] ?? text) };
}

function replaceIfExists(table: CsvTable, r: CsvRow, col: number, value: string): CsvChange[] {
  const cell = r.cells[col];
  return cell && cell.value !== value ? [{ from: cell.from, to: cell.to, insert: cellText(table, r, cell, value) }] : [];
}
