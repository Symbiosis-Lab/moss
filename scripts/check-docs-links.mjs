// Follow the new link with the editor's platform shortcut, then write on the destination.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';
import scene from '../site/home/ui/demo/scenes/follow-page.json' with { type: 'json' };

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });

async function checkShare(browser, path) {
  const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  try {
    const requests = [];
    phone.on('request', request => { if (request.url().includes('/playground/')) requests.push(request.url()); });
    await phone.goto(site.baseURL + path, { waitUntil: 'domcontentloaded' });
    await phone.evaluate(() => Object.defineProperty(navigator, 'share', { value: ({ url }) => window.shared = url }));
    await phone.locator('figure[data-phone] figcaption button').click();
    const shared = new URL(await phone.evaluate(() => window.shared));
    assert.equal(shared.pathname, '/' + path);
    assert.equal(decodeURIComponent(shared.hash.slice(1)), await phone.locator('article h2').first().getAttribute('id'));
    assert.deepEqual(requests, []);
  } finally {
    await phone.close();
  }
}

async function check(browser, lang, platform, instant) {
  const label = [browser.browserType().name(), lang, platform].join('-');
  const page = await browser.newPage({
    viewport: { width: 1440, height: 1160 },
    reducedMotion: instant ? 'reduce' : 'no-preference',
  });
  try {
    await page.addInitScript(platform => {
      Object.defineProperty(navigator, 'platform', { value: platform });
      Object.defineProperty(navigator, 'userAgentData', { value: undefined });
    }, platform);
    page.on('console', message => {
      if (message.type() === 'error') console.error(label, message.text().slice(0, 240));
    });
    const path = (lang === 'en' ? '' : lang + '/') + 'docs/write/links/';
    page.on('pageerror', error => console.error(error.message));
    await checkShare(browser, path);
    await page.goto(site.baseURL + path, { waitUntil: 'domcontentloaded' });
    const figure = page.locator('figure[data-phase]');
    await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
    await figure.evaluate(el => scrollBy({ top: el.getBoundingClientRect().top - 140, behavior: 'instant' }));
    const before = await page.evaluate(() => scrollY);
    const button = await page.locator('moss-demo-marker[name="follow-page"] button').boundingBox();
    await page.mouse.click(button.x + button.width / 2, button.y + button.height / 2);
    await page.waitForSelector('figure[data-phase="playing"]', { timeout: 3000 });
    if (!instant) {
      const key = platform === 'MacIntel' ? '⌘' : 'Ctrl';
      await figure.locator(`.moss-demo__pointer[data-key="${key}"]:visible`).waitFor({ timeout: 45000 });
      if (process.env.DOCS_SHOTS) {
        await page.waitForFunction(() => {
          const dot = document.querySelector('.moss-demo__pointer[data-key]');
          return dot && !dot.getAnimations().length;
        }, null, { timeout: 3000 });
        await page.screenshot({ path: process.env.DOCS_SHOTS + '/' + label + '.png' });
      }
    }
    await page.waitForSelector('figure:is([data-phase="ended"], [data-phase="error"])', { timeout: 85000 });
    const result = await figure.evaluate(el => {
      const win = el.querySelector('iframe').contentWindow;
      const { editorFrame, previewFrame } = win.__docsWindow;
      return {
        phase: el.dataset.phase, source: editorFrame.contentWindow.__editor.path,
        text: editorFrame.contentWindow.__editor.text.slice(-100), preview: previewFrame.contentDocument.body.innerText.slice(-120),
        key: el.querySelector('[data-key]')?.dataset.key, last: win.__playground.builds.at(-1),
      };
    });
    console.log(label, result.phase, result.source);
    assert.equal(result.phase, 'ended', JSON.stringify(result));
    const title = scene.steps[0].write.text[lang].split('[[')[1];
    const words = scene.steps.at(-1).write.text[lang];
    assert(result.source.endsWith(title + '.md') && result.text.includes(words) && result.preview.includes(words));
    assert.equal(result.key, undefined);
    assert(Math.abs(await page.evaluate(() => scrollY) - before) < 2);
  } finally {
    await page.close();
  }
}

try {
  for (const engine of process.env.ENGINE ? [process.env.ENGINE] : ['chromium', 'webkit']) {
    const browser = await engines[engine].launch();
    try {
      await check(browser, 'en', 'MacIntel', false);
      await check(browser, 'zh-hans', 'Win32', false);
      await check(browser, 'zh-hant', 'Linux x86_64', true);
    } finally {
      await browser.close();
    }
  }
} finally {
  await site.close();
}
