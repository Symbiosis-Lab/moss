#!/usr/bin/env node
/**
 * rebuild-bench.mjs — measure edit-to-preview latency on a real vault.
 *
 * The number a person feels when they save a file is not any single phase in
 * the build; it is (builds triggered by that one save) x (cost of each). Both
 * halves have to be measured together, which is why this drives the real app
 * over a real vault instead of calling run_pipeline in a test.
 *
 * It instruments nothing: the app already emits every phase timing, the parse
 * cache verdict and the carried-page count. This reads them back.
 *
 * SAFETY: never point --vault at a live folder someone else edits (a shared
 * Drive folder under ".shortcut-targets-by-id/"). It writes to the pages it
 * measures. Use a replica — see scripts/bench/README.md.
 *
 * Usage:
 *   node scripts/bench/rebuild-bench.mjs --vault <path> [--cases leaf,home,...] [--label baseline]
 *   node scripts/bench/rebuild-bench.mjs --drive        # the on-Drive replica ($MOSS_BENCH_DRIVE_VAULT)
 *   node scripts/bench/rebuild-bench.mjs --local        # the off-Drive control ($MOSS_BENCH_LOCAL_VAULT)
 *   node scripts/bench/rebuild-bench.mjs --drive --repeat 5
 *   node scripts/bench/rebuild-bench.mjs --compare old.json new.json   # measure nothing
 *
 * ONE RUN OF ONE CASE IS A SAMPLE, NOT A MEASUREMENT. Every case is measured
 * `--repeat` times (default 3) and reported as a median with its full range,
 * because on a contended machine the same binary can differ from itself by 4x.
 * See the "Noise" section of README.md.
 */
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { runFocusPoint } from './instrument.mjs';
import {
  bytesSince,
  cadenceVerdict,
  countReloadFallbacks,
  genEquationHeavyMarkdown,
  logCursor,
  logFiles,
  mutateEquationOnly,
  mutateFrontmatterTitle,
  parseCputime,
  readSince,
  sealSettled,
  wipeBuildState,
  writeVisualEditingFixture,
} from './lib.mjs';

const HOME = os.homedir();
// The replicas live on the machine running the bench, so their paths come
// from the environment rather than from this file.
const DRIVE_VAULT = process.env.MOSS_BENCH_DRIVE_VAULT;
const LOCAL_VAULT = process.env.MOSS_BENCH_LOCAL_VAULT;
const SHARED_VAULT_MARKER = '.shortcut-targets-by-id';
const BUNDLE_ID = 'host.moss.publisher';
/** The equation-heavy fixture page, written into the vault root by ensureEquationFixture(). */
const EQUATION_FIXTURE_REL = 'bench-equation-heavy.md';
/** Where a seal materializes its generation; its files get their own column. */
const GENERATIONS_REL = '.moss/build.nosync/generations';
/** Scenario names handled by the cold-start path, never by discoverCases/namedEditScenarios. */
const COLD_SCENARIO_NAMES = ['equation-heavy-cold-build', 'image-changed-cold-start'];

// ---------------------------------------------------------------- args

function parseArgs(argv) {
  const out = { cases: null, label: 'run', settle: 6000, timeout: 90000, repeat: 3 };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--drive') out.vault = DRIVE_VAULT;
    else if (a === '--local') out.vault = LOCAL_VAULT;
    else if (a === '--vault') out.vault = argv[++i];
    else if (a === '--cases') out.cases = argv[++i].split(',').map((s) => s.trim());
    else if (a === '--label') out.label = argv[++i];
    else if (a === '--settle') out.settle = Number(argv[++i]);
    else if (a === '--list') out.list = true;
    else if (a === '--keep') out.keep = true;
    else if (a === '--repeat') out.repeat = Math.max(1, Number(argv[++i]));
    else if (a === '--compare') out.compare = [argv[++i], argv[++i]];
    else if (a === '--instrument') out.instrument = argv[++i];
  }
  return out;
}

// ---------------------------------------------------------------- vault + cases

/**
 * Page classes. Each is a different shape of invalidation, and the point of
 * running all of them is that "rebuild is fast" is only true if it is true for
 * the common case AND still correct for the global one.
 */
function discoverCases(vault) {
  const md = walk(vault).filter((p) => p.endsWith('.md'));
  const rel = (p) => path.relative(vault, p);
  const byRel = (needle) => md.find((p) => rel(p).includes(needle));

  const home = md.find((p) => path.basename(p) === `${path.basename(vault)}.md`)
    || (process.env.MOSS_BENCH_HOME && byRel(process.env.MOSS_BENCH_HOME));
  const leaf = (process.env.MOSS_BENCH_LEAF && byRel(process.env.MOSS_BENCH_LEAF)) || deepest(md, vault);
  const translated = md.find((p) => rel(p).startsWith('en/') && !rel(p).endsWith('footer.md'));
  const footer = md.find((p) => rel(p) === 'footer.md');
  const listing = md.find((p) => p !== home && path.basename(p) === `${path.basename(path.dirname(p))}.md`);
  const imageHeavy = mostImages(md);

  const cases = [];
  const add = (name, file, note) => { if (file) cases.push({ name, file, rel: rel(file), note }); };
  add('leaf', leaf, 'a deep article — the common case');
  add('home', home, 'the page being previewed');
  add('listing', listing, 'a folder home; children re-list');
  add('translated', translated, 'en/ page — translation_links');
  add('image-heavy', imageHeavy, 'most images on one page');
  add('footer', footer, 'GLOBAL — every page legitimately rebuilds');
  return cases;
}

/**
 * Edit-kind scenarios: same file, a different kind of save. `touch`,
 * `body-edit` and `frontmatter-title-edit` reuse the `leaf` case's file (a
 * real deep article — the common edit) discovered above; `equation-only-edit`
 * targets the generated equation-heavy fixture so the edit measures the
 * per-equation cost of a proportional rebuild, against a page that already
 * carries ~200 equations rather than a page with none.
 */
function namedEditScenarios(vault, leafCase, equationFile) {
  const cases = [];
  if (leafCase) {
    cases.push({ name: 'touch', file: leafCase.file, rel: leafCase.rel, editKind: 'touch', note: 'identical bytes rewritten — no content change' });
    cases.push({ name: 'body-edit', file: leafCase.file, rel: leafCase.rel, editKind: 'body', note: 'append a body comment — the common edit' });
    cases.push({ name: 'frontmatter-title-edit', file: leafCase.file, rel: leafCase.rel, editKind: 'frontmatter-title', note: 'change only the title: value' });
  }
  if (equationFile) {
    cases.push({
      name: 'equation-only-edit',
      file: equationFile,
      rel: path.relative(vault, equationFile),
      editKind: 'equation',
      note: 'change one display equation on a ~200-equation page',
    });
  }
  return cases;
}

/** Write the equation-heavy fixture page into the vault root, idempotently (skips the write if content is already exactly this). */
function ensureEquationFixture(vault) {
  const file = path.join(vault, EQUATION_FIXTURE_REL);
  const content = genEquationHeavyMarkdown();
  if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== content) fs.writeFileSync(file, content);
  return file;
}

/** The largest .jpg/.png under the vault (excluding dotdirs, via walk()) — a stand-in for "a real photo", for image-changed-cold-start. */
function pickImageFile(vault) {
  const files = walk(vault).filter((p) => /\.(jpe?g|png)$/i.test(p));
  if (!files.length) return null;
  return files.map((p) => ({ p, size: fs.statSync(p).size })).sort((a, b) => b.size - a.size)[0].p;
}

/**
 * Re-encode an image in place via macOS `sips` — a valid image, one pixel
 * narrower, genuinely different bytes. `--resampleWidth <same width>` was
 * tried first and rejected: verified by hash, sips treats a same-width
 * resample as a no-op and writes the file back byte-for-byte identical, so
 * that would silently measure a scenario where nothing had actually
 * changed. Resampling to width-1 forces sips to really re-run the encoder.
 */
