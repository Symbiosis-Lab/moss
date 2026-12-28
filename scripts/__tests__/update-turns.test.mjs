// The two manifests latest.json takes turns with, over a stand-in `gh` whose
// releases are folders, with keys made here in place of the pinned ones.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const scripts = join(dirname(fileURLToPath(import.meta.url)), '..');
const FILES = {
  'darwin-aarch64': 'update-mac-apple-silicon.app.tar.gz', 'darwin-universal': 'update-mac.app.tar.gz', 'darwin-x86_64': 'update-mac-intel.app.tar.gz',
  'linux-x86_64-appimage': 'moss-linux.AppImage', 'linux-x86_64-deb': 'moss-linux.deb', 'windows-x86_64-nsis': 'moss-windows-setup.exe',
};
const DAY = 86400;

const run = (cmd, args, opts = {}) => {
  const r = spawnSync(cmd, args, { encoding: 'utf8', ...opts });
  assert.equal(r.status, 0, `${cmd}: ${r.error ?? ''}${r.stdout}${r.stderr}`);
};

// release view [tag] / download <tag> -p <name>... -D <dir> / upload <tag> <file>
const GH = `#!/bin/bash
set -eu
R=$FAKE_RELEASES; shift; verb=$1; shift
case $verb in
  view) case "$*" in *isDraft*) if [ -f "$R/$1/draft" ]; then echo true; else echo false; fi ;; v*) cat "$R/$1/published" ;; *) cat "$R/latest" ;; esac ;;
  download)
    tag=$1; shift; names=()
    while [ $# -gt 0 ]; do case $1 in -p) names+=("$2"); shift 2 ;; -D) dir=$2; shift 2 ;; *) shift ;; esac; done
    mkdir -p "$dir"; for n in "\${names[@]}"; do cp "$R/$tag/$n" "$dir/"; done ;;
  upload)
    echo "$1 $(basename "$2")" >> "$R/uploads"
    if [ -f "$R/upload-breaks" ]; then rm "$R/upload-breaks" "$R/$1/latest.json"; exit 1; fi
    cp "$2" "$R/$1/latest.json"
    if [ -f "$R/next-latest" ]; then mv "$R/next-latest" "$R/latest"; fi ;;
esac
`;

const base = mkdtempSync(join(tmpdir(), 'update-turns-'));
mkdirSync(join(base, 'scripts/updater-keys'), { recursive: true });
for (const f of ['frozen-update-manifest.sh', 'turn-update-manifest.sh', 'verify-update-manifest.sh']) copyFileSync(join(scripts, f), join(base, 'scripts', f));
for (const [key, file] of [['new', 'from-0.15.35.pub'], ['old', 'up-to-0.15.32.pub']]) {
  run('minisign', ['-G', '-W', '-f', '-p', join(base, `${key}.pub`), '-s', join(base, `${key}.key`)]);
  writeFileSync(join(base, 'scripts/updater-keys', file), readFileSync(join(base, `${key}.pub`)).toString('base64'));
}
mkdirSync(join(base, 'bin'));
writeFileSync(join(base, 'bin/gh'), GH, { mode: 0o755 });
makeRelease('0.15.36', 'new', ['latest-v2.json', 'latest.json'], -3 * DAY);
makeRelease('0.15.37', 'old', ['latest-0.15.37.json', 'latest.json'], 0);
writeFileSync(join(base, 'releases/latest'), 'v0.15.37\n');

function makeRelease(version, key, manifests, published) {
  const dir = join(base, `releases/v${version}`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'published'), String(published));
  const platforms = {};
  for (const [platform, name] of Object.entries(FILES)) {
    writeFileSync(join(dir, name), `${name} ${version}`);
    run('minisign', ['-S', '-W', '-s', join(base, `${key}.key`), '-m', join(dir, name), '-x', join(base, 'sig'), '-t', `timestamp:1\tfile:${name}\tversion:${version}`]);
    platforms[platform] = { signature: readFileSync(join(base, 'sig')).toString('base64'), url: `https://github.com/Symbiosis-Lab/moss/releases/download/v${version}/${name}` };
  }
  for (const m of manifests) writeFileSync(join(dir, m), JSON.stringify({ version, platforms }));
}

