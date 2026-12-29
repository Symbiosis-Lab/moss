import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const CHECK = fileURLToPath(new URL('../check-landing-source.mjs', import.meta.url));
// Under a git hook the GIT_* variables point every git call at the hook's own repository.
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('GIT_')));

function landing(t) {
  const root = mkdtempSync(join(tmpdir(), 'landing-source-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const origin = join(root, 'origin.git');
  const repo = join(root, 'repo');
  const git = (...args) => {
    const r = spawnSync('git', ['-C', repo, '-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'core.hooksPath=/dev/null', ...args], { encoding: 'utf8', env });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  const write = (path, text) => { mkdirSync(dirname(join(repo, path)), { recursive: true }); writeFileSync(join(repo, path), text); };
  spawnSync('git', ['init', '-q', '--bare', origin], { env });
  spawnSync('git', ['init', '-q', '-b', 'develop', repo], { env });
  git('remote', 'add', 'origin', origin);
  write('scripts/.keep', '');
  copyFileSync(CHECK, join(repo, 'scripts/check-landing-source.mjs'));
  write('site/index.html', 'one');
  write('site/.moss/theme/style.css', 'one');
  write('site/.moss/state.toml', 'one');
  const land = (message) => { git('add', '-A'); git('commit', '-qm', message); git('push', '-q', 'origin', 'develop'); };
  land('first');
  const check = () => spawnSync(process.execPath, [join(repo, 'scripts/check-landing-source.mjs')], { encoding: 'utf8', env });
  return { git, write, land, check };
}
const refuses = (r, reason) => { assert.equal(r.status, 1, r.stdout + r.stderr); assert.match(r.stderr, reason); };

test('a clean checkout of develop passes, also after a deploy wrote its record', (t) => {
  const s = landing(t);
  assert.equal(s.check().status, 0, s.check().stderr);
  s.write('site/.moss/state.toml', 'two');
  s.write('site/.moss/deploy/records/a.json', '{}');
  assert.equal(s.check().status, 0, s.check().stderr);
});

test('pages and theme edited and never committed are refused', (t) => {
  const s = landing(t);
  s.write('site/index.html', 'two');
  s.write('site/.moss/theme/style.css', 'two');
  refuses(s.check(), /uncommitted changes[\s\S]*theme\/style\.css[\s\S]*index\.html/);
});

test('a changed theme alone is refused', (t) => {
  const s = landing(t);
  s.write('site/.moss/theme/style.css', 'two');
  refuses(s.check(), /theme\/style\.css/);
});

test('an untracked page alone is refused', (t) => {
  const s = landing(t);
  s.write('site/docs/New page.md', 'new');
  refuses(s.check(), /site\/docs/);
});

test('a commit that never reached develop is refused', (t) => {
  const s = landing(t);
  s.write('site/index.html', 'two');
  s.git('commit', '-qam', 'side work');
  refuses(s.check(), /not on develop/);
});

test('an older develop commit with older pages is refused; one with the same pages passes', (t) => {
  const s = landing(t);
  const first = s.git('rev-parse', 'HEAD');
  s.write('other.txt', 'x');
  s.land('outside site');
  s.git('checkout', '-q', first);
  assert.equal(s.check().status, 0, s.check().stderr);
  s.git('checkout', '-q', 'develop');
  s.write('site/index.html', 'two');
  s.land('newer page');
  s.git('checkout', '-q', first);
  refuses(s.check(), /older than on develop/);
});

test('without a fetch nothing passes', (t) => {
  const s = landing(t);
  s.git('remote', 'set-url', 'origin', '/nonexistent/origin.git');
  refuses(s.check(), /could not be fetched/);
});