function reencodeImageInPlace(file) {
  const out = execFileSync('sips', ['-g', 'pixelWidth', file], { encoding: 'utf8' });
  const line = out.split('\n').map((l) => l.trim()).find((l) => l.startsWith('pixelWidth:'));
  const width = line && Number(line.split(':')[1].trim());
  if (!width) throw new Error(`reencodeImageInPlace: could not read pixelWidth for ${file}`);
  execFileSync('sips', ['--resampleWidth', String(width - 1), file], { stdio: 'ignore' });
}

function walk(dir, acc = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.name === '.moss' || e.name === '.git' || e.name.startsWith('.')) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, acc);
    else acc.push(p);
  }
  return acc;
}

const deepest = (md, vault) =>
  md.slice().sort((a, b) => path.relative(vault, b).split('/').length - path.relative(vault, a).split('/').length)[0];

function mostImages(md) {
  let best = null, bestN = -1;
  for (const p of md) {
    const n = (fs.readFileSync(p, 'utf8').match(/!\[|\.(jpe?g|png|webp)/gi) || []).length;
    if (n > bestN) { bestN = n; best = p; }
  }
  return best;
}

// ---------------------------------------------------------------- app

/** The hash moss-claude.sh keys its state file and MOSS_LOG_SUFFIX by — `shasum | cut -c1-12` on appRoot, mirrored here so both sides agree. */
const cwdHash = (appRoot) => createHash('sha1').update(appRoot).digest('hex').slice(0, 12);

/**
 * Kill whatever process moss-claude.sh's own state file remembers for this
 * worktree, and wait for it to actually die, BEFORE calling launch(). Reads
 * ONLY that worktree's own state file (`/tmp/moss-claude-<this repo's own
 * hash>.json`) — never targets a PID from anywhere else.
 *
 * This closes a real hole: moss-claude.sh's "Reuse existing session if
 * alive" check verifies the remembered PID is alive and still owns the
 * remembered MCP port, but never checks that the remembered `folder`
 * matches the vault being launched now. If a PREVIOUS run's process from
 * this same worktree hash was still alive — e.g. mid-shutdown, since a bare
 * `process.kill()` doesn't wait — moss-claude.sh would silently hand back
 * that stale instance, still watching the OLD vault, and every log line
 * this script then reads would describe a vault nothing it wrote to is
 * actually running against.
 */
async function killStaleInstance(appRoot) {
  const stateFile = `/tmp/moss-claude-${cwdHash(appRoot)}.json`;
  if (!fs.existsSync(stateFile)) return;
  let prev;
  try { prev = JSON.parse(fs.readFileSync(stateFile, 'utf8')); } catch { return; }
  await Promise.all([killAndWait(prev.pid), killAndWait(prev.vite_pid)]);
  try { fs.unlinkSync(stateFile); } catch {}
}

/**
 * RELEASE, always. The numbers this harness prints are compared against what
 * a person feels when they save a file in the shipped app, and a debug
 * binary is 5-10x slower at exactly the work being measured (markdown parse,
 * image metadata, HTML render). moss-claude.sh
 * defaults to debug.
 *
 * Returns `logFrom`, a cursor at the point this launch's own log starts, and
 * `cadence`, read from the startup lines that carry the pin. Every reader of
 * "this run's log" starts at `logFrom`, never at the start of the file: the
 * app log is keyed only by worktree (see appLogDir), so sequential launches
 * in one worktree accumulate in the same file, and a reader from byte 0 mixes
 * in every previous run's builds, whichever vault they were against.
 */
async function launch(vault, appRoot) {
  const dir = appLogDir(appRoot);
  // A cursor needs a file to point into. The app appends to an existing
  // moss.log, so creating it first costs nothing.
  if (!logFiles(dir).length) {
    fs.mkdirSync(dir, { recursive: true });
    fs.closeSync(fs.openSync(path.join(dir, 'moss.log'), 'a'));
  }
  const logFrom = logCursor(dir);

  await killStaleInstance(appRoot);

  const state = execFileSync(path.join(appRoot, 'scripts/moss-claude.sh'), [vault], {
    cwd: appRoot,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
    timeout: 1800000,
    // MOSS_LOG_LEVEL=debug: a release build logs at Info, and the phase
    // timings this harness reports (`[build] total`, `[reduce] …`) are Debug.
    // Without this the table reads all-dashes on exactly the run that matters.
    // MOSS_WATCH_CADENCE=live: the window stays hidden, and at the Background
    // cadence that brings, an edit and its restore coalesce into no build.
    env: { ...process.env, MOSS_PROFILE: 'release', MOSS_LOG_LEVEL: 'debug', MOSS_WATCH_CADENCE: 'live' },
  }).trim();
  const parsed = JSON.parse(fs.readFileSync(state, 'utf8'));

  // killStaleInstance() above should make a stale reuse impossible;
  // verifying is what turns "should" into "is".
  const openedMarker = `Preview window opened for: ${vault}`;
  const tail = readSince(logFrom);
  if (!tail.includes(openedMarker)) {
    throw new Error(
      `launch(): no "${openedMarker}" line appeared in ${dir} after launching moss-claude.sh.\n` +
      'This looks like a reused stale instance pointing at a different vault, not a fresh session for this one.'
    );
  }

  return { ...parsed, logFrom, cadence: cadenceVerdict(tail).label };
}

/**
 * Stop rather than measure at Background cadence: every sample would read as
 * 0 builds. Call once the frontend has bound (after a warm-up), and again
 * after the samples, over this launch's own log.
 */
function assertLiveCadence(from) {
  const v = cadenceVerdict(readSince(from));
  if (v.background) {
    throw new Error(`the app ran at ${v.label}; rebuilds coalesce there, so the samples would be void. Build a binary with the MOSS_WATCH_CADENCE pin.`);
  }
}

/**
 * The base log directory, which is a different place on every platform.
 *
 * This mirrors `log_base_dir()` in `../../crates/moss-desktop/src/infra/log_maintenance.rs`;
 * the two have to agree or the harness silently reads a file that does not
 * exist and reports an all-dashes table on exactly the run that mattered.
 * Linux and Windows both go through the `dirs` crate's data-local directory.
 */
function appLogBaseDir() {
  if (process.platform === 'darwin') return path.join(HOME, 'Library/Logs', BUNDLE_ID);
  const localData = process.platform === 'win32'
    ? process.env.LOCALAPPDATA || path.join(HOME, 'AppData/Local')
    : process.env.XDG_DATA_HOME || path.join(HOME, '.local/share');
  return path.join(localData, BUNDLE_ID, 'logs');
}

/** The instance directory moss writes into, per MOSS_LOG_SUFFIX in moss-claude.sh. */
function appLogDir(appRoot) {
  return path.join(appLogBaseDir(), `wt-${path.basename(path.resolve(appRoot, '../..'))}-${cwdHash(appRoot)}`);
}

// ---------------------------------------------------------------- per-save cost columns

/**
 * Process CPU seconds consumed by the app PID AND every descendant process
 * it has spawned — walked from a single `ps -A` snapshot of the whole
 * system (cheap: one exec, not one per PID) rather than `ps -o cputime= -p
 * <pid>` alone, which only ever reported the app's own main-thread-adjacent
 * accounting and silently excluded exactly the work this bench cares most
 * about: ffmpeg/cwebp/image-conversion child processes the build pipeline
 * shells out to during the deferred phase.
 *
 * Does NOT include WebKit's own content-process CPU time: on macOS those
 * are separate XPC services (com.apple.WebKit.WebContent etc.), reparented
 * to launchd rather than to the app, so they never appear as descendants of
 * `pid` in the ppid tree this walks. Documented in the README rather than
 * worked around — an XPC-aware walk would need `launchctl`/`lsof` correlation
 * this bench doesn't otherwise need, and the preview webview's own rendering
 * cost is not what the edit-cost columns are trying to isolate.
 *
 * Returns null (not a throw) once the root PID is gone, so a cost that
 * could not be sampled is reported as missing rather than aborting the run.
 */
function cpuSecondsFor(pid) {
  try {
    const out = execFileSync('ps', ['-A', '-o', 'pid=,ppid=,cputime='], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
    const byPid = new Map();
    const childrenOf = new Map();
    for (const line of out.split('\n')) {
      const m = /^\s*(\d+)\s+(\d+)\s+(\S+)\s*$/.exec(line);
      if (!m) continue;
      const row = { pid: Number(m[1]), ppid: Number(m[2]), cputime: m[3] };
      byPid.set(row.pid, row);
      if (!childrenOf.has(row.ppid)) childrenOf.set(row.ppid, []);
      childrenOf.get(row.ppid).push(row.pid);
    }
    if (!byPid.has(pid)) return null;
    let total = 0;
    const stack = [pid];
    const seen = new Set();
    while (stack.length) {
      const cur = stack.pop();
      if (seen.has(cur)) continue;
      seen.add(cur);
      const row = byPid.get(cur);
      if (row) total += parseCputime(row.cputime);
      for (const child of childrenOf.get(cur) || []) stack.push(child);
    }
    return total;
  } catch {
    return null;
  }
}

/** A fresh, empty marker file whose mtime anchors "files written since" via `find -newer`. */
function newMarker() {
  const p = path.join(os.tmpdir(), `rebuild-bench-marker-${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2)}`);
  fs.writeFileSync(p, '');
  return p;
}

/**
 * Count files under `dir` (e.g. `<vault>/.moss`) written after `marker`'s
 * mtime. `maxBuffer` is raised well past Node's 1 MB default: a cold build
 * over many images writes tens of thousands of paths (every image variant,
 * every cache entry, every sealed output) and `find`'s stdout for that alone
 * clears 1 MB: the default buffer overflows, execFileSync throws ENOBUFS, and
 * the catch below would report `files: null`.
 */
function countFilesNewerThan(dir, marker) {
  if (!fs.existsSync(dir)) return 0;
  try {
    return execFileSync('find', [dir, '-type', 'f', '-newer', marker], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
      .split('\n').filter(Boolean).length;
  } catch {
    return null;
  }
}

/**
 * Signal a PID and wait for it to actually die (never trust a signal alone;
 * see shutdown()'s existing leaked-vite history). Escalates: SIGTERM first,
 * and only if the process outlives that full timeout, SIGKILL. Throws if it
 * outlives BOTH — a caller that assumed death (killStaleInstance, before
 * launching a fresh instance so moss-claude.sh's reuse check has nothing to
 * find; the harness's own end-of-run cleanup) needs to know a process
 * survived, not silently proceed as if it were gone.
 */
async function killAndWait(pid, timeoutMs = 15000) {
  if (!pid) return;
  const signalAndWaitForDeath = async (signal) => {
    try { process.kill(pid, signal); } catch { return true; } // already gone
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      await sleep(200);
      try { process.kill(pid, 0); } catch { return true; }
    }
    return false;
  };
  if (await signalAndWaitForDeath('SIGTERM')) return;
  if (await signalAndWaitForDeath('SIGKILL')) return;
  throw new Error(`killAndWait: PID ${pid} survived SIGTERM and SIGKILL after ${timeoutMs}ms each`);
}

/** Kill both halves of a launched instance (app + the Vite dev server it started) and wait for both. */
async function killInstance(state) {
  if (!state) return;
  await Promise.all([killAndWait(state.pid), killAndWait(state.vite_pid)]);
}

// ---------------------------------------------------------------- log parsing

const RE = {
  watcherTrigger: /Rebuild triggered by: \[(.*?)\] \((\d+) event/,
  sweepTrigger: /Sweep caught (\d+) drifted path\(s\).*?e\.g\. Some\("(.*?)"\)/,
  sticky: /drifted path\(s\) survived their rebuild unchanged/,
  parseHit: /parse cache: (\d+) of (\d+) pages replayed, (\d+) reparsed/,
  parseMiss: /parse cache not consulted: (.*)$/,
  render: /parallel render of (\d+) pages took ([\d.]+)(m?s|µs) \((\d+) carried\)/,
  fullCause: /\[incremental\].*full render: (.*)$/,
  markdown: /\[render\] markdown \((\d+) files\): wall=([\d.]+)(m?s|µs)/,
  markers: /expand_markers_in_documents: ([\d.]+)(m?s|µs)/,
  blocking: /generate_blocking_content: ([\d.]+)(m?s|µs)/,
  imageMeta: /image_meta\(parallel, (\d+) imgs\)=([\d.]+)(m?s|µs)/,
  buildTotal: /\[build\] total: ([\d.]+)(m?s|µs)/,
  finished: /watcher rebuild finished in (\d+) ms/,
  pipelineDone: /run_pipeline completed in ([\d.]+)(m?s|µs)/,
  skipDisabled: /full render: skip disabled/,
};

const toMs = (v, unit) => (unit === 'µs' ? Number(v) / 1000 : unit === 's' ? Number(v) * 1000 : Number(v));

/** Split a log slice into builds, one record per run_pipeline. */
function parseBuilds(text) {
  const builds = [];
  let cur = null;
  let pendingTrigger = null;
  for (const line of text.split('\n')) {
    if (line.includes('run_pipeline started')) {
      cur = { trigger: null, triggerDetail: null, parse: null, pages: null, carried: null, phases: {} };
      if (pendingTrigger) { Object.assign(cur, pendingTrigger); pendingTrigger = null; }
      builds.push(cur);
    }
    let m;
    if ((m = RE.watcherTrigger.exec(line))) {
      // The watcher logs its trigger BEFORE `run_pipeline started`, so this
      // has to be remembered and attached to the build the next start opens —
      // reading it inside the build's own span (as this once did) always found
      // `cur` still null and dropped it, printing every build as `by=?`.
      pendingTrigger = { trigger: 'watcher', triggerDetail: m[1], events: Number(m[2]) };
      continue;
    }
    if ((m = RE.sweepTrigger.exec(line))) {
      // The sweep line precedes run_pipeline started; attach to the build it opens.
      builds.push((cur = { trigger: 'sweep', triggerDetail: m[2], driftCount: Number(m[1]), parse: null, phases: {} }));
      continue;
    }
    if (!cur) continue;
    if ((m = RE.parseHit.exec(line))) cur.parse = { eligible: true, replayed: +m[1], total: +m[2], reparsed: +m[3] };
    else if ((m = RE.parseMiss.exec(line))) cur.parse = { eligible: false, reason: m[1].trim() };
    else if ((m = RE.render.exec(line))) { cur.pages = +m[1]; cur.carried = +m[4]; cur.phases.render_html = toMs(m[2], m[3]); }
    else if ((m = RE.markdown.exec(line))) cur.phases.render_markdown = toMs(m[2], m[3]);
    else if ((m = RE.markers.exec(line))) cur.phases.expand_markers = toMs(m[1], m[2]);
    else if ((m = RE.blocking.exec(line))) cur.phases.generate_blocking = toMs(m[1], m[2]);
    else if ((m = RE.imageMeta.exec(line))) cur.phases.image_meta = toMs(m[2], m[3]);
    else if ((m = RE.buildTotal.exec(line))) cur.phases.build_total = toMs(m[1], m[2]);
    else if ((m = RE.pipelineDone.exec(line))) cur.pipelineMs = toMs(m[1], m[2]);
    else if ((m = RE.finished.exec(line))) cur.endToEndMs = +m[1];
    else if ((m = RE.fullCause.exec(line))) cur.fullCause = m[1].trim();
    else if (RE.skipDisabled.test(line)) cur.skipDisabled = true;
    else if (RE.sticky.test(line)) cur.stickySuppressed = true;
  }
  // A sweep record with no pipeline is a suppressed dispatch, not a build.
  return builds.filter((b) => b.phases && Object.keys(b.phases).length > 0);
}

// ---------------------------------------------------------------- run

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** True while the log's last `run_pipeline started` has no matching completion. */
function buildInFlight(from) {
  const tail = readSince(from);
  const started = (tail.match(/run_pipeline started/g) || []).length;
  const done = (tail.match(/run_pipeline completed/g) || []).length;
  return started > done;
}

/**
 * Wait for the vault to go quiet — but never call a build's own think-time
 * "quiet".
 *
 * Log silence alone is not steady state: a single phase (image_meta over every
 * file, the deferred WebP pass) can run longer than any settle window without
 * emitting a line, and treating that as settled cuts the measurement window in
 * half and drops the build that was being timed. So an unterminated
 * `run_pipeline started` holds the door open regardless of the clock.
 */
async function quiesce(settleMs, timeoutMs, from) {
  let size = bytesSince(from);
  let lastChange = Date.now();
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    await sleep(500);
    const s = bytesSince(from);
    if (s !== size) { size = s; lastChange = Date.now(); }
    else if (Date.now() - lastChange >= settleMs && !buildInFlight(from)) break;
  }
  return logCursor(from.dir);
}

/**
 * Wait until the vault is at STEADY STATE, and refuse to measure if it never
 * gets there.
 *
 * Two things have to be true, and the first run of this harness had neither:
 *
 *  - A SEALED MANIFEST exists. `.moss/build.nosync/hashes.json` is written by the
 *    detached seal+persist task, which runs only after the deferred phase
 *    (image/video conversion, asset copying) drains. Until it lands, the
 *    sweep has no complete baseline and every measurement is of a vault
 *    mid-cold-start, not of an edit.
 *  - NOTHING REBUILDS ON ITS OWN. An idle vault that keeps rebuilding is the
 *    bug this harness exists to catch, and it also destroys every number
 *    after it: a background build steals cores from the one being timed and
 *    its log lines land in the slice. Measure the quiet first, then measure
 *    the edit.
 *
 * The first build also mints uids and writes them back, so its hashes
 * describe files that no longer exist — hence "two builds to steady state",
 * the same rule `tests/incremental_parse_cache_vault.rs` documents.
 */
async function warmUp(vault, opts, from) {
  const manifest = path.join(vault, '.moss/build.nosync/hashes.json');
  console.log('warm-up: waiting for the first build to settle ...');
  await quiesce(opts.settle, 600000, from);

  // Wait on PROGRESS, not on a clock. A cold vault's deferred phase is
  // genuinely slow — every image through WebP conversion and then a
  // fallback-raster pass, on a debug build — and a fixed budget would call
  // that a failure. What is NOT slow-but-fine is a vault that has stopped
  // making progress and still has no manifest: that is the rebuild loop,
  // where each sweep dispatch restarts the deferred phase before it drains.
  // So: fail only when the log has gone quiet AND no seal has landed.
  const stallMs = 180000;
  let lastSize = bytesSince(from);
  let lastProgress = Date.now();
  while (!fs.existsSync(manifest)) {
    await sleep(5000);
    const size = bytesSince(from);
    if (size !== lastSize) { lastSize = size; lastProgress = Date.now(); }
    const idle = Date.now() - lastProgress;
    process.stdout.write(
      `warm-up: no sealed manifest yet — deferred phase ${idle < 10000 ? 'working' : `quiet ${(idle / 1000) | 0}s`}   \r`
    );
    if (idle >= stallMs) {
      const recent = readSince(from).slice(-8000);
      const swept = (recent.match(/Sweep caught/g) || []).length;
      throw new Error(
        `no .moss/build.nosync/hashes.json, and the deferred phase has made no progress for ${stallMs / 1000}s.\n` +
        (swept
          ? `The log's tail holds ${swept} "Sweep caught" dispatch(es): this is the rebuild loop —\n` +
            'the sweep restarts the deferred phase before it can drain, so the seal never lands.'
          : 'The deferred phase is neither finishing nor logging. Check the app log.')
      );
    }
  }
  console.log(`\nwarm-up: sealed manifest present (${(fs.statSync(manifest).size / 1024).toFixed(0)} KB)`);
  // hashes.json lands at seal time; the debounced materialize and promote
  // come up to 120 s later, and must not land inside the first sample.
  await waitForSeal(from, 600000);
  console.log('warm-up: seal promoted');

  // Now prove the vault is genuinely idle. Anything that rebuilds here was
  // not provoked by an edit — with one documented exception this function's
  // own header comment already named, and which no caller actually hit
  // until equation-heavy-cold-build (added alongside the other edit-cost
  // columns) warmed up a vault that had NEVER been built before, rather than
  // reusing an already-built replica: a first-ever build mints uids for
  // pages that had none and writes them back, which is itself a file change
  // and fires exactly one more build with no watcher/sweep trigger line —
  // nothing asked for it, the pipeline's own write did. Absorb exactly one
  // such build (trigger is null, i.e. neither `RE.watcherTrigger` nor
  // `RE.sweepTrigger` matched a line before it) and recheck; a second one,
  // or anything with a real trigger, still fails — that is the rebuild loop
  // this gate exists to catch.
  const idleFor = 45000;
  console.log(`warm-up: checking the vault stays quiet for ${idleFor / 1000}s ...`);
  let absorbedUidMintBuild = false;
  for (;;) {
    const before = logCursor(from.dir);
    await sleep(idleFor);
    const spontaneous = parseBuilds(readSince(before));
    if (!spontaneous.length) break;
    const isSoleUidMintBuild = !absorbedUidMintBuild && spontaneous.length === 1 && spontaneous[0].trigger == null;
    if (!isSoleUidMintBuild) {
      const why = spontaneous.map((b) => `${b.trigger}${b.triggerDetail ? `("${b.triggerDetail}")` : ''}`).join(', ');
      throw new Error(
        `${spontaneous.length} unprovoked build(s) in ${idleFor / 1000}s of idle: ${why}\n` +
        'An idle vault must not rebuild. Measuring past this reports noise as latency.'
      );
    }
    absorbedUidMintBuild = true;
    console.log(`warm-up: absorbed 1 untriggered build (uid-mint settling on a first-ever build) — rechecking quiet for ${idleFor / 1000}s ...`);
  }
  console.log('warm-up: idle and quiet — measuring.\n');
  return { manifestBytes: fs.statSync(manifest).size, idleFor };
}

/**
 * How each scenario mutates the file. `body` (append a comment) is the
 * original, sole behaviour this harness had before edit-kind scenarios
 * existed and stays the default for the auto-discovered page-shape cases
 * (leaf/home/listing/translated/image-heavy/footer). `touch` writes the
 * SAME bytes back — no content change, just a save — to isolate whatever
 * cost a save triggers independent of what changed. `frontmatter-title` and
 * `equation` delegate to lib.mjs so the exact same mutation is what the unit
 * tests cover.
 */
const EDIT_KINDS = {
  body: (original, t0) => `${original}\n\n<!-- rebuild-bench ${t0} -->\n`,
  touch: (original) => original,
  'frontmatter-title': (original, t0) => mutateFrontmatterTitle(original, ` (bench ${t0})`),
  equation: (original) => mutateEquationOnly(original),
};

/**
 * Wait until every build since `from` has had its debounced seal promoted, so
 * each sample carries its own seal's CPU and files, as it did when sealing
 * was inline. Without this the 20 s debounce outlasts the 6 s quiet window
 * and a seal lands in whichever later sample happens to be running.
 */
async function waitForSeal(from, timeoutMs = 240000) {
  const deadline = Date.now() + timeoutMs;
  while (!sealSettled(readSince(from))) {
    if (Date.now() > deadline) {
      throw new Error(`no seal promoted within ${timeoutMs / 1000}s of the window's last build (seal_phase debounces 20 s, caps at 120 s)`);
    }
    await sleep(1000);
  }
}

/**
 * Like quiesce(), but never hands back a "settled" offset while a build is
 * still actually in flight. quiesce()'s own deadline-return exists for the
 * fast common case (nothing is happening, so return promptly); at a CASE
 * BOUNDARY that return is not trustworthy on its own, because the previous
 * case's cleanup (its own edit's rebuild, then its revert's rebuild, then
 * whatever settling build either of those triggers) can still be running
 * past a single timeout window — measured: a frontmatter-title-edit repeat
 * took 58s end to end, well past this function's default. Retrying instead
 * of accepting the first timeout is what turned a real case-boundary bleed
 * (equation-only-edit's 2nd sample carrying frontmatter-title-edit's own
 * FULL RENDER) into something this harness now waits out instead of races.
 */
async function quiesceOrThrow(settleMs, timeoutMs, from, attempts = 4) {
  let at = from;
  for (let i = 1; i <= attempts; i++) {
    at = await quiesce(settleMs, timeoutMs, at);
    // `from`, fixed across every attempt — not `at`, which is "now" the
    // moment quiesce() just returned and would trivially never be in
    // flight (there is no future content yet to disagree with it). The
    // question this asks is "since the true start of this window, is
    // there still an unfinished build anywhere in it", not "is one
    // starting this instant".
    if (!buildInFlight(from)) return at;
    console.log(`    ... previous activity still in flight after ${(timeoutMs / 1000).toFixed(0)}s (attempt ${i}/${attempts}), waiting again`);
  }
  throw new Error(`log never went quiet after ${attempts} x ${timeoutMs}ms — a previous build stayed in flight`);
}

/**
 * True only if every build in `builds` cites `expectedBasename` somewhere —
 * in its watcher/sweep trigger detail, or in a FULL RENDER's cause. A build
 * naming a different file is not this case's own edit; it is either bleed
 * from a neighbouring case's still-settling activity, or (for a cold
 * scenario) a stale reused instance still watching a different vault.
 * `trigger === null` with no matching fullCause counts as foreign too — the
 * one documented exception to that (a first-ever build's uid-mint settling)
 * is absorbed inside warmUp() before a case's window ever opens, not here.
 */
function foreignBuilds(builds, expectedBasename) {
  return builds.filter((b) => {
    const inTrigger = typeof b.triggerDetail === 'string' && b.triggerDetail.includes(expectedBasename);
    const inCause = typeof b.fullCause === 'string' && b.fullCause.includes(expectedBasename);
    return !inTrigger && !inCause;
  });
}

async function runCaseOnce(c, vault, pid, logDir, opts) {
  const editKind = c.editKind || 'body';
  const mutate = EDIT_KINDS[editKind];
  if (!mutate) throw new Error(`runCase: unknown editKind "${editKind}" for case "${c.name}"`);

  const original = fs.readFileSync(c.file, 'utf8');
  // Wait for the PREVIOUS case (or the previous repeat of this one) to be
  // fully, verifiably quiet before this case's own window opens — not just
  // "no log growth for 6s", which quiesce() alone would accept even with a
  // build still finishing its final phases just past that window's start.
  const before = await quiesceOrThrow(opts.settle, 60000, logCursor(logDir));

  const marker = newMarker();
  const cpuBefore = cpuSecondsFor(pid);
  const t0 = Date.now();
  fs.writeFileSync(c.file, mutate(original, t0));
  const after = await quiesceOrThrow(opts.settle, opts.timeout, before);
  const wallMs = Date.now() - t0 - opts.settle;
  await waitForSeal(before);
  const cpuAfter = cpuSecondsFor(pid);

  const slice = readSince(before, after);
  const builds = parseBuilds(slice);
  // The number a person feels: the app's own trigger-to-refresh measurement,
  // summed over every build this one edit caused. `wallMs` cannot stand in for
  // it — it runs until the log goes quiet, which includes the deferred phase
  // (image conversion, asset copy, search index) that no one is waiting on.
  const feltMs = builds.reduce((a, b) => a + (b.endToEndMs ?? b.pipelineMs ?? 0), 0);
  const reloadFallbacks = countReloadFallbacks(slice);
  const filesWritten = countFilesNewerThan(path.join(vault, '.moss'), marker);
  const sealFiles = countFilesNewerThan(path.join(vault, GENERATIONS_REL), marker);
  fs.unlinkSync(marker);
  const cpuSeconds = cpuBefore != null && cpuAfter != null ? Math.max(0, cpuAfter - cpuBefore) : null;

  // Reverting is an edit too: it triggers its own rebuild, and leaving it
  // running would land inside the NEXT case's window. quiesceOrThrow, not
  // quiesce: the revert is exactly the kind of trailing activity that used
  // to bleed into whatever ran next.
  const revertFrom = logCursor(logDir);
  fs.writeFileSync(c.file, original);
  await quiesceOrThrow(opts.settle, opts.timeout, revertFrom);
  await waitForSeal(revertFrom);

  return { ...c, wallMs, feltMs, builds, buildCount: builds.length, cpuSeconds, filesWritten, sealFiles, reloadFallbacks };
}

/**
 * Runs a case, and REDOES the whole sample if any build inside its window
 * turns out to name a different file — bleed from a neighbour, not this
 * case's own edit. `redoCount` rides along in the result so a contaminated
 * run is visible in the report and the JSON, not silently absorbed.
 */
async function runCase(c, vault, pid, logDir, opts, maxAttempts = 5) {
  const expectedBasename = path.basename(c.file);
  let redoCount = 0;
  for (let attempt = 1; attempt <= maxAttempts; attempt++) {
    const r = await runCaseOnce(c, vault, pid, logDir, opts);
    const foreign = foreignBuilds(r.builds, expectedBasename);
    if (!foreign.length) return { ...r, redoCount };
    redoCount++;
    const why = foreign.map((b) => b.triggerDetail || b.fullCause || `trigger=${b.trigger}`).join('; ');
    console.log(`    !! [${c.name}] contaminated window (foreign build: ${why}) — redo ${redoCount}`);
  }
  throw new Error(`runCase(${c.name}): window stayed contaminated by a foreign build after ${maxAttempts} attempts`);
}

/**
 * A COLD scenario: launch the app (optionally after wiping `.moss`'s build
 * output and caches, so the
 * build has no prior state to reuse) and measure from just after launch to
 * warm-up settling. This deliberately reuses `launch` and `warmUp`
 * unchanged — `warmUp`'s own two conditions (sealed manifest + 45s idle)
 * ARE "the cold build finished", so there is no separate cold-specific wait
 * loop to get wrong.
 *
 * The clock starts AFTER `launch()` returns, not before: `launch()` shells
 * out to `moss-claude.sh`, which runs `cargo build --release` before
 * starting the binary. That build is a near-instant no-op when nothing
 * changed, but it is a real process outside the one being measured, and
 * starting the clock before it would charge the cargo invocation's wall
 * time to "how long a cold vault takes to build" — a different question.
 */
async function runColdScenario(name, note, vault, appRoot, opts, { wipeMoss = false, beforeLaunch } = {}) {
  if (wipeMoss) wipeBuildState(vault);
  if (beforeLaunch) beforeLaunch();

  const marker = newMarker();
  const state = await launch(vault, appRoot);
  const t0 = Date.now();
  const cpuBefore = cpuSecondsFor(state.pid) ?? 0;
  const warm = await warmUp(vault, opts, state.logFrom);
  const wallMs = Date.now() - t0;
  assertLiveCadence(state.logFrom);
  const cpuAfter = cpuSecondsFor(state.pid);
  const cpuSeconds = cpuAfter != null ? Math.max(0, cpuAfter - cpuBefore) : null;

  // From state.logFrom, NOT 0: the app log is shared across every launch in
  // this worktree (see launch()'s own doc comment), so byte 0 would include
  // whatever the previous run — this script's own earlier scenario, or an
  // entirely different bench invocation — wrote against a different vault.
  const fullLog = readSince(state.logFrom);
  const builds = parseBuilds(fullLog);
  const feltMs = builds.reduce((a, b) => a + (b.endToEndMs ?? b.pipelineMs ?? 0), 0);
  const reloadFallbacks = countReloadFallbacks(fullLog);
  const filesWritten = countFilesNewerThan(path.join(vault, '.moss'), marker);
  const sealFiles = countFilesNewerThan(path.join(vault, GENERATIONS_REL), marker);
  fs.unlinkSync(marker);

  return {
    name, rel: '(cold start)', note, cold: true,
    wallMs, feltMs, builds, buildCount: builds.length,
    cpuSeconds, filesWritten, sealFiles, reloadFallbacks, warm, state,
  };
}

// ---------------------------------------------------------------- statistics

const ms = (v) => (v == null ? '—' : v >= 1000 ? `${(v / 1000).toFixed(2)}s` : `${Math.round(v)}ms`);

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};

/** median, plus the full observed range — never one without the other. */
function stat(xs) {
  const lo = Math.min(...xs);
  const hi = Math.max(...xs);
  const mid = median(xs);
  return { lo, hi, mid, n: xs.length, spreadPct: mid > 0 ? ((hi - lo) / mid) * 100 : 0 };
}

const BLOCKING = (r) => r.builds.reduce((a, b) => a + (b.phases.generate_blocking || 0), 0);
const WORST = (r) => Math.max(0, ...r.builds.map((b) => b.phases.build_total || 0));

/** Collapse a case's repeated runs into stats plus one representative run. */
function summarise(name, runs) {
  const felt = stat(runs.map((r) => r.feltMs));
  const wall = stat(runs.map((r) => r.wallMs));
  const worst = stat(runs.map(WORST));
  const blocking = stat(runs.map(BLOCKING));
  const cpu = stat(runs.map((r) => r.cpuSeconds ?? 0));
  const files = stat(runs.map((r) => r.filesWritten ?? 0));
  const sealFiles = stat(runs.map((r) => r.sealFiles ?? 0));
  const reload = stat(runs.map((r) => r.reloadFallbacks ?? 0));
  // The representative run is the one whose felt latency IS the median, so the
  // per-build detail printed below describes a real build, never an average of
  // builds that never happened.
  const target = felt.mid;
  const rep = runs.reduce((a, b) => (Math.abs(b.feltMs - target) < Math.abs(a.feltMs - target) ? b : a));
  const counts = [...new Set(runs.map((r) => r.buildCount))].sort((a, b) => a - b);
  return { name, rel: rep.rel, note: rep.note, felt, wall, worst, blocking, cpu, files, sealFiles, reload, rep, counts, runs };
}

const fmtStat = (s) => (s.n === 1 ? ms(s.mid) : `${ms(s.mid)} (${ms(s.lo)}–${ms(s.hi)})`);
const fmtCpu = (s) => (s.n === 1 ? s.mid.toFixed(1) : `${s.mid.toFixed(1)} (${s.lo.toFixed(1)}–${s.hi.toFixed(1)})`);
const fmtInt = (s) => (s.n === 1 ? String(Math.round(s.mid)) : `${Math.round(s.mid)} (${s.lo}–${s.hi})`);

/**
 * The one rule that keeps a number honest: two ranges that OVERLAP are not
 * different. No p-values, no averaging away the outlier — if the slowest A is
 * slower than the fastest B, the machine could have produced either ordering
 * and the difference is not evidence of anything.
 */
function verdict(a, b) {
  if (a.n === 1 || b.n === 1) return { real: false, text: 'no repeats — cannot judge' };
  if (a.hi < b.lo) return { real: true, text: `SLOWER by ${ms(b.lo - a.hi)}+` };
  if (b.hi < a.lo) return { real: true, text: `FASTER by ${ms(a.lo - b.hi)}+` };
  return { real: false, text: 'indistinguishable (ranges overlap)' };
}

// ---------------------------------------------------------------- report

function report(summaries, coldResults, meta) {
  console.log(`\n=== rebuild bench — ${meta.label} — ${meta.vaultKind} ===`);
  console.log(`vault: ${meta.vault}`);
  console.log(`cadence: ${meta.cadence}`);
  if (meta.totalRedos) {
    console.log(`${meta.totalRedos} sample(s) redone: a build inside the window named a file that wasn't this case's own edit — see the per-case "redo=" counts above.`);
  }
  if (summaries.length) {
    console.log(`${meta.repeat} run(s) per case, reported as median (min–max)\n`);
    console.log('case                     builds  edit→preview           worst build            blocking               cpu-s          files written   of them seal    reload  noise');
    console.log('-----------------------  ------  ---------------------  ---------------------  ---------------------  -------------  --------------  --------------  ------  -----');
    for (const s of summaries) {
      const noise = Math.max(s.felt.spreadPct, s.worst.spreadPct, s.blocking.spreadPct);
      console.log(
        `${s.name.padEnd(24)} ${s.counts.join('/').padStart(5)}  ` +
        `${fmtStat(s.felt).padEnd(21)}  ${fmtStat(s.worst).padEnd(21)}  ${fmtStat(s.blocking).padEnd(21)}  ` +
        `${fmtCpu(s.cpu).padEnd(13)}  ${fmtInt(s.files).padEnd(14)}  ${fmtInt(s.sealFiles).padEnd(14)}  ${fmtInt(s.reload).padEnd(6)}  ` +
        `${s.felt.n === 1 ? '—' : `±${noise.toFixed(0)}%`}`
      );
    }

    const worstNoise = Math.max(...summaries.map((s) => Math.max(s.felt.spreadPct, s.worst.spreadPct, s.blocking.spreadPct)));
    if (meta.repeat > 1 && worstNoise >= 25) {
      console.log(
        `\n!! NOISE ${worstNoise.toFixed(0)}% — this machine is too contended for a claim smaller than that.\n` +
        '   Do not read any single number above as a measurement. Re-run when the box is quiet,\n' +
        '   or compare only differences larger than the ranges shown.'
      );
    }

    console.log('\nper-build detail (the median run of each case):');
    for (const s of summaries) {
      console.log(`\n  [${s.name}] ${s.rel}`);
      const parse = s.rep.builds[0]?.parse;
      if (parse) {
        console.log(`    parse cache: ${parse.eligible ? `${parse.replayed}/${parse.total} replayed` : `OFF (${parse.reason})`}`);
      }
      s.rep.builds.forEach((b, i) => {
        const p = b.phases;
        console.log(
          `    ${i + 1}. by=${(b.trigger || '?').padEnd(7)} ${b.trigger === 'sweep' ? `drift="${b.triggerDetail}" ` : ''}` +
          `total=${ms(p.build_total)} md=${ms(p.render_markdown)} html=${ms(p.render_html)} ` +
          `markers=${ms(p.expand_markers)} blocking=${ms(p.generate_blocking)} imgmeta=${ms(p.image_meta)}` +
          `${b.fullCause ? `\n       FULL RENDER: ${b.fullCause}` : ''}`
        );
      });
    }
  }

  if (coldResults.length) {
    console.log('\ncold scenarios (measured cold, deliberately — not warm-up-gated against a prior sample; n=1 unless re-run):');
    console.log('scenario                     wall      cpu-s   files written  of them seal  reload');
    console.log('---------------------------  --------  ------  -------------  ------------  ------');
    for (const r of coldResults) {
      console.log(
        `${r.name.padEnd(28)} ${ms(r.wallMs).padEnd(8)}  ${(r.cpuSeconds ?? 0).toFixed(1).padEnd(6)}  ` +
        `${String(r.filesWritten ?? '—').padEnd(13)}  ${String(r.sealFiles ?? '—').padEnd(12)}  ${r.reloadFallbacks ?? '—'}`
      );
      console.log(`  ${r.note}`);
    }
  }
}

// ---------------------------------------------------------------- compare

/** Read either shape: the older one-sample-per-case file, or the current one. */
function loadRuns(file) {
  const d = JSON.parse(fs.readFileSync(file, 'utf8'));
  const out = new Map();
  for (const r of d.results) out.set(r.name, r.samples ?? [r]);
  return { label: d.meta.label, when: d.meta.when, vaultKind: d.meta.vaultKind, cases: out };
}

function compare(fileA, fileB) {
  const A = loadRuns(fileA);
  const B = loadRuns(fileB);
  console.log(`\n=== comparison — ${A.label} → ${B.label} ===`);
  console.log(`A: ${A.label}  ${A.when}  (${A.vaultKind})`);
  console.log(`B: ${B.label}  ${B.when}  (${B.vaultKind})\n`);
  const metric = { blocking: BLOCKING, worst: WORST, felt: (r) => r.feltMs };
  for (const [key, pick] of Object.entries(metric)) {
    console.log(`${key}:`);
    console.log('  case          A median (range)        B median (range)        verdict');
    console.log('  ------------  ----------------------  ----------------------  ------------------------------');
    for (const name of A.cases.keys()) {
      if (!B.cases.has(name)) continue;
      const a = stat(A.cases.get(name).map(pick));
      const b = stat(B.cases.get(name).map(pick));
      const v = verdict(a, b);
      console.log(`  ${name.padEnd(13)} ${fmtStat(a).padEnd(22)}  ${fmtStat(b).padEnd(22)}  ${v.text}`);
    }
    console.log('');
  }
  const anyReal = Object.values(metric).some((pick) =>
    [...A.cases.keys()].some((n) => B.cases.has(n) && verdict(stat(A.cases.get(n).map(pick)), stat(B.cases.get(n).map(pick))).real)
  );
  if (!anyReal) {
    console.log('NO CASE MOVED BEYOND ITS OWN NOISE. These two runs are indistinguishable;\n' +
                'reporting a difference between them would be reporting machine load.');
  }
}

// ---------------------------------------------------------------- main

/**
 * `--instrument focus-point`: time the focus point from release to the
 * confirmed paint, and its live leg, on a fresh copy of the visual-editing
 * fixture (or `--vault`, whose `index.md` must open with a `:::hero`).
 * See instrument.mjs for what is read where.
 */
async function runInstrumentMode(opts, appRoot) {
  if (opts.instrument !== 'focus-point') { console.error(`unknown --instrument ${opts.instrument}; known: focus-point`); process.exit(2); }
  if (opts.vault?.includes(SHARED_VAULT_MARKER)) { console.error(`REFUSING: ${opts.vault} is inside a shared Drive folder.`); process.exit(2); }
  const scratch = opts.vault ? null : fs.mkdtempSync(path.join(os.tmpdir(), 'moss-bench-instrument-'));
  const vault = opts.vault ?? path.join(scratch, 'harbour');
  if (scratch) fs.mkdirSync(vault);
  const file = scratch ? writeVisualEditingFixture(vault, appRoot) : path.join(vault, 'index.md');
  let state = null;
  try {
    console.log(`\ninstrument focus-point on ${vault} ...`);
    state = await launch(vault, appRoot);
    const logDir = state.logFrom.dir;
    console.log(`pid=${state.pid} vite=${state.vite_pid} mcp=${state.mcp_port} preview=${state.preview_port}`);
    await warmUp(vault, opts, state.logFrom);
    assertLiveCadence(state.logFrom);
    const result = await runFocusPoint({
      port: state.mcp_port,
      vaultFile: file,
      rel: path.relative(vault, file),
      repeat: opts.repeat,
      cursor: () => logCursor(logDir),
      rebuildMsSince: (c) => [...readSince(c).matchAll(new RegExp(RE.finished.source, 'g'))].map((m) => Number(m[1])),
    });
    const outDir = path.join(appRoot, 'scripts/bench/results');
    fs.mkdirSync(outDir, { recursive: true });
    const outFile = path.join(outDir, `instrument-focus-point-${opts.label}-${Date.now()}.json`);
    fs.writeFileSync(outFile, JSON.stringify({ meta: { ...opts, vault, cadence: state.cadence, when: new Date().toISOString() }, ...result }, null, 2));
    reportInstrument(result);
    console.log(`\nwrote ${path.relative(appRoot, outFile)}`);
  } finally {
    if (!opts.keep) await killInstance(state).catch((e) => console.error(`(cleanup) ${e.message}`));
    if (scratch && !opts.keep) fs.rmSync(scratch, { recursive: true, force: true });
  }
}

function reportInstrument(r) {
  const med = (xs) => { const v = xs.filter((x) => x != null).sort((a, b) => a - b); return v.length ? v[(v.length - 1) >> 1] : null; };
  const range = (xs) => { const v = xs.filter((x) => x != null); return v.length ? `${med(v)} (${Math.min(...v)}–${Math.max(...v)})` : '—'; };
  console.log(`\nfocus point — shell ${r.shellVisibility}, editor ${r.editorVisibility}${r.shellVisibility === 'visible' ? '' : ' (covered: no animation frames, timers throttled)'}`);
  console.log('release → confirmed, ms, median (min–max):');
  for (const k of ['transaction', 'debounce', 'write', 'watcher', 'rebuild', 'morph', 'paint', 'total', 'snapBack']) {
    console.log(`  ${k.padEnd(12)} ${range(r.samples.map((s) => s.legs[k]))}`);
  }
  const rows = r.live.rows;
  console.log(`live (${r.live.moves} moves, ${r.live.sends.length} restyles emitted, ${r.live.arrivals.length} received, ${rows.length} paired; move gap ${range(r.live.moveGaps)} ms):`);
  for (const k of ['ipc', 'restyle', 'frame', 'total']) console.log(`  ${k.padEnd(12)} ${range(rows.map((x) => x[k]))}`);
}

const opts = parseArgs(process.argv.slice(2));

if (opts.compare) {
  const [a, b] = opts.compare;
  if (!a || !b) { console.error('--compare needs two files: --compare <A.json> <B.json>'); process.exit(2); }
  for (const f of [a, b]) if (!fs.existsSync(f)) { console.error(`No such result file: ${f}`); process.exit(2); }
  compare(a, b);
  process.exit(0);
}

const appRoot = path.resolve(import.meta.dirname, '../..');
if (opts.instrument) {
  await runInstrumentMode(opts, appRoot);
  process.exit(0);
}
opts.vault ||= DRIVE_VAULT;
if (!opts.vault) {
  console.error('No vault: pass --vault <path>, or set MOSS_BENCH_DRIVE_VAULT (--drive) or MOSS_BENCH_LOCAL_VAULT (--local).');
  process.exit(2);
}

if (opts.vault.includes(SHARED_VAULT_MARKER)) {
  console.error(`REFUSING: ${opts.vault} is inside a shared Drive folder.`);
  console.error('This benchmark writes to the pages it measures. Use a replica.');
  process.exit(2);
}
if (!fs.existsSync(opts.vault)) { console.error(`No such vault: ${opts.vault}`); process.exit(2); }


const pageShapeCases = discoverCases(opts.vault);
const leafCase = pageShapeCases.find((c) => c.name === 'leaf');
const equationFixtureFile = ensureEquationFixture(opts.vault); // cheap, idempotent; always present so equation-only-edit and the cold-build scenario share one fixture
let warmCases = [...pageShapeCases, ...namedEditScenarios(opts.vault, leafCase, equationFixtureFile)];
if (opts.cases) warmCases = warmCases.filter((c) => opts.cases.includes(c.name));

const [COLD_BUILD_NAME, IMAGE_COLD_NAME] = COLD_SCENARIO_NAMES;
const wantColdBuild = !opts.cases || opts.cases.includes(COLD_BUILD_NAME);
const wantImageCold = !opts.cases || opts.cases.includes(IMAGE_COLD_NAME);

if (opts.list) {
  warmCases.forEach((c) => console.log(`${c.name.padEnd(24)} ${c.rel}  — ${c.note}`));
  if (wantColdBuild) console.log(`${COLD_BUILD_NAME.padEnd(24)} (cold — wipes build output and caches first)  — first-ever build of a fresh vault with the equation fixture`);
  if (wantImageCold) console.log(`${IMAGE_COLD_NAME.padEnd(24)} (cold — reuses prior build)  — one image re-encoded while the app was closed, then reopened`);
  process.exit(0);
}

const vaultKind = opts.vault.includes('CloudStorage') ? 'ON DRIVE' : 'local disk (control)';
const coldResults = [];
let state = null;

// Everything from here through writing results runs inside a try/finally:
// launch() starts real processes (the app + its Vite dev server), and any
// throw between here and shutdown — a warm-up failure, an unprovoked build,
// a `sips`/`find` error — must still kill them. An
// uncaught failure leaves the app and its Vite server running.
try {

// Cold scenarios run FIRST, on purpose: equation-heavy-cold-build needs a
// vault with no prior .moss state, and image-changed-cold-start needs a
// vault that already has one — so wiping and rebuilding first, then
// modifying an image and reopening, produces exactly that sequence, sharing
// one running app instance across both instead of launching four times.
if (wantColdBuild) {
  console.log(`\ncold scenario: ${COLD_BUILD_NAME} — wiping build output and caches under ${path.join(opts.vault, '.moss')} and launching fresh ...`);
  const r = await runColdScenario(
    COLD_BUILD_NAME,
    'first-ever build of a fresh vault carrying the ~200-equation fixture page',
    opts.vault, appRoot, opts, { wipeMoss: true }
  );
  coldResults.push(r);
  state = r.state;
  console.log(`  ${r.buildCount} build(s), ${ms(r.wallMs)}, cpu=${(r.cpuSeconds ?? 0).toFixed(1)}s, files=${r.filesWritten}, reload-fallbacks=${r.reloadFallbacks}`);
}

if (wantImageCold) {
  if (state) { await killInstance(state); state = null; }
  const img = pickImageFile(opts.vault);
  if (!img) {
    console.error(`${IMAGE_COLD_NAME}: no image file found under the vault — skipping this scenario.`);
  } else {
    if (!fs.existsSync(path.join(opts.vault, '.moss/build.nosync/hashes.json'))) {
      // This scenario is specified against a vault that was ALREADY built
      // once — "modify one image while the app is closed, then open". If
      // equation-heavy-cold-build didn't just run (e.g. --cases excluded
      // it), do one unmeasured warm-up build first so that precondition
      // actually holds, instead of silently measuring a first-ever cold
      // build under the image-changed scenario's name.
      console.log(`\n${IMAGE_COLD_NAME}: no prior build found — running one unmeasured warm-up build first ...`);
      const pre = await launch(opts.vault, appRoot);
      await warmUp(opts.vault, opts, pre.logFrom);
      await killInstance(pre);
    }
    console.log(`\ncold scenario: ${IMAGE_COLD_NAME} — re-encoding ${path.relative(opts.vault, img)} while the app is closed ...`);
    const r = await runColdScenario(
      IMAGE_COLD_NAME,
      `re-encoded ${path.relative(opts.vault, img)} while the app was closed, then reopened`,
      opts.vault, appRoot, opts, { wipeMoss: false, beforeLaunch: () => reencodeImageInPlace(img) }
    );
    coldResults.push(r);
    state = r.state;
    console.log(`  ${r.buildCount} build(s), ${ms(r.wallMs)}, cpu=${(r.cpuSeconds ?? 0).toFixed(1)}s, files=${r.filesWritten}, reload-fallbacks=${r.reloadFallbacks}`);
  }
}

let summaries = [];
const samples = new Map();

if (warmCases.length) {
  if (!state) {
    console.log(`\nlaunching moss preview on ${opts.vault} ...`);
    state = await launch(opts.vault, appRoot);
  }
  const logDir = state.logFrom.dir;
  console.log(`pid=${state.pid} preview=${state.preview_port} log=${logDir}`);

  // A cold scenario's own warmUp() already proved steady state as its last
  // step (sealed manifest + 45s idle) — re-running it here would just cost
  // another 45s+ for nothing. Only warm up if we didn't just come from one.
  // state.logFrom: this launch's own start, not byte 0 — see launch()'s
  // doc comment for why byte 0 of a shared, multi-launch log is wrong.
  if (!coldResults.length) await warmUp(opts.vault, opts, state.logFrom);
  assertLiveCadence(state.logFrom);

  // Round-robin, not case-by-case. If load ramps during the run — and on an
  // interactive machine it does — measuring leaf x3 then footer x3 charges the
  // whole ramp to footer. Interleaving spreads it across every case instead.
  for (const c of warmCases) samples.set(c.name, []);
  for (let round = 1; round <= opts.repeat; round++) {
    for (const c of warmCases) {
      process.stdout.write(`  [${round}/${opts.repeat}] ${c.name} ... `);
      const r = await runCase(c, opts.vault, state.pid, logDir, opts);
      const redoNote = r.redoCount ? `, redo=${r.redoCount}` : '';
      console.log(`${r.buildCount} build(s), ${ms(r.wallMs)}, cpu=${(r.cpuSeconds ?? 0).toFixed(1)}s, files=${r.filesWritten}, reload=${r.reloadFallbacks}${redoNote}`);
      samples.get(c.name).push(r);
    }
  }

  assertLiveCadence(state.logFrom);
  summaries = warmCases.map((c) => summarise(c.name, samples.get(c.name)));
}

const totalRedos = [...samples.values()].flat().reduce((a, r) => a + (r.redoCount || 0), 0);
const cadence = state?.cadence ?? 'no launch';
report(summaries, coldResults, { ...opts, vaultKind, totalRedos, cadence });

const outDir = path.join(appRoot, 'scripts/bench/results');
fs.mkdirSync(outDir, { recursive: true });
const outFile = path.join(outDir, `bench-${opts.label}-${vaultKind.startsWith('ON') ? 'drive' : 'local'}-${Date.now()}.json`);
const results = warmCases.map((c) => {
  const runs = samples.get(c.name);
  return { name: c.name, rel: c.rel, note: c.note, file: c.file, samples: runs };
});
const coldRecords = coldResults.map((r) => ({
  name: r.name, rel: r.rel, note: r.note, cold: true,
  samples: [{ wallMs: r.wallMs, feltMs: r.feltMs, builds: r.builds, buildCount: r.buildCount, cpuSeconds: r.cpuSeconds, filesWritten: r.filesWritten, sealFiles: r.sealFiles, reloadFallbacks: r.reloadFallbacks }],
}));
fs.writeFileSync(
  outFile,
  JSON.stringify({ meta: { ...opts, vaultKind, totalRedos, cadence, when: new Date().toISOString() }, results: [...results, ...coldRecords] }, null, 2)
);
console.log(`\nwrote ${path.relative(appRoot, outFile)}`);

} catch (e) {
  console.error(`\nBENCH FAILED: ${e.message}`);
  // A kill-escalation failure here must not mask the real error above it or
  // skip the exit(1) below — report it and move on, don't let it become an
  // uncaught rejection that replaces the message this catch exists to show.
  if (!opts.keep) await killInstance(state).catch((ke) => console.error(`(cleanup) ${ke.message}`));
  process.exit(1);
}

if (!opts.keep) await killInstance(state).catch((ke) => console.error(`(cleanup) ${ke.message}`));
