import { describe, test, expect, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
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
  test('a check still running when the editor closes marks nothing', async () => {
    const o = base();
    const ok = await o.engine.checkList();
    let finish = (_: typeof ok) => {};
    o.engine.checkList = vi.fn(() => new Promise<typeof ok>((r) => { finish = r; }));
    const csv = { setMarks: vi.fn(), setSummary: vi.fn(), setPasteRows: vi.fn(), setPlaceholder: vi.fn() };
    const open = new EditorView({ doc: 'email\n' });
    attachListOf({ ...o, editor: { csv, getView: () => open } as never, filePath: '/site/.moss/lists/x.csv' });
    await vi.waitFor(() => expect(o.engine.checkList).toHaveBeenCalled());
    open.destroy();
    finish(ok);
    await new Promise((r) => setTimeout(r, 0));
    expect(csv.setSummary).not.toHaveBeenCalled();
  });
});
