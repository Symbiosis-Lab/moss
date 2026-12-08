/**
 * A second start with no arguments is what the dock, a launcher icon or the
 * Start menu runs while moss is already running.
 */
import { Then, When } from '@wdio/cucumber-framework';
import { spawnSync } from 'node:child_process';
import { invokeInPage as invoke } from '../helpers/page-invoke';
import { APP_BINARY, MAIN_WINDOW_URL, previewIsOpen, toWebview } from '../helpers/preview-switch';

const PREVIEW = (url: string) => url === MAIN_WINDOW_URL;
const LAUNCHER = (url: string) => url.includes('launcher/launcher.html');

const pageState = () => browser.execute(() => ({ visibility: document.visibilityState, focused: document.hasFocus() }));

When('the window is minimized', async function () {
  await toWebview(PREVIEW);
  await browser.minimizeWindow();
  await browser.waitUntil(async () => (await pageState()).visibility === 'hidden', {
    timeout: 10000,
    timeoutMsg: 'the window manager did not minimize the window',
  });
});

When('moss is started again with nothing to open', async function () {
  const result = spawnSync(APP_BINARY, [], { timeout: 30000, stdio: 'ignore' });
  if (result.error) throw new Error(`Could not start moss again: ${result.error.message}`);
});

async function shownAndFocused(): Promise<void> {
  await browser.waitUntil(
    async () => {
      const { visibility, focused } = await pageState();
      return visibility === 'visible' && focused;
    },
    { timeout: 15000, timeoutMsg: 'the window was not shown and focused' },
  );
}

Then('the window is shown and focused', async function () {
  await toWebview(PREVIEW);
  await shownAndFocused();
});

When('the site is closed and the launcher is minimized', async function () {
  await toWebview(PREVIEW);
  await invoke('show_launcher');
  // Closed from the launcher: the preview's own webview goes with the site.
  await toWebview(LAUNCHER);
  await invoke('plugin:window|close', { label: 'main' });
  // Until the preview is unmounted a second start takes the open-site path.
  await browser.waitUntil(
    async () => !(await previewIsOpen()),
    { timeout: 20000, timeoutMsg: 'the site stayed open after its window closed' },
  );
  await toWebview(LAUNCHER);
  await browser.minimizeWindow();
  await browser.waitUntil(async () => (await pageState()).visibility === 'hidden', {
    timeout: 10000,
    timeoutMsg: 'the window manager did not minimize the launcher',
  });
});

Then('the launcher is shown and focused', async function () {
  await toWebview(LAUNCHER);
  await shownAndFocused();
});
