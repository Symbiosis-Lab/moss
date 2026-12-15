import { describe, test, expect, vi } from 'vitest';
import { attachListOf } from '../attach';

const view = { state: { doc: { toString: () => 'email\n' } }, dispatch: vi.fn() };
const csv = { setMarks: vi.fn(), setSummary: vi.fn(), setPasteRows: vi.fn(), setPlaceholder: vi.fn() };
const base = () => ({
  editor: { csv, getView: () => view } as never,
  projectRoot: '/site',
  engine: { checkList: vi.fn(async () => ({ status: 'ok' as const, data: { header: 'row', emailColumn: 0, people: 0, rows: [], unusable: null } as never })), readLists: vi.fn(async () => ({ status: 'ok' as const, data: { lists: [], refused: [] } })) },
  openPage: () => {},
});

describe('attachListOf', () => {
  test('a file in the lists folder is read, whether the path is absolute or relative', async () => {
    for (const filePath of ['/site/.moss/lists/x.csv', '.moss/lists/x.csv']) {
      const o = base();
      attachListOf({ ...o, filePath });
      await new Promise((r) => setTimeout(r, 0));
      expect(o.engine.checkList).toHaveBeenCalledWith('email\n');
    }
  });
  test('any other csv keeps the generic band', async () => {
    const o = base();
    attachListOf({ ...o, filePath: '/site/data/books.csv' });
    await new Promise((r) => setTimeout(r, 0));
    expect(o.engine.checkList).not.toHaveBeenCalled();
  });
});
