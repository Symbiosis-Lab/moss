/**
 * FALSIFIER — choosing an image in the browser uploads it into the vault.
 * Drives the browser host's SHIPPING `pickFiles` (`platform/browser-host.ts`): the hidden
 * file input raises a real filechooser, the bytes go to `/__moss/upload`, and
 * the returned path is the copy inside the vault's attachment directory.
 */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

// 1x1 transparent PNG.
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
  'base64',
);

let server: Server;
test.beforeAll(async () => {
  server = await startFlowServer({ 'index.md': md('Home'), 'posts/hello.md': md('Hello', 'Body.') });
});
test.afterAll(() => stopFlowServer(server));

test('pickFiles uploads the picked image into the requested directory', async ({ page }) => {
  await openFlowPage(page, server, 'posts/hello.md');
  const chooser = page.waitForEvent('filechooser');
  const pending = page.evaluate(() =>
    (window as any).__moss.pickFiles(
      [{ name: 'Images', extensions: ['png', 'jpg'] }],
      false,
      async () => 'posts',
    ),
  );
  (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer: PNG });
  const paths: string[] = await pending;

  const landed = join(server.vault, 'posts/photo.png');
  expect(paths).toEqual([landed]);
  expect(fs.readFileSync(landed).equals(PNG)).toBe(true);
});

test('attachmentDirFor asks the carrier for the page attachment folder', async ({ page }) => {
  await openFlowPage(page, server, 'posts/hello.md');
  const r = await page.evaluate(() => (window as any).__moss.engine.resolveAttachmentDir('posts/hello.md'));
  expect(r.status, JSON.stringify(r)).toBe('ok');
  expect(typeof r.data).toBe('string');
});

test('a refused upload says so instead of looking like a cancelled pick', async ({ page }) => {
  await openFlowPage(page, server, 'posts/hello.md');
  const chooser = page.waitForEvent('filechooser');
  // A directory outside the vault: the route refuses the whole request.
  const pending = page.evaluate(() =>
    (window as any).__moss.pickFiles([{ name: 'Images', extensions: ['png'] }], false, async () => '../escape'),
  );
  (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer: PNG });
  expect(await pending).toEqual([]);
  await expect(page.locator('.moss-toast-message').filter({ hasText: 'Could not upload' })).toBeVisible();
  expect(fs.existsSync(join(server.vault, '../escape'))).toBe(false);
});
