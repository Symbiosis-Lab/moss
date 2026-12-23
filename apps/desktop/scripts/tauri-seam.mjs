#!/usr/bin/env node
// The Tauri IPC seam — the one edge in moss that no static tool can follow.
//
// `commands.buildFolder()` in a Svelte file reaches `build_folder()` in Rust
// through a runtime string dispatch. rust-analyzer sees a `#[tauri::command]`
// with no callers; a TS/Svelte indexer sees a call that lands in a generated
// file and stops. Both are right, both are useless — every code-graph tool
// reports moss's 251 commands as dead code.
//
// moss doesn't need a heuristic for it. `tauri-specta` writes BOTH names into
// app/bindings.ts a few lines apart:
//
//     async buildFolder(...)   ->   TAURI_INVOKE("build_folder", ...)
//
// so the mapping is READ, not guessed. registry.rs::specta_builder() is the
// single source of truth for the set, bindings.ts is generated from it, and
// `commands.X` is the only call form in the tree — verified zero dynamic
// `commands[...]` access and zero raw `invoke("name")` outside one e2e helper.
// That is what makes this map exact where a graph indexer is approximate.
//
// Library + CLI. stdlib-only, no deps, no index, no daemon — it re-reads the
// tree on every run so it cannot go stale.

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { packageDir } from '../../../scripts/asset-aliases.mjs';
import { resolve, dirname, relative, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
export const ROOT = resolve(HERE, '..');

const BINDINGS = 'app/bindings.ts';
const REGISTRY = '../../crates/moss-desktop/src/registry.rs';

// Where frontend callers can live. `scripts/` is in because some build-time
// tooling calls commands; `tests/` is in because an e2e step referencing a
// command is a real caller and must not read as an orphan.
function callerRoots(root) {
  const pkg = packageDir('@symbiosis-lab/moss-ui');
  return ['.', 'plugins', 'bundled-plugins', 'tests', 'scripts', ...(pkg ? [join(pkg, 'src/ui')] : [])];
}
const CALLER_EXTS = ['.ts', '.tsx', '.js', '.mjs', '.cjs', '.svelte'];
const RUST_ROOTS = ['../../crates/moss-desktop/src'];

const SKIP_DIRS = new Set([
  'node_modules', 'dist', 'target', '.git', '.worktrees', '.claude',
  'build', 'coverage', '.svelte-kit', '.moss',
]);

function* walk(absDir, exts) {
  let entries;
  try { entries = readdirSync(absDir, { withFileTypes: true }); } catch { return; }
  for (const e of entries) {
    const abs = join(absDir, e.name);
    if (e.isDirectory()) {
      if (SKIP_DIRS.has(e.name)) continue;
      yield* walk(abs, exts);
    } else if (e.isFile() && exts.some((x) => e.name.endsWith(x))) {
      yield abs;
    }
  }
}

const read = (rel) => readFileSync(resolve(ROOT, rel), 'utf8');

// ---------------------------------------------------------------- bindings

// Pair each `async <wrapper>(` with the `TAURI_INVOKE("<command>"` that follows
// it. Generated file, so the shape is uniform: one invoke per wrapper, always
// after it. A wrapper that reaches the next wrapper without an invoke means
// tauri-specta changed its emit — that's a hard error, not a silent skip.
export function parseBindings(text = read(BINDINGS)) {
  const lines = text.split('\n');
  const pairs = [];
  let pending = null;
  for (let i = 0; i < lines.length; i++) {
    const declared = /^async ([A-Za-z0-9_$]+)\s*\(/.exec(lines[i]);
    if (declared) {
      if (pending) {
        throw new Error(
          `tauri-seam: wrapper "${pending.wrapper}" (${BINDINGS}:${pending.line}) has no ` +
          `TAURI_INVOKE before the next wrapper at line ${i + 1}. bindings.ts emit shape changed.`
        );
      }
      pending = { wrapper: declared[1], line: i + 1 };
      continue;
    }
    const invoked = /TAURI_INVOKE\(\s*"([a-z0-9_]+)"/.exec(lines[i]);
    if (invoked && pending) {
      pairs.push({ wrapper: pending.wrapper, command: invoked[1], line: pending.line });
      pending = null;
    }
  }
  if (pairs.length === 0) {
    throw new Error(`tauri-seam: parsed 0 commands from ${BINDINGS} — regexes are stale.`);
  }
  return pairs;
}

// The engine's commands: moss-build's table, reached in the app through the
// one Tauri command `engine_invoke` and from the UI as `engine.<camelCase>`.
// Read from the moss-ui contract's ENGINE_PARAMS, one `\tname: [` line each.
export function parseEngineCommands(root = ROOT) {
  const file = join(packageDir('@symbiosis-lab/moss-ui'), 'src/engine.generated.ts');
  const lines = readFileSync(file, 'utf8').split('\n');
  const start = lines.findIndex((l) => l.startsWith('export const ENGINE_PARAMS'));
  const out = [];
  for (let i = start + 1; i < lines.length && !lines[i].startsWith('}'); i++) {
    const m = /^\t([a-z0-9_]+): \[/.exec(lines[i]);
    if (m) out.push({ command: m[1], wrapper: m[1].replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase()), line: i + 1, file: relative(root, file) });
  }
  if (start === -1 || out.length === 0) throw new Error(`tauri-seam: parsed 0 engine commands from ${file}.`);
  return out;
}

// ---------------------------------------------------------------- rust side

// `#[tauri::command]`, then any number of further attributes, then the fn.
export function parseRustCommands(root = ROOT) {
  const defs = new Map();
  for (const dir of RUST_ROOTS) {
    for (const abs of walk(resolve(root, dir), ['.rs'])) {
      const lines = readFileSync(abs, 'utf8').split('\n');
      for (let i = 0; i < lines.length; i++) {
        if (!/^\s*#\[tauri::command/.test(lines[i])) continue;
        // Doc comments are INTERLEAVED with the attributes in this codebase --
        // plugins/runtime.rs:1512 puts `///` lines between #[specta::specta]
        // and the fn -- so skip attributes, comments and blanks alike, and stop
        // only at the first line that is real code.
        for (let j = i + 1; j < lines.length; j++) {
          const fn = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-z0-9_]+)/.exec(lines[j]);
          if (fn) {
            // First definition wins; a #[cfg]-gated twin points at the same name.
            if (!defs.has(fn[1])) defs.set(fn[1], { file: relative(root, abs), line: j + 1 });
            break;
          }
          if (/^\s*(#\[|\/\/)/.test(lines[j]) || lines[j].trim() === '') continue;
          break;
        }
      }
    }
  }
  return defs;
}

// The authoritative set: what specta_builder() actually routes.
export function parseRegistry(text = read(REGISTRY)) {
  const start = text.indexOf('collect_commands![');
  if (start === -1) throw new Error(`tauri-seam: no collect_commands![] found in ${REGISTRY}.`);
  // Bracket-match rather than a lazy regex: the list contains a comment that
  // mentions `#[tauri::command]`, and its `]` ended a non-greedy match 184
  // entries early (70 of 254 parsed, silently). Comments are stripped first so
  // no bracket inside one can move the depth either.
  const body = text.slice(start + 'collect_commands!['.length);
  let depth = 1;
  let end = -1;
  for (let i = 0; i < body.length; i++) {
    const ch = body[i];
    if (ch === '/' && body[i + 1] === '/') { while (i < body.length && body[i] !== '\n') i++; continue; }
    if (ch === '[') depth++;
    else if (ch === ']') { depth--; if (depth === 0) { end = i; break; } }
  }
  if (end === -1) throw new Error(`tauri-seam: unterminated collect_commands![] in ${REGISTRY}.`);
  const names = new Set();
  for (const line of body.slice(0, end).split('\n')) {
    const code = line.replace(/\/\/.*$/, '').trim();
    const m = /([a-z0-9_]+)\s*,\s*$/.exec(code);
    if (m) names.add(m[1]);
  }

  // The canonical list lives inside `macro_rules! command_list`, and cfg-gated
  // commands are spliced in AT THE CALL SITE rather than listed above:
  //
  //     #[cfg(any(debug_assertions, feature = "dev-tools"))]
  //     let commands = command_list!(tasks_dev::dev_simulate_panel_task,);
  //
  // Reading only the macro body misses those, which made the debug-only
  // `dev_simulate_panel_task` look like it had a binding but no registration.
  for (const call of text.matchAll(/command_list!\(([^)]*)\)/g)) {
    for (const m of call[1].matchAll(/([a-z0-9_]+)\s*,/g)) names.add(m[1]);
  }
  return names;
}

// ------------------------------------------------------------ caller scan

// TWO call forms reach the same Rust commands, and missing either one invents
// orphans:
//
//   commands.buildFolder(...)                    <- app frontend, via bindings.ts
//   getTauriCore().invoke("get_plugin_env_var")  <- packages/moss-api, raw string
//
// The plugin API deliberately does NOT go through bindings.ts (plugins ship
// against a stable published package, not a generated file), so 60 commands are
// reachable only by the raw form. An earlier pass of this script counted just
// `commands.X` and reported 99 orphans; 25 of those were live plugin-API calls.
//
// Comment lines are dropped so a rustdoc-style mention of a command name in
// bindings.ts or a design note doesn't count as a call site.
//
// KNOWN_ALIASES is verified against the tree on every run by findAliases() --
// a new `foo = commands` binding raises rather than silently reading as dead commands.
const KNOWN_ALIASES = ['commands', 'engine'];

const isTestPath = (f) =>
  /(^|\/)(__tests__|__mocks__|tests)\//.test(f) || /\.(test|spec)\.[a-z]+$/.test(f);

export function findAliases(root = ROOT) {
  const found = new Set(['commands']);
  for (const dir of callerRoots(root)) {
    for (const abs of walk(resolve(root, dir), CALLER_EXTS)) {
      for (const m of readFileSync(abs, 'utf8').matchAll(
        /(?:^|[.\s(])([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*commands\s*[;,)]/g
      )) found.add(m[1]);
    }
  }
  return found;
}

export function scanCallers(root = ROOT, wrapperToCommand = new Map()) {
  const hits = new Map();
  const bindingsAbs = resolve(root, BINDINGS);
  const add = (command, file, line, via) => {
    if (!command) return;
    if (!hits.has(command)) hits.set(command, []);
    const seen = hits.get(command);
    if (!seen.some((s) => s.file === file && s.line === line && s.via === via)) {
      seen.push({ file, line, via, test: isTestPath(file) });
    }
  };

  const unknown = [...findAliases(root)].filter((a) => !KNOWN_ALIASES.includes(a));
  if (unknown.length) {
    throw new Error(
      `tauri-seam: unknown alias(es) of the commands object: ${unknown.join(', ')}. ` +
      `Add them to KNOWN_ALIASES or callers through them read as orphans.`
    );
  }
  // `\s*` around the dot on purpose: a prettier-wrapped `commands\n  .foo(` is
  // an ordinary call site, and a matcher that stops at the newline reports a
  // live command as dead — which is what this index is consulted to rule out.
  const aliasRe = new RegExp(`\\b(?:${KNOWN_ALIASES.join('|')})\\s*\\.\\s*([A-Za-z0-9_$]+)`, 'g');

  for (const dir of callerRoots(root)) {
    for (const abs of walk(resolve(root, dir), CALLER_EXTS)) {
      if (abs === bindingsAbs) continue;
      const rel = relative(root, abs);
      const text = readFileSync(abs, 'utf8');
      // Whole-file rather than line-by-line, because a call site may be wrapped
      // across lines. Line numbers come back from the match offset.
      const starts = [0];
      for (let i = 0; i < text.length; i++) if (text[i] === '\n') starts.push(i + 1);
      const lines = text.split('\n');
      const lineOf = (index) => {
        let lo = 0;
        let hi = starts.length - 1;
        while (lo < hi) {
          const mid = (lo + hi + 1) >> 1;
          if (starts[mid] <= index) lo = mid;
          else hi = mid - 1;
        }
        return lo;
      };
      const inComment = (n) => /^\s*(\/\/|\*|\/\*)/.test(lines[n] ?? '');
      for (const m of text.matchAll(aliasRe)) {
        const n = lineOf(m.index);
        if (inComment(n)) continue;
        add(wrapperToCommand.get(m[1]), rel, n + 1, m[0].replace(/\s+/g, ''));
      }
      // Any receiver, optional generic: invoke("x"), core.invoke<T>('x').
      for (const m of text.matchAll(/\binvoke(?:<[^>]*>)?\(\s*["']([a-z0-9_]+)["']/g)) {
        const n = lineOf(m.index);
        if (inComment(n)) continue;
        add(m[1], rel, n + 1, `invoke("${m[1]}")`);
      }
    }
  }
  return hits;
}

// ---------------------------------------------------------------- the map

export function buildSeamMap(root = ROOT) {
  const pairs = parseBindings(readFileSync(resolve(root, BINDINGS), 'utf8'));
  const rust = parseRustCommands(root);
  const registered = parseRegistry(readFileSync(resolve(root, REGISTRY), 'utf8'));
  const engine = parseEngineCommands(root);
  const wrapperToCommand = new Map([...pairs, ...engine].map((p) => [p.wrapper, p.command]));
  const callers = scanCallers(root, wrapperToCommand);

  const commands = [
    ...pairs.map((p) => ({
      command: p.command,
      wrapper: p.wrapper,
      binding: { file: BINDINGS, line: p.line },
      rust: rust.get(p.command) ?? null,
      registered: registered.has(p.command),
      callers: callers.get(p.command) ?? [],
    })),
    ...engine.map((p) => ({
      command: p.command,
      wrapper: p.wrapper,
      engine: true,
      binding: { file: p.file, line: p.line },
      rust: rust.get('engine_invoke') ?? null,
      registered: registered.has('engine_invoke'),
      callers: callers.get(p.command) ?? [],
    })),
  ].sort((a, b) => a.command.localeCompare(b.command));

  const bound = new Set(pairs.map((p) => p.command));
  // Defined in Rust, carries the attribute, but never reaches the frontend.
  // Not necessarily wrong — the invoke-only fallbacks live here — but it is
  // the set where a genuinely unreachable command hides.
  const unbound = [...rust.entries()]
    .filter(([name]) => !bound.has(name))
    .map(([name, at]) => ({
      command: name, rust: at, registered: registered.has(name),
      callers: callers.get(name) ?? [],
    }))
    .sort((a, b) => a.command.localeCompare(b.command));

  return {
    commands,
    unbound,
    stats: {
      bound: commands.length,
      withRust: commands.filter((c) => c.rust).length,
      called: commands.filter((c) => c.callers.length > 0).length,
      prodCalled: commands.filter((c) => c.callers.some((x) => !x.test)).length,
      testOnly: commands.filter((c) => c.callers.length > 0 && c.callers.every((x) => x.test)).length,
      orphans: commands.filter((c) => c.callers.length === 0).length,
      unbound: unbound.length,
    },
  };
}

// ---------------------------------------------------------------------- CLI

const fmt = (at) => (at ? `${at.file}:${at.line}` : '(not found)');

function findOne(map, needle) {
  const n = needle.replace(/[()]/g, '');
  return map.commands.find((c) => c.command === n || c.wrapper === n) ?? null;
}

function cmdCallers(map, needle) {
  const c = findOne(map, needle);
  if (!c) { console.error(`tauri-seam: no command matching "${needle}".`); process.exit(1); }
  console.log(`${c.command}  ->  ${c.engine ? 'engine' : 'commands'}.${c.wrapper}${c.engine ? '  (moss-build command table, through engine_invoke)' : ''}`);
  console.log(`  rust     ${fmt(c.rust)}`);
  console.log(`  binding  ${fmt(c.binding)}`);
  if (!c.registered) console.log('  WARNING  not in collect_commands![] — bindings.ts may be stale');
  if (c.callers.length === 0) {
    console.log('  callers  none — nothing in the frontend reaches this command');
  } else {
    console.log(`  callers  (${c.callers.length})`);
    for (const at of c.callers) {
      console.log(`    ${fmt(at)}${at.test ? '  [test]' : ''}   ${at.via}`);
    }
    if (c.callers.every((x) => x.test)) {
      console.log('  NOTE     every caller is a test — no production code reaches this');
    }
  }
}

// Blast radius in the direction that actually hurts: a Rust file changes, which
// frontend files does it reach?
function cmdImpact(map, needle) {
  const owned = map.commands.filter(
    (c) => c.rust && (c.rust.file === needle || c.rust.file.includes(needle) || c.command === needle || c.wrapper === needle)
  );
  if (owned.length === 0) { console.error(`tauri-seam: nothing matching "${needle}".`); process.exit(1); }
  const files = new Set();
  for (const c of owned) for (const at of c.callers) files.add(at.file);
  console.log(`${owned.length} command(s) matching "${needle}" reach ${files.size} frontend file(s):\n`);
  for (const c of owned) {
    const tag = c.callers.length === 0 ? '  [ORPHAN]' : '';
    console.log(`  ${c.command} -> commands.${c.wrapper}${tag}`);
    for (const at of c.callers) console.log(`      ${fmt(at)}`);
  }
  if (files.size > 0) {
    console.log('\nfrontend files touched:');
    for (const f of [...files].sort()) console.log(`  ${f}`);
  }
}

function cmdOrphans(map) {
  const orphans = map.commands.filter((c) => c.callers.length === 0);
  console.log(`${orphans.length} of ${map.stats.bound} commands have no frontend caller:\n`);
  for (const c of orphans) {
    console.log(`  ${c.command.padEnd(42)} ${fmt(c.rust)}`);
  }
  if (map.unbound.length) {
    console.log(`\n${map.unbound.length} #[tauri::command] fn(s) with no binding at all:`);
    for (const u of map.unbound) console.log(`  ${u.command.padEnd(42)} ${fmt(u.rust)}`);
  }
}

function cmdStatus(map) {
  const s = map.stats;
  console.log(`commands bound    ${s.bound}`);
  console.log(`  rust def found  ${s.withRust}`);
  console.log(`  with callers    ${s.called}`);
  console.log(`    production    ${s.prodCalled}`);
  console.log(`    test-only     ${s.testOnly}`);
  console.log(`  orphans         ${s.orphans}`);
  console.log(`unbound #[tauri::command]  ${s.unbound}`);
}

function main(argv) {
  const json = argv.includes('--json');
  const args = argv.filter((a) => a !== '--json');
  const [verb, needle] = args;
  const map = buildSeamMap();

  if (json) {
    if (verb === 'callers' || verb === 'impact') {
      const c = findOne(map, needle);
      console.log(JSON.stringify(c ?? null, null, 2));
    } else if (verb === 'orphans') {
      console.log(JSON.stringify(map.commands.filter((c) => c.callers.length === 0), null, 2));
    } else {
      console.log(JSON.stringify(map, null, 2));
    }
    return;
  }

  switch (verb) {
    case 'callers': return cmdCallers(map, needle);
    case 'impact': return cmdImpact(map, needle);
    case 'orphans': return cmdOrphans(map);
    case 'status': case undefined: return cmdStatus(map);
    default:
      console.error(
        'usage: node scripts/tauri-seam.mjs [status|callers <name>|impact <name|rust-file>|orphans] [--json]'
      );
      process.exit(1);
  }
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))) {
  main(process.argv.slice(2));
}
