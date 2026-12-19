// csv-view.ts — puts the table beside the CodeMirror text of a CSV and the band above
// both. The CodeMirror view stays mounted and holds the document; the table is a sibling
// element shown in its place. A switch in the band flips between them.
//
// The seam for a layer that knows what a CSV means (a list of addresses, say):
//   - `setMarks` puts a note on rows, drawn in both views;
//   - `setSummary` replaces the band's default "{rows} rows · {cols} columns";
//   - `setPasteRows` says which pasted text is a run of rows, and `setPlaceholder` what an empty first row asks for.

import { StateEffect } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { t } from '../i18n/index';
import { csvFallback, csvTableOf, setCsvMarks, type CsvMark } from './cm-csv';
import { createCsvGrid, type CsvGrid } from './csv-grid';

export type CsvViewMode = 'table' | 'text';

export interface CsvEditor {
  setMarks(marks: CsvMark[]): void;
  /** Text shown at the band's left in place of the row and column count; null restores it. A quote that never closes still wins. */
  setSummary(summary: string | Node | null): void;
  /** See `CsvGridOptions.pasteRows`. */
  setPasteRows(read: (text: string) => string[] | null): void;
  /** Muted text in the empty first row of a table that has only its header. */
  setPlaceholder(text: string): void;
  /** Put the keyboard in the view in force. */
  focus(): void;
  /** Edit ▸ Select All in the table view when it has the keyboard; false otherwise (Text answers for itself). */
  selectAll(): boolean;
  setMode(mode: CsvViewMode): void;
  /** The view in force: Text whenever the table cannot draw the file. */
  mode(): CsvViewMode;
  destroy(): void;
}

export interface CsvEditorOptions {
  view: EditorView;
  /** Holds the CodeMirror view; the band and the table are added beside it. */
  container: HTMLElement;
  /** Names the file for the choice kept for the session. */
  path: () => string | undefined;
}

/** The view each file was last shown in, for the session. */
const chosen = new Map<string, CsvViewMode>();

export function mountCsvEditor(options: CsvEditorOptions): CsvEditor {
  const { view, container } = options;
  const key = () => options.path() ?? '';
  let userMode: CsvViewMode = chosen.get(key()) ?? 'table';
  let summary: string | Node | null = null;
  let dirty = true;
  let pasteRows: (text: string) => string[] | null = () => null;

  const band = document.createElement('div');
  band.className = 'moss-csv-band';
  const text = document.createElement('span');
  text.className = 'moss-csv-summary';
  text.setAttribute('role', 'status');
  const switcher = document.createElement('div');
  switcher.className = 'moss-csv-switch';
  switcher.setAttribute('role', 'group');
  switcher.setAttribute('aria-label', t('csv.view_label'));
  const buttons = (['table', 'text'] as const).map((mode) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.dataset.mode = mode;
    b.textContent = t(mode === 'table' ? 'csv.view_table' : 'csv.view_text');
    b.addEventListener('click', () => setMode(mode));
    switcher.appendChild(b);
    return b;
  });
  band.append(text, switcher);

  const grid: CsvGrid = createCsvGrid(view, { requestText: () => setMode('text'), pasteRows: (text) => pasteRows(text) });
  container.insertBefore(band, view.dom);
  container.insertBefore(grid.el, view.dom.nextSibling);
  container.classList.add('moss-csv');

  function fallback() { return csvFallback(csvTableOf(view.state)); }
  const mode = (): CsvViewMode => (fallback() ? 'text' : userMode);

  function paint(): void {
    const fb = fallback();
    const shown = mode();
    grid.el.hidden = shown !== 'table';
    // CodeMirror's own `display` is `!important`.
    if (shown === 'table') view.dom.style.setProperty('display', 'none', 'important');
    else view.dom.style.removeProperty('display');
    for (const b of buttons) b.setAttribute('aria-pressed', String(b.dataset.mode === shown));
    // Too large: the switch is dimmed. A quote that never closes: Text is the only honest view too.
    for (const b of buttons) b.disabled = fb !== null;
    switcher.classList.toggle('moss-csv-switch-dim', fb !== null);
    const csv = csvTableOf(view.state);
    if (fb?.kind === 'quote') text.textContent = t('csv.unclosed_quote', { n: fb.line });
    else if (fb?.kind === 'large') text.textContent = t('csv.too_large');
    else if (summary !== null) text.replaceChildren(summary);
    else {
      const cols = Math.max(0, ...(csv?.rows.map((r) => r.cells.length) ?? []));
      text.textContent = t('csv.band_size', { rows: csv?.rows.length ?? 0, cols });
    }
    band.classList.toggle('moss-csv-band-warn', fb?.kind === 'quote');
    if (shown === 'table' && dirty) { grid.render(); dirty = false; }
  }

  function setMode(next: CsvViewMode): void {
    if (fallback()) return;
    userMode = next;
    chosen.set(key(), next);
    paint();
    if (next === 'table') grid.render(); else view.requestMeasure();
    focus();
  }

  function focus(): void {
    if (mode() === 'table') grid.focus(); else view.focus();
  }

  let destroyed = false;
  const observer = (u: import('@codemirror/view').ViewUpdate) => {
    if (!destroyed && (u.docChanged || u.transactions.some((tr) => tr.effects.some((e) => e.is(setCsvMarks))))) {
      dirty = true;
      paint();
    }
  };
  view.dispatch({ effects: StateEffect.appendConfig.of(EditorView.updateListener.of(observer)) });
  paint();

  return {
    setMarks: (marks) => view.dispatch({ effects: setCsvMarks.of(marks) }),
    setSummary: (next) => { summary = next; paint(); },
    setPasteRows: (read) => { pasteRows = read; },
    setPlaceholder: grid.setPlaceholder,
    focus,
    selectAll: () => mode() === 'table' && grid.selectAll(),
    setMode,
    mode,
    destroy: () => {
      destroyed = true;
      band.remove();
      grid.destroy();
      view.dom.style.display = '';
      container.classList.remove('moss-csv');
    },
  };
}

/** What to tell the person when a CSV cannot be read because it is not UTF-8 (a spreadsheet's legacy export); null for any other failure. */
export function csvOpenFailure(filePath: string, error: string): string | null {
  return /\.csv$/i.test(filePath) && /valid UTF-8/.test(error) ? t('editor.not_utf8') : null;
}
