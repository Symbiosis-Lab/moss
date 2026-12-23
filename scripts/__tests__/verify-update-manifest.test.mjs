// The update-manifest check, alone and as release.yml runs it. The fixtures are
// one file signed by two throwaway keys: trusted.pub and next.pub. Needs minisign.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const fixtures = join(root, 'scripts/__tests__/fixtures/update-manifest');
const script = join(root, 'scripts/verify-update-manifest.sh');
const pubkey = (name) => readFileSync(join(fixtures, name), 'utf8').trim();
const trusted = pubkey('trusted.pub');
const next = pubkey('next.pub');

// Hook-run tests inherit GIT_DIR and friends, which would point git at this repo.
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('GIT_')));

function release({ sig = 'signed-by-trusted.sig', version = '0.15.34', file = 'update.tar.gz', tamper = null } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'update-manifest-'));
  mkdirSync(join(dir, 'release'));
  copyFileSync(join(fixtures, 'update.tar.gz'), join(dir, 'release', 'update.tar.gz'));
  let signature = readFileSync(join(fixtures, sig), 'utf8').trim();
  if (tamper) signature = Buffer.from(tamper(Buffer.from(signature, 'base64').toString())).toString('base64');
  const url = `https://example.invalid/releases/download/v${version}/${file}`;
  const manifest = { version, platforms: { 'darwin-aarch64': { signature, url } } };
  writeFileSync(join(dir, 'latest.json'), JSON.stringify(manifest));
  return dir;
}

const check = (dir, last = '0.15.32') =>
  spawnSync('bash', [script, join(dir, 'latest.json'), join(dir, 'release'), trusted, last], { env, encoding: 'utf8' });

test('a manifest signed with the trusted key passes', () => {
  const r = check(release());
  assert.equal(r.status, 0, r.stderr);
});

test('a manifest signed with another key fails', () => {
  const r = check(release({ sig: 'signed-by-other.sig' }));
  assert.equal(r.status, 1);
  assert.match(r.stderr, /key id/i);
});

test('a changed update file fails its signature', () => {
  const dir = release();
  writeFileSync(join(dir, 'release', 'update.tar.gz'), 'something else\n');
  assert.equal(check(dir).status, 1);
});

test('an edited trusted comment fails the comment signature', () => {
  const r = check(release({ tamper: (s) => s.replace('timestamp:', 'timestamp:1') }));
  assert.equal(r.status, 1);
  assert.match(r.stderr, /comment/i);
});

test('a signature for another version fails', () => {
  const r = check(release({ sig: 'signed-for-another-version.sig' }));
  assert.match(r.stderr, /does not name version 0\.15\.34/);
});

test('a URL naming an unstaged file fails', () => {
  assert.match(check(release({ file: 'update-elsewhere.tar.gz' })).stderr, /is not among the staged files/);
});

test('a version not above the last release fails, and an rc sorts below its release', () => {
  assert.match(check(release({ version: '0.15.32' })).stderr, /not higher than the last published release/);
  assert.match(check(release({ version: '0.15.34-rc.2' }), 'v0.15.34').stderr, /not higher/);
  assert.match(check(release({ version: '0.15.34-rc.2' }), 'v0.15.33').stderr, /does not name version/);
});

// A step's run block from release.yml, found by its name.
function step(name) {
  const lines = readFileSync(join(root, '.github/workflows/release.yml'), 'utf8').split('\n');
  const start = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  assert.ok(start > 0, `release.yml has no step "${name}"`);
  const run = lines.findIndex((l, i) => i > start && l.trim() === 'run: |');
  const indent = lines[run + 1].match(/^ */)[0];
  const body = [];
  for (const l of lines.slice(run + 1)) {
    if (l.trim() && !l.startsWith(indent)) break;
    body.push(l.slice(indent.length));
  }
  return { start, body: body.join('\n') };
}

