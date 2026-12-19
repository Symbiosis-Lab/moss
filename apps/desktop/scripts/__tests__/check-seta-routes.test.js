// check-seta-routes.mjs against a local stub: a 404 fails and is named, any other
// answer passes, a 5xx is retried, and an empty list sends nothing.

import http from 'node:http';
import { afterEach, beforeEach, describe, expect, test } from 'vitest';
import { checkRoutes } from '../../../../scripts/check-seta-routes.mjs';

let server;
let base;
let seen;
let flaky;

beforeEach(async () => {
  seen = [];
  flaky = 0;
  server = http.createServer((req, res) => {
    seen.push(`${req.method} ${req.url} ${req.headers['user-agent']}`);
    const status = { '/gone': 404, '/auth': 401, '/ok': 200 }[req.url];
    if (req.url === '/flaky') return res.writeHead(flaky++ === 0 ? 503 : 200).end();
    res.writeHead(status ?? 404).end();
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  base = `http://127.0.0.1:${server.address().port}`;
});

afterEach(() => new Promise((r) => server.close(r)));

const route = (path, method = 'POST') => ({ method, path });
const quiet = { log: () => {} };

describe('checkRoutes', () => {
  test('a 404 route fails and is named; 401 and 200 pass', async () => {
    const lines = [];
    const failed = await checkRoutes([route('/gone'), route('/auth'), route('/ok', 'GET')], base, { log: (l) => lines.push(l) });
    expect(failed.map((r) => r.path)).toEqual(['/gone']);
    expect(lines).toEqual(['MISSING POST /gone: 404', 'ok POST /auth: 401', 'ok GET /ok: 200']);
  });

  test('a 5xx is retried and then passes', async () => {
    const failed = await checkRoutes([route('/flaky')], base, { ...quiet, retries: 2 });
    expect(failed).toEqual([]);
    expect(seen).toHaveLength(2);
  });

  test('a route that never answers fails', async () => {
    const failed = await checkRoutes([route('/ok')], 'http://127.0.0.1:1', { ...quiet, retries: 0 });
    expect(failed).toHaveLength(1);
  });

  test('requests carry the method, path and generic user agent only', async () => {
    await checkRoutes([route('/ok')], base, quiet);
    expect(seen).toEqual(['POST /ok moss-release-check']);
  });

  test('an empty list makes no request', async () => {
    expect(await checkRoutes([], base, quiet)).toEqual([]);
    expect(seen).toEqual([]);
  });
});
