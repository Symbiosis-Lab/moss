/**
 * Publishing from the app, through a deploy plugin the folder carries.
 *
 * The site is a scratch copy of `tests/fixtures/deploy-hook-site`. Its plugin
 * publishes nowhere: it writes the home page it was handed into its own
 * storage (`published-index.html`), which is the destination these steps
 * read. What the app did in between is read from its log, from the point the
 * scenario started.
 */
import { After, Given, Then, When } from '@wdio/cucumber-framework';
import { createHash } from 'node:crypto';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';
import { showInPreview } from '../helpers/preview-switch';
import { switchToMainWindow } from './file-tree-sash.steps.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.resolve(__dirname, '../../fixtures/deploy-hook-site/input');
const BASIC_SITE = path.resolve(__dirname, '../../fixtures/basic-site/input');
// Under target/ like every other test artifact; wiped at the start of a run,
// never at its end, because the app still has the folder open then.
const RUNS = path.resolve(__dirname, '../../../../../target/test-tmp/publish-e2e');
// A folder of its own for each run: moss remembers a folder's trust answer and its built sites by its path.
const SITE = path.join(RUNS, String(Date.now()), 'site');
const PUBLISHED = path.join(SITE, '.moss', 'plugins', 'test-deploy-plugin', 'published-index.html');
const LOG = path.join(process.env.XDG_DATA_HOME ?? path.join(os.homedir(), '.local', 'share'), 'host.moss.publisher', 'logs', 'moss.log');

/** Where moss keeps this folder's built sites: its cache directory, named by a hash of the folder's real path. */
function generations(): string {
  const caches = process.env.XDG_CACHE_HOME ?? path.join(os.homedir(), '.cache');
  const name = createHash('sha256').update(fs.realpathSync(SITE)).digest('hex');
  return path.join(caches, 'host.moss.publisher', 'folders', name, 'build', 'generations');
}

const SEALED = 'seal+persist: generation';
const NOT_WRITTEN = 'materialize failed';
const REBUILT_FOR_FAILURE = 'deploy: the last build failed; building again';

let logStart = 0;
/** Bytes of the log read when the failed build was seen. */
let failedAt = 0;

/** The app's log from `from` bytes on. */
function logSince(from: number): string {
  const all = fs.readFileSync(LOG);
  return all.subarray(Math.min(from, all.length)).toString('utf8');
}

const homePage = (words: string) => `---\ntitle: Publish E2E Site\n---\n\n# Publish E2E Site\n\n${words}\n`;

function allowWrites(): void {
  if (fs.existsSync(SITE) && fs.existsSync(generations())) fs.chmodSync(generations(), 0o755);
}

After(() => allowWrites());

Given('the deploy fixture site is open in the preview', async () => {
  if (fs.existsSync(SITE)) {
    // A retry finds the app still showing the last attempt's folder.
    allowWrites();
    await showInPreview(BASIC_SITE, 'Basic Site Homepage');
  }
  fs.rmSync(RUNS, { recursive: true, force: true });
  fs.cpSync(FIXTURE, SITE, { recursive: true });
  fs.writeFileSync(path.join(SITE, 'index.md'), homePage('First words'));
  logStart = fs.existsSync(LOG) ? fs.statSync(LOG).size : 0;
  await showInPreview(SITE, 'First words');
});

/** The app's own record of the open folder's answer. */
async function folderTrust(): Promise<{ answer: boolean | null; plugins: { waiting: boolean }[] }> {
  return browser.executeAsync((done: (t: any) => void) => {
    (window as any).__TAURI__.core.invoke('get_folder_trust').then(done, (e: unknown) => done({ answer: null, plugins: [], error: String(e) }));
  });
}

// The app asks once per folder, so a retry of the scenario may find the answer already given.
Given('the plugins the folder carries are allowed', async () => {
  await switchToMainWindow();
  const trust = await browser.$('.moss-modal--confirm.visible [data-action="confirm"]');
  await browser.waitUntil(async () => (await trust.isExisting()) || (await folderTrust()).answer === true, {
    timeout: 30000,
    timeoutMsg: 'the app did not ask whether to trust the folder',
  });
  if (await trust.isExisting()) {
    const asked = await browser.$('.moss-modal--confirm.visible .moss-modal-title').getText();
    console.log(`[publish] the app asked: ${asked}`);
    if (!asked.includes(path.basename(SITE))) throw new Error(`the open question is not about the folder: ${asked}`);
    await trust.click();
  }
  // The answer is recorded before the plugins start; the "Plugins off" chip stays up until they have.
  await browser.waitUntil(async () => {
    const { answer, plugins } = await folderTrust();
    if (answer !== true || plugins.length === 0 || plugins.some((p) => p.waiting)) return false;
    return browser.execute(() => document.getElementById('moss-plugins-chip')?.hidden === true);
  }, { timeout: 60000, timeoutMsg: 'the folder is not trusted, or its plugin is still off' });
});

When("I publish through the folder's deploy plugin", async () => {
  await switchToMainWindow();
  await browser.setTimeout({ script: 100000 });
  const outcome = await browser.executeAsync((done: (o: { ok: boolean; said: string }) => void) => {
    (window as any).__TAURI__.core.invoke('deploy_site').then(
      (v: unknown) => done({ ok: true, said: JSON.stringify(v) }),
      (e: unknown) => done({ ok: false, said: String(e) }),
    );
  });
  if (!outcome.ok) throw new Error(`the publish was refused: ${outcome.said}`);
  if (!outcome.said.includes('"success":true')) throw new Error(`the publish did not succeed: ${outcome.said}`);
});

Then('the published home page says {string}', (words: string) => {
  const published = fs.existsSync(PUBLISHED) ? fs.readFileSync(PUBLISHED, 'utf8') : '';
  if (!published.includes(words)) {
    throw new Error(`the deploy plugin was not handed a home page saying "${words}"; it holds: ${published.slice(0, 400) || 'nothing'}`);
  }
});

When("the folder's built sites cannot be written", () => {
  // Root writes through a read-only directory, so the build would not fail.
  if (process.getuid?.() === 0) throw new Error('this scenario cannot run as root (id -u is 0)');
  console.log(`[publish] id -u = ${process.getuid?.()}`);
  fs.chmodSync(generations(), 0o555);
});

When('I change the home page to say {string}', async (words: string) => {
  fs.writeFileSync(path.join(SITE, 'index.md'), homePage(words));
});

// The site is written some seconds after the build, once the folder is quiet.
Then('the build of that change fails to write its site', async () => {
  await browser.waitUntil(() => logSince(logStart).includes(NOT_WRITTEN), {
    timeout: 100000,
    interval: 1000,
    timeoutMsg: `premise not met: no build failed to write its site (no "${NOT_WRITTEN}" in ${LOG})`,
  });
  failedAt = fs.statSync(LOG).size;
  console.log(`[publish] premise met: ${logSince(logStart).split('\n').find((l) => l.includes(NOT_WRITTEN))}`);
});

When("the folder's built sites can be written again", () => allowWrites());

Then('no build has run since the one that failed', async () => {
  // Long enough for a retry to show if one were owed.
  await browser.pause(5000);
  const since = logSince(failedAt);
  if (since.includes(SEALED)) throw new Error(`a build ran after the failed one, before the publish:\n${since}`);
  console.log('[publish] no build between the failed one and the publish');
});

Then('the publish built the site again because the last build failed', () => {
  const since = logSince(failedAt);
  if (!since.includes(REBUILT_FOR_FAILURE) || !since.includes(SEALED)) {
    throw new Error(`the publish did not rebuild for the failed build; the log since then:\n${since}`);
  }
});
