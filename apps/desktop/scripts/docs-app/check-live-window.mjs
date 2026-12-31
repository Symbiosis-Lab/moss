// Exercise the window directly. The frame's host supplies a folder and announces a completed build.
import assert from 'node:assert/strict';
import { chromium, webkit } from '@playwright/test';
import { buildDemo } from '../../../../packages/moss-ui/scripts/build-demo.mjs';
import { buildLiveWindow } from './build.mjs';

const shell = buildLiveWindow();
const editor = (await buildDemo()).html;

for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1100, height: 510 }, colorScheme: null });
    page.setDefaultTimeout(5500);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.route('**/*', route => route.fulfill({
      contentType: 'text/html',
      body: new URL(route.request().url()).pathname === '/editor' ? editor : shell,
    }));
    await page.route('**/site', route => route.fulfill({ contentType: 'text/html', body:
      '<!doctype html><title>Home</title><button class="nav-theme-btn"><svg width="18" height="18"></svg></button>' }));
    await page.goto('http://localhost/');
    await page.evaluate(() => {
      window.__mossSeed = { name: 'Notes', pages: { 'index.md': 'Home' }, open: 'index.md' };
      const { editorFrame, previewFrame, wait } = window.__docsWindow;
      const bus = window.__docsWindow.bus;
      const subscribe = bus.on.bind(bus);
      const counts = window.layoutListeners = {};
      bus.on = (name, handler) => {
        const off = subscribe(name, handler);
        counts[name] = (counts[name] ?? 0) + 1;
        return () => { counts[name]--; off(); };
      };
      editorFrame.src = '/editor?seed=parent';
      previewFrame.src = '/site';
      wait(null);
    });
    const pane = page.frameLocator('#moss-docs-editor');
    await pane.locator('.cm-content').waitFor();
    for (let generation = 0; generation < 3; generation++) {
      if (generation) {
        await page.evaluate(() => new Promise(resolve => {
          const { editorFrame } = window.__docsWindow;
          editorFrame.addEventListener('load', () => resolve(), { once: true });
          editorFrame.src = '/editor?seed=parent';
        }));
      }
      await page.waitForFunction(() => window.__docsWindow.editorFrame.contentWindow.__editor?.path);
      const counts = await page.evaluate(() => window.layoutListeners);
      assert.equal(counts['editor:load-source'], 1);
      assert.equal(counts['editor:full-width-changed'], 1);
    }
    // The site has a theme button but no script. The host still owns both panes.
    const site = page.frameLocator('#moss-preview-iframe');
    const initial = await page.locator('html').getAttribute('data-theme');
    const opposite = initial === 'dark' ? 'light' : 'dark';
    for (const theme of [opposite, initial]) {
      await site.locator('.nav-theme-btn svg').click({ position: { x: 15, y: 9 } });
      // Let the nested media query and the resulting storage events settle.
      await page.waitForTimeout(500);
      const colors = await page.evaluate(() => {
        const { editorFrame, previewFrame } = window.__docsWindow;
        return [document, editorFrame.contentDocument, previewFrame.contentDocument].map(d => d.documentElement.dataset.theme)
          .concat(editorFrame.contentDocument.documentElement.dataset.chromeTheme, localStorage.getItem('preview-theme'));
      });
      assert.deepEqual(colors, Array(5).fill(theme));
    }
    // A denied write must not put either pane back on the last persisted preference.
    await page.evaluate(() => {
      Storage.prototype.setItem = key => { throw new DOMException('Read-only ' + key, 'QuotaExceededError'); };
    });
    await site.locator('.nav-theme-btn svg').click();
    await page.waitForTimeout(500);
    await page.waitForFunction(theme => {
      const { editorFrame, previewFrame } = window.__docsWindow;
      return [document, editorFrame.contentDocument, previewFrame.contentDocument].every(d => d.documentElement.dataset.theme === theme);
    }, opposite);
    const bar = page.locator('#moss-fake-scrollbar');
    await bar.waitFor({ state: 'hidden' });
    await site.locator('body').evaluate(body => {
      body.style.height = '200vh';
      body.ownerDocument.defaultView.scrollTo(0, 120);
    });
    await bar.waitFor();
    const thumb = await bar.locator('#moss-fake-scrollbar-thumb').boundingBox();
    assert.equal(thumb.width, 6);
    await page.mouse.move(thumb.x + 3, thumb.y + 10);
    await page.mouse.down();
    await page.mouse.move(thumb.x + 3, thumb.y + 60, { steps: 4 });
    await page.mouse.up();
    await page.waitForFunction(() => window.__docsWindow.previewFrame.contentWindow.scrollY > 150);
    await page.mouse.move(5, 5);
    await page.waitForFunction(() => getComputedStyle(document.querySelector('#moss-fake-scrollbar')).opacity === '0');
    await site.locator('body').evaluate(body => { body.style.height = ''; });
    await bar.waitFor({ state: 'hidden' });
    // A late image can change the page height without a scroll or viewport resize.
    await site.locator('body').evaluate(body => { body.style.height = '150vh'; });
    await bar.waitFor();
    const device = page.locator('.moss-device-toggle');
    await device.click();
    await page.waitForFunction(() => {
      const { previewFrame, editorFrame } = window.__docsWindow;
      const box = previewFrame.getBoundingClientRect();
      return previewFrame.contentWindow.innerWidth === 390 && previewFrame.contentWindow.innerHeight === 844 &&
        Math.abs(box.width / box.height - 390 / 844) < 0.001 && box.left >= editorFrame.offsetWidth &&
        box.top >= 48 && box.bottom <= innerHeight && box.right <= previewFrame.parentElement.clientWidth;
    });
    await device.click();

    for (const left of [true, false]) {
      const seam = await page.locator('.moss-webview-divider').boundingBox();
      await page.mouse.move(seam.x + seam.width / 2, 250);
      await page.mouse.down();
      await page.mouse.move(left ? 20 : 1080, 250, { steps: 12 });
      await page.waitForFunction(left => {
        const curve = document.getElementById('moss-divider-bump-path').getBoundingClientRect();
        const far = document.getElementById('moss-consequence-bump-path').getBoundingClientRect();
        const edge = window.__docsWindow.editorFrame.offsetWidth;
        return curve.width > 10 && far.width > 1 && (left
          ? Math.abs(curve.right - edge) < 2 && far.left < 2
          : Math.abs(curve.left - edge) < 2 && far.right > innerWidth - 2);
      }, left, { timeout: 3000 });
      await page.mouse.up();
      await page.waitForFunction(left => window.__docsWindow.editorFrame.offsetWidth === (left ? 0 : innerWidth)
        && !document.getElementById('moss-divider-bump-svg').checkVisibility(), left);
      if (left) await page.locator('#moss-edit-button').click();
      else await pane.locator('#editor-layout-btn').click();
      await page.locator('.moss-webview-divider').waitFor();
    }

    const content = pane.locator('.cm-content');
    for (const action of ['paste', 'drop']) {
      await content.click();
      const before = await content.innerText();
      await content.evaluate((el, action) => {
        const data = new DataTransfer();
        data.items.add(new File(['png'], 'image.png', { type: 'image/png' }));
        const options = { bubbles: true, cancelable: true };
        el.dispatchEvent(action === 'paste'
          ? new ClipboardEvent('paste', { ...options, clipboardData: data })
          : new DragEvent('drop', { ...options, dataTransfer: data }));
      }, action);
      await page.locator('.docs-window-refusal[role=status]', { hasText: 'desktop app' }).waitFor();
      assert.equal(await content.innerText(), before);
      await page.keyboard.press('Escape');
      await page.locator('.docs-window-refusal').waitFor({state:'hidden'});
    }

    // The scripted pointer targets the end even when it starts outside the rendered lines.
    await content.evaluate(el => el.ownerDocument.defaultView.__editor.append('\nHome'.repeat(100)));
    await content.press('ControlOrMeta+Home');
    await content.evaluate(el => el.ownerDocument.defaultView.__editor.revealEnd());
    await page.waitForFunction(() => {
      const child = window.__docsWindow.editorFrame.contentWindow;
      const rect = child.__editor.endRect;
      return rect && rect.top >= 0 && rect.bottom <= child.innerHeight;
    });
    const text = await content.evaluate(el => {
      const api = el.ownerDocument.defaultView.__editor;
      api.append(' Notes ');
      return api.text;
    });
    assert.match(text, /Home Notes $/);
    await page.keyboard.type('[[Garden');
    const create = pane.locator('.cm-tooltip-autocomplete li:nth-last-child(2)');
    await create.waitFor();
    // Let the editor's debounced lookup cache the missing page before creation.
    await page.waitForTimeout(250);
    await create.click();
    await page.waitForFunction(() => 'Garden.md' in window.__docsWindow.editorFrame.contentWindow.__mossDemoFolder.texts());
    await page.evaluate(() => {
      const child = window.__docsWindow.editorFrame.contentWindow;
      child.addEventListener('moss-demo-change', () => {
        window.previewSource = new URL(child.location.href).searchParams.get('source');
      });
      child.__mossDemoFolder.sitePromoted('second');
    });
    await page.waitForTimeout(250); // the same debounce on the new generation
    const link = pane.locator('.cm-lp-link-dest').last();
    await link.click({ modifiers: ['ControlOrMeta'] });
    await page.waitForFunction(() => window.previewSource === 'Garden.md' && window.__docsWindow.editorFrame.contentWindow.__editor.path.endsWith('Garden.md'));
    await pane.locator('#editor-create-btn').click();
    await page.waitForFunction(() => window.previewSource === 'untitled.md');
    await page.keyboard.type('Tulips');
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => window.previewSource === 'Tulips.md' && window.__docsWindow.editorFrame.contentWindow.__editor.path === 'Tulips.md');
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'theme, phone, both divider curves and new link passed');
  } finally {
    await browser.close();
  }
}
