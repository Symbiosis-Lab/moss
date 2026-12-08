/**
 * Folders opened the way a file manager hands one to the running app, then read back out of the preview iframe.
 */
import { Then, When } from '@wdio/cucumber-framework';
import { spawnSync } from 'node:child_process';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';
import { APP_BINARY } from '../helpers/preview-switch';

const FIXTURES = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../fixtures/open-folders');

/** Run inside the preview iframe, back to the shell afterwards. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
async function inPreviewFrame<T>(probe: (arg: any) => T, arg?: unknown): Promise<T> {
  const iframe = await browser.$('#moss-preview-iframe');
  await browser.switchToFrame(iframe);
  try {
    return (await browser.execute(probe, arg)) as T;
  } finally {
    await browser.switchToParentFrame();
  }
}

/** Point the preview iframe at a path of the site it is showing. */
async function showPath(pathname: string): Promise<void> {
  await browser.execute((p: string) => {
    const frame = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    frame.src = new URL(p, frame.src).href;
  }, pathname);
}

/** A sentence only that folder's home page has. */
const HOME_TEXT: Record<string, string> = {
  'en-phone/My site': 'Change a word',
  'zh-hans-desktop/我的网站': '改一个字',
};

When('the folder {string} is opened from the file manager', async function (folder: string) {
  const result = spawnSync(APP_BINARY, [path.join(FIXTURES, folder)], { timeout: 30000, stdio: 'ignore' });
  if (result.error) throw new Error(`Could not open ${folder}: ${result.error.message}`);
  // The site's own home page says what this folder is.
  await browser.waitUntil(
    async () => {
      try {
        return (await inPreviewFrame(() => document.body.innerText)).includes(HOME_TEXT[folder]);
      } catch {
        return false;
      }
    },
    { timeout: 60000, timeoutMsg: `the preview never showed the home page of ${folder}` },
  );
});

Then('the preview home page shows {int} pictures', async function (count: number) {
  await showPath('/');
  await browser.waitUntil(async () => (await inPreviewFrame(() => decodeURIComponent(window.location.pathname))) === '/', { timeout: 15000 });
  // Pictures below the fold load lazily; bring each into view first.
  await browser.waitUntil(
    async () =>
      inPreviewFrame((want: number) => {
        const pictures = Array.from(document.querySelectorAll<HTMLImageElement>('img[src]:not([hidden])'))
          .filter((img) => img.getAttribute('src') !== '');
        pictures.forEach((img) => img.scrollIntoView());
        return pictures.length === want && pictures.every((img) => img.complete && img.naturalWidth > 0);
      }, count),
    { timeout: 20000, timeoutMsg: `the home page did not show ${count} loaded pictures` },
  ).catch(async () => {
    const seen = await inPreviewFrame(() =>
      Array.from(document.querySelectorAll<HTMLImageElement>('img[src]')).map((i) => `${i.src} ${i.naturalWidth}`),
    );
    throw new Error(`expected ${count} loaded pictures, the preview has: ${JSON.stringify(seen)}`);
  });
});

Then('the preview shows the page {string} with the text {string}', async function (pathname: string, text: string) {
  await showPath(pathname);
  await browser.waitUntil(
    async () => {
      try {
        const [at, body] = await inPreviewFrame(() => [decodeURIComponent(window.location.pathname), document.body.innerText] as const);
        return at === pathname && body.includes(text);
      } catch {
        return false;
      }
    },
    { timeout: 20000, timeoutMsg: `${pathname} did not show "${text}"` },
  );
});
