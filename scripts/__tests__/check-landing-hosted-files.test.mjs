import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import test from 'node:test';
import { HOSTED_FILES, hostedFileProblems } from '../check-landing-hosted-files.mjs';

const siteDir = new URL('../../site/', import.meta.url);

// Closes when the test ends, pass or fail, so a red assertion reports instead of hanging the run.
async function serve(t, bodyFor) {
  const server = createServer((req, res) => {
    const body = bodyFor(req.url.slice(1));
    if (body == null) { res.writeHead(404).end('Not found'); return; }
    res.writeHead(200).end(body);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  t.after(() => { server.closeAllConnections(); server.close(); });
  return { baseURL: `http://127.0.0.1:${server.address().port}/` };
}
const source = (name) => readFileSync(new URL(name, siteDir));

test('start.md and the installers served as site/ holds them pass', async (t) => {
  const s = await serve(t, source);
  assert.deepEqual(await hostedFileProblems(s.baseURL, siteDir), []);
});

test('a staging host in place of the site address passes', async (t) => {
  let host;
  const s = await serve(t, (n) => source(n).toString().replaceAll('mosspub.com', host));
  host = new URL(s.baseURL).host;
  assert.deepEqual(await hostedFileProblems(s.baseURL, siteDir), []);
});

test('a missing or differing file is named', async (t) => {
  const s = await serve(t, (n) => (n === 'start.md' ? null : n === 'install.sh' ? 'echo hi' : source(n)));
  const problems = await hostedFileProblems(s.baseURL, siteDir);
  assert.equal(problems.length, 2);
  assert.match(problems[0], /^\/start\.md: 404/);
  assert.match(problems[1], /^\/install\.sh: .*differ/);
  assert.deepEqual(HOSTED_FILES, ['start.md', 'install.sh', 'install.ps1']);
});
