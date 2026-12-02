#!/usr/bin/env node
// ratchet.mjs — shrink-only architecture ratchet for this repo. Seven rows:
//
//   (a) prod_lines_per_file — files over 800 code lines (not blank, not
//                             comment-only; Rust counted #[cfg(test)]-aware)
//                             need a banded ceiling; any file over 1000
//                             additionally needs a written disposition in
//                             `oversized{}` (same shape as row (b)'s, below).
//                             A file listed in `data_tables{}` is exempt
//                             while it stays a table (self-check 2d)
//   (b) children_per_dir    — direct children per directory (new dirs get a
//                             <=15 budget; any dir >=30 needs a written
//                             disposition in `oversized{}`)
//   (e) mirror_markers      — "keep in sync" / "must match" / "mirror of"
//                             comment markers
//   (f) direct_deps_per_crate — distinct production dependencies per crate
//                             (normal ones, target-specific included; dev and
//                             build excluded), read with `cargo metadata
//                             --no-deps --offline`. Every crate with one is
//                             baselined, so a new crate needs an `accept`.
//   (g) lines_per_function  — production functions over 200 code lines, keyed
//                             `<path>::<fn name>`, each with a ceiling banded
//                             to 50; one over 500 needs a written disposition
//                             in `oversized{}`. A file ceiling invites moving
//                             code around a long function; this row measures
//                             the function itself.
//   (h) string_slices_per_crate — `clippy::string_slice` warnings (byte-index
//                             slices of a `&str`, which panic off a character
//                             boundary) in moss-build's and moss-cli's
//                             production code, keyed by crate. Measured by a
//                             clippy build, so `check` only validates the
//                             row's shape; `slices` measures it.
//   (i) raw_radius_shadow_ui — `border-radius` and `box-shadow` declarations
//                             in packages/moss-ui/src/ui/**/*.css whose value
//                             reads no custom property (`0` and the circle's
//                             `50%` aside). A corner or a shadow
//                             written as a number drifts from the tokens the
//                             other surfaces share; a new one is refused.
//   (j) raw_env_reads       — `env::var(` / `env::var_os(` calls in
//                             moss-build's production Rust outside
//                             `build/inputs.rs`. A variable that can change
//                             what a build writes is read through that
//                             module's `env`, which records it in the sealed
//                             manifest, so a later build that saw no events
//                             notices when it changes.
//   (k) artifact_bytes      — the size of each built binary people download,
//                             keyed by artifact name: one row per binary,
//                             measured on the pull request's build of the
//                             recipe that ships. `check` only validates the
//                             row's shape; `size` measures it.
//   (l) inline_separators   — `.replace('\\', "/")` in production Rust under
//                             crates/*/src outside moss-core's `slug.rs`. A path
//                             becomes a `/`-separated string through
//                             `slug::slashed` or `slug::normalize_separators`,
//                             so Windows separators have one owner.
//
// Roots: this repo's own `crates/*/src` and `packages/*/src` (rows a/b);
// mirror_markers never scanned packages.
//
// Commands:
//   node scripts/ratchet.mjs check           exit 0 green / 1 red
//   node scripts/ratchet.mjs tighten [--path <file>]...   lower baseline; NEVER raises
//   node scripts/ratchet.mjs accept <row> <reason> --path <file> [--path <file>]...
//                                             the ONLY way a baseline grows;
//                                             prints the Ratchet-Accept trailer(s)
//                                             the commit message must carry
//   node scripts/ratchet.mjs slices [--from <clippy-json>] [--tighten] [--accept "<reason>"]
//                                             run clippy (or read a saved
//                                             `--message-format=json` file),
//                                             count `clippy::string_slice` per
//                                             crate, compare with row (h);
//                                             --tighten lowers it, --accept
//                                             raises it and prints the trailers
//   node scripts/ratchet.mjs size <artifact> <file> [--tighten] [--accept "<reason>"] [--baseline <file>]
//                                             compare a built file's size with
//                                             row (k); red when it is over or
//                                             under by more than build noise,
//                                             so the change that shrank it
//                                             lowers the row. --baseline
//                                             reads the row from another file
//                                             of the same shape
//   node scripts/ratchet.mjs verify-accepts <commit-msg-file>
//                                             commit-msg hook body: every
//                                             row/key that rose between HEAD's
//                                             and the staged baseline must have
//                                             a matching trailer in the message
//   node scripts/ratchet.mjs verify-accepts --pushed
//                                             pre-push hook body: the same
//                                             check for each commit the push
//                                             adds, read from git's stdin
//   node scripts/ratchet.mjs docs [--check]  regenerate (or, with --check,
//                                             only verify) ARCHITECTURE.md's
//                                             Known-debt block from row (a)'s
//                                             `oversized{}` map; `check` also
//                                             runs the --check form itself, so
//                                             an unregenerated block is red
//
// `--path` (repeatable) is required by `accept` for a per-path row (a, b, f): it
// names exactly which entries the reason covers, so a reason written for one
// file's growth cannot silently accept another file's growth in the same row.
// A named path that is not over its baseline is an error, and nothing is
// written. Paths are spelled as in the baseline (root-relative,
// `/`-separated); `./` and absolute spellings under --root are folded to it.
//
// Row (a) values are CEILINGS, not raw counts: always a multiple of 100.
// `accept`/`tighten` compute it as `ceil(lines / 100) * 100`. Row (g)'s are
// multiples of 50 (`BANDS`). `--path` for row (g) is the whole key,
// `<path>::<fn name>`, which the Ratchet-Accept trailer carries unchanged.
//
// A banded ceiling only ever says "this file may not grow past here" — it
// never says anyone looked at a file that is already over 1000 lines and
// judged the size acceptable. That is what `prod_lines_per_file.oversized{}`
// (self-check 2c, below) is for: a written, one-line reason per file over
// 1000 code lines, the same `{path: reason}` shape row (b) already uses for
// an oversized directory. Row (g) has the same map for functions over 500
// code lines, keyed `<path>::<fn name>`. A file that crosses 1000 with no entry there is
// red; an entry whose file has since dropped to 1000 lines or under is
// reported stale (self-check 2c also flags this) until it's removed. This is
// a disposition tier, not a second ceiling — it never bands and it never
// raises anything by itself; a hand-edit of `oversized{}` (reviewed like any
// other baseline change) adds an entry, and `tighten` removes the entries
// whose measure fell to the line or under. ARCHITECTURE.md's
// "Known debt" list is generated from these maps, functions first (`docs`
// command, below), so it reports exactly what the baseline says, never a
// hand-copied snapshot of it.
//
// A disposition value (any row) is a string, or `{"reason": "...",
// "waits_on": "<repo-relative path>"}` when it waits on something to exist.
// `check` is red while that path exists (the wait is over: rewrite the
// disposition), and red for a string that says "waits on" or "once ... exists"
// with no `waits_on`, so a wait cannot be stated where nothing verifies it.
//
// Baseline: scripts/ratchet-baseline.open.json, next to this script. The
// reason for a raise lives in the commit message's trailer (see
// `verify-accepts` above).
//
// A reason `accept`/`verify-accepts` will actually take must clear
// `reasonIsWeak`'s floor: >=15 characters, and not just the row name, the
// key being raised, or one of wip/accept/fix/todo/n/a. A scalar row (no
// per-path map, e.g. mirror_markers) has no path to key its trailer on, so
// its trailer uses the literal key `(total)` (`SCALAR_TRAILER_KEY`).
//
// `verify-accepts` does nothing on an ordinary `git merge` commit
// (`isMidMerge`) — a peer's raise was already justified on their own
// branch, and the auto-generated "Merge branch …" message is never the
// place to re-justify it. This machinery (the constants and every function
// from `SCALAR_TRAILER_KEY` through `verifyAccepts`, plus `isMidMerge` and
// `baselineFileNames`) is shared with the other repos' copies of this script, so an
// agent moving between repos meets one tool.
//
// Self-checks (run at the start of every `check`; any failure = red):
//   1. every baseline row has a disposition, matches the row table below;
//   2. stale baseline entries (path no longer on disk) go red — fix with `tighten`;
//   2b. children_per_dir: any dir at/over 30 direct children needs a written
//       reason in the baseline's children_per_dir.oversized{} (NORTH-STAR's
//       "mandatory split" line) — it is row (b)'s own machinery, not a
//       separate row.
//   2c. prod_lines_per_file: any file over 1000 code lines needs a written
//       reason in the baseline's prod_lines_per_file.oversized{}, the same
//       shape as check 2b; lines_per_function the same for a function over
//       500. An oversized{} entry whose measure has dropped to the line or
//       under, or whose file no longer exists, is reported stale — `tighten`
//       deletes it.
//   2d. prod_lines_per_file.data_tables{path: reason}: a listed file is exempt
//       from row (a) (ceiling and disposition) only while it is still a table
//       — at most 5 function definitions and at most 2 branch points per 100
//       code lines (`countBranches`). One that breaks a bound is red and names
//       which. Logic cannot hide in a table.
//   2e. a disposition that waits on something names it (`waits_on`, above).
//   3. row (a) stale-high: a baseline ceiling >=100 above a file's actual
//      current lines means banding headroom has drifted into unreviewed
//      slack — fix with `tighten`. A gap under 100 is ordinary banding
//      headroom (the ceiling rounds UP to the next hundred), not staleness.
//   4. ARCHITECTURE.md's generated Known-debt block (see `docs`, above) must
//      match what prod_lines_per_file.oversized{} says right now — fix with
//      `node scripts/ratchet.mjs docs`. Skipped when there is no
//      ARCHITECTURE.md next to this script's repo root (e.g. the test
//      suite's throwaway trees) — nothing to check against.
//
// Counting notes:
//   - Code lines (rows a, g, data tables) exclude blank lines, comment-only
//     lines (`//`, `///`, `//!`, and lines inside or opening/closing a block
//     comment with no code left) and, for Rust, brace-matched
//     `#[cfg(test)]`-attributed items. A line with code and a trailing comment
//     counts. A small lexer (`stripNonCode`) blanks comments and collapses
//     string and char literals first, so `/*` in a string opens nothing and
//     `if` in a string is no branch; it does not know JS regex literals or
//     nested template substitutions. Best-effort, like the brace counter.
//   - Function length (row g) brace-matches from the signature: Rust `fn`
//     items; TS function declarations, methods and arrow functions assigned to
//     a name with a block body. A nested function counts toward its outer one
//     and is not listed on its own; a second function of one name in a file is
//     keyed `name#2`. Closures and callbacks are not functions here.
//   - mirror_markers is a substring count; comment mentions count. That is a
//     feature for tripwires (forces a look), not a parser bug.
//   - children_per_dir ignores dotfiles, __tests__ dirs and *.test.ts files.
//
// Row (b)'s append-only-directory exemption is NOT implemented here: neither
// scanned root is an append-only directory.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));

// ---------------------------------------------------------------------------
// small fs helpers (verbatim from desktop's ratchet.mjs)
// ---------------------------------------------------------------------------

const PRUNE_DIRS = new Set(['node_modules', '.git', 'dist', 'target', '.moss', '.worktrees']);

function isDir(p) {
  try { return fs.statSync(p).isDirectory(); } catch { return false; }
}
function isFile(p) {
  try { return fs.statSync(p).isFile(); } catch { return false; }
}
function read(p) {
  return fs.readFileSync(p, 'utf8');
}
function rel(root, p) {
  return path.relative(root, p).split(path.sep).join('/');
}

/** Recursively list files under dirAbs (pruning PRUNE_DIRS), returning absolute paths. */
function walkFiles(dirAbs, out = []) {
  let entries;
  try { entries = fs.readdirSync(dirAbs, { withFileTypes: true }); } catch { return out; }
  for (const e of entries) {
    if (e.name.startsWith('.')) continue;
    const p = path.join(dirAbs, e.name);
    if (e.isDirectory()) {
      if (!PRUNE_DIRS.has(e.name)) walkFiles(p, out);
    } else if (e.isFile()) {
      out.push(p);
    }
  }
  return out;
}

/** Recursively list directories under dirAbs (including dirAbs itself). */
function walkDirs(dirAbs, out = []) {
  out.push(dirAbs);
  let entries;
  try { entries = fs.readdirSync(dirAbs, { withFileTypes: true }); } catch { return out; }
  for (const e of entries) {
    if (e.name.startsWith('.')) continue;
    if (e.isDirectory() && !PRUNE_DIRS.has(e.name) && e.name !== '__tests__') {
      walkDirs(path.join(dirAbs, e.name), out);
    }
  }
  return out;
}

function countLines(text) {
  const n = text.split('\n').length;
  return text.endsWith('\n') ? n - 1 : n;
}

function countMatches(text, regex) {
  const m = text.match(regex);
  return m ? m.length : 0;
}

// TS prod-file exclusions, same set the desktop rows share.
function isExcludedTs(fileAbs) {
  const base = path.basename(fileAbs);
  if (base.endsWith('.test.ts') || base.endsWith('.d.ts') || base.endsWith('.generated.ts')) return true;
  if (base === 'bindings.ts') return true;
  const parts = fileAbs.split(path.sep);
  if (parts.includes('__tests__') || parts.includes('__generated__')) return true;
  return false;
}

// Rust sibling test files — `<name>_tests.rs` — hold ONLY test code (see
// desktop file's comment); excluded from row (a) prod-line and row (b)
// child-count the same way.
function isRustTestSibling(fileAbs) {
  return path.basename(fileAbs).endsWith('_tests.rs');
}

// ---------------------------------------------------------------------------
// Rust prod-line counting: total lines minus #[cfg(test)]-attributed items,
// brace-matched (verbatim from desktop's ratchet.mjs).
// ---------------------------------------------------------------------------

