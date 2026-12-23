#!/usr/bin/env node
// extract-inline-tests.mjs — move a trailing `#[cfg(test)] mod tests { … }` block out of
// a Rust source file into a sibling `<stem>_tests.rs`, matching the convention
// already in the tree (`../../crates/moss-desktop/src/vault/paths.rs` -> `paths_tests.rs`):
//
//     #[cfg(test)]
//     #[path = "<stem>_tests.rs"]
//     mod tests;
//
// `#[path]` keeps the module path identical (`…::tests::…`), so every test name
// is preserved — which is what makes `cargo test -- --list` an exact oracle for
// the move.
//
//   node scripts/extract-inline-tests.mjs --check <file.rs> [file.rs …]
//   node scripts/extract-inline-tests.mjs         <file.rs> [file.rs …]
//   # then: rustfmt --edition 2021 <the new *_tests.rs files>
//
// TWO PROPERTIES THIS TOOL EXISTS TO GUARANTEE:
//
//  1. Block bounds come from a real Rust lexer, not line matching. moss test
//     fixtures embed CSS and markdown in multi-line raw strings that contain
//     column-0 `{`/`}` (`build/page/template.rs`, `ast/shortcode_extract.rs`).
//     A line-based matcher truncates those blocks — silently.
//
//  2. The body is copied BYTE-VERBATIM and dedented by `rustfmt`, which is
//     Rust-aware. Dedenting by hand would strip leading spaces from the interior
//     of those same raw strings and quietly change what the tests assert, while
//     still compiling and (often) still passing.
//
// The ratchet's prod_lines_per_file and children_per_dir rows already exclude `*_tests.rs`, so extraction commits do not
// read as new god-files or new directory children.

import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';

// ---------------------------------------------------------------------------
// Minimal Rust lexer — enough to find brace balance outside strings, char
// literals and comments.
// ---------------------------------------------------------------------------

/** Index just past the literal/comment starting at `i`, or -1 if none starts there. */
export function skipNonCode(src, i) {
  const c = src[i];

  if (c === '/' && src[i + 1] === '/') {
    const nl = src.indexOf('\n', i);
    return nl === -1 ? src.length : nl;
  }

  // Rust block comments nest.
  if (c === '/' && src[i + 1] === '*') {
    let depth = 1;
    let j = i + 2;
    while (j < src.length && depth > 0) {
      if (src[j] === '/' && src[j + 1] === '*') {
        depth++;
        j += 2;
      } else if (src[j] === '*' && src[j + 1] === '/') {
        depth--;
        j += 2;
      } else {
        j++;
      }
    }
    return j;
  }

  // raw strings: r"…", r#"…"#, br##"…"##, cr"…"
  if (/[rbc]/.test(c)) {
    const m = /^(?:b|c|br|cr)?r(#*)"/.exec(src.slice(i, i + 12));
    if (m) {
      const terminator = `"${m[1]}`;
      const close = src.indexOf(terminator, i + m[0].length);
      return close === -1 ? src.length : close + terminator.length;
    }
  }

  // normal / byte / c strings
  if (c === '"' || ((c === 'b' || c === 'c') && src[i + 1] === '"')) {
    let j = c === '"' ? i + 1 : i + 2;
    while (j < src.length) {
      if (src[j] === '\\') {
        j += 2;
        continue;
      }
      if (src[j] === '"') return j + 1;
      j++;
    }
    return src.length;
  }

  // A char literal consumes its closing quote; a lifetime (`'a`) does not.
  if (c === "'") {
    const m = /^'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^\\'])'/.exec(src.slice(i, i + 12));
    return m ? i + m[0].length : i + 1;
  }

  return -1;
}

/** Index of the `}` matching the `{` at `openIdx`, or -1 if unbalanced. */
export function matchBrace(src, openIdx) {
  let depth = 0;
  for (let i = openIdx; i < src.length; i++) {
    const skipped = skipNonCode(src, i);
    if (skipped !== -1) {
      i = skipped - 1;
      continue;
    }
    if (src[i] === '{') depth++;
    else if (src[i] === '}' && --depth === 0) return i;
  }
  return -1;
}

