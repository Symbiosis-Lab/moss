import { test, expect, type Page } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the watch over a channel's page in the panel: `watch_page.js` put
 * in at document start in the page's world and the `watch` steps of `fill_editor.js`. One world here, two
 * in the app: the scripts speak only by DOM events. No server: every request
 * is answered by the test.
 *
 *   npx playwright test -c playwright/publish-watch.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const BROWSER = resolve(HERE, '../../../../../crates/moss-desktop/src/plugins/runtime/browser');
const STEPS = readFileSync(resolve(BROWSER, 'fill/fill_editor.js'), 'utf8');
const PAGE = readFileSync(resolve(BROWSER, 'watch_page.js'), 'utf8').trim();
const RECORDED = JSON.parse(readFileSync(resolve(BROWSER, 'recorded/watch.json'), 'utf8'));

const ID = '123456789';
const DRAFT = `https://www.news.example/publish/post/${ID}`;
const PLANTED = ['My private title', 'A sentence of the body.', 'mira@mail.example', 'miravale', 'session=abcd', 'ajax:5555500000', 'https://mira.news.example/p/my-post'];
const BIG = 30 * 1024 * 1024;
const PANEL = 'moss-panel-1';
// The answer a channel declares for a press on Publish.
const PRESS = [{ domains: ['news.example'], answers: [{ on: 'publish', method: 'POST', path: '/api/v1/drafts/{id}/publish', id: 'id', state: 'status' },
  // A press whose reply has no body: the request is the answer.
  { on: 'publish', method: 'POST', path: '/api/v1/graphql', request: true, state: 'PUBLISHED' },
  // A reply that holds its facts under a key named for the operation.
  { on: 'publish', method: 'POST', path: '/api/v1/graphql/*/ArticlePublish', draft: 'data.*.entity.rest_id', state: 'data.*.entity.lifecycle', url: 'data.*.entity.post.rest_id' }] }];
const SCRIPT = `${PAGE}(${JSON.stringify({ panel: PANEL, domains: ['news.example'], press: PRESS, keys: ['is_published', 'status'], values: ['published', 'draft'] })})`;
const scripted = new WeakSet<object>();

async function open(page: Page, url = DRAFT, html = '<p>editor</p>', wrapped = true, until: 'load' | 'commit' = 'load'): Promise<void> {
  // A second copy would wrap the first, which could then not be put back.
  if (wrapped && !scripted.has(page)) { await page.addInitScript(SCRIPT); scripted.add(page); }
  await page.route('**/*', async (route) => {
    const request = route.request(), to = new URL(request.url());
    if (request.resourceType() === 'document') return route.fulfill({ contentType: 'text/html', body: html });
    if (to.pathname === '/fail') return route.abort();
    if (to.pathname === '/never') return; // a load that never completes
    if (to.pathname === '/big') return route.fulfill({ contentType: 'application/json', body: JSON.stringify({ id: 'x'.repeat(BIG) }) });
    if (to.pathname.endsWith('/activity')) return route.fulfill({ status: 204 });
    const headers = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': '*' };
    if (to.pathname.endsWith('/ArticlePublish')) return route.fulfill({ headers, contentType: 'application/json', body: JSON.stringify({ data: { article_publish: { entity: { rest_id: ID, lifecycle: 'Published', post: { rest_id: '987654321' } } } } }) });
    if (to.pathname.endsWith('/graphql')) return route.fulfill({ headers, contentType: 'text/plain', body: '' });
    const answer = to.pathname.endsWith('/flags') ? { paid: true, audience: 'published', status: 'draft' } : to.pathname.endsWith('/publish')
      ? { id: +ID, slug: 'my-post', is_published: true, status: 'published', post: { id: 1, title: PLANTED[0] }, [ID]: { body: PLANTED[1] } }
      : { id: +ID, draft_title: PLANTED[0], audience: 'everyone', handle: PLANTED[3], status: PLANTED[1] };
    return route.fulfill({ headers, contentType: 'application/json; charset=utf-8', body: JSON.stringify(answer) });
  });
  await page.goto(url, { waitUntil: until });
  await page.evaluate((script) => {
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    (window as any).step = new AsyncFunction('job', script);
  }, STEPS);
}

let channels = 0;
const job = (over: object = {}) => ({
  channel: `moss-test-${++channels}`, domains: ['news.example'], panel: PANEL, ms: 300, settle: 0, ...over,
});
type Job = ReturnType<typeof job>;
const step = (page: Page, name: string, j: Job): Promise<any> =>
  page.evaluate(async (j) => JSON.parse(await (window as any).step(j)), { ...j, step: name } as any);