const CFG_TEST_RE = /^\s*(?:#\[(?!cfg\(test\))[^\]]*\]\s*)*#\[cfg\(test\)\]/;

/** Inclusive `[firstLine, lastLine]` index ranges of `#[cfg(test)]`-attributed items. */
function rustCfgTestRanges(lines) {
  const ranges = [];
  let i = 0;
  while (i < lines.length) {
    if (!CFG_TEST_RE.test(lines[i])) { i++; continue; }
    let depth = 0;
    let seenBrace = false;
    let j = i;
    for (; j < lines.length; j++) {
      const l = lines[j];
      for (const ch of l) {
        if (ch === '{') { depth++; seenBrace = true; }
        else if (ch === '}') depth--;
      }
      if (seenBrace && depth <= 0) break;
      if (!seenBrace) {
        const code = l.replace(/\/\/.*$/, '').trimEnd();
        if (code.endsWith(';') && !/^\s*#\[/.test(lines[j])) break;
      }
    }
    ranges.push([i, Math.min(j, lines.length - 1)]);
    i = j + 1;
  }
  return ranges;
}

/**
 * Source text with comments removed and string/char literals collapsed to
 * `""` / `''`, one output line per input line (newlines inside a comment or
 * literal survive; a literal's continuation lines carry a `~` so they still
 * count as code). Best-effort lexer: Rust raw strings, nested block comments
 * and lifetimes are handled; JS regex literals and nested template
 * substitutions are not.
 */
function stripNonCode(text, rust) {
  const n = text.length;
  const idChar = /[A-Za-z0-9_]/;
  const rawStr = /b?r(#*)"/y;
  let out = '';
  let i = 0;
  const quoted = (delim) => {
    let j = i + 1;
    let nl = '';
    while (j < n && text[j] !== delim) {
      if (text[j] === '\\') j++;
      if (text[j] === '\n') nl += '\n~';
      j++;
    }
    out += delim + nl + delim;
    i = j + 1;
  };
  while (i < n) {
    const c = text[i];
    const d = text[i + 1];
    if (c === '/' && d === '/') {
      while (i < n && text[i] !== '\n') i++;
    } else if (c === '/' && d === '*') {
      let depth = 1;
      i += 2;
      while (i < n && depth > 0) {
        if (text[i] === '*' && text[i + 1] === '/') { depth--; i += 2; }
        else if (rust && text[i] === '/' && text[i + 1] === '*') { depth++; i += 2; }
        else { if (text[i] === '\n') out += '\n'; i++; }
      }
      out += ' ';
    } else if (rust && (c === 'r' || c === 'b') && !(i > 0 && idChar.test(text[i - 1])) && ((rawStr.lastIndex = i), rawStr.test(text))) {
      const close = `"${'#'.repeat(rawStr.lastIndex - i - (text[i] === 'b' ? 3 : 2))}`;
      const end = text.indexOf(close, rawStr.lastIndex);
      const body = text.slice(rawStr.lastIndex, end === -1 ? n : end);
      out += '""' + '\n~'.repeat(body.split('\n').length - 1);
      i = end === -1 ? n : end + close.length;
    } else if (c === '"' || (!rust && (c === "'" || c === '`'))) {
      quoted(c);
    } else if (rust && c === "'") {
      if (d === '\\') {
        let j = i + 3;
        while (j < n && text[j] !== "'") j++;
        out += "''";
        i = j + 1;
      } else if (d !== undefined && text[i + 1 + String.fromCodePoint(text.codePointAt(i + 1)).length] === "'") {
        out += "''";
        i += 2 + String.fromCodePoint(text.codePointAt(i + 1)).length;
      } else { out += c; i++; }
    } else { out += c; i++; }
  }
  return out;
}

/**
 * One file's production code, measured once: code lines (not blank, not
 * comment-only; a line with code and a trailing comment counts; Rust
 * `#[cfg(test)]` items excluded), the comment- and string-free source that
 * the function and branch metrics read, and the function list.
 */
const analysisCache = new Map();
function analyzeFile(fileAbs) {
  if (analysisCache.has(fileAbs)) return analysisCache.get(fileAbs);
  const rust = fileAbs.endsWith('.rs');
  const text = read(fileAbs);
  const lines = stripNonCode(text, rust).split('\n');
  if (rust) {
    for (const [from, to] of rustCfgTestRanges(lines)) for (let k = from; k <= to; k++) lines[k] = '';
  }
  const src = lines.join('\n');
  const codeLines = lines.filter((l) => l.trim() !== '').length;
  const lineStarts = [];
  let off = 0;
  for (const l of lines) { lineStarts.push(off); off += l.length + 1; }
  const lineOf = (pos) => {
    let lo = 0, hi = lineStarts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (lineStarts[mid] <= pos) lo = mid; else hi = mid - 1;
    }
    return lo;
  };
  const functions = findFunctions(src, rust).map((f) => {
    let code = 0;
    for (let k = lineOf(f.start); k <= lineOf(f.end); k++) if (lines[k].trim() !== '') code++;
    return { name: f.name, codeLines: code };
  });
  const result = { codeLines, functions, fnDefs: countFnDefs(src, rust), branches: countBranches(src, rust) };
  analysisCache.set(fileAbs, result);
  return result;
}

const RUST_FN_RE = /^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?(?:default[ \t]+)?(?:const[ \t]+)?(?:async[ \t]+)?(?:unsafe[ \t]+)?(?:extern[ \t]+"")?[ \t]*fn[ \t]+(\w+)/gm;
const TS_FN_RES = [
  { kind: 'sig', re: /^[ \t]*(?:export[ \t]+)?(?:default[ \t]+)?(?:async[ \t]+)?function[ \t]*\*?[ \t]*(\w+)/gm },
  { kind: 'arrow', re: /^[ \t]*(?:export[ \t]+)?(?:const|let|var)[ \t]+(\w+)/gm },
  { kind: 'method', re: /^[ \t]+(?:(?:public|private|protected|static|readonly|override|async|get|set)[ \t]+)*\*?[ \t]*(\w+)[ \t]*(?=[(<])/gm },
];
const NOT_METHOD = new Set(['if', 'for', 'while', 'switch', 'catch', 'with', 'return', 'function', 'else', 'do', 'try', 'typeof', 'await', 'new', 'super', 'import', 'delete', 'void', 'yield', 'throw']);

/** Index of the `}` matching the `{` at `open`, or -1. */
function matchBrace(src, open) {
  let depth = 0;
  for (let k = open; k < src.length; k++) {
    if (src[k] === '{') depth++;
    else if (src[k] === '}' && --depth === 0) return k;
  }
  return -1;
}

/**
 * Offset of the `}` closing the function whose name ends at `pos`, or -1
 * when it has no body. `sig`/`method`: the body is the first `{` outside
 * parentheses; in TypeScript one that follows `: | & < , ( =>` opens an
 * object type and is skipped, while in Rust a `where` clause ends in `,`
 * before the body. A `;` outside parentheses means no body.
 * `arrow`: the body is the `{` right after the first top-level `=>`.
 */
function bodyEnd(src, pos, kind, rust) {
  let paren = 0;
  let prev = '';
  let closedParams = false;
  for (let k = pos; k < src.length; k++) {
    const c = src[k];
    if (kind === 'arrow') {
      if ('([{'.includes(c)) paren++;
      else if (')]}'.includes(c)) paren--;
      else if (c === ';' && paren === 0) return -1;
      else if (c === '=' && src[k + 1] === '>' && paren === 0) {
        let j = k + 2;
        while (/\s/.test(src[j])) j++;
        return src[j] === '{' ? matchBrace(src, j) : -1;
      }
      continue;
    }
    if (c === '(' || c === '[') paren++;
    else if (c === ')' || c === ']') {
      paren--;
      if (paren === 0 && kind === 'method' && !closedParams) {
        closedParams = true;
        let j = k + 1;
        while (/\s/.test(src[j])) j++;
        if (src[j] !== '{' && src[j] !== ':') return -1;
      }
    } else if (paren === 0 && c === ';') return -1;
    else if (paren === 0 && c === '{') {
      const typeBrace = !rust && (':|&<,('.includes(prev) || (prev === '>' && src[k - 2] === '='));
      if (!typeBrace) return matchBrace(src, k);
      const close = matchBrace(src, k);
      if (close === -1) return -1;
      k = close;
      prev = '}';
      continue;
    }
    if (!/\s/.test(c)) prev = c;
  }
  return -1;
}

/** `{name, start, end}` offsets of every function with a body, outermost only. */
function findFunctions(src, rust) {
  const found = [];
  for (const { kind, re } of rust ? [{ kind: 'sig', re: RUST_FN_RE }] : TS_FN_RES) {
    re.lastIndex = 0;
    let m;
    while ((m = re.exec(src))) {
      if (kind === 'method' && NOT_METHOD.has(m[1])) continue;
      const end = bodyEnd(src, re.lastIndex, kind, rust);
      if (end === -1) continue;
      found.push({ name: m[1], start: m.index, end });
      re.lastIndex = Math.max(re.lastIndex, m.index + 1);
    }
  }
  found.sort((a, b) => a.start - b.start);
  const outer = [];
  const seen = new Map();
  for (const f of found) {
    if (outer.length && f.start <= outer[outer.length - 1].end) continue;
    const k = (seen.get(f.name) ?? 0) + 1;
    seen.set(f.name, k);
    outer.push({ ...f, name: k === 1 ? f.name : `${f.name}#${k}` });
  }
  return outer;
}

/** Function definitions, nested ones too: Rust `fn` items; TS `function`
 *  declarations and top-level arrow functions bound to a name. */
function countFnDefs(src, rust) {
  if (rust) return countMatches(src, /\bfn[ \t]+\w/g);
  return countMatches(src, /^(?:export[ \t]+)?(?:default[ \t]+)?(?:async[ \t]+)?function\b/gm)
    + countMatches(src, /^(?:export[ \t]+)?(?:const|let|var)[ \t]+\w+(?:[ \t]*:[^=\n]+)?[ \t]*=[ \t]*(?:async[ \t]*)?(?:\([^)]*\)|\w+)[ \t]*(?::[^=>]+)?=>/gm);
}

/** Branch points in comment- and string-free source: `if else match for
 *  while loop case switch && ||`, Rust's `?` operator (no space before it)
 *  and TS ternaries (`?` that is not `?.`, `??` or `?:`). One definition,
 *  shared by the data-table homogeneity test. */
function countBranches(src, rust) {
  return countMatches(src, /\b(?:if|else|match|for|while|loop|case|switch)\b|&&|\|\|/g)
    + countMatches(src, rust ? /(?<=[\w)\]>])\?/g : /(?<!\?)\?(?![?.:])/g);
}

const WAIT_PHRASE_RE = /\bwaits?\s+on\b|\bonce\b[^.]*?\bexists?\b/i;
const DATA_TABLE_MAX_FNS = 5;
const DATA_TABLE_MAX_BRANCHES_PER_100 = 2;

/** Production code-line count for one row-(a)-eligible file, `.rs` or `.ts` alike. */
function countProdLinesFor(fileAbs) {
  return analyzeFile(fileAbs).codeLines;
}

/** Rows whose baseline is a banded ceiling, and the band width. */
const BANDS = { prod_lines_per_file: 100, lines_per_function: 50 };

/** `ceil(n / band) * band` — a banded row's ceiling for a measured count. */
function bandOf(rowKey, n) {
  return Math.ceil(n / BANDS[rowKey]) * BANDS[rowKey];
}

/** The file a baseline key lives in: row (g) keys are `<path>::<fn name>`. */
function fileOf(key) {
  return key.split('::')[0];
}

/** Rows with an `oversized{}` disposition map, and the measure above which a
 *  disposition is owed. */
const DISPOSITION_OVER = { prod_lines_per_file: 1000, lines_per_function: 500 };

/** The written reason of a disposition: a string, or `{reason, waits_on}`. */
function dispositionText(d) {
  return typeof d === 'string' ? d : d && typeof d.reason === 'string' ? d.reason : undefined;
}

function countAcross(root, files, regexes, transform) {
  let total = 0;
  const detail = {};
  for (const f of files) {
    let text;
    try { text = read(f); } catch { continue; }
    if (transform) text = transform(text);
    let n = 0;
    if (typeof regexes === 'function') n = regexes(text);
    else for (const re of regexes) n += countMatches(text, re);
    if (n > 0) {
      total += n;
      detail[rel(root, f)] = n;
    }
  }
  return { total, detail };
}

/** Declarations of `border-radius` or `box-shadow` that paint something and
 *  read no custom property. A token's own definition (`--x-radius: 8px`) is
 *  not a use. */
function rawRadiusShadowCount(text) {
  let n = 0;
  for (const m of text.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/(?<![\w-])(?:border-radius|box-shadow)\s*:\s*([^;}]+)/g)) {
    const value = m[1].replace(/!important/, '').trim();
    if (value.includes('var(') || /^(none|unset|initial|inherit|revert)$/.test(value)) continue;
    // Square corners, and a circle: neither is a length a token would hold.
    if (value === '50%' || value.split(/\s+/).every((p) => /^0(px|%|em|rem)?$/.test(p))) continue;
    n++;
  }
  return n;
}

// Rust prod roots: each crates/<name>/src (open/ prefix already dropped —
// this repo IS the open half).
function rustProdRoots(root) {
  const roots = [];
  const cratesDir = path.join(root, 'crates');
  if (isDir(cratesDir)) {
    for (const e of fs.readdirSync(cratesDir, { withFileTypes: true })) {
      if (e.isDirectory() && isDir(path.join(cratesDir, e.name, 'src'))) {
        roots.push(path.join(cratesDir, e.name, 'src'));
      }
    }
  }
  return roots.filter(isDir);
}

// Workspace TS sources (packages/*/src, plugins/*/src and the desktop app's
// UI) — rows (a) and (b) scan these so an
// extraction into packages/ can never become the way around a file-size or
// dir-child budget.
function packagesSrcRoots(root) {
  const roots = [];
  for (const top of ['packages', 'plugins']) {
    const dir = path.join(root, top);
    if (!isDir(dir)) continue;
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory() && isDir(path.join(dir, e.name, 'src'))) roots.push(path.join(dir, e.name, 'src'));
    }
  }
  // The desktop app's UI has no src/: its sources are these three trees.
  for (const sub of ['app', 'site', 'bridge']) {
    const dir = path.join(root, 'apps', 'desktop', sub);
    if (isDir(dir)) roots.push(dir);
  }
  return roots;
}

// The desktop app: its Rust crate and its UI. Rows that only concern the app
// read these, and read zero in a tree without them.
const DESKTOP_SRC = path.join('crates', 'moss-desktop', 'src');
const APP_DIR = path.join('apps', 'desktop');

/** `.ts` files under `dir` that rows count (tests, declarations and generated code left out). */
function prodTsUnder(dir) {
  return walkFiles(dir).filter((f) => f.endsWith('.ts') && !isExcludedTs(f));
}

/** Rust under `dirs`, with `_tests.rs` siblings and `tests/` dirs left out. */
function prodRustUnder(dirs) {
  return dirs.flatMap((d) => walkFiles(d)).filter(
    (f) => f.endsWith('.rs') && !isRustTestSibling(f) && !f.split(path.sep).includes('tests'),
  );
}

/** `text` with every `#[cfg(test)]` item blanked, line count kept. */
function stripRustCfgTest(text) {
  const lines = text.split('\n');
  for (const [from, to] of rustCfgTestRanges(lines)) for (let k = from; k <= to; k++) lines[k] = '';
  return lines.join('\n');
}

/** The app's stylesheets and scripts, plus the design-system showcase pages its CSS is judged against. */
function appStyleFiles(root) {
  const files = walkFiles(path.join(root, APP_DIR, 'app')).filter((f) => /\.(css|ts)$/.test(f) && !/\.(test|spec)\.ts$/.test(f));
  const ds = path.join(root, APP_DIR, 'design-system');
  if (isDir(ds)) {
    for (const e of fs.readdirSync(ds, { withFileTypes: true })) {
      if (e.isFile() && e.name.endsWith('.html')) files.push(path.join(ds, e.name));
    }
  }
  return files;
}