// Runs the prepare job's key step and then the guard step in a stand-in
// checkout: its last published tag trusts `tagKey` (no desktop config when
// null), its head names `headKey`, and `gh` answers that tag.
function runRelease(dir, { tagKey = trusted, headKey = next, pinned = '', tag = 'v0.15.32' } = {}) {
  const git = (...args) => spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], { cwd: dir, env });
  const conf = join(dir, 'crates/moss-desktop/tauri.conf.json');
  mkdirSync(dirname(conf), { recursive: true });
  git('init', '-q');
  if (tagKey) {
    writeFileSync(conf, JSON.stringify({ plugins: { updater: { pubkey: tagKey } } }));
    git('add', 'crates');
  }
  git('commit', '-qm', 'last release', '--allow-empty');
  git('tag', tag);
  writeFileSync(conf, JSON.stringify({ plugins: { updater: { pubkey: headKey } } }));
  mkdirSync(join(dir, 'scripts'));
  copyFileSync(script, join(dir, 'scripts/verify-update-manifest.sh'));
  mkdirSync(join(dir, 'bin'));
  writeFileSync(join(dir, 'bin/gh'), `#!/bin/sh\necho ${tag}\n`);
  chmodSync(join(dir, 'bin/gh'), 0o755);
  const base = { ...env, PATH: `${join(dir, 'bin')}:${env.PATH}`, RUNNER_TEMP: dir, GITHUB_REPOSITORY: 'example/moss' };

  const output = join(dir, 'github-output');
  writeFileSync(output, '');
  const keys = spawnSync('bash', ['-c', step('The updater key installed apps trust').body], {
    cwd: dir, encoding: 'utf8',
    env: { ...base, APP: 'crates/moss-desktop', GITHUB_OUTPUT: output, UNTRACKED_RELEASE: 'v0.15.32', UNTRACKED_RELEASE_PUBKEY: pinned },
  });
  if (keys.status !== 0) return { ...keys, out: {} };
  const out = Object.fromEntries(readFileSync(output, 'utf8').trim().split('\n').map((l) => l.split(/=(.*)/s).slice(0, 2)));

  const guard = step('Check the update files against the key installed apps trust');
  assert.ok(guard.start < step('Create the draft release').start, 'the guard runs before the draft release is created');
  const r = spawnSync('bash', ['-c', guard.body], {
    cwd: dir, encoding: 'utf8', env: { ...base, TRUSTED_PUBKEY: out.trusted_pubkey, LAST_RELEASE: out.last_release },
  });
  return { ...r, out };
}

test('release.yml stops a release whose update files installed apps would reject', () => {
  const r = runRelease(release({ sig: 'signed-by-other.sig' }));
  assert.equal(r.status, 1, r.stdout + r.stderr);
});

test('release.yml passes a release signed with the key installed apps trust', () => {
  const r = runRelease(release());
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.equal(r.out.last_release, 'v0.15.32');
});

test('release.yml falls back to the pinned key when the last tag has no desktop config', () => {
  assert.equal(runRelease(release(), { tagKey: null, pinned: trusted }).status, 0);
  assert.equal(runRelease(release({ sig: 'signed-by-other.sig' }), { tagKey: null, pinned: trusted }).status, 1);
});

test('the next-key probe runs only while the head names a key apps do not trust yet', () => {
  const moving = runRelease(release()).out;
  assert.notEqual(moving.next_key_id, moving.trusted_key_id);
  assert.match(moving.trusted_key_id, /^[0-9A-F]{16}$/);
  const settled = runRelease(release(), { headKey: trusted }).out;
  assert.equal(settled.next_key_id, settled.trusted_key_id);
  const probe = readFileSync(join(root, '.github/workflows/release.yml'), 'utf8');
  assert.match(probe, /name: Prove the next updater key signs\n\s+if: needs\.prepare\.outputs\.next_key_id != needs\.prepare\.outputs\.trusted_key_id/);
});

test('a later release missing its desktop config fails instead of trusting the pinned key', () => {
  const r = runRelease(release(), { tagKey: null, pinned: trusted, tag: 'v0.15.33' });
  assert.equal(r.status, 1);
  assert.match(r.stdout + r.stderr, /cannot tell which updater key/);
});
