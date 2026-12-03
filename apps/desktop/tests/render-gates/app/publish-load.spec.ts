import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the load of a draft moss knows: `watch_page.js` put in at
 * document start, and the `load` steps of `fill_editor.js`. The stand-in pages
 * and what they must report are in `recorded/load.json`, which the app's own
 * tests read too (`load_tests.rs`). No server: the test answers every request.
 *
 *   npx playwright test -c playwright/publish-watch.config.ts publish-load
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const BROWSER = resolve(HERE, '../../../../../crates/moss-desktop/src/plugins/runtime/browser');
const STEPS = readFileSync(resolve(BROWSER, 'fill/fill_editor.js'), 'utf8');
const PAGE = readFileSync(resolve(BROWSER, 'watch_page.js'), 'utf8').trim();
const RECORDED = JSON.parse(readFileSync(resolve(BROWSER, 'recorded/load.json'), 'utf8'));

const ID = '123456789';
const HOST = 'www.news.example';
const DRAFT = `https://${HOST}/publish/post/${ID}`;
const PANEL = 'moss-panel-1';
const SCRIPT = `${PAGE}(${JSON.stringify({
  panel: PANEL,
  editors: [{ host: HOST, path: '/publish/post/{id}', domains: ['news.example'], answers: RECORDED.signals.answers }],
})})`;
/** The page's own first script, before anything else of it: what it does at load. */
const ASKS = `<script>window.kept = window.fetch; window.got = fetch('/api/v1/drafts/${ID}').then((r) => r.json());</script>`;
const EDITOR = '<div id="ed" contenteditable="true"></div>';

type Site = { html?: string; answer?: unknown; status?: number; delay?: number };
const scripted = new WeakSet<object>();
async function open(page: Page, { html = ASKS + EDITOR, answer = RECORDED.cases.draft.answer, status = 200, delay = 0 }: Site = {}, url = DRAFT): Promise<void> {
  const context = page.context();
  // A second copy would wrap the first, which could then not be put back.
  if (!scripted.has(context)) await context.addInitScript(SCRIPT);
  scripted.add(context);
  await context.route('**/*', async (route) => {
    if (route.request().resourceType() === 'document') return route.fulfill({ contentType: 'text/html', body: `<!doctype html><head>${html}` });
    if (delay) await new Promise((r) => setTimeout(r, delay));
    return route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(answer) });
  });
  await page.goto(url);
}
const step = (page: Page, job: object): Promise<any> =>
  page.evaluate(async ([script, job]) => {
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    return JSON.parse(await new AsyncFunction('job', script)(job));
  }, [STEPS, { panel: PANEL, url: page.url(), ...job }] as any);
const read = (page: Page, ms = 1000) => step(page, { step: 'load-read', id: ID, target: '#ed', ms });
const native = (page: Page) => page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)));

for (const [name, site] of Object.entries<any>(RECORDED.cases)) {
  test(`a stand-in page of a ${name} draft reports its one declared answer, read from the head`, async ({ page }) => {
    await open(page, { answer: site.answer });
    expect(await step(page, { step: 'load-hold' })).toEqual({ heard: true });
    const answer = await read(page);
    expect(answer).toEqual({ editor: true, seen: site.seen, url: DRAFT });
    expect(JSON.stringify(answer)).not.toContain('private');
    expect(await page.evaluate(() => (window as any).got)).toEqual(site.answer);
  });
}

test('a network that declares nothing has its page untouched', async ({ page }) => {
  await open(page, {}, `https://other.example/publish/post/${ID}`);
  expect(await native(page)).toBe(true);
  expect((await read(page)).seen).toEqual([]);
});

test('nothing is wrapped at another address, in a frame or in a pop-up', async ({ page }) => {
  for (const url of [`https://${HOST}/home`, `https://${HOST}/publish/post/new`, `https://${HOST}/publish/post/${ID}/stats`, `https://${HOST}:8443/publish/post/${ID}`, `https://evil${HOST}/publish/post/${ID}`]) {
    await open(page, {}, url);
    expect(await native(page), url).toBe(true);
  }
  await open(page, { html: `<iframe src="${DRAFT}"></iframe>` }, `https://${HOST}/home`);
  await expect.poll(() => page.frames()[1]?.url()).toBe(DRAFT);
  expect(await page.frames()[1]!.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)))).toBe(true);
  const popup = page.waitForEvent('popup');
  await page.evaluate((url) => { window.open(url); }, DRAFT);
  const opened = await popup;
  await opened.waitForLoadState();
  expect(await native(opened)).toBe(true);
});

test('an answer still under way when the editor shows is waited for', async ({ page }) => {
  await open(page, { delay: 1500 });
  expect((await read(page)).seen).toEqual(RECORDED.cases.draft.seen);
});

test('an editor ready only after 12 s is still read, and a page moss never asks about is put back', async ({ page }) => {
  test.setTimeout(60_000);
  await page.clock.install();
  await open(page, { html: ASKS });
  await step(page, { step: 'load-hold' });
  await page.clock.fastForward(12_000);
  await page.evaluate((html) => { document.body.innerHTML = html; }, EDITOR);
  expect(await native(page)).toBe(false);
  expect((await read(page)).seen).toEqual(RECORDED.cases.draft.seen);

  await open(page, { html: ASKS });
  expect(await native(page)).toBe(false);
  await page.clock.fastForward(11_000);
  expect(await native(page)).toBe(true);
});

test('a draft that is not the one moss holds is let go at once', async ({ page }) => {
  await open(page);
  // Said of the document before this one.
  expect(await step(page, { step: 'load-stop', url: `https://${HOST}/home` })).toEqual({ heard: false });
  expect(await native(page)).toBe(false);
  expect(await step(page, { step: 'load-stop' })).toEqual({ heard: true });
  expect(await native(page)).toBe(true);
  expect((await read(page)).seen).toEqual([]);
});

test('a page with no editor answers with what was read, and a sign-in does not wait', async ({ page }) => {
  await open(page, { html: ASKS });
  expect(await read(page, 300)).toMatchObject({ editor: false, seen: RECORDED.cases.draft.seen });
  await open(page, { html: '<input type="password">' });
  const before = Date.now();
  expect(await read(page, 20_000)).toMatchObject({ editor: false, seen: [] });
  expect(Date.now() - before).toBeLessThan(5_000);
});

test('the watch after the fill takes over the wrapper the page already kept', async ({ page }) => {
  await open(page);
  await read(page);
  const first = await page.evaluateHandle(() => window.fetch);
  const j = { channel: 'moss-watch-1', domains: ['news.example'], id: ID, keys: ['is_published'], values: [], grace: 0, ms: 300 };
  expect(await step(page, { ...j, step: 'watch-start' })).toEqual({ open: true });
  await page.evaluate(`${PAGE}(${JSON.stringify({ ...j, panel: PANEL })})`);
  expect(await page.evaluate((f) => f === window.fetch, first)).toBe(true);
  // The page publishes with the `fetch` it kept as it loaded.
  await page.evaluate(async (id) => { await (await (window as any).kept(`/api/v1/drafts/${id}/publish`, { method: 'POST' })).text(); }, ID);
  const held = await step(page, { ...j, step: 'watch' });
  expect(held.writes.map((w: string) => JSON.parse(w).p)).toEqual([`/api/v1/drafts/${ID}/publish`]);
  await step(page, { ...j, step: 'watch-stop' });
  expect(await native(page)).toBe(true);
});
