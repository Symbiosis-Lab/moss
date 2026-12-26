#!/usr/bin/env node
// arch-measure.mjs — read-only architecture measurements for moss.
//
// Usage: node scripts/arch-measure.mjs [--json out.json] [--compare prev.json] [--no-cargo] [--root dir]
// The TypeScript section needs `pnpm install` (dependency-cruiser); without it
// the report says so and leaves the in/out columns empty. `cargo tree` is
// skipped by --no-cargo. Nothing is built.
//
// Per Rust root (every crates/*/src): prod and test lines, dependency counts
// from Cargo.toml, and per top-level module its fan-in/fan-out (`crate::X` and
// `<other moss crate>::X` edges), external crates imported, and the moss types
// its public surface names. A module is "self-contained" with no outward edge
// and no foreign moss type, "near" with at most two of each.
//
// Per TypeScript root (desktop UI, packages, plugins, js-src): prod
// and test lines per top-level directory, and the import edges between them as
// dependency-cruiser resolves them.
//
// Function bodies of six or more lines that are identical once comments and
// whitespace are dropped (prod code only) are listed per language.
//
// Line counts: prod is the code-line count `ratchet check` applies (no blank or
// comment-only lines, `#[cfg(test)]` items and test files excluded), so the
// numbers meet its thresholds. test is non-blank lines of test files plus
// non-blank lines of `#[cfg(test)]` items.
//
// LIMITS: text matching, no type resolution. Edges are `crate::X` and
// `<moss crate>::X` in prod code with comments dropped; `use super::` and root
// re-exports are not followed. A type is moss-specific when a pub
// struct/enum/trait/type of that name is defined in another module of any root.
// `ext` counts only crates named by a line-start `use` and listed in the
// crate's own [dependencies]. Macros and trait-method calls are invisible. TS
// edges are dependency-cruiser's resolved imports from prod files; a dynamic
// import() it cannot resolve is invisible. Identical bodies compare text, so
// bodies differing only in names are missed; TS class methods and arrow
// functions whose parameters span lines are not read. A verdict is a prompt to
// read the module, not proof.

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { countProdLinesFor, packagesSrcRoots, prodRustUnder, stripRustCfgTest, walkFiles } from './ratchet.mjs';

const STD = new Set(['std', 'core', 'alloc', 'crate', 'self', 'super']);
const nonBlank = (t) => t.split('\n').filter((l) => l.trim() !== '').length;
const sep = (p) => p.split(path.sep).join('/');

function moduleOf(rel) {
  const first = rel.split('/')[0];
  const stem = first.replace(/\.rs$/, '').replace(/_tests$/, '');
  return (stem === 'lib' || stem === 'main') ? '(root)' : stem;
}

// Prod text of a file: cfg(test) items blanked, line comments dropped.
const prodText = (text) => stripRustCfgTest(text).split('\n').map((l) => l.replace(/\/\/.*$/, '')).join('\n');

// `prefix::name` and `prefix::{a::X, b, c::{d}}` -> first segment of each target.
function targetsAfter(text, prefix) {
  const out = [];
  const push = (s) => { const mm = /^\s*([A-Za-z_]\w*)/.exec(s); if (mm) out.push(mm[1]); };
  const re = new RegExp(`\\b${prefix}::`, 'g');
  let m;
  while ((m = re.exec(text))) {
    const i = m.index + m[0].length;
    if (text[i] === '{') {
      let depth = 0, start = i + 1, j = i;
      for (; j < text.length; j++) {
        const ch = text[j];
        if (ch === '{') depth++;
        else if (ch === '}') { depth--; if (depth === 0) break; }
        else if (ch === ',' && depth === 1) { push(text.slice(start, j)); start = j + 1; }
      }
      push(text.slice(start, j));
    } else push(text.slice(i));
  }
  return out;
}

