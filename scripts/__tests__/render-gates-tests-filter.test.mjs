// render-gates.sh with RENDER_GATES_TESTS: one gate runs only the named tests, and no other way of running takes it.
// A stub `npx` stands in for Playwright and logs its arguments.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('../render-gates.sh', import.meta.url));
const TESTS = 'tests/render-gates/site/hero-slide.spec.ts:12 tests/render-gates/site/hero-slide.spec.ts:40';

function run(args, tests = TESTS) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'render-gates-tests-'));
  const log = path.join(dir, 'calls');
  fs.writeFileSync(log, '');
  fs.writeFileSync(path.join(dir, 'npx'), `#!/bin/bash\necho "$*" >> "${log}"\n`, { mode: 0o755 });
  fs.writeFileSync(path.join(dir, 'probe.mjs'), '');
  const r = spawnSync('bash', [SCRIPT, ...args], {
    encoding: 'utf8',
    env: {
      ...process.env, PATH: `${dir}:${process.env.PATH}`, MOSS_BIN: '/usr/bin/true', RENDER_GATES_TESTS: tests,
      RENDER_GATES_LAUNCH_PROBE: path.join(dir, 'probe.mjs'), RENDER_GATES_TIMES: path.join(dir, 'times.tsv'),
      RENDER_GATES_LOGS: path.join(dir, 'logs'),
    },
  });
  const calls = fs.readFileSync(log, 'utf8').split('\n').filter(Boolean);
  fs.rmSync(dir, { recursive: true, force: true });
  return { status: r.status, err: r.stderr, calls };
}

test('one gate runs only the named tests, each its own argument', () => {
  const { status, calls } = run(['hero-slide', '--project', 'webkit']);
  assert.equal(status, 0);
  const played = calls.filter((c) => !c.includes('--list'));
  assert.equal(played.length, 1);
  assert.ok(played[0].includes('--project=webkit') && played[0].endsWith(` ${TESTS}`), played[0]);
});

test('without the variable nothing is added', () => {
  const { status, calls } = run(['hero-slide'], '');
  assert.equal(status, 0);
  assert.ok(calls.length === 1 && !calls[0].includes('.spec.ts'), calls.join('\n'));
});

for (const [why, args] of [
  ['--select, which would store a partial run as green', ['--select', 'hero-slide']],
  ['--select-shadow', ['--select-shadow', 'hero-slide']],
  ['two gates', ['hero-slide', 'edge-clamp']],
  ['a whole group', ['--group', 'nobuild']],
]) {
  test(`refused with ${why}, before anything runs`, () => {
    const { status, err, calls } = run(args);
    assert.equal(status, 1);
    assert.match(err, /RENDER_GATES_TESTS/);
    assert.deepEqual(calls, []);
  });
}
