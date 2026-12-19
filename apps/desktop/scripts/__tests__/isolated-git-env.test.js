// The helper must keep git commands inside the temp repo even when the
// environment points GIT_DIR at another repository, as it does inside a hook.
// The sentinel is a bare repo under the OS temp dir, never a real checkout.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { isolatedGitEnv } from './support/isolated-git-env.mjs';

const plain = (cwd, env, ...args) => execFileSync('git', args, { cwd, env, encoding: 'utf8' });
let root;
let sentinel;
let work;
let saved;

beforeEach(() => {
  root = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), 'isolated-git-'));
  sentinel = path.join(root, 'sentinel.git');
  work = path.join(root, 'work');
  fs.mkdirSync(work);
  execFileSync('git', ['init', '-q', '--bare', sentinel], { env: isolatedGitEnv() });
  saved = process.env;
});
afterEach(() => {
  process.env = saved;
  fs.rmSync(root, { recursive: true, force: true });
});

const snapshot = () => ({
  config: plain(root, isolatedGitEnv(), '--git-dir', sentinel, 'config', '--list'),
  refs: plain(root, isolatedGitEnv(), '--git-dir', sentinel, 'for-each-ref'),
});

test('git run with isolatedGitEnv() leaves a GIT_DIR sentinel untouched', () => {
  const before = snapshot();
  // The hook scenario: the parent environment redirects git at another repo.
  const hookEnv = { ...process.env, GIT_DIR: sentinel, GIT_INDEX_FILE: path.join(sentinel, 'index') };
  const env = isolatedGitEnv(hookEnv);
  expect(env.GIT_DIR).toBeUndefined();
  expect(env.GIT_INDEX_FILE).toBeUndefined();

  plain(work, env, 'init', '-q');
  plain(work, env, 'config', 'core.bare', 'false');
  plain(work, env, 'commit', '-q', '--allow-empty', '-m', 'in the temp repo');

  expect(snapshot()).toEqual(before);
  expect(plain(work, env, 'log', '-1', '--format=%s').trim()).toBe('in the temp repo');
  expect(fs.existsSync(path.join(work, '.git'))).toBe(true);
});
