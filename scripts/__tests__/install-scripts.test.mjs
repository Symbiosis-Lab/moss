import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (p) => readFileSync(join(root, p), 'utf8');
const { assets } = JSON.parse(read('scripts/cli-release-assets.json'));
const named = (text) => new Set(text.match(/moss-cli-[a-z0-9_.-]+[a-z0-9]/g));

test('the installers and the npm wrapper name exactly the published CLI assets', () => {
  const all = new Set(assets);
  assert.deepEqual(named(read('scripts/install/install.sh')), new Set(assets.filter((a) => !a.includes('windows'))));
  assert.deepEqual(named(read('scripts/install/install.ps1')), new Set(assets.filter((a) => a.includes('windows'))));
  assert.deepEqual(named(read('packages/moss/lib/targets.js')), all);
});

const shSupported = process.platform === 'darwin' || process.platform === 'linux';

// A fake GitHub release: /latest redirects to /tag/<tag>, assets under /download/<tag>/.
function fakeRelease(versions) {
  const files = new Map();
  for (const v of versions) {
    const bin = `#!/bin/sh\ncase "$1" in --version) echo "moss ${v}" ;; guide) exit 0 ;; esac\n`;
    const sum = createHash('sha256').update(bin).digest('hex');
    const sums = assets.map((a) => `${sum}  ${a}\n`).join('');
    for (const a of assets) files.set(`/download/v${v}/${a}`, bin);
    files.set(`/download/v${v}/SHA256SUMS`, sums);
  }
  const latest = versions[versions.length - 1];
  const server = createServer((req, res) => {
    if (req.url === '/latest') {
      res.writeHead(302, { location: `/tag/v${latest}` }).end();
    } else if (req.url.startsWith('/tag/')) {
      res.writeHead(200).end('release page');
    } else if (files.has(req.url)) {
      res.writeHead(200).end(files.get(req.url));
    } else {
      res.writeHead(404).end();
    }
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ server, files, base: `http://127.0.0.1:${server.address().port}` })));
}

// Async, so the fake release in this same process can answer while the script runs.
function runInstall(base, home, env = {}) {
  return new Promise((resolve) => {
    execFile('sh', [join(root, 'scripts/install/install.sh')], {
      encoding: 'utf8',
      env: { PATH: '/usr/bin:/bin:/usr/sbin:/sbin', HOME: home, SHELL: '/bin/zsh', MOSS_DOWNLOAD_BASE: base, ...env },
    }, (err, stdout, stderr) => resolve({ status: err ? err.code : 0, stdout, stderr }));
  });
}

test('install.sh installs the latest release into ~/.local/bin, verified, and adds it to PATH once', { skip: !shSupported }, async (t) => {
  const { server, base } = await fakeRelease(['1.0.0', '1.1.0']);
  t.after(() => server.close());
  const home = mkdtempSync(join(tmpdir(), 'moss-install-'));
  const bin = join(home, '.local/bin/moss');

  const first = await runInstall(base, home);
  assert.equal(first.status, 0, first.stderr);
  assert.match(first.stdout, /installed moss 1\.1\.0 at .*\.local\/bin\/moss/);
  assert.equal(execFileSync(bin, ['--version'], { encoding: 'utf8' }).trim(), 'moss 1.1.0');

  const again = await runInstall(base, home);
  assert.equal(again.status, 0, again.stderr);
  assert.match(again.stdout, /moss 1\.1\.0 is already installed/);
  const rc = readFileSync(join(home, '.zshrc'), 'utf8');
  assert.equal(rc.split('\n').filter((l) => l.includes('.local/bin') && l.endsWith('# moss')).length, 1);

  const pinned = await runInstall(base, home, { MOSS_VERSION: '1.0.0' });
  assert.equal(pinned.status, 0, pinned.stderr);
  assert.equal(execFileSync(bin, ['--version'], { encoding: 'utf8' }).trim(), 'moss 1.0.0');
});

test('install.sh refuses a download whose checksum does not match, and installs nothing', { skip: !shSupported }, async (t) => {
  const { server, files, base } = await fakeRelease(['1.0.0']);
  t.after(() => server.close());
  for (const a of assets) files.set(`/download/v1.0.0/${a}`, '#!/bin/sh\necho tampered\n');
  const home = mkdtempSync(join(tmpdir(), 'moss-install-'));
  const run = await runInstall(base, home);
  assert.notEqual(run.status, 0);
  assert.match(run.stderr, /checksum mismatch/);
  assert.equal(existsSync(join(home, '.local/bin/moss')), false);
});

test('install.sh honours MOSS_INSTALL_DIR and MOSS_NO_MODIFY_PATH', { skip: !shSupported }, async (t) => {
  const { server, base } = await fakeRelease(['1.0.0']);
  t.after(() => server.close());
  const home = mkdtempSync(join(tmpdir(), 'moss-install-'));
  const dir = join(home, 'tools');
  const run = await runInstall(base, home, { MOSS_INSTALL_DIR: dir, MOSS_NO_MODIFY_PATH: '1' });
  assert.equal(run.status, 0, run.stderr);
  assert.equal(existsSync(join(dir, 'moss')), true);
  assert.equal(existsSync(join(home, '.zshrc')), false);
  assert.match(run.stdout, /add .*tools to PATH/);
});

test('install.sh points at our moss when another moss comes first on PATH', { skip: !shSupported }, async (t) => {
  const { server, base } = await fakeRelease(['1.0.0']);
  t.after(() => server.close());
  const home = mkdtempSync(join(tmpdir(), 'moss-install-'));
  const other = mkdtempSync(join(tmpdir(), 'other-moss-'));
  writeFileSync(join(other, 'moss'), '#!/bin/sh\nexit 1\n');
  chmodSync(join(other, 'moss'), 0o755);
  const run = await runInstall(base, home, { PATH: `${other}:/usr/bin:/bin:/usr/sbin:/sbin` });
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /another program called moss comes first on PATH/);
});