// A surface floats by reading `var(--moss-elevation-N)`; a shadow literal is a
// second light source. Not depth, so not counted: `none`, a layer with no blur
// (a hairline or a ring, which is a border's job) and the shared focus ring. A
// bare `var(--anything-else)` is counted: it can hide a literal.
const SHADOW_MODEL_VARS = ['var(--moss-elevation-', 'var(--moss-chrome-elevation-', 'var(--moss-shadow-color)', 'var(--moss-focus-ring)'];
function splitTopLevel(text, sep) {
  const out = [];
  let depth = 0, cur = '';
  for (const ch of text) {
    if (ch === '(') depth++;
    else if (ch === ')') depth--;
    if (depth === 0 && (sep === ',' ? ch === ',' : /\s/.test(ch))) {
      if (cur.trim()) out.push(cur.trim());
      cur = '';
    } else cur += ch;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}
function layerPaintsDepth(layer) {
  const lengths = splitTopLevel(layer, ' ').filter((t) => /^(-?\.?\d|calc\()/.test(t));
  if (lengths.length === 0) return true; // an opaque `var(--x)` cannot be seen into
  const blur = lengths[2];
  return blur !== undefined && !/^-?0(px)?$/.test(blur);
}
function rawBoxShadowCount(text) {
  const stripped = text.replace(/\/\*[\s\S]*?\*\//g, '');
  let n = 0;
  // `box-shadow:` in CSS or a CSS-in-JS string, `boxShadow:` in a JS style object.
  for (const m of stripped.matchAll(/box-?[sS]hadow\s*:\s*["'`]?([^;}"'`]+)/g)) {
    const value = m[1].trim();
    if (/^(none|unset|initial|inherit|revert)$/.test(value)) continue;
    // Judged per layer: a literal umbra behind a model var is still a literal.
    const raw = (layer) => !SHADOW_MODEL_VARS.some((v) => layer.includes(v)) && layerPaintsDepth(layer);
    if (splitTopLevel(value, ',').some(raw)) n++;
  }
  return n;
}

// A radius that reads a token is judged by that token; an all-zero value
// paints no corner.
function rawBorderRadiusCount(text) {
  const stripped = text.replace(/\/\*[\s\S]*?\*\//g, '');
  let n = 0;
  // `(?<![\w-])`: a custom property named `--x-border-radius` defines a token, it does not use one.
  for (const m of stripped.matchAll(/(?<![\w-])border-?radius\s*:\s*["'`]?([^;,}"'`]+)/gi)) {
    const value = m[1].trim();
    if (/^(none|unset|initial|inherit|revert)$/i.test(value)) continue;
    if (value.includes('var(')) continue;
    if (value.split(/\s+/).every((p) => /^0(px|%|em|rem)?$/.test(p))) continue;
    n++;
  }
  return n;
}

/** Top-level selectors of a stylesheet (comma lists split, at-rules skipped). */
export function topLevelSelectors(cssText) {
  const text = cssText.replace(/\/\*[\s\S]*?\*\//g, '');
  const selectors = new Set();
  let depth = 0;
  let buf = '';
  for (const ch of text) {
    if (ch === '{') {
      if (depth === 0) {
        const sel = buf.replace(/\s+/g, ' ').trim();
        if (sel && !sel.startsWith('@')) {
          for (const part of sel.split(',')) if (part.trim()) selectors.add(part.trim());
        }
      }
      depth++;
      buf = '';
    } else if (ch === '}') {
      depth = Math.max(0, depth - 1);
      buf = '';
    } else if (ch === ';' && depth === 0) {
      buf = ''; // a statement at-rule (@import, @charset)
    } else if (depth === 0) {
      buf += ch;
    }
  }
  return selectors;
}

// The app's stylesheet aliases, as its Vite config resolves them.
const CSS_ALIASES = {
  '@moss-build-assets': path.join('crates', 'moss-build', 'src', 'assets'),
  '@moss-syntax-src': path.join('packages', 'moss-syntax', 'src'),
};

/** The file an `@import` in `fromFile` names, or undefined when a package specifier does not resolve. */
function resolveCssImport(root, fromFile, spec) {
  const alias = Object.keys(CSS_ALIASES).find((a) => spec === a || spec.startsWith(`${a}/`));
  if (alias) return path.join(root, CSS_ALIASES[alias], spec.slice(alias.length + 1));
  if (spec.startsWith('@')) {
    try {
      return createRequire(path.join(root, APP_DIR, 'package.json')).resolve(spec);
    } catch {
      return undefined;
    }
  }
  return path.resolve(path.dirname(fromFile), spec);
}

/** A stylesheet's selectors, through its `@import`s; `styles/shared/` is the legitimate shared home and is not followed. */
function bundleSelectorSet(root, bundleAbs, problems) {
  const visited = new Set();
  const selectors = new Set();
  const queue = [bundleAbs];
  while (queue.length) {
    const fileAbs = queue.pop();
    if (visited.has(fileAbs)) continue;
    visited.add(fileAbs);
    if (rel(root, fileAbs).includes('styles/shared/')) continue;
    if (!isFile(fileAbs)) {
      problems.push(`@import target missing: ${rel(root, fileAbs)}`);
      continue;
    }
    const text = read(fileAbs);
    for (const m of text.matchAll(/@import\s+(?:url\()?['"]([^'"]+)['"]\)?\s*;/g)) {
      const resolved = resolveCssImport(root, fileAbs, m[1]);
      if (resolved === undefined) {
        problems.push(`@import target did not resolve: ${m[1]} (from ${rel(root, fileAbs)}); a fresh worktree needs \`pnpm install\``);
        continue;
      }
      queue.push(resolved);
    }
    for (const s of topLevelSelectors(text)) selectors.add(s);
  }
  return selectors;
}

/**
 * Lines that set a Playwright `retries` or a wdio `retry` to anything but a
 * literal 0, or keep a trace or video only on a retry, which never comes.
 */
export function retrySettingCount(text) {
  const setting = /\b(?:retr(?:y|ies)|specFileRetries)\s*:\s*(?!0\b)\S|['"]on-(?:first|all)-retr(?:y|ies)['"]/;
  return text.split('\n').filter((l) => !/^\s*(?:\/\/|\*)/.test(l) && setting.test(l)).length;
}

/**
 * Comment lines carrying an ISO date: a line that starts `//` or `/*`, or sits
 * inside an open block comment. A date in code, a string or a trailing comment
 * does not count; the row is after history narrated in its own comment line.
 */
export function datedCommentLineCount(text) {
  let inBlock = false;
  let n = 0;
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    let isComment = false;
    if (inBlock) {
      isComment = true;
      if (line.includes('*/')) inBlock = false;
    } else if (line.startsWith('/*')) {
      isComment = true;
      if (line.indexOf('*/', 2) === -1) inBlock = true;
    } else if (line.startsWith('//')) {
      isComment = true;
    }
    if (isComment && /\b20\d\d-\d\d-\d\d\b/.test(line)) n++;
  }
  return n;
}

/**
 * Items the build's port seam declares: `fn`s of a trait and `pub` members of
 * a struct, counted at depth 1 by brace tracking. An `impl` is one runner's
 * answer to a port, not seam width. A closure port (`pub type X = dyn Fn…`) is
 * listed with count 0, since a type alias has no members to count.
 */
function seamItemsIn(root, files) {
  // These ask what kind of runner is on the other side rather than saying anything outbound.
  const PREDICATES = new Set(['shell_listening', 'wants_tier1', 'is_terminal', 'needs_a_seal']);
  const items = [];
  for (const f of files) {
    let text;
    try { text = read(f); } catch { continue; }
    const lines = stripRustCfgTest(text).split('\n');
    let block = null; // 'trait' | 'struct'
    let name = null;
    let count = 0;
    let depth = 0;
    const close = () => {
      if (block && count > 0) items.push({ file: rel(root, f), kind: block, name, count });
      block = null; name = null; count = 0;
    };
    for (const line of lines) {
      if (block) {
        if (block === 'trait') {
          const m = /^\s*(?:async\s+)?fn\s+(\w+)/.exec(line);
          if (m && depth === 1 && !PREDICATES.has(m[1])) count++;
        } else if (depth === 1 && /^\s*pub\s+\w+\s*:/.test(line)) {
          count++;
        }
        depth += (line.match(/{/g) || []).length - (line.match(/}/g) || []).length;
        if (depth <= 0) close();
        continue;
      }
      const cl = /^\s*pub\s+type\s+(\w+)\s*=/.exec(line);
      if (cl && /\bdyn\s+Fn/.test(line)) {
        items.push({ file: rel(root, f), kind: 'closure', name: cl[1], count: 0 });
        continue;
      }
      const t = /^\s*(?:pub(?:\([^)]*\))?\s+)?trait\s+(\w+)/.exec(line);
      const st = /;\s*$/.test(line) ? null : /^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)/.exec(line);
      if (t || st) {
        block = t ? 'trait' : 'struct';
        name = (t || st)[1];
        depth = (line.match(/{/g) || []).length - (line.match(/}/g) || []).length;
        if (depth <= 0) close();
      }
    }
  }
  return items;
}

/** The port files: `ports.rs` and `ports/**` beside each crate's `src/` or its `src/build/`. */
function seamFiles(root) {
  const files = [];
  for (const r of rustProdRoots(root)) {
    for (const base of [path.join(r, 'build'), r]) {
      const f = path.join(base, 'ports.rs');
      if (isFile(f)) files.push(f);
      const d = path.join(base, 'ports');
      if (isDir(d)) files.push(...walkFiles(d).filter((g) => g.endsWith('.rs') && !isRustTestSibling(g)));
    }
  }
  return files;
}

// ---------------------------------------------------------------------------
// row collectors
// ---------------------------------------------------------------------------

// Every file rows (a) and (g) measure: Rust sources under each crate's src
// (test siblings excluded) and TS sources under each package's src.
function prodSourceFiles(root) {
  const files = [];
  for (const dir of rustProdRoots(root)) {
    for (const f of walkFiles(dir)) if (f.endsWith('.rs') && !isRustTestSibling(f)) files.push(f);
  }
  for (const dir of packagesSrcRoots(root)) {
    for (const f of walkFiles(dir)) if (f.endsWith('.ts') && !isExcludedTs(f)) files.push(f);
  }
  return files;
}

const collectors = {
  // (a) files over 800 code lines → map {path: codeLines}
  prod_lines_per_file(root, baseline) {
    const tables = baseline?.rows?.prod_lines_per_file?.data_tables ?? {};
    const map = {};
    for (const f of prodSourceFiles(root)) {
      const n = countProdLinesFor(f);
      if (n > 800 && !(rel(root, f) in tables)) map[rel(root, f)] = n;
    }
    return { kind: 'map', map, threshold: 800, unit: 'code lines' };
  },

  // (g) production functions over 200 code lines → map {path::fn: codeLines}
  lines_per_function(root) {
    const map = {};
    for (const f of prodSourceFiles(root)) {
      for (const fn of analyzeFile(f).functions) {
        if (fn.codeLines > 200) map[`${rel(root, f)}::${fn.name}`] = fn.codeLines;
      }
    }
    return { kind: 'map', map, threshold: 200, unit: 'code lines' };
  },

  // (b) direct children per directory → map {dir: count}; new dirs budget <=15
  children_per_dir(root) {
    const map = {};
    const roots = [...rustProdRoots(root), ...packagesSrcRoots(root)].filter(isDir);
    for (const r of roots) {
      for (const dir of walkDirs(r)) {
        let n = 0;
        for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
          if (e.name.startsWith('.')) continue;
          if (e.isDirectory() && (e.name === '__tests__' || PRUNE_DIRS.has(e.name))) continue;
          if (e.isFile() && (e.name.endsWith('.test.ts') || isRustTestSibling(e.name))) continue;
          n++;
        }
        map[rel(root, dir)] = n;
      }
    }
    return { kind: 'map', map, newBudget: 15, unit: 'direct children' };
  },

  // (e) mirror-comment markers across crates/ and the desktop app's TS.
  mirror_markers(root) {
    const files = [];
    const cratesDir = path.join(root, 'crates');
    if (isDir(cratesDir)) {
      for (const f of walkFiles(cratesDir)) {
        if (f.endsWith('.rs')) {
          if (f.split(path.sep).includes('tests')) continue;
          files.push(f);
        } else if (f.endsWith('.ts') && !isExcludedTs(f)) {
          files.push(f);
        }
      }
    }
    files.push(...prodTsUnder(path.join(root, APP_DIR)));
    return { kind: 'scalar', ...countAcross(root, files, [/keep in sync|must match|mirror of/gi]) };
  },

  // (i) literal corners and shadows in the shared UI's stylesheets
  raw_radius_shadow_ui(root) {
    const dir = path.join(root, 'packages', 'moss-ui', 'src', 'ui');
    const files = isDir(dir) ? walkFiles(dir).filter((f) => f.endsWith('.css')) : [];
    return { kind: 'scalar', ...countAcross(root, files, rawRadiusShadowCount) };
  },
  // (j) raw environment reads in moss-build's production Rust, test modules
  // and comments left out, the recording accessor's own module excepted.
  raw_env_reads(root) {
    const dir = path.join(root, 'crates', 'moss-build', 'src');
    const accessor = path.join(dir, 'build', 'inputs.rs');
    const files = isDir(dir)
      ? walkFiles(dir).filter((f) => f.endsWith('.rs') && !isRustTestSibling(f) && f !== accessor)
      : [];
    const prodCode = (text) => {
      const lines = stripNonCode(text, true).split('\n');
      for (const [from, to] of rustCfgTestRanges(lines)) for (let k = from; k <= to; k++) lines[k] = '';
      return lines.join('\n');
    };
    return { kind: 'scalar', ...countAcross(root, files, [/\benv::var(?:_os)?\s*\(/g], prodCode) };
  },

  // (l) inline backslash-to-slash replacements in production Rust, the
  // owner's module excepted.
  inline_separators(root) {
    const owner = path.join(root, 'crates', 'moss-core', 'src', 'slug.rs');
    const cratesDir = path.join(root, 'crates');
    const files = isDir(cratesDir)
      ? walkFiles(cratesDir).filter((f) => {
          const parts = path.relative(cratesDir, f).split(path.sep);
          return parts[1] === 'src' && f.endsWith('.rs') && !parts.includes('tests') && !isRustTestSibling(f) && f !== owner;
        })
      : [];
    // Literals survive here (stripNonCode would empty the ones the pattern names);
    // only the test modules are blanked.
    const prodCode = (text) => {
      const lines = text.split('\n');
      for (const [from, to] of rustCfgTestRanges(stripNonCode(text, true).split('\n'))) for (let k = from; k <= to; k++) lines[k] = '';
      return lines.join('\n');
    };
    return { kind: 'scalar', ...countAcross(root, files, [/\.replace\(\s*(?:'\\\\'|"\\\\")\s*,\s*(?:"\/"|'\/')\s*\)/g], prodCode) };
  },

  // (f) distinct production dependencies per crate → map {Cargo.toml: count}.
  // A tree without a root Cargo.toml has no crates to count.
  direct_deps_per_crate(root) {
    const map = {};
    if (isFile(path.join(root, 'Cargo.toml'))) {
      for (const p of cargoMetadata(root).packages) {
        const names = new Set(p.dependencies.filter((d) => d.kind === null).map((d) => d.rename ?? d.name));
        if (names.size > 0) map[rel(root, p.manifest_path)] = names.size;
      }
    }
    return { kind: 'map', map, threshold: 0, unit: 'direct dependencies' };
  },

  // --- the build's seams -----------------------------------------------------

  // (d) raw `.emit(` / `.emit_to(` in production Rust; moss-core has no event surface.
  raw_emit(root) {
    const files = rustProdRoots(root)
      .filter((d) => !d.includes(`crates${path.sep}moss-core`))
      .flatMap((d) => walkFiles(d))
      .filter((f) => f.endsWith('.rs'));
    return { kind: 'scalar', ...countAcross(root, files, [/\.emit_to\(|\.emit\(/g]) };
  },

  // (m) every `invoke("…")` a plugin makes has an arm in moss-build's host
  // function table. Keyed by command name: a new unbridged one is red.
  host_fn_parity(root) {
    const invokeRe = /invoke(?:<[^>]*>)?\(\s*['"]([a-z_0-9]+)['"]/g;
    const sdkCmds = new Set();
    for (const f of prodTsUnder(path.join(root, 'plugins'))) {
      if (/mock/i.test(path.basename(f))) continue;
      for (const m of read(f).matchAll(invokeRe)) sdkCmds.add(m[1]);
    }
    const hostFns = path.join(root, 'crates', 'moss-build', 'src', 'engine', 'host_fns.rs');
    const map = {};
    if (isFile(hostFns)) {
      const arms = new Set([...read(hostFns).matchAll(/^\s*['"]([a-z_0-9]+)['"]\s*=>/gm)].map((m) => m[1]));
      for (const c of [...sdkCmds].sort()) if (!arms.has(c)) map[c] = 1;
    }
    return { kind: 'map', map, setNames: true, unit: 'unbridged command', remedy: 'bridge it in host_fns.rs' };
  },

  // (s) a `#[tauri::command]` missing from `command_list!` in registry.rs.
  // That list is what the bindings and every caller-resolving tool enumerate,
  // so a command outside it is reachable at runtime and invisible to tooling.
  // Not counted: the `generate_handler!` fallback in lib.rs (commands whose
  // types are not `specta::Type`) and `#[cfg(test)]` declarations.
  command_surface_parity(root) {
    const src = path.join(root, DESKTOP_SRC);
    const listed = new Set();
    const reg = path.join(src, 'registry.rs');
    if (isFile(reg)) {
      for (const line of read(reg).split('\n')) {
        const l = line.trim();
        if (!l || l.startsWith('//')) continue;
        // an entry on its own line, or the debug-build splice `command_list!(mod::name,)`
        const m = /^((?:crate::)?[a-z_0-9]+(?:::[a-z_0-9]+)+)\s*,$/.exec(l)
          || /command_list!\(\s*([a-z_0-9]+(?:::[a-z_0-9]+)+)\s*,?\s*\)/.exec(l);
        if (m) listed.add(m[1].split('::').pop());
      }
    }
    const lib = path.join(src, 'lib.rs');
    if (isFile(lib)) {
      const g = /generate_handler!\[([^\]]*)\]/.exec(read(lib));
      if (g) for (const m of g[1].matchAll(/([a-z_0-9]+)\s*(?:,|$)/g)) listed.add(m[1]);
    }
    const declRe =
      /#\[tauri::command[^\]]*\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-z_0-9]+)/g;
    const map = {};
    for (const f of walkFiles(src).filter((f) => f.endsWith('.rs'))) {
      const text = read(f);
      for (const m of text.matchAll(declRe)) {
        if (listed.has(m[1])) continue;
        if (/#\[cfg\(test\)\]/.test(text.slice(Math.max(0, m.index - 400), m.index))) continue;
        map[m[1]] = 1;
      }
    }
    return {
      kind: 'map', map, setNames: true, unit: 'unregistered command',
      remedy: `add it to command_list! in ${DESKTOP_SRC}/registry.rs (never reorder the list)`,
    };
  },

  // (z) `pub use moss_build::…::*` (or moss_core) in the desktop crate. A glob
  // re-export hides which crate a symbol really lives in.
  engine_glob_reexports(root) {
    const files = walkFiles(path.join(root, DESKTOP_SRC)).filter((f) => f.endsWith('.rs'));
    return {
      kind: 'scalar',
      ...countAcross(root, files, [/pub(?:\([a-z:]+\))?\s+use\s+moss_(?:build|core)(?:::[A-Za-z0-9_]+)*::\*/g]),
    };
  },

  // (o) how much the build says across its port seam: trait methods plus
  // value-struct members. Counting width rather than traits means folding a
  // new signal onto an existing trait moves the number as much as a new trait.
  seam_surface(root) {
    let total = 0;
    const detail = {};
    for (const it of seamItemsIn(root, seamFiles(root))) {
      total += it.count;
      if (it.count) detail[it.file] = (detail[it.file] || 0) + it.count;
    }
    return { kind: 'scalar', total, detail };
  },

  // (v) AppHost width: the app-side half of the engine seam, which row (o)
  // cannot see. Same scanner, so width cannot hide by moving between the two.
  app_host_surface(root) {
    const f = path.join(root, 'crates', 'moss-build', 'src', 'engine', 'app_host.rs');
    let total = 0;
    const detail = {};
    for (const it of isFile(f) ? seamItemsIn(root, [f]) : []) {
      if (it.kind !== 'trait') continue;
      total += it.count;
      detail[it.name] = it.count;
    }
    return { kind: 'scalar', total, detail };
  },

  // --- the engine's single owners -------------------------------------------

  // (p) tag-aware string or regex passes over already-emitted HTML. A
  // structural change lands as a block transform before rendering; only
  // additive attribute injection is a sanctioned pass. Counted: `Regex::new`,
  // `.replace*` and locate-then-splice calls whose needle names a tag or an
  // `href="`/`class="`/`src="` prefix. `.contains("<…")` is a read, not counted.
  html_string_mutation(root) {
    const STR_BODY = String.raw`(?:\\.|[^"\\])*`;
    const OPEN = String.raw`\(\s*&?(?:r#*)?"`;
    const NEEDLE = ['<', String.raw`href=\\?"`, String.raw`class=\\?"`, String.raw`src=\\?"`].join('|');
    const TAG_ARG = OPEN + STR_BODY + `(?:${NEEDLE})`;
    return {
      kind: 'scalar',
      ...countAcross(root, prodRustUnder(rustProdRoots(root)), [
        new RegExp(String.raw`Regex::new` + TAG_ARG, 'g'),
        new RegExp(String.raw`\.replace(?:n|_all)?` + TAG_ARG, 'g'),
        new RegExp(String.raw`\.(?:find|rfind|split_once|rsplit_once|splitn|split|match_indices)` + TAG_ARG, 'g'),
      ], stripRustCfgTest),
    };
  },

  // (q) `pulldown_cmark::Parser::new` outside moss-core, whose ast/ is the one
  // parse entry point. Keyed by site, so swapping a known site for a new one
  // at the same total still goes red.
  raw_pulldown_parser(root) {
    const files = prodRustUnder(rustProdRoots(root).filter((d) => !d.includes(`crates${path.sep}moss-core`)));
    const map = {};
    for (const f of files) {
      stripRustCfgTest(read(f)).split('\n').forEach((line, i) => {
        if (/\bParser::new(?:_ext)?\(/.test(line)) map[`${rel(root, f)}:${i + 1}`] = 1;
      });
    }
    return { kind: 'map', map, setNames: true, unit: 'raw parser call site' };
  },

  // (u) a `---` delimiter scan outside `moss_core::frontmatter`, the one
  // answer to where a file's frontmatter ends, in both dialects. Each
  // surviving site is a `---` that is not a frontmatter delimiter.
  hand_rolled_frontmatter_split(root) {
    const owner = 'crates/moss-core/src/frontmatter.rs';
    const VERBS = [
      'starts_with', 'ends_with', 'strip_prefix', 'strip_suffix',
      'split_once', 'rsplit_once', 'splitn', 'rsplitn', 'split', 'rsplit',
      'find', 'rfind', 'contains',
      'trim_start_matches', 'trim_end_matches', 'trim_matches', 'eq',
    ].join('|');
    const re = new RegExp(
      `(?:${VERBS})\\(\\s*(?:[0-9]+\\s*,\\s*)?"[^"\n]*---`
      + `|[=!]=\\s*"[^"\n]*---"`
      + `|"[^"\n]*---"\\s*[=!]=`
      + `|matches!\\([^)]*"[^"\n]*---"`,
    );
    const map = {};
    for (const f of prodRustUnder(rustProdRoots(root))) {
      const lines = stripRustCfgTest(read(f)).split('\n');
      // Only the splitter functions themselves are exempt, not the whole owner file.
      const isOwner = rel(root, f) === owner;
      let exempt = false;
      for (let i = 0; i < lines.length; i++) {
        if (isOwner) {
          if (/^(?:pub )?fn (?:frontmatter|yaml|simplified)_span\(/.test(lines[i])) exempt = true;
          else if (/^(?:pub )?(?:fn|struct|enum|impl|const) /.test(lines[i])) exempt = false;
          if (exempt) continue;
        }
        if (lines[i].trimStart().startsWith('//')) continue;
        if (re.test(lines[i])) map[`${rel(root, f)}:${i + 1}`] = 1;
      }
    }
    return { kind: 'map', map, setNames: true, unit: 'hand-rolled frontmatter split' };
  },

  // (n) branching on a channel's source: nothing outside the install
  // machinery may, so the baseline is the enum, its registry rows and the
  // install routing.
  channel_source_forks(root) {
    const files = [
      ...rustProdRoots(root).flatMap((d) => walkFiles(d)).filter((f) => f.endsWith('.rs')),
      ...prodTsUnder(path.join(root, APP_DIR)),
    ];
    return { kind: 'scalar', ...countAcross(root, files, [/ChannelSource::/g, /source\s*===\s*['"]builtin['"]/g]) };
  },

  // (ag) tauri webview constructors outside window_controller's two builders.
  raw_webview_constructor(root) {
    const files = rustProdRoots(root).flatMap((d) => walkFiles(d)).filter((f) => f.endsWith('.rs'));
    return { kind: 'scalar', ...countAcross(root, files, [/\bWebview(?:Window)?Builder::new\(/g]) };
  },

  // --- the desktop app's UI --------------------------------------------------

  // (ah) native `confirm()` in the app.
  window_confirm(root) {
    return {
      kind: 'scalar',
      ...countAcross(root, prodTsUnder(path.join(root, APP_DIR, 'app')), [/window\.confirm\(/g, /(?<=^|[\s(!])confirm\(/gm]),
    };
  },

  // (y) a `<select>` or `<input>` built by hand outside app/shared/ui, which
  // owns the pill select, pill input and toggle.
  raw_form_control(root) {
    const files = prodTsUnder(path.join(root, APP_DIR, 'app'))
      .filter((f) => !f.split(path.sep).includes('shared') || !f.includes(`${path.sep}ui${path.sep}`));
    return {
      kind: 'scalar',
      ...countAcross(root, files, [/createElement\(\s*["']select["']\s*\)/g, /createElement\(\s*["']input["']\s*\)/g]),
    };
  },

  // (ai) raw `invoke(` in the app and site bundles outside the platform seam.
  raw_invoke(root) {
    const files = [path.join(root, APP_DIR, 'app'), path.join(root, APP_DIR, 'site')]
      .flatMap(prodTsUnder)
      .filter((f) => !f.split(path.sep).includes('platform'));
    return { kind: 'scalar', ...countAcross(root, files, [/\binvoke\(/g]) };
  },

  // (aj) top-level selectors defined in two or more of the three bundle stylesheets.
  duplicated_selectors(root) {
    const bundles = ['app/style.css', 'app/launcher/launcher.css', 'app/editor/editor.css'];
    if (!isDir(path.join(root, APP_DIR, 'app'))) return { kind: 'scalar', total: 0, detail: {} };
    const problems = [];
    const seenIn = new Map();
    for (const b of bundles) {
      const abs = path.join(root, APP_DIR, ...b.split('/'));
      if (!isFile(abs)) {
        problems.push(`bundle stylesheet not found: ${rel(root, abs)}`);
        continue;
      }
      for (const sel of bundleSelectorSet(root, abs, problems)) seenIn.set(sel, [...(seenIn.get(sel) ?? []), b]);
    }
    if (problems.length) return { kind: 'scalar', total: -1, detail: {}, problems };
    const detail = {};
    for (const [sel, where] of seenIn) if (where.length >= 2) detail[sel] = where.join(' + ');
    return { kind: 'scalar', total: Object.keys(detail).length, detail };
  },

  // (r) z-index literals in the app that do not read the --z-* scale. Prose
  // about layering in comments is not counted, nor `calc(var(--z-…) + 1)` or a
  // `${…}` interpolation. A literal ordering siblings inside one stacking
  // context is legitimate, so this shrinks by judgement, not to zero.
  raw_z_index(root) {
    const app = path.join(root, APP_DIR, 'app');
    const files = [...walkFiles(app).filter((f) => f.endsWith('.css')), ...prodTsUnder(app)];
    return {
      kind: 'scalar',
      ...countAcross(root, files, [/z-index:(?!\s*(?:var\(|calc\(\s*var\(|\$\{))/g], (t) => t.replace(/\/\*[\s\S]*?\*\//g, '')),
    };
  },

  // (w) box-shadow literals in the app, outside the elevation model.
  raw_box_shadow_app(root) {
    return { kind: 'scalar', ...countAcross(root, appStyleFiles(root), rawBoxShadowCount) };
  },

  // (x) box-shadow literals in what ships to readers: the site stylesheets and the site bundle.
  raw_box_shadow_site(root) {
    const files = [
      ...walkFiles(path.join(root, 'crates', 'moss-build', 'src', 'assets', 'css')).filter((f) => f.endsWith('.css')),
      ...walkFiles(path.join(root, APP_DIR, 'site')).filter((f) => /\.(css|ts)$/.test(f) && !/\.(test|spec)\.ts$/.test(f)),
    ];
    return { kind: 'scalar', ...countAcross(root, files, rawBoxShadowCount) };
  },

  // (aa) literal border-radius in the app. Wider than button shapes on
  // purpose (that needs a selector-aware parser), so it never reaches zero.
  raw_border_radius_app(root) {
    return { kind: 'scalar', ...countAcross(root, appStyleFiles(root), rawBorderRadiusCount) };
  },

  // (ac) an app file with a menu, listbox or anchored-popup class that imports
  // neither `dismiss-outside` nor `ctx-menu`, so an outside click (a drag
  // region, another webview, the preview frame) may not close it. The class
  // list is the "Anchored popups" layer of design-system/layer-table.json,
  // less `tooltip`, `autocomplete` and `.pop`. A file that closes another way
  // says so with a `popup-dismiss: <reason>` comment.
  popup_without_outside_dismiss(root) {
    const files = prodTsUnder(path.join(root, APP_DIR, 'app')).filter((f) => !/^test-setup[^/]*\.ts$/.test(path.basename(f)));
    const map = {};
    const unit = 'popup file';
    const remedy = 'use openCtxMenu or armOutsideDismiss (shared/ui), or say why not with a `popup-dismiss: <reason>` comment';
    if (files.length === 0) return { kind: 'map', map, setNames: true, unit, remedy };
    const table = JSON.parse(read(path.join(root, APP_DIR, 'design-system', 'layer-table.json')));
    const layer = table.layers.find((l) => l.name === 'Anchored popups');
    const skip = new Set(['tooltip', 'autocomplete', '\\.pop\\b']);
    const tokens = layer.match.split('|').filter((t) => !skip.has(t));
    const cls = new RegExp(`(?<![A-Za-z0-9_])(?:${tokens.join('|')})(?![A-Za-z0-9_-])`);
    const role = /role=["'](?:menu|listbox)["']|aria-haspopup|["']role["']\s*,\s*["'](?:menu|listbox)["']/;
    const imports = /from\s+['"][^'"]*(?:dismiss-outside|ctx-menu)['"]/;
    for (const f of files) {
      const text = read(f);
      if (imports.test(text) || /popup-dismiss:/.test(text)) continue;
      const code = text
        .replace(/^\s*(?:\/\/|\/?\*).*$/gm, '')
        .replace(/^\s*(?:import|export)\b[^;]*?from\s+['"][^'"]*['"];?/gm, '')
        .replace(/\s\/\/ .*$/gm, '');
      if (cls.test(code) || role.test(code)) map[rel(root, f)] = 1;
    }
    return { kind: 'map', map, setNames: true, unit, remedy };
  },

  // (ab) comment lines carrying a date in the desktop crate and app: history
  // belongs in the commit message.
  dated_comment_lines(root) {
    const files = [...prodRustUnder([path.join(root, DESKTOP_SRC)]), ...prodTsUnder(path.join(root, APP_DIR))];
    return { kind: 'scalar', ...countAcross(root, files, datedCommentLineCount) };
  },

  // --- tests ------------------------------------------------------------------

  // (ae) test settings that re-run a failing test. A retry turns a race into a
  // green run nobody reads; the test is fixed, or benched with test.fixme.
  test_retries(root) {
    const map = {};
    const add = (f, n) => { if (n) map[rel(root, f)] = n; };
    const config = /^(?:playwright|vitest|vite|wdio)[\w.-]*\.(?:config|conf|workspace)\.[cm]?[jt]s$/;
    const flag = /(?:playwright|vitest|wdio)\b.*--retr(?:y|ies)[= ](?!0\b)\d/g;
    for (const f of walkFiles(root)) {
      const r = rel(root, f);
      if (/\.[cm]?[jt]s$/.test(f) && (config.test(path.basename(f)) || /(?:^|\/)(?:playwright|tests)\//.test(r))) {
        add(f, retrySettingCount(read(f)));
      } else if (path.basename(f) === 'package.json' || (/(?:^|\/)scripts\//.test(r) && !r.includes('__tests__'))) {
        add(f, countMatches(read(f), flag));
      }
    }
    for (const f of walkFiles(path.join(root, '.github', 'workflows'))) add(f, countMatches(read(f), flag));
    return {
      kind: 'map', map, setNames: true, unit: 'retry setting',
      remedy: 'fix the race, or bench the test with test.fixme and row (af)',
    };
  },

  // (af) benched tests. Each is accepted with its holder and an end date as
  // the reason, so the baseline is the bench list.
  benched_tests(root) {
    const map = {};
    for (const f of walkFiles(root)) {
      if (!/\.[cm]?[jt]s$/.test(f) || !/(?:^|\/)tests\//.test(rel(root, f))) continue;
      const n = countMatches(read(f), /\b(?:test|it)(?:\.describe)?\.fixme\(/g);
      if (n) map[rel(root, f)] = n;
    }
    return {
      kind: 'map', map, setNames: true, unit: 'benched test',
      remedy: 'fix it, or accept it with "<holder>, until YYYY-MM-DD: <cause>" as the reason, at most 14 days out',
    };
  },
};

/** Workspace manifests as cargo reads them: no build, no network, no lock
 *  resolution. Fails closed, since an unread manifest would count as zero. */
function cargoMetadata(root) {
  const r = spawnSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--offline'], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  if (r.error || r.status !== 0) {
    console.error(`RED direct_deps_per_crate: \`cargo metadata\` failed in ${root}: ${r.error?.message ?? r.stderr.trim()}`);
    process.exit(1);
  }
  return JSON.parse(r.stdout);
}

const ROWS = {
  prod_lines_per_file: { letter: 'a', disposition: 'permanent' },
  children_per_dir: { letter: 'b', disposition: 'permanent' },
  mirror_markers: { letter: 'e', disposition: 'permanent' },
  direct_deps_per_crate: { letter: 'f', disposition: 'permanent' },
  lines_per_function: { letter: 'g', disposition: 'permanent' },
  string_slices_per_crate: { letter: 'h', disposition: 'permanent' },
  raw_radius_shadow_ui: { letter: 'i', disposition: 'permanent' },
  raw_env_reads: { letter: 'j', disposition: 'permanent' },
  artifact_bytes: { letter: 'k', disposition: 'permanent' },
  inline_separators: { letter: 'l', disposition: 'permanent' },
  raw_emit: { letter: 'd', disposition: 'permanent-tripwire' },
  host_fn_parity: { letter: 'm', disposition: 'permanent-tripwire' },
  channel_source_forks: { letter: 'n', disposition: 'permanent-tripwire' },
  seam_surface: { letter: 'o', disposition: 'permanent-tripwire' },
  html_string_mutation: { letter: 'p', disposition: 'permanent-tripwire' },
  raw_pulldown_parser: { letter: 'q', disposition: 'permanent-tripwire' },
  raw_z_index: { letter: 'r', disposition: 'permanent' },
  command_surface_parity: { letter: 's', disposition: 'permanent-tripwire' },
  hand_rolled_frontmatter_split: { letter: 'u', disposition: 'permanent-tripwire' },
  app_host_surface: { letter: 'v', disposition: 'permanent-tripwire' },
  raw_box_shadow_app: { letter: 'w', disposition: 'permanent' },
  raw_box_shadow_site: { letter: 'x', disposition: 'permanent' },
  raw_form_control: { letter: 'y', disposition: 'permanent' },
  engine_glob_reexports: { letter: 'z', disposition: 'permanent-tripwire' },
  raw_border_radius_app: { letter: 'aa', disposition: 'permanent' },
  dated_comment_lines: { letter: 'ab', disposition: 'permanent' },
  popup_without_outside_dismiss: { letter: 'ac', disposition: 'permanent-tripwire' },
  test_retries: { letter: 'ae', disposition: 'permanent-tripwire' },
  benched_tests: { letter: 'af', disposition: 'permanent' },
  raw_webview_constructor: { letter: 'ag', disposition: 'permanent-tripwire' },
  window_confirm: { letter: 'ah', disposition: 'permanent' },
  raw_invoke: { letter: 'ai', disposition: 'permanent' },
  duplicated_selectors: { letter: 'aj', disposition: 'retires-at:css-import-rule' },
};

export function collectCurrent(root, baseline) {
  const out = {};
  for (const key of Object.keys(ROWS)) if (collectors[key]) out[key] = collectors[key](root, baseline);
  return out;
}

// ---------------------------------------------------------------------------
// baseline I/O
// ---------------------------------------------------------------------------

// `size --baseline <file>`: another repo keeps its own binary's row in a file
// of the same shape, so one verb serves both without that repo's numbers here.
let baselineOverride;

function baselinePath() {
  return baselineOverride ?? path.join(SCRIPT_DIR, 'ratchet-baseline.open.json');
}

/**
 * Object keys that appear more than once in the same object — ported
 * verbatim (minus its multi-repo framing) from desktop's ratchet.mjs. Two
 * branches that independently `accept` the SAME newly-over-baseline file
 * each append one new `"path": ceiling` line to a row's `value` map at the
 * same insertion point (right after the same prior last entry); a merge can
 * keep both additions without git ever flagging a textual conflict, leaving
 * that key written twice. `JSON.parse` silently keeps only the last one, so
 * one branch's raise — and the trailer that justified it — would disappear
 * without this check ever looking at it.
 */
export function findDuplicateJsonKeys(text) {
  const dups = [];
  const stack = [];
  let line = 1;
  let i = 0;

  while (i < text.length) {
    const c = text[i];
    if (c === '\n') { line++; i++; continue; }
    if (c === '{') { stack.push(new Map()); i++; continue; }
    if (c === '[') { stack.push(null); i++; continue; }
    if (c === '}' || c === ']') { stack.pop(); i++; continue; }
    if (c !== '"') { i++; continue; }

    const startLine = line;
    const rawStart = i;
    i++;
    while (i < text.length && text[i] !== '"') {
      if (text[i] === '\\') {
        if (text[i + 1] === '\n') line++;
        i += 2;
        continue;
      }
      if (text[i] === '\n') line++;
      i++;
    }
    i++;

    const frame = stack[stack.length - 1];
    if (!(frame instanceof Map)) continue;

    let j = i;
    while (j < text.length && /\s/.test(text[j])) j++;
    if (text[j] !== ':') continue;

    const raw = text.slice(rawStart, i);
    let name;
    try { name = JSON.parse(raw); } catch { name = raw; }

    const firstLine = frame.get(name);
    if (firstLine !== undefined) dups.push({ key: name, line: startLine, firstLine });
    else frame.set(name, startLine);
  }

  return dups;
}

function loadBaseline() {
  const p = baselinePath();
  if (!isFile(p)) {
    console.error(`RED baseline file missing: ${p}`);
    process.exit(1);
  }
  const text = read(p);

  const dups = findDuplicateJsonKeys(text);
  if (dups.length) {
    console.error(`RED ${p}: duplicate key(s) — the file does not say what it appears to say.`);
    for (const d of dups) {
      console.error(`  line ${d.line}: "${d.key}" — already set at line ${d.firstLine}`);
    }
    console.error('  Two records were probably fused by a merge. Read them apart by hand;');
    console.error('  do NOT run accept/tighten first — saving would discard one for good.');
    process.exit(1);
  }

  try {
    return JSON.parse(text);
  } catch (e) {
    console.error(`RED ${p}: not valid JSON — ${e.message}`);
    process.exit(1);
  }
}

function saveBaseline(baseline) {
  fs.writeFileSync(baselinePath(), JSON.stringify(baseline, null, 2) + '\n');
}

// ---------------------------------------------------------------------------
// ARCHITECTURE.md's generated "Known debt" block — the single reader-facing
// view of prod_lines_per_file.oversized{}, so the list a stranger reads
// there can never drift from what the baseline actually disposes (see
// self-check 4 and the `docs` command). Next to this script's own repo root,
// same way baselinePath() finds the baseline regardless of --root.
// ---------------------------------------------------------------------------

function architectureDocPath() {
  return path.join(SCRIPT_DIR, '..', 'ARCHITECTURE.md');
}

const KNOWN_DEBT_START = '<!-- ratchet:known-debt:start -->';
const KNOWN_DEBT_END = '<!-- ratchet:known-debt:end -->';

/**
 * `{path, lines, reason}` for every `oversized{}` entry of `rowKey` whose
 * measure is still over that row's disposition line right now — sorted
 * largest first. An entry self-check 2c would flag as stale (shrank, or is
 * gone) is left out here too: the doc block and the self-check must agree on
 * what counts as current debt.
 */
function knownDebtRows(baseline, current, rowKey) {
  const disp = baseline.rows?.[rowKey]?.oversized ?? {};
  const map = current[rowKey]?.map ?? {};
  const rows = [];
  for (const [p, d] of Object.entries(disp)) {
    const n = map[p];
    const reason = dispositionText(d);
    if (typeof n !== 'number' || n <= DISPOSITION_OVER[rowKey]) continue;
    if (reason === undefined || !reason.trim()) continue;
    rows.push({ path: p, lines: n, reason: reason.trim() });
  }
  rows.sort((a, b) => b.lines - a.lines);
  return rows;
}

function renderKnownDebtTable(noun, rows) {
  const lines = [`| ${noun} | Code lines | Disposition |`, '|---|---:|---|'];
  for (const r of rows) lines.push(`| \`${r.path}\` | ${r.lines} | ${r.reason} |`);
  return lines.join('\n');
}

/** The Known-debt block's body: functions over 500 code lines first, then
 *  files over 1000, each as its own table (an empty one is left out). */
function renderKnownDebt(baseline, current) {
  const parts = [];
  const fns = knownDebtRows(baseline, current, 'lines_per_function');
  if (fns.length) parts.push(`Functions over ${DISPOSITION_OVER.lines_per_function} code lines:\n\n${renderKnownDebtTable('Function', fns)}`);
  const files = knownDebtRows(baseline, current, 'prod_lines_per_file');
  if (files.length) parts.push(`Files over ${DISPOSITION_OVER.prod_lines_per_file} code lines:\n\n${renderKnownDebtTable('File', files)}`);
  return parts.join('\n\n');
}

/**
 * ARCHITECTURE.md's text with the block between KNOWN_DEBT_START/END
 * replaced by a freshly rendered one for `current`'s measures — or `null` if
 * `doc` doesn't carry both markers (nothing to splice into). Used both to
 * write the file (`docs`) and, unmodified, to detect staleness (self-check 4,
 * `docs --check`): the same render must equal what's on disk.
 */
function renderArchitectureDoc(doc, baseline, current) {
  const startIdx = doc.indexOf(KNOWN_DEBT_START);
  const endIdx = doc.indexOf(KNOWN_DEBT_END);
  if (startIdx === -1 || endIdx === -1 || endIdx < startIdx) return null;
  const before = doc.slice(0, startIdx + KNOWN_DEBT_START.length);
  const after = doc.slice(endIdx);
  return `${before}\n${renderKnownDebt(baseline, current)}\n${after}`;
}

function cmdDocs(root, { check } = {}) {
  const docPath = architectureDocPath();
  if (!isFile(docPath)) {
    console.log(`docs: no ARCHITECTURE.md at ${docPath} — nothing to generate`);
    return;
  }
  const baseline = loadBaseline();
  // The block reads rows (a) and (g); collecting every row would need cargo here.
  const current = {
    prod_lines_per_file: collectors.prod_lines_per_file(root, baseline),
    lines_per_function: collectors.lines_per_function(root),
  };
  const doc = read(docPath);
  const rendered = renderArchitectureDoc(doc, baseline, current);
  if (rendered === null) {
    console.error(`docs: ARCHITECTURE.md is missing the ${KNOWN_DEBT_START} / ${KNOWN_DEBT_END} markers`);
    process.exit(1);
  }
  if (check) {
    if (rendered !== doc) {
      console.error("RED ARCHITECTURE.md's Known-debt block is stale — run `node scripts/ratchet.mjs docs` to regenerate it.");
      process.exit(1);
    }
    console.log("OK ARCHITECTURE.md's Known-debt block matches the baseline.");
    return;
  }
  if (rendered === doc) {
    console.log("ARCHITECTURE.md's Known-debt block is already up to date.");
    return;
  }
  fs.writeFileSync(docPath, rendered);
  console.log('regenerated ARCHITECTURE.md\'s Known-debt block.');
}

// ---------------------------------------------------------------------------
// self-checks
// ---------------------------------------------------------------------------

function runSelfChecks(root, baseline, current, violations) {
  // 1. row table <-> baseline agreement + every row has a disposition
  for (const [key, spec] of Object.entries(ROWS)) {
    const row = baseline.rows?.[key];
    if (!row) { violations.push(`self-check: row '${key}' missing from baseline`); continue; }
    if (!row.disposition) violations.push(`self-check: row '${key}' has no disposition`);
    else if (row.disposition !== spec.disposition) {
      violations.push(`self-check: row '${key}' disposition '${row.disposition}' != expected '${spec.disposition}'`);
    }
    if (row.letter !== spec.letter) {
      violations.push(`self-check: row '${key}' letter '${row.letter}' != expected '${spec.letter}'`);
    }
  }
  for (const key of Object.keys(baseline.rows ?? {})) {
    if (!ROWS[key]) violations.push(`self-check: baseline row '${key}' unknown to ratchet.mjs`);
  }

  // 2. stale entries — fail-on-stale. A set row's entry is stale once it is
  // no longer in the current set; any other row's once its path is gone.
  for (const [key, row] of Object.entries(baseline.rows ?? {})) {
    if (!row.armed || !collectors[key] || typeof row.value !== 'object' || row.value === null) continue;
    for (const p of Object.keys(row.value)) {
      if (current[key]?.setNames) {
        if (current[key].map[p] === undefined) {
          violations.push(`self-check(stale): ${key} baseline entry '${p}' is no longer a ${current[key].unit} — run tighten`);
        }
        continue;
      }
      const abs = path.join(root, ...fileOf(p).split('/'));
      if (!fs.existsSync(abs)) {
        violations.push(`self-check(stale): ${key} baseline entry '${p}' no longer exists on disk — run tighten`);
      }
    }
  }

  // 2b. children_per_dir: NORTH-STAR's "≥30 mandatory split" (ported because
  // it is row (b)'s own machinery, not a separate row).
  const cpd = baseline.rows?.children_per_dir;
  if (cpd?.armed && current.children_per_dir) {
    const SPLIT_LINE = 30;
    const disp = cpd.oversized ?? {};
    for (const [dir, n] of Object.entries(current.children_per_dir.map)) {
      if (n < SPLIT_LINE) continue;
      const reason = dispositionText(disp[dir]);
      if (reason === undefined || !reason.trim()) {
        violations.push(
          `(b) children_per_dir: '${dir}' has ${n} direct children >= ${SPLIT_LINE} (NORTH-STAR: mandatory split) — split it, or record why not in the baseline's children_per_dir.oversized{}`,
        );
      }
    }
    for (const dir of Object.keys(disp)) {
      const n = current.children_per_dir.map[dir];
      if (n === undefined || n < SPLIT_LINE) {
        violations.push(
          `self-check(stale): children_per_dir.oversized entry '${dir}' is ${n === undefined ? 'gone' : `down to ${n}`} — drop it from oversized{}`,
        );
      }
    }
  }

  // 2c. prod_lines_per_file: a file over 1000 prod lines needs a written
  // disposition in the baseline's prod_lines_per_file.oversized{} — the same
  // `{path: reason}` shape as row (b)'s oversized{} (2b, above), reused
  // rather than reinvented. A banded ceiling in `value` only ever says "may
  // not grow past here"; it is never a signoff that the file is already over
  // 1000 lines. Weak-reason validation reuses `reasonIsWeak`, the same floor
  // `accept` holds every ceiling raise to (>=15 chars, not just the row name
  // or the path being raised) — one validator for what counts as a reason,
  // not a second one invented for this tier.
  const pl = baseline.rows?.prod_lines_per_file;
  for (const [key, over] of Object.entries(DISPOSITION_OVER)) {
    const row = baseline.rows?.[key];
    if (!row?.armed || !current[key]) continue;
    const letter = ROWS[key].letter;
    const floor = current[key].threshold;
    const disp = row.oversized ?? {};
    const dataTables = row.data_tables ?? {};
    for (const [p, n] of Object.entries(current[key].map)) {
      if (n <= over) continue;
      const reason = dispositionText(disp[p]);
      if (reason === undefined || reasonIsWeak(reason, key, p)) {
        violations.push(
          `(${letter}) ${key}: '${p}' has ${n} code lines > ${over} — split it, or record why not (and what would retire it) in the baseline's ${key}.oversized{}`,
        );
      }
    }
    for (const p of Object.keys(disp)) {
      const n = current[key].map[p];
      if (n === undefined) {
        const gone = !fs.existsSync(path.join(root, ...fileOf(p).split('/')));
        const why = p in dataTables ? 'listed in data_tables{}, which exempts it' : gone ? 'gone' : `now <= ${floor} code lines (below row (${letter})'s own floor)`;
        violations.push(`self-check(stale): ${key}.oversized entry '${p}' is ${why} — drop it from oversized{}`);
      } else if (n <= over) {
        violations.push(
          `self-check(stale): ${key}.oversized entry '${p}' is down to ${n} code lines (<= ${over}) — drop it from oversized{}`,
        );
      }
    }
  }

  // 2e. a disposition that waits on something names it. `{reason, waits_on}`
  // carries a repo-relative path; the wait is over once that path exists.
  // Prose that says it waits without a `waits_on` states a wait nothing checks.
  for (const [key, row] of Object.entries(baseline.rows ?? {})) {
    for (const [p, d] of Object.entries(row.oversized ?? {})) {
      const where = `${key}.oversized entry '${p}'`;
      const waitsOn = typeof d === 'object' && d !== null ? d.waits_on : undefined;
      if (waitsOn !== undefined) {
        if (typeof waitsOn !== 'string' || !waitsOn.trim()) {
          violations.push(`${where}: waits_on must be a repo-relative path`);
        } else if (fs.existsSync(path.join(root, ...waitsOn.split('/')))) {
          violations.push(`${where} waits on '${waitsOn}', which now exists — the wait is over; rewrite the disposition without waits_on`);
        }
      } else if (WAIT_PHRASE_RE.test(dispositionText(d) ?? '')) {
        violations.push(`${where} says it waits on something — state the wait as {"reason": "...", "waits_on": "<repo-relative path>"} so check can verify it, or rewrite it as a plain disposition`);
      }
    }
  }

  // 2d. data tables: a file listed in prod_lines_per_file.data_tables{} is
  // exempt from row (a)'s ceiling and the 1000-line disposition because its
  // length measures a vocabulary. The exemption holds only while the file is
  // still a table: few functions and almost no branches (see DATA_TABLE_*).
  for (const [p, reason] of Object.entries(pl?.data_tables ?? {})) {
    const abs = path.join(root, ...p.split('/'));
    if (!fs.existsSync(abs)) {
      violations.push(`self-check(stale): prod_lines_per_file.data_tables entry '${p}' no longer exists on disk — drop it from data_tables{}`);
      continue;
    }
    if (typeof reason !== 'string' || reasonIsWeak(reason, 'prod_lines_per_file', p)) {
      violations.push(`(a) data_tables: '${p}' needs a written reason saying what vocabulary its length measures`);
    }
    const m = analyzeFile(abs);
    const density = (m.branches * 100) / Math.max(m.codeLines, 1);
    if (m.fnDefs > DATA_TABLE_MAX_FNS) {
      violations.push(`(a) data_tables: '${p}' defines ${m.fnDefs} functions > ${DATA_TABLE_MAX_FNS}, so it is no longer only a table — move the logic out, or take it off data_tables{} and give it a ceiling`);
    }
    if (density > DATA_TABLE_MAX_BRANCHES_PER_100) {
      violations.push(`(a) data_tables: '${p}' has ${m.branches} branch points in ${m.codeLines} code lines (${density.toFixed(2)} per 100 > ${DATA_TABLE_MAX_BRANCHES_PER_100}), so it holds logic — move the logic out, or take it off data_tables{} and give it a ceiling`);
    }
  }

  // 3. row (a) stale-high: a ceiling far above the file's real current size
  // is unreviewed slack, not headroom. A gap under 100 is ordinary banding
  // (the ceiling rounds UP to the next hundred); 100 or more means the file
  // shrank since the ceiling was last set and `tighten` is overdue.
  for (const [key, band] of Object.entries(BANDS)) {
    const row = baseline.rows?.[key];
    if (!row?.armed || !current[key]) continue;
    for (const [p, ceiling] of Object.entries(row.value ?? {})) {
      if (typeof ceiling !== 'number') continue; // self-check 1/bad-baseline territory
      if (!fs.existsSync(path.join(root, ...fileOf(p).split('/')))) continue; // self-check 2 already flags this
      const lines = current[key].map[p] ?? (key === 'prod_lines_per_file' ? countProdLinesFor(path.join(root, ...p.split('/'))) : undefined);
      if (lines !== undefined && ceiling - lines >= band) {
        violations.push(
          `self-check(stale-high): ${key} '${p}' ceiling ${ceiling} is >=${band} above its actual ${lines} lines — run tighten`,
        );
      }
    }
  }

  // 4. ARCHITECTURE.md's generated Known-debt block must match what
  // prod_lines_per_file.oversized{} says right now (see `docs`, below).
  // Skipped when there is no ARCHITECTURE.md next to this script's repo root
  // — the test suite's throwaway trees carry no such file, and there is
  // nothing to check staleness against.
  const docPath = architectureDocPath();
  if (isFile(docPath)) {
    const rendered = renderArchitectureDoc(read(docPath), baseline, current);
    if (rendered === null) {
      violations.push(
        `self-check: ARCHITECTURE.md is missing the ${KNOWN_DEBT_START} / ${KNOWN_DEBT_END} markers — the Known-debt block can't be generated into it`,
      );
    } else if (rendered !== read(docPath)) {
      violations.push(
        "ARCHITECTURE.md's Known-debt block is stale — run `node scripts/ratchet.mjs docs` to regenerate it from the baseline",
      );
    }
  }
}

// ---------------------------------------------------------------------------
// check / tighten / accept
// ---------------------------------------------------------------------------

function checkRow(key, row, cur, violations) {
  if (cur.kind === 'scalar') {
    if (cur.problems?.length) {
      for (const p of cur.problems) violations.push(`(${row.letter}) ${key}: ${p}`);
      return 'parse problem';
    }
    if (typeof row.value !== 'number') {
      violations.push(`(${row.letter}) ${key}: baseline value is not a number`);
      return 'bad baseline';
    }
    if (cur.total > row.value) {
      violations.push(`(${row.letter}) ${key}: ${cur.total} > baseline ${row.value}`);
      const entries = Object.entries(cur.detail);
      for (const [where, n] of entries.slice(0, 20)) violations.push(`    ${where}: ${n}`);
      if (entries.length > 20) violations.push(`    ... and ${entries.length - 20} more locations`);
      return `${cur.total} > ${row.value}`;
    }
    return `${cur.total} <= ${row.value}`;
  }

  const base = row.value ?? {};
  let bad = 0;
  for (const [p, n] of Object.entries(cur.map)) {
    const b = base[p];
    let msg = null;
    if (b === undefined) {
      if (cur.setNames) {
        msg = `(${row.letter}) ${key}: NEW ${cur.unit} '${p}' — ${cur.remedy}, or run: ratchet.mjs accept ${key} "<reason>" --path ${p}`;
      } else if (cur.threshold === 0) {
        msg = `(${row.letter}) ${key}: NEW '${p}' has ${n} ${cur.unit}, not in baseline — run: ratchet.mjs accept ${key} "<reason>" --path ${p}`;
      } else if (cur.threshold !== undefined) {
        msg = `(${row.letter}) ${key}: NEW '${p}' crossed ${cur.threshold} (${n} ${cur.unit}, not in baseline) — split it, or run: ratchet.mjs accept ${key} "<reason>" --path ${p}`;
      } else if (cur.newBudget !== undefined && n > cur.newBudget) {
        msg = `(${row.letter}) ${key}: NEW dir '${p}' has ${n} ${cur.unit} > budget ${cur.newBudget} — run: ratchet.mjs accept ${key} "<reason>" --path ${p}`;
      }
    } else if (n > b) {
      msg = `(${row.letter}) ${key}: '${p}' grew to ${n} ${cur.unit} (baseline ${b}) — run: ratchet.mjs accept ${key} "<reason>" --path ${p}`;
    }
    if (msg === null) continue;
    violations.push(msg);
    bad++;
  }
  return `${Object.keys(base).length} entries baselined, ${bad} violation${bad === 1 ? '' : 's'}`;
}

function cmdCheck(root) {
  const baseline = loadBaseline();
  const violations = [];
  const current = collectCurrent(root, baseline);
  runSelfChecks(root, baseline, current, violations);

  console.log(`ratchet check — this tree @ ${root}`);
  for (const [key, spec] of Object.entries(ROWS)) {
    const row = baseline.rows?.[key];
    if (!row) continue; // already a self-check violation
    if (!row.armed) {
      console.log(`  --  (${spec.letter}) ${key.padEnd(24)} not armed: ${row.reason ?? '(no reason)'}`);
      continue;
    }
    const before = violations.length;
    const summary = (BUILD_MEASURED[key] ?? ((r, v) => checkRow(key, r, current[key], v)))(row, violations);
    const mark = violations.length > before ? 'RED' : 'OK ';
    console.log(`  ${mark} (${spec.letter}) ${key.padEnd(24)} ${summary}`);
  }

  if (violations.length) {
    console.log(`\nRED — ${violations.length} violation line${violations.length === 1 ? '' : 's'}:`);
    for (const v of violations) console.log(`  ${v}`);
    process.exit(1);
  }
  console.log('\nGREEN — all armed rows within baseline; self-checks passed.');
}

function cmdTighten(root, only = []) {
  const baseline = loadBaseline();
  const current = collectCurrent(root, baseline);
  const lowered = [];
  const refused = [];
  const wanted = only.length ? new Set(only.map((p) => normalizePathArg(root, p))) : null;

  // Checked before anything is touched, so a typo never half-applies.
  for (const p of wanted ?? []) {
    const baselined = Object.values(baseline.rows ?? {}).some(
      (r) => r.armed && typeof r.value === 'object' && r.value !== null && p in r.value,
    );
    if (!baselined) {
      console.error(`'${p}' is in no baseline row — nothing to tighten for it`);
      process.exit(1);
    }
  }

  for (const [key, row] of Object.entries(baseline.rows ?? {})) {
    if (!row.armed || !collectors[key]) continue;
    const cur = current[key];
    if (cur.kind === 'scalar') {
      if (wanted) continue; // a scalar row has no path to name
      if (cur.problems?.length) {
        refused.push(`${key}: ${cur.problems.join('; ')}`);
        continue;
      }
      if (cur.total < row.value) {
        lowered.push(`${key}: ${row.value} -> ${cur.total}`);
        row.value = cur.total;
      } else if (cur.total > row.value) {
        refused.push(`${key}: current ${cur.total} > baseline ${row.value} — tighten NEVER raises; fix the code or use 'accept ${key} <reason>'`);
      }
    } else if (key in BANDS) {
      // Banded rows store ceil(measure / band) * band, never the raw count
      // (ratchet-spec.md §1). An entry at/under the row's threshold drops out
      // of the row entirely — it's no longer this row's concern, not merely
      // "tight".
      const base = row.value ?? {};
      for (const [p, b] of Object.entries(base)) {
        if (wanted && !wanted.has(p)) continue;
        const n = cur.map[p];
        const abs = path.join(root, ...fileOf(p).split('/'));
        if (!fs.existsSync(abs)) {
          lowered.push(`${key}: dropped stale '${p}' (no longer on disk)`);
          delete base[p];
          continue;
        }
        if (n === undefined) {
          lowered.push(`${key}: dropped '${p}' (now <= ${cur.threshold}, at/under the floor, or listed in data_tables)`);
          delete base[p];
          continue;
        }
        const c = bandOf(key, n);
        if (c < b) {
          lowered.push(`${key}: '${p}' ${b} -> ${c}`);
          base[p] = c;
        } else if (n > b) {
          refused.push(`${key}: '${p}' current ${n} > baseline ${b} — tighten NEVER raises; fix the code or use 'accept ${key} <reason>'`);
        }
        // n <= b and c >= b: already tight to its band — nothing to do.
      }
      // A disposition is only owed above DISPOSITION_OVER: once the measure is
      // at or under that, the entry is stale, so it leaves with the ceiling it
      // justified.
      for (const p of Object.keys(row.oversized ?? {})) {
        if (wanted && !wanted.has(p)) continue;
        const n = cur.map[p];
        if (n === undefined || n <= DISPOSITION_OVER[key]) {
          lowered.push(`${key}: dropped disposition for '${p}' (${n === undefined ? `no longer over ${cur.threshold}` : `down to ${n}`})`);
          delete row.oversized[p];
        }
      }
    } else {
      const base = row.value ?? {};
      for (const [p, b] of Object.entries(base)) {
        if (wanted && !wanted.has(p)) continue;
        const n = cur.map[p];
        if (cur.setNames) {
          if (n === undefined) {
            lowered.push(`${key}: dropped '${p}' (no longer a ${cur.unit})`);
            delete base[p];
          }
          continue;
        }
        const abs = path.join(root, ...p.split('/'));
        if (!fs.existsSync(abs)) {
          lowered.push(`${key}: dropped stale '${p}' (no longer on disk)`);
          delete base[p];
        } else if (n === undefined) {
          if (cur.threshold !== undefined) {
            lowered.push(`${key}: dropped '${p}' (now <= ${cur.threshold})`);
            delete base[p];
          }
        } else if (n < b) {
          lowered.push(`${key}: '${p}' ${b} -> ${n}`);
          base[p] = n;
        } else if (n > b) {
          refused.push(`${key}: '${p}' current ${n} > baseline ${b} — tighten NEVER raises; fix the code or use 'accept ${key} <reason>'`);
        }
      }
    }
  }

  if (lowered.length) {
    saveBaseline(baseline);
    console.log(`tightened baseline (${lowered.length} change${lowered.length === 1 ? '' : 's'}):`);
    for (const l of lowered) console.log(`  ${l}`);
  } else {
    console.log('baseline already tight — no changes written.');
  }
  if (refused.length) {
    console.log('\nREFUSED to raise (shrink-only is enforced by this tool):');
    for (const r of refused) console.log(`  ${r}`);
    process.exit(1);
  }
}

/**
 * What accepting `p` would record for a per-path row: `{from, to}` if its
 * current count is over its baseline (or it is a new entry over the row's new
 * threshold/budget), else null.
 */
function raiseOf(cur, base, p) {
  const n = cur.map[p];
  const b = base[p];
  if (n === undefined) return null;
  if (b !== undefined) return n > b ? { from: b, to: n } : null;
  const overNew = cur.setNames || cur.threshold !== undefined || (cur.newBudget !== undefined && n > cur.newBudget);
  return overNew ? { from: null, to: n } : null;
}

/**
 * Print the trailer line(s) the committer must include, exactly:
 * `Ratchet-Accept: <row> <key> — <reason>` — one per raised key
 * (ratchet-spec.md §3). No baseline write happens here; the reason lives in
 * the commit message from now on, not in the JSON.
 */
function printTrailers(rowKey, keys, reason) {
  console.log('accepted — include this in the commit message:');
  for (const key of keys) console.log(`Ratchet-Accept: ${rowKey} ${key} — ${reason}`);
}

function cmdAccept(root, rowKey, reason, only = []) {
  if (!rowKey || !reason) {
    console.error('usage: ratchet.mjs accept <row-key> <reason> --path <file> [--path <file>]... [--root <path>]');
    process.exit(1);
  }
  const baseline = loadBaseline();
  refuseWeakReason(reason, rowKey);
  const row = baseline.rows?.[rowKey];
  if (!row) { console.error(`unknown row '${rowKey}'`); process.exit(1); }
  if (!row.armed) { console.error(`row '${rowKey}' is not armed — nothing to accept`); process.exit(1); }
  if (!collectors[rowKey]) { console.error(`row '${rowKey}' has no collector`); process.exit(1); }

  const cur = collectors[rowKey](root, baseline);

  if (cur.kind === 'scalar') {
    if (only.length) {
      console.error(`row '${rowKey}' is one number, not per-path — --path does not apply to it`);
      process.exit(1);
    }
    if (cur.total <= row.value) {
      console.error(`nothing to accept: current ${cur.total} <= baseline ${row.value}`);
      process.exit(1);
    }
    refuseMissingStructuralOffset(reason, rowKey);
    row.value = cur.total;
    saveBaseline(baseline);
    printTrailers(rowKey, [SCALAR_TRAILER_KEY], reason);
    return;
  }

  // Per-path rows (a, b, f) take --path as an argument, always — a pathless
  // accept that sweeps every violation in the row is removed: the reason it
  // prints would then cover growth it never looked at.
  if (!only.length) {
    console.error(`row '${rowKey}' takes one or more --path <file> — a pathless accept is not allowed`);
    process.exit(1);
  }

  const base = row.value ?? {};
  row.value = base;
  const named = only.map((p) => normalizePathArg(root, p));

  // Weak-reason check runs first, over every named path, before anything is
  // checked against the baseline — matches the reference's order: a bad
  // reason is worth reporting before a caller even learns whether the path
  // itself checks out.
  for (const p of named) {
    if (reasonIsWeak(reason, rowKey, p)) {
      console.error(`reason too weak for '${p}': it can't just restate the path being raised — say what changed and why.`);
      process.exit(1);
    }
  }
  // Validated before anything is raised: one named path that is not over its
  // baseline fails the whole call, so a typo cannot quietly accept the rest.
  for (const p of named) {
    if (!raiseOf(cur, base, p)) {
      const n = cur.map[p];
      console.error(
        `'${p}' is not over its '${rowKey}' baseline (current ${n ?? 'absent'}, baseline ${base[p] ?? 'none'}) — nothing to accept for it`,
      );
      process.exit(1);
    }
  }
  refuseMissingStructuralOffset(reason, rowKey);
  for (const p of named) {
    const n = cur.map[p];
    base[p] = rowKey in BANDS ? bandOf(rowKey, n) : n;
  }

  saveBaseline(baseline);
  printTrailers(rowKey, named, reason);
}

// ---------------------------------------------------------------------------
// slices — row (h). Needs a clippy build, so `check` never runs it.
// ---------------------------------------------------------------------------

const SLICE_ROW = 'string_slices_per_crate';
const SLICE_CRATES = ['moss-build', 'moss-cli'];
const SLICE_LINT = 'clippy::string_slice';
// `-A clippy::all` silences every other lint; the restriction lint is outside
// that group, so `-W` still enables it. `--cap-lints warn` keeps moss-core's
// own `deny` of the lint from failing the build before moss-build is checked.
const SLICE_CLIPPY = ['clippy', '-p', 'moss-build', '-p', 'moss-cli', '--lib', '--bins', '--message-format=json', '--', '-A', 'clippy::all', '-W', SLICE_LINT, '--cap-lints', 'warn'];

function checkSliceShape(row, violations) {
  const v = row.value;
  const bad = SLICE_CRATES.filter((c) => !Number.isInteger(v?.[c]) || v[c] < 0);
  for (const c of bad) violations.push(`(h) ${SLICE_ROW}: '${c}' must be a non-negative integer in the baseline`);
  return bad.length ? `${bad.length} bad entr${bad.length === 1 ? 'y' : 'ies'}` : 'measured by `ratchet.mjs slices`';
}

/** `{crate: sorted ["file:line:col", ...]}` from clippy's JSON lines: only
 *  string_slice messages, one entry per distinct primary span (lib and bin
 *  builds can report the same one twice). The crate comes from the span's path. */
export function sliceSpans(jsonLines) {
  const seen = {};
  for (const line of jsonLines.split('\n')) {
    let msg;
    try { msg = JSON.parse(line); } catch { continue; }
    if (msg.reason !== 'compiler-message' || msg.message?.code?.code !== SLICE_LINT) continue;
    const span = msg.message.spans?.find((s) => s.is_primary);
    const crate = /(?:^|\/)crates\/([^/]+)\//.exec(span?.file_name ?? '')?.[1];
    if (!crate) continue;
    (seen[crate] ??= new Set()).add(`${span.file_name}:${span.line_start}:${span.column_start}`);
  }
  return Object.fromEntries(Object.entries(seen).map(([c, set]) => [c, [...set].sort()]));
}

function measureSlices(root, from) {
  if (from) return sliceSpans(read(path.resolve(from)));
  const r = spawnSync('cargo', SLICE_CLIPPY, { cwd: root, encoding: 'utf8', maxBuffer: 512 * 1024 * 1024 });
  if (r.error || r.status !== 0) {
    console.error(`RED ${SLICE_ROW}: \`cargo clippy\` failed in ${root}: ${r.error?.message ?? r.stderr.trim().split('\n').slice(-15).join('\n')}`);
    process.exit(1);
  }
  return sliceSpans(r.stdout);
}

function cmdSlices(root, { from, tighten, accept }) {
  const { baseline, row } = measuredRow(SLICE_ROW, { tighten, accept });
  const spans = measureSlices(root, from);
  const base = row.value ?? {};
  const over = [];
  const lowered = [];
  for (const c of SLICE_CRATES) {
    const n = spans[c]?.length ?? 0;
    const b = base[c];
    if (b === undefined || n > b) over.push(c);
    else if (n < b) lowered.push(c);
    const first = (spans[c] ?? []).slice(0, 5).join(', ');
    console.log(`  ${n > (b ?? 0) ? 'RED' : 'OK '} ${c.padEnd(12)} ${n} string slices (baseline ${b ?? 'none'})${n > (b ?? 0) ? `; first: ${first}` : ''}`);
  }

  if (accept !== undefined) {
    if (!over.length) {
      console.error('nothing to accept: no crate is over its baseline');
      process.exit(1);
    }
    for (const c of over) base[c] = spans[c]?.length ?? 0;
    row.value = base;
    saveBaseline(baseline);
    printTrailers(SLICE_ROW, over, accept);
    return;
  }
  if (tighten) {
    for (const c of lowered) base[c] = spans[c]?.length ?? 0;
    if (lowered.length) saveBaseline(baseline);
    console.log(lowered.length ? `tightened: ${lowered.join(', ')}` : 'baseline already tight — no changes written.');
    if (over.length) {
      console.log(`REFUSED to raise ${over.join(', ')} — tighten NEVER raises; fix the code or use 'slices --accept "<reason>"'`);
      process.exit(1);
    }
    return;
  }
  if (over.length) {
    console.log(`\nRED ${SLICE_ROW}: ${over.join(', ')} over baseline — a byte-index slice panics off a character boundary; use \`.get(..)\`, \`char_indices\` or \`split_at_checked\`.`);
    process.exit(1);
  }
  console.log('\nGREEN — string slices within baseline.');
}

// ---------------------------------------------------------------------------
// size — row (k). Needs a built artifact, so `check` never runs it.
// ---------------------------------------------------------------------------

const SIZE_ROW = 'artifact_bytes';
// Two builds of one commit differ by a toolchain's worth of bytes (0.22%
// between two stable releases); a real change moves the size by more.
const SIZE_NOISE = 0.005;

function checkSizeShape(row, violations) {
  const bad = Object.entries(row.value ?? {}).filter(([, n]) => !Number.isInteger(n) || n <= 0);
  for (const [name] of bad) violations.push(`(k) ${SIZE_ROW}: '${name}' must be a positive integer in the baseline`);
  return bad.length ? `${bad.length} bad entr${bad.length === 1 ? 'y' : 'ies'}` : 'measured by `ratchet.mjs size`';
}

function cmdSize(artifact, file, { tighten, accept }) {
  if (!artifact || !file) {
    console.error('usage: ratchet.mjs size <artifact> <file> [--tighten] [--accept "<reason>"] [--baseline <file>]');
    process.exit(1);
  }
  const { baseline, row } = measuredRow(SIZE_ROW, { tighten, accept });
  let bytes;
  try { bytes = fs.statSync(file).size; } catch (e) {
    console.error(`RED ${SIZE_ROW}: cannot read ${file}: ${e.message}`);
    process.exit(1);
  }
  const base = row.value?.[artifact];
  const over = base === undefined || bytes > base * (1 + SIZE_NOISE);
  const under = !over && bytes < base * (1 - SIZE_NOISE);
  const rerun = (flag) => sizeRerun(artifact, file, flag);
  const set = () => { row.value = { ...row.value, [artifact]: bytes }; saveBaseline(baseline); };
  console.log(`  ${over || under ? 'RED' : 'OK '} ${artifact} ${bytes} bytes (row ${base ?? 'none'})`);

  if (accept !== undefined) {
    if (!over) { console.error(`nothing to accept: ${artifact} is not over its row`); process.exit(1); }
    set();
    printTrailers(SIZE_ROW, [artifact], accept);
  } else if (tighten) {
    if (over) {
      console.log(`REFUSED to raise ${artifact} — tighten NEVER raises; make it smaller or use \`${rerun('--accept "<reason>"')}\``);
      process.exit(1);
    }
    if (bytes < base) set();
    console.log(bytes < base ? `tightened: ${artifact}` : 'row already tight — no changes written.');
  } else if (over) {
    console.log(`\nRED ${SIZE_ROW}: ${artifact} ${base === undefined ? 'has no row' : 'grew past its row'}. Make it smaller, or state why the bytes are worth every download by running \`${rerun('--accept "<reason>"')}\` on this same file (a CI run's artifact, never a build of another machine).`);
    process.exit(1);
  } else if (under) {
    console.log(`\nRED ${SIZE_ROW}: ${artifact} shrank; keep the gain by lowering its row in this change: \`${rerun('--tighten')}\``);
    process.exit(1);
  }
}

/** The command that repeats this measurement with `flag`. In CI it first
 *  downloads the run's artifact, which the workflow uploads under the row's
 *  name, so the line works as printed on the file that was measured. */
function sizeRerun(artifact, file, flag) {
  const script = baselineOverride ? path.relative(process.cwd(), fileURLToPath(import.meta.url)) : 'scripts/ratchet.mjs';
  const baseline = baselineOverride ? ` --baseline ${path.relative(process.cwd(), baselineOverride)}` : '';
  const run = process.env.GITHUB_RUN_ID;
  const measure = `node ${script} size ${artifact} ${run ? path.basename(file) : file}${baseline} ${flag}`;
  return run ? `rm -f ${artifact} && gh run download ${run} -n ${artifact} && ${measure}` : measure;
}

/** Rows `check` cannot measure, each with the shape check it runs instead. */
const BUILD_MEASURED = { [SLICE_ROW]: checkSliceShape, [SIZE_ROW]: checkSizeShape };

/** The armed row a measuring verb works on, after refusing flags that cannot
 *  be honoured. Exits on any refusal. */
function measuredRow(rowKey, { tighten, accept }) {
  if (tighten && accept !== undefined) {
    console.error('--tighten and --accept are opposites; pass one');
    process.exit(1);
  }
  const baseline = loadBaseline();
  const row = baseline.rows?.[rowKey];
  if (!row?.armed) {
    console.error(`row '${rowKey}' is missing or not armed in the baseline`);
    process.exit(1);
  }
  if (accept !== undefined) refuseWeakReason(accept, rowKey);
  return { baseline, row };
}

// ---------------------------------------------------------------------------
// verify-accepts — the commit-msg hook's body (ratchet-spec.md §3). The pure
// core below (SCALAR_TRAILER_KEY through verifyAccepts, plus isMidMerge and
// baselineFileNames) is copied verbatim from the private repo's own copy of
// this script, so the two repos' agents meet one tool regardless of which
// repo they're in (2026-09-21 joint review). Only the git/rel/path/SCRIPT_DIR
// primitives it calls are this repo's own.
// ---------------------------------------------------------------------------

function git(root, args) {
  const r = spawnSync('git', args, { cwd: root, encoding: 'utf8' });
  if (r.status !== 0 || r.error) return null;
  return r.stdout;
}

/** The commit-message trailer's placeholder key for a scalar row, whose
 *  baseline is a single number rather than a path-keyed map — there is no
 *  finer-grained "key" to name, so the row's own name stands in for it. Used
 *  identically by `cmdAccept` (prints it) and `diffRaisedEntries`/verify-
 *  accepts (expects it), via this one shared constant. */
const SCALAR_TRAILER_KEY = '(total)';

// Reasons agents reach for under pressure that say nothing at all. Short and
// closed on purpose (2026-09-21 joint review) — this is a floor, not a
// score: a human reviewer reads the actual sentence, and this only blocks
// the handful of reasons that give them literally nothing to read.
const WEAK_REASON_WORDS = new Set(['wip', 'accept', 'fix', 'todo', 'n/a']);
const WEAK_REASON_MIN_LENGTH = 15;

function refuseWeakReason(reason, rowKey) {
  if (!reasonIsWeak(reason, rowKey)) return;
  console.error(
    `reason too weak: needs >= ${WEAK_REASON_MIN_LENGTH} characters, and can't be just the row name ` +
    `or one of ${[...WEAK_REASON_WORDS].join(', ')} — say what changed and why.`,
  );
  process.exit(1);
}

/** A reason too weak to justify a raise: under WEAK_REASON_MIN_LENGTH
 *  characters, or exactly the row name / the key being raised (ignoring case
 *  and surrounding whitespace — restating what already grew is not a
 *  reason), or one of WEAK_REASON_WORDS. `key` is optional (a scalar row's
 *  check via `cmdAccept` runs before any per-path key is known). */
export function reasonIsWeak(reason, rowKey, key) {
  const r = (reason ?? '').trim().toLowerCase();
  if (r.length < WEAK_REASON_MIN_LENGTH) return true;
  if (r === String(rowKey).toLowerCase()) return true;
  if (key !== undefined && r === String(key).toLowerCase()) return true;
  if (WEAK_REASON_WORDS.has(r)) return true;
  return false;
}

const STRUCTURAL_OFFSET_ROWS = new Set([
  'prod_lines_per_file',
  'direct_deps_per_crate',
  'children_per_dir',
  'seam_surface',
]);
const STRUCTURAL_OFFSET_RE = /\[(?:offset:\s*\S[^\]]*|consolidation:\s*M-\d+)\]/;

export function hasStructuralOffset(reason) {
  return STRUCTURAL_OFFSET_RE.test(reason ?? '');
}

function refuseMissingStructuralOffset(reason, rowKey) {
  if (!STRUCTURAL_OFFSET_ROWS.has(rowKey) || hasStructuralOffset(reason)) return;
  console.error(
    `structural row '${rowKey}' requires an explicit offset marker in its reason: [offset: ...] or [consolidation: M-nnn]`,
  );
  process.exit(1);
}

function normalizePathArg(root, p) {
  const abs = path.isAbsolute(p) ? p : path.resolve(root, p);
  return rel(root, abs);
}

/** A row's baseline `value` as a flat {key: number} map — already that shape
 *  for a map row; a scalar row's single number is wrapped under
 *  SCALAR_TRAILER_KEY so both shapes can be diffed by the same code. */
function normalizeRowValue(value) {
  if (typeof value === 'number') return { [SCALAR_TRAILER_KEY]: value };
  if (value && typeof value === 'object') return value;
  return {};
}

/** Every {row, key, from, to} whose STAGED value is greater than HEAD's, or
 *  that is new in a shrink-only row (from: null) — i.e. every raise the
 *  commit-msg hook must see a trailer for. A decrease or a removed key is
 *  never in this list: "lowered or removed values need no trailer" (spec). */
export function diffRaisedEntries(headJson, stagedJson) {
  const raised = [];
  for (const [rowKey, sRow] of Object.entries(stagedJson.rows ?? {})) {
    const hRow = headJson.rows?.[rowKey];
    const rowIsNew = hRow === undefined;
    const isScalarRow = typeof sRow?.value === 'number';
    const sEntries = normalizeRowValue(sRow?.value);
    const hEntries = normalizeRowValue(hRow?.value);
    for (const [key, n] of Object.entries(sEntries)) {
      if (typeof n !== 'number') continue;
      const h = hEntries[key];
      const isRaise = typeof h !== 'number' || n > h;
      if (!isRaise) continue;
      // A brand-new SCALAR row (the row didn't exist in HEAD at all) that
      // starts at exactly 0 is not a raise — there is nothing yet to
      // justify, since 0 is a tripwire's natural starting line. A new row
      // starting above 0 (grandfathering existing debt) still is, and so is
      // a new KEY inside an already-existing shrink-only map row (rowIsNew
      // is false there — only the entry is new, not the row).
      if (rowIsNew && isScalarRow && n === 0) continue;
      raised.push({ row: rowKey, key, from: typeof h === 'number' ? h : null, to: n });
    }
  }
  return raised;
}

// `— ` is a real em dash (U+2014), matching the trailer format printed by
// cmdAccept and documented in the file header — not a hyphen or `--`.
const TRAILER_LINE_RE = /^Ratchet-Accept:\s*(.+)$/;

/** Every `Ratchet-Accept: <row> <key> — <reason>` line in a commit message,
 *  as `{row, key, reason}` (reason may be ''  — an empty reason is a real,
 *  rejectable finding, not a parse failure). Lines that don't match the
 *  trailer shape at all are silently not trailers. */
export function parseTrailers(message) {
  const out = [];
  for (const rawLine of message.split('\n')) {
    const m = TRAILER_LINE_RE.exec(rawLine.trim());
    if (!m) continue;
    const rest = m[1];
    const dash = rest.indexOf('—');
    if (dash === -1) continue;
    const head = rest.slice(0, dash).trim();
    const reason = rest.slice(dash + 1).trim();
    const sp = head.indexOf(' ');
    if (sp === -1) continue; // needs both <row> and <key>
    out.push({ row: head.slice(0, sp), key: head.slice(sp + 1).trim(), reason });
  }
  return out;
}

/** `problems`: human-readable strings, one per raised key with no covering
 *  trailer — empty means the commit message covers every raise. */
export function verifyAccepts(headJson, stagedJson, commitMessage) {
  const raised = diffRaisedEntries(headJson, stagedJson);
  if (raised.length === 0) return [];
  const trailers = parseTrailers(commitMessage);
  const problems = [];
  for (const r of raised) {
    const withReason = trailers.filter((t) => t.row === r.row && t.key === r.key && !reasonIsWeak(t.reason, r.row, r.key));
    const hit = withReason.find((t) => !STRUCTURAL_OFFSET_ROWS.has(r.row) || hasStructuralOffset(t.reason));
    if (!hit) {
      const sameKey = trailers.find((t) => t.row === r.row && t.key === r.key);
      let why = '';
      if (withReason.length > 0) {
        why = ' (found one, but structural rows require an explicit offset marker: [offset: ...] or [consolidation: M-nnn])';
      } else if (sameKey) {
        why = ` (found one, but the reason is too weak — needs >= ${WEAK_REASON_MIN_LENGTH} characters and can't just restate the row/path)`;
      }
      problems.push(`(${r.row}) '${r.key}' rose${r.from === null ? ' (new entry)' : ` from ${r.from} to ${r.to}`} with no 'Ratchet-Accept: ${r.row} ${r.key} — <reason>' trailer${why}`);
    }
  }
  return problems;
}

/** True while `git merge` is in the middle of creating its automatic merge
 *  commit (MERGE_HEAD exists in the git dir for exactly that commit's
 *  duration) — a peer's raise was already justified on their own branch, and
 *  an ordinary merge's auto-generated "Merge branch …" message is never the
 *  place to re-justify it; commit-msg fires on that commit exactly as it
 *  does on any other, so without this the hook blocks every ordinary merge
 *  that brings in someone else's already-accepted raise. Resolved via
 *  `git rev-parse --git-dir` rather than a hardcoded `<root>/.git` — a
 *  worktree's git dir lives elsewhere (`.git/worktrees/<name>`), and a bare
 *  `.git` guess would silently never find MERGE_HEAD there at all. */
function isMidMerge(root) {
  const out = git(root, ['rev-parse', '--git-dir']);
  if (out === null) return false;
  const gitDir = out.trim();
  const gitDirAbs = path.isAbsolute(gitDir) ? gitDir : path.join(root, gitDir);
  return isFile(path.join(gitDirAbs, 'MERGE_HEAD'));
}

/** Every `scripts/ratchet-baseline.*.json` this script finds beside itself —
 *  shared by `verify-accepts` (staged vs HEAD) and `verify-accepts --range`
 *  (each commit vs its parent). This repo arms only one such baseline
 *  (ratchet-baseline.open.json), but the scan itself carries no repo name. */
function baselineFileNames() {
  try {
    return fs.readdirSync(SCRIPT_DIR).filter((f) => /^ratchet-baseline\..+\.json$/.test(f));
  } catch {
    return [];
  }
}

function cmdVerifyAccepts(root, commitMsgFile) {
  if (!commitMsgFile) {
    console.error('usage: ratchet.mjs verify-accepts <commit-msg-file> [--root <path>]');
    process.exit(1);
  }
  if (isMidMerge(root)) return; // an ordinary merge commit — see isMidMerge

  // Resolved against `root` (not the process's own cwd) so this also works
  // spawned with an explicit --root, the way the test suite calls it; the
  // real commit-msg hook runs with root === process.cwd() anyway, since it
  // never passes --root.
  const msgPath = path.isAbsolute(commitMsgFile) ? commitMsgFile : path.join(root, commitMsgFile);
  let message;
  try {
    message = fs.readFileSync(msgPath, 'utf8');
  } catch (e) {
    console.error(`verify-accepts: cannot read commit message file '${commitMsgFile}': ${e.message}`);
    process.exit(1);
  }

  const baselineFiles = baselineFileNames();
  const problems = [];
  for (const name of baselineFiles) {
    const abs = path.join(SCRIPT_DIR, name);
    const relPath = rel(root, abs);
    // "If the baseline file is not staged, the hook does nothing" — `git show
    // :<path>` returns null when the path isn't in the index at all (can't
    // happen for a tracked baseline) or when `root` isn't a usable git
    // checkout (e.g. a throwaway test tree with no .git) — either way,
    // nothing to compare.
    const staged = git(root, ['show', `:${relPath}`]);
    if (staged === null) continue;
    const headText = git(root, ['show', `HEAD:${relPath}`]);
    let stagedJson;
    try {
      stagedJson = JSON.parse(staged);
    } catch {
      continue; // `check` (via loadBaseline) is what guards baseline JSON integrity
    }
    let headJson = { rows: {} };
    if (headText !== null) {
      try { headJson = JSON.parse(headText); } catch { headJson = { rows: {} }; }
    }
    if (headText === staged) continue;
    for (const p of verifyAccepts(headJson, stagedJson, message)) problems.push(`${name}: ${p}`);
  }

  if (problems.length) {
    console.error('commit-msg: baseline raise(s) with no matching Ratchet-Accept trailer:');
    for (const p of problems) console.error(`  ${p}`);
    console.error('If this is a SQUASH landing a branch that already justified these raises, the squash rewrote the message and dropped them — copy every Ratchet-Accept: line from the branch\'s own commits into this one.');
    console.error('Otherwise: run `node scripts/ratchet.mjs accept <row> "<reason>" [--path <path>]...` and paste the printed trailer(s) into this commit message.');
    process.exit(1);
  }
}

/** Whether this parent had already adopted commit-time acceptance checking.
 *  Inspect tracked policy, not the current checkout's hook installation. A
 *  later removal cannot undo adoption: ancestors that changed the hook or
 *  tool still establish the requirement for subsequent commits. */
function acceptancePolicyAdopted(root, parentRef) {
  if (!parentRef) return false;
  const hookPath = '.githooks/commit-msg';
  const toolPath = rel(root, path.join(SCRIPT_DIR, 'ratchet.mjs'));
  const hasPolicy = (ref) => {
    const hook = git(root, ['show', `${ref}:${hookPath}`]);
    if (!hook || !/^\s*(?:exec\s+)?node\s+scripts\/ratchet\.mjs\s+verify-accepts\b/m.test(hook)) return false;
    const tool = git(root, ['show', `${ref}:${toolPath}`]);
    return tool !== null && tool.includes('function cmdVerifyAccepts(');
  };
  if (hasPolicy(parentRef)) return true;
  const history = git(root, ['rev-list', '--full-history', parentRef, '--', hookPath, toolPath]);
  return (history ?? '').trim().split('\n').filter(Boolean).some(hasPolicy);
}

/** Baseline snapshots changed by one non-merge commit, shared by the audit
 *  and historical record validation. Merge resolutions retain the same
 *  exemption as the live commit-msg hook. */
function commitBaselineChanges(root, commit, baselinePaths) {
  const parents = (git(root, ['rev-list', '--parents', '-1', commit]) ?? '').trim().split(/\s+/).slice(1);
  const parent = parents[0];
  const changes = [];
  if (parents.length > 1) return { parent, changes };
  const changed = new Set((git(root, ['diff-tree', '--no-commit-id', '--name-only', '-r', commit]) ?? '').trim().split('\n'));
  for (const file of baselinePaths.filter((p) => changed.has(p))) {
    const stagedText = git(root, ['show', `${commit}:${file}`]);
    if (stagedText === null) continue;
    try {
      const staged = JSON.parse(stagedText);
      const headText = parent ? git(root, ['show', `${parent}:${file}`]) : null;
      let head = { rows: {} };
      if (headText !== null) {
        try { head = JSON.parse(headText); } catch { /* No readable parent baseline. */ }
      }
      changes.push({ file, head, staged });
    } catch { /* `check` guards baseline JSON integrity. */ }
  }
  return { parent, changes };
}

/** Historical records reuse the ordinary row/key/reason parser, but malformed
 *  records are errors rather than silently ignored commit-message prose. */
function historicalAcceptanceTrailers(message) {
  const records = [];
  const problems = [];
  for (const line of message.split('\n').map((s) => s.trim())) {
    if (!/^Ratchet-Accept-History\b/.test(line)) continue;
    const match = /^Ratchet-Accept-History:\s*([0-9a-f]{40})\s+(.+)$/.exec(line);
    const trailer = match && parseTrailers(`Ratchet-Accept: ${match[2]}`)[0];
    if (!trailer || reasonIsWeak(trailer.reason, trailer.row, trailer.key)) {
      problems.push(`invalid Ratchet-Accept-History record: ${line}`);
    } else records.push({ original: match[1], ...trailer });
  }
  return { records, problems };
}

function historicalAcceptances(root, commits, messages, baselinePaths, problems) {
  const accepted = new Map();
  const seen = new Set();
  for (const recovery of commits) {
    const parsed = historicalAcceptanceTrailers(messages.get(recovery));
    for (const p of parsed.problems) problems.push(`${recovery.slice(0, 9)}: ${p}`);
    for (const record of parsed.records) {
      const { original, row, key, reason } = record;
      const identity = JSON.stringify([original, row, key]);
      const prefix = `${recovery.slice(0, 9)} Ratchet-Accept-History ${original} ${row} ${key}`;
      if (seen.has(identity)) {
        problems.push(`${prefix}: duplicate or conflicting record`);
        continue;
      }
      seen.add(identity);
      if (git(root, ['cat-file', '-t', original])?.trim() !== 'commit') {
        problems.push(`${prefix}: original is not a commit object`);
        continue;
      }
      if (original === recovery || git(root, ['merge-base', '--is-ancestor', original, recovery]) === null) {
        problems.push(`${prefix}: original is not an ancestor of the recovery commit`);
        continue;
      }
      const { changes } = commitBaselineChanges(root, original, baselinePaths);
      const raises = changes.flatMap(({ head, staged }) => diffRaisedEntries(head, staged));
      if (!raises.some((r) => r.row === row && r.key === key)) {
        problems.push(`${prefix}: named row/key is not a baseline raise in the original commit`);
        continue;
      }
      const trailers = accepted.get(original) ?? [];
      trailers.push(`Ratchet-Accept: ${row} ${key} — ${reason}`);
      accepted.set(original, trailers);
    }
  }
  return accepted;
}

// verify-accepts --range <A>..<B>: audit every baseline change made after
// commit-time checking was adopted. `check` is green precisely BECAUSE a
// baseline raise succeeded, so it cannot detect a missing trailer from a
// `--no-verify` commit or a checkout whose hooks were never installed.
// For each commit in the range that changed a baseline file, this runs the
// exact same `verifyAccepts` pure function against THAT commit's message and
// THAT commit's parent — so a historical audit and the live hook can never
// disagree about what counts as a raise. Ships as a command only; wiring it
// into a CI workflow is a per-repo decision this script doesn't make.
function cmdVerifyAcceptsRange(root, rangeArg) {
  if (!rangeArg || !rangeArg.includes('..')) {
    console.error('usage: ratchet.mjs verify-accepts --range <A>..<B>');
    process.exit(1);
  }
  auditCommits(root, `--range ${rangeArg}`, [rangeArg]);
}

// verify-accepts --pushed, the pre-push hook's form: audits each pushed commit no remote-tracking ref has yet.
function cmdVerifyAcceptsPushed(root, input) {
  const shas = input
    .split('\n')
    .map((l) => l.trim().split(/\s+/)[1])
    .filter((sha) => sha && !/^0+$/.test(sha));
  if (shas.length) auditCommits(root, '--pushed', [...shas, '--not', '--remotes']);
}

function auditCommits(root, label, revs) {
  const name = `verify-accepts ${label}`;
  const commitsOut = git(root, ['rev-list', '--reverse', ...revs]);
  if (commitsOut === null) {
    console.error(`${name}: could not resolve '${revs.join(' ')}'`);
    process.exit(1);
  }
  const commits = commitsOut.split('\n').map((l) => l.trim()).filter(Boolean);
  const baselineFiles = baselineFileNames();
  const relBaselinePaths = baselineFiles.map((name) => rel(root, path.join(SCRIPT_DIR, name)));

  const problems = [];
  const messages = new Map(commits.map((commit) => [commit, git(root, ['log', '-1', '--format=%B', commit]) ?? '']));
  const recovered = historicalAcceptances(root, commits, messages, relBaselinePaths, problems);
  for (const commit of commits) {
    const { parent, changes } = commitBaselineChanges(root, commit, relBaselinePaths);
    if (changes.length === 0 || !acceptancePolicyAdopted(root, parent)) continue;
    const message = [messages.get(commit), ...(recovered.get(commit) ?? [])].join('\n');
    for (const { file, head, staged } of changes) {
      for (const p of verifyAccepts(head, staged, message)) {
        problems.push(`${commit.slice(0, 9)} ${file}: ${p}`);
      }
    }
  }

  if (problems.length) {
    console.error(`${name}: acceptance audit failed:`);
    for (const p of problems) console.error(`  ${p}`);
    process.exit(1);
  }
  console.log(`${name}: OK — every baseline raise after policy adoption is covered by a trailer.`);
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

function main(argv) {
  const args = argv.slice(2);
  const positional = [];
  const only = [];
  let root = process.cwd();
  let range;
  let pushed = false;
  let checkOnly = false;
  let from;
  let tighten = false;
  let accept;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--root') root = path.resolve(args[++i]);
    else if (args[i] === '--path') {
      if (!args[i + 1]) {
        console.error('--path needs a file');
        process.exit(1);
      }
      only.push(args[++i]);
    } else if (args[i] === '--range') range = args[++i];
    else if (args[i] === '--pushed') pushed = true;
    else if (args[i] === '--check') checkOnly = true;
    else if (args[i] === '--from') from = args[++i];
    else if (args[i] === '--tighten') tighten = true;
    else if (args[i] === '--accept') accept = args[++i] ?? '';
    else if (args[i] === '--baseline') {
      if (!args[i + 1]) {
        console.error('--baseline needs a file');
        process.exit(1);
      }
      baselineOverride = path.resolve(args[++i]);
    }
    else positional.push(args[i]);
  }
  const cmd = positional[0];
  if (baselineOverride && cmd !== 'size') {
    console.error('--baseline is for `size` only: every other row is this repo\'s own');
    process.exit(1);
  }
  if (cmd === 'check') cmdCheck(root);
  else if (cmd === 'tighten') cmdTighten(root, only);
  else if (cmd === 'accept') cmdAccept(root, positional[1], positional.slice(2).join(' '), only);
  else if (cmd === 'verify-accepts') {
    if (range) cmdVerifyAcceptsRange(root, range);
    else if (pushed) cmdVerifyAcceptsPushed(root, fs.readFileSync(0, 'utf8'));
    else cmdVerifyAccepts(root, positional[1]);
  } else if (cmd === 'docs') cmdDocs(root, { check: checkOnly });
  else if (cmd === 'slices') cmdSlices(root, { from, tighten, accept });
  else if (cmd === 'size') cmdSize(positional[1], positional[2], { tighten, accept });
  else {
    console.error('usage: ratchet.mjs <check|tighten|accept|verify-accepts|docs|slices|size> [args] [--path <file>]... [--range <A>..<B>] [--check] [--root <path>]');
    process.exit(1);
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main(process.argv);
}
