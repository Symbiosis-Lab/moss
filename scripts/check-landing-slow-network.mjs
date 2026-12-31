#!/usr/bin/env node
// Slow-network contract: with nothing but the HTML document, the page is
// readable end to end and shows its sign-up; a press before the form's script
// arrives is held and sent once, the opening does not move when the scene arrives,
// and only with scripts off is JavaScript asked for.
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
    if (press === 'enter') await page.waitForFunction(() => document.querySelector('iframe[src*="/captcha/?quiet=1&early="]'), null, { timeout: 10000 }).catch(() => { throw new Error(`${label}: the bot check did not start for a field already entered`); });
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

/** On a phone the opening has its height before the scene script, which then measures the pictures, and keeps it. */
async function steadyOpening(browser, width) {
  const page = await browser.newPage({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true });
  let release;
  const held = new Promise((done) => { release = done; });
  await page.route('**/home/scene.js', async (route) => { await held; await route.continue(); });
  await page.goto(baseURL, { waitUntil: 'commit' });
  // Not fonts.ready, which waits for the whole document and so for the script held back here.
  await page.waitForFunction(() => document.documentElement.dataset.landingWired === 'true' && document.fonts.status === 'loaded' && [...document.styleSheets].some((sheet) => sheet.href?.includes('/home/opening')));
  const opening = () => page.evaluate(() => {
    const intro = document.querySelector('#intro');
    return { height: intro.getBoundingClientRect().height, least: parseFloat(getComputedStyle(intro).minHeight), form: document.querySelector('.opening-signup').getBoundingClientRect().top + scrollY };
  });
  const before = await opening();
  release();
  await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--mobile-vis-h'), null, { timeout: 15000 });
  const after = await opening();
  // Taller than its least height, the opening would not show a difference between the two sums.
  assert(Math.abs(before.height - before.least) < 1, `${width}px wide: the opening's content sets its height, not the pictures': ${JSON.stringify(before)}`);
  assert(Math.abs(after.height - before.height) < 1 && Math.abs(after.form - before.form) < 1, `${width}px wide: the opening moves when the scene script arrives: ${JSON.stringify({ before, after })}`);
  await page.close();
}

for (const [name, type] of [['chromium', engines.chromium], ['webkit', engines.webkit]]) {
  const browser = await type.launch();
  try {
    for (const locale of locales) { await htmlOnly(browser, locale); await noScript(browser, locale); }
    await Promise.all([...['tap', 'enter', 'autofill'].map((press) => earlyPress(browser, '', press)), earlyPress(browser, 'zh-hant/', 'tap'), earlyPress(browser, '', 'tap', false), earlyDownload(browser, { width: 390, height: 844 }), earlyDownload(browser, { width: 1280, height: 800 })]);
    await Promise.all([320, 390, 600].map((width) => steadyOpening(browser, width)));
    console.log(`${name}: slow-network checks passed for ${locales.length} locales, with scripts off on a desktop, for a sign-up or Download press before its script, and for an opening that stays put`);
  } finally { await browser.close(); }
}
await close();
