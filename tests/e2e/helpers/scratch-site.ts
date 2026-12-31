/**
 * One scaffold-and-build routine for every render-gate playwright config.
 *
 * Each cascade/theme render gate needs the same three things: a throwaway moss
 * site under `target/test-tmp/`, a `moss build --no-plugins` of it, and the
 * built output directory to serve — which is a fresh `generations/<id>/` every
 * build, so it has to be resolved after the build, never guessed.
 *
 * ## Why this is called from the config and not from `globalSetup`
 *
 * Playwright starts `webServer` BEFORE `globalSetup`, so a site built in
 * `globalSetup` does not exist yet when the config reads its path to set
 * `webServer.cwd` (a missing cwd surfaces as `spawn /bin/sh ENOENT`). Building
 * here, synchronously, at config-parse time avoids that: the built path is a
 * value in the same process that needs it. Everything below is deliberately
 * sync (`execSync`, `fs`) so a config can call it without top-level await.
 */
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { execSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
import { openCrateDir } from "../../support/crate-paths";
import { resolveMossBin } from "../../support/moss-bin";
import { pruneUnnamed } from "./prune-unnamed.mjs";
import { takeOrAwait } from "./build-lock.mjs";

// The dirs moss-build embeds its site scripts from, two of the outputs of
// `scripts/build-backend-scripts.mjs`'s BUNDLES table, so the stamp below
// needs to know them too.
const EMBEDDED_DIRS = [
  path.join(openCrateDir("moss-build"), "src/assets/js"),
  path.join(openCrateDir("moss-build"), "src/ops/serve/js"),
];

export const WORKTREE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../..",
);
/**
 * Which moss-cli renders the fixtures.
 *
 * Defaults to the debug binary a developer already has, falling back to
 * release. CI overrides it to the release artifact `build-cli` published, so
 * the gates cost one artifact download rather than a second compile of the
 * whole tree.
 */
export const MOSS_BIN = resolveMossBin();

/**
 * Where `buildScratchSite` scaffolds a spec's source files, before any
 * build runs. Exported for the one gate (preview-parity-gate) whose preview
 * server needs to build the SAME source itself (`moss-cli build --serve`
 * builds live, it does not serve a directory `buildScratchSite` already
 * built) rather than serving `buildScratchSite`'s output directory.
 */
export function scratchSiteDir(name: string): string {
  return path.join(WORKTREE, "target/test-tmp", name);
}

export interface ScratchSiteSpec {
  /** Directory under `target/test-tmp/`. */
  name: string;
  /**
   * Site-relative path → contents. A file outside the dot directories that
   * the spec no longer names is removed before the build; inside them, where
   * moss keeps its own state, `null` deletes a file, which is how a gate opts
   * OUT of a `.moss/theme/style.css` a previous run left behind.
   * A `Buffer` writes raw bytes (e.g. a generated video fixture) — every
   * other gate's fixtures are text, so `writeOrRemove` only reaches for the
   * binary path when a spec actually hands it one.
   */
  files: Record<string, string | Buffer | null>;
  /**
   * Optional extra page written into the built output — used by gates whose
   * assertion needs markup moss would never emit (a `.moss-grid` in an article
   * footer, two custom-property probes). Receives the built `index.html` so it
   * can point at the real fingerprinted stylesheet names.
   */
  probe?: (indexHtml: string) => { fileName: string; html: string };
  /**
   * Build the site as if it were deployed at this URL (`MOSS_SITE_URL`).
   *
   * A site with no real URL emits no QR codes — encoding `http://localhost`
   * would be worse than encoding nothing — so a gate whose subject is the QR
   * has to say where the site lives. Nothing else in the output depends on it
   * being reachable; the codes just need a host to point at.
   */
  siteUrl?: string;
}

