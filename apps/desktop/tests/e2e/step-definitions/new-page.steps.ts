/**
 * Step definitions for new-page.feature: the titlebar's create button and the
 * title field are driven in the editor webview, the result is read from the
 * preview's frame in the main one.
 */
import { When, Then, Before, After } from '@wdio/cucumber-framework';
import * as fs from 'fs';
import * as path from 'path';
import { TEST_SITE } from './common.steps.js';
import { switchToEditorWindow, switchToMainWindow } from './file-tree-sash.steps.js';

const openFile = () => browser.execute(() => decodeURIComponent(window.location.search));

When('I create a new page and title it {string}', async function (title: string) {
  await switchToEditorWindow();
  const create = await browser.$('#editor-create-btn');
  await create.waitForExist({ timeout: 10000 });
  await create.click();
  await browser.waitUntil(async () => (await openFile()).includes('untitled.md'), {
    timeout: 15000,
    timeoutMsg: 'the editor never opened the new page',
  });
  const heading = await browser.$('#editor-heading');
  await heading.click();
  // One key at a time, each seen in the field before the next: a key the
  // field drops fails here, not as a page with another name.
  const shown = () => browser.execute(() => (document.getElementById('editor-heading')?.textContent ?? '').replace(/\u00a0/g, ' '));
  for (let n = 1; n <= title.length; n++) {
    await browser.keys(title[n - 1]);
    await browser.waitUntil(async () => (await shown()) === title.slice(0, n), {
      timeout: 3000,
      interval: 50,
      timeoutMsg: `key ${n} of the title was not taken`,
    }).catch(async (e) => { throw new Error(`${e.message}: the field reads "${await shown()}"`); });
  }
  await browser.keys('Enter');
});

Then('the page {string} should exist with no text', async function (name: string) {
  const file = path.join(TEST_SITE, name);
  await browser.waitUntil(() => fs.existsSync(file), { timeout: 15000, timeoutMsg: `${name} was never made` });
  if (fs.readFileSync(file, 'utf8').trim() !== '') throw new Error(`${name} has text:\n${fs.readFileSync(file, 'utf8')}`);
});

Then('the preview should show {string} at {string} within {int} seconds', async function (heading: string, address: string, seconds: number) {
  await switchToMainWindow();
  let seen = '';
  const shown = async () => {
    await browser.switchToFrame(await browser.$('#moss-preview-iframe'));
    try {
      seen = await browser.execute(() => `${window.location.pathname} "${document.querySelector('h1')?.textContent ?? ''}"`);
    } finally {
      await browser.switchToParentFrame();
    }
    return seen.startsWith(`${address} `) && seen.includes(heading);
  };
  await browser.waitUntil(shown, { timeout: seconds * 1000, interval: 250, timeoutMsg: `the preview stayed on ${seen}` })
    .catch((e) => { throw new Error(`${e.message}; last seen: ${seen}`); });
});

/** The scenario's page and what an earlier run built of it: a page left in the
 * output would be served at the address this run waits for. */
function forgetThePage(): void {
  for (const f of fs.readdirSync(TEST_SITE)) {
    if (/^(untitled.*|Quiet Harbour Notes)\.md$/.test(f)) fs.rmSync(path.join(TEST_SITE, f), { force: true });
  }
  const built = (dir: string): void => {
    for (const e of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) {
      if (!e.isDirectory()) continue;
      const at = path.join(dir, e.name);
      if (e.name === 'quiet-harbour-notes' || e.name === 'untitled') fs.rmSync(at, { recursive: true, force: true });
      else built(at);
    }
  };
  built(path.join(TEST_SITE, '.moss'));
}

Before({ tags: '@new-page' }, forgetThePage);
After({ tags: '@new-page' }, forgetThePage);
