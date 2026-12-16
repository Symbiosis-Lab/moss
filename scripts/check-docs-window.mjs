// Run against a built folder (DOCS_BUILD) or a staging URL passed as the first argument.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';
import scene from '../site/home/ui/demo/scenes/write-and-preview.json' with { type: 'json' };

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });

async function followPlay(page, poster, lang) {
  const marker = page.locator('p > moss-demo-marker[name="write-and-preview"]:last-child button');
  assert.equal(await marker.count(), 1);
  const button = await marker.boundingBox();
  await page.mouse.click(button.x + button.width / 2, button.y + button.height / 2);
  await page.waitForSelector('figure[data-phase="playing"]', { timeout: 3000 });
  await poster.locator('iframe').waitFor({ timeout: 45000 });
  assert.equal(page.context().pages().length, 1);
  const pointer = poster.locator('.moss-demo__pointer');
  if (!await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches)) {
    await pointer.locator('.moss-demo__pointer-ring').waitFor({ state: 'visible', timeout: 60000 });
    for (const selector of ['.cm-plus--open', '.cm-plus--pressed', '[data-name="callout"].is-active', '.cm-tooltip-autocomplete li.is-active']) {
      await page.waitForFunction(selector => {
        const win = document.querySelector('figure[data-phase] iframe').contentWindow;
        const doc = win.__docsWindow.editorFrame.contentDocument;
        const el = doc.querySelector(selector);
        return el && doc.defaultView.getComputedStyle(el).backgroundColor !== 'rgba(0, 0, 0, 0)';
      }, selector, { timeout: 20000 });
      if (process.env.DOCS_SHOTS && selector.includes('callout')) {
        const engine = page.context().browser().browserType().name();
        await page.screenshot({ path: process.env.DOCS_SHOTS + '/hover-' + engine + '-' + lang + '.png' });
      }
    }
  }
  // Keep the last build available for diagnosis.
  const outcome = await page.waitForFunction(() => {
    const figure = document.querySelector('figure[data-phase]');
    const win = figure?.querySelector('iframe')?.contentWindow;
    const phase = figure?.dataset.phase;
    if (win?.__playground) {
      const { editorFrame, previewFrame } = win.__docsWindow;
      window.lastDemoBuild = {
        build: win.__playground.builds.at(-1),
        editor: editorFrame.contentWindow.__editor?.text.slice(-100),
        preview: previewFrame.contentDocument?.body?.innerText.slice(-100),
      };
    }
    return ['ended', 'error', 'stopped'].includes(phase) && { phase, last: window.lastDemoBuild };
  }, null, { timeout: 90000, polling: 500 });
  const { phase, last } = await outcome.jsonValue();
  assert.equal(phase, 'ended', JSON.stringify(last));
  assert(await pointer.isHidden());
  const demo = await poster.locator('iframe').elementHandle().then(el => el.contentFrame());
  const result = await demo.evaluate(() => {
    const { editorFrame, previewFrame } = window.__docsWindow;
    const { builds } = window.__playground;
    return {
      pages: builds.at(-1)?.pages, isolated: crossOriginIsolated,
      source: editorFrame.contentWindow.__editor.text,
      preview: previewFrame.contentDocument.body.innerText,
      links: [...previewFrame.contentDocument.links].filter(a => {
        const rect = a.getBoundingClientRect();
        return rect.top >= 0 && rect.bottom <= previewFrame.clientHeight;
      }).map(a => a.innerText),
    };
  });
  assert(result.isolated && result.pages >= 2, 'The sample folder must build both pages');
  const [intro, note, link] = scene.steps.filter(step => step.write).map(step => step.write.text[lang]);
  const heading = intro.trim().split('\n')[0].slice(3);
  const title = link.split('[[')[1];
  for (const value of [heading, note, title]) assert(result.preview.includes(value), value);
  assert(result.links.includes(title), 'Expected ' + title + ' on screen, saw ' + result.links.join(', '));
  const samples = await demo.evaluate(async () => (await fetch('./samples.json')).json());
  const body = samples[lang].replace(/^---\n[\s\S]*?\n---\n\n/, '');
  assert.equal(result.source, body + intro + '> [!note] ' + note + link + ']]');
}

async function check(browser, engine, lang, phone, colorScheme) {
  const width = phone ? 390 : 1440;
  const page = await browser.newPage({
    colorScheme, viewport: { width, height: 844 }, isMobile: phone, hasTouch: phone,
  });
  const requests = [];
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', msg => {
    if (msg.type() === 'error') console.error(engine, lang, msg.text().slice(0, 320));
  });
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
    await caption.waitFor({ state: 'attached', timeout: 10000 });
    if (!phone) await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
    await page.evaluate(() => document.fonts.ready);
    await poster.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
    if (!phone) {
      const box = await poster.boundingBox();
      assert(box.height >= 640 && box.height <= 844, 'The desktop window should fill the space below Play');
      // Leave the inline marker below the returning header, with the entire window visible.
      await page.evaluate(top => scrollBy({ top: top - 140, behavior: 'instant' }), box.y);
      const positioned = await poster.boundingBox();
      assert(positioned.y + positioned.height <= 844);
    }
    const before = await page.evaluate(() => scrollY);
    if (phone) await poster.locator('img').evaluate(img => img.decode());
    else {
      assert(!await poster.locator('img').isVisible(), 'Desktop must open directly into the editor');
      assert(await poster.evaluate(el => {
        const win = el.querySelector('iframe').contentWindow;
        const style = getComputedStyle(el);
        return style.borderTopWidth === '1px' && style.borderRadius === '12px' &&
          win.__playground.builds.at(-1).pages && win.__docsWindow.editorFrame.contentWindow.__editor.path;
      }));
      const editor = poster.frameLocator('iframe').frameLocator('#moss-docs-editor').locator('.cm-content');
      // Clicking the entire virtual document makes WebKit scroll the host to its centre.
      const line = await editor.locator('.cm-line').first().boundingBox();
      await page.mouse.click(line.x + 6, line.y + line.height / 2);
      await page.keyboard.type('hello');
      await page.waitForFunction(() => {
        const win = document.querySelector('figure[data-phase] iframe').contentWindow;
        return win.__docsWindow.editorFrame.contentWindow.__editor.text.includes('hello');
      });
    }
    await page.waitForTimeout(1000);
    assert(Math.abs(await page.evaluate(() => scrollY) - before) < 2, label + ' scroll jump');
    assert.equal(await poster.locator('iframe').count(), phone ? 0 : 1);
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
    } else {
      assert(await page.locator('p > moss-demo-marker button').isVisible());
      if (colorScheme === 'light') await followPlay(page, poster, lang);
      const after = await page.evaluate(() => scrollY);
      assert(Math.abs(after - before) < 2, label + ' moved on play ' + before + ' → ' + after);
    }
    if (process.env.DOCS_SHOTS) await poster.screenshot({ path: process.env.DOCS_SHOTS + '/' + label + '.png' });
    console.log(label, await poster.getAttribute('data-phase'));
  } finally {
    await page.close();
  }
}

try {
  for (const engine of process.env.ENGINE ? [process.env.ENGINE] : ['chromium', 'webkit']) {
    const browser = await engines[engine].launch();
    try {
      const languages = ['en', 'zh-hans', 'zh-hant'];
      for (let i = 0; i < Number(process.env.RUNS ?? 3); i++) {
        const lang = languages[i % languages.length];
        for (const color of i < 3 ? ['light', 'dark'] : ['light']) {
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
