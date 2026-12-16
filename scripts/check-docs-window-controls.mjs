// Reader input, replay and the two press shapes on their authored scenes.
import assert from 'node:assert/strict';
import { loadPlaywright } from './landing-harness.mjs';

const engines = await loadPlaywright();
const base = process.argv[2];
for (const name of ['chromium', 'webkit']) {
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
    await goto('/docs/your-folder/how-moss-works/');
    await marker.evaluate(el => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
    await marker.click();
    const figure = page.locator('figure[data-phase]');
    const shell = figure.frameLocator('iframe');
    const mid = () => page.waitForFunction(() => {
      const el = document.querySelector('figure[data-phase="playing"] iframe');
      return el?.contentWindow.__docsWindow?.editorFrame.contentWindow.__editor?.text.includes('## Pr');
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
    console.log(name, 'dotted right press, Stop, replay, takeover, 12 control activations and unscripted playground');
  } finally {
    await browser.close();
  }
}
