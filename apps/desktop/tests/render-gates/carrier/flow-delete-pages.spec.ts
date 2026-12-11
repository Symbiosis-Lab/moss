/**
 * FALSIFIER — two pages delete in one action over the browser carrier. The
 * outside-the-vault half pins the engine's existing guard, not code on this branch.
 */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import { dirname, join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

let server: Server;
test.beforeAll(async () => {
  server = await startFlowServer({ 'index.md': md('Home'), 'a.md': md('A'), 'b.md': md('B') });
});
test.afterAll(() => stopFlowServer(server));

test('delete_entries removes both pages; the engine still refuses a path outside the vault', async ({ page }) => {
  await openFlowPage(page, server);
  const v = server.vault;
  const outside = join(dirname(v), `outside-${process.pid}.md`);
  fs.writeFileSync(outside, 'keep me');
  try {
    const gone = await page.evaluate(
      (paths) => (window as any).__moss.engine.deleteEntries(paths),
      [join(v, 'a.md'), join(v, 'b.md')],
    );
    expect(gone.status, JSON.stringify(gone)).toBe('ok');
    expect(fs.existsSync(join(v, 'a.md'))).toBe(false);
    expect(fs.existsSync(join(v, 'b.md'))).toBe(false);

    // Direct carrier call, not the bindings: the claim is about the server's
    // own guard, and the shipping wrapper's error handling must not hide it.
    const status = await page.evaluate(async ([path, token]) => {
      const res = await fetch('/__moss/mutate/delete_entries', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Moss-Token': token },
        body: JSON.stringify({ paths: [path] }),
      });
      return res.status;
    }, [outside, server.token]);
    expect(status).toBeGreaterThanOrEqual(400);
    expect(fs.readFileSync(outside, 'utf8')).toBe('keep me');
  } finally {
    fs.rmSync(outside, { force: true });
  }
});
