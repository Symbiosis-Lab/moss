// csv-first-row.test.ts — a table with only its header: an empty first row to fill, and pastes that stand for several rows.

import { describe, test, expect, beforeEach } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import { csvEditingExtension } from '../cm-csv';
import { mountCsvEditor, type CsvEditor } from '../csv-view';
import { pastedAddresses } from '../lists/paste-addresses';

const noRects = Object.assign([], { item: () => null });
Range.prototype.getClientRects = () => noRects as unknown as DOMRectList;

let container: HTMLElement;
let view: EditorView;
let csv: CsvEditor;

function mount(doc: string): void {
  document.body.replaceChildren();
  container = document.body.appendChild(document.createElement('div'));
  view = new EditorView({ state: EditorState.create({ doc, extensions: [history(), csvEditingExtension()] }), parent: container });
  csv = mountCsvEditor({ view, container, path: () => 'first-row.csv' });
  csv.setPasteRows(pastedAddresses);
}

const text = () => view.state.doc.toString();
const cell = (r: number, c = 0) => container.querySelector<HTMLElement>(`td[data-r="${r}"][data-c="${c}"]`);
const input = () => container.querySelector<HTMLInputElement>('.csv-input')!;
const key = (target: HTMLElement, k: string) => target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
const table = () => container.querySelector<HTMLElement>('table')!;
function paste(value: string, target: HTMLElement = table()): Event {
  const e = new Event('paste', { bubbles: true, cancelable: true });
  Object.assign(e, { clipboardData: { getData: () => value } });
  target.dispatchEvent(e);
  return e;
}

const FIVE = 'ada@example.org, ben@example.org; carla@exmaple, dev@example.org, ada@example.org';
const FIVE_ROWS = 'email\nada@example.org\nben@example.org\ncarla@exmaple\ndev@example.org\nada@example.org\n';

describe('a new list', () => {
  beforeEach(() => mount('email\n'));

  test('opens on an empty first row and leaves the file alone', () => {
    csv.setPlaceholder('name@example.org');
    expect(cell(1)?.textContent).toBe('name@example.org');
    expect(cell(1)?.getAttribute('aria-selected')).toBe('true');
    expect(text()).toBe('email\n');
  });

  test('the example stays in the cell once it is open, and in no other', () => {
    csv.setPlaceholder('name@example.org');
    key(table(), 'Enter');
    expect(input().placeholder).toBe('name@example.org');
    input().value = 'ada@example.org';
    key(input(), 'Enter');
    key(table(), 'Enter');
    expect(input().placeholder).toBe('');
  });

  test('typing and Enter fills the row and moves to the next', () => {
    key(table(), 'a');
    input().value = 'ada@example.org';
    key(input(), 'Enter');
    expect(text()).toBe('email\nada@example.org\n\n');
    expect(cell(2)?.getAttribute('aria-selected')).toBe('true');
  });

  test('Enter on the empty row writes nothing', () => {
    key(table(), 'Enter');
    key(input(), 'Enter');
    expect(text()).toBe('email\n');
  });

  test('a pasted column keeps the heading', () => {
    paste('ada@example.org\nben@example.org');
    expect(text()).toBe('email\nada@example.org\nben@example.org\n');
  });

  test('five addresses on one line become five rows, in one undo step', () => {
    paste(FIVE);
    expect(text()).toBe(FIVE_ROWS);
    undo(view);
    expect(text()).toBe('email\n');
  });

  test('a paste of several rows into the open empty cell becomes rows', () => {
    key(table(), 'Enter');
    expect(paste(FIVE, input()).defaultPrevented).toBe(true);
    expect(text()).toBe(FIVE_ROWS);
  });

  test('a paste into a cell that holds text stays in the cell', () => {
    key(table(), 'a');
    expect(paste(FIVE, input()).defaultPrevented).toBe(false);
  });
});

test('pasting several addresses never replaces the ones already there', () => {
  mount('email\nmira@example.org\nvale@example.org\n\n');
  paste('ada@example.org, ben@example.org');
  expect(text()).toBe('email\nmira@example.org\nvale@example.org\nada@example.org\nben@example.org\n');
});

test('a marked row says why, in the row and in the text', () => {
  mount('email\ncarla@exmaple\n');
  csv.setMarks([{ row: 2, level: 'warn', message: 'Not an email address' }]);
  expect(cell(1)!.parentElement!.querySelector('.csv-why')?.textContent).toBe('Not an email address');
  csv.setMode('text');
  expect(container.querySelector('.cm-csv-mark-warn')?.getAttribute('data-why')).toBe('Not an email address');
});

describe('pastedAddresses', () => {
  test.each([
    ['names with addresses', 'Ada <ada@example.org>, Ben <ben@example.org>', ['ada@example.org', 'ben@example.org']],
    ['a comma in a quoted name', '"Vale, Mira" <mira@example.org>, ben@example.org', ['mira@example.org', 'ben@example.org']],
    ['a comma in a bare name', 'Vale, Mira <mira@example.org>; Lo, Ben <ben@example.org>', ['mira@example.org', 'ben@example.org']],
    ['Chinese punctuation', 'ada@example.org，ben@example.org；dev@example.org、eve@example.org', ['ada@example.org', 'ben@example.org', 'dev@example.org', 'eve@example.org']],
    ['a wrapped line', 'ada@example.org,\nben@example.org,\n', ['ada@example.org', 'ben@example.org']],
    ['a part with no @ keeps a row', 'ada@example.org, ben', ['ada@example.org', 'ben']],
    ['spaces between', 'ada@example.org ben@example.org', ['ada@example.org', 'ben@example.org']],
    ['one address', ' ada@example.org\n', ['ada@example.org']],
    ['cells from a spreadsheet', 'Ada\tada@example.org', null],
    ['no address', 'Hello, world', null],
    ['rows of a CSV', 'name,email\nAda,ada@example.org', null],
  ])('%s', (_, given, want) => expect(pastedAddresses(given)).toEqual(want));
});
