// list-file.test.ts — what a file in the lists folder adds to the CSV view: marks, the people
// count, the pages it is for, and the headerless "Add header" action.

import { describe, test, expect, beforeEach, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history } from '@codemirror/commands';
import { csvEditingExtension, csvMarksField } from '../../cm-csv';
import { mountCsvEditor, type CsvEditor } from '../../csv-view';
import type { Report } from '../../../../engine.generated';
import { listKeyOfPath, listNameOfPath } from '../list-path';
import { attachListFile, type ListFileApi } from '../list-file';

describe('which file is a list', () => {
  test('only .moss/lists/<name>.csv', () => {
    expect(listNameOfPath('.moss/lists/申请人.csv')).toBe('申请人');
    expect(listNameOfPath('.moss/lists/a b.CSV')).toBe('a b');
    expect(listNameOfPath('data/books.csv')).toBeNull();
    expect(listNameOfPath('.moss/lists/sub/x.csv')).toBeNull();
    expect(listNameOfPath('.moss/other/x.csv')).toBeNull();
  });
  test('a key folds case and composition', () => {
    expect(listKeyOfPath('.moss/lists/Applicants.csv')).toBe('applicants');
    expect(listKeyOfPath('.moss/lists/é.csv')).toBe('é');
  });
});

let container: HTMLElement;
let view: EditorView;
let csv: CsvEditor;

function mount(doc: string): void {
  container = document.createElement('div');
  document.body.appendChild(container);
  view = new EditorView({ state: EditorState.create({ doc, extensions: [history(), csvEditingExtension()] }), parent: container });
  csv = mountCsvEditor({ view, container, path: () => '.moss/lists/x.csv' });
}
const summary = () => container.querySelector<HTMLElement>('.moss-csv-summary')!;
const marks = () => view.state.field(csvMarksField);

const noRects = Object.assign([], { item: () => null });
Range.prototype.getClientRects = () => noRects as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const report = (over: Partial<Report> = {}): Report => ({ header: 'row', emailColumn: 0, people: 2, rows: [], unusable: null, ...over });
const flush = () => new Promise((r) => setTimeout(r, 0));

function attach(r: Report, pages: string[] = [], opened: string[] = []) {
  const api: ListFileApi = { check: vi.fn(async () => r), pagesOf: vi.fn(async () => pages), openPage: (p) => opened.push(p) };
  return { api, file: attachListFile({ csv, text: () => view.state.doc.toString(), insertAt: (at, text) => view.dispatch({ changes: { from: at, insert: text } }), api, key: 'x', debounceMs: 0 }) };
}

beforeEach(() => { document.body.innerHTML = ''; });

describe('a list in the band and the table', () => {
  test('the people count replaces the rows-and-columns line', async () => {
    mount('email\na@example.org\nb@example.org\n');
    attach(report({ people: 2 }));
    await flush();
    expect(summary().textContent).toContain('2 people');
    expect(summary().textContent).not.toContain('columns');
  });

  test('one person reads in the singular', async () => {
    mount('email\na@example.org\n');
    attach(report({ people: 1 }));
    await flush();
    expect(summary().textContent).toContain('1 person');
    expect(summary().textContent).not.toContain('1 people');
  });

  test('a row that is not an address is marked amber with its reason, a repeat is dimmed, and the band counts the skipped', async () => {
    mount('email\na@example.org\nnope\na@example.org\n');
    attach(report({ people: 1, rows: [{ row: 3, reason: 'not-address', repeatOf: null }, { row: 4, reason: 'repeat', repeatOf: 2 }] }));
    await flush();
    expect(marks()).toEqual([
      { row: 3, level: 'warn', message: 'Not an email address' },
      { row: 4, level: 'dim', message: 'Same as row 2' },
    ]);
    expect(summary().textContent).toContain('1 row skipped');
  });

  test('the pages the list is for are links that open them', async () => {
    mount('email\n');
    const opened: string[] = [];
    attach(report({ people: 0 }), ['apply.md', 'apply/thanks.md'], opened);
    await flush();
    const links = [...summary().querySelectorAll<HTMLElement>('a, button')].filter((l) => l.dataset.page);
    expect(links.map((l) => l.textContent)).toEqual(['apply', 'apply/thanks']);
    links[1].click();
    expect(opened).toEqual(['apply/thanks.md']);
  });

  test('a list with no pages has no second half', async () => {
    mount('email\n');
    attach(report({ people: 0 }), []);
    await flush();
    expect(summary().textContent).toBe('0 people');
  });

  test('no header row: the band says so and Add header inserts email as row 1 in one step', async () => {
    mount('a@example.org\nb@example.org\n');
    attach(report({ header: 'absent', emailColumn: 0, people: 2 }));
    await flush();
    expect(summary().textContent).toContain('No header row');
    summary().querySelector<HTMLButtonElement>('button[data-action="add-header"]')!.click();
    expect(view.state.doc.toString()).toBe('email\na@example.org\nb@example.org\n');
  });

  test('a list over its caps turns the band red with the reason', async () => {
    mount('email\n');
    attach(report({ unusable: 'too-many-rows' }));
    await flush();
    expect(summary().textContent).toContain('A list holds 5,000 people at most');
    expect(summary().querySelector('.moss-list-unusable')).not.toBeNull();
  });

  test('no email column says so', async () => {
    mount('name,mail\nAda,a@example.org\n');
    attach(report({ header: 'missing', emailColumn: null, people: 0, unusable: 'no-email-column' }));
    await flush();
    expect(summary().textContent).toContain('No column named email');
  });

  test('a check that fails leaves the generic band', async () => {
    mount('email\n');
    const api: ListFileApi = { check: async () => null, pagesOf: async () => [], openPage: () => {} };
    attachListFile({ csv, text: () => view.state.doc.toString(), insertAt: (at, text) => view.dispatch({ changes: { from: at, insert: text } }), api, key: 'x', debounceMs: 0 });
    await flush();
    expect(summary().textContent).toContain('columns');
  });

  test('an edit checks again; only the latest answer is drawn', async () => {
    mount('email\n');
    const answers = [report({ people: 5 }), report({ people: 6 })];
    const api: ListFileApi = { check: vi.fn(async () => answers.shift()!), pagesOf: async () => [], openPage: () => {} };
    const file = attachListFile({ csv, text: () => view.state.doc.toString(), insertAt: (at, text) => view.dispatch({ changes: { from: at, insert: text } }), api, key: 'x', debounceMs: 0 });
    await flush();
    file.changed();
    await flush();
    expect(summary().textContent).toContain('6 people');
    expect(api.check).toHaveBeenCalledTimes(2);
  });
});
