#!/usr/bin/env node
// Slow-network contract: with nothing but the HTML document, the page is
// readable end to end and shows its sign-up; a press before the form's script
// arrives is held and sent once, and only with scripts off is JavaScript asked for.
import { execFileSync } from 'node:child_process';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const engines = await loadPlaywright();
const assert = (ok, message) => { if (!ok) throw new Error(message); };
const locales = ['', 'de/', 'zh-hans/', 'zh-hant/'];
const selectors = ['.scene h2', '.lede', '#beta', '#footer a'];
const fault = process.env.SLOW_NETWORK_FAULT === '1';
const installFault = (page) => page.addStyleTag({ content: ':is(html:not(.js), html[data-static]) #col { display:none } :is(html:not(.js), html[data-static]) #intro { min-height:0; padding-block:100px 32px } :is(html:not(.js), html[data-static]) #intro h1 { position:static } :is(html:not(.js), html[data-static]) .page { display:block; margin-top:0 } :is(html:not(.js), html[data-static]) .scene { min-height:0; padding:32px 0 } :is(html:not(.js), html[data-static]) #five { position:relative; min-height:100vh; opacity:1; pointer-events:auto; background:#101110 } :is(html:not(.js), html[data-static]) #five-in { width:min(900px, calc(100% - 40px)) }' });

async function visibleCopy(page, label) {
  return page.evaluate((selectors) => selectors.map((selector) => {
    const el = document.querySelector(selector), rect = el?.getBoundingClientRect(), cs = el && getComputedStyle(el);
    return { selector, visible: !!el && cs.visibility !== 'hidden' && cs.display !== 'none', top: rect?.top ?? 0, width: rect?.width ?? 0, height: rect?.height ?? 0, parent: el?.parentElement && [getComputedStyle(el.parentElement).display, getComputedStyle(el.parentElement).visibility] };
  }), selectors).then((rows) => {
    for (const row of rows) assert(row.visible && row.width > 0 && row.height > 0, `${label}: ${row.selector} is not readable: ${JSON.stringify(row)}`);
    return rows;
  });
}

async function htmlOnly(browser, locale) {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  await page.route('**/*', (route) => route.request().resourceType() === 'document' ? route.continue() : route.abort());
  await page.goto(new URL(locale, baseURL).href, { waitUntil: 'commit' });
  await page.waitForSelector('#c1 h2');
  await page.waitForFunction(() => document.querySelector('#c1 h2').getBoundingClientRect().width > 0, null, { timeout: 5000 });
  if (fault) await installFault(page);
  await visibleCopy(page, `${locale || 'en'} html-only`);
  // No script and no stylesheet have arrived: the browser alone opens the language menu.
  await page.locator('.language-picker button').tap({ timeout: 5000 });
  const menu = await page.evaluate(() => [...document.querySelectorAll('#editions:popover-open a')].map((a) => a.getAttribute('href')));
  assert(menu.length === 3 && menu.every((href) => href !== `/${locale}`), `${locale || 'en'} html-only: the language button does not open the other editions: ${JSON.stringify(menu)}`);
  await page.keyboard.press('Escape');
  const state = await page.evaluate(() => {
    const footer = document.querySelector('#footer').getBoundingClientRect();
    const close = document.querySelector('#five-headline').getBoundingClientRect();
    const shown = (el) => getComputedStyle(el).display !== 'none' && el.getBoundingClientRect().height > 0 && getComputedStyle(el).visibility === 'visible';
    const forms = [...document.querySelectorAll('.signup')];
    return { scrollable: document.documentElement.scrollHeight > innerHeight, footer: footer.height > 0, close: close.height > 0, forms: forms.filter(shown).length };
  });
  assert(state.scrollable && state.footer && state.close, `${locale || 'en'} html-only: page is not end-to-end scrollable: ${JSON.stringify(state)}`);
  assert(state.forms === 2, `${locale || 'en'} html-only: a sign-up form is hidden: ${JSON.stringify(state)}`);
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  assert(await page.evaluate(() => document.querySelector('#footer').getBoundingClientRect().top < innerHeight), `${locale || 'en'} html-only: footer cannot be reached`);
  await page.close();
}

