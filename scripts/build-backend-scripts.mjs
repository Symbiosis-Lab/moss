import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { brotliCompressSync, brotliDecompressSync, constants } from "node:zlib";
import { build } from "esbuild";

/**
 * Every bundle esbuild emits, as one table: from a TS source to the file a
 * crate embeds, or, for the one entry outside the crates, to the file the
 * project's own site serves.
 *
 * `out` decides which crate embeds the bundle, so it is the load-bearing
 * column: a bundle must land in the crate whose `include_str!` reads it, and
 * writing one to the wrong crate fails no build; it leaves that crate
 * embedding a stale copy that no longer tracks its TS source.
 *
 * The two crate destinations are two runtimes, not two folders that drifted
 * apart: `js-src/site/` is the published site a visitor loads (moss-build
 * compiles it), `js-src/bridge/` is preview-only JS the app injects into its
 * iframe and never deploys. The entry path and the outfile crate always agree.
 */
export const BUNDLES = [
  { entry: "crates/moss-build/src/js-src/bridge/iframe-bridge.ts", out: "crates/moss-build/src/ops/serve/js/iframe-bridge.js" },
  // The record of what the site's own scripts attach, first in <head> of every previewed page (preview only).
  { entry: "crates/moss-build/src/js-src/bridge/scripted/morph-watcher.ts", out: "crates/moss-build/src/ops/serve/js/morph-watcher.js" },
  // The blueprint placeholder for any <img> that fails to load. NOT a hashed
  // <script src> like its neighbours: template.rs `include_str!`s this output
  // and inlines it into shell.html's <head>, because the capture-phase `error`
  // listener has to be registered before the first image load can fail.
  // Absorbed the old thumb-swap.js, whose two jobs (placeholder a missing
  // .thumb.jpg, restore it when ffmpeg lands) are this module's general case.
  { entry: "crates/moss-build/src/js-src/bridge/asset-placeholder.ts", out: "crates/moss-build/src/ops/serve/js/asset-placeholder.js" },
  { entry: "crates/moss-build/src/js-src/bridge/preview-shim.ts", out: "crates/moss-build/src/ops/serve/js/comment-preview-shim.js" },

  { entry: "crates/moss-build/src/js-src/site/theme.ts", out: "crates/moss-build/src/assets/js/theme.js" },
  // Inlined into every page right after the masthead, not fetched (emit/scripts.rs, `Load::Inline`).
  { entry: "crates/moss-build/src/js-src/site/nav/nav-owned.ts", out: "crates/moss-build/src/assets/js/nav/nav-owned.js" },
  { entry: "crates/moss-build/src/js-src/site/fullscreen.ts", out: "crates/moss-build/src/assets/js/fullscreen.js" },
  { entry: "crates/moss-build/src/js-src/site/link-preview.ts", out: "crates/moss-build/src/assets/js/preview.js" },
  { entry: "crates/moss-build/src/js-src/site/selection.ts", out: "crates/moss-build/src/assets/js/selection.js" },
  { entry: "crates/moss-build/src/js-src/site/comments/artalk.ts", out: "crates/moss-build/src/assets/js/comments-artalk.js" },
  { entry: "crates/moss-build/src/js-src/site/subscribe/hint.ts", out: "crates/moss-build/src/assets/js/subscribe/subscribe-hint.js" },
  { entry: "crates/moss-build/src/js-src/site/forms/forms.ts", out: "crates/moss-build/src/assets/js/forms.js" },
  { entry: "crates/moss-build/src/js-src/site/copy/heading-anchor.ts", out: "crates/moss-build/src/assets/js/copy/heading-anchor.js" },
  // A theme's bot check (`mossTheme.botCheck`), imported when a theme calls it.
  { entry: "crates/moss-build/src/js-src/site/subscribe/captcha.ts", out: "crates/moss-build/src/assets/js/subscribe/bot-check.js", format: "esm" },
  // Site search runtime. `external: ["/_moss/pagefind/*"]` is not needed — the
  // pagefind.js specifier is computed at runtime, so esbuild leaves the dynamic
  // import in place instead of trying to resolve a module that only exists in
  // the published build output.
  { entry: "crates/moss-build/src/js-src/site/search.ts", out: "crates/moss-build/src/assets/js/search.js" },
  // Quote-card renderer. The ONE `esm` output here, because it is the one
  // bundle nothing loads eagerly: `selection-actions.ts` `import()`s it the
  // first time a reader taps Share, and an `iife` build would have no export
  // for that import to destructure. It is a separate entry point rather than a
  // code-split chunk because every other bundle is `iife` with no `splitting` —
  // esbuild inlines a dynamic import back into an iife parent, which is exactly
  // how 12.4 kb of canvas rendering ended up in theme.js on every page.
  { entry: "crates/moss-build/src/js-src/site/share-card/index.ts", out: "crates/moss-build/src/assets/js/share-card/share-card.js", format: "esm" },
  // The row's turn back into the header, for the same reason: only a site
  // that can show the row loads it.
  { entry: "crates/moss-build/src/js-src/site/nav/header-morph.ts", out: "crates/moss-build/src/assets/js/nav/header-morph.js", format: "esm" },
  // Adaptive video. The boot half is iife and eager on any page with a
  // ladder; the player half is the second `esm` output, carrying hls.js, and
  // is fetched only where MSE exists and native HLS does not.
  { entry: "crates/moss-build/src/js-src/site/video/hls-boot.ts", out: "crates/moss-build/src/assets/js/video/hls-boot.js" },
  { entry: "crates/moss-build/src/js-src/site/video/hls-player.ts", out: "crates/moss-build/src/assets/js/video/hls.js", format: "esm", pack: true },
  { entry: "crates/moss-build/src/js-src/site/sidenotes.ts", out: "crates/moss-build/src/assets/js/sidenotes.js" },
  { entry: "crates/moss-build/src/js-src/site/copy/math-copy.ts", out: "crates/moss-build/src/assets/js/copy/math-copy.js" },
  { entry: "crates/moss-build/src/js-src/site/copy/code-copy.ts", out: "crates/moss-build/src/assets/js/copy/code-copy.js" },
  { entry: "crates/moss-build/src/js-src/site/scroll-row.ts", out: "crates/moss-build/src/assets/js/scroll-row.js" },
  { entry: "crates/moss-build/src/js-src/site/marquee.ts", out: "crates/moss-build/src/assets/js/marquee.js" },
  { entry: "crates/moss-build/src/js-src/site/maps/country-map/index.ts", out: "crates/moss-build/src/assets/js/maps/country-map.js" },
  { entry: "crates/moss-build/src/js-src/site/event-ends.ts", out: "crates/moss-build/src/assets/js/event-ends.js" },
  // Places-explorer interactive layer, stub for now (see the entry's own
  // module doc). A directory, not a single file, because the runtime this
  // grows into will need several modules.
  { entry: "crates/moss-build/src/js-src/site/maps/places-explorer/index.ts", out: "crates/moss-build/src/assets/js/maps/places-explorer.js" },
  // Not embedded: the project's hand-built landing page signs readers up with
  // the hosted subscribe form, so its states and its bot check come from the
  // same module every moss site ships.
  { entry: "crates/moss-build/src/js-src/site/subscribe/standalone.ts", out: "site/home/subscribe.js", globalName: "mossSubscribe" },
];

