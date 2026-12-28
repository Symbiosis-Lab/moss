#!/usr/bin/env bash
# MOSS_WASM is a threaded WASI build of moss-cli. Its pack files must match MOSS_SRC.
set -eu
cd "$(dirname "$0")"
MOSS_UI=$(cd ../../.. && pwd)
MOSS_SRC=${MOSS_SRC:-$MOSS_UI}
: "${MOSS_WASM:?Set MOSS_WASM to the absolute path of the browser engine}"
test -s "$MOSS_WASM" || { echo "Missing engine: $MOSS_WASM" >&2; exit 1; }
KEEP=$(mktemp -d); mv dist/moss-cli-*.wasm.br "$KEEP"/ 2>/dev/null || true # the digest in its name says which engine it is
rm -rf dist; mkdir -p dist/packs
# The fs proxy answers each call through a fixed 10 KB buffer, which a directory of ~40 entries overflows; 256 KB holds ~1000.
sed 's/^const RESPONSE_PAYLOAD_SIZE = 10240$/const RESPONSE_PAYLOAD_SIZE = 262144/' node_modules/@napi-rs/wasm-runtime/fs-proxy.js > src/fs-proxy.gen.js
grep -q '^const RESPONSE_PAYLOAD_SIZE = 262144$' src/fs-proxy.gen.js || { echo "fs-proxy.js changed: payload size not patched" >&2; exit 1; }
# Keep the standalone worker bundles independent of the surrounding UI's TypeScript settings.
node_modules/.bin/esbuild --tsconfig-raw={} src/app.js src/thread.js --bundle --format=esm --platform=browser --minify --outdir=dist --log-level=warning
node_modules/.bin/esbuild --tsconfig-raw={} src/store.js --format=esm --minify --outfile=dist/store.js --log-level=warning
cp src/sw.js folder.json dist/
# The app's editor, as the docs frame it (moss: node packages/moss-ui/scripts/build-demo.mjs), served beside the page so the
# service worker gives it the same isolation headers.
MOSS_EDITOR="$MOSS_UI/site/home/ui/app-editor.html"
grep -q "folderMenuRows" "$MOSS_EDITOR" || { echo "$MOSS_EDITOR: this editor cannot show the playground's menu rows" >&2; exit 1; }
# The page itself is moss's window, built from the same moss checkout as the editor, with the playground's script added.
node "$MOSS_UI/apps/desktop/scripts/docs-app/build.mjs" --live "$PWD/dist/window.html"
# Inlined stylesheets and scripts move to files named by digest: Cloudflare re-encodes HTML and so never sends
# a page's .br, while a .js or .css goes out as its .br and stays cached across visits.
MOSS_EDITOR="$MOSS_EDITOR" node -e '
const fs = require("fs"), crypto = require("crypto");
const split = (html, name) => {
  const out = (ext, body) => { const f = name + "-" + crypto.createHash("sha256").update(body).digest("hex").slice(0, 12) + ext; fs.writeFileSync("dist/" + f, body); return f; };
  const take = (re, tag) => { const m = [...html.matchAll(re)].sort((a, b) => b[1].length - a[1].length); if (!m.length) throw new Error(name + ": no inline " + tag); return m[0]; };
  const css = take(/<style>([\s\S]*?)<\/style>/g, "<style>");
  html = html.replace(css[0], () => `<link rel="stylesheet" href="./${out(".css", css[1])}">`);
  const js = take(/<script>([\s\S]*?)<\/script>/g, "<script>");
  return html.replace(js[0], () => `<script src="./${out(".js", js[1].replaceAll("<\\/script", "</script"))}"></script>`);
};
fs.writeFileSync("dist/editor.html", split(fs.readFileSync(process.env.MOSS_EDITOR, "utf8"), "editor"));
const page = split(fs.readFileSync("dist/window.html", "utf8"), "window")
  .replace("width=device-width,initial-scale=1", "width=device-width,initial-scale=1,viewport-fit=cover")
  .replace("<title>moss</title>", "<title>Playground</title>")
  .replace("</body>", () => "<script type=\"module\" src=\"./app.js\"></script>\n</body>");
