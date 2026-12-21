// Capture WebKit before/after screenshots of the file-tree layout (the engine
// that matters — the bug is WebKit-only). Output to target/test-tmp/ (in-repo).
import { webkit } from 'playwright';

const BASE = 'http://localhost:8767/playwright/fixtures/file-tree-fixed-indent';
const OUT = 'target/test-tmp';

const b = await webkit.launch();

// AFTER: real shipped editor.css/file-tree.css (fixed-indent), body scrolled.
{
  const p = await b.newPage({ viewport: { width: 360, height: 560 } });
  await p.goto(`${BASE}/live-css.html`, { waitUntil: 'networkidle' });
  await p.waitForSelector('.nav-body .seg');
  await p.evaluate(() => { (document.querySelector('.nav-body')).scrollTop = 40; });
  await p.waitForTimeout(150);
  await p.screenshot({ path: `${OUT}/tree-after-webkit.png` });
  await p.close();
}

// BEFORE vs AFTER side-by-side (index.html: BEFORE = real subgrid, AFTER = fixed-indent),
// scrolled — shows the ~41px WebKit shear on the left, aligned spine on the right.
{
  const p = await b.newPage({ viewport: { width: 920, height: 680 } });
  await p.goto(`${BASE}/index.html`, { waitUntil: 'networkidle' });
  await p.waitForFunction(() => window.__measure !== undefined, { timeout: 5000 });
  await p.evaluate(() => document.querySelectorAll('.nav-body').forEach(b => (b).scrollTop = 30));
  await p.waitForTimeout(150);
  await p.screenshot({ path: `${OUT}/tree-beforeafter-webkit.png` });
  await p.close();
}

await b.close();
console.log('wrote screenshots to', OUT);
