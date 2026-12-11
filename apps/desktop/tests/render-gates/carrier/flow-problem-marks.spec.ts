/**
 * FALSIFIER — a content problem is marked on its exact span, in the colour of
 * what happens on publish, and nothing is drawn under the line.
 *
 * Drives the real editor against a real moss-server and its reference
 * resolver: a missing image (stops publishing: the danger colour), an image
 * whose path differs in case from the file (publishes, but wrong: amber) and a
 * wikilink to a page not written yet (intentional: dimmed). jsdom cannot see
 * any of this — the colours come from the stylesheet's cascade — and only the
 * editor's own wiring in cm-editor.ts connects the resolver to the marks.
 *
 * The page is served the editor bundle built from this checkout, so the
 * spec tests the code beside it rather than whatever a prebuilt moss-server
 * binary embedded.
 */
import { test, expect } from '../../support/browser-test';
import * as fs from 'node:fs';
import * as os from 'node:os';
import { join } from 'node:path';
import { buildBrowserEditor } from '../../../scripts/build-browser-editor.mjs';
import { startFlowServer, stopFlowServer, openFlowPage, md, type Server } from './flow-harness';

const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
  'base64',
);

let server: Server;
let bundle: { js: string; css: string };
test.beforeAll(async () => {
  const outDir = fs.mkdtempSync(join(os.tmpdir(), 'moss-problem-marks-'));
  const built = await buildBrowserEditor({ outDir });
  bundle = { js: fs.readFileSync(built.jsPath, 'utf8'), css: fs.readFileSync(built.cssPath, 'utf8') };
  server = await startFlowServer({
    'index.md': md('Home'),
    'page.md': md('Page', 'Intro.\n\n![](missing.png)\n\n![](img/Cat.png)\n\nSee [[someday]].\n'),
  });
  fs.mkdirSync(join(server.vault, 'img'), { recursive: true });
  fs.writeFileSync(join(server.vault, 'img/cat.png'), PNG);
});
test.afterAll(() => stopFlowServer(server));

test('each problem is marked on its span in its consequence colour, with no bar under the line', async ({ page }) => {
  await page.route('**/__moss/editor/editor-main.js', (route) =>
    route.fulfill({ contentType: 'text/javascript; charset=utf-8', body: bundle.js }));
  await page.route('**/__moss/editor/editor.css', (route) =>
    route.fulfill({ contentType: 'text/css; charset=utf-8', body: bundle.css }));
  await openFlowPage(page, server, 'page.md');

  const blocks = page.locator('.cm-problem--blocks');
  const warns = page.locator('.cm-problem--warns');
  const draft = page.locator('.cm-problem--draft');
  // The build's publish evidence marks every image it could not ship until the
  // live resolver answers; the case-mismatched one then turns amber. Wait for
  // that answer before reading the colours.
  await expect(warns).toHaveText('img/Cat.png', { timeout: 15000 });
  await expect(blocks).toHaveText('missing.png');
  await expect(draft).toHaveText('someday');

  const look = await page.evaluate(() => {
    const token = (name: string) => {
      const probe = document.createElement('span');
      probe.style.color = `var(${name})`;
      document.body.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    };
    const style = (sel: string) => getComputedStyle(document.querySelector(sel)!);
    return {
      danger: token('--moss-color-danger'),
      amber: token('--moss-warning-amber'),
      blocks: [style('.cm-problem--blocks').textDecorationColor, style('.cm-problem--blocks').textDecorationStyle],
      warns: [style('.cm-problem--warns').textDecorationColor, style('.cm-problem--warns').textDecorationStyle],
      draftOpacity: style('.cm-problem--draft').opacity,
      draftLine: style('.cm-problem--draft').textDecorationLine,
      bars: document.querySelectorAll('.cm-publish-preflight-hint').length,
    };
  });
  expect(look.blocks).toEqual([look.danger, 'wavy']);
  expect(look.warns).toEqual([look.amber, 'wavy']);
  expect(look.danger).not.toEqual(look.amber);
  expect(look.draftOpacity).toBe('0.55');
  expect(look.draftLine).toBe('none');
  expect(look.bars).toBe(0);
});
