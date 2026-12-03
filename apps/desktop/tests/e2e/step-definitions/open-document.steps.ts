/**
 * A second invocation with a bare file path is what a file association runs;
 * the single-instance plugin forwards its argv to the live app.
 */
import { After, Then, When } from '@wdio/cucumber-framework';
import { spawnSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { APP_BINARY, MAIN_WINDOW_URL, previewIsOpen } from '../helpers/preview-switch';
import { TEST_SITE } from './common.steps.js';

let notePath = '';
let tempDir = '';

function forward(file: string): void {
  const result = spawnSync(APP_BINARY, [file], { timeout: 30000, stdio: 'ignore' });
  if (result.error) throw new Error(`Could not forward ${file}: ${result.error.message}`);
}

When('a page of the open site is opened from the file manager', async function () {
  notePath = path.join(TEST_SITE, 'about.md');
  forward(notePath);
});

When('a Markdown file outside the site is opened from the file manager', async function () {
  tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'moss-e2e-note-'));
  notePath = path.join(tempDir, 'note.md');
  fs.writeFileSync(notePath, '# A note\n\nOpened from the file manager.\n');
  forward(notePath);
});

When('the site is opened from the file manager', async function () {
  forward(TEST_SITE);
  await browser.waitUntil(previewIsOpen, { timeout: 30000, timeoutMsg: 'the site did not open' });
});

/** Every webview except the preview: the editor panel and any other child. */
async function eachEditor<T>(probe: (url: string) => Promise<T>): Promise<T[]> {
  const out: T[] = [];
  for (const handle of await browser.getWindowHandles()) {
    await browser.switchToWindow(handle);
    const url = await browser.getUrl();
    if (url !== MAIN_WINDOW_URL) out.push(await probe(url));
  }
  return out;
}

// The lone file's editor was rooted at that file's folder; one kept beside
// the site shows both folders in its path bar.
Then('no editor still holds that file', async function () {
  const wanted = encodeURIComponent(notePath);
  await browser.waitUntil(async () => !(await eachEditor(async (url) => url.includes(wanted))).includes(true), {
    timeout: 15000,
    timeoutMsg: `an editor rooted at ${path.dirname(notePath)} survived into the site`,
  });
});

// A lone file's editor owns the window caption; beside a preview, which
// claims it too, its buttons sit over the editor's own bar.
Then("no editor draws the window's caption buttons", async function () {
  const owners = await eachEditor(() =>
    browser.execute(() => document.body.classList.contains('owns-caption')),
  );
  if (owners.includes(true)) throw new Error('an editor still owns the window caption beside the preview');
});

Then('the editor shows that file', async function () {
  const wanted = encodeURIComponent(notePath);
  await browser.waitUntil(
    async () => {
      for (const handle of await browser.getWindowHandles()) {
        await browser.switchToWindow(handle);
        if ((await browser.getUrl()).includes(wanted)) return true;
      }
      return false;
    },
    { timeout: 30000, timeoutMsg: `no editor opened ${notePath}` },
  );
});

Then("the site's preview is still open", async function () {
  if (!(await previewIsOpen())) throw new Error('the site closed for a page of its own');
});

Then("the site's preview is closed", async function () {
  await browser.waitUntil(async () => !(await previewIsOpen()), {
    timeout: 15000,
    timeoutMsg: 'the site stayed open beside the forwarded file',
  });
});

After({ tags: '@document' }, function () {
  if (tempDir) fs.rmSync(tempDir, { recursive: true, force: true });
  tempDir = '';
});
