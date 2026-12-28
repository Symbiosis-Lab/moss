import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { engineLine, install, readPin, stampProblem } from '../sync-playground.mjs';

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'sync-playground-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const src = join(dir, 'src');
  mkdirSync(src);
  writeFileSync(join(src, 'index.html'), '<!doctype html>');
  writeFileSync(join(src, 'sw.js'), '// sw');
  execFileSync('tar', ['-czf', join(dir, 'p.tar.gz'), '-C', src, '.']);
  const tarball = readFileSync(join(dir, 'p.tar.gz'));
  const pin = { repo: 'o/r', tag: 't1', asset: 'p.tar.gz', sha256: createHash('sha256').update(tarball).digest('hex') };
  return { dest: join(dir, 'playground'), tarball, pin };
}

test('the pinned tarball installs, replaces the old folder and stamps it', (t) => {
  const { dest, tarball, pin } = fixture(t);
  mkdirSync(dest);
  writeFileSync(join(dest, 'stale.js'), 'old');
  assert.match(stampProblem(pin, dest), /no installed playground/);
  install(tarball, pin, dest);
  assert.equal(readFileSync(join(dest, 'index.html'), 'utf8'), '<!doctype html>');
  assert.throws(() => readFileSync(join(dest, 'stale.js')));
  assert.equal(stampProblem(pin, dest), null);
});

test('a tarball whose sha256 is not the pin is refused and the folder is left alone', (t) => {
  const { dest, tarball, pin } = fixture(t);
  mkdirSync(dest);
  writeFileSync(join(dest, 'keep.js'), 'kept');
  assert.throws(() => install(tarball, { ...pin, sha256: '0'.repeat(64) }, dest), /not installed/);
  assert.equal(readFileSync(join(dest, 'keep.js'), 'utf8'), 'kept');
});

test('a folder from another release fails the check', (t) => {
  const { dest, tarball, pin } = fixture(t);
  install(tarball, pin, dest);
  assert.match(stampProblem({ ...pin, tag: 't2', sha256: 'f'.repeat(64) }, dest), /holds t1, not the pinned t2/);
});

test('the pin names the release and the source its engine was built from', () => {
  const pin = readPin();
  for (const key of ['repo', 'tag', 'asset']) assert.equal(typeof pin[key], 'string', key);
  assert.match(pin.sha256, /^[0-9a-f]{64}$/);
  assert.match(pin.source.commit, /^[0-9a-f]{40}$/);
  assert.match(pin.source.patchSha256, /^[0-9a-f]{64}$/);
  assert.match(engineLine(pin), /^engine built \d{4}-\d\d-\d\d \(\d+ days ago\) from moss [0-9a-f]{12} plus /);
});

test('the engine line counts whole days since the build', () => {
  const pin = { built: '2026-12-16', source: { commit: 'a'.repeat(40), patch: 'p.br' } };
  assert.equal(engineLine(pin, new Date('2027-01-15T10:00:00Z')), 'engine built 2026-12-16 (30 days ago) from moss aaaaaaaaaaaa plus p.br');
});
