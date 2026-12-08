// The binary normally arrives as an optional dependency: a package per
// platform that npm installs beside this one. These tests are about preferring
// it, and about still working when it is not there.

'use strict';

const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { test } = require('node:test');

const packageRoot = path.join(__dirname, '..');
const { TARGETS, binaryFile, packageName } = require('../lib/targets.js');
const { buildFirstPackages, buildPackages, isOnNpm, thinSlice } = require('../scripts/platform-packages.js');

// A universal binary with one row per slice, laid out as the linker does.
function universal(slices) {
  const cpu = { arm64: 0x0100000c, x86_64: 0x01000007 };
  const header = Buffer.alloc(8 + 20 * slices.length);
  header.writeUInt32BE(0xcafebabe, 0);
  header.writeUInt32BE(slices.length, 4);
  let offset = header.length;
  const parts = [header];
  slices.forEach(([name, bytes], i) => {
    const at = 8 + i * 20;
    header.writeUInt32BE(cpu[name], at);
    header.writeUInt32BE(offset, at + 8);
    header.writeUInt32BE(bytes.length, at + 12);
    parts.push(bytes);
    offset += bytes.length;
  });
  return Buffer.concat(parts);
}

const ASSETS = {
  'moss-cli-mac': universal([
    ['x86_64', Buffer.from('intel mac')],
    ['arm64', Buffer.from('apple silicon mac')],
  ]),
  'moss-cli-linux-x86_64': Buffer.from('linux'),
  'moss-cli-linux-aarch64': Buffer.from('linux arm'),
  'moss-cli-windows-x86_64.exe': Buffer.from('windows'),
};

// realpath: the wrapper reports its own location with symlinks resolved.
function tempDir() {
  return fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'moss-npm-packages-')));
}

async function built({ version = '9.8.7', isPublishable = async () => true } = {}) {
  const outDir = tempDir();
  const dirs = await buildPackages({
    version,
    outDir,
    readAsset: async (asset) => ASSETS[asset] ?? assert.fail(`the release has no ${asset}`),
    isPublishable,
  });
  return { outDir, dirs };
}

function manifestIn(dir) {
  return JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
}

// The built packages laid out as npm installs them, for one platform, with the
// platform's binary replaced by a script so any host can run it.
async function installed(key, { withPlatformPackage }) {
  const { outDir } = await built();
  const scope = path.join(outDir, 'node_modules', '@symbiosis-lab');
  fs.mkdirSync(scope, { recursive: true });
  fs.renameSync(path.join(outDir, 'moss'), path.join(scope, 'moss'));
  if (withPlatformPackage) {
    fs.renameSync(path.join(outDir, `moss-${key}`), path.join(scope, `moss-${key}`));
  }
  return path.join(scope, 'moss');
}

function inChild(wrapper, key, expression, env = {}) {
  const [platform, arch] = key.split('-');
  const code = `
    Object.defineProperty(process, 'platform', { value: '${platform}' });
    Object.defineProperty(process, 'arch', { value: '${arch}' });
    const lib = require(${JSON.stringify(path.join(wrapper, 'lib', 'fetch.js'))});
    console.log(JSON.stringify(${expression}));
  `;
  const out = execFileSync(process.execPath, ['-e', code], {
    env: { PATH: process.env.PATH, ...env },
    encoding: 'utf8',
  });
  return JSON.parse(out.trim().split('\n').pop());
}

test('each platform package holds exactly its own binary', async () => {
  const { outDir } = await built();
  const expected = {
    'darwin-arm64': 'apple silicon mac',
    'darwin-x64': 'intel mac',
    'linux-x64': 'linux',
    'linux-arm64': 'linux arm',
    'win32-x64': 'windows',
  };
  assert.deepEqual(Object.keys(TARGETS).sort(), Object.keys(expected).sort());
  for (const [key, content] of Object.entries(expected)) {
    const dir = path.join(outDir, `moss-${key}`);
    const binary = path.join(dir, binaryFile(key));
    assert.equal(fs.readFileSync(binary, 'utf8'), content);
    if (process.platform !== 'win32') {
      assert.equal(fs.statSync(binary).mode & 0o777, 0o755);
    }
    const manifest = manifestIn(dir);
    const [platform, arch] = key.split('-');
    assert.equal(manifest.name, packageName(key));
    assert.equal(manifest.version, '9.8.7');
    assert.deepEqual(manifest.os, [platform]);
    assert.deepEqual(manifest.cpu, [arch]);
    // Nothing runs at install, and nothing shadows the wrapper's `moss` command.
    assert.equal(manifest.scripts, undefined);
    assert.equal(manifest.bin, undefined);
    assert.equal(manifest.preferUnplugged, true);
  }
});

test('the wrapper pins every platform package at its own version, and is published last', async () => {
  const { outDir, dirs } = await built();
  assert.equal(dirs.at(-1), path.join(outDir, 'moss'));
  const manifest = manifestIn(dirs.at(-1));
  assert.equal(manifest.version, '9.8.7');
  assert.deepEqual(
    manifest.optionalDependencies,
    Object.fromEntries(Object.keys(TARGETS).map((key) => [packageName(key), '9.8.7']))
  );
  // The repo's own manifest never names them: the workspace install would
  // look for a version that is not on the registry yet.
  const source = manifestIn(packageRoot);
  assert.equal(source.optionalDependencies, undefined);
});

test('a platform whose release has no binary gets no package', async () => {
  const { outDir, dirs } = await built({ version: '0.15.33' });
  assert.equal(fs.existsSync(path.join(outDir, 'moss-linux-arm64')), false);
  assert.deepEqual(
    Object.keys(manifestIn(dirs.at(-1)).optionalDependencies),
    ['darwin-arm64', 'darwin-x64', 'linux-x64', 'win32-x64'].map(packageName)
  );
});