// A private copy of the releases, to change before a run.
function world(change = () => {}) {
  const dir = mkdtempSync(join(tmpdir(), 'update-turns-run-'));
  cpSync(join(base, 'releases'), dir, { recursive: true });
  const path = (...p) => join(dir, ...p);
  const sh = (script, args, extra = {}) => spawnSync('bash', [join(base, 'scripts', script), ...args], {
    encoding: 'utf8',
    env: { ...process.env, PATH: `${join(base, 'bin')}:${process.env.PATH}`, GITHUB_REPOSITORY: 'Symbiosis-Lab/moss', FAKE_RELEASES: dir, ...extra },
  });
  change(path);
  return {
    path,
    turn: (day, UPDATE_TURNS = 'on') => sh('turn-update-manifest.sh', [], { NOW: String(day * DAY + 60), UPDATE_TURNS }),
    frozen: (version) => sh('frozen-update-manifest.sh', [version, path('out.json')]),
    shown: (tag = 'v0.15.37') => JSON.parse(readFileSync(path(tag, 'latest.json'), 'utf8')).version,
    uploads: () => (existsSync(path('uploads')) ? readFileSync(path('uploads'), 'utf8').trim().split('\n') : []),
  };
}
const edit = (file, change) => {
  const m = JSON.parse(readFileSync(file, 'utf8'));
  change(m);
  writeFileSync(file, JSON.stringify(m));
};
const ok = (r) => assert.equal(r.status, 0, r.stdout + r.stderr);

test('both frozen manifests pass as published', () => {
  const w = world();
  for (const v of ['0.15.36', '0.15.37']) ok(w.frozen(v));
});

const FROZEN = 'v0.15.37/latest-0.15.37.json';
const refusals = {
  'another version': (m) => { m.version = '0.15.38'; },
  'a missing platform': (m) => { delete m.platforms['linux-x86_64-deb']; },
  'an extra platform': (m) => { m.platforms['windows-x86_64'] = m.platforms['windows-x86_64-nsis']; },
  'a URL on another tag': (m) => { const p = m.platforms['darwin-aarch64']; p.url = p.url.replace('v0.15.37', 'v0.15.36'); },
  'a URL on another host': (m) => { const p = m.platforms['darwin-aarch64']; p.url = p.url.replace('github.com', 'example.invalid'); },
};
for (const [name, change] of Object.entries(refusals)) {
  test(`a frozen manifest with ${name} is refused`, () => {
    const w = world((path) => edit(path(FROZEN), change));
    assert.equal(w.frozen('0.15.37').status, 1);
    assert.ok(!existsSync(w.path('out.json')));
  });
}

test('a frozen manifest signed with the other key is refused', () => {
  const swapSignatures = (path) => {
    const other = JSON.parse(readFileSync(path('v0.15.36/latest-v2.json'), 'utf8')).platforms;
    edit(path(FROZEN), (m) => { for (const p in m.platforms) m.platforms[p].signature = other[p].signature; });
  };
  const r = world(swapSignatures).frozen('0.15.37');
  assert.equal(r.status, 1);
  assert.match(r.stderr, /key id/i);
});

test('a changed update file is refused', () => {
  assert.equal(world((path) => writeFileSync(path('v0.15.37/moss-linux.deb'), 'x')).frozen('0.15.37').status, 1);
});

