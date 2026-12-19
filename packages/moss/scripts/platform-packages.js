#!/usr/bin/env node
// Builds what a release publishes to npm: one package per platform holding
// that platform's moss binary, and this wrapper with each of them pinned as an
// optional dependency. npm installs only the one whose `os` and `cpu` match.
//
//   node scripts/platform-packages.js <out-dir>
//   node scripts/platform-packages.js --first <out-dir>
//
// A platform whose package name is not on npm yet is left out, with a warning:
// its installs go on downloading the binary from the release. `--first` builds
// the empty 0.0.0 packages that create the names (first-publish.sh).
//
// The binaries are the release's own assets, checked against its SHA256SUMS.
// The version is this package's (or MOSS_VERSION_OVERRIDE). Nothing here is
// written into the repo: a pinned package that is not on the registry yet
// would fail every `pnpm install` of the workspace.

'use strict';

const fs = require('node:fs');
const path = require('node:path');

const { fetchAsset, resolveVersion } = require('../lib/fetch.js');
const { TARGETS, assetFor, binaryFile, packageName } = require('../lib/targets.js');

const wrapperRoot = path.join(__dirname, '..');

const CPU_TYPE = { arm64: 0x0100000c, x86_64: 0x01000007 };

// One architecture's bytes out of a macOS universal binary. The header is a
// big-endian table of (cpu type, cpu subtype, offset, size, align) rows; the
// slice is copied whole, so its code signature stays valid. The 64-bit form of
// the table, for slices past 4 GB, is refused with everything else.
function thinSlice(universal, slice) {
  if (universal.readUInt32BE(0) !== 0xcafebabe) {
    throw new Error('not a macOS universal binary');
  }
  const count = universal.readUInt32BE(4);
  for (let i = 0; i < count; i += 1) {
    const at = 8 + i * 20;
    if (universal.readUInt32BE(at) !== CPU_TYPE[slice]) continue;
    const offset = universal.readUInt32BE(at + 8);
    return universal.subarray(offset, offset + universal.readUInt32BE(at + 12));
  }
  throw new Error(`the universal binary has no ${slice} slice`);
}

function writePlatformPackage(wrapper, outDir, key, version) {
  const dir = path.join(outDir, `moss-${key}`);
  const [os, cpu] = key.split('-');
  const { license, repository, bugs, homepage, publishConfig } = wrapper;
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(path.join(wrapperRoot, 'LICENSE'), path.join(dir, 'LICENSE'));
  fs.writeFileSync(
    path.join(dir, 'README.md'),
    `# ${packageName(key)}\n\nThe moss binary for ${key}. Install [${wrapper.name}](https://www.npmjs.com/package/${wrapper.name}), which picks the package for your platform.\n`
  );
  writeManifest(dir, {
    name: packageName(key),
    version,
    description: `The moss binary for ${key}`,
    os: [os],
    cpu: [cpu],
    // Yarn Plug'n'Play keeps packages zipped; a binary has to be a real file.
    preferUnplugged: true,
    license,
    repository,
    bugs,
    homepage,
    publishConfig,
  });
  return dir;
}

function writeManifest(dir, manifest) {
  fs.writeFileSync(path.join(dir, 'package.json'), JSON.stringify(manifest, null, 2) + '\n');
}

function readWrapper() {
  return JSON.parse(fs.readFileSync(path.join(wrapperRoot, 'package.json'), 'utf8'));
}

// npm lets a workflow publish a package only once the package exists, so each
// name starts as a version with no binary, which no wrapper ever pins.
function buildFirstPackages(outDir) {
  const wrapper = readWrapper();
  return Object.keys(TARGETS).map((key) => writePlatformPackage(wrapper, outDir, key, '0.0.0'));
}

// Only a 404 means the name is missing. Any other failure stops the build: a
// published wrapper cannot be given its packages afterwards.
async function isOnNpm(name) {
  const res = await fetch(`https://registry.npmjs.org/${name.replace('/', '%2f')}`);
  if (res.ok) return true;
  if (res.status === 404) return false;
  throw new Error(`could not ask npm about ${name} (${res.status})`);
}

// Writes the packages under outDir and returns their directories, the wrapper
// last: it must be published after the packages it pins.
async function buildPackages({ version, outDir, readAsset, isPublishable }) {
  const wrapper = readWrapper();
  const dirs = [];
  const assets = new Map();
  wrapper.version = version;
  wrapper.optionalDependencies = {};

  for (const [key, { slice }] of Object.entries(TARGETS)) {
    const asset = assetFor(key, version);
    if (!asset) continue;
    if (!(await isPublishable(packageName(key)))) {
      console.warn(`::warning::${packageName(key)} is not on npm, so ${key} installs of ${version} download from the release. Create it with packages/moss/scripts/first-publish.sh.`);
      continue;
    }
    if (!assets.has(asset)) assets.set(asset, await readAsset(asset));
    const bytes = slice ? thinSlice(assets.get(asset), slice) : assets.get(asset);
    const dir = writePlatformPackage(wrapper, outDir, key, version);
    fs.mkdirSync(path.join(dir, 'bin'));
    fs.writeFileSync(path.join(dir, binaryFile(key)), bytes, { mode: 0o755 });
    wrapper.optionalDependencies[packageName(key)] = version;
    dirs.push(dir);
  }

  const dir = path.join(outDir, 'moss');
  for (const file of wrapper.files) {
    fs.cpSync(path.join(wrapperRoot, file), path.join(dir, file), { recursive: true });
  }
  writeManifest(dir, wrapper);
  return [...dirs, dir];
}

async function main() {
  const args = process.argv.slice(2);
  const first = args[0] === '--first';
  const outDir = args[first ? 1 : 0];
  if (!outDir) {
    console.error('usage: platform-packages.js [--first] <out-dir>');
    process.exit(1);
  }
  const version = resolveVersion();
  const readAsset = (asset) => fetchAsset(asset, version);
  const dirs = first
    ? buildFirstPackages(outDir)
    : await buildPackages({ version, outDir, readAsset, isPublishable: isOnNpm });
  // One directory per line, in publish order.
  console.log(dirs.join('\n'));
}

if (require.main === module) {
  main().catch((err) => {
    console.error(err.message || err);
    process.exit(1);
  });
}

module.exports = { buildFirstPackages, buildPackages, isOnNpm, thinSlice };
