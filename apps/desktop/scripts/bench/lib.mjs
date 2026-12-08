import fs from 'node:fs';
import path from 'node:path';

/**
 * lib.mjs — helpers for rebuild-bench.mjs: the app-log reader and the
 * pure parsing/generation behind the edit-cost columns.
 *
 * Split out of rebuild-bench.mjs so these can be unit tested without
 * importing the harness itself, whose top-level code launches the real app
 * as a side effect of being loaded.
 */

// ---------------------------------------------------------------- app log

/**
 * Read a byte range of the log as text.
 *
 * The offsets in a cursor come from `statSync().size`, which is
 * BYTES. `readFileSync(path, 'utf8').slice(a, b)` indexes UTF-16 code units,
 * and this log is full of CJK filenames — three bytes per character. Slicing a
 * byte offset into a decoded string lands far past the intended point, so the
 * first version of this harness read a window that held no build at all and
 * reported "0 build(s)" for edits the log clearly recorded. Slice the buffer,
 * decode after.
 */
function readSlice(logPath, start, end) {
  const fd = fs.openSync(logPath, 'r');
  try {
    const len = Math.max(0, (end ?? fs.fstatSync(fd).size) - start);
    const buf = Buffer.alloc(len);
    fs.readSync(fd, buf, 0, len, start);
    return buf.toString('utf8');
  } finally {
    fs.closeSync(fd);
  }
}

/**
 * The app's log files, oldest first. The log plugin rolls at 5 MB by renaming
 * the live file and reopening `moss.log`, so a path plus a byte offset points
 * into a different file after a roll; the rename keeps the inode, so
 * `{ ino, offset }` still names the same byte. Comparing paths instead would
 * read several rolls in one debug-level run as 0-build samples and 60-80 s
 * waits, because the path never changes.
 */
export function logFiles(dir) {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir)
    .filter((name) => /^moss.*\.log$/.test(name))
    .map((name) => {
      const full = path.join(dir, name);
      const st = fs.statSync(full);
      return { full, ino: st.ino, size: st.size, mtime: st.mtimeMs };
    })
    .sort((a, b) => a.mtime - b.mtime);
}

/** A cursor at the end of the log as it stands now. */
export function logCursor(dir) {
  const live = logFiles(dir).at(-1);
  if (!live) throw new Error(`no app log in ${dir}`);
  return { dir, ino: live.ino, offset: live.size };
}

/** The files a reader from `from` spans, each with the offset to start at. */
function filesSince(from) {
  const files = logFiles(from.dir);
  const i = files.findIndex((f) => f.ino === from.ino);
  if (i < 0) throw new Error(`the app log file this window started in is gone from ${from.dir}; the window cannot be read`);
  return files.slice(i).map((f, k) => ({ ...f, start: k === 0 ? from.offset : 0 }));
}

/** Bytes written since `from`, across any rolls. Cheap: stat only. */
export function bytesSince(from) {
  return filesSince(from).reduce((a, f) => a + Math.max(0, f.size - f.start), 0);
}

/** The log text between two cursors (`to` defaults to now), across any rolls. */
export function readSince(from, to) {
  let out = '';
  for (const f of filesSince(from)) {
    const stop = to && f.ino === to.ino;
    out += readSlice(f.full, f.start, stop ? to.offset : undefined);
    if (stop) break;
  }
  return out;
}

/**
 * Whether every build in `text` has had its seal promoted. Since the seal was
 * debounced (`build/seal_phase.rs`: 20 s idle, 120 s cap),
 * `hashes.json` is written when a build seals, not when its generation is
 * materialized and promoted; the promote comes later and lands in whatever
 * the bench is measuring by then. The settle signal is seal_phase's own
 * outcome line, after the window's last completed build. No build, nothing
 * to wait for.
 */