fs.writeFileSync("dist/index.html", page);
fs.rmSync("dist/window.html");
'
# The engine is named by its digest, like the packs, so a revisit never downloads it again and a redeploy never serves a stale one.
WASM=moss-cli-$(shasum -a 256 "$MOSS_WASM" | cut -c1-12).wasm
cp "$MOSS_WASM" "dist/$WASM"
# Pack files are the source files as they are, named <name>-<sha12>.bin: the name, digest and source of each pack are read from packs.rs, never repeated here.
MOSS_SRC="$MOSS_SRC" node -e '
const fs = require("fs"), crypto = require("crypto"), root = process.env.MOSS_SRC + "/crates/moss-build/";
const rs = fs.readFileSync(root + "src/infra/packs.rs", "utf8");
const arms = (fn) => { const body = rs.split("fn " + fn + "(")[1].split("\n    }\n")[0]; return Object.fromEntries([...body.matchAll(/Pack::(\w+) => "([^"]+)"/g)].map((m) => [m[1], m[2]])); };
const names = arms("name"), digests = arms("sha256"), sources = arms("source");
for (const v of Object.keys(names)) {
  if (!digests[v] || !sources[v]) throw new Error("packs.rs: no digest or source for " + v);
  const bytes = fs.readFileSync(root + sources[v]);
  if (crypto.createHash("sha256").update(bytes).digest("hex") !== digests[v]) throw new Error("pack " + v + ": source does not match its pinned digest");
  const file = names[v] + "-" + digests[v].slice(0, 12) + ".bin";
  fs.writeFileSync("dist/packs/" + file, bytes);
  console.log(file, bytes.length);
}
'
# The starter's texts ride in the manifest, dotfiles (.moss/) included.
WASM="$WASM" node -e '
const fs = require("fs"), cp = require("child_process");
const list = cp.execSync("find . -type f", { cwd: "starter", encoding: "utf8" }).split("\n").filter(Boolean).map((f) => f.slice(2)).sort();
fs.writeFileSync("dist/manifest.json", JSON.stringify({ wasm: process.env.WASM, wasmBytes: fs.statSync("dist/" + process.env.WASM).size, files: Object.fromEntries(list.map((f) => [f, fs.readFileSync("starter/" + f, "utf8")])) }));
'
MOSS_UI="$MOSS_UI" node -e '
const fs = require("node:fs"), root = process.env.MOSS_UI;
const samples = {};
for (const [lang, path] of Object.entries({ en: "blake/Songs of Experience/The Tyger", "zh-hans": "zhuda-hans/画/个山小像", "zh-hant": "zhuda/畫/個山小像" })) {
  const title = path.split("/").pop();
  const source = fs.readFileSync(root + "/packages/moss-ui/src/demo/fixtures/" + path + ".md", "utf8");
  samples[lang] = source.replace(/^---\n/, "---\ntitle: " + title + "\n");
}
fs.writeFileSync("dist/samples.json", JSON.stringify(samples));
'
[ -f "$KEEP/$WASM.br" ] && mv "$KEEP/$WASM.br" dist/; rm -rf "$KEEP"
# A host that serves precompressed files (Caddy `precompressed br`) sends x.br in place of x to a browser that accepts br; the rest still get x.
find dist -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.json' -o -name '*.html' -o -name '*.css' -o -name '*.bin' \) -size +1k -print0 | xargs -0 -n1 -P4 sh -c '[ -f "$0.br" ] || brotli -q 11 -k "$0"'
for br in $(find dist -name '*.br'); do [ "$(wc -c < "$br")" -lt "$(wc -c < "${br%.br}")" ] || rm "$br"; done