/** Scaffold, build, and return the directory to serve. */
export function buildScratchSite(spec: ScratchSiteSpec): string {
  const tag = `[${spec.name}]`;
  if (!fs.existsSync(MOSS_BIN)) {
    throw new Error(
      `${tag} moss-cli binary not found at ${MOSS_BIN}. ` +
        "Run `cargo build -p moss-cli` (or `cargo build --release -p moss-cli`) first, or set MOSS_BIN.",
    );
  }

  const siteDir = scratchSiteDir(spec.name);
  const stampPath = path.join(siteDir, ".moss/build-stamp.json");
  // The stamp hashes only the spec, so output built with a page now pruned
  // would pass as fresh; without a stamp every process waits for a rebuild.
  if (pruneUnnamed(siteDir, Object.keys(spec.files))) fs.rmSync(stampPath, { force: true });
  for (const [rel, content] of Object.entries(spec.files)) {
    writeOrRemove(path.join(siteDir, rel), content);
  }

  // Reuse the previous build when nothing that feeds it has moved.
  //
  // This is not merely a speed nicety. Playwright parses the config once per
  // process — the runner, plus one per worker — so building unconditionally
  // here ran three times per invocation: the comments gate spent 1m51s
  // producing three identical sites to serve 1.5s of assertions. Whichever
  // process gets the lock builds; the others wait for its stamp.
  //
  // The stamp covers the complete input set — the fixtures written just above,
  // the binary that renders them, and the site scripts that binary reads off
  // disk in a dev build (see `siteScriptsHash`) — so a hit cannot serve stale
  // output.
  const stamp = createHash("sha256")
    .update(JSON.stringify(spec.files))
    .update(spec.siteUrl ?? "")
    .update(String(fs.statSync(MOSS_BIN).mtimeMs))
    .update(siteScriptsHash())
    .digest("hex");

  const fresh = readStamp(stampPath, stamp);
  if (fresh) return fresh;

  const lock = `${stampPath}.lock`;
  const taken = takeOrAwait(lock, () => readStamp(stampPath, stamp), { tag });
  if (!taken.held) return taken.value;
  try {
    // A failed build must leave no stamp: the old one would let a gate's
    // input check hash the last good build and skip the gate.
    fs.rmSync(stampPath, { force: true });
    console.log(`${tag} building scratch site …`);
    // The build's own cache is keyed by file content, not by the binary, so a
    // changed binary would otherwise reuse what the old one cached (an image's
    // measurements, say) and a gate could not go red for a change in how they
    // are computed. It lives in the folder's stores under the build's HOME.
    fs.rmSync(path.join(siteDir, ".moss/cache"), { recursive: true, force: true });
    const home = `${siteDir}.home`;
    fs.rmSync(home, { recursive: true, force: true });
    linkAssetCache(home);
    // Only a fixture that carries its own plugin runs any.
    const carriesPlugin = Object.keys(spec.files).some((f) => f.startsWith(".moss/plugins/"));
    const build = spawnSync(MOSS_BIN, ["build", siteDir, carriesPlugin ? "--allow-plugins" : "--no-plugins", "--json"], {
      cwd: siteDir,
      encoding: "utf8",
      timeout: 120_000,
      env: mossEnv(home, spec.siteUrl ? { MOSS_SITE_URL: spec.siteUrl } : {}),
    });
    if (build.error || build.status !== 0) {
      throw new Error(`${tag} the build of ${siteDir} failed: ${build.error ?? build.stderr}`);
    }
    // moss still exits 0 here, having published the notebook without its viewer.
    const noBundle = build.stderr.match(/^Warning: JupyterLite not available.*/m);
    if (noBundle) throw new Error(`${tag} ${noBundle[0]}`);
    const report = build.stdout;
    const builtDir: string | undefined = JSON.parse(report).output;
    if (!builtDir) {
      throw new Error(`${tag} the build of ${siteDir} named no output: ${report}`);
    }
    if (spec.probe) {
      const indexHtml = fs.readFileSync(path.join(builtDir, "index.html"), "utf8");
      const { fileName, html } = spec.probe(indexHtml);
      fs.writeFileSync(path.join(builtDir, fileName), html, "utf8");
    }
    // Written last: the stamp is what tells a waiting process the build is
    // complete, probe page included.
    fs.writeFileSync(stampPath, JSON.stringify({ stamp, builtDir }), "utf8");
    return builtDir;
  } finally {
    fs.rmSync(lock, { recursive: true, force: true });
  }
}

