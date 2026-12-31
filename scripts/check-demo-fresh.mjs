#!/usr/bin/env node
// Are the docs site's live editor (site/home/ui/app-editor.html) and Analytics tab
// (site/home/ui/app-analytics.html) today's?
//
//   node scripts/check-demo-fresh.mjs
//
// Red when the source of either changed on origin/develop after the commit
// capture-manifest.json records for it, or when building it from this checkout
// gives other bytes than the published file. To refresh:
// node packages/moss-ui/scripts/build-demo.mjs; node apps/desktop/scripts/docs-app/build.mjs
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { buildDemo, DEMO_FILE, MANIFEST, REPO } from '../packages/moss-ui/scripts/build-demo.mjs';
import { ANALYTICS_FILE, buildAnalytics } from '../apps/desktop/scripts/docs-app/build.mjs';

const UPSTREAM = 'origin/develop';
const git = (...args) => execFileSync('git', args, { cwd: REPO, encoding: 'utf8' }).trim();
const problems = [];

spawnSync('git', ['fetch', '--quiet', 'origin', 'develop'], { cwd: REPO });
const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
const { html, sources } = await buildDemo();
const analytics = buildAnalytics();

const records = [
  ['editor', manifest.app_editor_source.commit, sources],
  ['Analytics tab', manifest.app_analytics_source.commit, analytics.sources],
];
for (const [what, commit, paths] of records) {
  if (spawnSync('git', ['merge-base', '--is-ancestor', commit, UPSTREAM], { cwd: REPO, stdio: 'ignore' }).status !== 0) {
    problems.push(`${MANIFEST} records ${commit.slice(0, 10)} for the ${what}, which is not a commit on ${UPSTREAM}.`);
    continue;
  }
  const newer = git('log', '--no-merges', '--date=short', '--format=  %h %ad %s', `${commit}..${UPSTREAM}`, '--', ...paths);
  if (newer) problems.push(`the ${what} changed on ${UPSTREAM} after ${commit.slice(0, 10)}, the commit the demo records:\n${newer}`);
}
for (const [file, built] of [[DEMO_FILE, html], [ANALYTICS_FILE, analytics.html]]) {
  if (built !== readFileSync(resolve(REPO, file), 'utf8')) problems.push(`${file} is not what this checkout builds.`);
}

if (problems.length) {
  console.error(problems.map((p) => `check-demo-fresh: ${p}`).join('\n'));
  console.error('Refresh it from an up-to-date develop: node packages/moss-ui/scripts/build-demo.mjs; node apps/desktop/scripts/docs-app/build.mjs');
  process.exit(1);
}
console.log(`check-demo-fresh: ok, ${records.map(([what, commit]) => `the ${what} (${commit.slice(0, 10)})`).join(', ')} are current with ${UPSTREAM}`);