// With scripts off entirely, a desktop reads the page as plain document flow:
// the close stands after the copy rather than pulled up over it, the way the
// live page pulls it up for the carry to scrub across.
async function noScript(browser, locale) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto(new URL(locale, baseURL).href);
  const overlap = await page.evaluate(() => Math.round(Math.max(...[...document.querySelectorAll('.scene')].map((s) => s.getBoundingClientRect().bottom)) - document.querySelector('#five').getBoundingClientRect().top));
  assert(overlap <= 1, `${locale || 'en'} with scripts off at 1440px: the close rides ${overlap}px up over the copy`);
  const signup = await page.evaluate(() => ({ forms: [...document.querySelectorAll('.signup')].filter((f) => f.getBoundingClientRect().height > 0).length, says: [...document.querySelectorAll('.opening-signup noscript p, #five-in > noscript p')].filter((p) => p.getBoundingClientRect().height > 0).length }));
  assert(signup.forms === 0 && signup.says === 1, `${locale || 'en'} with scripts off: the sign-up does not say it needs JavaScript: ${JSON.stringify(signup)}`);
  await context.close();
}

/** A press in the opening form while home/subscribe.js is on its way: held, then sent once; posted plainly if the file never comes. */
async function earlyPress(browser, locale, press, arrives = true) {
  const label = `${locale || 'en'}, ${press} before the form's script${arrives ? '' : ', which fails'}`;
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const posts = [], checks = [];
  let release;
  const held = new Promise((done) => { release = done; });
  await page.route('**/home/subscribe.js', async (route) => { await held; await (arrives ? route.continue() : route.abort()); });
  await page.route('https://api.mosspub.com/**', (route) => {
    const request = route.request();
    if (request.url().includes('/captcha/')) { checks.push(request.url()); return route.fulfill({ contentType: 'text/html', body: '<!doctype html>' }); }
    if (request.method() === 'POST' && request.url().endsWith('/subscribe')) posts.push({ type: request.headers()['content-type'], body: request.postData() });
    return arrives
      ? route.fulfill({ contentType: 'application/json', headers: { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*' }, body: '{"subscribed":true,"confirmationSent":true}' })
      : route.fulfill({ contentType: 'text/html', body: '<!doctype html><p id="sent">Sent' });
  });
  await page.goto(new URL(locale, baseURL).href, { waitUntil: 'commit' });
  const url = page.url(), email = page.locator('#beta-email'), state = () => page.locator('#beta-form').getAttribute('data-state');
  // A browser's autofill sets the value with an input event and never enters the field.
  if (press === 'autofill') await email.evaluate((field) => { field.value = 'reader@example.com'; field.dispatchEvent(new Event('input', { bubbles: true })); });
  else { await email.tap(); await email.fill('reader@example.com'); }
  const send = () => press === 'enter' ? email.press('Enter') : page.locator('#beta-form button').tap();
  await send();
  assert(await state() === 'loading', `${label}: the button does not answer the press`);
  await send();
  await page.waitForTimeout(HOLD_MS);
  const kept = { posts, url: page.url(), email: await email.inputValue() };
  assert(!posts.length && kept.url === url && kept.email === 'reader@example.com', `${label}: the press was not kept: ${JSON.stringify(kept)}`);
  release();
  if (arrives) {
    await page.waitForFunction(() => document.querySelector('#beta-form').dataset.state === 'success', null, { timeout: 10000 });
    const { email: sent, scope } = JSON.parse(posts[0].body);
    assert(posts.length === 1 && page.url() === url && sent === 'reader@example.com' && scope === (locale.startsWith('zh') ? locale.slice(0, -1) : ''), `${label}: sent ${JSON.stringify(posts)}`);
    // Enter leaves the reader in the field, which the script never sees them enter.
    if (press === 'enter') await page.waitForFunction(() => document.querySelector('iframe[src*="/captcha/watch/"]'), null, { timeout: 10000 }).catch(() => { throw new Error(`${label}: the bot check did not start for a field already entered`); });
  } else {
    await page.waitForSelector('#sent', { timeout: 10000 });
    assert(posts.length === 1 && new URLSearchParams(posts[0].body).get('email') === 'reader@example.com', `${label}: the browser did not post it: ${JSON.stringify(posts)}`);
  }
  await page.close();
}
const HOLD_MS = 5000;

/** Download pressed while the scene script is on its way: the page still ends at the downloads, with the first one focused. */
async function earlyDownload(browser, viewport) {
  const page = await browser.newPage({ viewport });
  let release;
  const held = new Promise((done) => { release = done; });
  await page.route('**/home/scene.js', async (route) => { await held; await route.continue(); });
  await page.goto(baseURL, { waitUntil: 'commit' });
  await page.waitForFunction(() => document.documentElement.dataset.landingWired === 'true');
  await page.evaluate(() => document.querySelector('a[href="#downloads"]').click());
  release();
  await page.waitForFunction(() => {
    const link = document.activeElement, box = link?.getBoundingClientRect();
    return link?.closest('#downloads') && window.mossLanding && box.top >= 0 && box.bottom <= innerHeight;
  }, null, { timeout: 15000 }).catch(() => { throw new Error('Download pressed before the scene: the page does not end at the downloads with one focused'); });
  await page.close();
}

/** The language button has its final look before editions.js, which changes neither its box nor where its menu opens. */
async function languageButton(browser, locale) {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  let release;
  const held = new Promise((done) => { release = done; });
  await page.route('**/home/editions.js', async (route) => { await held; await route.continue(); });
  await page.goto(new URL(locale, baseURL).href, { waitUntil: 'commit' });
  const boxes = async () => {
    const button = page.locator('.language-picker .edition-button');
    await button.tap({ timeout: 5000 });
    const box = await page.evaluate(() => ['.language-picker .edition-button', '#editions:popover-open'].map((s) => { const r = document.querySelector(s)?.getBoundingClientRect(); return r && [r.x, r.y, r.width, r.height].map(Math.round); }));
    await button.tap();
    return box;
  };
  await page.waitForFunction(() => document.querySelector('.language-picker') && [...document.styleSheets].some((sheet) => sheet.href?.endsWith('/editions.css')));
  const before = await boxes();
  release();
  await page.waitForLoadState('load');
  const after = await boxes();
  assert(before[0][2] === 36 && JSON.stringify(before[0]) === JSON.stringify(after[0]), `${locale || 'en'}: the language button changes shape when its script arrives: ${JSON.stringify({ before, after })}`);
  assert(before[1].every((n, i) => Math.abs(n - after[1][i]) <= 2), `${locale || 'en'}: the menu opens elsewhere before its script: ${JSON.stringify({ before, after })}`);
  await page.close();
}

/** A browser without popover (older Android web views): the plain links, no dead button. Both engines here have it, so it is taken away. */
async function noPopover(browser, locale, width) {
  const label = `${locale || 'en'} at ${width}px without popover`;
  const page = await browser.newPage({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true });
  await page.addInitScript(() => { delete HTMLElement.prototype.popover; });
  const rewrite = (from, to) => async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(from, to) });
  };
  await page.route(new URL(locale, baseURL).href, rewrite(/ popover(target)?="[^"]*"/g, ''));
  await page.route('**/home/editions.css', rewrite('selector(:popover-open)', 'selector(:unsupported-here)'));
  await page.goto(new URL(locale, baseURL).href);
  const seen = await page.evaluate(() => {
    const brand = document.querySelector('.brand').getBoundingClientRect();
    return {
      button: document.querySelector('.edition-button').getBoundingClientRect().width,
      links: [...document.querySelectorAll('#editions a')].map((a) => { const r = a.getBoundingClientRect(); return r.width > 0 && r.left >= brand.right && r.right <= innerWidth && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === a; }),
    };
  });
  assert(!seen.button && seen.links.length === 3 && seen.links.every(Boolean), `${label}: the languages are not plain usable links: ${JSON.stringify(seen)}`);
  await page.close();
}

/** A phone has the window at its final place and a picture of its plates before scene.js, which moves neither and draws the same plates. */
async function stillPicture(browser, locale, width) {
  const label = `${locale || 'en'} at ${width}px`;
  const open = async (arrives) => {
    const page = await browser.newPage({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true });
    if (!arrives) await page.route('**/home/scene.js', (route) => route.abort());
    await page.goto(new URL(locale, baseURL).href);
    return page;
  };
  const boxes = (page) => page.evaluate(() => ['#box', '#c1 h2'].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round); }));
  // Left of the window only: what stands in the window is the editor's, which arrives later.
  const shot = async (page) => {
    // The window covers most of the plates, and is not part of the still.
    const clip = await page.evaluate(() => {
      const box = document.querySelector('#box'), { y, height } = box.getBoundingClientRect();
      box.style.visibility = 'hidden';
      return { x: 0, y, width: innerWidth, height };
    });
    return (await page.screenshot({ clip, animations: 'disabled' })).toString('base64');
  };
  // scene.js never arrives here: what stands is what a reader has while it is on its way.
  let page = await open(false);
  assert(await page.evaluate(() => document.querySelector('#still img')?.naturalWidth > 1), `${label}: no picture without scene.js`);
  const before = await boxes(page), still = await shot(page);
  assert(before[0][0] + before[0][2] <= width, `${label}: the window is cut off before scene.js: ${JSON.stringify(before[0])}`);
  await page.close();
  page = await open(true);
  await page.waitForFunction(() => window.__state?.().ready && !document.querySelector('#still'), null, { timeout: 60000 });
  await page.waitForTimeout(800);
  const after = await boxes(page), live = await shot(page);
  assert(JSON.stringify(before) === JSON.stringify(after), `${label}: scene.js moves the page: ${JSON.stringify({ before, after })}`);
  // The share of pixels that differ, both shrunk fourfold so that resampling and compression average out.
  const changed = await page.evaluate(async ([a, b]) => {
    const read = async (data) => {
      const image = new Image(); image.src = `data:image/png;base64,${data}`; await image.decode();
      const width = Math.round(image.width / 4), height = Math.round(image.height / 4);
      const g = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
      g.imageSmoothingQuality = 'high';
      g.drawImage(image, 0, 0, width, height);
      return g.getImageData(0, 0, width, height).data;
    };
    const [x, y] = [await read(a), await read(b)];
    let n = 0;
    for (let i = 0; i < x.length; i += 4) if (Math.abs(x[i] - y[i]) + Math.abs(x[i + 1] - y[i + 1]) + Math.abs(x[i + 2] - y[i + 2]) > 90) n++;
    return n / (x.length / 4);
  }, [still, live]);
  assert(changed < STILL_DRIFT, `${label}: the still is not the plates that replace it (${(changed * 100).toFixed(1)}% of pixels differ); redraw it with scripts/build-landing-stills.mjs`);
  await page.close();
  return changed;
}
const STILL_DRIFT = .06;

