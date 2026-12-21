#!/usr/bin/env node
// layer-audit.mjs — list every floating surface in the app shell and the
// emitted site: the rule that gives it an elevation, its stacking tier, and
// how it moves. The layers lab (design-system/layers.html) reads
// this as "what moss does today".
//
//   node scripts/layer-audit.mjs            # table
//   node scripts/layer-audit.mjs --json     # JSON on stdout
//   node scripts/layer-audit.mjs --write    # design-system/layer-audit.json
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function cssFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = path.join(dir, name);
    if (statSync(p).isDirectory()) { if (name !== 'node_modules') out.push(...cssFiles(p)); }
    else if (name.endsWith('.css')) out.push(p);
  }
  return out;
}

// Flat scan of `selector { body }` blocks. Nested at-rules contribute their
// inner blocks; a selector is everything since the previous `;`, `{` or `}`.
function blocks(text) {
  const out = [];
  const src = text.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
  const re = /([^{};]+)\{([^{}]*)\}/g;
  let m;
  while ((m = re.exec(src))) {
    const line = src.slice(0, m.index + m[0].length - m[2].length - 1).split('\n').length;
    out.push({ selector: m[1].trim().replace(/\s+/g, ' '), body: m[2], line });
  }
  return out;
}

const decl = (body, prop) => {
  const m = body.match(new RegExp(`(?:^|[;\\s])${prop}\\s*:\\s*([^;]+)`));
  return m ? m[1].trim() : null;
};

function audit() {
  const aliases = assetAliases();
  const uiDir = path.join(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui');
  // Without moss-ui every exception for its surfaces reads as stale.
  if (!existsSync(uiDir)) { console.error('✗ moss-ui is not installed: run pnpm install'); process.exit(1); }
  // [scope, directory, how a row names a file in it]
  const roots = [
    ['app', path.join(ROOT, 'app'), (f) => path.relative(ROOT, f)],
    ['app', uiDir, (f) => `@symbiosis-lab/moss-ui/ui/${path.relative(uiDir, f)}`],
    ['site', aliases['@moss-build-assets'] && path.join(aliases['@moss-build-assets'], 'css'),
      (f) => `@moss-build-assets/${path.relative(aliases['@moss-build-assets'], f)}`],
    // The decorations a theme can take over (card hover lift, divider).
    ['site', path.join(ROOT, '../../crates/moss-core/src/css'), (f) => path.relative(path.join(ROOT, '../..'), f)],
  ];
  const rows = [];
  for (const [scope, dir, name] of roots) {
    if (!dir) continue;
    for (const file of cssFiles(dir)) {
      const rel = name(file);
      for (const b of blocks(readFileSync(file, 'utf8'))) {
        if (b.selector.startsWith('@') || b.selector.startsWith('--')) continue;
        const shadow = decl(b.body, 'box-shadow');
        const lv = shadow && shadow.match(/--moss-(?:chrome-)?elevation-(\d)/);
        if (!lv) continue;
        rows.push({
          scope,
          selector: b.selector,
          file: rel,
          line: b.line,
          level: Number(lv[1]),
          chrome: /--moss-chrome-elevation/.test(shadow),
          z: decl(b.body, 'z-index'),
          transition: decl(b.body, 'transition'),
          animation: decl(b.body, 'animation'),
        });
      }
    }
  }
  return rows.sort((a, b) => a.scope.localeCompare(b.scope) || a.level - b.level || a.file.localeCompare(b.file) || a.line - b.line);
}

const AUDIT_JSON = path.join(ROOT, 'design-system/layer-audit.json');
const TABLE_JSON = path.join(ROOT, 'design-system/layer-table.json');

// Holds every surface to the layer table (design-system/layer-table.json):
// its shadow level and its stacking tier. Entrance motion is not checked: a
// surface's motion is often split across a reduced-motion block and keyframes,
// which this flat scan does not follow.
function check(rows) {
  const table = JSON.parse(readFileSync(TABLE_JSON, 'utf8'));
  const kinds = table.layers.filter((l) => l.kind !== 'ground');
  const fallback = kinds.find((l) => l.match === null);
  const kindOf = (sel) => kinds.find((l) => l.match && new RegExp(l.match).test(sel)) ?? fallback;
  const excepted = new Map(table.exceptions.map((e) => [e.selector, e.reason]));
  const zVar = (z) => (z && z.match(/--z-[a-z-]+/) || [null])[0];
  const errors = [];
  const pending = [];
  const used = new Set();
  for (const r of rows) {
    const k = kindOf(r.selector);
    const tier = zVar(r.z);
    const wrong = [];
    if (r.level !== k.level) wrong.push(`level ${r.level}, table says ${k.level}`);
    // `null` in a kind's tiers means "sets no z-index"; a literal number never names a tier
    if (r.z && (tier === null || !k.tiers.includes(tier))) wrong.push(`stacks at ${r.z}, table allows ${k.tiers.map((t) => t ?? 'none').join(' / ')}`);
    if (!wrong.length) continue;
    const msg = `${r.selector} (${k.name}) ${r.file}:${r.line}: ${wrong.join('; ')}`;
    if (excepted.has(r.selector)) used.add(r.selector);
    else if (r.scope === 'site') pending.push(msg);
    else errors.push(msg);
  }
  for (const s of excepted.keys()) if (!used.has(s)) errors.push(`exception ${s} no longer matches a mismatched surface: remove it from layer-table.json`);
  const stale = existsSync(AUDIT_JSON) && readFileSync(AUDIT_JSON, 'utf8') !== JSON.stringify(rows, null, 2) + '\n';
  if (stale) errors.push('design-system/layer-audit.json is stale: run node scripts/layer-audit.mjs --write');
  for (const p of pending) console.log(`pending (site): ${p}`);
  for (const e of errors) console.error(`✗ ${e}`);
  console.log(`${rows.length} surfaces, ${excepted.size} recorded exceptions, ${pending.length} pending on the site, ${errors.length} problem(s)`);
  return errors.length === 0;
}

const rows = audit();
const arg = process.argv[2];
if (arg === '--json') process.stdout.write(JSON.stringify(rows, null, 2) + '\n');
else if (arg === '--check') process.exit(check(rows) ? 0 : 1);
else if (arg === '--write') {
  writeFileSync(AUDIT_JSON, JSON.stringify(rows, null, 2) + '\n');
  console.log(`${rows.length} surfaces → ${path.relative(ROOT, AUDIT_JSON)}`);
} else {
  for (const r of rows) console.log(`${r.scope}\tL${r.level}${r.chrome ? 'c' : ''}\t${r.z ?? '-'}\t${r.selector.slice(0, 60)}\t${r.file}:${r.line}\t${r.transition ?? r.animation ?? ''}`);
  console.log(`${rows.length} surfaces`);
}
