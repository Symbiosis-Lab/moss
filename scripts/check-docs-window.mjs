// Run against a built folder (DOCS_BUILD) or a staging URL passed as the first argument.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';
import scene from '../site/home/ui/demo/scenes/write-and-preview.json' with { type: 'json' };

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });

// Exercise the link as a reader does. The new tab reloads once to acquire isolation.
async function followPlay(page, link, lang) {
  const [demo] = await Promise.all([page.context().waitForEvent('page'), link.click()]);
  try {
    await demo.waitForFunction(() => ['ended', 'error', 'stopped'].includes(window.__playground?.scene), null, { timeout: 90000 });
    const result = await demo.evaluate(() => {
      const { editorFrame, previewFrame } = window.__docsWindow;
      const { scene, sceneError, builds } = window.__playground;
      return {
        scene, sceneError, pages: builds.at(-1)?.pages, isolated: crossOriginIsolated,
        source: editorFrame.contentWindow.__editor.text,
        preview: previewFrame.contentDocument.body.innerText,
        links: [...previewFrame.contentDocument.links].filter(a => {
          const rect = a.getBoundingClientRect();
          return rect.top >= 0 && rect.bottom <= previewFrame.clientHeight;
        }).map(a => a.innerText),
      };
    });
    assert.equal(result.scene, 'ended', result.sceneError);
    assert(result.isolated && result.pages >= 2, 'The sample folder must build both pages');
    const [intro, note, link] = scene.steps.filter(step => step.write).map(step => step.write.text[lang]);
    const heading = intro.trim().split('\n')[0].slice(3);
    const title = link.split('[[')[1];
    for (const value of [heading, note, title]) assert(result.preview.includes(value), value);
    assert(result.links.includes(title), 'Expected ' + title + ' on screen, saw ' + result.links.join(', '));
    const parts = ['## ' + heading, '[!note]', note, '[[' + title + ']]'];
    let position = -1;
    for (const part of parts) {
      position = result.source.indexOf(part, position + 1);
      assert(position >= 0, 'Missing or out of order: ' + part);
    }
  } finally {
    await demo.close();
  }
}

async function check(browser, engine, lang, phone, colorScheme) {
  const width = phone ? 390 : 1440;
  const page = await browser.newPage({
    colorScheme, viewport: { width, height: 844 }, isMobile: phone, hasTouch: phone,
  });
  const requests = [];
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => {
    if (/playground\/|\.wasm|app-window\.html/.test(request.url())) requests.push(request.url());
  });
  const path = (lang === 'en' ? '' : lang + '/') + 'docs/your-folder/how-moss-works/';
  const label = [engine, lang, width, colorScheme].join('-');
  try {
    const response = await page.goto(site.baseURL + path, { waitUntil: 'domcontentloaded' });
    assert.equal(response.status(), 200, label);
    const poster = page.locator('figure:has(img[src*="/write-and-preview."])');
    const caption = poster.locator('figcaption');
    await caption.waitFor({ timeout: 10000 });
    await page.evaluate(() => document.fonts.ready);
    await poster.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
    await poster.locator('img').evaluate(img => img.decode());
    const before = await page.evaluate(() => scrollY);
    await page.waitForTimeout(1000);
    assert(Math.abs(await page.evaluate(() => scrollY) - before) < 2, label + ' scroll jump');
    assert.equal(await poster.locator('iframe').count(), 0);
    assert.deepEqual(requests, []);
    assert.deepEqual(errors, []);
    if (phone) {
      assert.equal(await caption.locator('a').count(), 0);
      assert.equal(await caption.locator('button').count(), 1);
      assert(await poster.evaluate(el => el.hasAttribute('data-phone')));
      await page.evaluate(() => Object.defineProperty(navigator, 'share', { value: ({ url }) => window.shared = url }));
      await caption.locator('button').click();
      const shared = new URL(await page.evaluate(() => window.shared));
      assert.equal(shared.pathname, '/' + path);
      assert.equal(decodeURIComponent(shared.hash.slice(1)), await poster.evaluate(el => el.previousElementSibling.previousElementSibling.id));
      assert.deepEqual(requests, []);
    } else if (!await page.evaluate(() => crossOriginIsolated)) {
      const link = caption.locator('a[target="_blank"]');
      const url = new URL(await link.evaluate(a => a.href));
      assert.equal(url.origin, new URL(site.baseURL).origin);
      assert.equal(url.pathname, '/docs/playground/');
      assert.equal(url.searchParams.get('lang'), lang);
      assert.equal(url.searchParams.get('scene'), 'write-and-preview');
      if (colorScheme === 'light') await followPlay(page, link, lang);
      assert(Math.abs(await page.evaluate(() => scrollY) - before) < 2, label + ' moved on play');
    }
    if (process.env.DOCS_SHOTS) await poster.screenshot({ path: process.env.DOCS_SHOTS + '/' + label + '.png' });
    console.log(label, await caption.innerText());
  } finally {
    await page.close();
  }
}

try {
  for (const engine of ['chromium', 'webkit']) {
    const browser = await engines[engine].launch();
    try {
      for (const lang of ['en', 'zh-hans', 'zh-hant']) {
        for (const color of ['light', 'dark']) {
          await Promise.all([true, false].map(phone => check(browser, engine, lang, phone, color)));
        }
      }
    } finally {
      await browser.close();
    }
  }
} finally {
  await site.close();
}
