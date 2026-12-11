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
  panel: PANEL, domains: ['news.example'], keys: ['is_published'], values: [],
  editors: [{ host: HOST, path: '/publish/post/{id}', domains: ['news.example'], answers }],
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
const read = (page: Page, ms = 1000) => step(page, { step: 'load-read', id: ID, target: '#ed', ms });
const native = (page: Page) => page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)));

for (const [name, site] of Object.entries<any>(RECORDED.cases)) {
  test(`a stand-in page of a ${name} draft reports its one declared answer, read from the head`, async ({ page }) => {
    await open(page, { answer: site.answer });
    expect(await step(page, { step: 'load-hold' })).toEqual({ heard: true });
    const answer = await read(page);
    expect(answer).toEqual({ editor: true, seen: site.seen, others: site.others ?? [], url: DRAFT });
    expect(JSON.stringify(answer)).not.toContain('private');
    expect(await page.evaluate(() => (window as any).got)).toEqual(site.answer);
  });
}

test('a load whose answer never comes names the editor\'s other GETs by shape only', async ({ page }) => {
  const asks = `<script>
    fetch('/voyager/api/graphql?queryId=secret1');
    fetch('/voyager/api/graphql?queryId=secret2');
    fetch('/voyager/api/articles/urn%3Ali%3Afsd_article%3A7533200736374075395');
    fetch('/voyager/api/items/7533200736374075395/parts');
    fetch('/voyager/api/save', { method: 'POST', body: 'x' });
    fetch('https://elsewhere.example/track');
    fetch('/api/v1/drafts/${ID}');
  </script>`;
  await open(page, { html: asks + EDITOR, answer: {} });
  const answer = await read(page);
  expect(answer.others).toEqual([
    `GET ${HOST}/voyager/api/graphql`,
    `GET ${HOST}/voyager/api/articles/*`,
    `GET ${HOST}/voyager/api/items/{id}/parts`,
  ]);
  expect(JSON.stringify(answer.others)).not.toMatch(/secret|7533/);
});

// LinkedIn's real load, before its path was known: the log must say which GET holds the draft and where.
test('a load not seen names where another GET\'s answer holds the draft\'s id, by field path only', async ({ page }) => {
  const asks = `<script>window.got = fetch('/voyager/api/graphql?queryId=secret1').then((r) => r.json());</script>`;
  await open(page, { html: asks + EDITOR, answer: RECORDED.listed.answer });
  await page.evaluate(() => (window as any).got);
  await expect.poll(async () => (await read(page)).others).toEqual([
    `GET ${HOST}/voyager/api/graphql#included[].entityUrn`,
  ]);
  expect(JSON.stringify((await read(page)).others)).not.toMatch(/private|secret|123456789/);
});

// The owner's case: LinkedIn's editor carries its declared answer in the page, read (`read=1`) but naming no draft (`named=0 missing=id`).
test('LinkedIn\'s carried answer read but naming no draft says where its reply holds the draft\'s id, by field path only', async ({ page }) => {
  const li = JSON.parse(readFileSync(resolve(BROWSER, 'recorded/linkedin_load.json'), 'utf8'));
  const carried = li.page.replaceAll('&quot;entityUrn&quot;:&quot;urn:li:fsd_firstPartyArticle:', '&quot;articleKey&quot;:&quot;urn:li:fsd_firstPartyArticle:');
  expect(carried).not.toBe(li.page);
  await page.context().addInitScript(`${PAGE}(${JSON.stringify({
    panel: PANEL, domains: ['linkedin.com'], keys: ['state'], values: [],
    editors: [{ host: 'www.linkedin.com', path: '/article/edit/{id}', domains: ['linkedin.com'], answers: li.signals.answers }],
  })})`);
  await page.context().route('**/*', (route) => route.request().resourceType() === 'document'
    ? route.fulfill({ contentType: 'text/html', body: `<!doctype html><head></head><body>${carried}${EDITOR}</body>` })
    : route.fulfill({ status: 404, body: '' }));
  await page.goto(`https://www.linkedin.com/article/edit/${li.id}/`);
  const answer = await step(page, { step: 'load-read', id: li.id, target: '#ed', ms: 1000 });
  expect(answer.seen.map((line: any) => line.id)).not.toContain(`urn:li:fsd_firstPartyArticle:${li.id}`);
  expect(answer.others).toEqual(['GET www.linkedin.com/voyager/api/voyagerPublishingDashFirstPartyArticles#included[].linkedInArticleUrn']);
  expect(JSON.stringify(answer.others)).not.toMatch(/redacted|7400000000000000123/);
});