test('a platform whose name is not on npm is neither published nor pinned', async () => {
  const missing = packageName('linux-arm64');
  const { outDir, dirs } = await built({ isPublishable: async (name) => name !== missing });
  assert.equal(dirs.includes(path.join(outDir, 'moss-linux-arm64')), false);
  const pinned = Object.keys(manifestIn(dirs.at(-1)).optionalDependencies);
  assert.equal(pinned.length, Object.keys(TARGETS).length - 1);
  assert.equal(pinned.includes(missing), false);
});

test('only a 404 from npm means the name is missing', async (t) => {
  const answer = (status) =>
    t.mock.method(global, 'fetch', async () => new Response(null, { status }));
  answer(200);
  assert.equal(await isOnNpm('@symbiosis-lab/moss-linux-x64'), true);
  answer(404);
  assert.equal(await isOnNpm('@symbiosis-lab/moss-linux-x64'), false);
  answer(503);
  await assert.rejects(() => isOnNpm('@symbiosis-lab/moss-linux-x64'), /could not ask npm .*503/);
});

test('the packages that create the names hold no binary', () => {
  const dirs = buildFirstPackages(tempDir());
  assert.deepEqual(dirs.map((dir) => manifestIn(dir).name), Object.keys(TARGETS).map(packageName));
  for (const dir of dirs) {
    assert.equal(manifestIn(dir).version, '0.0.0');
    assert.deepEqual(fs.readdirSync(dir).sort(), ['LICENSE', 'README.md', 'package.json']);
  }
});

test('a universal binary without the wanted slice is an error, not an empty package', () => {
  const armOnly = universal([['arm64', Buffer.from('a')]]);
  assert.throws(() => thinSlice(armOnly, 'x86_64'), /no x86_64 slice/);
  assert.throws(() => thinSlice(Buffer.from('plain file, not universal'), 'arm64'), /not a macOS universal/);
});

for (const key of Object.keys(TARGETS)) {
  test(`${key}: the installed platform package is the binary, and nothing is downloaded`, async () => {
    const wrapper = await installed(key, { withPlatformPackage: true });
    const binary = inChild(wrapper, key, 'lib.resolveBinary()');
    assert.equal(
      fs.realpathSync(binary),
      fs.realpathSync(path.join(wrapper, '..', `moss-${key}`, binaryFile(key)))
    );
    assert.match(inChild(wrapper, key, 'lib.skipDownloadReason()'), /came with @symbiosis-lab\/moss-/);
  });
}

test('without the platform package the wrapper downloads into vendor/', async () => {
  const wrapper = await installed('linux-x64', { withPlatformPackage: false });
  assert.equal(inChild(wrapper, 'linux-x64', 'lib.skipDownloadReason()'), null);
  assert.equal(
    inChild(wrapper, 'linux-x64', 'lib.resolveBinary()'),
    path.join(wrapper, 'vendor', 'moss')
  );
});

test('a binary that was downloaded on request wins over the platform package', async () => {
  const wrapper = await installed('linux-x64', { withPlatformPackage: true });
  // MOSS_VERSION_OVERRIDE asks for another release, so the install downloads it…
  assert.equal(
    inChild(wrapper, 'linux-x64', 'lib.skipDownloadReason()', { MOSS_VERSION_OVERRIDE: '0.1.0' }),
    null
  );
  // …and once it is there, it is what runs.
  fs.mkdirSync(path.join(wrapper, 'vendor'));
  fs.writeFileSync(path.join(wrapper, 'vendor', 'moss'), 'downloaded');
  assert.equal(
    inChild(wrapper, 'linux-x64', 'lib.resolveBinary()'),
    path.join(wrapper, 'vendor', 'moss')
  );
});

test('the launcher runs the platform package binary', async (t) => {
  if (process.platform === 'win32') return t.skip('the stand-in binary is a shell script');
  const key = `${process.platform}-${process.arch}`;
  if (!TARGETS[key]) return t.skip(`no package for ${key}`);
  const wrapper = await installed(key, { withPlatformPackage: true });
  const binary = path.join(wrapper, '..', `moss-${key}`, binaryFile(key));
  fs.writeFileSync(binary, '#!/bin/sh\necho "from the platform package: $1"\n', { mode: 0o755 });
  const out = execFileSync(process.execPath, [path.join(wrapper, 'bin', 'moss.js'), '--version'], {
    env: { PATH: process.env.PATH },
    encoding: 'utf8',
  });
  assert.equal(out.trim(), 'from the platform package: --version');
  assert.equal(fs.existsSync(path.join(wrapper, 'vendor')), false);
});

test('a publish run again sends only what npm does not have, and stops at a failure', async (t) => {
  if (process.platform === 'win32') return t.skip('a shell script');
  const dirs = buildFirstPackages(tempDir());
  const stub = tempDir();
  const log = path.join(stub, 'published');
  fs.writeFileSync(
    path.join(stub, 'npm'),
    `#!/bin/sh
case "$1 $2" in
  "view @symbiosis-lab/moss-darwin-arm64@0.0.0") exit 0 ;;
  view*) exit 1 ;;
esac
case "$PWD" in *linux-x64) exit 1 ;; esac
basename "$PWD" >> "${log}"
`,
    { mode: 0o755 }
  );
  const script = path.join(packageRoot, 'scripts', 'publish-missing.sh');
  assert.throws(() =>
    execFileSync('bash', [script, ...dirs], {
      env: { PATH: `${stub}:${process.env.PATH}` },
      stdio: 'pipe',
    })
  );
  assert.equal(fs.readFileSync(log, 'utf8'), 'moss-darwin-x64\n');
});
