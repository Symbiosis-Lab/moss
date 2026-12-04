#!/usr/bin/env node
// Shim: run the moss binary, downloading it first if it isn't there yet
// (covers an install without its platform package whose postinstall was
// skipped with `--ignore-scripts` or failed offline).

'use strict';

const fs = require('node:fs');
const { spawnSync } = require('node:child_process');
const { fetchBinary, resolveBinary } = require('../lib/fetch.js');

async function main() {
  const binary = resolveBinary();

  if (!fs.existsSync(binary)) {
    // An explicit MOSS_BINARY_PATH that isn't there is a mistake to report,
    // not a cue to download a release binary over the top of the developer's
    // intent.
    if (process.env.MOSS_BINARY_PATH) {
      throw new Error(
        `moss-npm: MOSS_BINARY_PATH is set to ${binary}, but no file is there.`
      );
    }
    await fetchBinary();
  }

  const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });

  if (result.error) throw result.error;

  process.exit(result.status === null ? 1 : result.status);
}

main().catch((err) => {
  console.error(err.message || err);
  process.exit(1);
});
