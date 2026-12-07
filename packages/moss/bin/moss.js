#!/usr/bin/env node
// Shim: run the moss binary, downloading it first if it isn't there yet
// (covers an install without its platform package whose postinstall was
// skipped with `--ignore-scripts` or failed offline).

'use strict';

const fs = require('node:fs');
const { spawn } = require('node:child_process');
const { fetchBinary, resolveBinary } = require('../lib/fetch.js');
const { HANDLED, forwards } = require('../lib/signals.js');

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

  const child = spawn(binary, process.argv.slice(2), { stdio: 'inherit' });

  // A signal sent to this process goes on to moss, so stopping the command
  // stops a server it started instead of leaving it on its port.
  for (const signal of HANDLED) {
    process.on(signal, () => forwards(signal) && child.kill(signal));
  }

  child.on('error', (err) => {
    console.error(err.message || err);
    process.exit(1);
  });
  child.on('exit', (code, signal) => {
    if (signal === null) process.exit(code);
    // End the way moss did, so a caller sees the signal and not an exit code.
    for (const s of HANDLED) process.removeAllListeners(s);
    process.kill(process.pid, signal);
  });
}

main().catch((err) => {
  console.error(err.message || err);
  process.exit(1);
});