export function sealSettled(text) {
  const last = text.lastIndexOf('run_pipeline completed');
  if (last < 0) return true;
  return /promoted gen \S+ \(sealed as|was superseded before promotion|materialize failed/.test(text.slice(last));
}

/**
 * Wipe build output and caches, and nothing else: `.moss` also holds the
 * site's own configuration (`config.toml`, `theme/`, `agents/`), and deleting
 * it measures a different site — a cold run builds with
 * search disabled because `config.toml` went with the wipe. The three
 * directories are `MossPaths::build_dir` (and its former
 * name) and `store_dir`.
 */
export function wipeBuildState(vault) {
  for (const rel of ['build.nosync', 'build', 'cache']) {
    fs.rmSync(path.join(vault, '.moss', rel), { recursive: true, force: true });
  }
}

// ---------------------------------------------------------------- CPU time

/**
 * Parse the value `ps -o cputime=` prints for one PID into seconds.
 *
 * macOS/BSD ps formats this as `[[DD-]HH:]MM:SS[.ff]` — confirmed on this
 * machine: `0:00.01` for a fresh process, `0:01.03` after ~1s of real work.
 * The DD- prefix and HH: segment are documented ps behaviour for long-lived
 * processes; this harness's app runs for minutes, not days, but parses the
 * full form anyway rather than assuming the short one always applies.
 */
export function parseCputime(raw) {
  const str = String(raw).trim();
  let days = 0;
  let rest = str;
  const dayMatch = /^(\d+)-(.*)$/.exec(rest);
  if (dayMatch) {
    days = Number(dayMatch[1]);
    rest = dayMatch[2];
  }
  const parts = rest.split(':').map(Number);
  let h = 0;
  let m = 0;
  let sec = 0;
  if (parts.length === 3) [h, m, sec] = parts;
  else if (parts.length === 2) [m, sec] = parts;
  else if (parts.length === 1) [sec] = parts;
  if (parts.some((n) => Number.isNaN(n))) {
    throw new Error(`parseCputime: unrecognised cputime "${raw}"`);
  }
  return days * 86400 + h * 3600 + m * 60 + sec;
}

// ---------------------------------------------------------------- preview reload fallback

/**
 * Count `[NavigationManager] morph failed: ... → reload fallback` lines in a
 * log slice. The frontend's `warn()` (app/platform/log.ts) delegates
 * to @tauri-apps/plugin-log inside a running Tauri window, so this WARN lands
 * in the same app log file the rest of the harness already reads — no new
 * instrumentation, per the bench's own "it instruments nothing" rule.
 *
 * Deliberately narrower than every reload-fallback cause: `morph timed out →
 * reload fallback` (navigation-manager.ts) is a different message and is not
 * counted here, matching the exact pattern this column was specified against.
 */
export function countReloadFallbacks(text) {
  return (text.match(/morph failed:.*?→ reload fallback/g) || []).length;
}

/**
 * The watch cadence a launch ran at, read from its log. At Background cadence
 * (window hidden) rebuilds coalesce to one per 30 s, so an edit and its restore
 * merge into no build, so samples measure 0 builds. The
 * bench launches with MOSS_WATCH_CADENCE=live, which moss confirms with the
 * "pinned" line (`../../crates/moss-desktop/src/system/cadence.rs`); a binary that predates the
 * pin logs `Cadence → Background` instead.
 */
export function cadenceVerdict(text) {
  if (text.includes('Cadence pinned to Live')) return { label: 'live (pinned by MOSS_WATCH_CADENCE)', background: false };
  if (text.includes('Cadence → Background')) {
    return { label: 'BACKGROUND (window hidden, binary ignores MOSS_WATCH_CADENCE)', background: true };
  }
  return { label: 'live (binary has no cadence switch, or never left Live)', background: false };
}

// ---------------------------------------------------------------- equation fixture

/**
 * Generate a markdown page carrying `displayCount + inlineCount` equations
 * (default 100 + 100 = 200), for the equation-heavy-cold-build and
 * equation-only-edit scenarios.
 *
 * Syntax matches pulldown-cmark-math as used by moss-build (verified against
 * crates/moss-build/src/cli/doctor.rs's own tests): inline `$...$`, display
 * `$$\n...\n$$` with a blank line on each side. Every inline span sits on its
 * own line with CJK prose only *outside* the `$...$` pair — doctor.rs's own
 * `unspaced_cjk_prices_are_reported` test documents that pulldown's close
 * rule only needs a non-whitespace byte before `$`, so unrelated `$` text
 * near an open span would misparse; this generator never emits a second `$`
 * on the same line as an inline span.
 */
export function genEquationHeavyMarkdown({ displayCount = 100, inlineCount = 100, url = 'bench-equation-heavy' } = {}) {
  const lines = [
    '---',
    'title: "公式密集測試頁"',
    `url: "${url}"`,
    'description: "rebuild-bench fixture page: ~200 display and inline equations"',
    'nav: false',
    '---',
    '',
    '這是 rebuild-bench 產生的固定頁面，用來測量含有大量公式的頁面成本，非真實編輯內容。',
    '',
  ];
  for (let i = 1; i <= inlineCount; i++) {
    lines.push(`第 ${i} 條行內公式：$E_{${i}} = m_{${i}} c^{2}$ 說明文字。`);
    lines.push('');
  }
  for (let i = 1; i <= displayCount; i++) {
    lines.push(`### 區塊公式 ${i}`);
    lines.push('');
    lines.push('$$');
    lines.push(`a_{${i}} + b_{${i}} = c_{${i}}^{2}`);
    lines.push('$$');
    lines.push('');
  }
  return lines.join('\n');
}

/**
 * Mutate exactly one display-math block's body (the first one found),
 * leaving every other character — including every other equation — byte
 * identical. Used for the equation-only-edit scenario: this is the one
 * mutator that must NOT touch prose, frontmatter, or any other formula.
 */
export function mutateEquationOnly(original) {
  const re = /\$\$\n([^$]*?)\n\$\$/;
  const m = re.exec(original);
  if (!m) throw new Error('mutateEquationOnly: no display math ($$ ... $$) block found');
  const body = m[1];
  const bumped = body.replace(/\d+/, (d) => String(Number(d) + 1));
  const mutatedBody = bumped !== body ? bumped : `${body} + 1`;
  return original.slice(0, m.index) + `$$\n${mutatedBody}\n$$` + original.slice(m.index + m[0].length);
}

// ---------------------------------------------------------------- frontmatter title

/**
 * Mutate only the `title:` value in the leading YAML frontmatter block,
 * leaving the body and every other frontmatter key untouched. Preserves the
 * original quoting style (quoted vs bare scalar).
 *
 * A page with no `title:` field is common and valid — moss falls back to the
 * filename (schema_fields.rs's own description of the field says so) — so a
 * missing field inserts one rather than refusing. This keeps the scenario
 * runnable against whichever file a vault's auto-discovered `leaf` case
 * happens to resolve to, without the harness crashing on real content that
 * simply never set a title.
 */
export function mutateFrontmatterTitle(original, suffix) {
  const block = /^---\n([\s\S]*?)\n---\n/.exec(original);
  if (!block) throw new Error('mutateFrontmatterTitle: no leading frontmatter block found');
  const fm = block[1];
  const titleLine = /^title:[ \t]*(.*)$/m;
  const newFm = titleLine.test(fm)
    ? fm.replace(titleLine, (_line, val) => {
        const quoted = /^"(.*)"$/.exec(val.trim());
        const base = quoted ? quoted[1] : val.trim();
        const newVal = `${base}${suffix}`;
        return `title: ${quoted ? `"${newVal}"` : newVal}`;
      })
    : `title: "bench${suffix}"\n${fm}`;
  return original.slice(0, block.index) + '---\n' + newFm + '\n---\n' + original.slice(block.index + block[0].length);
}

// ---------------------------------------------------------------- visual-editing instruments

/**
 * The visual-editing fixture: a cropped hero for the focus point, a picture
 * floated at a named width (`align-left 40%`) and a three-column grid, the
 * two sizes the pick cursor's resize handles target. Its pictures are copied
 * from `VISUAL_EDITING_FIXTURE_ASSETS` so the repository holds them once.
 */
export const VISUAL_EDITING_FIXTURE_MD = `---
title: Harbour Notes
---

:::hero {image=assets/cover1.jpg}
# Harbour Notes

A small fixture for visual editing.
:::

The first paragraph sits under the hero. It is long enough to wrap onto a second line at desktop width, so a reorder is visible.

![A pier at dusk|align-left 40%](assets/cover2.jpg)

The second paragraph runs beside the floated picture and carries on for a while so that the float has something to wrap around at desktop width.

## Rooms

:::grid 3
**North room**

Quiet, with the window on the water.
+++
**South room**

Bright in the morning.
+++
**Loft**

Under the roof.
:::

The closing paragraph.
`;
export const VISUAL_EDITING_FIXTURE_ASSETS = 'tests/fixtures/shortcodes-site/input/assets';

/** Write the fixture into an empty `dir` (its page is `index.md`). */
export function writeVisualEditingFixture(dir, appRoot) {
  fs.mkdirSync(path.join(dir, 'assets'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'index.md'), VISUAL_EDITING_FIXTURE_MD);
  for (const name of ['cover1.jpg', 'cover2.jpg']) {
    fs.copyFileSync(path.join(appRoot, VISUAL_EDITING_FIXTURE_ASSETS, name), path.join(dir, 'assets', name));
  }
  return path.join(dir, 'index.md');
}

/**
 * Split one focus-point release into the legs a person waits through. Every
 * time is epoch ms from the one machine clock, read in whichever process saw
 * the moment: the editor webview (`tUp`, `tTx`), the file system (`mtimeMs`),
 * the save command's call (`tSave`, also in the editor), the shell webview
 * (`tFileChanged`, `tMorph`, `raf1`, `tCleared`) and the app log
 * (`rebuildMs`, a duration).
 *
 * The rebuild's start is not logged at millisecond resolution, so it is
 * taken as the FileChanged arrival minus the rebuild's own duration; the
 * notify at the rebuild's end is a few ms, which this charges to `watcher`.
 */
export function focusPointLegs(s) {
  const rebuildStart = s.tFileChanged - s.rebuildMs;
  const confirmed = s.raf1 ?? s.tMorph;
  // A save flushed by the release itself starts inside the transaction: no debounce.
  const saveStart = Math.max(s.tSave, s.tTx);
  return {
    transaction: s.tTx - s.tUp,
    debounce: saveStart - s.tTx,
    write: s.mtimeMs - saveStart,
    watcher: rebuildStart - s.mtimeMs,
    rebuild: s.rebuildMs,
    morph: s.tMorph - s.tFileChanged,
    paint: s.raf1 == null ? null : s.raf1 - s.tMorph,
    total: confirmed - s.tUp,
    // The preview shows the value from before the drag between the
    // instrument clearing its live style and the morph landing.
    snapBack: s.tCleared == null ? null : s.tMorph - s.tCleared,
  };
}

/**
 * Pair each live restyle the editor sent with when the shell received it and
 * when the preview acknowledged it. `sends` and `arrivals` carry the same
 * position strings; `acks` are the shell's `moss-rpc-result` arrivals, and a
 * send's ack is the first one at or after its arrival. The editor skips a
 * move that rounds to the position it last sent, so a send with no arrival
 * is skipped, not paired with a later one.
 */
export function liveLegs(sends, arrivals, acks, frames = []) {
  const out = [];
  let a = 0;
  let k = 0;
  for (const send of sends) {
    const hit = arrivals.findIndex((x, i) => i >= a && x.pos === send.pos && x.t >= send.t);
    if (hit < 0) continue;
    a = hit + 1;
    const arrival = arrivals[hit].t;
    while (k < acks.length && acks[k].t < arrival) k++;
    if (k >= acks.length) break;
    const ack = acks[k].t;
    const frame = frames.find((f) => f >= ack) ?? null;
    out.push({ pos: send.pos, ipc: arrival - send.t, restyle: ack - arrival, frame: frame == null ? null : frame - ack, total: (frame ?? ack) - send.t });
    k++;
  }
  return out;
}
