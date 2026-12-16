// csv-grid.ts — the table view of a CSV: a second way to see and change the editor's one
// document. It draws the tokenizer's output on every call to `render()` and keeps no model
// of its own beyond the selected cell and the cell being edited. A committed edit is one
// transaction on the document, so save, undo and merge are the editor's own.
//
// Only the rows in view, a margin around them, the header, the selected row and the row
// being edited are drawn; spacers stand in for the rest so the scrollbar keeps the true size.

import type { EditorView } from '@codemirror/view';
import { t } from '../i18n/index';
import { csvMarksField, csvTableOf } from './cm-csv';
import { cellAfter, copyValue, createRowWindow, drawnTable, editorInput, el, isDraft, openCsvMenu, type Move } from './csv-grid-draw';
import { deleteColumn, deleteRow, insertColumn, insertRow, pasteAt, setCell, type CsvChange, type CsvTable } from './csv-text';

export interface CsvGrid {
  readonly el: HTMLElement;
  /** Redraw from the document as it is now. */
  render(): void;
  focus(): void;
  /** Edit ▸ Select All with the table focused: every row, though only some are drawn. False when the table is not the one asked (a cell being edited has its own). */
  selectAll(): boolean;
  /** Muted text in the empty first row of a table that has only its header. */
  setPlaceholder(text: string): void;
  destroy(): void;
}

export interface CsvGridOptions {
  /** ⌘F in the table: the caller shows Text, where find works. */
  requestText(): void;
  /** The rows pasted text stands for, when the file's meaning says so (addresses on one line): they are added, never written over a filled row. Null leaves the paste to the table. */
  pasteRows(text: string): string[] | null;
}

const ARROWS: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };

let gridCount = 0;