/** The demos can be ready long before the plates are. */
async function stillStays(browser) {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  await page.route('**/plates/**', () => {});
  await page.addInitScript(() => {
    new MutationObserver(() => { if (document.querySelector('#stage.morphing #still')) window.__covered = true; })
      .observe(document, { subtree: true, attributes: true, attributeFilter: ['class'] });
    // A print is serialised on its way to the canvas.
    const serialise = XMLSerializer.prototype.serializeToString;
    XMLSerializer.prototype.serializeToString = function (node) {
      if (node.querySelector?.('#stage')) { window.__printed = true; if (node.querySelector('#still')) window.__stillPrinted = true; }
      return serialise.call(this, node);
    };
  });
  await page.goto(baseURL, { waitUntil: 'commit' });
  await page.waitForFunction(() => document.documentElement?.dataset.ready, null, { timeout: 60000 });
  await page.waitForTimeout(3000);
  assert(await page.evaluate(() => window.__printed && !window.__stillPrinted), 'the first print holds the phone\'s picture, or was never taken');
  assert(await page.evaluate(() => !window.__covered && document.querySelector('#still img').getClientRects().length > 0), 'the phone\'s picture is taken away before the plates have theirs');
  await page.close();
}

/** A page and its files are cached apart, so for a while after a publish either can be the older one. */
const BEFORE = 'c1055d677a50e52e6e0d0cf58e504e85284656c2';
const repo = new URL('..', import.meta.url);
const before = (path) => execFileSync('git', ['show', `${BEFORE}:site/${path}`], { cwd: repo, encoding: 'utf8', maxBuffer: 1e7 });
const SCRIPTS_AND_STYLES = { 'home/scene.js': 'text/javascript', 'home/editions.js': 'text/javascript', 'home/editions.css': 'text/css', 'home/opening.css': 'text/css' };

