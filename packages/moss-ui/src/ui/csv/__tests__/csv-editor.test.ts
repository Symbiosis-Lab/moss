// csv-editor.test.ts — the table and the band over a real CodeMirror view: keyboard editing,
// one undo step per committed edit, and the view switch.

import { describe, test, expect, beforeEach } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo, redo } from '@codemirror/commands';
import { csvEditingExtension } from '../cm-csv';
import { mountCsvEditor, csvOpenFailure, type CsvEditor } from '../csv-view';
import { detectFileType } from '../../editor/file-types';

// A spreadsheet export; the editor holds LF, and CRLF tokenizing and editing is covered in csv-text.test.ts.
const SHEET = '\ufeffemail;name;note\nada@example.org;"Lovelace; Ada";x;extra\nben@example.org;"two\nlines"\ncarla@example.org\n';

let container: HTMLElement;
let view: EditorView;
let csv: CsvEditor;

function mount(doc: string, path = 'a.csv'): void {
  container = document.createElement('div');
  document.body.appendChild(container);
  view = new EditorView({ state: EditorState.create({ doc, extensions: [history(), csvEditingExtension()] }), parent: container });
  csv = mountCsvEditor({ view, container, path: () => path });
}

const grid = () => container.querySelector<HTMLElement>('table')!;
const band = () => container.querySelector<HTMLElement>('.moss-csv-band')!;
const cell = (r: number, c: number) => container.querySelector<HTMLElement>(`td[data-r="${r}"][data-c="${c}"]`)!;
const key = (target: HTMLElement, k: string, init: KeyboardEventInit = {}) =>
  target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init }));
const input = () => container.querySelector<HTMLInputElement | HTMLTextAreaElement>('.csv-input')!;
const click = (el: HTMLElement) => el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
/** Type into the open cell input and press a key there. */
function typeThen(value: string, k: string, init: KeyboardEventInit = {}) {
  input().value = value;
  key(input(), k, init);
}

// jsdom measures nothing; CodeMirror only needs these to exist.
const noRects = Object.assign([], { item: () => null });
Range.prototype.getClientRects = () => noRects as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

beforeEach(() => { document.body.innerHTML = ''; });

describe('drawing', () => {
  test('header row, ghost cells for a short row, a dimmed heading for an extra cell', () => {
    mount(SHEET);
    expect(cell(0, 0).textContent).toContain('email');
    expect(cell(1, 3).textContent).toContain('extra');
    expect(cell(0, 3).classList.contains('csv-extra')).toBe(true);
    expect(cell(3, 1).classList.contains('csv-ghost')).toBe(true);
    expect(cell(2, 1).textContent).toContain('↵');
    expect(cell(2, 1).textContent).toContain('two');
    expect(cell(2, 1).textContent).not.toContain('lines');
    expect(container.querySelectorAll('th.csv-rownum')[1].textContent).toContain('2');
  });
  test('the band counts rows and columns', () => {
    mount(SHEET);
    expect(band().textContent).toContain('4 rows · 4 columns');
  });
  test('a change in the document redraws the table', () => {
    mount('a,b\n1,2\n');
    view.dispatch({ changes: { from: 0, to: 1, insert: 'Z' } });
    expect(cell(0, 0).textContent).toContain('Z');
  });
});

describe('keyboard editing', () => {
  test('Enter edits, Enter commits and moves down; one undo step reverts it', () => {
    mount('a,b\n1,2\n3,4\n');
    click(cell(1, 0));
    key(grid(), 'Enter');
    typeThen('9', 'Enter');
    expect(view.state.doc.toString()).toBe('a,b\n9,2\n3,4\n');
    expect(cell(2, 0).classList.contains('csv-selected')).toBe(true);
    undo(view);
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n3,4\n');
    redo(view);
    expect(view.state.doc.toString()).toBe('a,b\n9,2\n3,4\n');
  });
  test('two quick edits of one cell are two undo steps', () => {
    mount('a,b\n1,2\n3,4\n');
    click(cell(1, 0));
    key(grid(), 'Enter');
    typeThen('8', 'Enter');
    click(cell(1, 0));
    key(grid(), 'Enter');
    typeThen('85', 'Enter');
    expect(view.state.doc.toString()).toBe('a,b\n85,2\n3,4\n');
    undo(view);
    expect(view.state.doc.toString()).toBe('a,b\n8,2\n3,4\n');
  });
  test('typing on a selected cell starts an edit with that character', () => {
    mount('a,b\n1,2\n');
    click(cell(1, 1));
    key(grid(), 'x');
    expect(input().value).toBe('x');
  });
  test('Tab commits and moves right; Esc cancels', () => {
    mount('a,b\n1,2\n');
    click(cell(1, 0));
    key(grid(), 'Enter');
    typeThen('7', 'Tab');
    expect(view.state.doc.toString()).toBe('a,b\n7,2\n');
    expect(cell(1, 1).classList.contains('csv-selected')).toBe(true);
    key(grid(), 'Enter');
    typeThen('nope', 'Escape');
    expect(view.state.doc.toString()).toBe('a,b\n7,2\n');
    expect(container.querySelector('.csv-input')).toBeNull();
  });
  test('Backspace clears the selected cell', () => {
    mount('a,b\n1,2\n');
    click(cell(1, 1));
    key(grid(), 'Backspace');
    expect(view.state.doc.toString()).toBe('a,b\n1,\n');
  });
  test('arrows move the selection', () => {
    mount('a,b\n1,2\n');
    click(cell(0, 0));
    key(grid(), 'ArrowRight');
    key(grid(), 'ArrowDown');
    expect(cell(1, 1).classList.contains('csv-selected')).toBe(true);
  });
  test('Enter on the last row commits and adds a row, in one undo step', () => {
    mount('a,b\n1,2\n');
    click(cell(1, 0));
    key(grid(), 'Enter');
    typeThen('5', 'Enter');
    expect(view.state.doc.toString()).toBe('a,b\n5,2\n,\n');
    expect(cell(2, 0).classList.contains('csv-selected')).toBe(true);
    undo(view);
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n');
  });
  test('a one-cell edit on the spreadsheet export changes only that cell', () => {
    mount(SHEET);
    click(cell(1, 1));
    key(grid(), 'Enter');
    typeThen('Ada; L', 'Enter');
    expect(view.state.doc.toString()).toBe(SHEET.replace('"Lovelace; Ada"', '"Ada; L"'));
  });
  test('a multi-line cell is edited in a textarea', () => {
    mount('a,b\n"p\nq",2\n');
    click(cell(1, 0));
    key(grid(), 'Enter');
    expect(input().tagName).toBe('TEXTAREA');
    expect(input().value).toBe('p\nq');
  });
});