test('a GET asked again is named once, and no key or segment made of the page\'s own words reaches the log', async ({ page }) => {
  const asks = `<script>window.got = Promise.all(['/voyager/api/graphql?queryId=a', '/voyager/api/graphql?queryId=b', '/in/my-secret-draft']
    .map((u) => fetch(u).then((r) => r.json())));</script>`;
  const answer = { ...RECORDED.listed.answer, byMember: { u42: { entityUrn: 'urn:li:fsd_firstPartyArticle:123456789' }, 9: 'x' } };
  await open(page, { html: asks + EDITOR, answer });
  await page.evaluate(() => (window as any).got);
  await expect.poll(async () => (await read(page)).others).toEqual([
    `GET ${HOST}/voyager/api/graphql#included[].entityUrn,byMember.?.entityUrn`,
    `GET ${HOST}/in/*#included[].entityUrn,byMember.?.entityUrn`,
  ]);
  expect(JSON.stringify((await read(page)).others)).not.toMatch(/secret|u42|private/);
});

test('a list longer than the lines kept still reports the draft\'s own record', async ({ page }) => {
  const { signals: { answers }, answer } = RECORDED.listed;
  const crowd = Array.from({ length: 30 }, (_, i) => ({ entityUrn: `urn:li:fsd_profile:P${i}`, state: 'LIVE' }));
  await open(page, { answers, answer: { ...answer, included: [...crowd, ...answer.included] } });
  const seen = (await read(page)).seen;
  expect(seen.length).toBe(20);
  expect(seen).toContainEqual(RECORDED.listed.seen[0]);
});

// LinkedIn's draft load, as its manifest declares it: a list of records, only one of them the article.
test('an answer that lists records reports one line for each record that has an id, read from that record', async ({ page }) => {
  const { signals: { answers }, answer, seen } = RECORDED.listed;
  await open(page, { answers, answer });
  expect(await step(page, { step: 'load-hold' })).toEqual({ heard: true });
  const read_ = await read(page);
  expect(read_).toEqual({ editor: true, seen, others: [], url: DRAFT });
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
  expect((await read(page)).seen, 'the load is let go first').toEqual([]);
  await page.clock.fastForward(30_000);
  expect(await native(page)).toBe(true);
});

test('a page opened only to be read needs no editor, and answers as soon as its draft is named', async ({ page }) => {
  await open(page, { html: ASKS, delay: 1500 });
  await step(page, { step: 'load-hold' });
  const before = Date.now();
  expect((await step(page, { step: 'load-read', id: ID, ms: 20_000 })).seen).toEqual(RECORDED.cases.draft.seen);
  expect(Date.now() - before).toBeLessThan(5_000);
  await open(page, { html: EDITOR });
  expect((await step(page, { step: 'load-read', id: ID, ms: 300 })).seen).toEqual([]);
});

test('a draft that is not the one moss holds is let go at once', async ({ page }) => {
  await open(page);
  // Said of the document before this one.
  expect(await step(page, { step: 'load-stop', url: `https://${HOST}/home` })).toEqual({ heard: false });
  expect(await native(page)).toBe(false);
  expect(await step(page, { step: 'load-stop' })).toEqual({ heard: true });
  expect(await native(page), 'the watch goes on').toBe(false);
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

test('LinkedIn\'s editor, which carries its draft in the page and fetches nothing, reports the draft from the page', async ({ page }) => {
  const li = JSON.parse(readFileSync(resolve(BROWSER, 'recorded/linkedin_load.json'), 'utf8'));
  const url = `https://www.linkedin.com/article/edit/${li.id}/`;
  await page.context().addInitScript(`${PAGE}(${JSON.stringify({
    panel: PANEL, domains: ['linkedin.com'], keys: ['state'], values: [],
    editors: [{ host: 'www.linkedin.com', path: '/article/edit/{id}', domains: ['linkedin.com'], answers: li.signals.answers }],
  })})`);
  await page.context().route('**/*', (route) => route.request().resourceType() === 'document'
    ? route.fulfill({ contentType: 'text/html', body: `<!doctype html><head></head><body>${li.page}${EDITOR}</body>` })
    : route.fulfill({ status: 404, body: '' }));
  await page.goto(url);
  const answer = await step(page, { step: 'load-read', id: li.id, target: '#ed', ms: 1000 });
  expect(answer.seen).toEqual(li.seen);
});