async function mixedVersions(browser, width, oldPage) {
  const label = `${width}px, ${oldPage ? 'the older page with these files' : 'this page with the older files'}`;
  const page = await browser.newPage(width < 900 ? { viewport: { width, height: 844 }, isMobile: true, hasTouch: true } : { viewport: { width, height: 800 } });
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  if (oldPage) await page.route(baseURL, (route) => route.fulfill({ contentType: 'text/html', body: before('index.html') }));
  else for (const [path, contentType] of Object.entries(SCRIPTS_AND_STYLES)) await page.route(`**/${path}`, (route) => route.fulfill({ contentType, body: before(path) }));
  await page.goto(baseURL);
  await page.waitForFunction(() => window.__state?.().ready, null, { timeout: 30000 }).catch(() => { throw new Error(`${label}: the scene never starts: ${errors.join('; ')}`); });
  // The scene warms its neighbours by standing in them for a moment, which hides these plates.
  await page.waitForFunction(() => !document.querySelector('#still img')?.getClientRects().length
    && [...document.querySelectorAll('.plate')].some((el) => getComputedStyle(el).visibility === 'visible'), null, { timeout: 30000 }).catch(() => {});
  const seen = await page.evaluate(() => {
    const shown = (s) => [...document.querySelectorAll(s)].filter((el) => el.getClientRects().length && getComputedStyle(el).visibility === 'visible').length;
    return { buttons: shown('.edition-button'), panels: document.querySelectorAll('#editions').length, links: document.querySelectorAll('.language-picker a').length, still: shown('#still img'), plates: shown('.plate') };
  });
  assert(!errors.length && seen.buttons === 1 && seen.panels === 1 && seen.links === 3 && !seen.still && seen.plates > 0, `${label}: ${JSON.stringify({ ...seen, errors })}`);
  await page.close();
}

