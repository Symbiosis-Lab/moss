/** FALSIFIER — moving pages into a folder rewrites the links to them, and one undo restores the batch, over the browser carrier. */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

let server: Server;
test.beforeAll(async () => {
  server = await startFlowServer({
    'index.md': md('Home'),
    'one/note.md': md('One'),
    'two/note.md': md('Two'),
    'archive/keep.md': md('Keep'),
    'other.md': md('Other', 'See [first](one/note.md) and [second](two/note.md).'),
  });
});
test.afterAll(() => stopFlowServer(server));

test('the shipping moveEntries suffixes the second of two same-named pages, follows each link, and undoes as one', async ({ page }) => {
  await openFlowPage(page, server);
  const v = server.vault;
  const moved = await page.evaluate(
    ([paths, target]) => (window as any).__moss.engine.moveEntries(paths, target),
    [[join(v, 'one/note.md'), join(v, 'two/note.md')], join(v, 'archive')] as const,
  );
  expect(moved.status, JSON.stringify(moved)).toBe('ok');
  expect(fs.readFileSync(join(v, 'archive/note-2.md'), 'utf8')).toContain('title: Two');
  expect(fs.readFileSync(join(v, 'other.md'), 'utf8')).toContain('[first](archive/note.md) and [second](archive/note-2.md)');

  const undone = await page.evaluate((id) => (window as any).__moss.engine.undoRename(id), moved.data.undo_id);
  expect(undone.status, JSON.stringify(undone)).toBe('ok');
  expect(fs.existsSync(join(v, 'one/note.md')) && fs.existsSync(join(v, 'two/note.md'))).toBe(true);
  expect(fs.readFileSync(join(v, 'other.md'), 'utf8')).toContain('[first](one/note.md) and [second](two/note.md)');
});
