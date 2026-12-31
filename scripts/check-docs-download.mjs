#!/usr/bin/env node
// The docs front's download buttons, in Chromium and WebKit, at phone and desktop width, in every
// language: a Mac, Windows or Linux desktop gets its own download first and primary, in full words
// where they fit; a phone or an unknown system gets three equal buttons. The script never rewraps the
// buttons' row, except that below 32rem it puts them on one line. Only the visitor's own note stays
// under them. From 900 px, pointing at another button or reaching it by keyboard shows that one's note
// and moves nothing. The line for an AI agent follows the notes. Usage:
//   MOSS_BIN=target/debug/moss-cli node scripts/check-docs-download.mjs [preview-url]

import { loadPlaywright, resolveBaseURL, trackErrors } from './landing-harness.mjs';

const FRONTS = ['docs/', 'zh-hans/docs/', 'zh-hant/docs/', 'de/docs/'];
const NARROW = 512; // 32rem: the width up to which a button is only the system's name
const WIDTHS = [375, 768, 1024, 1280];
const DOWNLOAD = '/releases/latest/download/';
const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15';
const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1';
// platform: what navigator.platform and userAgentData.platform report; first: the file that must lead
// as the one primary, or null for three equal buttons;
// notes: the downloads whose note stays visible with JavaScript (without it, both always show).
const VISITORS = [
  { name: 'macOS', platform: 'MacIntel', ua: MAC, first: 'moss.dmg', notes: [] },
  { name: 'Windows', platform: 'Win32', ua: MAC, first: 'moss-windows-setup.exe', notes: ['moss-windows-setup.exe'] },
  { name: 'Linux', platform: 'Linux x86_64', ua: MAC, first: 'moss-linux.deb', notes: ['moss-linux.deb'] },
  { name: 'unknown system', platform: '', ua: MAC, first: null, notes: [] },
  { name: 'iPhone', platform: 'iPhone', ua: IPHONE, first: null, notes: [] },
];

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const playwright = await loadPlaywright();
const failures = [];
const NAMES = { 'moss.dmg': 'macOS', 'moss-windows-setup.exe': 'Windows', 'moss-linux.deb': 'Linux' };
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
  const steps = document.querySelector('article > .docs-start-steps');
  const line = row.parentElement.querySelector(':scope > .moss-buttons ~ .moss-code-line:has(~ .docs-start-steps) > code');
  const afterNotes = line && notes.every(([p]) => p.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING);
  const file = (a) => a.href.split('/').pop();
  return {
    row: box(row).filter((_, i) => i !== 1), stepsTop: box(steps)[1],
    notes: notes.filter(([p]) => p.checkVisibility({ visibilityProperty: true })).map(([, a]) => file(a)),
    noteCount: notes.length,
    order: links.map(file), labels: Object.fromEntries(links.map((a) => [file(a), a.firstChild.data])),
    primary: links.filter((a) => a.dataset.role === 'primary').map(file),
    lines: new Set(links.map((a) => box(a)[1])).size,
    agentLine: afterNotes && line.checkVisibility() ? line.textContent : '',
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
          expect(got.order[0] === (first ?? 'moss.dmg'), `${first ?? 'moss.dmg'} should lead, got ${got.order.join(', ')}`);
          expect(got.primary.join() === (first ?? ''), `the primary should be ${first ?? 'none'}, got ${got.primary.join(', ') || 'none'}`);
          for (const [file, name] of Object.entries(NAMES)) {
            const label = got.labels[file];
            const inFull = file === first && (!javaScriptEnabled || width > NARROW);
            expect(inFull ? label !== name && label?.includes(name) : label === name, `${file} is labelled "${label}"`);
          }
          expect(got.agentLine.endsWith('mosspub.com/start.md'), `the agent's line should end the downloads, got "${got.agentLine}"`);
          const notes = javaScriptEnabled ? visitor.notes : ['moss-windows-setup.exe', 'moss-linux.deb'];
          expect(got.noteCount === 2, `expected two download notes, got ${got.noteCount}`);
          expect(JSON.stringify(got.notes) === JSON.stringify(notes), `notes shown should be [${notes}], got [${got.notes}]`);
          expect(errors.length === 0, `page errors: ${errors.join('; ')}`);
          if (javaScriptEnabled) {
            const before = authored.get(`${engine} ${width} ${front}`);
            const kept = width > NARROW ? got.row.join() === before.row.join() : got.lines === 1 && got.row.slice(0, 2).join() === before.row.slice(0, 2).join();
            expect(kept, `the buttons' row changed from ${before.row} to ${got.row} (x, width, height), on ${got.lines} line(s)`);
            if (width >= 900 && visitor.ua !== IPHONE) {
              for (const file of got.order) {
                const note = file === 'moss.dmg' ? [] : [file];
                const button = page.locator(`article .moss-buttons [href$="${file}"]`);
                for (const how of ['hover', 'focus']) {
                  // WebKit's Tab skips links, so a key press first makes a scripted focus count as the keyboard's.
                  if (how === 'focus') await page.keyboard.press('Shift');
                  await button[how]();
                  const shown = await measure(page);
                  expect(JSON.stringify(shown.notes) === JSON.stringify(note), `${how} on ${file} should show [${note}], got [${shown.notes}]`);
                  expect(shown.stepsTop === got.stepsTop, `${how} on ${file} moved the steps by ${shown.stepsTop - got.stepsTop}px`);
                  await (how === 'hover' ? page.mouse.move(1, 1) : button.blur());
                }
              }
            }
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
