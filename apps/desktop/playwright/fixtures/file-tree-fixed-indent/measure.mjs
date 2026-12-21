// Dual-engine ground-truth measurement for the file-tree layout harness.
// Loads the BEFORE (subgrid) vs AFTER (fixed-indent) page in Chromium AND
// WebKit (Tauri's engine) and prints window.__measure for each.
import { chromium, webkit } from 'playwright';

const URL = 'http://localhost:8767/playwright/fixtures/file-tree-fixed-indent/index.html';

async function measure(engine, name) {
  const browser = await engine.launch();
  const page = await browser.newPage({ viewport: { width: 900, height: 680 } });
  await page.goto(URL, { waitUntil: 'networkidle' });
  await page.waitForFunction(() => window.__measure !== undefined, { timeout: 5000 });
  const m = await page.evaluate(() => window.__measure);
  await page.screenshot({ path: `playwright/fixtures/file-tree-fixed-indent/shot-${name}.png` });
  await browser.close();
  return m;
}

for (const [engine, name] of [[chromium, 'chromium'], [webkit, 'webkit']]) {
  const m = await measure(engine, name);
  console.log(`\n================ ${name.toUpperCase()} ================`);
  for (const which of ['before', 'after']) {
    console.log(`--- ${which} ---`);
    for (const r of m[which].aligned) {
      console.log(`  depth ${r.depth}: bcChevX=${r.bcChevX}  treeChevX=${r.treeChevX}  Δ=${r.deltaPx}px`);
    }
    const h = m[which].hairline;
    console.log(`  hairline: stripRight=${h.stripRightPx} panelRight=${h.panelRightPx} reachesEdge=${h.reachesEdge}`);
  }
}
