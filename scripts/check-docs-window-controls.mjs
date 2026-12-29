// Reader input, replay and the two press shapes on their authored scenes.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const engines = await loadPlaywright();
const site = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });
const base = site.baseURL;

async function checkWindow(page, figure, shell, name) {
  await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
  const preview = shell.frameLocator('#moss-preview-iframe').locator('body');
  const appearance = () => figure.evaluate(el => {
    const win = el.querySelector('iframe').contentWindow;
    const { editorFrame, previewFrame } = win.__docsWindow;
    const editor = editorFrame.contentDocument.documentElement.dataset;
    return {
      themes: [win.document.documentElement.dataset.theme, editor.theme, editor.chromeTheme,
        previewFrame.contentDocument.documentElement.dataset.theme],
      colors: [editorFrame, previewFrame].map(frame => getComputedStyle(frame.contentDocument.body).backgroundColor),
    };
  });
  const initial = await appearance();
  for (const changed of [true, false]) {
    await preview.locator('.nav-theme-btn svg').click();
    // A nested frame can report a color-scheme change a few frames after the click.
    await page.waitForTimeout(500);
    const current = await appearance();
    const expected = changed ? (initial.themes[0] === 'dark' ? 'light' : 'dark') : initial.themes[0];
    assert(current.themes.every(theme => theme === expected), name + ' theme did not stick ' + current.themes);
    for (const [i, pane] of ['editor', 'preview'].entries()) {
      assert.equal(current.colors[i] !== initial.colors[i], changed, name + ' ' + pane + ' theme did not stick');
    }
  }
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

const windowState = figure => figure.evaluate(el => {
  const win = el.querySelector('iframe').contentWindow;
  const { editorFrame, previewFrame } = win.__docsWindow;
  return {
    themes: [win.document, editorFrame.contentDocument, previewFrame.contentDocument].map(doc => doc.documentElement.dataset.theme),
    shown: previewFrame.contentWindow.location.pathname, scrollY: previewFrame.contentWindow.scrollY,
  };
});

// The page's theme reaches the window, and the preview follows the editor's scroll.
async function checkReader(page, figure, shell, name) {
  const start = await windowState(figure);
  for (const theme of [start.themes[0] === 'dark' ? 'light' : 'dark', start.themes[0]]) {
    await page.evaluate(() => window.toggleTheme());
    await page.waitForTimeout(500);
    const { themes } = await windowState(figure);
    assert(themes.every(t => t === theme), name + ' the docs page theme did not reach the window ' + themes);
  }
  const editor = shell.frameLocator('#moss-docs-editor').locator('.cm-content');
  await editor.locator('.cm-line').first().click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.insertText('\n\n' + Array.from({ length: 60 }, (_, i) => 'Paragraph ' + (i + 1) + ' of a long page.').join('\n\n'));
  const preview = shell.frameLocator('#moss-preview-iframe');
  await preview.getByText('Paragraph 60 of a long page.').waitFor({ state: 'attached' });
  await page.keyboard.press('ControlOrMeta+Home');
  await page.waitForTimeout(1500);
  const top = (await windowState(figure)).scrollY;
  await editor.hover();
  for (let i = 0; i < 10; i++) await page.mouse.wheel(0, 150);
  await page.waitForTimeout(1500);
  assert((await windowState(figure)).scrollY > top, name + ' the preview did not follow the editor scroll');
}

// On How moss works, whose sample folder has more than one page.
async function checkPreviewLink(page, figure, shell, name) {
  const url = page.url();
  const start = await windowState(figure);
  const preview = shell.frameLocator('#moss-preview-iframe');
  const href = await preview.locator('a[href]').evaluateAll((links, shown) =>
    links.find(a => a.origin === location.origin && a.pathname !== shown && a.offsetWidth)?.getAttribute('href'), start.shown);
  assert(href, name + ' the preview has no link to another page');
  await preview.locator(`a[href="${href}"]:visible`).first().click();
  await page.waitForFunction(shown => {
    const pane = document.querySelector('figure[data-phase] iframe').contentWindow.__docsWindow.previewFrame;
    return pane.contentWindow.location.pathname !== shown;
  }, start.shown);
  assert.equal(page.url(), url, name + ' a link in the preview moved the docs page');
}

// A link out of the folder opens a tab of its own: the docs page and the preview both stay.
async function checkOutsideLink(page, figure, shell, name) {
  const away = 'https://example.com/';
  await page.context().route(away, route => route.fulfill({ contentType: 'text/html', body: 'Away' }));
  const url = page.url();
  const { shown } = await windowState(figure);
  await shell.frameLocator('#moss-docs-editor').locator('.cm-line').first().click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.insertText('\n\n[Away](' + away + ')');
  const link = shell.frameLocator('#moss-preview-iframe').locator(`a[href="${away}"]`);
  await link.waitFor();
  const [tab] = await Promise.all([page.context().waitForEvent('page', { timeout: 5000 }), link.click()]);
  await tab.waitForURL(away);
  await tab.close();
  assert.equal(page.url(), url, name + ' a link out of the folder moved the docs page');
  assert.equal((await windowState(figure)).shown, shown, name + ' a link out of the folder moved the preview');
}

async function checkControls(name) {
  const browser = await engines[name].launch();
  try {
    // Emulation masks the color scheme inherited from the surrounding frame in Chromium.
    const page = await browser.newPage({ colorScheme: null, hasTouch: true, viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(30000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const goto = path => page.goto(new URL(path, base).href, { waitUntil: 'domcontentloaded' });
    const marker = page.locator('moss-demo-marker[name=arrange] button');
    await goto('/docs/write/editor/');
    await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
    await page.locator('moss-demo-marker[name=versions] button').click();
    await page.locator('.moss-demo__pointer[data-button="right"]:visible').first().waitFor();
    await page.waitForFunction(() => {
      const pointer = document.querySelector('.moss-demo__pointer[data-button="right"]');
      return pointer && getComputedStyle(pointer, '::before').borderStyle === 'dotted' &&
        getComputedStyle(pointer.querySelector('.moss-demo__right')).display === 'block';
    });
    if (process.env.DOCS_SHOTS) await page.screenshot({ path: process.env.DOCS_SHOTS + '/right-' + name + '.png' });
    // Exercise a preview where the site's inline click handler is unavailable.
    await page.addInitScript(() => {
      if (location.pathname.includes('/playground/demo/')) {
        document.addEventListener('DOMContentLoaded', () => document.querySelector('.nav-theme-btn')?.removeAttribute('onclick'));
      }
    });
    await goto('/docs/write/editor/');
    const figure = page.locator('figure[data-phase]');
    const shell = figure.frameLocator('iframe');
    await checkWindow(page, figure, shell, name);
    await checkReader(page, figure, shell, name);
    await checkOutsideLink(page, figure, shell, name);
    await marker.click();
    const mid = () => shell.frameLocator('#moss-docs-editor').locator('.cm-grip-lifted').first().waitFor({ timeout: 60000 });
    await mid();
    await marker.click();
    assert.equal(await figure.getAttribute('data-phase'), 'stopped');
    await marker.click();
    await mid();
    for (const press of [
      () => shell.frameLocator('#moss-docs-editor').locator('.cm-line').first().click(),
      () => shell.frameLocator('#moss-preview-iframe').locator('article p').first().click(),
      () => shell.locator('.moss-publish-button').click(),
    ]) {
      if (await figure.getAttribute('data-phase') === 'stopped') { await marker.click(); await mid(); }
      await press();
      assert.equal(await figure.getAttribute('data-phase'), 'stopped');
    }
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
    await goto('/docs/your-folder/how-moss-works/');
    await page.waitForSelector('figure[data-phase="ready"] iframe', { timeout: 60000 });
    await checkPreviewLink(page, figure, shell, name);
    await goto('/docs/playground/?scene=write-and-preview');
    await page.waitForFunction(() => window.__playground?.builds.some(build => build.pages === 8), null, { timeout: 60000 });
    assert.equal(await page.evaluate(() => window.__playground.scene), undefined);
    assert.deepEqual(errors, []);
    console.log(name, 'theme, outside link, phone dimensions, both curves, dotted right press, Stop, replay, takeover, 12 control activations and unscripted playground');
  } finally {
    await browser.close();
  }
}

try {
  for (const name of process.env.ENGINE ? [process.env.ENGINE] : ['chromium', 'webkit']) await checkControls(name);
} finally {
  await site.close();
}
