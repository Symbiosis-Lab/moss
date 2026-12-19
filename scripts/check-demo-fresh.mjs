#!/usr/bin/env node
// Are the docs site's live editor (site/home/ui/app-editor.html), live window
// (site/home/ui/app-window.html and its Settings, app-settings.html), email composer (site/home/ui/app-composer.html) and page-preview engine (site/home/ui/engine/) today's?
//
//   node scripts/check-demo-fresh.mjs
//
// Red when the editor's, the window's or the engine's source changed on origin/develop
// after the commit capture-manifest.json records for it, or when building the editor or
// the window from this checkout gives other bytes than the published file. To refresh:
// node packages/moss-ui/scripts/build-demo.mjs; node apps/desktop/scripts/docs-app/build.mjs
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { buildDemo, DEMO_FILE, ENGINE_SOURCES, MANIFEST, REPO } from '../packages/moss-ui/scripts/build-demo.mjs';
import { ANALYTICS_FILE, buildAnalytics, buildComposer, buildWindow, COMPOSER_FILE, SETTINGS_FILE, WINDOW_FILE } from '../apps/desktop/scripts/docs-app/build.mjs';

const UPSTREAM = 'origin/develop';
const git = (...args) => execFileSync('git', args, { cwd: REPO, encoding: 'utf8' }).trim();
const problems = [];

spawnSync('git', ['fetch', '--quiet', 'origin', 'develop'], { cwd: REPO });
const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
const { html, sources } = await buildDemo();
const shell = buildWindow();
const composer = buildComposer();
const analytics = buildAnalytics();

// The engine draws the page with moss-core and the page stylesheet compiled into moss-bindings.
const records = [
  ['editor', manifest.app_editor_source.commit, sources],
  ['window', manifest.app_window_source.commit, [...new Set([...shell.sources, ...analytics.sources])]],
  ['composer', manifest.app_composer_source.commit, composer.sources],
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
for (const [file, built] of [[DEMO_FILE, html], [WINDOW_FILE, shell.html], [SETTINGS_FILE, shell.settingsHtml], [COMPOSER_FILE, composer.html], [ANALYTICS_FILE, analytics.html]]) {
  if (built !== readFileSync(resolve(REPO, file), 'utf8')) problems.push(`${file} is not what this checkout builds.`);
}

if (problems.length) {
  console.error(problems.map((p) => `check-demo-fresh: ${p}`).join('\n'));
  console.error('Refresh it from an up-to-date develop: node packages/moss-ui/scripts/build-demo.mjs; node apps/desktop/scripts/docs-app/build.mjs');
  process.exit(1);
}
console.log(`check-demo-fresh: ok, ${records.map(([what, commit]) => `the ${what} (${commit.slice(0, 10)})`).join(', ')} are current with ${UPSTREAM}`);