async function start(page: Page, j = job()): Promise<Job> {
  expect(await step(page, 'watch-start', j)).toEqual({ open: true });
  return j;
}
async function writes(page: Page, j: Job): Promise<any[]> {
  const out: any[] = [];
  for (let quiet = 0; quiet < 2; ) {
    const answer = await step(page, 'watch', j);
    out.push(...(answer.writes ?? []).map((w: string) => JSON.parse(w)));
    if (answer.gone) break;
    quiet = answer.writes?.length ? 0 : quiet + 1;
  }
  return out;
}
async function presses(page: Page, j: Job): Promise<any[]> {
  const out: any[] = [];
  for (let quiet = 0; quiet < 2; ) {
    const answer = await step(page, 'watch', j);
    out.push(...(answer.seen ?? []).map((s: string) => JSON.parse(s)));
    if (answer.gone) break;
    quiet = answer.seen?.length || answer.writes?.length ? 0 : quiet + 1;
  }
  return out;
}
const native = (page: Page) => page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)));
const post = (page: Page, url: string, body?: string) =>
  page.evaluate(async ([url, body]) => { const r = await fetch(url!, { method: 'POST', body }); return r.text(); }, [url, body]);

test('a stand-in publish reports the recorded shapes and none of its values', async ({ page }) => {
  await open(page);
  const j = await start(page);
  const body = JSON.stringify({ id: ID, draft_title: PLANTED[0], draft_body: PLANTED[1], email: PLANTED[2], cookie: PLANTED[4] });
  await page.evaluate(([url, body, token]) => new Promise<void>((done) => {
    const xhr = new XMLHttpRequest();
    xhr.open('PUT', url);
    xhr.setRequestHeader('csrf-token', token);
    xhr.onloadend = () => done();
    xhr.send(body);
  }), [`/api/v1/drafts/${ID}`, body, PLANTED[5]]);
  await post(page, `/api/v1/drafts/${ID}/publish?draft=${ID}&next=${encodeURIComponent(PLANTED[6])}`, body);
  await post(page, '/api/v1/firehose/activity', JSON.stringify({ seen: PLANTED }));
  const seen = await writes(page, j);
  expect(seen).toEqual(RECORDED);
  for (const planted of PLANTED) expect(JSON.stringify(seen)).not.toContain(planted);
});

test('a declared publish answer is handed on as the engine reads it, once the watch has the page', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `/api/v1/drafts/${ID}/publish?draft=${ID}`, JSON.stringify({ id: ID, draft_title: PLANTED[0] }));
  await post(page, `/api/v1/drafts/${ID}`);
  const seen = await presses(page, j);
  expect(seen).toEqual([{ method: 'POST', path: `/api/v1/drafts/${ID}/publish`, status: 200, id: ID, state: 'published' }]);
  for (const planted of PLANTED) expect(JSON.stringify(seen)).not.toContain(planted);
});

test('a reply that keeps its facts under the key of the operation is read through a star', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, '/api/v1/graphql/abc-12_x/ArticlePublish', JSON.stringify({ variables: { id: ID } }));
  expect(await presses(page, j)).toEqual([{ method: 'POST', path: '/api/v1/graphql/abc-12_x/ArticlePublish', status: 200, draft: ID, state: 'Published', url: '987654321' }]);
});

test('a press whose reply has no body is read from its request and the page address', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, '/api/v1/graphql', JSON.stringify({ variables: { article: `urn:li:fsd_firstPartyArticle:${ID}` } }));
  await post(page, '/api/v1/graphql', JSON.stringify({ variables: { article: 'urn:li:fsd_firstPartyArticle:987654321' } }));
  const seen = await presses(page, j);
  expect(seen).toEqual([{ method: 'POST', path: '/api/v1/graphql', status: 200, draft: ID, state: 'PUBLISHED', url: DRAFT }]);
});

