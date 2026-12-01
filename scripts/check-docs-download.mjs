#!/usr/bin/env node
// The docs front's download buttons, in Chromium and WebKit, at phone and desktop width, in all
// three languages: a Windows or Linux desktop gets its own download first and primary, anything
// else keeps the page's order, the reorder never rewraps the buttons' row, and only the
// visitor's own note stays under them. Usage:
//   MOSS_BIN=target/debug/moss-cli node scripts/check-docs-download.mjs [preview-url]

import { loadPlaywright, resolveBaseURL, trackErrors } from './landing-harness.mjs';

const FRONTS = ['docs/', 'zh-hans/docs/', 'zh-hant/docs/'];
const WIDTHS = [375, 768, 1024, 1280];
const DOWNLOAD = '/releases/latest/download/';
const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15';
const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1';
// platform: what navigator.platform and userAgentData.platform report; first: the file that must lead;
// notes: the downloads whose note stays visible with JavaScript (without it, both always show).
const VISITORS = [
  { name: 'macOS', platform: 'MacIntel', ua: MAC, first: 'moss.dmg', notes: [] },
  { name: 'Windows', platform: 'Win32', ua: MAC, first: 'moss-windows-setup.exe', notes: ['moss-windows-setup.exe'] },
  { name: 'Linux', platform: 'Linux x86_64', ua: MAC, first: 'moss-linux.deb', notes: ['moss-linux.deb'] },
  { name: 'unknown system', platform: '', ua: MAC, first: 'moss.dmg', notes: ['moss-windows-setup.exe', 'moss-linux.deb'] },
  { name: 'iPhone', platform: 'iPhone', ua: IPHONE, first: 'moss.dmg', notes: [] },
];

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const playwright = await loadPlaywright();
const failures = [];
// The page without JavaScript, per engine, width and front: the layout every visitor must keep.
const authored = new Map();

// The buttons' row as x, width and height (a hidden note may move it up or down beside the plate,
// never rewrap it), and the downloads whose note under it is visible.
const measure = (page) => page.evaluate((download) => {
  const box = (el) => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round); };
  const row = document.querySelector('article .moss-buttons');
  const notes = [...row.parentElement.querySelectorAll(':scope > .moss-buttons ~ p')]
    .map((p) => [p, p.querySelector(`:scope > a[href*="${download}"]`)]).filter(([, a]) => a);
  const links = [...row.querySelectorAll('a')];
  return {
    row: box(row).filter((_, i) => i !== 1), notes: notes.filter(([p]) => p.checkVisibility()).map(([, a]) => a.href.split('/').pop()),
    noteCount: notes.length,
    order: links.filter((a) => a.href.includes(download)).map((a) => a.href.split('/').pop()),
    primary: links.filter((a) => a.dataset.role === 'primary').map((a) => a.href.split('/').pop()),
    last: links.at(-1).href.includes(download) ? 'a download' : 'the agent link',
  };
}, DOWNLOAD);

for (const engine of ['chromium', 'webkit']) {
  const browser = await playwright[engine].launch();
  for (const width of WIDTHS) {
    for (const visitor of VISITORS) {
      for (const javaScriptEnabled of [false, true]) {
        const context = await browser.newContext({ viewport: { width, height: 900 }, userAgent: visitor.ua, javaScriptEnabled });
        await context.addInitScript((platform) => {
          Object.defineProperty(Navigator.prototype, 'platform', { get: () => platform });
          Object.defineProperty(Navigator.prototype, 'userAgentData', { get: () => (platform ? { platform } : undefined) });
        }, visitor.platform);
        for (const front of FRONTS) {
          const page = await context.newPage();
          const errors = trackErrors(page);
          await page.goto(new URL(front, baseURL).href, { waitUntil: 'load' });
          await page.evaluate(() => document.fonts.ready);
          const got = await measure(page);
          const where = `${engine} ${width}px ${visitor.name} ${front}${javaScriptEnabled ? '' : ' (no JS)'}`;
          const expect = (ok, what) => { if (!ok) failures.push(`${where}: ${what}`); };
          const first = javaScriptEnabled ? visitor.first : 'moss.dmg';
          expect(got.order.length === 3, `expected three downloads, got ${got.order.join(', ')}`);
          expect(got.order[0] === first, `${first} should lead, got ${got.order.join(', ')}`);
          expect(got.primary.length === 1 && got.primary[0] === first, `${first} should be the one primary, got ${got.primary.join(', ')}`);
          expect(got.last === 'the agent link', 'the agent link should stay last');
          const notes = javaScriptEnabled ? visitor.notes : ['moss-windows-setup.exe', 'moss-linux.deb'];
          expect(got.noteCount === 2, `expected two download notes, got ${got.noteCount}`);
          expect(JSON.stringify(got.notes) === JSON.stringify(notes), `notes shown should be [${notes}], got [${got.notes}]`);
          expect(errors.length === 0, `page errors: ${errors.join('; ')}`);
          if (javaScriptEnabled) {
            const before = authored.get(`${engine} ${width} ${front}`);
            expect(JSON.stringify(got.row) === JSON.stringify(before.row), `the buttons' row changed from ${before.row} to ${got.row} (x, width, height)`);
          } else if (visitor.name === 'macOS') {
            authored.set(`${engine} ${width} ${front}`, got);
          }
          await page.close();
        }
        await context.close();
      }
    }
  }
  await browser.close();
}
await close();

if (failures.length) {
  console.error(`check-docs-download: ${failures.length} failure(s)\n  ${failures.join('\n  ')}`);
  process.exit(1);
}
console.log(`check-docs-download: ok (${FRONTS.length} fronts × ${WIDTHS.join('/')}px × ${VISITORS.length} visitors × chromium/webkit)`);
