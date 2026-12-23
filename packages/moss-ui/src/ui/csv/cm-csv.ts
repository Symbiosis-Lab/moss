// cm-csv.ts — the CSV editing extension: the Text view's look (monospace, muted
// delimiters, a heavier header line), the tokenized table kept beside the document,
// and the per-row marks an outside layer can set.
//
// The table view reads `csvTableOf(state)`; it keeps no model of its own.

import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { readCsv, type CsvTable } from './csv-text';

/** Over this many UTF-16 units of text, or this many rows, the file is shown as Text only. */
export const CSV_MAX_CHARS = 1024 * 1024;
export const CSV_MAX_ROWS = 5000;

/** A note on one row, drawn in both views. `row` is the spreadsheet's row number: the header is 1. */
export interface CsvMark {
  row: number;
  level: 'warn' | 'dim';
  message: string;
}

export const setCsvMarks = StateEffect.define<CsvMark[]>();

export const csvMarksField = StateField.define<CsvMark[]>({
  create: () => [],
  update: (marks, tr) => {
    for (const e of tr.effects) if (e.is(setCsvMarks)) return e.value;
    return marks;
  },
});

/** The document read as a table, or null when it is too large to read on every change. */
export const csvTableField = StateField.define<CsvTable | null>({
  create: (state) => tokenize(state.doc.length, () => state.doc.toString()),
  update: (table, tr) => (tr.docChanged ? tokenize(tr.newDoc.length, () => tr.newDoc.toString()) : table),
});

function tokenize(length: number, text: () => string): CsvTable | null {
  return length > CSV_MAX_CHARS ? null : readCsv(text());
}

export const csvTableOf = (state: EditorState): CsvTable | null => state.field(csvTableField, false) ?? null;

/** Why the table cannot draw this file honestly, if it cannot. */
export type CsvFallback = { kind: 'quote'; line: number } | { kind: 'large' };

export function csvFallback(table: CsvTable | null): CsvFallback | null {
  if (!table) return { kind: 'large' };
  if (table.unclosedQuote !== null) return { kind: 'quote', line: table.unclosedQuote };
  if (table.rows.length > CSV_MAX_ROWS) return { kind: 'large' };
  return null;
}

const delimiterMark = Decoration.mark({ class: 'cm-csv-delimiter' });

/** Decorations for the rows on screen only: a long file would otherwise pay for every row on every keystroke. */
function decorate(view: EditorView): DecorationSet {
  const state = view.state;
  const table = csvTableOf(state);
  if (!table || csvFallback(table)) return Decoration.none;
  const marks = new Map<number, CsvMark>();
  for (const m of state.field(csvMarksField)) marks.set(m.row, m);
  const builder = new RangeSetBuilder<Decoration>();
  const { rows } = table;
  let last = -1;
  for (const { from, to } of view.visibleRanges) {
    // First row whose line break lies past `from`.
    let lo = 0;
    let hi = rows.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (rows[mid].end <= from) lo = mid + 1; else hi = mid; }
    for (let i = Math.max(lo, last + 1); i < rows.length && rows[i].from <= to; i++, last = i - 1) {
      const row = rows[i];
      const lineFrom = state.doc.lineAt(row.from).from;
      const mark = marks.get(i + 1);
      // One decoration per line: two line decorations at one position would only stack.
      const classes = [i === 0 && 'cm-csv-header', mark && `cm-csv-mark cm-csv-mark-${mark.level}`].filter(Boolean).join(' ');
      if (classes) builder.add(lineFrom, lineFrom, Decoration.line({ class: classes, attributes: mark ? { 'data-why': mark.message } : undefined }));
      for (let c = 1; c < row.cells.length; c++) {
        const at = row.cells[c].from - 1;
        builder.add(at, at + 1, delimiterMark);
      }
    }
  }
  return builder.finish();
}

const decorations = ViewPlugin.fromClass(class {
  decorations: DecorationSet;
  constructor(view: EditorView) { this.decorations = decorate(view); }
  update(u: ViewUpdate): void {
    if (u.docChanged || u.viewportChanged || u.transactions.some((tr) => tr.effects.some((e) => e.is(setCsvMarks)))) this.decorations = decorate(u.view);
  }
}, { decorations: (v) => v.decorations });

export function csvEditingExtension(): Extension {
  return [
    csvTableField,
    csvMarksField,
    decorations,
    EditorView.theme({
      '.cm-content': { fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace', fontSize: '13px' },
    }),
  ];
}