/**
 * The site scripts a build would emit, as one hash — part of the stamp.
 *
 * A gate whose subject is a site script rather than a stylesheet can otherwise
 * assert against a bundle nobody is looking at. A dev build reads its
 * bundles from disk (`dev_path` in `build/emit/scripts.rs`, via
 * `load_js_asset`) rather than using its embedded copy, so editing
 * `crates/moss-build/src/js-src/site/**` and running
 * `node scripts/build-backend-scripts.mjs` changes what a build WOULD emit
 * without touching either the fixtures or the binary's mtime. Every input the
 * old stamp knew about was unchanged, so the stamp hit and the gate served
 * the previous bundle — a silent pass on the code you just edited, which is
 * the exact failure this whole gate exists to prevent.
 *
 * Hashing the directories is right for a release binary too: there the embedded
 * copy is what ships, and `build-backend-scripts.mjs` writes these same files,
 * so a stamp keyed on them is never weaker than one keyed on the binary alone.
 */
function siteScriptsHash(): string {
  const h = createHash("sha256");
  // A directory is walked, not read: bundles sit in feature subfolders.
  const hashTree = (root: string, rel: string) => {
    for (const name of fs.readdirSync(path.join(root, rel)).sort()) {
      const child = path.join(rel, name);
      if (fs.statSync(path.join(root, child)).isDirectory()) hashTree(root, child);
      // The dir is in the digest, so a bundle moving between crates moves the
      // stamp — that move is exactly what silently emptied this hash once.
      else h.update(root).update(child).update(fs.readFileSync(path.join(root, child)));
    }
  };
  for (const dir of EMBEDDED_DIRS) {
    if (fs.existsSync(dir)) hashTree(dir, "");
  }
  return h.digest("hex");
}

/**
 * The environment a gate's moss runs under: this process's, with HOME and
 * XDG's data and cache roots moved to `home`. moss keeps each folder's stores
 * under the user's app data, so without this every gate run would add its
 * sites' stores to the person's own.
 */
export function mossEnv(home: string, extra: NodeJS.ProcessEnv = {}): NodeJS.ProcessEnv {
  return { ...process.env, HOME: home, XDG_DATA_HOME: path.join(home, "data"), XDG_CACHE_HOME: path.join(home, "cache"), ...extra };
}

/**
 * Lets a build under the fresh `home` use the bundles this machine has already
 * downloaded. moss keys them by digest and locks their publishing; the rest of
 * `~/.moss` stays out of the gate's reach.
 */
function linkAssetCache(home: string): void {
  const cache = path.join(os.homedir(), ".moss/assets");
  fs.mkdirSync(cache, { recursive: true });
  fs.mkdirSync(path.join(home, ".moss"), { recursive: true });
  fs.symlinkSync(cache, path.join(home, ".moss/assets"));
}

/** The built dir a previous run recorded for this exact input set, if usable. */
function readStamp(stampPath: string, stamp: string): string | null {
  try {
    const saved = JSON.parse(fs.readFileSync(stampPath, "utf8"));
    if (saved.stamp !== stamp) return null;
    return fs.existsSync(path.join(saved.builtDir, "index.html")) ? saved.builtDir : null;
  } catch {
    return null; // absent or malformed — rebuild
  }
}

/**
 * Pull a stylesheet href out of built HTML so a probe page can link the real
 * fingerprinted file. Throws rather than emitting a page that links nothing —
 * a probe with no stylesheet renders default colours, and the gate then passes
 * or fails for a reason that has nothing to do with the cascade.
 */
export function requireLinkHref(html: string, pattern: RegExp, what: string): string {
  const m = html.match(pattern);
  if (!m) throw new Error(`could not find ${what} (${pattern}) in the built index.html`);
  return m[0];
}

/** As `requireLinkHref`, but for a link the gate tolerates being absent. */
export function findLinkHref(html: string, pattern: RegExp): string | null {
  return html.match(pattern)?.[0] ?? null;
}

/**
 * A tiny synthetic MP4 at an arbitrary `width`x`height`, for gates whose
 * subject only a real decoded video (not a text fixture like the SVGs in
 * `gate-sites.ts`) can exercise. Shells out to `ffmpeg`'s `testsrc` filter —
 * present by default on both GitHub-hosted runner images (`ubuntu-latest`,
 * `macos-latest`), so this needs no extra CI setup, and on a dev machine that
 * already needs it to run moss's own video pipeline.
 *
 * `seconds` (default 2), `source` (the lavfi pattern, so two clips can differ)
 * and `rich` (noise at 3.5 Mbps, so moss builds a full quality ladder from it:
 * a plain test pattern encodes too cheaply and gets a single rung) are optional.
 *
 * At least 2 seconds long: `FFmpegManager::generate_thumbnail` seeks to a
 * fixed `-ss 00:00:01` to grab the poster frame. A 1-second clip lands that
 * seek at-or-past EOF, so the poster comes out 0 bytes and the built page
 * serves `poster="…thumb.jpg"` as a 404. That silent failure doesn't just
 * cost a poster: WebKit ignores it, but Chromium resolves a `<video>`'s
 * `aspect-ratio: auto` from the poster image's own natural size whenever a
 * `poster` attribute is present — so a broken poster makes Chromium fall back
 * to the CSS's placeholder 16:9 ratio even after the video has fully decoded.
 *
 * Cached under `target/test-tmp/fixtures/` keyed by dimensions, on the same
 * reasoning as `buildScratchSite`'s build-stamp cache: Playwright parses each
 * config once per worker process, and re-encoding on every parse would pay
 * the ffmpeg cost that many times over for bytes that never change.
 */
