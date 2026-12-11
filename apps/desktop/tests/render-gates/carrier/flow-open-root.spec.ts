/** FALSIFIER — opening the editor at the site root shows the real home page's source, over the browser carrier. */
import { test, expect } from '../../support/browser-test';
import { startFlowServer, stopFlowServer, md, type Server } from './flow-harness';

let server: Server;
test.beforeAll(async () => {
  server = await startFlowServer({ 'index.md': md('Home', '# Zephyr Lantern Almanac\n\nFirst paragraph.') });
});
test.afterAll(() => stopFlowServer(server));

test('the root-open path resolves the home page through resolve_page_source', async ({ page }) => {
  // No ?source=: the editor mirrors the root and must ask the carrier what the home is.
  await page.goto(`http://localhost:${server.port}/__moss/editor/?is_root=1`, { waitUntil: 'load' });
  await expect(page.locator('.cm-content')).toContainText('Zephyr Lantern Almanac', { timeout: 20_000 });
});
