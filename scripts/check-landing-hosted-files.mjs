#!/usr/bin/env node
// /start.md and the two installers are what an agent and `curl | sh` fetch from the landing, so
// each must be served byte-for-byte as site/ holds it. A staged copy may have the site's own
// address swapped for the staging host; that rewrite is accepted, any other difference is red.
//   check-landing-hosted-files.mjs [url]   (no url: serve a local build)
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { resolveBaseURL } from './landing-harness.mjs';

export const HOSTED_FILES = ['start.md', 'install.sh', 'install.ps1'];
const SITE_HOST = 'mosspub.com';

// Returns one line per file that is missing or differs; empty when all match.
export async function hostedFileProblems(baseURL, siteDir) {
  const problems = [];
  for (const name of HOSTED_FILES) {
    const res = await fetch(new URL(name, baseURL)).catch((e) => ({ ok: false, status: e.message }));
    if (!res.ok) { problems.push(`/${name}: ${res.status}`); continue; }
    const served = Buffer.from(await res.arrayBuffer());
    const source = await readFile(new URL(name, siteDir));
    const host = new URL(baseURL).host;
    const accepted = [source, Buffer.from(source.toString('utf8').replaceAll(SITE_HOST, host))];
    if (!accepted.some((bytes) => bytes.equals(served))) problems.push(`/${name}: served bytes differ from site/${name}`);
  }
  return problems;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { baseURL, close } = await resolveBaseURL(process.argv[2]);
  const problems = await hostedFileProblems(baseURL, new URL('../site/', import.meta.url));
  await close();
  for (const p of problems) console.error(`check-landing-hosted-files: ${p}`);
  if (problems.length) process.exit(1);
  console.log(`check-landing-hosted-files: ok — ${HOSTED_FILES.join(', ')} match site/.`);
}
