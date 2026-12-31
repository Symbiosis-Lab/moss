#!/usr/bin/env node
import { pathToFileURL } from 'node:url';
import { readFile } from 'node:fs/promises';
const name = process.env.PLAYWRIGHT_MODULE || 'playwright';
const { chromium, webkit } = await import(name.startsWith('/') ? pathToFileURL(name).href : name);
const url = process.argv[2];
if (!url) throw Error('Usage: check-landing-readiness.mjs <url>');
for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true });
    if (process.env.LANDING_HTML_OVERRIDE) {
      const body = await readFile(process.env.LANDING_HTML_OVERRIDE, 'utf8');
      await page.route(url, route => route.fulfill({ contentType: 'text/html', body }));
    }
    await page.goto(url);
    await page.waitForFunction(() => window.__state?.().ready);
    await page.evaluate(() => {
      const watch = window.__picture = { missing: 0, list: 0, card: 0, over: 0 };
      const look = () => {
        const doc = document.getElementById('ed')?.contentDocument, box = (sel) => doc?.querySelector(sel)?.getBoundingClientRect();
        if (doc?.querySelector('[data-tile="missing"]')) watch.missing++;
        const list = box('.cm-tooltip-autocomplete > ul'), card = box('.cm-completionInfo');
        if (list?.width) watch.list++;
        if (list?.width && card?.width && card.top > -1000) {
          watch.card++;
          if (card.left < list.right - 1 && card.right > list.left + 1 && card.top < list.bottom - 1 && card.bottom > list.top + 1) watch.over++;
        }
        requestAnimationFrame(look);
      };
      look();
    });
    // The app's editor hides its path while someone types. In this picture the path stays.
    const editor = () => page.evaluate(() => {
      const { contentDocument: doc, contentWindow: win } = document.getElementById('ed');
      return { typing: doc.documentElement.classList.contains('landing-playback'), faded: !!doc.querySelector('.nav-bc-strip.moss-quiet-chrome-faded'), path: win.getComputedStyle(doc.querySelector('.nav-bc-strip')).opacity };
    });
    await page.waitForFunction(() => document.getElementById('ed').contentWindow.__editor.text.length > 20, null, { timeout: 30000 });
    const typing = await editor();
    if (!typing.typing || !typing.faded || typing.path !== '1') throw Error(`${engine.name()}: the editor's path went while the page typed: ${JSON.stringify(typing)}`);
    await page.waitForFunction(() => !document.getElementById('ed').contentDocument.documentElement.classList.contains('landing-playback'), null, { timeout: 60000 });
    const resting = await editor();
    // The thumbnail is drawn a moment after the name is in; the page then rests for 2.6 s.
    await page.waitForFunction(() => document.getElementById('ed').contentDocument.querySelector('.cm-tile[data-tile="picture"][data-tile-img]'), null, { timeout: 2000 }).catch(() => {});
    const picture = await page.evaluate(() => {
      const { contentDocument: doc, contentWindow: win } = document.getElementById('ed');
      return { ...window.__picture, text: win.__editor.text.trimEnd().split('\n').at(-1), tile: doc.querySelector('.cm-tile[data-tile="picture"]')?.hasAttribute('data-tile-img') ?? false };
    });
    if (picture.text !== '![[Newton.jpg]]' || !picture.tile || !picture.list || !picture.card || picture.missing || picture.over) throw Error(`${engine.name()}: the picture under the verse was not added as a reader would add it: ${JSON.stringify(picture)}`);
    console.log(`${engine.name()}: a picture is picked from the list and shows in the margin, and no name is called missing on the way`);
    if (resting.path !== '1') throw Error(`${engine.name()}: the editor's path was gone after the page had typed: ${JSON.stringify(resting)}`);
    console.log(`${engine.name()}: the editor keeps its path while the page types and after`);
    await page.evaluate(() => scrollTo(0, __restY(2)));
    await page.waitForFunction(() => __state().shown === 2 && !__state().running, null, { timeout: 30000 });
    // A cold jump can reach the creative scene before its next print exists.
    await page.evaluate(() => { __onHand[3] = null; scrollTo(0, __restY(3)); });
    await page.waitForFunction(() => __state().shown === 3 && !__state().running, null, { timeout: 15000 });
    console.log(`${engine.name()}: missing next print recovered without another gesture`);
    await page.close();
    for (const javaScriptEnabled of [true, false]) {
      const fallback = await browser.newPage({ javaScriptEnabled, viewport: { width: 390, height: 844 } });
      if (javaScriptEnabled) { await fallback.clock.install(); await fallback.route('**/ui/app-editor.html*', route => route.abort()); }
      await fallback.goto(url);
      if (javaScriptEnabled) await fallback.clock.fastForward(60000);
      if (javaScriptEnabled) await fallback.waitForSelector('html[data-static="1"]', { timeout: 15000 });
      const usable = await fallback.evaluate(() => {
        const closing = document.querySelector('#five');
        return getComputedStyle(closing).opacity === '1' && !closing.inert && getComputedStyle(document.querySelector('.page')).display !== 'none';
      });
      if (!usable) throw Error('Static landing content is hidden');
      const film = await fallback.evaluate(() => { scrollTo(0, 0); return document.querySelector('#closing-film').getBoundingClientRect().top - innerHeight; });
      if (film < 0) throw Error(`${engine.name()}: the closing film covers the first screen of the static page`);
      console.log(`${engine.name()}: ${javaScriptEnabled ? 'failed demo' : 'no JavaScript'} leaves copy and downloads readable`);
      await fallback.close();
    }
    // On a slow line the demo takes a while: the page waits for it.
    const slow = await browser.newPage({ viewport: { width: 390, height: 844 } });
    await slow.route('**/ui/app-editor.html*', async route => { await new Promise(done => setTimeout(done, 13000)); await route.continue(); });
    await slow.goto(url, { waitUntil: 'commit' });
    await slow.waitForFunction(() => document.documentElement.dataset.static || window.__state?.().ready, null, { timeout: 40000 });
    if (await slow.evaluate(() => document.documentElement.dataset.static)) throw Error(`${engine.name()}: a slow demo was given up on`);
    console.log(`${engine.name()}: a slow demo still starts`);
    await slow.close();
  } finally { await browser.close(); }
}
