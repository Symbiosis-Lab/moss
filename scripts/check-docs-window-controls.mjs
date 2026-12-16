// Reader input, replay and the two press shapes on their authored scenes.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });
const base = site.baseURL;

async function checkWindow(page, figure, shell, name) {
  await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
  const theme = shell.frameLocator('#moss-preview-iframe').locator('.nav-theme-btn');
  for (const expected of ['dark', 'light']) {
    await theme.click();
    await page.waitForFunction(expected => {
      const win = document.querySelector('figure[data-phase] iframe').contentWindow;
      const { editorFrame, previewFrame } = win.__docsWindow;
      const editor = editorFrame.contentDocument.documentElement.dataset;
      return [win.document.documentElement.dataset.theme, editor.theme, editor.chromeTheme,
        previewFrame.contentDocument.documentElement.dataset.theme].every(t => t === expected);
    }, expected, { timeout: 5000 });
  }
  const preview = shell.frameLocator('#moss-preview-iframe').locator('body');
  await preview.evaluate(el => el.ownerDocument.defaultView.scrollBy(0, 250));
  await page.waitForFunction(() => {
    const doc = document.querySelector('figure[data-phase] iframe').contentDocument;
    const bar = doc.getElementById('moss-fake-scrollbar');
    const thumb = bar.firstElementChild;
    return +getComputedStyle(bar).opacity > 0 && bar.offsetWidth <= 6 && thumb.offsetHeight > 0 &&
      parseFloat(getComputedStyle(thumb).borderRadius) >= thumb.offsetWidth / 2;
  }, null, { timeout: 3000 });
  await page.waitForFunction(() => {
    const doc = document.querySelector('figure[data-phase] iframe').contentDocument;
    return +getComputedStyle(doc.getElementById('moss-fake-scrollbar')).opacity === 0;
  }, null, { timeout: 3000 });
  await preview.evaluate(el => el.ownerDocument.defaultView.scrollTo(0, 0));
  const device = shell.locator('.moss-device-toggle');
  await device.click();
  for (const height of [900, 1200]) {
    await page.setViewportSize({ width: 1440, height });
    await page.waitForFunction(tall => {
      const win = document.querySelector('figure[data-phase] iframe').contentWindow;
      const { editorFrame, previewFrame } = win.__docsWindow;
      const box = previewFrame.getBoundingClientRect();
      return previewFrame.clientWidth === 390 && previewFrame.clientHeight === 844 &&
        Math.abs(box.width / box.height - 390 / 844) < 0.002 &&
        box.left >= editorFrame.getBoundingClientRect().right && box.top >= 48 && box.bottom <= win.innerHeight &&
        (tall ? win.innerHeight === 1000 && box.height === 844 : box.height > 600);
    }, height === 1200, { timeout: 5000 });
    if (process.env.DOCS_SHOTS) await figure.screenshot({ path: process.env.DOCS_SHOTS + '/phone-' + name + '-' + height + '.png' });
  }
  await device.click();
  await figure.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
  const box = await figure.boundingBox();
  for (const side of ['left', 'right']) {
    const bar = await shell.locator('.moss-webview-divider').boundingBox();
    const x = bar.x + bar.width / 2, y = bar.y + bar.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(box.x + (side === 'left' ? 215 : box.width - 215), y, { steps: 20 });
    await shell.locator('#moss-divider-bump-svg path[d^="M"]').first().waitFor({ timeout: 3000 });
    if (process.env.DOCS_SHOTS) await page.screenshot({ path: process.env.DOCS_SHOTS + '/' + name + '-' + side + '.png' });
    await page.mouse.move(x, y, { steps: 20 });
    await page.mouse.up();
  }
  await page.setViewportSize({ width: 1440, height: 900 });
}

async function checkControls(name) {
  const browser = await engines[name].launch();
  try {
    const page = await browser.newPage({ hasTouch: true, viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(30000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const goto = path => page.goto(new URL(path, base).href, { waitUntil: 'domcontentloaded' });
    const marker = page.locator('moss-demo-marker button').first();
    await goto('/docs/write/editor/');
    await marker.click();
    const right = page.locator('.moss-demo__pointer[data-button="right"]:visible .moss-demo__pointer-dot').first();
    await right.waitFor();
    await page.waitForFunction(() => {
      const dot = document.querySelector('[data-button="right"] .moss-demo__pointer-dot');
      return dot && getComputedStyle(dot).borderStyle === 'dotted' && getComputedStyle(dot).backgroundColor === 'rgba(0, 0, 0, 0)';
    });
    if (process.env.DOCS_SHOTS) await page.screenshot({ path: process.env.DOCS_SHOTS + '/right-' + name + '.png' });
    // Exercise a preview where the site's inline click handler is unavailable.
    await page.addInitScript(() => {
      if (location.pathname.includes('/playground/demo/')) {
        document.addEventListener('DOMContentLoaded', () => document.querySelector('.nav-theme-btn')?.removeAttribute('onclick'));
      }
    });
    await goto('/docs/your-folder/how-moss-works/');
    const figure = page.locator('figure[data-phase]');
    const shell = figure.frameLocator('iframe');
    await checkWindow(page, figure, shell, name);
    await marker.click();
    const mid = () => page.waitForFunction(() => {
      const el = document.querySelector('figure[data-phase="playing"] iframe');
      return el?.contentWindow.__docsWindow?.editorFrame.contentDocument.activeElement?.id === 'editor-heading';
    }, null, { timeout: 60000 });
    await mid();
    await marker.click();
    assert.equal(await figure.getAttribute('data-phase'), 'stopped');
    await marker.click();
    await mid();
    await shell.locator('.moss-publish-button').click();
    assert.equal(await figure.getAttribute('data-phase'), 'stopped');
    const read = () => figure.evaluate(el => el.querySelector('iframe').contentWindow.__docsWindow.editorFrame.contentWindow.__editor.text);
    const frozen = await read();
    const note = shell.locator('.docs-window-refusal');
    for (const selector of ['.moss-publish-button', '.moss-syndication-button-primary', '#moss-add-plugin-button', '#moss-settings-button']) {
      const button = shell.locator(selector);
      for (const how of ['click', 'tap', 'press']) {
        await button.press('Escape');
        if (how === 'press') await button.press('Enter');
        else await button[how]();
        await note.locator('a[href="/#downloads"]').waitFor({ timeout: 3000 });
        assert.ok(await note.evaluate(n => {
          const r = n.getBoundingClientRect();
          return n.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
        }), selector + ' ' + how);
      }
    }
    assert.equal(await read(), frozen);
    await goto('/docs/playground/?scene=write-and-preview');
    await page.waitForFunction(() => window.__playground?.builds.some(build => build.pages === 8), null, { timeout: 60000 });
    assert.equal(await page.evaluate(() => window.__playground.scene), undefined);
    assert.deepEqual(errors, []);
    console.log(name, 'theme, phone dimensions, both curves, dotted right press, Stop, replay, takeover, 12 control activations and unscripted playground');
  } finally {
    await browser.close();
  }
}

try {
  for (const name of ['chromium', 'webkit']) await checkControls(name);
} finally {
  await site.close();
}