export function syntheticTestClip(
  width: number,
  height: number,
  {
    seconds = 2,
    source = "testsrc",
    rich = false,
  }: { seconds?: number; source?: "testsrc" | "testsrc2"; rich?: boolean } = {},
): Buffer {
  // The original 2 s `testsrc` clip keeps its cache name, so existing caches stay valid.
  const tag = seconds === 2 && source === "testsrc" && !rich ? "" : `-${source}-${seconds}s${rich ? "-rich" : ""}`;
  return cachedFfmpeg(
    `clip-${width}x${height}${tag}.mp4`,
    `-f lavfi -i "${source}=size=${width}x${height}:rate=15${rich ? ",noise=alls=25:allf=t" : ""}" -t ${seconds} ` +
      `${rich ? "-c:v libx264 -preset veryfast -b:v 3500k -maxrate 3500k -bufsize 7000k " : ""}-pix_fmt yuv420p`,
    `the ${width}x${height} test clip`,
  );
}

/**
 * `ffmpeg <args> <output>` once per worktree, cached under target/test-tmp/fixtures.
 * Gates running in parallel can ask for the same file, so ffmpeg writes a file of
 * this process's own and renames it into place: no reader sees half a file.
 */
function cachedFfmpeg(name: string, args: string, what: string): Buffer {
  const cachePath = path.join(WORKTREE, "target/test-tmp/fixtures", name);
  if (fs.existsSync(cachePath)) return fs.readFileSync(cachePath);
  fs.mkdirSync(path.dirname(cachePath), { recursive: true });
  // The extension stays last: ffmpeg picks the output format from it.
  const tmp = path.join(path.dirname(cachePath), `.${process.pid}-${name}`);
  try {
    execSync(`ffmpeg -y ${args} "${tmp}"`, { stdio: "pipe" });
    fs.renameSync(tmp, cachePath);
  } catch (e) {
    fs.rmSync(tmp, { force: true });
    throw new Error(`could not generate ${what} — is ffmpeg on PATH? (${(e as Error).message})`);
  }
  return fs.readFileSync(cachePath);
}

/**
 * A `width`x`height` PNG with no calm ground anywhere in it: a black grid
 * on a yellow field, dense enough (an 8px cell, 3px stroke) that every
 * corner — not just one — carries lines a hero overlay's text could land
 * on. For the hero-overlay-legibility gate, which needs a real decoded
 * image (moss's dominant-colour scan reads actual pixels) rather than the
 * hand-set `data-hero-tone` the hero-tone gate above uses. Shells out to
 * `ffmpeg`'s `drawgrid` filter, cached like `syntheticTestClip`.
 */
export function syntheticBusyImage(width: number, height: number): Buffer {
  return cachedFfmpeg(
    `busy-${width}x${height}.png`,
    `-f lavfi -i "color=c=yellow:s=${width}x${height},drawgrid=w=8:h=8:t=3:c=black@1.0" -frames:v 1 -update 1`,
    `the ${width}x${height} busy image`,
  );
}

function writeOrRemove(filePath: string, content: string | Buffer | null): void {
  if (content === null) {
    fs.rmSync(filePath, { force: true });
    return;
  }
  if (Buffer.isBuffer(content)) {
    if (fs.existsSync(filePath) && fs.readFileSync(filePath).equals(content)) return;
    fs.mkdirSync(path.dirname(filePath), { recursive: true });
    fs.writeFileSync(filePath, content);
    return;
  }
  if (fs.existsSync(filePath) && fs.readFileSync(filePath, "utf8") === content) return;
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content, "utf8");
}