function externalCrates(text, mossIdents) {
  const set = new Set();
  const re = /^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+(?:::)?([A-Za-z_]\w*)/gm;
  let m;
  while ((m = re.exec(text))) if (!STD.has(m[1]) && !mossIdents.has(m[1])) set.add(m[1]);
  return set;
}

// Bare-`pub` signatures (items, methods and fields), multi-line up to `{` or `;`.
function publicSurface(text) {
  const lines = text.split('\n');
  const sigs = [];
  const defs = [];
  for (let i = 0; i < lines.length; i++) {
    if (/^\s*pub\s*\(/.test(lines[i])) continue;
    const m = /^\s*pub\s+(?:async\s+|unsafe\s+|const\s+)*(fn|struct|enum|trait|type|const|static|mod|use)?\s*([A-Za-z_]\w*)?/.exec(lines[i]);
    if (!m || m[1] === 'mod' || m[1] === 'use') continue;
    let sig = lines[i];
    for (let k = i + 1; k < Math.min(i + 12, lines.length) && !/[{;]/.test(sig); k++) sig += ' ' + lines[k];
    sigs.push(sig.replace(/\s+/g, ' '));
    if (['struct', 'enum', 'trait', 'type'].includes(m[1]) && m[2]) defs.push(m[2]);
  }
  return { sigs, defs };
}

function collect(root, mossIdents) {
  const prod = new Set(prodRustUnder([root.src]));
  const mods = new Map();
  const get = (n) => {
    if (!mods.has(n)) mods.set(n, { prod: 0, test: 0, files: 0, edgesOut: new Map(), xcrateOut: new Map(), ext: new Set(), sigs: [], defs: [] });
    return mods.get(n);
  };
  for (const f of walkFiles(root.src).filter((x) => x.endsWith('.rs'))) {
    const text = fs.readFileSync(f, 'utf8');
    const m = get(moduleOf(sep(path.relative(root.src, f))));
    m.files++;
    if (!prod.has(f)) { m.test += nonBlank(text); continue; }
    m.prod += countProdLinesFor(f);
    m.test += nonBlank(text) - nonBlank(stripRustCfgTest(text));
    const pt = prodText(text);
    for (const t of targetsAfter(pt, 'crate')) m.edgesOut.set(t, (m.edgesOut.get(t) || 0) + 1);
    for (const id of mossIdents) {
      if (id === root.ident) continue;
      for (const t of targetsAfter(pt, id)) { const k = `${id}::${t}`; m.xcrateOut.set(k, (m.xcrateOut.get(k) || 0) + 1); }
    }
    for (const c of externalCrates(pt, mossIdents)) m.ext.add(c);
    const s = publicSurface(pt);
    m.sigs.push(...s.sigs); m.defs.push(...s.defs);
  }
  let crateTests = 0;
  for (const f of walkFiles(path.join(root.crateDir, 'tests')).filter((x) => x.endsWith('.rs'))) crateTests += nonBlank(fs.readFileSync(f, 'utf8'));
  return { mods, crateTests };
}

function depsOf(root) {
  const toml = fs.readFileSync(path.join(root.crateDir, 'Cargo.toml'), 'utf8');
  const sections = { dependencies: [], 'dev-dependencies': [], 'build-dependencies': [] };
  let cur = null;
  for (const line of toml.split('\n')) {
    const h = /^\[(.+)\]\s*$/.exec(line);
    if (h) {
      const s = h[1];
      cur = (s in sections) ? s : (/^target\..*\.dependencies$/.test(s) ? 'dependencies' : /^target\..*\.dev-dependencies$/.test(s) ? 'dev-dependencies' : null);
      continue;
    }
    const d = /^([A-Za-z0-9_-]+)\s*(=|\.workspace)/.exec(line);
    if (cur && d) sections[cur].push(d[1]);
  }
  return {
    prod: sections.dependencies.length, dev: sections['dev-dependencies'].length, build: sections['build-dependencies'].length,
    names: new Set(sections.dependencies.map((n) => n.replace(/-/g, '_'))),
  };
}

function cargoTree(root, ROOT) {
  const base = ['tree', '--offline', '--locked', '-e', 'normal,build', '--prefix', 'none', '-p', root.name];
  const run = (extra) => execFileSync('cargo', [...base, ...extra], { cwd: ROOT, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000 });
  try {
    const direct = run(['--depth', '1']).split('\n').filter(Boolean).slice(1);
    const all = new Set(run([]).split('\n').filter(Boolean).map((l) => l.replace(/ \(\*\)$/, '')));
    return { direct: new Set(direct.map((l) => l.replace(/ \(.*$/, ''))).size, transitive: all.size - 1 };
  } catch (e) {
    return { error: String(e.stderr || e.message).split('\n')[0].slice(0, 160) };
  }
}

// ---------------------------------------------------------------- TypeScript
const TS_FILE = /\.(ts|tsx|mts)$/;
// Generated or declaration-only files are not authored code; counted as neither.
const isGeneratedTs = (rel) => /\.d\.ts$|\.generated\.ts$|(^|\/)(bindings\.ts$|__generated__\/)/.test(rel);
const isTestTs = (rel) => /\.(test|spec)\.tsx?$/.test(rel) || /(^|\/)(__tests__|tests?)\//.test(rel);
const tsModuleOf = (rel) => (rel.includes('/') ? rel.split('/')[0] : '(root)');
const SCOPED_PKG = /@symbiosis-lab\/([^/]+)/;

function depcruise(root, bin) {
  if (!root.cruise.length) return { modules: [] };
  // With a config the repo's own rules file applies; without, a config-free run still follows the imports.
  const flags = root.config
    ? ['--config', root.config]
    : ['--no-config', '--ts-pre-compilation-deps', '--do-not-follow', 'node_modules', '--exclude', '(\\.test\\.ts$|__tests__|\\.d\\.ts$)'];
  try {
    const out = execFileSync(bin, [...root.cruise, ...flags, '--output-type', 'json'], { cwd: root.repo, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000 });
    return { modules: JSON.parse(out).modules };
  } catch (e) {
    return { error: String(e.stderr || e.message).split('\n')[0].slice(0, 160) };
  }
}

const tsFiles = (root) => root.cruise.flatMap((d) => walkFiles(path.join(root.repo, d)).filter((f) => TS_FILE.test(f)));

function measureTs(root, bin) {
  const baseAbs = path.join(root.repo, root.base);
  const mods = new Map();
  const get = (n) => {
    if (!mods.has(n)) mods.set(n, { prod: 0, test: 0, files: 0, out: new Set(), outPackages: new Set(), in: new Set() });
    return mods.get(n);
  };
  for (const f of tsFiles(root)) {
    const rel = sep(path.relative(baseAbs, f));
    if (isGeneratedTs(rel)) continue;
    const m = get(tsModuleOf(rel));
    m.files++;
    if (isTestTs(rel)) m.test += nonBlank(fs.readFileSync(f, 'utf8')); else m.prod += countProdLinesFor(f);
  }
  const dc = depcruise(root, bin);
  const prefix = root.base + '/';
  for (const mod of dc.modules || []) {
    if (!mod.source.startsWith(prefix)) continue;
    const fromRel = mod.source.slice(prefix.length);
    if (isTestTs(fromRel) || isGeneratedTs(fromRel)) continue;
    const fromName = tsModuleOf(fromRel);
    const from = get(fromName);
    for (const d of mod.dependencies) {
      const pkg = SCOPED_PKG.exec(d.resolved);
      if (pkg && pkg[1] !== fromName) { from.outPackages.add(pkg[1]); continue; }
      if (!d.resolved.startsWith(prefix)) continue;
      const to = tsModuleOf(d.resolved.slice(prefix.length));
      if (to === fromName) continue;
      from.out.add(to);
      get(to).in.add(fromName);
    }
  }
  const modules = [...mods].map(([module, m]) => ({
    module, prod: m.prod, test: m.test, files: m.files,
    fanIn: m.in.size, fanOut: m.out.size, out: [...m.out].sort(), outPackages: [...m.outPackages].sort(),
  })).sort((a, b) => b.prod - a.prod);
  const sum = (k) => modules.reduce((t, x) => t + x[k], 0);
  return {
    prod: sum('prod'), test: sum('test'), files: sum('files'),
    depcruise: dc.error ? { error: dc.error } : { modules: dc.modules.length },
    modules,
  };
}

// ---------------------------------------------------------------- identical bodies
// TypeScript reads `function f(` and `const f = (…) => {` heads only.
export const FN_HEAD = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([a-z_][a-z0-9_]*)/;
const TS_FN_HEAD = /^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(?:function\s*\*?\s*([A-Za-z_$][\w$]*)|const\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*(?:async\s+)?(?:\([^)]*\)|[A-Za-z_$][\w$]*)\s*(?::[^=]+)?=>\s*\{)/;

// sources: [{ name, head, read(file) -> text, files: [[file, rel]] }]
export function twinScan(sources) {
  const groups = new Map();
  for (const { name, files, head, read } of sources) for (const [f, rel] of files) {
    const lines = read(f).split('\n');
    for (let i = 0; i < lines.length; i++) {
      const m = head.exec(lines[i]);
      if (!m) continue;
      let depth = 0, seen = false, j = i;
      for (; j < lines.length; j++) {
        for (const ch of lines[j]) { if (ch === '{') { depth++; seen = true; } else if (ch === '}') depth--; }
        if (seen && depth <= 0) break;
        if (!seen && lines[j].trimEnd().endsWith(';')) break;
      }
      const body = lines.slice(i + 1, j + 1).map((l) => l.replace(/\/\/.*/, '').trim()).filter(Boolean);
      if (body.length < 6) continue;
      const key = body.join('\n');
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push({ fn: m[1] ?? m[2], at: `${name}/${rel}:${i + 1}`, lines: j - i + 1 });
    }
  }
  const dups = [...groups.values()].filter((g) => g.length > 1)
    .map((g) => ({ lines: g[0].lines, extraLines: g[0].lines * (g.length - 1), copies: g.map(({ fn, at }) => ({ fn, at })) }))
    .sort((a, b) => b.extraLines - a.extraLines);
  return { groups: dups.length, extraLines: dups.reduce((t, g) => t + g.extraLines, 0), top: dups.slice(0, 40) };
}

// ---------------------------------------------------------------- report
const pad = (s, n) => String(s).padEnd(n);
// cols: [header, width, cell(row)]; the last column's width 0 leaves it unpadded.
const table = (cols, rows) => [
  cols.map(([h, w]) => pad(h, w)).join(''),
  ...rows.map((r) => cols.map(([, w, cell]) => pad(cell(r), w)).join('')),
];

// Per-module growth lines shared by the Rust and TypeScript deltas.
function moduleDelta(cur, prev, noun) {
  const out = [];
  const pm = new Map(prev.map((m) => [m.module, m]));
  for (const m of cur) {
    const q = pm.get(m.module);
    if (!q) { out.push(`  new ${noun} ${m.module} prod=${m.prod}`); continue; }
    if (m.fanOut > q.fanOut) out.push(`  ${m.module}: fan-out ${q.fanOut} -> ${m.fanOut}`);
    if (m.prod - q.prod >= 200) out.push(`  ${m.module}: prod +${m.prod - q.prod}`);
  }
  return out;
}

function main(argv) {
  const args = argv.slice(2);
  const opt = (k) => { const i = args.indexOf(k); return i >= 0 ? args[i + 1] : null; };
  const ROOT = path.resolve(opt('--root') || path.join(path.dirname(fileURLToPath(import.meta.url)), '..'));

  // Every crate under crates/ is a root. A crate's identifier in `use` paths is
  // its `[lib] name`, else its package name.
  const ROOTS = fs.readdirSync(path.join(ROOT, 'crates'), { withFileTypes: true })
    .filter((d) => d.isDirectory() && fs.existsSync(path.join(ROOT, 'crates', d.name, 'Cargo.toml')))
    .map((d) => {
      const crateDir = path.join(ROOT, 'crates', d.name);
      const lib = /^\[lib\][^[]*?^name\s*=\s*"([^"]+)"/ms.exec(fs.readFileSync(path.join(crateDir, 'Cargo.toml'), 'utf8'));
      return { name: d.name, src: path.join(crateDir, 'src'), crateDir, ident: (lib ? lib[1] : d.name).replace(/-/g, '_') };
    });
  const MOSS_IDENTS = new Set(ROOTS.map((r) => r.ident));

  const data = { date: new Date().toISOString().slice(0, 10), crates: {} };
  const collected = {};
  const deps = {};
  for (const r of ROOTS) { collected[r.name] = collect(r, MOSS_IDENTS); deps[r.name] = depsOf(r); }

  // Owner of every public type name, across all roots (for "moss-specific types").
  const typeOwner = new Map();
  for (const r of ROOTS) for (const [mn, m] of collected[r.name].mods) for (const d of m.defs) {
    if (!typeOwner.has(d)) typeOwner.set(d, `${r.name}/${mn}`);
  }

  // Cross-crate fan-in: which other crates name a module of this crate.
  const xin = new Map();
  for (const r of ROOTS) for (const m of collected[r.name].mods.values()) for (const k of m.xcrateOut.keys()) {
    const [id, t] = k.split('::');
    const target = ROOTS.find((x) => x.ident === id);
    if (!target) continue;
    const key = `${target.name}/${t}`;
    if (!xin.has(key)) xin.set(key, new Set());
    xin.get(key).add(r.name);
  }

  for (const r of ROOTS) {
    const { mods, crateTests } = collected[r.name];
    const names = new Set(mods.keys());
    const fanIn = new Map([...names].map((n) => [n, new Set()]));
    for (const [n, m] of mods) {
      for (const t of m.edgesOut.keys()) {
        const to = names.has(t) ? t : '(root)';
        if (to !== n && fanIn.has(to)) fanIn.get(to).add(n);
      }
    }
    const rows = [];
    for (const [n, m] of mods) {
      const out = new Set();
      for (const t of m.edgesOut.keys()) { const to = names.has(t) ? t : '(root)'; if (to !== n) out.add(to); }
      const xout = new Set([...m.xcrateOut.keys()].map((k) => ROOTS.find((x) => x.ident === k.split('::')[0]).name));
      const foreign = new Set();
      for (const s of m.sigs) for (const id of s.match(/\b[A-Z][A-Za-z0-9_]*\b/g) || []) {
        const o = typeOwner.get(id);
        if (o && o !== `${r.name}/${n}`) foreign.add(id);
      }
      const outward = out.size + xout.size;
      const verdict = (outward === 0 && foreign.size === 0) ? 'self-contained' : (outward <= 2 && foreign.size <= 2) ? 'near' : '';
      rows.push({
        module: n, prod: m.prod, test: m.test, files: m.files,
        fanIn: fanIn.get(n).size, fanOut: out.size, fanOutCrates: [...xout],
        foreignTypes: foreign.size, foreignTypeNames: [...foreign].slice(0, 8),
        extCrates: [...m.ext].filter((c) => deps[r.name].names.has(c)).sort(),
        crateConsumers: [...(xin.get(`${r.name}/${n}`) || [])],
        out: [...out].sort(), verdict,
      });
    }
    rows.sort((a, b) => b.prod - a.prod);
    const sum = (k) => rows.reduce((s, x) => s + x[k], 0);
    const { prod, dev, build } = deps[r.name];
    data.crates[r.name] = {
      prod: sum('prod'), testInSrc: sum('test'), testInTestsDir: crateTests, test: sum('test') + crateTests,
      deps: { prod, dev, build }, tree: args.includes('--no-cargo') ? null : cargoTree(r, ROOT), modules: rows,
    };
  }

  // `repo` is the directory dependency-cruiser runs in; `base` and `cruise` are relative to it.
  const JS_SRC = 'crates/moss-build/src/js-src';
  const desktop = path.join(ROOT, 'apps/desktop');
  const sources = packagesSrcRoots(ROOT).map((dir) => sep(path.relative(ROOT, dir)));
  const TS_ROOTS = [
    ...sources.filter((name) => name.startsWith('apps/desktop/')).map((name) => {
      const base = path.basename(name);
      return { name, repo: desktop, base, cruise: [base], config: '.dependency-cruiser.cjs' };
    }),
    ...['packages', 'plugins'].map((base) => ({
      name: base, repo: ROOT, base, cruise: sources.filter((dir) => dir.startsWith(base + '/')),
    })),
    { name: 'js-src', repo: ROOT, base: JS_SRC, cruise: fs.existsSync(path.join(ROOT, JS_SRC)) ? [JS_SRC] : [] },
  ];
  const depcruiseBin = process.env.DEPCRUISE_BIN || path.join(ROOT, 'apps/desktop/node_modules/.bin/depcruise');
  data.ts = {};
  for (const r of TS_ROOTS) data.ts[r.name] = measureTs(r, depcruiseBin);

  const relTo = (base) => (f) => [f, sep(path.relative(base, f))];
  data.twins = twinScan(ROOTS.map((r) => ({
    name: r.name, head: FN_HEAD, read: (f) => stripRustCfgTest(fs.readFileSync(f, 'utf8')),
    files: prodRustUnder([r.src]).map(relTo(r.src)),
  })));
  data.twinsTs = twinScan(TS_ROOTS.map((r) => ({
    name: r.name, head: TS_FN_HEAD, read: (f) => fs.readFileSync(f, 'utf8'),
    files: tsFiles(r).map(relTo(path.join(r.repo, r.base))).filter(([, rel]) => !isTestTs(rel) && !isGeneratedTs(rel)),
  })));

  const lines = [];
  lines.push(`arch-measure ${data.date}  (heuristic text matching; LIMITS are in the header of scripts/arch-measure.mjs)`);
  if (!fs.existsSync(depcruiseBin)) lines.push(`WARNING: dependency-cruiser not found at ${depcruiseBin}; run pnpm install. TypeScript in/out columns are empty.`);
  lines.push('', 'CRATE TOTALS');
  lines.push(...table([
    ['crate', 14, ([n]) => n], ['prod', 8, ([, c]) => c.prod], ['test', 8, ([, c]) => c.test], ['modules', 9, ([, c]) => c.modules.length],
    ['deps(prod/dev/build)', 22, ([, c]) => `${c.deps.prod}/${c.deps.dev}/${c.deps.build}`],
    ['cargo tree (direct/transitive unique)', 0, ([, c]) => (c.tree ? (c.tree.error ? `n/a: ${c.tree.error}` : `${c.tree.direct}/${c.tree.transitive}`) : 'skipped')],
  ], Object.entries(data.crates)));
  for (const [n, c] of Object.entries(data.crates)) {
    lines.push('', `MODULES of ${n}  (by prod lines; in/out = distinct modules; xcrate = other moss crates named; foreign = moss types of other modules in the public surface)`);
    lines.push(...table([
      ['module', 22, (m) => m.module], ['prod', 7, (m) => m.prod], ['test', 7, (m) => m.test], ['in', 4, (m) => m.fanIn], ['out', 5, (m) => m.fanOut],
      ['xcrate', 20, (m) => m.fanOutCrates.join(',')], ['foreign', 8, (m) => m.foreignTypes], ['used by', 22, (m) => m.crateConsumers.join(',')],
      ['ext', 5, (m) => m.extCrates.length], ['verdict', 0, (m) => m.verdict],
    ], c.modules));
  }
  for (const [n, t] of Object.entries(data.ts)) {
    const dc = t.depcruise.error ? `depcruise n/a: ${t.depcruise.error}` : `depcruise ${t.depcruise.modules} modules`;
    lines.push('', `TS ${n}  prod=${t.prod} test=${t.test} files=${t.files}  (${dc}; in/out = distinct top-level directories; pkgs = @symbiosis-lab packages imported)`);
    lines.push(...table([
      ['directory', 22, (m) => m.module], ['prod', 7, (m) => m.prod], ['test', 7, (m) => m.test], ['files', 6, (m) => m.files],
      ['in', 4, (m) => m.fanIn], ['out', 5, (m) => m.fanOut], ['pkgs', 0, (m) => m.outPackages.join(',')],
    ], t.modules));
  }
  lines.push('');
  for (const [label, t] of [['Rust', data.twins], ['TS', data.twinsTs]]) {
    lines.push(`IDENTICAL FN BODIES (${label} prod)  ${t.groups} groups, ${t.extraLines} lines in the extra copies`);
    for (const g of t.top) lines.push(`${pad(g.lines, 4)} x${g.copies.length}  ` + g.copies.map((c) => `${c.fn} ${c.at}`).join('  |  '));
  }
  lines.push('', 'SELF-CONTAINED AND NEAR CANDIDATES (prod >= 150 lines)');
  for (const [n, c] of Object.entries(data.crates)) for (const m of c.modules) {
    if (m.verdict && m.prod >= 150) lines.push(`${n}/${m.module}  ${m.verdict}  prod=${m.prod} in=${m.fanIn} out=${m.fanOut}[${m.out.join(',')}${m.fanOutCrates.length ? ';' + m.fanOutCrates.join(',') : ''}] foreign=[${m.foreignTypeNames.join(',')}] ext=[${m.extCrates.join(',')}] used-by-crates=[${m.crateConsumers.join(',')}]`);
  }

  if (opt('--compare')) {
    const prev = JSON.parse(fs.readFileSync(opt('--compare'), 'utf8'));
    lines.push('', `DELTA against ${prev.date}`);
    for (const [n, c] of Object.entries(data.crates)) {
      const p = prev.crates[n];
      if (!p) continue;
      lines.push(`${n}: prod ${p.prod} -> ${c.prod}; deps ${p.deps.prod} -> ${c.deps.prod}; modules ${p.modules.length} -> ${c.modules.length}`);
      lines.push(...moduleDelta(c.modules, p.modules, 'module'));
    }
    for (const [n, t] of Object.entries(data.ts)) {
      const p = prev.ts?.[n];
      if (!p) { lines.push(`TS ${n}: first measured (prod ${t.prod})`); continue; }
      lines.push(`TS ${n}: prod ${p.prod} -> ${t.prod}; directories ${p.modules.length} -> ${t.modules.length}`);
      lines.push(...moduleDelta(t.modules, p.modules, 'directory'));
    }
    if (prev.twins) lines.push(`identical bodies: ${prev.twins.groups} groups / ${prev.twins.extraLines} lines -> ${data.twins.groups} / ${data.twins.extraLines}`);
    lines.push(prev.twinsTs ? `identical TS bodies: ${prev.twinsTs.groups} groups / ${prev.twinsTs.extraLines} lines -> ${data.twinsTs.groups} / ${data.twinsTs.extraLines}` : `identical TS bodies: first measured (${data.twinsTs.groups} groups / ${data.twinsTs.extraLines} lines)`);
  }

  console.log(lines.join('\n'));
  if (opt('--json')) fs.writeFileSync(opt('--json'), JSON.stringify(data, null, 1));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv);