test('calls to one address are told apart by the name the site gives each, and none of what they carry', async ({ page }) => {
  await open(page);
  const j = await start(page);
  const body = JSON.stringify({ variables: { article: ID, title: PLANTED[0], handle: PLANTED[3], status: 'PUBLISHED' } });
  await post(page, '/api/v1/graphql?action=execute&queryId=voyagerArticlesDashShares.80089eb2e82a&variables=(title:SecretTitle)', body);
  await post(page, '/api/v1/graphql/aBcD-12_x/ArticleEntityPublish', body);
  await post(page, '/api/v1/graphql', JSON.stringify({ operationName: 'SaveArticleDraft', variables: { title: PLANTED[0] } }));
  await post(page, `/api/v1/graphql?queryId=${PLANTED[3]}`, body);
  const seen = await writes(page, j);
  expect(seen.map((w) => [w.o, w.b])).toEqual([
    ['voyagerArticlesDashShares', [['status', 'PUBLISHED']]], ['ArticleEntityPublish', [['status', 'PUBLISHED']]],
    ['SaveArticleDraft', undefined], [undefined, [['status', 'PUBLISHED']]],
  ]);
  for (const planted of [...PLANTED, 'SecretTitle']) expect(JSON.stringify(seen)).not.toContain(planted);
});

test('a request whose body is no text says that it was not read', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await page.evaluate(() => fetch('/api/v1/graphql', { method: 'POST', body: new Blob(['{}']) }).then((r) => r.text()));
  expect((await writes(page, j)).map((w) => w.u)).toEqual([true]);
});

test('a value under a name moss does not list stays in the page', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `/api/v1/drafts/${ID}/flags`);
  expect((await writes(page, j))[0].v).toEqual([['status', 'draft']]);
});

test('the id counts only as a whole run of digits', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `/api/v1/drafts/${ID}0`, `9${ID}`);
  expect((await writes(page, j))[0].i.slice(0, 3)).toEqual([false, false, false]);
});

test('a page that asks to sign in is not watched, before or after the script is in', async ({ page }) => {
  await open(page, DRAFT, '<input type="password">');
  expect(await step(page, 'watch-start', job())).toMatchObject({ open: false });
  await open(page);
  const j = await start(page);
  await page.evaluate(() => { document.body.innerHTML = '<input type="password">'; });
  await post(page, `/api/v1/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
  // Stopped, and the page's own fetch is back.
  expect(await page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)))).toBe(true);
});

test('a write held when the sign-in appears is dropped', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `/api/v1/drafts/${ID}/publish`);
  await page.waitForTimeout(200);
  await page.evaluate(() => { document.body.innerHTML = '<input type="password">'; });
  expect(await step(page, 'watch', j)).toMatchObject({ writes: [], signIn: true, gone: true });
});

test('a fill that ended before the watch took over tells the same document, and the next page another', async ({ page }) => {
  await open(page, 'https://www.news.example/write', '<div id="ed" contenteditable="true"></div>');
  const filled = await page.evaluate(async () => JSON.parse(await (window as any).step({ editor: { body: '#ed' }, parts: [], timeout_ms: 300 })));
  const j = await start(page);
  // The computer's clock is set while the page is open.
  await page.evaluate(() => Object.defineProperty(Performance.prototype, 'timeOrigin', { get: () => Date.now() + Math.random() }));
  await page.evaluate((id) => history.replaceState(null, '', `/publish/post/${id}`), ID);
  const seen = await step(page, 'watch', j);
  expect(seen).toMatchObject({ url: DRAFT, page: filled.page });
  expect(typeof filled.page).toBe('number');
  await open(page);
  expect((await step(page, 'watch', await start(page))).page).not.toBe(filled.page);
});

test('a page outside the declared domains is not watched', async ({ page }) => {
  await open(page, `https://evilnews.example/publish/post/${ID}`);
  const j = job();
  expect(await step(page, 'watch-start', j)).toEqual({ open: false });
  await post(page, `/api/v1/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
});

// Each script checks the domain itself: here moss's world is told to allow the page's.
test('the page script checks its own host', async ({ page }) => {
  await open(page, `https://evilnews.example/publish/post/${ID}`);
  expect(await step(page, 'watch-start', job({ domains: ['evilnews.example'] }))).toEqual({ open: false });
  expect(await native(page)).toBe(true);
});

test('a request to another site is not reported', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `https://metrics.example/api/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
});

test('the wrapper goes with the stop', async ({ page }) => {
  await open(page);
  const j = await start(page);
  expect(await native(page)).toBe(false);
  await step(page, 'watch-stop', j);
  expect(await native(page)).toBe(true);
  await post(page, `/api/v1/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
  expect(await step(page, 'watch-start', job()), 'a document is taken once').toEqual({ open: false });
});

const PRESS_OF = (id: string) => JSON.stringify({ variables: { article: `urn:li:fsd_firstPartyArticle:${id}` } });
const PRESSED = [{ method: 'POST', path: '/api/v1/graphql', status: 200, draft: ID, state: 'PUBLISHED', url: DRAFT }];

test('a press made before moss takes the page is given at the take, and a look-alike of another draft is not', async ({ page }) => {
  await open(page);
  await post(page, '/api/v1/graphql', PRESS_OF(ID));
  await post(page, '/api/v1/graphql', PRESS_OF('987654321'));
  expect(await presses(page, await start(page))).toEqual(PRESSED);
});

test('a press after many answers is among those given at the take', async ({ page }) => {
  await open(page);
  for (let i = 0; i < 25; i++) await post(page, `/api/v1/drafts/${ID}/publish?draft=${ID}`, JSON.stringify({ id: ID, draft_title: PLANTED[0] }));
  await post(page, '/api/v1/graphql', PRESS_OF(ID));
  const given = await presses(page, await start(page));
  expect(given).toHaveLength(20);
  expect(given.at(-1)).toEqual(PRESSED[0]);
});

test('a take after the shapes were let go still gets a press made before it, and the ones after it', async ({ page }) => {
  await page.clock.install();
  await open(page);
  await post(page, '/api/v1/graphql', PRESS_OF(ID));
  await page.clock.fastForward(41_000);
  await page.clock.resume();
  const j = await start(page);
  await post(page, '/api/v1/graphql', PRESS_OF(ID));
  expect(await presses(page, j)).toEqual([...PRESSED, ...PRESSED]);
});

test('a take after the shapes were let go hears a press made after it, and a quiet page gives nothing', async ({ page }) => {
  await page.clock.install();
  await open(page);
  await page.clock.fastForward(41_000);
  await page.clock.resume();
  const quiet = await start(page);
  expect(await presses(page, quiet)).toEqual([]);
  await post(page, '/api/v1/graphql', PRESS_OF(ID));
  expect(await presses(page, quiet)).toEqual(PRESSED);
});

test('the shapes of a page that moss never takes are let go after a while', async ({ page }) => {
  await page.clock.install();
  await open(page);
  await post(page, '/api/v1/drafts/1234567/activity');
  await page.clock.fastForward(41_000);
  await page.clock.resume();
  expect(await writes(page, await start(page))).toEqual([]);
});

test('a fetch the page kept reports nothing once the watch is over', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await page.evaluate(() => { (window as any).kept = window.fetch; });
  await step(page, 'watch-stop', j);
  const heard = await page.evaluate(async ([channel, id]) => {
    let n = 0;
    for (const kind of ['-ask', '-write', '-count']) document.addEventListener(channel + kind, () => n++);
    await (await (window as any).kept(`/api/v1/drafts/${id}/publish`, { method: 'POST' })).text();
    return n;
  }, [j.channel, ID]);
  expect(heard).toBe(0);
});

