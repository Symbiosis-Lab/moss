import { test, expect, type Page } from '../../support/browser-test';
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
const script = (answers: unknown) => `${PAGE}(${JSON.stringify({
  panel: PANEL, domains: ['news.example'],
  editor: { host: HOST, path: '/publish/post/{id}', domains: ['news.example'], answers },
})})`;
/** The page's own first script, before anything else of it: what it does at load. */
const ASKS = `<script>window.kept = window.fetch; window.got = fetch('/api/v1/drafts/${ID}').then((r) => r.json());</script>`;
const EDITOR = '<div id="ed" contenteditable="true"></div>';

type Site = { html?: string; answer?: unknown; status?: number; delay?: number; answers?: unknown };
const scripted = new WeakSet<object>();
async function open(page: Page, { html = ASKS + EDITOR, answer = RECORDED.cases.draft.answer, status = 200, delay = 0, answers = RECORDED.signals.answers }: Site = {}, url = DRAFT): Promise<void> {
  const context = page.context();
  // A second copy would wrap the first, which could then not be put back.
  if (!scripted.has(context)) await context.addInitScript(script(answers));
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
const read = (page: Page, ms = 1000) => step(page, { step: 'load-read', id: ID, ms });
const native = (page: Page) => page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)));

for (const [name, site] of Object.entries<any>(RECORDED.cases)) {
  test(`a stand-in page of a ${name} draft reports its one declared answer, read from the head`, async ({ page }) => {
    await open(page, { answer: site.answer });
    const answer = await read(page);
    expect(answer).toEqual({ seen: site.seen, url: DRAFT });
    expect(JSON.stringify(answer)).not.toContain('private');
    expect(await page.evaluate(() => (window as any).got)).toEqual(site.answer);
  });
}

// LinkedIn's draft load, as its manifest declares it: a list of records, only one of them the article.
test('an answer that lists records reports one line for each record that has an id, read from that record', async ({ page }) => {
  const { signals: { answers }, answer, seen } = RECORDED.listed;
  await open(page, { answers, answer });
  const read_ = await read(page);
  expect(read_).toEqual({ seen, url: DRAFT });
  expect(JSON.stringify(read_)).not.toContain('private');
});

test('a site that is no channel has its page untouched', async ({ page }) => {
  await open(page, {}, `https://other.example/publish/post/${ID}`);
  expect(await native(page)).toBe(true);
  expect((await read(page)).seen).toEqual([]);
});

test('nothing is wrapped at another host, in a frame or in a pop-up', async ({ page }) => {
  for (const url of [`https://${HOST}:8443/publish/post/${ID}`, `https://evilnews.example/publish/post/${ID}`]) {
    await open(page, {}, url);
    expect(await native(page), url).toBe(true);
  }
  await open(page, { html: `<iframe src="${DRAFT}"></iframe>` }, 'https://other.example/home');
  await expect.poll(() => page.frames()[1]?.url()).toBe(DRAFT);
  expect(await page.frames()[1]!.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)))).toBe(true);
  const popup = page.waitForEvent('popup');
  await page.evaluate((url) => { window.open(url); }, DRAFT);
  const opened = await popup;
  await opened.waitForLoadState();
  expect(await native(opened)).toBe(true);
});

test('a page opened only to be read answers as soon as its draft is named, and a sign-in does not wait', async ({ page }) => {
  await open(page, { html: ASKS, delay: 1500 });
  const before = Date.now();
  expect((await step(page, { step: 'load-read', id: ID, ms: 20_000 })).seen).toEqual(RECORDED.cases.draft.seen);
  expect(Date.now() - before).toBeLessThan(5_000);
  await open(page, { html: '<input type="password">' });
  const asked = Date.now();
  expect((await read(page, 20_000)).seen).toEqual([]);
  expect(Date.now() - asked).toBeLessThan(5_000);
});

test('LinkedIn\'s editor, which carries its draft in the page and fetches nothing, reports the draft from the page', async ({ page }) => {
  const li = JSON.parse(readFileSync(resolve(BROWSER, 'recorded/linkedin_load.json'), 'utf8'));
  const url = `https://www.linkedin.com/article/edit/${li.id}/`;
  await page.context().addInitScript(`${PAGE}(${JSON.stringify({
    panel: PANEL, domains: ['linkedin.com'],
    editor: { host: 'www.linkedin.com', path: '/article/edit/{id}', domains: ['linkedin.com'], answers: li.signals.answers },
  })})`);
  await page.context().route('**/*', (route) => route.request().resourceType() === 'document'
    ? route.fulfill({ contentType: 'text/html', body: `<!doctype html><head></head><body>${li.page}${EDITOR}</body>` })
    : route.fulfill({ status: 404, body: '' }));
  await page.goto(url);
  const before = Date.now();
  const answer = await step(page, { step: 'load-read', id: li.id, ms: 20_000 });
  expect(answer.seen).toEqual(li.seen);
  // Its id comes wrapped in a urn: naming the draft still ends the read at once.
  expect(Date.now() - before).toBeLessThan(5_000);
});
