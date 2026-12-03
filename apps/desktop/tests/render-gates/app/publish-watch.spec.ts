import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the watch over a filled draft's page: `watch_page.js` in the
 * page's world and the `watch` steps of `fill_editor.js`. One world here, two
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

async function open(page: Page, url = DRAFT, html = '<p>editor</p>'): Promise<void> {
  await page.route('**/*', async (route) => {
    const request = route.request(), to = new URL(request.url());
    if (request.resourceType() === 'document') return route.fulfill({ contentType: 'text/html', body: html });
    if (to.pathname === '/fail') return route.abort();
    if (to.pathname === '/big') return route.fulfill({ contentType: 'application/json', body: JSON.stringify({ id: 'x'.repeat(BIG) }) });
    if (to.pathname.endsWith('/activity')) return route.fulfill({ status: 204 });
    const headers = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': '*' };
    const answer = to.pathname.endsWith('/flags') ? { paid: true, audience: 'published', status: 'draft' } : to.pathname.endsWith('/publish')
      ? { id: +ID, slug: 'my-post', is_published: true, status: 'published', post: { id: 1, title: PLANTED[0] }, [ID]: { body: PLANTED[1] } }
      : { id: +ID, draft_title: PLANTED[0], audience: 'everyone', handle: PLANTED[3], status: PLANTED[1] };
    return route.fulfill({ headers, contentType: 'application/json; charset=utf-8', body: JSON.stringify(answer) });
  });
  await page.goto(url);
  await page.evaluate((script) => {
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    (window as any).step = new AsyncFunction('job', script);
  }, STEPS);
}

let channels = 0;
const job = (over: object = {}) => ({
  channel: `moss-test-${++channels}`, domains: ['news.example'], id: ID, grace: 0, ms: 300,
  keys: ['is_published', 'status'], values: ['published', 'draft'], ...over,
});
type Job = ReturnType<typeof job>;
const step = (page: Page, name: string, j: Job): Promise<any> =>
  page.evaluate(async (j) => JSON.parse(await (window as any).step(j)), { ...j, step: name } as any);
/** moss's script in the page's own world, as the host evaluates it. */
const inject = (page: Page, j: Job) => page.evaluate(`${PAGE}(${JSON.stringify(j)})`);
async function start(page: Page, j = job()): Promise<Job> {
  expect(await step(page, 'watch-start', j)).toEqual({ open: true });
  await inject(page, j);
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

test('a page outside the declared domains is not watched', async ({ page }) => {
  await open(page, `https://evilnews.example/publish/post/${ID}`);
  const j = job();
  expect(await step(page, 'watch-start', j)).toEqual({ open: false });
  await inject(page, j);
  await post(page, `/api/v1/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
});

// Each script checks the domain itself: here moss's world is told to allow the page's.
test('the page script checks its own host', async ({ page }) => {
  await open(page, `https://evilnews.example/publish/post/${ID}`);
  const j = await start(page, job({ domains: ['evilnews.example'] })).catch(() => null);
  expect(j).not.toBeNull();
  await step(page, 'watch-stop', j!);
  const other = job({ domains: ['evilnews.example'] });
  expect(await step(page, 'watch-start', other)).toEqual({ open: true });
  await inject(page, { ...other, domains: ['news.example'] });
  expect(await page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)))).toBe(true);
});

test('a request to another site is not reported', async ({ page }) => {
  await open(page);
  const j = await start(page);
  await post(page, `https://metrics.example/api/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
});

test('the script does nothing in a document nobody listens in, nor after the stop', async ({ page }) => {
  await open(page);
  await inject(page, job());
  const native = () => page.evaluate(() => /native code/.test(Function.prototype.toString.call(window.fetch)));
  expect(await native()).toBe(true);

  // The document moved between the check and the script's arrival.
  const moved = job();
  expect(await step(page, 'watch-start', moved)).toEqual({ open: true });
  await open(page);
  await inject(page, moved);
  expect(await native()).toBe(true);

  const j = await start(page);
  expect(await native()).toBe(false);
  await step(page, 'watch-stop', j);
  expect(await native()).toBe(true);
  await post(page, `/api/v1/drafts/${ID}/publish`);
  expect(await writes(page, j)).toEqual([]);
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

test('a page away from the draft is not reported, and one that just left it is', async ({ page }) => {
  await open(page, 'https://www.news.example/home');
  const j = await start(page);
  await post(page, '/api/v1/settings');
  expect(await writes(page, j)).toEqual([]);
  // Neither read nor taken: the page can send a report without asking.
  const heard = (kind: string) => page.evaluate((type) => !document.dispatchEvent(new CustomEvent(type, { detail: '{}', cancelable: true })), j.channel + kind);
  expect([await heard('-ask'), await heard('-write')]).toEqual([false, false]);

  await open(page, 'https://www.news.example/home');
  const after = await start(page, job({ grace: 8000 }));
  await post(page, '/api/v1/settings');
  expect(await writes(page, after)).toHaveLength(1);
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
  await open(page);
  await page.evaluate(() => { (window as any).kept = window.fetch.bind(window); });
  const j = await start(page);
  const burst = await page.evaluate(([channel, id]) => {
    const write = JSON.stringify({ m: 'POST', h: 'www.news.example', p: `/${id}`, s: 200, i: [true, false, false, false], n: [], v: [] });
    return Array.from({ length: 50 }, () => document.dispatchEvent(new CustomEvent(`${channel}-write`, { detail: write, cancelable: true }))).filter((x) => !x).length;
  }, [j.channel, ID]);
  expect(burst).toBeLessThanOrEqual(20);
  expect(burst).toBeGreaterThanOrEqual(10);
  await page.evaluate(() => (window as any).kept('/api/v1/settings', { method: 'POST' }).then((r: Response) => r.text()));
  await expect.poll(async () => (await step(page, 'watch', j)).missed).toBe(1);
});
