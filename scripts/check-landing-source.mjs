#!/usr/bin/env node
// What a production deploy of the landing would publish is what develop holds: HEAD is on
// origin/develop, site/ there is the newest site/, and nothing in site/ is changed or untracked.
// An older commit fails too, because it would put old pages back. site/.moss counts (it holds the
// theme and the config), except the two paths a deploy itself writes.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const repo = fileURLToPath(new URL('..', import.meta.url));
const PAGES = ['--', 'site', ':!site/.moss/state.toml', ':!site/.moss/deploy'];
const git = (...args) => spawnSync('git', ['-C', repo, ...args], { encoding: 'utf8' });
const fail = (message) => { console.error(`check-landing-source: ${message}`); process.exit(1); };

if (git('fetch', '--quiet', 'origin', '+refs/heads/develop:refs/remotes/origin/develop').status !== 0) fail('origin/develop could not be fetched, so nothing shows that this is what develop holds.');
if (git('merge-base', '--is-ancestor', 'HEAD', 'origin/develop').status !== 0) fail('HEAD is not on develop. Merge it to develop first, then deploy from there.');
const older = git('diff', '--stat', 'HEAD', 'origin/develop', ...PAGES);
if (older.status !== 0 || older.stdout) fail(`site/ here is older than on develop; check out origin/develop:\n${older.stdout}${older.stderr}`);
const changed = git('status', '--porcelain', '--untracked-files=normal', ...PAGES);
if (changed.status !== 0 || changed.stdout) fail(`site/ has uncommitted changes, so what would deploy is not what develop holds:\n${changed.stdout}${changed.stderr}`);