/** fitPhone is written into each homepage. */
async function onePhoneFit(browser) {
  const page = await browser.newPage();
  const copies = [];
  for (const locale of locales) copies.push((await (await page.request.get(new URL(locale, baseURL).href)).text()).match(/const fitPhone = [^]*?\nfitPhone\(\);/)?.[0]);
  assert(copies[0] && copies.every((copy) => copy === copies[0]), 'the four homepages do not size a phone\'s picture alike');
  await page.close();
}

for (const [name, type] of [['chromium', engines.chromium], ['webkit', engines.webkit]]) {
  const browser = await type.launch();
  try {
    for (const locale of locales) { await htmlOnly(browser, locale); await noScript(browser, locale); await languageButton(browser, locale); await noPopover(browser, locale, 390); await noPopover(browser, locale, 320); }
    await onePhoneFit(browser);
    await stillStays(browser);
    for (const width of [390, 1280]) for (const oldPage of [true, false]) await mixedVersions(browser, width, oldPage);
    for (const [locale, width] of [['', 320], ['de/', 390], ['zh-hans/', 390], ['zh-hant/', 430]]) console.log(`${name} ${locale || 'en'} ${width}px: still vs plates ${(await stillPicture(browser, locale, width) * 100).toFixed(2)}%`);
    await Promise.all([...['tap', 'enter', 'autofill'].map((press) => earlyPress(browser, '', press)), earlyPress(browser, 'zh-hant/', 'tap'), earlyPress(browser, '', 'tap', false), earlyDownload(browser, { width: 390, height: 844 }), earlyDownload(browser, { width: 1280, height: 800 })]);
    console.log(`${name}: slow-network checks passed for ${locales.length} locales, with scripts off on a desktop, and for a sign-up or Download press before its script`);
  } finally { await browser.close(); }
}
await close();
