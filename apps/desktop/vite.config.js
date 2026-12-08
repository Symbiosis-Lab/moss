import { defineConfig, searchForWorkspaceRoot } from "vite";
import { resolve } from "path";
import { assetAliases } from "../../scripts/asset-aliases.mjs";
import { CM_PEERS, resolveCmPeerAliases } from "./scripts/esbuild-cm-peers.mjs";
import { startingTitles } from "./scripts/vite-starting-titles.mjs";

// Vite's CSS pipeline consults resolve.alias for both `@import` and `url()`
// (raw postcss-import does not), so the CSS names these aliases.
//
// Computed once, at config-eval time — resolve.alias needs a static value,
// not a per-request lookup, so this runs `cargo metadata` (and the pnpm
// node_modules read) exactly once per `vite` invocation instead of once per
// asset request the way the old load()-hook plugin did. The lookup itself
// lives in scripts/asset-aliases.mjs, shared with the scripts that follow
// @imports by hand (resolveCssImport) so they never drift.
const openAssetAliases = assetAliases();
for (const [alias, dir] of Object.entries(openAssetAliases)) {
  if (!dir) throw new Error(`could not resolve ${alias} via cargo metadata / node_modules`);
}

export default defineConfig({
  root: "app",
  plugins: [startingTitles()],
  clearScreen: false,
  // Checkout-local dep cache. The default (node_modules/.vite) collides when a
  // worktree symlinks node_modules back to the main checkout: two `tauri dev`
  // servers then optimize into the SAME directory and clobber each other's
  // chunks, producing duplicate module instances (e.g. two @codemirror/state,
  // which breaks CM6 instanceof checks and prevents the editor from mounting).
  // __dirname differs per checkout, so this isolates each dev server's cache.
  cacheDir: resolve(__dirname, ".vite"),
  server: {
    fs: { allow: [searchForWorkspaceRoot(__dirname)] },
    port: process.env.VITE_PORT ? parseInt(process.env.VITE_PORT, 10) : 1420,
    strictPort: true,
    watch: {
      ignored: [
        "**/crates/**",
      ],
    },
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, "app/index.html"),
        editor: resolve(__dirname, "app/editor/editor.html"),
        launcher: resolve(__dirname, "app/launcher/launcher.html"),
      },
    },
  },
  resolve: {
    // moss-syntax's CM6 entry marks these as peers. In link mode the package
    // symlink resolves to the moss checkout, which has no consumer node_modules
    // above it; resolve the peers from this app so CM6 still has one instance.
    // CM_PEERS is the one list every bundler-specific dedupe/alias mechanism
    // reads (scripts/esbuild-cm-peers.mjs).
    dedupe: CM_PEERS,
    alias: {
      "@": resolve(__dirname, "./app"),
      // moss-build's CSS/font assets and moss-syntax's CM6 stylesheet, resolved
      // above.
      ...openAssetAliases,
      ...resolveCmPeerAliases(),
    },
  },
});