describe('one redraw and the accessible selection', () => {
  const table = () => container.querySelector<HTMLElement>('table')!;
  test('a committed edit redraws the table once', async () => {
    mount('a,b\n1,2\n3,4\n');
    click(cell(1, 0));
    key(table(), 'Enter');
    input().value = '9';
    let redraws = 0;
    const watch = new MutationObserver((records) => { redraws += records.length; });
    watch.observe(table(), { childList: true });
    key(input(), 'Enter');
    await Promise.resolve();
    watch.disconnect();
    expect(redraws).toBe(1);
  });
  test('the grid names the active cell and only that cell is selected', () => {
    mount('a,b\n1,2\n');
    expect(table().getAttribute('role')).toBe('grid');
    click(cell(1, 0));
    expect(table().getAttribute('aria-activedescendant')).toBe(cell(1, 0).id);
    key(table(), 'ArrowRight');
    expect(table().getAttribute('aria-activedescendant')).toBe(cell(1, 1).id);
    expect(cell(1, 0).hasAttribute('aria-selected')).toBe(false);
    expect(container.querySelectorAll('[aria-selected="true"]')).toHaveLength(1);
  });
});

describe('a long table draws only the rows in view', () => {
  const big = (n: number) => `a,b\n${Array.from({ length: n }, (_, i) => `r${i},x`).join('\n')}\n`;
  const table = () => container.querySelector<HTMLElement>('table')!;
  const drawnRows = () => container.querySelectorAll('tr[role="row"]').length;
  test('the drawn rows stay few, and the grid reports the true size', () => {
    mount(big(4000));
    expect(drawnRows()).toBeLessThan(200);
    expect(table().getAttribute('aria-rowcount')).toBe('4002');
    expect(container.querySelector('tr[aria-rowindex="1"]')).not.toBeNull();
  });
  test('arrowing past the window draws and selects the active cell', () => {
    mount(big(4000));
    click(cell(1, 0));
    for (let i = 0; i < 100; i++) key(table(), 'ArrowDown');
    expect(cell(101, 0)).not.toBeNull();
    expect(table().getAttribute('aria-activedescendant')).toBe(cell(101, 0).id);
    expect(cell(101, 0).getAttribute('aria-selected')).toBe('true');
    expect(drawnRows()).toBeLessThan(200);
  });
  test('an edit far from the first window survives a redraw and commits', () => {
    mount(big(4000));
    click(cell(1, 0));
    for (let i = 0; i < 100; i++) key(table(), 'ArrowDown');
    key(table(), 'Enter');
    input().value = 'edited';
    container.querySelector('.moss-csv-grid')!.dispatchEvent(new Event('scroll'));
    expect(input().isConnected).toBe(true);
    key(input(), 'Enter');
    expect(view.state.doc.line(102).text).toBe('edited,x');
  });
});

describe('paste', () => {
  test('a block from a spreadsheet fills from the selected cell as one change', () => {
    mount('a,b\n1,2\n');
    click(cell(1, 0));
    const paste = Object.assign(new Event('paste', { bubbles: true, cancelable: true }), {
      clipboardData: { getData: () => 'x\ty\nz\tw\n' },
    });
    grid().dispatchEvent(paste);
    expect(view.state.doc.toString()).toBe('a,b\nx,y\nz,w\n');
    undo(view);
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n');
  });
});

