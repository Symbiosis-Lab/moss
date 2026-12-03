// Browser probe for a scroll-driven page. Read-only: navigates and scrolls, clicks one download control.
// Usage: node probe.mjs <url> <outdir> <width> <height> <motion: no-preference|reduce> [shots]
// Writes <outdir>/<tag>/steps.jsonl, network.tsv, download.json, summary.json and (with "shots") step-NNN.jpg.
// Page-specific matchers, defaults are the Contra page's:
//   PROBE_ANCHORS        regex source for scroll-anchor layer names (default ^(Scrub anchor|Section Card|Scrub gap))
//   PROBE_TRACK_LAYER    regex source for the image layer whose frames are tracked (default Orb)
//   PROBE_DOWNLOAD_TEXT  exact text of the download control (default Download image)
import { chromium } from 'playwright';
import fs from 'node:fs';
import path from 'node:path';

const ANCHORS = new RegExp(process.env.PROBE_ANCHORS || '^(Scrub anchor|Section Card|Scrub gap)');
const TRACK = new RegExp(process.env.PROBE_TRACK_LAYER || 'Orb');
const DOWNLOAD_TEXT = process.env.PROBE_DOWNLOAD_TEXT || 'Download image';
const [url, outdir, w, h, motion, shots] = process.argv.slice(2);
const tag = `${w}x${h}-${motion}`;
const dir = path.join(outdir, tag);
fs.mkdirSync(dir, { recursive: true });
const browser = await chromium.launch({ channel: 'chrome' }); // real Chrome: H.264 decode
const ctx = await browser.newContext({ viewport: { width: +w, height: +h }, reducedMotion: motion, acceptDownloads: true, isMobile: +w < 600, hasTouch: +w < 600 });
const page = await ctx.newPage();
const net = [];
page.on('response', (r) => net.push([r.status(), r.request().resourceType(), r.headers()['content-type'] || '', r.headers()['content-length'] || '', r.url()].join('\t')));
const errors = [];
page.on('pageerror', (e) => errors.push(e.message.slice(0, 200)));

await page.goto(url, { waitUntil: 'load', timeout: 90000 });
await page.waitForTimeout(4000);

const sample = () => page.evaluate(() => {
  const vh = innerHeight;
  const inView = (el) => { const r = el.getBoundingClientRect(); return r.bottom > 0 && r.top < vh && r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden'; };
  const layer = (el) => { const n = el.closest('[data-framer-name]'); return n ? n.getAttribute('data-framer-name').slice(0, 60) : ''; };
  const videos = [...document.querySelectorAll('video')].filter(inView).map((v) => ({
    src: (v.currentSrc || v.src || '').split('/').pop(), t: +v.currentTime.toFixed(2), dur: +(v.duration || 0).toFixed(2),
    paused: v.paused, loop: v.loop, rate: v.playbackRate, ready: v.readyState, layer: layer(v),
  }));
  const canvases = [...document.querySelectorAll('canvas')].filter(inView).map((c) => ({ w: c.width, h: c.height, layer: layer(c) }));
  const tracked = [...document.querySelectorAll('img')].filter((i) => inView(i) && TRACK.test(layer(i))).map((i) => (i.currentSrc || i.src).split('/').pop());
  const anchors = [...document.querySelectorAll('[data-framer-name]')].filter((n) => ANCHORS.test(n.getAttribute('data-framer-name')) && inView(n)).map((n) => n.getAttribute('data-framer-name').slice(0, 70));
  return { y: Math.round(scrollY), docH: document.documentElement.scrollHeight, videos, canvases, tracked: tracked.slice(0, 3), anchors };
});

const steps = fs.createWriteStream(path.join(dir, 'steps.jsonl'));
let i = 0, last = -1, same = 0, stepsWithAnchor = 0, stepsWithTracked = 0;
await page.mouse.move(+w / 2, +h / 2);
while (i < 400) {
  const s = await sample();
  s.i = i;
  if (s.anchors.length) stepsWithAnchor++;
  if (s.tracked.length) stepsWithTracked++;
  steps.write(JSON.stringify(s) + '\n');
  if (shots && i % 2 === 0) await page.screenshot({ path: path.join(dir, `step-${String(i).padStart(3, '0')}.jpg`), type: 'jpeg', quality: 60 });
  same = s.y === last ? same + 1 : 0;
  if (same >= 4) break; // bottom reached
  last = s.y;
  await page.mouse.wheel(0, Math.round(+h * 0.5)); // wheel, so a smooth-scroll library sees real input
  await page.waitForTimeout(500);
  i++;
}
steps.end();

// One "Download image" control: what does it hand back?
const dl = { found: false };
try {
  const btn = page.getByText(DOWNLOAD_TEXT, { exact: true }).first();
  if (await btn.count()) {
    dl.found = true;
    await btn.scrollIntoViewIfNeeded();
    const before = net.length;
    const [d] = await Promise.all([page.waitForEvent('download', { timeout: 10000 }), btn.click({ force: true })]);
    const p = path.join(dir, 'download-' + d.suggestedFilename());
    await d.saveAs(p);
    dl.filename = d.suggestedFilename(); dl.url = d.url().slice(0, 120); dl.bytes = fs.statSync(p).size;
    dl.requestsDuringClick = net.slice(before).map((l) => l.split('\t').slice(1, 5).join(' ')).slice(0, 10);
  }
} catch (e) { dl.error = e.message.slice(0, 200); }
fs.writeFileSync(path.join(dir, 'download.json'), JSON.stringify(dl, null, 2));
fs.writeFileSync(path.join(dir, 'network.tsv'), 'status\ttype\tcontent-type\tcontent-length\turl\n' + net.join('\n') + '\n');
const summary = { tag, steps: i, finalY: last, requests: net.length, errors, stepsWithAnchor, stepsWithTracked, downloadFound: dl.found };
fs.writeFileSync(path.join(dir, 'summary.json'), JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary));
await browser.close();
