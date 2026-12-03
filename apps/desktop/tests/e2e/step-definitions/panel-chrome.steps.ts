/**
 * A loopback server stands in for a sign-in page. Its first page request hangs, so
 * the panel is still loading when the failure probe runs, as on a blocked network.
 */
import { Given, When, Then, After } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as http from 'http';
import type { AddressInfo } from 'net';

const PAGE = '<!doctype html><title>page</title><p>page</p>';

let server: http.Server | undefined;
let hung: http.ServerResponse[] = [];
let hangNext = false;
let pageRequests = 0;
let reloadedAt = 0;
let origin = '';
let main = '';

async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<void> {
  await browser.execute(async (c: string, a: Record<string, unknown>) => {
    await (window as any).__TAURI_INTERNALS__.invoke(c, a);
  }, cmd, args);
}

async function until<T>(what: string, probe: () => Promise<T | undefined>, timeout = 30_000): Promise<T> {
  let found: T | undefined;
  await browser.waitUntil(async () => (found = await probe().catch(() => undefined)) !== undefined, {
    timeout, interval: 250, timeoutMsg: `timed out waiting for ${what}`,
  });
  return found!;
}

async function openPanel(hang: boolean): Promise<void> {
  hangNext = hang;
  pageRequests = 0;
  server = http.createServer((req, res) => {
    if (req.url === '/page') pageRequests += 1;
    if (req.url === '/page' && hangNext) { hangNext = false; hung.push(res); return; }
    res.setHeader('content-type', 'text/html');
    res.end(PAGE);
  });
  await new Promise<void>((resolve) => server!.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  main = await browser.getWindowHandle();
  await invoke('open_action_panel', { url: `${origin}/page`, belowTitlebar: true });
}

async function switchToPanel(): Promise<string> {
  return until('the page in the panel', async () => {
    for (const handle of await browser.getWindowHandles()) {
      await browser.switchToWindow(handle);
      if ((await browser.getUrl()).startsWith(origin)) return handle;
    }
    await browser.switchToWindow(main);
    return undefined;
  });
}

Given("the browser panel's page failed to load", async () => {
  await openPanel(true);
  await until('the hung page request', async () => (hung.length ? true : undefined));
  await invoke('probe_login_reachability');
  await until('the failure view', async () =>
    (await $('.moss-login-failure-overlay--visible').isExisting()) || undefined);
});

When("the person presses the toolbar's Reload", async () => {
  await browser.switchToWindow(main);
  await $('.moss-panel-chrome [data-action="reload"]').click();
  reloadedAt = Date.now();
});

// The request count comes first: while the hung load is still pending, WebKitGTK's
// driver blocks on the panel window. Both waits share one budget from the click,
// under the 15 s load deadline, which would show the page anyway.
Then('the reloaded page is shown in the panel', async () => {
  const left = () => Math.max(1, 12_000 - (Date.now() - reloadedAt));
  await until('the reload to request the page again', async () => (pageRequests >= 2 ? true : undefined), left());
  await switchToPanel();
  const state = await until('the page to be shown', async () =>
    (await browser.execute(() => document.visibilityState)) === 'visible' ? 'visible' : undefined, left());
  expect(state).toBe('visible');
  await browser.switchToWindow(main);
  expect(await $('.moss-login-failure-overlay--visible').isExisting()).toBe(false);
});

Given('the browser panel shows a page', async () => {
  await openPanel(false);
  await browser.switchToWindow(main);
  await until('the address', async () =>
    (await $('.moss-panel-chrome__label').getAttribute('data-tooltip')) === `${origin}/page` || undefined);
});

When('the page changes its address with history.pushState', async () => {
  await switchToPanel();
  await browser.execute(() => history.pushState({}, '', '/moved?step=2#top'));
});

Then("the toolbar's address names the new path", async () => {
  await browser.switchToWindow(main);
  const shown = await until('the moved address', async () => {
    const tip = await $('.moss-panel-chrome__label').getAttribute('data-tooltip');
    return tip === `${origin}/moved` ? tip : undefined;
  }, 10_000);
  expect(shown).toBe(`${origin}/moved`);
});

After({ tags: '@panel-chrome' }, async () => {
  await browser.switchToWindow(main).catch(() => undefined);
  await invoke('close_action_panel').catch(() => undefined);
  for (const res of hung) res.destroy();
  hung = [];
  // close() waits for every socket, and a webview can keep one alive.
  server?.closeAllConnections();
  await new Promise<void>((resolve) => (server ? server.close(() => resolve()) : resolve()));
  server = undefined;
});
