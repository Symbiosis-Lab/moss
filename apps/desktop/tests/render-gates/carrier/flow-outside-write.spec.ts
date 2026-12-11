/**
 * FALSIFIER — another writer (an agent, another editor, a sync client) changes
 * the open file while the person has unsaved typing. The editor's autosave must
 * not write over that change unseen: a change to other lines merges, and on the
 * lines the person changed the person's text wins and the other writer's page
 * is kept in history first.
 *
 * The real editor shell types into CodeMirror; Node writes the file the way an
 * agent would, inside the 800 ms autosave debounce; the disk is the claim.
 */
import { test, expect, type Page } from '../../support/browser-test';
import * as fs from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

const BASE_BODY = 'First paragraph.\n\nSecond paragraph.';
const AGENT_LINE = 'Second paragraph, revised by an agent.';
const TYPED = ' Typed by the person.';

let server: Server;
test.beforeEach(async () => {
  server = await startFlowServer({ 'index.md': md('Home', BASE_BODY) });
});
test.afterEach(() => stopFlowServer(server));

/** Type at the end of the first body line, then write the agent's edit before autosave fires. */
async function typeThenAgentWrites(page: Page): Promise<string> {
  const file = join(server.vault, 'index.md');
  await openFlowPage(page, server);
  const content = page.locator('.cm-content');
  await expect(content).toContainText('Second paragraph.', { timeout: 30_000 });
  await page.locator('.cm-line', { hasText: 'First paragraph.' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(TYPED);
  fs.writeFileSync(file, md('Home', BASE_BODY.replace('Second paragraph.', AGENT_LINE)));
  return file;
}

test("an autosave never writes over the agent's edit to the open file", async ({ page }) => {
  const file = await typeThenAgentWrites(page);
  // Well past the debounce and the write: whatever the editor did, it did.
  await page.waitForTimeout(3_000);
  expect(fs.readFileSync(file, 'utf8')).toContain(AGENT_LINE);
});

test("the agent's edit merges into the open document, and the person's typing is saved on top of it", async ({ page }) => {
  const file = await typeThenAgentWrites(page);
  await expect.poll(() => fs.readFileSync(file, 'utf8'), { timeout: 15_000 }).toContain(`First paragraph.${TYPED}`);
  expect(fs.readFileSync(file, 'utf8')).toContain(AGENT_LINE);
  await expect(page.locator('.cm-content')).toContainText(AGENT_LINE);
  await expect(page.locator('.cm-content')).toContainText(TYPED.trim());
});

/** The history records kept for overlapping outside edits, as written to disk. */
function displacedRecords(vault: string): { entries: Record<string, { hash: string }> }[] {
  const dir = join(vault, '.moss', 'history', 'publishes');
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir)
    .map((f) => JSON.parse(fs.readFileSync(join(dir, f), 'utf8')))
    .filter((r) => r.trigger === 'displaced');
}

test("on the line the person is typing, the person's text is saved and the agent's page is kept in history, with Undo", async ({ page }) => {
  const file = join(server.vault, 'index.md');
  await openFlowPage(page, server);
  await expect(page.locator('.cm-content')).toContainText('Second paragraph.', { timeout: 30_000 });
  await page.locator('.cm-line', { hasText: 'First paragraph.' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(TYPED);
  const agent = md('Home', BASE_BODY.replace('First paragraph.', 'First paragraph, revised by an agent.'));
  fs.writeFileSync(file, agent);

  await expect.poll(() => fs.readFileSync(file, 'utf8'), { timeout: 15_000 }).toContain(`First paragraph.${TYPED}`);
  expect(fs.readFileSync(file, 'utf8')).not.toContain('revised by an agent');
  const kept = displacedRecords(server.vault);
  expect(kept).toHaveLength(1);
  // The kept blob is the agent's page as it was on disk when the person's save replaced it.
  const hash = kept[0].entries['index.md'].hash;
  const blob = fs.readFileSync(join(server.vault, '.moss', 'history', 'objects', hash.slice(0, 2), hash.slice(2, 4), hash));
  expect(createHash('sha256').update(blob).digest('hex')).toBe(hash);
  expect(blob.toString()).toContain('First paragraph, revised by an agent.');
  expect(blob.toString()).not.toContain(TYPED.trim());

  const notice = page.locator('.moss-toast', { hasText: 'was kept in Versions' });
  await expect(notice).toBeVisible();
  if (process.env.MOSS_SHOT_DIR) { await page.waitForTimeout(600); await page.screenshot({ path: join(process.env.MOSS_SHOT_DIR, 'overlap-notice.png') }); }
  await notice.getByRole('button', { name: /Undo/ }).click();
  await expect(page.locator('.cm-content')).toContainText('First paragraph, revised by an agent.');
  await expect(page.locator('.cm-outside-wash')).toContainText('revised by an agent');
  await expect(notice).toHaveCount(0);
  if (process.env.MOSS_SHOT_DIR) await page.screenshot({ path: join(process.env.MOSS_SHOT_DIR, 'overlap-undo.png') });
  // The page's Versions list names the kept edit in the person's words.
  await page.evaluate(() => document.dispatchEvent(new CustomEvent('editor:open-versions', { detail: { scope: 'page', path: 'index.md', isRoot: false } })));
  await expect(page.locator('.moss-versions__name', { hasText: 'Outside edit, kept when yours was saved' })).toBeVisible({ timeout: 15_000 });
  if (process.env.MOSS_SHOT_DIR) await page.screenshot({ path: join(process.env.MOSS_SHOT_DIR, 'overlap-versions.png') });
  // Undo is the person's own edit: saved like typing.
  await expect.poll(() => fs.readFileSync(file, 'utf8'), { timeout: 15_000 }).toContain('First paragraph, revised by an agent.');
});

test('an agent that writes through a temporary file and a rename still reaches the open document', async ({ page }) => {
  const file = join(server.vault, 'index.md');
  await openFlowPage(page, server);
  await expect(page.locator('.cm-content')).toContainText('Second paragraph.', { timeout: 30_000 });
  const tmp = join(server.vault, '.index.md.agent-tmp');
  fs.writeFileSync(tmp, md('Home', BASE_BODY.replace('Second paragraph.', AGENT_LINE)));
  fs.renameSync(tmp, file);
  // FSEvents can fold the rename into a root rescan notice, which notify drops;
  // the local sweep (one walk every ~20 s) then delivers it, so outlast one walk plus a build.
  await expect(page.locator('.cm-content')).toContainText(AGENT_LINE, { timeout: 40_000 });
});
