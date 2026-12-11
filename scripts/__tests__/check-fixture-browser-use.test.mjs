// Tests for scripts/check-fixture-browser-use.mjs. Run: node --test scripts/__tests__/check-fixture-browser-use.test.mjs
import { it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'check-fixture-browser-use.mjs');

function run(rel, text) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'fixture-browser-use-'));
  const file = path.join(root, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
  const r = spawnSync('node', [SCRIPT, root], { encoding: 'utf8' });
  fs.rmSync(root, { recursive: true, force: true });
  return r;
}

it('refuses browser.newContext in a site gate', () => {
  const r = run('tests/render-gates/site/a.spec.ts', 'const c = await browser.newContext({});\n');
  assert.equal(r.status, 1);
  assert.match(r.stderr, /a\.spec\.ts:1/);
});

it('refuses browser.newPage in a desktop gate', () => {
  assert.equal(run('apps/desktop/tests/render-gates/editor/b.spec.ts', 'await browser.newPage();\n').status, 1);
});

it('accepts holder.newContext and a page-level context.newPage', () => {
  assert.equal(run('tests/render-gates/site/c.spec.ts', 'await holder.newContext({}); await context.newPage();\n').status, 0);
});
