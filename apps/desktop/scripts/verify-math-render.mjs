#!/usr/bin/env node
// Automated visual verification of math rendering on a moss preview/built site.
// Renders each page in a real headless browser, then asserts what the math
// ACTUALLY becomes in the DOM — source chip (phase p1) vs typeset SVG (phase p2) — plus
// layout sanity (no horizontal overflow) and a screenshot for the record.
//
// Usage:  node scripts/verify-math-render.mjs <base-url> [outDir]
//   e.g.  node scripts/verify-math-render.mjs http://localhost:8080 /tmp/math-shots
//
// Exit 0 if every asserted expectation holds; 1 otherwise. Designed to run
// unattended in the agent loop — no human eyeballing required.

import { chromium } from 'playwright';
import { mkdirSync } from 'node:fs';

const BASE = (process.argv[2] || 'http://localhost:8080').replace(/\/$/, '');
const OUT = process.argv[3] || '/tmp/math-shots';
// p1 = math shown as its LaTeX source in <code class="moss-math">.
// p2 = math typeset to inline <svg>. Flip via MATH_PHASE.
const PHASE = process.env.MATH_PHASE || 'p1';

mkdirSync(OUT, { recursive: true });

const PAGES = [
  '/公式示例/',
  '/边界情况/',
];

const failures = [];
const note = (ok, msg) => { console.log(`${ok ? '  ok ' : ' FAIL'}  ${msg}`); if (!ok) failures.push(msg); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 2 });
const page = await ctx.newPage();

for (const path of PAGES) {
  const url = BASE + path;
  const resp = await page.goto(url, { waitUntil: 'networkidle' });
  console.log(`\n=== ${path}  (HTTP ${resp?.status()}) ===`);
  note(resp?.ok(), `page loads (${resp?.status()})`);

  const data = await page.evaluate(() => {
    const spans = [...document.querySelectorAll('code.moss-math, .moss-math, [data-moss-math]')];
    const svgMath = [...document.querySelectorAll('svg.moss-math, .moss-math svg, [data-moss-math] svg')];
    const docWidth = document.documentElement.scrollWidth;
    const viewWidth = document.documentElement.clientWidth;
    return {
      spanCount: spans.length,
      svgCount: svgMath.length,
      // what a reader actually sees in the first few math nodes
      samples: spans.slice(0, 4).map((el) => ({
        mode: el.getAttribute('data-moss-math'),
        text: (el.textContent || '').trim().slice(0, 80),
        hasSvg: !!el.querySelector('svg'),
      })),
      overflow: docWidth - viewWidth, // >0 means horizontal scrollbar
      title: document.querySelector('h1')?.textContent?.trim() || '',
    };
  });

  console.log(`  math nodes: ${data.spanCount} | inline SVGs: ${data.svgCount} | h-overflow: ${data.overflow}px`);
  data.samples.forEach((s, i) => console.log(`    [${i}] ${s.mode}: ${s.hasSvg ? '<svg>' : JSON.stringify(s.text)}`));

  note(data.spanCount > 0, `has math nodes (${data.spanCount})`);
  note(data.overflow <= 1, `no horizontal overflow (${data.overflow}px)`);

  if (PHASE === 'p2') {
    // p2 contract: every math node is typeset to an SVG — EXCEPT design-mandated
    // refusals: TeX containing CJK/emoji falls back to the source <code>
    // chip on purpose (nondeterministic system-font discovery must not leak
    // machine-dependent bytes into content-addressed output). So: a fallback
    // node is legitimate iff its text contains non-ASCII CJK/emoji; a fallback
    // holding pure-ASCII math is a genuine typesetting failure.
    const fallbacks = await page.evaluate(() =>
      [...document.querySelectorAll('code.moss-math')].map((el) => (el.textContent || '').trim()));
    const illegitimate = fallbacks.filter((t) => !/[　-鿿豈-﫿\u{1f000}-\u{1ffff}]/u.test(t));
    note(data.spanCount > 0 && data.svgCount + fallbacks.length >= data.spanCount,
      `every math node is SVG or explicit fallback (${data.svgCount} svg + ${fallbacks.length} fallback / ${data.spanCount})`);
    note(illegitimate.length === 0,
      `no pure-ASCII math left untypeset (${illegitimate.length} illegitimate fallback(s)${illegitimate[0] ? `: ${JSON.stringify(illegitimate[0].slice(0, 50))}` : ''})`);
    if (fallbacks.length) console.log(`    design-mandated fallbacks: ${fallbacks.map((t) => JSON.stringify(t.slice(0, 40))).join(', ')}`);
    note(!data.samples.some((s) => !s.hasSvg && s.text.includes('$') && !/[　-鿿]/u.test(s.text)), 'no raw $ delimiters on typeset-eligible math');
  } else {
    // p1 contract: math shown as its LaTeX source (delimiters present), nothing lost, no SVG yet.
    note(data.samples.every((s) => !s.hasSvg), 'P1: no typeset SVG (expected — that is P2)');
    note(data.samples.some((s) => s.text.includes('$')), 'P1: LaTeX source visible with delimiters');
  }

  const shot = `${OUT}${path.replace(/\//g, '_')}.png`;
  await page.screenshot({ path: shot, fullPage: true });
  console.log(`  screenshot: ${shot}`);
}

await browser.close();

console.log(`\n${failures.length === 0 ? 'PASS' : 'FAIL'} — ${failures.length} failed assertion(s)`);
process.exit(failures.length === 0 ? 0 : 1);
