// Every platform a moss binary is published for, keyed `<process.platform>-<process.arch>`.
// The key is also the suffix of the npm package that carries the binary.
//
// `asset` is the release file the binary comes from, `slice` the architecture
// to cut out of it when that file is a macOS universal binary. Releases before
// CLI_NAMES_SINCE published the same file as `oldAsset`; a platform without one
// came later, in the release `since` names.

'use strict';

const CLI_NAMES_SINCE = [0, 15, 28];

const TARGETS = {
  'darwin-arm64': { asset: 'moss-cli-mac', oldAsset: 'moss-darwin-universal', slice: 'arm64' },
  'darwin-x64': { asset: 'moss-cli-mac', oldAsset: 'moss-darwin-universal', slice: 'x86_64' },
  'linux-x64': { asset: 'moss-cli-linux-x86_64', oldAsset: 'moss-linux-x86_64' },
  'linux-arm64': { asset: 'moss-cli-linux-aarch64', since: [0, 15, 34] },
  'win32-x64': { asset: 'moss-cli-windows-x86_64.exe', oldAsset: 'moss-windows-x86_64.exe' },
};

// Is `version` at or after `since`? Anything unparseable answers yes: it is
// treated as a release newer than every rule here.
function atLeast(version, since) {
  const parts = String(version).split('-')[0].split('.').map(Number);
  if (parts.length !== 3 || parts.some((n) => !Number.isInteger(n))) return true;
  for (let i = 0; i < 3; i += 1) {
    if (parts[i] !== since[i]) return parts[i] > since[i];
  }
  return true;
}

// The release file holding this platform's binary, or undefined when that
// release has none.
function assetFor(key, version) {
  const target = TARGETS[key];
  if (!target) return undefined;
  return atLeast(version, target.since ?? CLI_NAMES_SINCE) ? target.asset : target.oldAsset;
}

function packageName(key) {
  return `@symbiosis-lab/moss-${key}`;
}

// The binary's path inside its platform package.
function binaryFile(key) {
  return key.startsWith('win32-') ? 'bin/moss.exe' : 'bin/moss';
}

module.exports = { TARGETS, assetFor, atLeast, binaryFile, packageName };
