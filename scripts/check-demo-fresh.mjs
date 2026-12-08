#!/usr/bin/env node
// Are the docs site's live editor (site/home/ui/app-editor.html) and page-preview
// engine (site/home/ui/engine/) today's?
//
//   node scripts/check-demo-fresh.mjs
//
// Red when the editor's or the engine's source changed on origin/develop after the
// commit capture-manifest.json records for it, or when building the demo from this
// checkout gives other bytes than the published file. To refresh it:
// node packages/moss-ui/scripts/build-demo.mjs
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { buildDemo, DEMO_FILE, ENGINE_SOURCES, MANIFEST, REPO } from '../packages/moss-ui/scripts/build-demo.mjs';

const UPSTREAM = 'origin/develop';
const git = (...args) => execFileSync('git', args, { cwd: REPO, encoding: 'utf8' }).trim();
const problems = [];

spawnSync('git', ['fetch', '--quiet', 'origin', 'develop'], { cwd: REPO });
const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
const { html, sources } = await buildDemo();

// The engine draws the page with moss-core and the page stylesheet compiled into moss-bindings.
const records = [
  ['editor', manifest.app_editor_source.commit, sources],
  ['engine', manifest.engine_source.commit, ENGINE_SOURCES],
];
for (const [what, commit, paths] of records) {
  if (spawnSync('git', ['merge-base', '--is-ancestor', commit, UPSTREAM], { cwd: REPO, stdio: 'ignore' }).status !== 0) {
    problems.push(`${MANIFEST} records ${commit.slice(0, 10)} for the ${what}, which is not a commit on ${UPSTREAM}.`);
    continue;
  }
  const newer = git('log', '--no-merges', '--date=short', '--format=  %h %ad %s', `${commit}..${UPSTREAM}`, '--', ...paths);
  if (newer) problems.push(`the ${what} changed on ${UPSTREAM} after ${commit.slice(0, 10)}, the commit the demo records:\n${newer}`);
}
if (html !== readFileSync(resolve(REPO, DEMO_FILE), 'utf8')) problems.push(`${DEMO_FILE} is not what this checkout builds.`);

if (problems.length) {
  console.error(problems.map((p) => `check-demo-fresh: ${p}`).join('\n'));
  console.error('Refresh it from an up-to-date develop: node packages/moss-ui/scripts/build-demo.mjs');
  process.exit(1);
}
console.log(`check-demo-fresh: ok, the editor (${records[0][1].slice(0, 10)}) and the engine (${records[1][1].slice(0, 10)}) are current with ${UPSTREAM}`);