const LOADS = (path: string) => `<script>fetch('${path}').then((r) => r.json()).then(() => { window.loaded = true; });</script>`;

test('what a page asks before moss listens is held, and reported with its fields', async ({ page }) => {
  await open(page, DRAFT, LOADS(`/api/v1/drafts/${ID}`));
  await expect.poll(() => page.evaluate(() => (window as any).loaded)).toBe(true);
  const j = await start(page), seen = await writes(page, j);
  expect(seen).toEqual([expect.objectContaining({ m: 'GET', p: `/api/v1/drafts/${ID}`, s: 200, j: true, f: [['id', 'digits', true], ['status', 'state', false]] })]);
  for (const planted of PLANTED) expect(JSON.stringify(seen)).not.toContain(planted);
});

test('what a page that asks for a password was answered is thrown away', async ({ page }) => {
  await open(page, DRAFT, LOADS(`/api/v1/drafts/${ID}`) + '<input type="password">');
  await expect.poll(() => page.evaluate(() => (window as any).loaded)).toBe(true);
  expect(await step(page, 'watch-start', job())).toEqual({ open: false });
  expect(await native(page)).toBe(true);
  await page.evaluate(() => { document.body.innerHTML = ''; });
  expect(await step(page, 'watch-start', job()), 'also once the password field is gone').toEqual({ open: false });
});

test('a page with no id in its address is watched, and no request body is read', async ({ page }) => {
  await open(page, 'https://www.news.example/write?token=1234567');
  const j = await start(page);
  await post(page, '/cgi-bin/operate_appmsg', ID);
  const [seen] = await writes(page, j);
  expect([seen.p, seen.i]).toEqual(['/cgi-bin/operate_appmsg', [false, false, false, false]]);
  expect(seen.f).toContainEqual(['id', 'digits', false]);
});

