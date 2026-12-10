// Launch each named engine once, as the render gates do, and open a page.
// Exit 1 naming each engine that cannot, so a run refuses in seconds instead
// of failing every test on a 30-second launch timeout. Unknown names are not
// engines and are ignored.
//
//   node scripts/browser-launch-probe.mjs chromium webkit firefox
import { chromium, webkit, firefox } from '@playwright/test';
import { launchOptions } from '../playwright/engine-launch.mjs';

const TYPES = { chromium, webkit, firefox };
const engines = process.argv.slice(2).filter((name) => name in TYPES);

const dead = (await Promise.all(engines.map(async (engine) => {
  try {
    const browser = await TYPES[engine].launch(launchOptions(engine));
    try {
      await (await browser.newPage()).setContent('<p>ok</p>');
    } finally {
      await browser.close();
    }
    return null;
  } catch (error) {
    return `LAUNCH-DEAD ${engine}: ${String(error).split('\n')[0]}`;
  }
}))).filter(Boolean);

for (const line of dead) console.error(line);
process.exit(dead.length ? 1 : 0);
