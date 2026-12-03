#!/usr/bin/env node
// Refuses a workflow that could hand the release secrets to code from a pull
// request.
//
//   node scripts/check-workflows.mjs [file ...]
//
// With no files it reads every workflow and every local action.
//
// `pull_request_target` and `workflow_run` run with the base repository's
// secrets while able to check out a fork's code, so neither trigger is allowed.
// Every remote action is pinned to a full commit SHA: a tag can be moved to new
// code after review, a SHA cannot.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const TRIGGERS = /\b(pull_request_target|workflow_run)\b/;
const USES = /^\s*(?:-\s*)?uses:\s*["']?([^"'\s#]+)/;
const PINNED = /^[^@\s]+@[0-9a-f]{40}$/;

export function problems(text) {
  const found = [];
  text.split('\n').forEach((raw, i) => {
    const line = raw.replace(/(^|\s)#.*$/, '');
    const at = `line ${i + 1}`;
    const trigger = line.match(TRIGGERS);
    if (trigger) found.push(`${at}: uses the ${trigger[1]} trigger`);
    const uses = line.match(USES);
    if (uses && !uses[1].startsWith('./') && !PINNED.test(uses[1])) {
      found.push(`${at}: ${uses[1]} is not pinned to a commit SHA`);
    }
  });
  return found;
}

function defaultFiles() {
  const yml = (dir) => (fs.existsSync(dir) ? fs.readdirSync(dir) : []).filter((f) => /\.ya?ml$/.test(f)).map((f) => path.join(dir, f));
  const actions = '.github/actions';
  const local = fs.existsSync(actions) ? fs.readdirSync(actions).flatMap((d) => yml(path.join(actions, d))) : [];
  return [...yml('.github/workflows'), ...local];
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const files = process.argv.length > 2 ? process.argv.slice(2) : defaultFiles();
  let bad = 0;
  for (const file of files) {
    for (const p of problems(fs.readFileSync(file, 'utf8'))) {
      console.error(`${file} ${p}`);
      bad++;
    }
  }
  if (bad) {
    console.error('Pin an action with `uses: owner/repo@<sha> # <tag>`; resolve the SHA with `gh api repos/<owner>/<repo>/commits/<tag> --jq .sha`.');
    process.exit(1);
  }
}
