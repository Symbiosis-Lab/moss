// render-gates.sh ends a gate early once its first failures share one cause, and only then.
// The gate is a browserless fixture run by real Playwright (playwright/early-stop-fixture.config.ts, whose project `fixture` the launch probe ignores).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('../render-gates.sh', import.meta.url));
const GATE = 'early-stop-fixture';

function run(mode) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'render-gates-early-stop-'));
  const log = path.join(dir, 'ran');
  fs.writeFileSync(log, '');
  const r = spawnSync('/bin/bash', [SCRIPT, '--project', 'fixture', GATE], {
    encoding: 'utf8',
    env: {
      ...process.env, FIXTURE_MODE: mode, FIXTURE_LOG: log, FIXTURE_OUT: path.join(dir, 'out'),
      RENDER_GATES_TIMES: path.join(dir, 'times.tsv'), RENDER_GATES_LOGS: path.join(dir, 'logs'),
    },
  });
  const ran = fs.readFileSync(log, 'utf8').trim().split('\n').filter(Boolean);
  fs.rmSync(dir, { recursive: true, force: true });
  return { status: r.status, output: r.stdout + r.stderr, ran };
}

test('a gate whose first failures share one cause stops there, red', () => {
  const { status, output, ran } = run('one');
  assert.equal(status, 1, output);
  assert.match(output, /STOPPED: the first 3 failures share one cause/);
  assert.ok(ran.length < 6, `ran ${ran.length} of 12 tests:\n${output}`);
});

test('failures with different causes run every test', () => {
  const { status, output, ran } = run('mixed');
  assert.equal(status, 1, output);
  assert.doesNotMatch(output, /STOPPED/);
  assert.equal(ran.length, 12, output);
});

test('one matcher failing at different lines is different causes, and runs every test', () => {
  const { status, output, ran } = run('matcher');
  assert.equal(status, 1, output);
  assert.doesNotMatch(output, /STOPPED/);
  assert.equal(ran.length, 12, output);
});

test('flakes a retry passes never stop the gate, which stays green', () => {
  const { status, output, ran } = run('flaky');
  assert.equal(status, 0, output);
  assert.doesNotMatch(output, /STOPPED/);
  assert.equal(ran.length, 24, output);
});
