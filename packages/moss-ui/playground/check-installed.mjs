// Open an installed playground, edit a page and see the edit in the rebuilt preview.
//   node packages/moss-ui/playground/check-installed.mjs [folder]     default: site/docs/playground
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, webkit } from '@playwright/test';

const folder = resolve(process.argv[2] ?? fileURLToPath(new URL('../../../site/docs/playground', import.meta.url)));
const port = await new Promise((done) => {
  const probe = createServer().listen(0, '127.0.0.1', () => { const { port } = probe.address(); probe.close(() => done(port)); });
});
const server = spawn(process.execPath, [fileURLToPath(new URL('server.mjs', import.meta.url)), String(port), folder], { stdio: 'inherit' });
const url = `http://localhost:${port}/docs/playground/`;

async function check(name, engine) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    page.setDefaultTimeout(90_000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(url);
    const preview = page.frameLocator('#moss-preview-iframe');
    await preview.locator('h1', { hasText: 'Garden Journal' }).waitFor();
    const added = `Checked in ${name}`;
    const text = page.frameLocator('#moss-docs-editor').locator('.cm-content');
    await text.click();
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.type(`\n\n${added}`);
    await preview.getByText(added).waitFor();
    assert.deepEqual(errors, [], `${name}: page errors`);
    console.log(`${name}: an edit reached the rebuilt preview`);
  } finally {
    await browser.close();
  }
}

try {
  for (let tries = 0; ; tries++) {
    try { await fetch(url); break; } catch (error) { if (tries === 50) throw error; await new Promise((r) => setTimeout(r, 100)); }
  }
  await Promise.all([check('chromium', chromium), check('webkit', webkit)]);
} finally {
  server.kill();
}
