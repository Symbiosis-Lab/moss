/**
 * A loopback page stands in for a platform's sign-in: its button opens a pop-up with
 * window.open, and the pop-up posts its answer to window.opener, as Google's and
 * Apple's federated sign-in do.
 */
import { Given, When, Then, After } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as http from 'http';
import type { AddressInfo } from 'net';

const SIGN_IN = `<!doctype html><title>sign-in</title>
<button id="federated">Continue with Provider</button>
<script>
  document.getElementById('federated').onclick = () => {
    window.__popup = window.open('/provider', 'provider', 'width=480,height=640');
    document.body.dataset.opened = String(window.__popup !== null);
  };
  addEventListener('message', (e) => { document.body.dataset.answer = e.data; });
</script>`;
const PROVIDER = `<!doctype html><title>provider</title>
<script>
  window.opener.postMessage('signed-in', '*');
  setInterval(() => fetch('/alive'), 200);
</script>`;

let server: http.Server | undefined;
let origin = '';
let main = '';
let panel = '';
let lastBeacon = 0;

async function invoke(cmd: string, args: Record<string, unknown>): Promise<void> {
  await browser.execute(async (c: string, a: Record<string, unknown>) => {
    await (window as any).__TAURI_INTERNALS__.invoke(c, a);
  }, cmd, args);
}

async function until<T>(what: string, probe: () => Promise<T | undefined>, timeout = 20_000): Promise<T> {
  let found: T | undefined;
  await browser.waitUntil(async () => (found = await probe().catch(() => undefined)) !== undefined, {
    timeout, interval: 250, timeoutMsg: `timed out waiting for ${what}`,
  });
  return found!;
}

Given('the browser panel shows a sign-in page that opens a pop-up', async () => {
  server = http.createServer((req, res) => {
    if (req.url === '/alive') lastBeacon = Date.now();
    res.setHeader('content-type', 'text/html');
    res.end(req.url === '/provider' ? PROVIDER : SIGN_IN);
  });
  await new Promise<void>((resolve) => server!.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  main = await browser.getWindowHandle();
  await invoke('open_action_panel', { url: `${origin}/sign-in`, belowTitlebar: true });
  panel = await until('the sign-in page in the panel', async () => {
    for (const handle of await browser.getWindowHandles()) {
      await browser.switchToWindow(handle);
      if ((await browser.getUrl()).startsWith(`${origin}/sign-in`)) return handle;
    }
    await browser.switchToWindow(main);
    return undefined;
  });
});

When("the person presses the page's pop-up sign-in button", async () => {
  await browser.switchToWindow(panel);
  await $('#federated').click();
});

Then("the page in the panel receives the pop-up's answer", async () => {
  await browser.switchToWindow(panel);
  const opened = await until('the click to run', async () =>
    (await browser.execute(() => document.body.dataset.opened)) ?? undefined);
  expect(opened).toBe('true');
  const answer = await until("the pop-up's answer", async () =>
    (await browser.execute(() => document.body.dataset.answer)) ?? undefined);
  expect(answer).toBe('signed-in');
});

Then('closing the panel closes the pop-up', async () => {
  await until('the pop-up to be running', async () => (Date.now() - lastBeacon < 1000 ? true : undefined));
  await browser.switchToWindow(main);
  await invoke('close_action_panel', {});
  await until('the pop-up to stop', async () => (Date.now() - lastBeacon > 1500 ? true : undefined));
});

After({ tags: '@sign-in-popup' }, async () => {
  await new Promise<void>((resolve) => (server ? server.close(() => resolve()) : resolve()));
  server = undefined;
});
