#!/usr/bin/env node
// check-seta-routes.mjs — the release workflow's gate for "the server learns first".
//
// Every route this release newly uses must already exist on production. The list
// is scripts/release-required-routes.json: an array of
//   { "method": "POST", "path": "/api/sites/_/deploys", "since": "0.16.0", "why": "one clause" }
// Empty when no release needs a new route.
//
// Each entry is requested as written, with no body and no credentials. A 404 means
// the route is missing; any other answer (401, 403, 400, 405, 410...) means it exists.
// Choose a path form whose missing-route answer is 404 and whose present-route
// answer is not (a made-up id on a real route must not 404), and check that
// against the test server when adding an entry.
//
// Usage: node scripts/check-seta-routes.mjs [base-url]   (or SETA_BASE_URL)

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const PRODUCTION_BASE = 'https://api.mosspub.com';
const LIST = new URL('release-required-routes.json', import.meta.url);

async function probe(base, { method, path }, retries, timeoutMs) {
  let last = 'no answer';
  for (let attempt = 0; attempt <= retries; attempt++) {
    try {
      const res = await fetch(base + path, {
        method,
        headers: { 'User-Agent': 'moss-release-check' },
        signal: AbortSignal.timeout(timeoutMs),
      });
      await res.body?.cancel();
      if (res.status < 500) return { status: res.status };
      last = String(res.status);
    } catch (err) {
      last = err.name === 'TimeoutError' ? 'timeout' : 'network error';
    }
  }
  return { status: null, last };
}

// Returns the routes that are missing or never answered; prints one line per route.
export async function checkRoutes(routes, base, { retries = 2, timeoutMs = 10_000, log = console.log } = {}) {
  if (routes.length === 0) {
    log('no routes required by this release');
    return [];
  }
  const failed = [];
  for (const route of routes) {
    const { status, last } = await probe(base, route, retries, timeoutMs);
    const label = `${route.method} ${route.path}`;
    if (status === null) {
      log(`MISSING ${label}: ${last}`);
      failed.push(route);
    } else if (status === 404) {
      log(`MISSING ${label}: 404`);
      failed.push(route);
    } else {
      log(`ok ${label}: ${status}`);
    }
  }
  return failed;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const base = (process.argv[2] ?? process.env.SETA_BASE_URL ?? PRODUCTION_BASE).replace(/\/$/, '');
  const routes = JSON.parse(readFileSync(LIST, 'utf8'));
  const failed = await checkRoutes(routes, base);
  if (failed.length > 0) {
    console.error(`${failed.length} required route(s) not on ${base}: deploy the server change to production first.`);
    process.exit(1);
  }
}