/**
 * The subscribe form's state rules, copied out of site.css for the landing,
 * which does not load site.css. Written outside any cascade layer: the
 * landing's own rules are unlayered too, so specificity decides between them.
 */
const SUBSCRIBE_CSS = { from: "crates/moss-build/src/assets/css/site.css", out: "site/home/subscribe-form.css" };

// The CSS between a name:start comment and its name:end comment, without comments (they stay in site.css, where they explain the rules).
function marked(css, name) {
  const start = css.indexOf(`/* ${name}:start`);
  const end = css.indexOf(`/* ${name}:end */`);
  if (start < 0 || end < start) throw new Error(`${SUBSCRIBE_CSS.from}: ${name} markers not found`);
  return css.slice(css.indexOf("*/", start) + 2, end).replace(/\/\*[\s\S]*?\*\//g, "").replace(/^[ \t]+$\n/gm, "").replace(/\n{3,}/g, "\n\n").trim();
}

function copySubscribeCss() {
  const css = readFileSync(SUBSCRIBE_CSS.from, "utf8");
  const body = [marked(css, "field-focus"), marked(css, "subscribe-form")].join("\n\n");
  writeFileSync(SUBSCRIBE_CSS.out, `/* Generated from ${SUBSCRIBE_CSS.from} by scripts/build-backend-scripts.mjs; edit it there. */\n${body}\n`);
}

// A `pack: true` output ships as the brotli data pack `<out>.br`, which the
// binary reads at build time instead of embedding the script. The pack is
// rewritten only when its unpacked bytes differ, so a different brotli in
// another node version leaves a current pack alone; its digest is pinned in
// crates/moss-build/src/infra/packs.rs.
function writePack(out) {
  const fresh = readFileSync(out);
  const pack = `${out}.br`;
  if (!existsSync(pack) || !brotliDecompressSync(readFileSync(pack)).equals(fresh)) {
    const params = { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_SIZE_HINT]: fresh.length };
    writeFileSync(pack, brotliCompressSync(fresh, { params }));
  }
  unlinkSync(out);
}

export async function buildBackendScripts() {
  copySubscribeCss();
  await Promise.all(
    BUNDLES.map(async ({ entry, out, format = "iife", globalName, pack }) => {
      await build({ entryPoints: [entry], bundle: true, minify: true, format, globalName, outfile: out });
      if (pack) writePack(out);
    }),
  );
}

/** Every file the table writes: what a freshness check compares after a build. */
export const OUTPUTS = [...BUNDLES.map((b) => (b.pack ? `${b.out}.br` : b.out)), SUBSCRIBE_CSS.out];

// `--check` builds, then fails if any output differs from the committed copy.
if (import.meta.url === new URL(`file://${process.argv[1]}`).href) {
  buildBackendScripts()
    .then(() => {
      if (process.argv.includes("--check")) {
        process.exit(spawnSync("git", ["diff", "--exit-code", "--", ...OUTPUTS], { stdio: "inherit" }).status ?? 1);
      }
    })
    .catch((err) => {
      console.error(err);
      process.exit(1);
    });
}