export function createCsvGrid(view: EditorView, options: CsvGridOptions): CsvGrid {
  const root = el('div', 'moss-csv-grid');
  const table = el('table');
  table.tabIndex = 0;
  table.setAttribute('role', 'grid');
  root.appendChild(table);

  // Below the header, so a first paste or keystroke never replaces it.
  let sel = { row: 1, col: 0 };
  let placeholder = '';
  let editing: { input: HTMLInputElement | HTMLTextAreaElement; row: number; col: number } | null = null;
  let cols = 1;
  const rows = createRowWindow(root, table);
  let redrawing = false;
  const idPrefix = `csv-${++gridCount}`;

  const current = (): CsvTable | null => csvTableOf(view.state);
  const rowCount = () => { const csv = current(); return isDraft(csv) ? 2 : csv?.rows.length ?? 0; };

  /** Dispatch the changes; the view observer redraws. False when there was nothing to change, so the caller redraws. */
  function commit(changes: CsvChange[], kind: string): boolean {
    if (changes.length === 0) return false;
    view.dispatch({ changes, userEvent: `input.csv-${kind}` });
    return true;
  }

  // ── Drawing ──────────────────────────────────────────────────────────────

  function render(): void { editing = null; root.classList.remove('csv-all'); draw(); }

  /** Whole table selected (`csv-all`): copy takes the document, not the rows drawn. Any move or edit ends it; Delete and paste only end it, since changing the one cell underneath is not what is shown. */
  function selectAll(): boolean {
    root.classList.toggle('csv-all', !editing && document.activeElement === table);
    return root.classList.contains('csv-all');
  }

  /** Redraw the window, keeping an open edit alive: its input moves into the new cell. */
  function draw(): void {
    const csv = current();
    const top = root.scrollTop;
    const open = editing;
    const caret = open && [open.input.selectionStart, open.input.selectionEnd] as const;
    redrawing = true;
    cols = csv ? rows.draw(drawnTable(csv), view.state.field(csvMarksField), idPrefix, [sel.row, ...(editing ? [editing.row] : [])]) : 1;
    if (placeholder && isDraft(csv)) cellAt(1, 0)?.appendChild(el('span', 'csv-placeholder', placeholder));
    const td = open && cellAt(open.row, open.col);
    if (open && td) {
      td.classList.add('csv-editing');
      td.replaceChildren(open.input);
      open.input.focus();
      if (caret?.[0] != null && caret[1] != null) open.input.setSelectionRange(caret[0], caret[1]);
    }
    redrawing = false;
    clampSelection();
    paintSelection(false);
    root.scrollTop = top;
    rows.measure(rowCount());
  }

  function cellAt(r: number, c: number): HTMLElement | null {
    return table.querySelector<HTMLElement>(`td[data-r="${r}"][data-c="${c}"]`);
  }

  function clampSelection(): void {
    sel = { row: Math.min(sel.row, Math.max(0, rowCount() - 1)), col: Math.min(sel.col, cols - 1) };
  }

  function paintSelection(scroll = true): void {
    if (scroll && !cellAt(sel.row, sel.col)) draw();
    const prev = table.querySelector('[aria-selected="true"]');
    prev?.classList.remove('csv-selected');
    prev?.removeAttribute('aria-selected');
    const td = cellAt(sel.row, sel.col);
    if (!td) { table.removeAttribute('aria-activedescendant'); return; }
    td.classList.add('csv-selected');
    td.setAttribute('aria-selected', 'true');
    table.setAttribute('aria-activedescendant', td.id);
    if (scroll) (td as { scrollIntoView?: (o: object) => void }).scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }

  function select(row: number, col: number): void {
    root.classList.remove('csv-all');
    sel = { row, col };
    clampSelection();
    paintSelection();
  }

  // ── Editing ──────────────────────────────────────────────────────────────

  function beginEdit(initial?: string): void {
    const csv = current();
    const td = cellAt(sel.row, sel.col);
    if (!csv || !td || editing) return;
    const value = initial ?? csv.rows[sel.row]?.cells[sel.col]?.value ?? '';
    const input = editorInput(value, t('csv.edit_cell'));
    if (td.querySelector('.csv-placeholder')) input.placeholder = placeholder;
    editing = { input, row: sel.row, col: sel.col };
    td.classList.add('csv-editing');
    td.replaceChildren(input);
    input.focus();
    if (initial === undefined) input.select();
    input.addEventListener('keydown', (e: Event) => onInputKey(e as KeyboardEvent));
    input.addEventListener('blur', () => { if (!redrawing && editing?.input === input) finishEdit('stay'); });
  }

  function onInputKey(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const multi = editing?.input instanceof HTMLTextAreaElement;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cancelEdit(); }
    else if (e.key === 'Enter' && !(multi && e.shiftKey)) { e.preventDefault(); e.stopPropagation(); finishEdit('down'); }
    else if (e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); finishEdit(e.shiftKey ? 'left' : 'right'); }
  }

  function cancelEdit(): void {
    if (!editing) return;
    render();
    table.focus();
  }

  /** Commit the open edit as one transaction, then move. Enter on the last row adds a row in the same transaction. */
  function finishEdit(move: Move): void {
    const csv = current();
    if (!editing || !csv) return;
    const { input, row, col } = editing;
    editing = null;
    const changes = setCell(csv, row, col, input.value);
    if (move === 'down' && changes.length + csv.rows.length > 1 && row >= csv.rows.length - 1) changes.push(...insertRow(csv, csv.rows.length));
    sel = cellAfter(move, row, col, rowCount(), cols);
    if (!commit(changes, 'cell')) render();
    table.focus();
  }

  // ── Row and column actions ───────────────────────────────────────────────

  /** The menu's row and column actions are one: `above` and `below` mean left and right for a column. */
  function lineAction(axis: 'row' | 'column', kind: 'above' | 'below' | 'delete', i: number): void {
    const csv = current();
    if (!csv) return;
    const isRow = axis === 'row';
    const at = kind === 'below' ? i + 1 : i;
    sel = isRow ? { row: at, col: sel.col } : { row: sel.row, col: at };
    const changes = kind === 'delete' ? (isRow ? deleteRow : deleteColumn)(csv, i) : (isRow ? insertRow : insertColumn)(csv, at);
    if (!commit(changes, axis)) render();
  }

  function openMenu(anchor: HTMLElement, kind: 'row' | 'column', index: number): void {
    openCsvMenu(anchor, kind, (action) => lineAction(kind, action as 'above' | 'below' | 'delete', index));
  }

  // ── Events ───────────────────────────────────────────────────────────────

  function onPointerDown(e: MouseEvent): void {
    const target = e.target as HTMLElement;
    if (editing && editing.input.contains(target)) return;
    const menu = target.closest<HTMLElement>('[data-menu]');
    if (menu) {
      e.preventDefault();
      const owner = menu.closest<HTMLElement>('[data-r]')!;
      const idx = menu.dataset.menu === 'row' ? Number(owner.dataset.r) : Number(owner.dataset.c);
      openMenu(menu, menu.dataset.menu as 'row' | 'column', idx);
      return;
    }
    const action = target.closest<HTMLElement>('[data-action]')?.dataset.action;
    if (action === 'add-row') { e.preventDefault(); const csv = current(); if (csv) { sel = { row: csv.rows.length, col: sel.col }; commit(insertRow(csv, csv.rows.length), 'row'); } return; }
    if (action === 'add-column') { e.preventDefault(); const csv = current(); if (csv) commit(insertColumn(csv, cols), 'column'); return; }
    const td = target.closest<HTMLElement>('td[data-c]');
    if (td) { select(Number(td.dataset.r), Number(td.dataset.c)); table.focus(); }
  }

  function onKeyDown(e: KeyboardEvent): void {
    if (e.target !== table || e.isComposing) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') { options.requestText(); return; }
    if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === 'a') { e.preventDefault(); selectAll(); return; }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const all = root.classList.contains('csv-all');
    root.classList.remove('csv-all');
    const step = ARROWS[e.key];
    if (step) { e.preventDefault(); select(sel.row + step[0], sel.col + step[1]); return; }
    if (e.key === 'Enter' || e.key === 'F2') { e.preventDefault(); beginEdit(); return; }
    if (e.key === 'Backspace' || e.key === 'Delete') { e.preventDefault(); const csv = all ? null : current(); if (csv) commit(setCell(csv, sel.row, sel.col, ''), 'cell'); return; }
    if (e.key === 'Tab') {
      const col = sel.col + (e.shiftKey ? -1 : 1);
      if (col < 0 || col >= cols) return; // let focus leave the grid
      e.preventDefault();
      select(sel.row, col);
      return;
    }
    if (e.key.length === 1) { e.preventDefault(); beginEdit(e.key); }
  }

  function onPaste(e: ClipboardEvent): void {
    if (root.classList.contains('csv-all')) { e.preventDefault(); root.classList.remove('csv-all'); return; }
    const csv = current();
    const text = e.clipboardData?.getData('text/plain');
    if (!csv || !text) return;
    const values = options.pasteRows(text);
    if (editing) {
      // An input would join the lines into one value, so a paste of several rows ends an edit that holds nothing yet.
      if (editing.input.value !== '' || !(values ? values.length > 1 : /[\t\n]./.test(text))) return;
      render();
      table.focus();
    }
    e.preventDefault();
    const { row, changes } = pasteAt(csv, sel.row, sel.col, text, values);
    sel = { row, col: sel.col };
    if (commit(changes, 'paste')) paintSelection();
  }

  function onContextMenu(e: MouseEvent): void {
    const target = e.target as HTMLElement;
    const anchor = target.closest<HTMLElement>('th.csv-rownum[data-r], td[data-c]');
    if (!anchor) return;
    e.preventDefault();
    const [row, col] = [Number(anchor.dataset.r), Number(anchor.dataset.c)];
    if (row === 0 && anchor.matches('td')) { openMenu(anchor, 'column', col); return; }
    if (anchor.matches('td')) select(row, col);
    openMenu(anchor, 'row', row);
  }

  root.addEventListener('scroll', () => rows.onScroll(rowCount, draw), { passive: true });
  root.addEventListener('mousedown', onPointerDown);
  root.addEventListener('dblclick', (e) => { if ((e.target as HTMLElement).closest('td[data-c]')) beginEdit(); });
  root.addEventListener('keydown', onKeyDown);
  root.addEventListener('paste', onPaste);
  root.addEventListener('copy', (e) => { if (!editing) copyValue(e, root.classList.contains('csv-all') ? view.state.doc.toString() : current()?.rows[sel.row]?.cells[sel.col]?.value); });
  root.addEventListener('contextmenu', onContextMenu);

  return {
    el: root,
    render,
    focus: () => table.focus(),
    selectAll,
    setPlaceholder: (text) => { placeholder = text; render(); },
    destroy: () => { rows.destroy(); root.remove(); },
  };
}
