// Run against a built folder (DOCS_BUILD) or a staging URL passed as the first argument.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';
import arrange from '../site/home/ui/demo/scenes/arrange.json' with { type: 'json' };
import scene from '../site/home/ui/demo/scenes/insert-page.json' with { type: 'json' };

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });

async function followPlay(page, poster, lang, name) {
  const marker = page.locator(`moss-demo-marker[name="${name}"] button`);
  const button = await marker.boundingBox();
  const em = await marker.evaluate(el => parseFloat(getComputedStyle(el.closest('p')).fontSize));
  assert(Math.abs(button.width - em * .85) < .1 && button.width === button.height, 'Play scales with the sentence');
  assert.equal(await marker.locator('svg[aria-hidden="true"]').count(), 1);
  await page.mouse.click(button.x + button.width / 2, button.y + button.height / 2);
  await page.waitForSelector('figure[data-phase="playing"]', { timeout: 3000 });
  assert.equal(page.context().pages().length, 1);
  const pointer = poster.locator('.moss-demo__pointer');
  const shell = poster.frameLocator('iframe');
  const editor = shell.frameLocator('#moss-docs-editor');
  const preview = shell.frameLocator('#moss-preview-iframe');
  if (!await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches)) {
    if (name === 'arrange') {
      await editor.locator('.cm-grip-lifted').first().waitFor({ timeout: 60000 });
    } else if (name === 'insert-page') {
      await editor.locator('.cm-slash-menu [data-name="page"].is-active').waitFor({ timeout: 60000 });
      assert(await editor.locator('.cm-slash-menu [data-name="media"]').isVisible());
      await editor.locator('.cm-tooltip-autocomplete').waitFor();
      const key = await page.evaluate(() => /mac/i.test(navigator.userAgentData?.platform || navigator.platform) ? '⌘' : 'Ctrl');
      await poster.locator(`.moss-demo__pointer[data-key="${key}"]`).waitFor({ timeout: 40000 });
    } else {
      await editor.locator('.seg.bc[data-path=""][aria-expanded="true"]').waitFor({ timeout: 60000 });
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
      path: editorFrame.contentWindow.__editor.path,
    };
  });
  assert(result.isolated);
  if (name === 'arrange') {
    const [first, second] = arrange.steps[0].write.text[lang].split('## ').slice(1).map(block => block.split('\n')[0]);
    assert.deepEqual((await preview.locator('h2').allTextContents()).slice(-2), [second, first]);
    assert(await preview.locator('strong').last().isVisible());
    return;
  }
  assert.equal(result.pages, 2);
  if (name === 'write-and-preview') {
    assert.notEqual(result.path, 'index.md');
    assert(result.preview.includes(result.source.trim().split('\n').at(-1)), JSON.stringify(result));
    assert(await shell.locator('#moss-docs-editor').isHidden());
    assert.equal(await shell.locator('#moss-preview-iframe').evaluate(el => el.clientWidth), 390);
    return;
  }
  const title = scene.steps.find(step => step.typeInto).typeInto.text[lang];
  const words = scene.steps.at(-1).write.text[lang];
  assert(result.path.endsWith(title + '.md') && result.source.includes(words) && result.preview.includes(words), JSON.stringify(result));
}

async function check(browser, engine, lang, phone, colorScheme) {
  const width = phone ? 390 : 1440;
  const page = await browser.newPage({
    colorScheme, reducedMotion: colorScheme === 'dark' ? 'reduce' : 'no-preference', viewport: { width, height: 844 }, isMobile: phone, hasTouch: phone,
  });
  const requests = [];
  const errors = [];
  page.on('pageerror', error => errors.push(error.stack));
  page.on('console', msg => {
    if (msg.type() === 'error') console.error(engine, lang, msg.text().slice(0, 320));
  });
  page.on('request', request => {
    if (/playground\/|\.wasm/.test(request.url())) requests.push(request.url());
  });
  const overview = process.env.ARTICLE !== 'editor';
  const path = (lang === 'en' ? '' : lang + '/') + (overview ? 'docs/your-folder/how-moss-works/' : 'docs/write/editor/');
  const label = [engine, lang, width, colorScheme ?? 'native'].join('-');
  try {
    const response = await page.goto(site.baseURL + path, { waitUntil: 'domcontentloaded' });
    assert.equal(response.status(), 200, label);
    const poster = page.locator('figure:has(img[src*="/write-and-preview."])');
    const caption = poster.locator('figcaption');
    await caption.waitFor({ state: 'attached', timeout: 10000 });
    if (!phone) await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
    await page.evaluate(() => document.fonts.ready);
    if (phone) await poster.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
    else {
      const box = await poster.boundingBox();
      assert(box.height >= 640 && box.height <= 844, 'The desktop window should fill the space below Play');
      // One scroll down, with the entire window visible: scrolling back up returns the header over the marker's line.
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
      if (overview) await poster.frameLocator('iframe').locator('#moss-edit-button').click();
      const editor = poster.frameLocator('iframe').frameLocator('#moss-docs-editor').locator('.cm-content');
      // Clicking the entire virtual document makes WebKit scroll the host to its centre.
      const line = await editor.locator('.cm-line').first().boundingBox();
      await page.mouse.click(line.x + 6, line.y + line.height / 2);
      await page.keyboard.type('hello');
      await page.waitForFunction(() => {
        const win = document.querySelector('figure[data-phase] iframe').contentWindow;
        const { editorFrame, previewFrame } = win.__docsWindow;
        return editorFrame.contentWindow.__editor.text.includes('hello') && previewFrame.contentDocument?.body?.innerText.includes('hello');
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
      assert.equal(decodeURIComponent(shared.hash.slice(1)), await poster.evaluate(el => [...el.parentElement.querySelectorAll('h2, h3')].filter(h => h.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING).at(-1).id));
      assert.deepEqual(requests, []);
    } else {
      for (const name of overview ? ['write-and-preview'] : ['arrange', 'insert-page']) {
        await followPlay(page, poster, lang, name);
        console.log(label, name, 'done', await page.evaluate(() => scrollY));
      }
      if (overview) {
        const box = await poster.frameLocator('iframe').locator('.moss-device-toggle').boundingBox();
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        await page.waitForFunction(() => document.querySelector('figure[data-phase] iframe').contentWindow.__docsWindow.previewFrame.clientWidth !== 390);
      }
      const preview = poster.frameLocator('iframe').frameLocator('#moss-preview-iframe');
      const background = () => preview.locator('body').evaluate(el => getComputedStyle(el).backgroundColor);
      const initial = await background();
      for (const changed of [true, false]) {
        const box = await preview.locator('.nav-theme-btn svg').boundingBox();
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        await page.waitForTimeout(500);
        assert.equal((await background()) !== initial, changed, label + ' theme click');
      }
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
        for (const color of i < 3 ? [null, 'dark'] : [null]) {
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