/** Every depth-0 `mod <name> { … }` item, lexer-accurate. */
export function findTopLevelMods(src) {
  const out = [];
  let depth = 0;
  for (let i = 0; i < src.length; i++) {
    const skipped = skipNonCode(src, i);
    if (skipped !== -1) {
      i = skipped - 1;
      continue;
    }
    if (src[i] === '{') {
      if (depth === 0) {
        const from = Math.max(0, i - 200);
        const before = src.slice(from, i);
        const m = /(?:^|\n)[ \t]*((?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t\n]*)$/.exec(before);
        if (m) {
          out.push({
            declStart: from + m.index + (m[0].startsWith('\n') ? 1 : 0),
            decl: m[1].trim(),
            name: m[2],
            openIdx: i,
            closeIdx: matchBrace(src, i),
          });
        }
      }
      depth++;
    } else if (src[i] === '}') {
      depth--;
    }
  }
  return out;
}

/**
 * Locate the trailing `#[cfg(test)]`-gated module that closes `src`.
 * Returns null (with a `reason`) when the file has no such block.
 */
export function planExtraction(src) {
  const mods = findTopLevelMods(src);
  const lastNonWs = src.replace(/\s+$/, '').length - 1;
  const hit = mods.find((m) => m.closeIdx === lastNonWs);
  if (!hit) return { ok: false, reason: 'no top-level mod closes the file' };

  const headLines = src.slice(0, hit.declStart).split('\n');
  let a = headLines.length - 1;
  if (headLines[a] === '') a--;
  const attrs = [];
  while (a >= 0 && (/^\s*#!?\[/.test(headLines[a]) || /^\s*\/\//.test(headLines[a]))) {
    attrs.unshift(headLines[a]);
    a--;
  }
  if (!attrs.some((l) => /^\s*#\[cfg\(test\)\]\s*$/.test(l))) {
    return { ok: false, reason: `trailing mod '${hit.name}' is not #[cfg(test)]-gated` };
  }
  if (attrs.some((l) => /^\s*#\[path\s*=/.test(l))) {
    return { ok: false, reason: 'already extracted (#[path] present)' };
  }
  return {
    ok: true,
    modName: hit.name,
    decl: hit.decl,
    attrs,
    headEnd: a,
    headLines,
    body: src.slice(hit.openIdx + 1, hit.closeIdx),
    rest: src.slice(hit.closeIdx + 1),
  };
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

function main(argv) {
  const checkOnly = argv[0] === '--check';
  const files = checkOnly ? argv.slice(1) : argv;
  if (!files.length) {
    console.error('usage: extract-inline-tests.mjs [--check] <file.rs> [file.rs …]');
    return 2;
  }

  let done = 0;
  let skipped = 0;
  const written = [];

  for (const file of files) {
    const src = readFileSync(file, 'utf8');
    const plan = planExtraction(src);
    if (!plan.ok) {
      console.error(`SKIP ${file}: ${plan.reason}`);
      skipped++;
      continue;
    }

    const outName = `${basename(file).replace(/\.rs$/, '')}_tests.rs`;
    const outPath = join(dirname(file), outName);
    if (existsSync(outPath)) {
      console.error(`SKIP ${file}: ${outName} already exists`);
      skipped++;
      continue;
    }

    const lineCount = plan.body.split('\n').length;
    if (checkOnly) {
      console.log(`OK   ${file} -> ${outName} (${lineCount} lines, mod '${plan.modName}')`);
      continue;
    }

    writeFileSync(outPath, plan.body.replace(/^\n/, '').replace(/\s*$/, '\n'), 'utf8');

    const before = plan.headLines.slice(0, plan.headEnd + 1).join('\n');
    const decl = [...plan.attrs, `#[path = "${outName}"]`, `${plan.decl};`].join('\n');
    const after = plan.rest.replace(/^\s*/, '');
    writeFileSync(file, `${before}\n${decl}\n${after ? `\n${after}` : ''}`, 'utf8');

    console.log(`MOVE ${file} -> ${outName} (${lineCount} lines)`);
    written.push(outPath);
    done++;
  }

  if (!checkOnly) {
    console.log(`\n${done} extracted, ${skipped} skipped`);
    if (written.length) {
      console.log('\nNow run rustfmt on the new files (it does the dedent):');
      console.log(`  rustfmt --edition 2021 ${written.join(' ')}`);
    }
  }
  return skipped > 0 ? 1 : 0;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  process.exit(main(process.argv.slice(2)));
}