describe('row and column actions', () => {
  test('the add buttons append a row and a column', () => {
    mount('a,b\n1,2\n');
    click(container.querySelector<HTMLElement>('[data-action="add-row"]')!);
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n,\n');
    click(container.querySelector<HTMLElement>('[data-action="add-column"]')!);
    expect(view.state.doc.toString()).toBe('a,b,\n1,2,\n,,\n');
  });
});

describe('menus', () => {
  const choose = (id: string) => document.querySelector<HTMLElement>(`[data-action="${id}"]`)!.click();
  test('the row menu inserts below and deletes, each one undo step', () => {
    mount('a,b\n1,2\n3,4\n');
    click(container.querySelector<HTMLElement>('th[data-r="1"] [data-menu="row"]')!);
    choose('row-below');
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n,\n3,4\n');
    click(container.querySelector<HTMLElement>('th[data-r="1"] [data-menu="row"]')!);
    choose('row-delete');
    expect(view.state.doc.toString()).toBe('a,b\n,\n3,4\n');
    undo(view);
    expect(view.state.doc.toString()).toBe('a,b\n1,2\n,\n3,4\n');
  });
  test('the column menu inserts to the right and deletes', () => {
    mount('a,b\n1,2\n');
    click(container.querySelector<HTMLElement>('td[data-c="0"] [data-menu="column"]')!);
    choose('column-below');
    expect(view.state.doc.toString()).toBe('a,,b\n1,,2\n');
    click(container.querySelector<HTMLElement>('td[data-c="0"] [data-menu="column"]')!);
    choose('column-delete');
    expect(view.state.doc.toString()).toBe(',b\n,2\n');
  });
});

describe('the view switch', () => {
  test('Table is the default and Text hides the table', () => {
    mount('a,b\n');
    expect(csv.mode()).toBe('table');
    expect(container.querySelector<HTMLElement>('.moss-csv-grid')!.hidden).toBe(false);
    container.querySelector<HTMLElement>('[data-mode="text"]')!.click();
    expect(csv.mode()).toBe('text');
    expect(container.querySelector<HTMLElement>('.moss-csv-grid')!.hidden).toBe(true);
    expect(view.dom.style.display).toBe('');
  });
  test('the choice is kept for the file for the session', () => {
    mount('a\n', 'kept.csv');
    csv.setMode('text');
    csv.destroy(); view.destroy();
    mount('a\n', 'kept.csv');
    expect(csv.mode()).toBe('text');
  });
  test('⌘F in the table switches to Text', () => {
    mount('a\n', 'find.csv');
    click(cell(0, 0));
    key(grid(), 'f', { metaKey: true });
    expect(csv.mode()).toBe('text');
  });
  test('a quote that never closes gives way to Text and names its line', () => {
    mount('a,b\n"open,c\n', 'quote.csv');
    expect(csv.mode()).toBe('text');
    expect(band().textContent).toContain('A quote on line 2 never closes');
    expect(container.querySelector<HTMLButtonElement>('[data-mode="table"]')!.disabled).toBe(true);
    // fixing the quote brings the table back
    view.dispatch({ changes: { from: view.state.doc.length, insert: '"\n' } });
    expect(csv.mode()).toBe('table');
  });
  test('a file over 5,000 rows is shown as text with the switch dimmed', () => {
    mount('a\n' + '1\n'.repeat(5001), 'big.csv');
    expect(csv.mode()).toBe('text');
    expect(band().textContent).toContain('Too large for the table');
    expect(band().querySelector('.moss-csv-switch-dim')).not.toBeNull();
  });
});

describe('the seam for a layer on top', () => {
  test('marks show in the table and in the text, and a summary replaces the count', () => {
    mount('email\nada@example.org\nbroken\n', 'marks.csv');
    csv.setMarks([{ row: 3, level: 'warn', message: 'Not an address' }]);
    expect(container.querySelectorAll('tr')[2].classList.contains('csv-mark-warn')).toBe(true);
    expect(container.querySelectorAll('tr')[2].querySelector('.csv-why')?.textContent).toBe('Not an address');
    const lines = view.dom.querySelectorAll('.cm-line');
    expect(lines[2].classList.contains('cm-csv-mark-warn')).toBe(true);
    expect(lines[0].classList.contains('cm-csv-header')).toBe(true);
    csv.setSummary('2 people');
    expect(band().textContent).toContain('2 people');
    csv.setSummary(null);
    expect(band().textContent).toContain('3 rows · 1 columns');
  });
});

describe('opening', () => {
  test('a .csv is its own editor file type', () => {
    expect(detectFileType('lists/people.CSV')).toBe('csv');
  });
  test('a CSV that is not UTF-8 says what to do; other failures keep the generic message', () => {
    const error = "Failed to read file '/x/people.csv': stream did not contain valid UTF-8";
    expect(csvOpenFailure('people.csv', error)).toBe('This file is not UTF-8. Save it from your spreadsheet as "CSV UTF-8".');
    expect(csvOpenFailure('notes.txt', error)).toBeNull();
    expect(csvOpenFailure('people.csv', 'permission denied')).toBeNull();
  });
});
