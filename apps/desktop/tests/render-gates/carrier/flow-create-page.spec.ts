/** FALSIFIER — a page created from the file tree lands on disk, over the browser carrier. */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

let server: Server;
test.beforeAll(async () => { server = await startFlowServer({ 'index.md': md('Home') }); });
test.afterAll(() => stopFlowServer(server));

test('create_files and create_folder through the shipping engine client write the vault', async ({ page }) => {
  await openFlowPage(page, server);
  const made = await page.evaluate(async (dir) => {
    const { engine } = (window as any).__moss;
    const folder = await engine.createFolder(dir, 'notes');
    const files = await engine.createFiles([{ dir: dir + '/notes', name: 'fresh', frontmatter: { title: 'Fresh' } }]);
    return { folder, files };
  }, server.vault);
  expect(made.folder.status, JSON.stringify(made.folder)).toBe('ok');
  expect(made.files.status, JSON.stringify(made.files)).toBe('ok');
  const onDisk = join(server.vault, 'notes', 'fresh.md');
  expect(fs.existsSync(onDisk)).toBe(true);
  expect(fs.readFileSync(onDisk, 'utf8')).toContain('title: Fresh');
});
