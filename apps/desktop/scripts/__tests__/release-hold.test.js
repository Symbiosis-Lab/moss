// The steps of release.yml's `prepare` job that stop a release, run as the workflow runs them.

import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, beforeEach, expect, test } from 'vitest';

const workflow = readFileSync(resolve(import.meta.dirname, '../../../../.github/workflows/release.yml'), 'utf8');
const prepare = workflow.slice(workflow.indexOf('\n  prepare:'), workflow.indexOf('\n  build-linux-cli:'));

function step(name) {
  const [, body] = prepare.split(`      - name: ${name}\n`);
  return body.split(/\n(?=\s*\n| {0,6}\S)/)[0];
}

let folder;
beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), 'release-hold-'));
  mkdirSync(join(folder, 'scripts'));
});
afterEach(() => rmSync(folder, { recursive: true }));

test('a release stops while the hold file exists, and says what it waits for', () => {
  const script = step('Nothing holds this release').split('run: |\n')[1];
  const run = () => spawnSync('bash', ['-e', '-c', script], { cwd: folder, encoding: 'utf8' });
  expect(run()).toMatchObject({ status: 0, stdout: '' });
  writeFileSync(join(folder, 'scripts/release-hold.md'), 'waits for the service');
  const held = run();
  expect(held.status).toBe(1);
  expect(held.stdout).toContain('waits for the service');
});

test.each(['Nothing holds this release', 'Production has every route this release uses'])('"%s" runs for every release and not for a dry run', (name) => {
  expect(step(name).match(/^ *if: .*$/gm)).toEqual(["        if: steps.kind.outputs.dry_run != 'true'"]);
  expect(step(name)).not.toContain('continue-on-error');
});