test('latest.json is 0.15.36 for days 7 and 8 of nine, and 0.15.37 otherwise and after the end', () => {
  const w = world();
  for (const [day, version] of [[0, '0.15.37'], [6, '0.15.37'], [7, '0.15.36'], [8, '0.15.36'], [9, '0.15.37'], [16, '0.15.36'], [178, '0.15.36'], [180, '0.15.37'], [187, '0.15.37']]) {
    ok(w.turn(day));
    assert.equal(w.shown(), version, `day ${day}`);
  }
  assert.ok(w.uploads().every((u) => u === 'v0.15.37 latest.json'), 'no other file is ever written');
});

test('a run in the right state writes nothing, and one after dropped runs repairs', () => {
  const w = world();
  ok(w.turn(3));
  assert.deepEqual(w.uploads(), []);
  ok(w.turn(8));
  ok(w.turn(400));
  assert.equal(w.shown(), '0.15.37');
});

test('without the switch no turn starts, a run on its day warns, and a running turn ends', () => {
  const w = world();
  for (const off of ['', 'off']) {
    const r = w.turn(7, off);
    ok(r);
    assert.match(r.stdout, /::warning::.*UPDATE_TURNS/);
    assert.equal(w.shown(), '0.15.37');
  }
  assert.deepEqual(w.uploads(), []);
  assert.doesNotMatch(w.turn(3, '').stdout, /::warning::/);
  ok(w.turn(7));
  assert.equal(w.shown(), '0.15.36');
  ok(w.turn(7, ''));
  assert.equal(w.shown(), '0.15.37');
  const workflow = readFileSync(join(scripts, '../.github/workflows/update-turns.yml'), 'utf8');
  assert.match(workflow, /UPDATE_TURNS: \$\{\{ vars\.UPDATE_TURNS \}\}/);
});

test('0.15.37 out an hour after 0.15.36: latest.json stays 0.15.36 for 72 hours, then becomes 0.15.37, without the switch', () => {
  const w = world((path) => {
    writeFileSync(path('v0.15.36/published'), '-3600');
    copyFileSync(path('v0.15.36/latest.json'), path('v0.15.37/latest.json'));
  });
  for (const hours of [0, 71]) {
    ok(w.turn((hours - 1) / 24, ''));
    assert.deepEqual(w.uploads(), [], `${hours} h after 0.15.36`);
  }
  ok(w.turn(72 / 24, ''));
  assert.equal(w.shown(), '0.15.37');
  assert.deepEqual(w.uploads(), ['v0.15.37 latest.json']);
});

test('the manifest of a release that is still a draft is refused', () => {
  const r = world((path) => writeFileSync(path('v0.15.36/draft'), '')).frozen('0.15.36');
  assert.equal(r.status, 1);
  assert.match(r.stderr, /not published/);
});

test('nothing is swapped while an earlier release is Latest', () => {
  const w = world((path) => writeFileSync(path('latest'), 'v0.15.36\n'));
  ok(w.turn(7));
  assert.deepEqual(w.uploads(), []);
});

test('a later release is swapped, not 0.15.37', () => {
  const w = world((path) => {
    writeFileSync(path('latest'), 'v0.16.0\n');
    mkdirSync(path('v0.16.0'));
    copyFileSync(path(FROZEN), path('v0.16.0/latest.json'));
  });
  ok(w.turn(7));
  assert.deepEqual([w.shown('v0.16.0'), w.shown()], ['0.15.36', '0.15.37']);
});

test('a broken upload puts the file back and fails', () => {
  const w = world((path) => writeFileSync(path('upload-breaks'), ''));
  assert.equal(w.turn(7).status, 1);
  assert.equal(w.shown(), '0.15.37');
});

test('a refused manifest leaves the public file alone', () => {
  const w = world((path) => writeFileSync(path('v0.15.36/moss-linux.deb'), 'x'));
  assert.equal(w.turn(7).status, 1);
  assert.deepEqual(w.uploads(), []);
});

test('another release becoming Latest during a run fails it', () => {
  const r = world((path) => writeFileSync(path('next-latest'), 'v0.15.38\n')).turn(7);
  assert.equal(r.status, 1);
  assert.match(r.stdout, /became Latest/);
});