test('three hundred reads leave one publish its report', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await page.evaluate(() => Promise.all(Array.from({ length: 300 }, (_, i) => {
    const name = Array.from(String(i), (d) => 'abcdefghij'[+d]).join('');
    return fetch(`/api/${name}`).then((r) => r.text());
  })));
  await post(page, `/api/v1/drafts/${ID}/publish`);
  const seen = await writes(page, j);
  expect(seen.filter((w) => w.m === 'GET').length).toBeLessThanOrEqual(100);
  expect(seen.filter((w) => w.m === 'POST').map((w) => w.p)).toEqual([`/api/v1/drafts/${ID}/publish`]);
});

test('what the page gets is its own: the answer, the refusal and the request', async ({ page }) => {
  await open(page);
  const j = await start(page);
  const said = await page.evaluate(async (id) => {
    const refused = await fetch('/fail', { method: 'POST' }).then(() => 'no', (e) => e.name);
    const request = new Request(`/api/v1/drafts/${id}/publish`, { method: 'POST', body: 'a' });
    const answer = await fetch(request);
    const title = (await answer.json()).post.title;
    const xhr = new XMLHttpRequest();
    const json = await new Promise<any>((done) => {
      xhr.open('POST', `/api/v1/drafts/${id}/publish`);
      xhr.responseType = 'json';
      xhr.onload = () => done(xhr.response);
      xhr.send();
    });
    return { refused, title, read: request.bodyUsed, type: xhr.responseType, slug: json.slug };
  }, ID);
  expect(said).toMatchObject({ refused: 'TypeError', title: PLANTED[0], type: 'json', slug: 'my-post' });
  const seen = await writes(page, j);
  expect(seen.map((w) => [w.p, w.s])).toEqual([['/fail', 0], [`/api/v1/drafts/${ID}/publish`, 200], [`/api/v1/drafts/${ID}/publish`, 200]]);
  expect(seen[2].n).toContain('is_published');
});

test('a fault in the watch never reaches the page', async ({ page }) => {
  await open(page);
  await start(page);
  const ok = await page.evaluate(async (id) => {
    document.dispatchEvent = () => { throw new Error('x'); };
    return (await fetch(`/api/v1/drafts/${id}/publish`, { method: 'POST' })).ok;
  }, ID);
  expect(ok).toBe(true);
});

test('a 30 MB answer arrives whole and reports no names', async ({ page }) => {
  await open(page);
  const j = await start(page);
  expect((await page.evaluate(async () => (await (await fetch('/big', { method: 'POST', body: '1' })).json()).id.length))).toBe(BIG);
  expect((await writes(page, j))[0]).toMatchObject({ p: '/big', n: [] });
});

test('ten reports a second, and requests the script did not see are counted', async ({ page }) => {
  await page.addInitScript(() => { (window as any).kept = window.fetch.bind(window); });
  await open(page);
  const j = await start(page);
  const burst = await page.evaluate(([channel, id]) => {
    const write = JSON.stringify({ m: 'POST', h: 'www.news.example', p: `/${id}`, s: 200, j: true, i: [true, false, false, false], n: [], v: [], f: [] });
    return Array.from({ length: 50 }, () => document.dispatchEvent(new CustomEvent(`${channel}-write`, { detail: write, cancelable: true }))).filter((x) => !x).length;
  }, [j.channel, ID]);
  expect(burst).toBeLessThanOrEqual(20);
  expect(burst).toBeGreaterThanOrEqual(10);
  await page.evaluate(() => (window as any).kept('/api/v1/settings', { method: 'POST' }).then((r: Response) => r.text()));
  await expect.poll(async () => (await step(page, 'watch', j)).missed).toBe(1);
});

test('a press sent while the page never finishes loading is handed over once the document is read', async ({ page }) => {
  await open(page, DRAFT, '<p>editor</p><img src="/never">', true, 'commit');
  await page.waitForFunction(() => document.readyState === 'interactive');
  expect(await page.evaluate(() => document.readyState)).not.toBe('complete');
  await post(page, `/api/v1/drafts/${ID}/publish`);
  const j = await start(page);
  const seen = await presses(page, j);
  expect(seen).toEqual([{ method: 'POST', path: `/api/v1/drafts/${ID}/publish`, status: 200, id: ID, state: 'published' }]);
});
