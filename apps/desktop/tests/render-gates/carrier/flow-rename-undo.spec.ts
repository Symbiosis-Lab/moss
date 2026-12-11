/** FALSIFIER — renaming a page rewrites the links to it, and undo restores both, over the browser carrier. */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

let server: Server;
test.beforeAll(async () => {
  server = await startFlowServer({
    'index.md': md('Home'),
    'note.md': md('Note', 'The note.'),
    'other.md': md('Other', 'See [[note]] for details.'),
  });
});
test.afterAll(() => stopFlowServer(server));

async function renameNote(page: import('@playwright/test').Page) {
  await openFlowPage(page, server);
  const v = server.vault;
  const renamed = await page.evaluate(
    ([from, to]) => (window as any).__moss.engine.renameEntryWithRefs(from, to),
    [join(v, 'note.md'), join(v, 'renamed.md')],
  );
  expect(renamed.status, JSON.stringify(renamed)).toBe('ok');
  expect(fs.existsSync(join(v, 'renamed.md'))).toBe(true);
  expect(fs.existsSync(join(v, 'note.md'))).toBe(false);
  expect(fs.readFileSync(join(v, 'other.md'), 'utf8')).toContain('[[renamed]]');
  return renamed.data;
}

function expectRestored() {
  const v = server.vault;
  expect(fs.existsSync(join(v, 'note.md'))).toBe(true);
  expect(fs.existsSync(join(v, 'renamed.md'))).toBe(false);
  expect(fs.readFileSync(join(v, 'other.md'), 'utf8')).toContain('[[note]]');
}

test('the shipping undoRename(undo_id) restores the name and the rewritten link', async ({ page }) => {
  const summary = await renameNote(page);
  expect(summary.undo_id).toBeTruthy();
  expect(summary.edited_pages).toEqual(['other.md']);
  const undone = await page.evaluate((id) => (window as any).__moss.engine.undoRename(id), summary.undo_id);
  expect(undone.status, JSON.stringify(undone)).toBe('ok');
  expectRestored();
  // The plan is consumed: a second click on the same toast is a clean error.
  const again = await page.evaluate((id) => (window as any).__moss.engine.undoRename(id), summary.undo_id);
  expect(again.status).toBe('error');
});
