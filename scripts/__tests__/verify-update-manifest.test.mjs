// The update-manifest check, alone and as release.yml runs it. The fixtures are
// one file signed by two throwaway keys: trusted.pub and next.pub. Needs minisign.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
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
function runRelease(dir, { tagKey = trusted, headKey = trusted, tag = 'v0.15.32', prerelease = 'false', published = true } = {}) {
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

  copyFileSync(join(dir, 'latest.json'), join(dir, 'latest-v2.json'));
  if (published) for (const f of ['latest.json', 'latest-v2.json']) copyFileSync(join(dir, 'latest.json'), join(dir, 'release', f));

  const output = join(dir, 'github-output');
  writeFileSync(output, '');
  const keys = spawnSync('bash', ['-c', step('The updater key installed apps trust').body], {
    cwd: dir, encoding: 'utf8',
    env: { ...base, APP: 'crates/moss-desktop', GITHUB_OUTPUT: output },
  });
  if (keys.status !== 0) return { ...keys, out: {} };
  const out = Object.fromEntries(readFileSync(output, 'utf8').trim().split('\n').map((l) => l.split(/=(.*)/s).slice(0, 2)));

  const guard = step('Check the update files against the keys installed apps trust');
  assert.ok(guard.start < step('Create the draft release').start, 'the guard runs before the draft release is created');
  const r = spawnSync('bash', ['-c', guard.body], {
    cwd: dir, encoding: 'utf8', env: { ...base, TRUSTED_PUBKEY: out.trusted_pubkey, LAST_RELEASE: out.last_release, PRERELEASE: prerelease, VERSION: '0.15.34' },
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

test('a release without the manifest this app asks for stops, and a candidate needs none', () => {
  assert.notEqual(runRelease(release(), { published: false }).status, 0);
  assert.equal(runRelease(release(), { published: false, prerelease: 'true' }).status, 0);
  assert.equal(runRelease(release({ sig: 'signed-by-other.sig' }), { published: false, prerelease: 'true' }).status, 1);
});

test('a release whose app trusts a key installed apps do not stops', () => {
  const r = runRelease(release(), { headKey: next });
  assert.equal(r.status, 1);
  assert.match(r.stdout + r.stderr, /names an updater key v0\.15\.32 does not trust/);
});

test('a release after a tag without desktop config fails instead of guessing the key', () => {
  const r = runRelease(release(), { tagKey: null });
  assert.equal(r.status, 1);
  assert.match(r.stdout + r.stderr, /cannot tell which updater key/);
});

test('every platform signs with the key the app trusts, and 0.15.37 with the old one too', () => {
  const workflow = readFileSync(join(root, '.github/workflows/release.yml'), 'utf8');
  const secrets = (name) => [...workflow.matchAll(new RegExp(`${name}: \\$\\{\\{ (.+) \\}\\}`, 'g'))].map((m) => m[1]);
  assert.deepEqual(secrets('TAURI_SIGNING_PRIVATE_KEY_BASE64'), Array(3).fill('secrets.TAURI_SIGNING_NEXT_KEY_BASE64'));
  assert.deepEqual(secrets('TAURI_SIGNING_OLD_KEY_BASE64'), Array(3).fill("needs.prepare.outputs.version == '0.15.37' && secrets.TAURI_SIGNING_PRIVATE_KEY_BASE64 || ''"));
  const uploaded = (ext) => workflow.split('\n').filter((l) => l.trim().endsWith(ext)).length;
  assert.equal(uploaded('.old-key.sig'), 4);
});

// Runs the manifest step over stand-in signatures and returns the release folder.
function writeManifests({ prerelease = 'false', version = '0.15.37' } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'update-manifest-'));
  for (const d of ['release', 'scripts']) mkdirSync(join(dir, d));
  for (const f of ['moss.app.tar.gz', 'moss-aarch64.app.tar.gz', 'moss-x86_64.app.tar.gz', 'setup.exe', 'moss.deb', 'moss.AppImage']) {
    writeFileSync(join(dir, `${f}.sig`), `new signature of ${f}`);
    if (version === '0.15.37') writeFileSync(join(dir, `${f}.old-key.sig`), `old signature of ${f}`);
  }
  writeFileSync(join(dir, 'scripts/frozen-update-manifest.sh'), 'echo "frozen $1" > "$2"\n');
  const git = (...args) => spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], { cwd: dir, env });
  git('init', '-q');
  git('commit', '-qm', 'release', '--allow-empty');
  const r = spawnSync('bash', ['-c', step('Write the update manifests').body], {
    cwd: dir, encoding: 'utf8',
    env: {
      ...env, RUNNER_TEMP: dir, GITHUB_SHA: 'HEAD', GITHUB_REPOSITORY: 'Symbiosis-Lab/moss', VERSION: version, TAG: `v${version}`,
      PRERELEASE: prerelease, DRY_RUN: 'false', APP_DIR: dir, SETUP_EXE: join(dir, 'setup.exe'), DEB: join(dir, 'moss.deb'), APPIMAGE: join(dir, 'moss.AppImage'),
    },
  });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  return join(dir, 'release');
}

test('0.15.37 publishes one manifest per key, and starts with 0.15.36 for apps on 0.15.35', () => {
  const files = writeManifests();
  const read = (f) => readFileSync(join(files, f), 'utf8');
  const signatures = (f) => Object.values(JSON.parse(read(f)).platforms).map((p) => p.signature.split(' ')[0]);
  assert.deepEqual(signatures('latest-v2.json'), Array(6).fill('new'));
  assert.deepEqual(signatures('latest-0.15.37.json'), Array(6).fill('old'));
  assert.equal(read('latest.json'), 'frozen 0.15.36\n');
  assert.match(step('Check the update files against the keys installed apps trust').body, /"\$DIR\/latest-0\.15\.37\.json" release "\$\(cat scripts\/updater-keys\/up-to-0\.15\.32\.pub/);
});

test('the app and the installer ask for the manifest signed with the new key', () => {
  const { endpoints } = JSON.parse(readFileSync(join(root, 'crates/moss-desktop/tauri.conf.json'), 'utf8')).plugins.updater;
  const installer = readFileSync(join(root, 'crates/moss-cli/src/desktop.rs'), 'utf8').match(/const MANIFEST_URL: &str =\s*"([^"]+)"/)[1];
  assert.deepEqual([...endpoints, installer], Array(2).fill('https://github.com/Symbiosis-Lab/moss/releases/latest/download/latest-v2.json'));
});

test('a later release carries the frozen manifest of 0.15.37 for older apps', () => {
  const files = writeManifests({ version: '0.15.38' });
  assert.equal(readFileSync(join(files, 'latest.json'), 'utf8'), 'frozen 0.15.37\n');
  assert.equal(JSON.parse(readFileSync(join(files, 'latest-v2.json'), 'utf8')).version, '0.15.38');
  assert.deepEqual(readdirSync(files).sort(), ['latest-v2.json', 'latest.json']);
});

test('a candidate carries no manifest', () => {
  assert.deepEqual(readdirSync(writeManifests({ prerelease: 'true' })), []);
});
